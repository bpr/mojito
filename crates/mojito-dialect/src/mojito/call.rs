//! Gaps of the call ops: what MIR's calls keep beyond upstream's slots,
//! and `mojito.call_method`, the method call upstream has no op for.
//!
//! [`CallAttr`] rides on a `kgen.call`, [`CallIndirectAttr`] on a
//! `kgen.call_indirect`, [`CallParamAttr`] on a `kgen.call_param`, and
//! [`MethodCallAttr`] on a `mojito.call_method` ([`crate::kgen::call`]
//! lays out their operands). Each holds the call's compile-time arguments
//! as [`PayloadParamArg`]s, none holding a run-time register.
//!
//! Upstream calls a declared method by its symbol (`kgen.call`, the
//! receiver first) and a requirement through a trait bound with
//! `kgen.call_param` over `#kgen.get_witness`, as MIR's `call` and
//! `call.param` do. What MIR keeps as `call.method` (a `def(...)` bound's
//! `__call__`, and a call of a dispatch symbol no bound declares) the
//! dialect carries as `mojito.call_method`.
//!
//! [`CapturesAttr`] rides on any of the four when the call records the
//! accesses a closure it calls makes to the owners it captures, which
//! MIR's loan analysis checks and upstream's `CheckLifetimes` reads from
//! the closure's `captureOrigins`; each access's root slot trails the
//! call's operands.

use pliron::builtin::op_interfaces::NRegionsInterface;
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, op_interface_impl,
    pliron_attr, pliron_op,
};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_checked::checked::CheckedResultAdapter;
use mojito_ir::{MirParamArg, MirRefinedBound, MirResultAdapter, Reg};
use mojito_types::symbol_ref::SymbolRef;

use super::OptionalName;
use crate::hlcf::ops::new_op;
use crate::kgen::call::{
    RaiseEdgeInterface, registers_held, verify_attribute_arguments, verify_call_method,
};
use crate::kgen::func::PayloadConvention;
use crate::kgen::param::{ParamKey, export_key, import_key};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::GeneratorType;
use crate::lit::origin::PayloadSeg;
use crate::lit::types::RefType;
use crate::types::{ExportContext, PayloadTyArg, read};

pliron::dict_key!(
    /// The key of a `kgen.call`'s [`CallAttr`].
    ATTR_KEY_MOJITO_CALL,
    "mojito_call"
);
pliron::dict_key!(
    /// The key of a `kgen.call_indirect`'s [`CallIndirectAttr`].
    ATTR_KEY_MOJITO_CALL_INDIRECT,
    "mojito_call_indirect"
);
pliron::dict_key!(
    /// The key of a `kgen.call_param`'s [`CallParamAttr`].
    ATTR_KEY_MOJITO_CALL_PARAM,
    "mojito_call_param"
);
pliron::dict_key!(
    /// The key of a `mojito.call_method`'s [`MethodCallAttr`].
    ATTR_KEY_MOJITO_METHOD_CALL,
    "mojito_method_call"
);
pliron::dict_key!(
    /// The key of a call's [`CapturesAttr`].
    ATTR_KEY_MOJITO_CAPTURES,
    "mojito_captures"
);

/// `mojito.captures<[access, …]>`: a call's captured-owner accesses.
///
/// They are the accesses the call makes, through the closure it calls, to
/// the owners that closure captures, in order. Each access's root slot is
/// one of the call's trailing operands ([`crate::kgen::call`]).
#[pliron_attr(
    name = "mojito.captures",
    format = "`<[` vec($accesses, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct CapturesAttr {
    pub accesses: Vec<PayloadCaptureAccess>,
}

/// One captured-owner access (MIR's `MirCaptureAccess`): its origin path
/// below its root slot, and whether it writes.
#[format("`<[` vec($path, CharSpace(`,`)) `], ` $write `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadCaptureAccess {
    pub path: Vec<PayloadSeg>,
    pub write: bool,
}

/// The captured-owner accesses the call `op` records, if any.
pub fn captures(ctx: &Context, op: Ptr<Operation>) -> Option<CapturesAttr> {
    op.deref(ctx)
        .attributes
        .get::<CapturesAttr>(&ATTR_KEY_MOJITO_CAPTURES)
        .cloned()
}

/// Record `captures` on the call `op`, whose trailing operands are their
/// root slots.
pub fn set_captures(ctx: &Context, op: Ptr<Operation>, captures: CapturesAttr) {
    op.deref_mut(ctx)
        .attributes
        .set(ATTR_KEY_MOJITO_CAPTURES.clone(), captures);
}

