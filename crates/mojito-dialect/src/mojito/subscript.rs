//! Gaps of the subscript ops: MIR's subscripts and its destruction of an
//! element of compiler-private `Pointer` storage.
//!
//! Upstream's subscript is the call of its accessor: `a[i]` calls
//! `a.__getitem__(i)` and `a[i] = v` calls `a.__setitem__(i, v)`, each a
//! `kgen.call` of the accessor's symbol, the receiver its operand 0. MIR
//! keeps each as an instruction carrying the checked call
//! (`MirSubscriptCall`), which the elaborator rewrites into the call per
//! instance, so the dialect does too:
//!
//! - `mojito.index_get` ([`IndexGetOp`]) is MIR's `index.get`, through its
//!   accessor or, for compiler-private tuple, variadic, and compile-time
//!   list storage, through the intrinsic MIR selected
//!   ([`SubscriptIntrinsicAttr`]);
//! - `mojito.index_multi` ([`IndexMultiOp`]) is MIR's `index.multi`;
//! - `mojito.index_multi_set` ([`IndexMultiSetOp`]) is MIR's
//!   `index.multi_set`.
//!
//! [`SubscriptCallAttr`] holds every field of the checked call but its
//! registers, which the ops lay out as a call op's
//! ([`crate::kgen::call`]): the receiver first, then the arguments in the
//! accessor's order (a store's value at its `value_slot`), the error slot
//! when it raises, and the compile-time registers. A subscript that raises
//! returns its flag first, as a call does ([`RaiseEdgeInterface`]).
//!
//! `mojito.pointer_destroy` ([`PointerDestroyOp`]) is MIR's
//! `pointer.destroy`: the death of one element of a collection's
//! compiler-private `Pointer` storage, naming its `__deinit__`, where
//! upstream's `destroy_pointee` is a library body in which destructor
//! insertion calls the `__del__`. Its member is a lifecycle op's
//! ([`crate::mojito::lifecycle`]).
//!
//! None of the four MIR forms has a core row, so each op may do anything.
//! Whether a subscript's target is its accessor and a destroy's member its
//! element's destructor stays MIR's verifier's (`verify_subscript_call`,
//! `verify_lifecycle_symbol`), as MIR's declarations decide both.

use pliron::builtin::attributes::TypeAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, op_interface_impl,
    pliron_attr, pliron_op,
};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::{input_err_noloc, verify_err};

use mojito_checked::checked::{CheckedCallArgument, CheckedCallArgumentSource};
use mojito_mir::mir::{MirIntrinsicSubscript, MirSubscriptCall, Raises, Reg};
use mojito_types::origin::Mutability;
use mojito_types::param_expr::ParamContext;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};

use super::call::{
    OptionalBound, OptionalConvention, PayloadBound, PayloadParamArg, export_param_args,
    import_param_args,
};
use super::lifecycle::{member, set_member, verify_member};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::kgen::call::{FuncSymbolAttr, RaiseEdgeInterface, registers_held};
use crate::kgen::func::{export_generator, import_generator};
use crate::kgen::pog::OptionalType;
use crate::kgen::types::{GeneratorType, NoneType};
use crate::lit::types::RefType;
use crate::types::{PayloadTyArg, export_ty_args, export_type, import_ty_args, import_type, read};

pliron::dict_key!(
    /// The key of a subscript op's [`SubscriptCallAttr`].
    ATTR_KEY_MOJITO_SUBSCRIPT_CALL,
    "mojito_subscript_call"
);
pliron::dict_key!(
    /// The key of an intrinsic `mojito.index_get`'s
    /// [`SubscriptIntrinsicAttr`].
    ATTR_KEY_MOJITO_SUBSCRIPT_INTRINSIC,
    "mojito_subscript_intrinsic"
);
pliron::dict_key!(
    /// The key of a `mojito.index_multi_set`'s [`ValueSlotAttr`], present
    /// when an index follows the value.
    ATTR_KEY_MOJITO_VALUE_SLOT,
    "mojito_value_slot"
);
pliron::dict_key!(
    /// The key of a `mojito.pointer_destroy`'s element type
    /// ([`TypeAttr`]).
    ATTR_KEY_ELEMENT,
    "element"
);

/// `mojito.subscript_call<…>`: every field of a MIR subscript's checked
/// call (`MirSubscriptCall`) but its registers.
///
/// - `target`: the accessor the checker selected, a declared method or a
///   trait-dispatch symbol.
/// - `result_ty`: the accessor's executable result type.
/// - `receiver_requires_place` and `receiver_convention`: whether the
///   accessor takes its receiver by address, and its convention.
/// - `arguments`: each run-time argument's source and parameter.
/// - `reference_result`: the `!lit.ref` a reference-returning accessor
///   yields.
/// - `param_decls` (a `!kgen.generator` over `kgen.none`),
///   `instantiated_args`, `refined_bound`, and `param_args`, as a method
///   call's ([`super::call::MethodCallAttr`]).
#[pliron_attr(
    name = "mojito.subscript_call",
    format = "`<` $target `, ` $result_ty `, ` $receiver_requires_place `, ` $receiver_convention `, [` vec($arguments, CharSpace(`,`)) `], ` $reference_result `, ` $param_decls `, [` vec($instantiated_args, CharSpace(`,`)) `], ` $refined_bound `, [` vec($param_args, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SubscriptCallAttr {
    pub target: String,
    pub result_ty: TypeHandle,
    pub receiver_requires_place: bool,
    pub receiver_convention: OptionalConvention,
    pub arguments: Vec<PayloadCallArgument>,
    pub reference_result: OptionalType,
    pub param_decls: TypeHandle,
    pub instantiated_args: Vec<PayloadTyArg>,
    pub refined_bound: OptionalBound,
    pub param_args: Vec<PayloadParamArg>,
}

impl SubscriptCallAttr {
    /// The gap of `call`, with the compile-time registers it holds, in
    /// order. Its raise edge is the op's, and a call recording
    /// captured-owner accesses is refused before it.
    pub fn import(ctx: &Context, call: &MirSubscriptCall) -> Result<(Self, Vec<Reg>)> {
        let (param_args, registers) = import_param_args(ctx, &call.param_arg_regs)?;
        let reference_result = match &call.reference_result {
            Some(reference) => {
                OptionalType::Some(import_type(ctx, &Ty::new(TyKind::Ref(reference.clone())))?)
            }
            None => OptionalType::Absent,
        };
        let gap = Self {
            target: call.target.as_str().to_string(),
            result_ty: import_type(ctx, &call.result_ty)?,
            receiver_requires_place: call.receiver_requires_place,
            receiver_convention: OptionalConvention::import(call.receiver_convention),
            arguments: call
                .arguments
                .iter()
                .map(|argument| PayloadCallArgument::import(ctx, argument))
                .collect::<Result<_>>()?,
            reference_result,
            param_decls: import_generator(ctx, &call.param_decls, NoneType::get(ctx).into())?,
            instantiated_args: import_ty_args(ctx, &call.instantiated_args)?,
            refined_bound: call
                .refined_bound
                .as_ref()
                .map_or(OptionalBound::Absent, |traits| {
                    OptionalBound::Some(PayloadBound {
                        traits: traits.clone(),
                    })
                }),
            param_args,
        };
        Ok((gap, registers))
    }