/// `mojito.call<receiver, spread, [param_args]>`: what a `kgen.call`
/// keeps beyond its callee and operands.
///
/// - `receiver`: the spelled receiver of a static call on a generic
///   struct, which upstream binds into the callee's parameters.
/// - `spread`: the argument the callee's positional collector takes whole,
///   where upstream's call passes the `VariadicPack` it builds.
/// - `param_args`: each compile-time argument by the declaration it binds.
#[pliron_attr(
    name = "mojito.call",
    format = "`<` $receiver `, ` $spread `, [` vec($param_args, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct CallAttr {
    pub receiver: OptionalType,
    pub spread: OptionalNumber,
    pub param_args: Vec<PayloadParamArg>,
}

/// `mojito.call_indirect<…>`: what a `kgen.call_indirect` keeps beyond
/// its operands.
///
/// - `resolved`: the checker-selected `__call__` target.
/// - `param_decls`, `instantiated_args`, `instantiated_contract`: the
///   binding of a generic callable value's parameters (a
///   `!kgen.generator` over `kgen.none`, its arguments, and the
///   `!kgen.func` they instantiate), where upstream binds them with
///   `lit.bind_params` before the call.
/// - `spread` and `param_args`, as [`CallAttr`]'s.
#[pliron_attr(
    name = "mojito.call_indirect",
    format = "`<` $resolved `, ` $param_decls `, [` vec($instantiated_args, CharSpace(`,`)) `], ` $instantiated_contract `, ` $spread `, [` vec($param_args, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct CallIndirectAttr {
    pub resolved: OptionalName,
    pub param_decls: TypeHandle,
    pub instantiated_args: Vec<PayloadTyArg>,
    pub instantiated_contract: OptionalType,
    pub spread: OptionalNumber,
    pub param_args: Vec<PayloadParamArg>,
}

/// `mojito.call_param<…>`: what a `kgen.call_param` keeps beyond its
/// witness and operands.
///
/// - `receiver`: whether operand 0 is the receiver; an initializer's
///   witness (`T()`, `T(copy=x)`) takes none, its `out self` the result.
/// - `refresult`, `result_adapter`, `recv_writes`, and
///   `receiver_convention`, as a [`MethodCallAttr`]'s.
/// - `param_decls` (a `!kgen.generator` over `kgen.none`, the
///   requirement's), `instantiated_args`, `spread`, and `param_args`, as a
///   call's.
#[pliron_attr(
    name = "mojito.call_param",
    format = "`<` $receiver `, ` $refresult `, ` $result_adapter `, ` $recv_writes `, ` $receiver_convention `, ` $param_decls `, [` vec($instantiated_args, CharSpace(`,`)) `], ` $spread `, [` vec($param_args, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct CallParamAttr {
    pub receiver: bool,
    pub refresult: bool,
    pub result_adapter: PayloadResultAdapter,
    pub recv_writes: bool,
    pub receiver_convention: OptionalConvention,
    pub param_decls: TypeHandle,
    pub instantiated_args: Vec<PayloadTyArg>,
    pub spread: OptionalNumber,
    pub param_args: Vec<PayloadParamArg>,
}

/// `mojito.method_call<…>`: every field of a MIR method call but its
/// registers.
///
/// - `method` and `resolved`: the method's name and the symbol the
///   checker selected, a declared method or a trait-dispatch symbol.
/// - `refresult`: the call returns a reference, its value result typed
///   `!lit.ref` (MIR's `reference_result`, which export reads off that
///   type).
/// - `result_adapter`: the copy out of a concrete `__next__`'s reference.
/// - `recv_writes` and `receiver_convention`: whether the call may write
///   through its receiver, and the callee's receiver convention.
/// - `param_decls` (a `!kgen.generator` over `kgen.none`),
///   `instantiated_args`, `spread`, and `param_args`, as a call's.
/// - `refined_bound`: the bound `resolved` was selected through, upstream's
///   downcast receiver.
#[pliron_attr(
    name = "mojito.method_call",
    format = "`<` $method `, ` $resolved `, ` $refresult `, ` $result_adapter `, ` $recv_writes `, ` $receiver_convention `, ` $param_decls `, [` vec($instantiated_args, CharSpace(`,`)) `], ` $spread `, ` $refined_bound `, [` vec($param_args, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct MethodCallAttr {
    pub method: String,
    pub resolved: OptionalName,
    pub refresult: bool,
    pub result_adapter: PayloadResultAdapter,
    pub recv_writes: bool,
    pub receiver_convention: OptionalConvention,
    pub param_decls: TypeHandle,
    pub instantiated_args: Vec<PayloadTyArg>,
    pub spread: OptionalNumber,
    pub refined_bound: OptionalBound,
    pub param_args: Vec<PayloadParamArg>,
}