    /// The checked call the gap stands for, raising by `raises`, its
    /// compile-time arguments' registers taken in order from `registers`.
    pub fn export(
        &self,
        ctx: &Context,
        params: &ParamContext,
        raises: Option<Raises>,
        registers: &[Reg],
    ) -> Result<MirSubscriptCall> {
        let reference_result = match self.reference_result {
            OptionalType::Some(handle) => match export_type(ctx, params, handle)?.kind() {
                TyKind::Ref(reference) => Some(reference.clone()),
                _ => {
                    return input_err_noloc!(
                        "a subscript of `{}`'s `reference_result` is a `!lit.ref`",
                        self.target
                    );
                }
            },
            OptionalType::Absent => None,
        };
        let Some(generator) = read::<GeneratorType>(ctx, self.param_decls) else {
            return input_err_noloc!(
                "a subscript of `{}`'s `param_decls` is a `!kgen.generator`",
                self.target
            );
        };
        Ok(MirSubscriptCall {
            target: SymbolRef::new(self.target.as_str()),
            raises,
            result_ty: export_type(ctx, params, self.result_ty)?,
            receiver_requires_place: self.receiver_requires_place,
            receiver_convention: self.receiver_convention.export()?,
            arguments: self
                .arguments
                .iter()
                .map(|argument| argument.export(ctx, params))
                .collect::<Result<_>>()?,
            capture_accesses: Vec::new(),
            reference_result,
            param_arg_regs: export_param_args(ctx, params, &self.param_args, registers)?,
            param_decls: export_generator(ctx, params, &generator)?,
            instantiated_args: export_ty_args(ctx, params, &self.instantiated_args)?,
            refined_bound: match &self.refined_bound {
                OptionalBound::Some(bound) => Some(bound.traits.clone()),
                OptionalBound::Absent => None,
            },
        })
    }
}

/// One run-time argument of a subscript's checked call
/// (`CheckedCallArgument`).
///
/// It holds the operand it binds, its parameter's type, whether that
/// parameter takes the caller's place, its effective convention, and
/// whether the accessor receives its storage.
#[format(
    "`<` $source `, ` $parameter_ty `, ` $requires_place `, ` $convention `, ` $by_address `>`"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadCallArgument {
    pub source: PayloadArgumentSource,
    pub parameter_ty: TypeHandle,
    pub requires_place: bool,
    pub convention: OptionalConvention,
    pub by_address: bool,
}

impl PayloadCallArgument {
    /// The payload of `argument`.
    fn import(ctx: &Context, argument: &CheckedCallArgument) -> Result<Self> {
        Ok(Self {
            source: PayloadArgumentSource::import(argument.source)?,
            parameter_ty: import_type(ctx, &argument.parameter_ty)?,
            requires_place: argument.requires_place,
            convention: OptionalConvention::import(argument.convention),
            by_address: argument.by_address,
        })
    }

    /// The argument the payload stands for.
    fn export(&self, ctx: &Context, params: &ParamContext) -> Result<CheckedCallArgument> {
        Ok(CheckedCallArgument {
            source: self.source.export(),
            parameter_ty: export_type(ctx, params, self.parameter_ty)?,
            requires_place: self.requires_place,
            convention: self.convention.export()?,
            by_address: self.by_address,
        })
    }
}

/// Where an argument's operand comes from
/// (`CheckedCallArgumentSource`): the operand at a position, the keyword
/// operand at an index, or the parameter's default.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadArgumentSource {
    Positional(u32),
    Keyword(u32),
    Default,
}

impl PayloadArgumentSource {
    /// The payload of `source`.
    fn import(source: CheckedCallArgumentSource) -> Result<Self> {
        let index = |index: usize| {
            u32::try_from(index).map_or_else(
                |_| input_err_noloc!("a subscript argument's source position fits a `u32`"),
                Ok,
            )
        };
        Ok(match source {
            CheckedCallArgumentSource::Positional(position) => Self::Positional(index(position)?),
            CheckedCallArgumentSource::Keyword(position) => Self::Keyword(index(position)?),
            CheckedCallArgumentSource::Default => Self::Default,
        })
    }

    /// The source the payload stands for.
    const fn export(self) -> CheckedCallArgumentSource {
        match self {
            Self::Positional(position) => CheckedCallArgumentSource::Positional(position as usize),
            Self::Keyword(position) => CheckedCallArgumentSource::Keyword(position as usize),
            Self::Default => CheckedCallArgumentSource::Default,
        }
    }
}

/// `mojito.subscript_intrinsic<storage>`: the compiler-private storage
/// family an `index.get` without an accessor reads (`MirIntrinsicSubscript`).
#[pliron_attr(
    name = "mojito.subscript_intrinsic",
    format = "`<` $storage `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SubscriptIntrinsicAttr {
    pub storage: PayloadIntrinsic,
}

impl SubscriptIntrinsicAttr {
    /// The attribute of `intrinsic`.
    pub const fn import(intrinsic: MirIntrinsicSubscript) -> Self {
        Self {
            storage: match intrinsic {
                MirIntrinsicSubscript::TupleStorage => PayloadIntrinsic::TupleStorage,
                MirIntrinsicSubscript::VariadicStorage => PayloadIntrinsic::VariadicStorage,
                MirIntrinsicSubscript::ComptimeList => PayloadIntrinsic::ComptimeList,
            },
        }
    }

    /// The intrinsic the attribute stands for.
    pub const fn export(&self) -> MirIntrinsicSubscript {
        match self.storage {
            PayloadIntrinsic::TupleStorage => MirIntrinsicSubscript::TupleStorage,
            PayloadIntrinsic::VariadicStorage => MirIntrinsicSubscript::VariadicStorage,
            PayloadIntrinsic::ComptimeList => MirIntrinsicSubscript::ComptimeList,
        }
    }
}

/// A compiler-private storage family (`MirIntrinsicSubscript`).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadIntrinsic {
    /// Heterogeneous tuple or run-time pack storage, or a `!lit.ref_pack`.
    TupleStorage,
    /// Homogeneous `*args` storage.
    VariadicStorage,
    /// A compile-time list.
    ComptimeList,
}

/// `mojito.value_slot<slot>`: the position a store's value binds among
/// its placed operands when an index follows it (`MultiSet::value_slot`).
#[pliron_attr(
    name = "mojito.value_slot",
    format = "`<` $slot `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ValueSlotAttr {
    pub slot: u32,
}

/// `mojito.index_get`: the element its index operand selects of its base,
/// operand 0, through the accessor its `mojito_subscript_call` names or
/// the storage its `mojito_subscript_intrinsic` names.
#[pliron_op(name = "mojito.index_get", format, interfaces = [NRegionsInterface<0>])]
pub struct IndexGetOp;

impl IndexGetOp {
    /// A read of `operands[0]` at `operands[1]`, the error slot and
    /// compile-time registers after them, with `results`, carrying `gap`
    /// or `intrinsic`.
    pub fn new(
        ctx: &mut Context,
        gap: Option<SubscriptCallAttr>,
        intrinsic: Option<SubscriptIntrinsicAttr>,
        operands: Vec<Value>,
        results: Vec<TypeHandle>,
    ) -> Self {
        let op: Self = new_op(ctx, results, operands, 0);
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        if let Some(gap) = gap {
            attributes.set(ATTR_KEY_MOJITO_SUBSCRIPT_CALL.clone(), gap);
        }
        if let Some(intrinsic) = intrinsic {
            attributes.set(ATTR_KEY_MOJITO_SUBSCRIPT_INTRINSIC.clone(), intrinsic);
        }
        op
    }

    /// The checked call through the accessor.
    pub fn gap(&self, ctx: &Context) -> Option<SubscriptCallAttr> {
        gap(ctx, self.get_operation())
    }

    /// The compiler-private storage read without an accessor.
    pub fn intrinsic(&self, ctx: &Context) -> Option<SubscriptIntrinsicAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<SubscriptIntrinsicAttr>(&ATTR_KEY_MOJITO_SUBSCRIPT_INTRINSIC)
            .cloned()
    }
}