/// One compile-time argument ([`MirParamArg`]): the declaration it binds,
/// whether it holds a run-time register (the call's next trailing
/// operand), and its expression over the caller's binders.
#[format("`<` $name `, ` $value `, ` $expr `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadParamArg {
    pub name: OptionalName,
    pub value: bool,
    pub expr: OptionalParam,
}

/// An optional parameter expression.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OptionalParam {
    Absent,
    Some(ParamKey),
}

/// A method call's result adapter ([`MirResultAdapter`]), with the
/// constructor its copy runs.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadResultAdapter {
    Absent,
    CopyIteratorReference(OptionalName),
}

impl PayloadResultAdapter {
    /// The payload of `adapter`.
    pub fn import(adapter: Option<&MirResultAdapter>) -> Self {
        adapter.map_or(Self::Absent, |adapter| match adapter.kind {
            CheckedResultAdapter::CopyIteratorReference => {
                Self::CopyIteratorReference(optional_name(adapter.constructor.as_deref()))
            }
        })
    }

    /// The adapter the payload stands for.
    pub fn export(&self) -> Option<Box<MirResultAdapter>> {
        match self {
            Self::Absent => None,
            Self::CopyIteratorReference(constructor) => Some(Box::new(MirResultAdapter {
                kind: CheckedResultAdapter::CopyIteratorReference,
                constructor: name_of(constructor).map(SymbolRef::new),
            })),
        }
    }
}

/// An optional argument convention.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OptionalConvention {
    Absent,
    Some(PayloadConvention),
}

impl OptionalConvention {
    /// The payload of `convention`.
    pub const fn import(convention: Option<mojito_ast::ast::ArgConvention>) -> Self {
        match convention {
            Some(convention) => Self::Some(PayloadConvention::import(Some(convention))),
            None => Self::Absent,
        }
    }

    /// The convention the payload stands for.
    pub fn export(&self) -> Result<Option<mojito_ast::ast::ArgConvention>> {
        match self {
            Self::Absent => Ok(None),
            Self::Some(convention) => convention.export(),
        }
    }
}

/// An optional refined bound: the traits a call was selected through.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OptionalBound {
    Absent,
    Some(PayloadBound),
}

impl OptionalBound {
    /// The payload of `bound`.
    pub fn import(bound: Option<&MirRefinedBound>) -> Self {
        bound.map_or(Self::Absent, |bound| {
            Self::Some(PayloadBound {
                traits: bound.traits.clone(),
            })
        })
    }

    /// The bound the payload stands for.
    pub fn export(&self) -> Option<Box<MirRefinedBound>> {
        match self {
            Self::Absent => None,
            Self::Some(bound) => Some(MirRefinedBound::boxed(bound.traits.clone())),
        }
    }
}

/// The traits of a refined bound ([`MirRefinedBound`]).
#[format("`[` vec($traits, CharSpace(`,`)) `]`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadBound {
    pub traits: Vec<String>,
}

/// `mojito.call_method`: call `method` on the receiver, operand 0, as MIR's
/// `call.method` does. Its gap attribute is `mojito_method_call`
/// ([`MethodCallAttr`]).
#[pliron_op(name = "mojito.call_method", format, interfaces = [NRegionsInterface<0>])]
pub struct CallMethodOp;

impl CallMethodOp {
    /// A call on the receiver `operands[0]` over the rest with `results`,
    /// carrying `gap`.
    pub fn new(
        ctx: &mut Context,
        gap: MethodCallAttr,
        operands: Vec<Value>,
        results: Vec<TypeHandle>,
    ) -> Self {
        let op: Self = new_op(ctx, results, operands, 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_METHOD_CALL.clone(), gap);
        op
    }

    /// Every field of the call but its registers.
    pub fn gap(&self, ctx: &Context) -> Option<MethodCallAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<MethodCallAttr>(&ATTR_KEY_MOJITO_METHOD_CALL)
            .cloned()
    }
}

#[op_interface_impl]
impl RaiseEdgeInterface for CallMethodOp {
    fn leading_operands(&self, _ctx: &Context) -> usize {
        1
    }

    fn trailing_registers(&self, ctx: &Context) -> Option<usize> {
        self.gap(ctx).map(|gap| registers_held(&gap.param_args))
    }
}