#[op_interface_impl]
impl RaiseEdgeInterface for IndexGetOp {
    fn leading_operands(&self) -> usize {
        1
    }

    /// An intrinsic read holds no compile-time register.
    fn trailing_registers(&self, ctx: &Context) -> Option<usize> {
        self.gap(ctx)
            .map(|gap| registers_held(&gap.param_args))
            .or_else(|| self.intrinsic(ctx).map(|_| 0))
    }
}

#[op_interface_impl]
impl SideEffects for IndexGetOp {
    fn has_self_side_effects(&self, _ctx: &Context) -> bool {
        true
    }
}

/// IG1: the read carries exactly one of its checked call and its
/// intrinsic. IG2: it reads its base at one index. IG3: an intrinsic read
/// does not raise. SC1 to SC3 check the checked call.
impl Verify for IndexGetOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let (gap, intrinsic) = (self.gap(ctx), self.intrinsic(ctx));
        if gap.is_some() == intrinsic.is_some() {
            return verify_err!(
                self.loc(ctx),
                "`mojito.index_get` carries exactly one of its `mojito_subscript_call` and its `mojito_subscript_intrinsic`"
            );
        }
        let Some(operands) = self.call_operands(ctx) else {
            return Ok(());
        };
        if operands.arguments.len() != 1 {
            return verify_err!(
                self.loc(ctx),
                "`mojito.index_get` reads its base at one index, not {}",
                operands.arguments.len()
            );
        }
        if intrinsic.is_some() && self.raises(ctx) {
            return verify_err!(self.loc(ctx), "an intrinsic `mojito.index_get` raises");
        }
        gap.map_or(Ok(()), |gap| verify_gap(self, ctx, &gap))
    }
}

/// `mojito.index_multi`: the element its index operands select of its
/// object, operand 0, through the accessor its `mojito_subscript_call`
/// names.
#[pliron_op(name = "mojito.index_multi", format, interfaces = [NRegionsInterface<0>])]
pub struct IndexMultiOp;

impl IndexMultiOp {
    /// A read of `operands[0]` at the rest, the error slot and
    /// compile-time registers after them, with `results`, carrying `gap`.
    pub fn new(
        ctx: &mut Context,
        gap: SubscriptCallAttr,
        operands: Vec<Value>,
        results: Vec<TypeHandle>,
    ) -> Self {
        let op: Self = new_op(ctx, results, operands, 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_SUBSCRIPT_CALL.clone(), gap);
        op
    }

    /// The checked call through the accessor.
    pub fn gap(&self, ctx: &Context) -> Option<SubscriptCallAttr> {
        gap(ctx, self.get_operation())
    }
}

#[op_interface_impl]
impl RaiseEdgeInterface for IndexMultiOp {
    fn leading_operands(&self) -> usize {
        1
    }

    fn trailing_registers(&self, ctx: &Context) -> Option<usize> {
        self.gap(ctx).map(|gap| registers_held(&gap.param_args))
    }
}

#[op_interface_impl]
impl SideEffects for IndexMultiOp {
    fn has_self_side_effects(&self, _ctx: &Context) -> bool {
        true
    }
}

/// SC0: the read carries its checked call, which SC1 to SC3 check.
impl Verify for IndexMultiOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(gap) = self.gap(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.index_multi` carries its `mojito_subscript_call`"
            );
        };
        verify_gap(self, ctx, &gap)
    }
}

/// `mojito.index_multi_set`: store a value into its receiver, operand 0,
/// at its indexes, through the `__setitem__` its `mojito_subscript_call`
/// names. The value is among the indexes at its `mojito_value_slot`, or
/// last; the store returns nothing but its raise flag when it raises.
#[pliron_op(name = "mojito.index_multi_set", format, interfaces = [NRegionsInterface<0>])]
pub struct IndexMultiSetOp;

impl IndexMultiSetOp {
    /// A store into `operands[0]` of the rest, placed with the value at
    /// `value_slot`, the error slot and compile-time registers after them,
    /// with `results`, carrying `gap`.
    pub fn new(
        ctx: &mut Context,
        gap: SubscriptCallAttr,
        value_slot: Option<ValueSlotAttr>,
        operands: Vec<Value>,
        results: Vec<TypeHandle>,
    ) -> Self {
        let op: Self = new_op(ctx, results, operands, 0);
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_MOJITO_SUBSCRIPT_CALL.clone(), gap);
        if let Some(value_slot) = value_slot {
            attributes.set(ATTR_KEY_MOJITO_VALUE_SLOT.clone(), value_slot);
        }
        op
    }

    /// The checked call through the setter.
    pub fn gap(&self, ctx: &Context) -> Option<SubscriptCallAttr> {
        gap(ctx, self.get_operation())
    }

    /// The position of the value among the placed operands, when an index
    /// follows it.
    pub fn value_slot(&self, ctx: &Context) -> Option<usize> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<ValueSlotAttr>(&ATTR_KEY_MOJITO_VALUE_SLOT)
            .map(|slot| slot.slot as usize)
    }
}

#[op_interface_impl]
impl RaiseEdgeInterface for IndexMultiSetOp {
    fn leading_operands(&self) -> usize {
        1
    }

    fn trailing_registers(&self, ctx: &Context) -> Option<usize> {
        self.gap(ctx).map(|gap| registers_held(&gap.param_args))
    }

    fn value_results(&self) -> usize {
        0
    }
}

#[op_interface_impl]
impl SideEffects for IndexMultiSetOp {
    fn has_self_side_effects(&self, _ctx: &Context) -> bool {
        true
    }
}

/// SC0: the store carries its checked call, which SC1 to SC3 check. MS1:
/// it passes its value, and a `mojito_value_slot` names a position an
/// index follows.
impl Verify for IndexMultiSetOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(gap) = self.gap(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.index_multi_set` carries its `mojito_subscript_call`"
            );
        };
        let Some(operands) = self.call_operands(ctx) else {
            return Ok(());
        };
        let placed = operands.arguments.len();
        if placed == 0 {
            return verify_err!(self.loc(ctx), "`mojito.index_multi_set` passes no value");
        }
        if let Some(slot) = self.value_slot(ctx)
            && slot + 1 >= placed
        {
            return verify_err!(
                self.loc(ctx),
                "`mojito.index_multi_set` places its value at {slot}, which no index of its {} follows",
                placed - 1
            );
        }
        verify_gap(self, ctx, &gap)
    }
}

/// `mojito.pointer_destroy`: the death of the element at its index
/// operand of the compiler-private `Pointer` storage its operand 0
/// addresses, running the `__deinit__` its `callee` names, if any.
#[pliron_op(
    name = "mojito.pointer_destroy",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct PointerDestroyOp;

impl PointerDestroyOp {
    /// The death of `pointer`'s element `element` at `index`, running
    /// `destructor`, typed `result`.
    pub fn new(
        ctx: &mut Context,
        pointer: Value,
        index: Value,
        element: TypeHandle,
        destructor: Option<FuncSymbolAttr>,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![pointer, index], 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_ELEMENT.clone(), TypeAttr::new(element));
        set_member(ctx, op.get_operation(), destructor);
        op
    }

    /// The type of the element the op destroys.
    pub fn element(&self, ctx: &Context) -> Option<TypeHandle> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TypeAttr>(&ATTR_KEY_ELEMENT)
            .map(|element| element.get_type(ctx))
    }

    /// The `__deinit__` the op runs.
    pub fn destructor(&self, ctx: &Context) -> Option<FuncSymbolAttr> {
        member(ctx, self.get_operation())
    }
}