impl Verify for CallMethodOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.get_operation().deref(ctx).get_num_operands() == 0 {
            return verify_err!(
                self.loc(ctx),
                "`mojito.call_method` takes its receiver first"
            );
        }
        let Some(gap) = self.gap(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.call_method` carries its `mojito_method_call`"
            );
        };
        verify_attribute_arguments(ctx, self, &gap.method, &gap.param_args)?;
        if read::<GeneratorType>(ctx, gap.param_decls).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`mojito.call_method`'s `param_decls` is a `!kgen.generator`"
            );
        }
        let value = self.value_result(ctx).map(|value| value.get_type(ctx));
        if gap.refresult && value.is_none_or(|ty| read::<RefType>(ctx, ty).is_none()) {
            return verify_err!(
                self.loc(ctx),
                "method-call reference ABI does not match its destination type: a `refresult` call returns a `!lit.ref`"
            );
        }
        if matches!(
            gap.result_adapter,
            PayloadResultAdapter::CopyIteratorReference(_)
        ) && (gap.method != "__next__" || gap.refresult)
        {
            return verify_err!(
                self.loc(ctx),
                "copy-reference result adapter is not attached to a value-yielding __next__ call"
            );
        }
        let spread = spread_position(&gap.spread);
        if let (OptionalName::Absent, Some(position)) = (&gap.resolved, spread) {
            return verify_err!(
                self.loc(ctx),
                "unresolved method call spreads argument {position}"
            );
        }
        if let (Some(position), Some(operands)) = (spread, self.call_operands(ctx))
            && position >= operands.arguments.len()
        {
            return verify_err!(
                self.loc(ctx),
                "`mojito.call_method` spreads argument {position} but passes {} arguments",
                operands.arguments.len()
            );
        }
        verify_call_method(ctx, *self, &gap)
    }
}

/// The argument position a `spread` names, if any.
pub const fn spread_position(spread: &OptionalNumber) -> Option<usize> {
    match spread {
        OptionalNumber::Some(position) => Some(*position as usize),
        OptionalNumber::Absent => None,
    }
}

/// The `spread` naming argument `position`, if any.
pub fn import_spread(position: Option<usize>) -> Result<OptionalNumber> {
    position.map_or(Ok(OptionalNumber::Absent), |position| {
        u32::try_from(position)
            .map(OptionalNumber::Some)
            .map_or_else(
                |_| pliron::input_err_noloc!("a call's spread position fits a `u32`"),
                Ok,
            )
    })
}

/// `arguments` as payloads, with the run-time registers they hold, in
/// order.
pub fn import_param_args(
    ctx: &Context,
    arguments: &[MirParamArg],
) -> Result<(Vec<PayloadParamArg>, Vec<Reg>)> {
    let mut registers = Vec::new();
    let payloads = arguments
        .iter()
        .map(|argument| {
            registers.extend(argument.value);
            Ok(PayloadParamArg {
                name: optional_name(argument.name.as_deref()),
                value: argument.value.is_some(),
                expr: match &argument.expr {
                    Some(expr) => OptionalParam::Some(import_key(ctx, expr)?),
                    None => OptionalParam::Absent,
                },
            })
        })
        .collect::<Result<_>>()?;
    Ok((payloads, registers))
}

/// The arguments `payloads` stand for, their registers taken in order from
/// `registers`, which holds exactly one per payload whose `value` is set.
pub fn export_param_args(
    ctx: &Context,
    params: &ExportContext,
    payloads: &[PayloadParamArg],
    registers: &[Reg],
) -> Result<Vec<MirParamArg>> {
    if registers_held(payloads) != registers.len() {
        return pliron::input_err_noloc!(
            "a call holds one compile-time register per argument whose `value` is set"
        );
    }
    let mut registers = registers.iter().copied();
    payloads
        .iter()
        .map(|payload| {
            Ok(MirParamArg {
                name: name_of(&payload.name),
                value: if payload.value {
                    registers.next()
                } else {
                    None
                },
                expr: match payload.expr {
                    OptionalParam::Some(key) => Some(export_key(ctx, params, key)?),
                    OptionalParam::Absent => None,
                },
            })
        })
        .collect()
}

/// The payload of an optional symbol.
pub fn optional_name(name: Option<&str>) -> OptionalName {
    name.map_or(OptionalName::Absent, |name| {
        OptionalName::Some(name.to_string())
    })
}

/// The symbol an optional payload names.
pub fn name_of(name: &OptionalName) -> Option<String> {
    match name {
        OptionalName::Absent => None,
        OptionalName::Some(name) => Some(name.clone()),
    }
}

#[cfg(test)]
mod tests;