#[op_interface_impl]
impl SideEffects for PointerDestroyOp {
    fn has_self_side_effects(&self, _ctx: &Context) -> bool {
        true
    }
}

/// PD1: the op carries its element type. PD2: its operand 0 is a mutable
/// `Pointer` or `!lit.ref` of that element, as `LowerLIT` lowers both.
/// PD3: its index is an `Int`, and its result `None`. PD4: its member, as
/// a lifecycle op's ([`verify_member`]).
impl Verify for PointerDestroyOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_member(ctx, self.get_operation())?;
        let Some(element) = self.element(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_destroy` carries its `element` type"
            );
        };
        let op = self.get_operation().deref(ctx);
        let address = op.get_operand(0).get_type(ctx);
        let index = op.get_operand(1).get_type(ctx);
        let result = op.get_result(0).get_type(ctx);
        drop(op);
        if !mutable_storage_of(ctx, address, element) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_destroy` destroys a {} through a mutable `Pointer` or `!lit.ref` of it, not {}",
                element.disp(ctx),
                address.disp(ctx)
            );
        }
        if import_type(ctx, &Ty::int()).ok() != Some(index)
            || import_type(ctx, &Ty::none()).ok() != Some(result)
        {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_destroy` takes an `Int` index and yields `None`, not {} and {}",
                index.disp(ctx),
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// The checked call a subscript op `op` carries.
fn gap(ctx: &Context, op: Ptr<Operation>) -> Option<SubscriptCallAttr> {
    op.deref(ctx)
        .attributes
        .get::<SubscriptCallAttr>(&ATTR_KEY_MOJITO_SUBSCRIPT_CALL)
        .cloned()
}

/// SC1: a subscript's `param_decls` is a `!kgen.generator`. SC2: its
/// `reference_result` is a `!lit.ref`. SC3: each positional argument
/// names one of the operands it passes.
fn verify_gap(op: &dyn RaiseEdgeInterface, ctx: &Context, gap: &SubscriptCallAttr) -> Result<()> {
    let name = op_name(ctx, op.get_operation());
    if read::<GeneratorType>(ctx, gap.param_decls).is_none() {
        return verify_err!(
            op.loc(ctx),
            "`{name}`'s `param_decls` is a `!kgen.generator`"
        );
    }
    if let OptionalType::Some(reference) = gap.reference_result
        && read::<RefType>(ctx, reference).is_none()
    {
        return verify_err!(
            op.loc(ctx),
            "`{name}`'s `reference_result` is a `!lit.ref`, not {}",
            reference.disp(ctx)
        );
    }
    let passed = op
        .call_operands(ctx)
        .map_or(0, |operands| operands.arguments.len());
    if let Some(position) = gap
        .arguments
        .iter()
        .find_map(|argument| match argument.source {
            PayloadArgumentSource::Positional(position) if position as usize >= passed => {
                Some(position)
            }
            _ => None,
        })
    {
        return verify_err!(
            op.loc(ctx),
            "`{name}` binds positional argument {position} but passes {passed} arguments"
        );
    }
    Ok(())
}

/// Whether `address` is a `Pointer` or `!lit.ref` not known immutable,
/// addressing `element` as `LowerLIT` lowers both, as MIR's storage
/// destroy reads it.
fn mutable_storage_of(ctx: &Context, address: TypeHandle, element: TypeHandle) -> bool {
    let params = ParamContext::detached();
    let (Ok(address), Ok(element)) = (
        export_type(ctx, &params, address),
        export_type(ctx, &params, element),
    ) else {
        return false;
    };
    let reference = match address.kind() {
        TyKind::Ref(reference) => Some(reference.clone()),
        kind => kind.pointer_lit_ref(),
    };
    reference.is_some_and(|reference| {
        reference.mutability != Mutability::Immutable
            && mojito_mir::mir::verify::accessible_as(&reference.referent, &element)
    })
}

#[cfg(test)]
mod tests;
