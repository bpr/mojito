//! Upstream KGEN's call ops (`KGENOps.td`) and their typed callees.
//!
//! `kgen.call` calls a function symbol ([`FuncSymbolAttr`]),
//! `kgen.call_indirect` a callable value, and `kgen.call_param`, a call
//! through a trait bound, the witness its callee names
//! ([`GetWitnessAttr`]).
//!
//! A call's results are its raise flag, when it raises, and then its
//! value, as upstream's throwing call returns its "did throw" flag first
//! (`emitCallControlFlow`). Its operands are, in order:
//!
//! - the callee value of a `kgen.call_indirect`, or the receiver of a
//!   `kgen.call_param` or a `mojito.call_method` ([`crate::mojito::call`]);
//! - the arguments;
//! - the error slot's address when it raises, where upstream passes the
//!   callee's `__error__`;
//! - the result slot's address when a `kgen.call` returns `None` from a
//!   callee whose signature takes a `byref_result` input
//!   ([`crate::kgen::decl::passes_byref_result`]), where upstream passes
//!   the callee's `out` argument;
//! - the root slot of each captured-owner access the call records
//!   ([`CapturesAttr`]), in its order, as `mojito.loans_establish` names
//!   its slots ([`crate::mojito::loan`]).
//!
//! A call's compile-time arguments are attributes alone, its callee's
//! ([`verify_attribute_arguments`]).
//!
//! [`RaiseEdgeInterface`] splits the operands so and checks the raise
//! edge: the error region MIR's `verify_error_region` requires after a
//! raising call, which upstream's `emitCallControlFlow` builds.
//! [`verify_symbol_uses`] checks each `kgen.call`'s callee and each
//! `mojito.closure_make`'s function against the generator the module
//! defines for it or the declaration its linked package holds, and each
//! nominal `kgen.struct_create` against the struct the module or that
//! package declares for it, as MLIR's symbol-use verification does.
//! [`verify`] holds a call to its callee: the op's own verifier to the
//! signature that types the callee, and the symbol uses to its declaration.

use std::collections::HashSet;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::builtin::attributes::TypeAttr;
use pliron::builtin::op_interfaces::{NRegionsInterface, SingleBlockRegionInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::common_traits::{Named, Verify};
use pliron::context::{Context, Ptr};
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, op_interface,
    op_interface_impl, pliron_attr, pliron_op,
};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ir::fold::calls_directly;
use mojito_ir::{Const, MirWitness};
use mojito_types::symbol_ref::SymbolRef;

use super::constant::{ParamConstantOp, export_constant};
use super::decl::{import_declaration, passes_byref_result};
use super::module::linked_package;
use super::ops::{ExternGeneratorOp, FuncOp, GeneratorOp, Signature};
use super::pog::{OptionalNumber, OptionalType};
use super::types::{FuncType, GeneratorType, NoneType, PointerType};
use crate::export::{Packages, export_declarations, export_type_declarations};
use crate::fold::{Canonicalize, FoldAdaptor, defined_by};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::{IfOp, is_condition, new_op};
use crate::lit::origin::OriginPayload;
use crate::lit::types::RefType;
use crate::mojito::ATTR_KEY_MOJITO_DECLARATION;
use crate::mojito::aggregate::ClosureMakeOp;
use crate::mojito::call::{
    ATTR_KEY_MOJITO_CALL, ATTR_KEY_MOJITO_CALL_INDIRECT, ATTR_KEY_MOJITO_CALL_PARAM, CallAttr,
    CallIndirectAttr, CallParamAttr, CapturesAttr, PayloadParamArg, PayloadResultAdapter, captures,
    set_captures, spread_position,
};
use crate::mojito::constant::SourceSitesAttr;
use crate::mojito::slot::is_slot;
use crate::mojito::slot::verify::verify_place_uses;
use crate::types::{ExportContext, export_type};
use crate::types::{PayloadTyArg, read};

pub(crate) use verify::verify_call_method;

pliron::dict_key!(
    /// The key of a `kgen.call`'s callee ([`FuncSymbolAttr`]).
    ATTR_KEY_CALLEE,
    "callee"
);

/// `kgen.func_symbol<symbol, [arguments] : signature>`: upstream's
/// `FuncSymbolGenerator`, a function symbol and the compile-time arguments
/// bound to it, typed by the callee's `!kgen.generator`.
///
/// The symbol is MIR's string (the note's §Gaps, "Symbol names"), and the
/// arguments are the call's `instantiated_args`. The type is the callee's
/// declared signature, where upstream's is the signature its arguments
/// instantiate.
#[pliron_attr(
    name = "kgen.func_symbol",
    format = "`<` $symbol `, [` vec($arguments, CharSpace(`,`)) `] : ` $signature `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct FuncSymbolAttr {
    pub symbol: String,
    pub arguments: Vec<PayloadTyArg>,
    pub signature: TypeHandle,
}

#[attr_interface_impl]
impl TypedAttrInterface for FuncSymbolAttr {
    fn get_type(&self, _ctx: &Context) -> TypeHandle {
        self.signature
    }
}

/// A call op's operands, split as [the module docs](self) lay them out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallOperands {
    /// The callee value or the receiver, for the forms that lead with one.
    pub leading: Option<Value>,
    pub arguments: Vec<Value>,
    pub error_slot: Option<Value>,
    /// The address of the storage the callee's `byref_result` input
    /// initializes.
    pub result_slot: Option<Value>,
    /// The compile-time arguments' run-time registers.
    pub registers: Vec<Value>,
    /// The root slot of each captured-owner access.
    pub captures: Vec<Value>,
}

/// Upstream's `KGEN_CallOpInterface`: a call of a callee symbol with its
/// arguments. `prepInline` is not ported, as nothing here inlines.
#[op_interface]
pub trait CallOpInterface {
    /// The callee and the compile-time arguments bound to it.
    fn callee(&self, ctx: &Context) -> Option<FuncSymbolAttr>;

    /// The run-time arguments passed to the callee.
    fn arguments(&self, ctx: &Context) -> Vec<Value>;

    fn verify(_op: &dyn Op, _ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// A call that may raise: its results are its raise flag, when it raises,
/// then its value, and its operands hold the error slot after the
/// arguments ([the module docs](self)).
#[op_interface]
pub trait RaiseEdgeInterface {
    /// How many operands lead the arguments: one callee value or receiver,
    /// or none.
    fn leading_operands(&self, ctx: &Context) -> usize;

    /// How many compile-time registers trail the operands; `None` when the
    /// op lacks the gap attribute that says.
    fn trailing_registers(&self, ctx: &Context) -> Option<usize>;

    /// How many captured-owner root slots trail the compile-time
    /// registers: one per access the op's [`CapturesAttr`] records.
    fn trailing_captures(&self, ctx: &Context) -> usize {
        captures(ctx, self.get_operation()).map_or(0, |captures| captures.accesses.len())
    }

    /// How many values the op returns after its raise flag.
    fn value_results(&self) -> usize {
        1
    }

    /// Whether a result slot follows the error slot.
    fn passes_result_slot(&self, _ctx: &Context) -> bool {
        false
    }

    /// Whether the op raises: it returns its raise flag before its values.
    fn raises(&self, ctx: &Context) -> bool {
        self.get_operation().deref(ctx).get_num_results() == self.value_results() + 1
    }

    /// The operands, split; `None` when they are too few for the shape.
    fn call_operands(&self, ctx: &Context) -> Option<CallOperands> {
        let raising = self.raises(ctx);
        let op = self.get_operation().deref(ctx);
        let operands: Vec<Value> = op.operands().collect();
        let leading = self.leading_operands(ctx);
        let registers = self.trailing_registers(ctx)?;
        let captured = self.trailing_captures(ctx);
        let trailing = registers + captured;
        let result = self.passes_result_slot(ctx);
        let fixed = leading + usize::from(raising) + usize::from(result) + trailing;
        if operands.len() < fixed {
            return None;
        }
        let arguments_end = operands.len() - trailing - usize::from(result) - usize::from(raising);
        let result_at = arguments_end + usize::from(raising);
        let captures_at = operands.len() - captured;
        Some(CallOperands {
            leading: (leading == 1).then(|| operands[0]),
            arguments: operands[leading..arguments_end].to_vec(),
            error_slot: raising.then(|| operands[arguments_end]),
            result_slot: result.then(|| operands[result_at]),
            registers: operands[captures_at - registers..captures_at].to_vec(),
            captures: operands[captures_at..].to_vec(),
        })
    }

    /// The flag that is true when the call raised.
    fn raise_flag(&self, ctx: &Context) -> Option<Value> {
        self.raises(ctx)
            .then(|| self.get_operation().deref(ctx).get_result(0))
    }

    /// The value the call returns.
    fn value_result(&self, ctx: &Context) -> Option<Value> {
        if self.value_results() == 0 {
            return None;
        }
        let op = self.get_operation().deref(ctx);
        op.get_num_results()
            .checked_sub(1)
            .map(|index| op.get_result(index))
    }

    /// The error slot's address, which the call writes its error into when
    /// it raises.
    fn error_slot(&self, ctx: &Context) -> Option<Value> {
        self.call_operands(ctx)
            .and_then(|operands| operands.error_slot)
    }

    fn verify(op: &dyn Op, ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        verify_raise_edge(ctx, op)
    }
}

/// `kgen.call`: call the function symbol `callee` names with its
/// compile-time arguments bound. Its gap attribute is `mojito_call`
/// ([`CallAttr`]).
#[pliron_op(name = "kgen.call", format, interfaces = [NRegionsInterface<0>])]
pub struct CallOp;

impl CallOp {
    /// A call of `callee` over `operands` with `results`, carrying `gap`.
    pub fn new(
        ctx: &mut Context,
        callee: FuncSymbolAttr,
        gap: CallAttr,
        operands: Vec<Value>,
        results: Vec<TypeHandle>,
    ) -> Self {
        let op: Self = new_op(ctx, results, operands, 0);
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_CALLEE.clone(), callee);
        attributes.set(ATTR_KEY_MOJITO_CALL.clone(), gap);
        op
    }

    /// What the call keeps beyond upstream's slots.
    pub fn gap(&self, ctx: &Context) -> Option<CallAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<CallAttr>(&ATTR_KEY_MOJITO_CALL)
            .cloned()
    }

    /// Call `callee` instead, carrying `gap`, as upstream's elaborator
    /// rewrites a call of a generator to its instance's symbol
    /// (`concretizeCallee`).
    pub fn set_callee(&self, ctx: &Context, callee: FuncSymbolAttr, gap: CallAttr) {
        let attributes = &mut self.get_operation().deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_CALLEE.clone(), callee);
        attributes.set(ATTR_KEY_MOJITO_CALL.clone(), gap);
    }

    /// Pass no argument at the ascending `positions`, the callee, now typed
    /// `signature`, taking none there. The call's `spread` follows its
    /// argument, or leaves with it.
    pub fn drop_arguments(&self, ctx: &Context, positions: &[usize], signature: TypeHandle) {
        let op = self.get_operation();
        for &position in positions.iter().rev() {
            Operation::remove_operand(op, ctx, position);
        }
        let attributes = &mut op.deref_mut(ctx).attributes;
        if let Some(mut callee) = attributes.get::<FuncSymbolAttr>(&ATTR_KEY_CALLEE).cloned() {
            callee.signature = signature;
            attributes.set(ATTR_KEY_CALLEE.clone(), callee);
        }
        let gap = attributes.get::<CallAttr>(&ATTR_KEY_MOJITO_CALL).cloned();
        if let Some(mut gap) = gap
            && let OptionalNumber::Some(spread) = gap.spread
        {
            let below = positions
                .iter()
                .filter(|position| **position < spread as usize)
                .count();
            gap.spread = if positions.contains(&(spread as usize)) {
                OptionalNumber::Absent
            } else {
                OptionalNumber::Some(spread - below as u32)
            };
            attributes.set(ATTR_KEY_MOJITO_CALL.clone(), gap);
        }
    }
}

#[op_interface_impl]
impl CallOpInterface for CallOp {
    fn callee(&self, ctx: &Context) -> Option<FuncSymbolAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<FuncSymbolAttr>(&ATTR_KEY_CALLEE)
            .cloned()
    }

    fn arguments(&self, ctx: &Context) -> Vec<Value> {
        self.call_operands(ctx)
            .map_or_else(Vec::new, |operands| operands.arguments)
    }
}

#[op_interface_impl]
impl RaiseEdgeInterface for CallOp {
    fn leading_operands(&self, _ctx: &Context) -> usize {
        0
    }

    fn passes_result_slot(&self, ctx: &Context) -> bool {
        let returns_none = self
            .value_result(ctx)
            .is_some_and(|value| read::<NoneType>(ctx, value.get_type(ctx)).is_some());
        returns_none
            && self
                .callee(ctx)
                .is_some_and(|callee| passes_byref_result(ctx, callee.signature))
    }

    fn trailing_registers(&self, ctx: &Context) -> Option<usize> {
        self.gap(ctx).map(|gap| registers_held(&gap.param_args))
    }
}

impl Verify for CallOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(callee) = self.callee(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call` requires a `kgen.func_symbol` callee"
            );
        };
        let Some(generator) = read::<GeneratorType>(ctx, callee.signature)
            .filter(|generator| read::<FuncType>(ctx, generator.body).is_some())
        else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call`'s callee `{}` is typed by a `!kgen.generator` over a `!kgen.func`, not {}",
                callee.symbol,
                callee.signature.disp(ctx)
            );
        };
        if callee.arguments.len() != generator.inputs.len() {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call` of `{}` carries {} of its {} compile-time arguments",
                callee.symbol,
                callee.arguments.len(),
                generator.inputs.len()
            );
        }
        if let Some(index) = callee.arguments.iter().position(|argument| {
            matches!(argument, PayloadTyArg::Origin { origin, .. }
                if *origin.get(ctx) == OriginPayload::Unbound)
        }) {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call` of `{}` leaves its compile-time argument #{index} a placeholder (origin_unbound)",
                callee.symbol
            );
        }
        let Some(gap) = self.gap(ctx) else {
            return verify_err!(self.loc(ctx), "`kgen.call` carries its `mojito_call`");
        };
        verify_attribute_arguments(ctx, self, &callee.symbol, &gap.param_args)?;
        verify_spread(self, ctx, spread_position(&gap.spread))?;
        verify::verify_call(ctx, *self, &callee, &gap)
    }
}

/// `kgen.call_indirect`: call the callable value operand 0 holds, a
/// `!kgen.func` or a generic one's `!kgen.generator`. Its gap attribute is
/// `mojito_call_indirect` ([`CallIndirectAttr`]): MIR binds a generic
/// value's parameters on the call, where upstream binds them first with
/// `lit.bind_params`.
#[pliron_op(name = "kgen.call_indirect", format, interfaces = [NRegionsInterface<0>])]
pub struct CallIndirectOp;

impl CallIndirectOp {
    /// A call of the value `operands[0]` over the rest with `results`,
    /// carrying `gap`.
    pub fn new(
        ctx: &mut Context,
        gap: CallIndirectAttr,
        operands: Vec<Value>,
        results: Vec<TypeHandle>,
    ) -> Self {
        let op: Self = new_op(ctx, results, operands, 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_CALL_INDIRECT.clone(), gap);
        op
    }

    /// What the call keeps beyond upstream's slots.
    pub fn gap(&self, ctx: &Context) -> Option<CallIndirectAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<CallIndirectAttr>(&ATTR_KEY_MOJITO_CALL_INDIRECT)
            .cloned()
    }

    /// Set what the call keeps beyond upstream's slots to `gap`.
    pub fn set_gap(&self, ctx: &Context, gap: CallIndirectAttr) {
        self.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_CALL_INDIRECT.clone(), gap);
    }

    /// Replace the call with the `kgen.call` of `callee` carrying `gap`,
    /// over every operand but the callee value, as upstream emits a call
    /// through a compile-time callee as that callee's `kgen.call`
    /// (`UncheckedCallEmission.cpp:2038`) and its elaborator concretizes
    /// the callee (`concretizeCallee`): its results are the call's, with
    /// their types, names, and readers, at the call's location.
    pub fn replace_with_call(
        &self,
        ctx: &mut Context,
        callee: FuncSymbolAttr,
        gap: CallAttr,
    ) -> CallOp {
        let op = self.get_operation();
        let (arguments, results, loc) = {
            let op = op.deref(ctx);
            let arguments = op.operands().skip(1).collect();
            (
                arguments,
                op.results().collect::<Vec<_>>(),
                op.loc().clone(),
            )
        };
        let types = results.iter().map(|result| result.get_type(ctx)).collect();
        let call = CallOp::new(ctx, callee, gap, arguments, types);
        let made = call.get_operation();
        made.deref_mut(ctx).set_loc(loc);
        if let Some(captures) = captures(ctx, op) {
            set_captures(ctx, made, captures);
        }
        SourceSitesAttr::pass_call_site(ctx, op, made);
        made.insert_before(ctx, op);
        for (index, result) in results.iter().enumerate() {
            let direct = made.deref(ctx).get_result(index);
            direct.set_name(ctx, result.given_name(ctx));
            result.replace_all_uses_with(ctx, &direct);
        }
        Operation::erase(op, ctx);
        call
    }
}

/// `CallParamOp::canonicalize` and `CallIndirectOp::canonicalize`: a call
/// through a value known to hold a function of the module is a `kgen.call` of
/// it, when that binds the operands alike
/// ([`calls_directly`]).
impl Canonicalize for CallIndirectOp {
    fn canonicalize(&self, ctx: &mut Context, adaptor: &FoldAdaptor<'_>) -> Result<bool> {
        let (Some(gap), Some(operands)) = (self.gap(ctx), self.call_operands(ctx)) else {
            return Ok(false);
        };
        let plain = gap.param_args.is_empty()
            && gap.instantiated_args.is_empty()
            && gap.spread == OptionalNumber::Absent;
        let Some(callee) = operands.leading.filter(|_| plain) else {
            return Ok(false);
        };
        let Some(symbol) = known_function(ctx, adaptor, callee) else {
            return Ok(false);
        };
        let (Some(function), Some(contract)) =
            (adaptor.callee(ctx, &symbol)?, adaptor.ty(ctx, callee))
        else {
            return Ok(false);
        };
        // A direct call passes a `byref_result` input its result's storage,
        // which an indirect one does not name.
        let signature = function.signature;
        if !calls_directly(&function.declaration, &contract, 0)
            || passes_byref_result(ctx, signature)
        {
            return Ok(false);
        }
        let callee = FuncSymbolAttr {
            symbol,
            arguments: Vec::new(),
            signature,
        };
        let gap = CallAttr {
            receiver: OptionalType::Absent,
            spread: OptionalNumber::Absent,
            param_args: Vec::new(),
        };
        self.replace_with_call(ctx, callee, gap);
        Ok(true)
    }
}

#[op_interface_impl]
impl RaiseEdgeInterface for CallIndirectOp {
    fn leading_operands(&self, _ctx: &Context) -> usize {
        1
    }

    fn trailing_registers(&self, ctx: &Context) -> Option<usize> {
        self.gap(ctx).map(|gap| registers_held(&gap.param_args))
    }
}

impl Verify for CallIndirectOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        if op.get_num_operands() == 0 {
            return verify_err!(self.loc(ctx), "`kgen.call_indirect` takes its callee first");
        }
        let callee = op.get_operand(0).get_type(ctx);
        drop(op);
        let generator = read::<GeneratorType>(ctx, callee);
        let callable = match &generator {
            Some(generator) => read::<FuncType>(ctx, generator.body).is_some(),
            None => read::<FuncType>(ctx, callee).is_some(),
        };
        if !callable {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call_indirect`'s callee is a `!kgen.func` or a `!kgen.generator` over one, not {}",
                callee.disp(ctx)
            );
        }
        let Some(gap) = self.gap(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call_indirect` carries its `mojito_call_indirect`"
            );
        };
        verify_attribute_arguments(ctx, self, "kgen.call_indirect", &gap.param_args)?;
        let Some(declared) = read::<GeneratorType>(ctx, gap.param_decls) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call_indirect`'s `param_decls` is a `!kgen.generator`"
            );
        };
        if let Some(generator) = &generator {
            let contract = match gap.instantiated_contract {
                OptionalType::Some(contract) => Some(contract),
                OptionalType::Absent => None,
            };
            if contract.is_none_or(|contract| read::<FuncType>(ctx, contract).is_none()) {
                return verify_err!(
                    self.loc(ctx),
                    "a `kgen.call_indirect` through a generic callable carries its instantiated `!kgen.func`"
                );
            }
            if gap.instantiated_args.len() != generator.inputs.len() {
                return verify_err!(
                    self.loc(ctx),
                    "a `kgen.call_indirect` through a generic callable carries {} of its {} compile-time arguments",
                    gap.instantiated_args.len(),
                    generator.inputs.len()
                );
            }
            if declared.inputs != generator.inputs
                || declared.params != generator.params
                || declared.decls != generator.decls
            {
                return verify_err!(
                    self.loc(ctx),
                    "indirect-call compile-time parameter metadata does not match its callable contract"
                );
            }
        } else {
            if gap.instantiated_contract != OptionalType::Absent
                || !gap.instantiated_args.is_empty()
            {
                return verify_err!(
                    self.loc(ctx),
                    "nongeneric `kgen.call_indirect` carries generic instantiation metadata"
                );
            }
            if !declared.inputs.is_empty() {
                return verify_err!(
                    self.loc(ctx),
                    "nongeneric `kgen.call_indirect` carries compile-time parameter metadata"
                );
            }
        }
        verify_spread(self, ctx, spread_position(&gap.spread))?;
        verify::verify_call_indirect(ctx, *self, &gap)
    }
}

/// `#kgen.get_witness<type, trait, "name"> : signature`: upstream's
/// `GetWitnessAttr`, the entry `name` of the table recording `type`'s
/// conformance to `trait`, typed by the requirement's `!kgen.generator`.
///
/// The trait and the entry are MIR's strings (the note's §Gaps, "Symbol
/// names"): the entry is the requirement's dispatch symbol, which names
/// it among the trait's overloads as upstream's witness name does.
#[pliron_attr(
    name = "kgen.get_witness",
    format = "`<` $type_value `, ` $trait_symbol `, ` $witness_name ` : ` $signature `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct GetWitnessAttr {
    pub type_value: TypeHandle,
    pub trait_symbol: String,
    pub witness_name: String,
    pub signature: TypeHandle,
}

impl GetWitnessAttr {
    /// The MIR witness the attribute stands for, its type exported under
    /// `params`.
    ///
    /// # Errors
    ///
    /// A type that does not export.
    pub fn export(&self, ctx: &Context, params: &ExportContext) -> Result<MirWitness> {
        Ok(MirWitness {
            ty: export_type(ctx, params, self.type_value)?,
            trait_name: self.trait_symbol.clone(),
            requirement: SymbolRef::new(self.witness_name.as_str()),
        })
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for GetWitnessAttr {
    fn get_type(&self, _ctx: &Context) -> TypeHandle {
        self.signature
    }
}

/// `kgen.call_param`: call the requirement its `callee`, a
/// `#kgen.get_witness`, names on the receiver, operand 0, as upstream
/// calls through a trait bound; an initializer's witness (`T()`,
/// `T(copy=x)`) takes no receiver, its `out self` the result. Its gap
/// attribute is `mojito_call_param` ([`CallParamAttr`]), which says
/// whether operand 0 is the receiver.
#[pliron_op(name = "kgen.call_param", format, interfaces = [NRegionsInterface<0>])]
pub struct CallParamOp;

impl CallParamOp {
    /// A call of `callee` over `operands`, the receiver first where `gap`
    /// says, with `results`, carrying `gap`.
    pub fn new(
        ctx: &mut Context,
        callee: GetWitnessAttr,
        gap: CallParamAttr,
        operands: Vec<Value>,
        results: Vec<TypeHandle>,
    ) -> Self {
        let op: Self = new_op(ctx, results, operands, 0);
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_CALLEE.clone(), callee);
        attributes.set(ATTR_KEY_MOJITO_CALL_PARAM.clone(), gap);
        op
    }

    /// The witness the call calls.
    pub fn callee(&self, ctx: &Context) -> Option<GetWitnessAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<GetWitnessAttr>(&ATTR_KEY_CALLEE)
            .cloned()
    }

    /// Call the witness of `type_value` instead, as upstream's elaborator
    /// concretizes the `#kgen.get_witness` type in place.
    pub fn set_callee_type(&self, ctx: &Context, type_value: TypeHandle) {
        let attributes = &mut self.get_operation().deref_mut(ctx).attributes;
        if let Some(mut callee) = attributes.get::<GetWitnessAttr>(&ATTR_KEY_CALLEE).cloned() {
            callee.type_value = type_value;
            attributes.set(ATTR_KEY_CALLEE.clone(), callee);
        }
    }

    /// What the call keeps beyond upstream's slots.
    pub fn gap(&self, ctx: &Context) -> Option<CallParamAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<CallParamAttr>(&ATTR_KEY_MOJITO_CALL_PARAM)
            .cloned()
    }
}

#[op_interface_impl]
impl RaiseEdgeInterface for CallParamOp {
    fn leading_operands(&self, ctx: &Context) -> usize {
        self.gap(ctx).map_or(1, |gap| usize::from(gap.receiver))
    }

    fn trailing_registers(&self, ctx: &Context) -> Option<usize> {
        self.gap(ctx).map(|gap| registers_held(&gap.param_args))
    }
}

impl Verify for CallParamOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(callee) = self.callee(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call_param` requires a `kgen.get_witness` callee"
            );
        };
        if read::<GeneratorType>(ctx, callee.signature)
            .is_none_or(|generator| read::<FuncType>(ctx, generator.body).is_none())
        {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call_param`'s witness `{}` is typed by a `!kgen.generator` over a `!kgen.func`, not {}",
                callee.witness_name,
                callee.signature.disp(ctx)
            );
        }
        let Some(gap) = self.gap(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call_param` carries its `mojito_call_param`"
            );
        };
        if !gap.receiver
            && mojito_symbol::symbol::requirement_method(&callee.witness_name) != "__init__"
        {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call_param` of `{}` takes its receiver first: only an initializer's witness takes none",
                callee.witness_name
            );
        }
        verify_attribute_arguments(ctx, self, &callee.witness_name, &gap.param_args)?;
        if read::<GeneratorType>(ctx, gap.param_decls).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`kgen.call_param`'s `param_decls` is a `!kgen.generator`"
            );
        }
        let value = self.value_result(ctx).map(|value| value.get_type(ctx));
        if gap.refresult && value.is_none_or(|ty| read::<RefType>(ctx, ty).is_none()) {
            return verify_err!(
                self.loc(ctx),
                "witness-call reference ABI does not match its destination type: a `refresult` call returns a `!lit.ref`"
            );
        }
        let next = mojito_symbol::symbol::requirement_method(&callee.witness_name) == "__next__";
        if matches!(
            gap.result_adapter,
            PayloadResultAdapter::CopyIteratorReference(_)
        ) && (!next || gap.refresult)
        {
            return verify_err!(
                self.loc(ctx),
                "copy-reference result adapter is not attached to a value-yielding __next__ call"
            );
        }
        verify_spread(self, ctx, spread_position(&gap.spread))?;
        verify::verify_call_param(ctx, *self, &callee, &gap)
    }
}

/// Check every `kgen.call` and `mojito.closure_make` beneath `module`
/// against the symbols it defines or links, as MLIR's symbol-use
/// verification resolves a symbol through the table that defines it.
///
/// A callee the module defines (a generator or extern generator whose MIR
/// symbol it is) has that op's `funcTypeGenerator` as its type, and a
/// `kgen.func` its `mojito_declaration`, the declaration a call is typed
/// by, or its own signature when undeclared. A callee
/// it does not define is looked up in the package its link dependencies
/// name, resolved through `packages`, and has the generator type that
/// package's declaration signs ([`crate::kgen::decl::import_declaration`]),
/// as MIR's verifier reads it through `Declarations::imported`. A
/// nominal struct creation is judged against its struct's declaration, the
/// module's or the package's
/// ([`crate::kgen::aggregate::verify_struct_creations`]). Each call is held
/// to its callee's declaration too ([`verify::verify_call_uses`]), and each
/// place to its struct's and its function's, with each copy, move, and
/// death to the member its type's struct records
/// ([`crate::mojito::slot::verify::verify_place_uses`]).
pub fn verify_symbol_uses(ctx: &Context, module: ModuleOp, packages: Packages<'_>) -> Result<()> {
    let block = module.get_body(ctx, 0);
    let mut defined = std::collections::HashMap::new();
    for op in block.deref(ctx).iter(ctx) {
        if Operation::is_op::<GeneratorOp>(op, ctx)
            || Operation::is_op::<ExternGeneratorOp>(op, ctx)
        {
            let signature = Signature::of(ctx, op)?;
            defined.insert(signature.symbol, signature.func_type_generator);
        } else if Operation::is_op::<FuncOp>(op, ctx) {
            let signature = Signature::of(ctx, op)?;
            let declared = op
                .deref(ctx)
                .attributes
                .get::<TypeAttr>(&ATTR_KEY_MOJITO_DECLARATION)
                .map(|declared| Typed::get_type(declared, ctx));
            defined.insert(
                signature.symbol,
                declared.unwrap_or(signature.func_type_generator),
            );
        }
    }
    let package = linked_package(ctx, module, packages)?;
    let mut uses = Vec::new();
    collect_symbol_uses(ctx, module.get_operation(), &mut uses);
    for (user, callee) in uses {
        let name = op_name(ctx, user);
        let loc = user.deref(ctx).loc().clone();
        let signature = if let Some(signature) = defined.get(&callee.symbol) {
            *signature
        } else {
            let Some(declaration) = package
                .as_ref()
                .and_then(|package| package.function(&callee.symbol))
            else {
                return verify_err!(
                    loc,
                    "`{name}` names `{}`, which neither the module nor a package it links defines",
                    callee.symbol
                );
            };
            let signature = import_declaration(ctx, declaration)?.0.func_type_generator;
            defined.insert(callee.symbol.clone(), signature);
            signature
        };
        if signature != callee.signature {
            return verify_err!(
                loc,
                "`{name}`'s callee `{}` is typed {}, but its generator's `funcTypeGenerator` is {}",
                callee.symbol,
                callee.signature.disp(ctx),
                signature.disp(ctx)
            );
        }
    }
    crate::kgen::aggregate::verify_struct_creations(ctx, module, package.as_ref())?;
    let params = ExportContext::default();
    let declarations = export_declarations(ctx, &params, module, packages)?;
    verify::verify_call_uses(ctx, &params, module, &declarations)?;
    verify_place_uses(ctx, &params, module, &declarations)
}

/// Check that each member a struct instance of `module`, the elaborator's
/// output, records is a function of it.
///
/// An op names the member it runs, which [`verify_symbol_uses`] resolves,
/// but a site a pass writes later takes its member from the record. A module
/// cut down by hand may record members it left out, so no op's rule asks
/// this.
///
/// # Errors
///
/// The first member that is no function of `module`.
pub fn verify_recorded_members(ctx: &Context, module: ModuleOp) -> Result<()> {
    let block = module.get_body(ctx, 0);
    let defined: HashSet<String> = block
        .deref(ctx)
        .iter(ctx)
        .filter(|op| Operation::is_op::<FuncOp>(*op, ctx))
        .map(|op| Ok(Signature::of(ctx, op)?.symbol))
        .collect::<Result<_>>()?;
    let declarations = export_type_declarations(ctx, &ExportContext::default(), module)?;
    for structure in &declarations.structs {
        for member in &structure.members {
            if !defined.contains(member.symbol.as_str()) {
                return verify_err!(
                    module.loc(ctx),
                    "struct `{}` records `{}` as its `{}`, which the module does not define",
                    structure.name,
                    member.symbol,
                    member.member
                );
            }
        }
    }
    Ok(())
}

/// The function symbol `op` calls or holds: a `kgen.call`'s callee, a
/// `mojito.closure_make`'s, or the `mojito_constructor` a variant or
/// lifecycle op names, or the `mojito_destructor` a death names.
pub fn callee_symbol(ctx: &Context, op: Ptr<Operation>) -> Option<FuncSymbolAttr> {
    Operation::get_op::<CallOp>(op, ctx)
        .and_then(|call| call.callee(ctx))
        .or_else(|| {
            Operation::get_op::<ClosureMakeOp>(op, ctx).and_then(|closure| closure.callee(ctx))
        })
        .or_else(|| crate::mojito::variant::constructor(ctx, op))
        .or_else(|| crate::mojito::lifecycle::destructor(ctx, op))
}

/// How many of `param_args` hold a run-time register.
pub fn registers_held(param_args: &[PayloadParamArg]) -> usize {
    param_args.iter().filter(|argument| argument.value).count()
}

/// A call's compile-time arguments are attributes, as `kgen.call`'s
/// callee carries every parameter: none of `param_args` holds a run-time
/// register.
pub fn verify_attribute_arguments(
    ctx: &Context,
    op: &dyn Op,
    callee: &str,
    param_args: &[PayloadParamArg],
) -> Result<()> {
    match registers_held(param_args) {
        0 => Ok(()),
        held => verify_err!(
            op.loc(ctx),
            "a call's compile-time arguments are attributes; `{callee}` carries {held} run-time registers"
        ),
    }
}

/// The function the callable `callee` is known to hold: a constant's, or the
/// one a closure without compile-time arguments is made of.
fn known_function(ctx: &Context, adaptor: &FoldAdaptor<'_>, callee: Value) -> Option<String> {
    if let Some(closure) = defined_by::<ClosureMakeOp>(ctx, callee) {
        let function = closure.callee(ctx)?;
        return function.arguments.is_empty().then_some(function.symbol);
    }
    let constant = defined_by::<ParamConstantOp>(ctx, callee)?.constant(ctx)?;
    match export_constant(ctx, adaptor.params(), &constant).ok()? {
        Const::Function(symbol) => Some(symbol.as_str().to_string()),
        _ => None,
    }
}

/// The port of MIR's `verify_error_region`, with the edge's types: a
/// raising call's flag is typed as a condition and its slot as a
/// `!kgen.pointer`; later in its block an `hlcf.if` takes the flag as its
/// condition, or the block's terminator carries it; and nothing between
/// reads a result of the call, which the raise path leaves undefined.
fn verify_raise_edge(ctx: &Context, op: &dyn Op) -> Result<()> {
    let operation = op.get_operation();
    let name = op_name(ctx, operation);
    let Some(edge) = op_cast::<dyn RaiseEdgeInterface>(op) else {
        return Ok(());
    };
    let results = operation.deref(ctx).get_num_results();
    let values = edge.value_results();
    if results != values && results != values + 1 {
        return verify_err!(
            op.loc(ctx),
            "`{name}` returns {}, after its raise flag when it raises, not {results} results",
            if values == 0 { "no value" } else { "its value" }
        );
    }
    let Some(trailing) = edge.trailing_registers(ctx) else {
        return verify_err!(op.loc(ctx), "`{name}` carries its gap attribute");
    };
    let Some(operands) = edge.call_operands(ctx) else {
        return verify_err!(
            op.loc(ctx),
            "`{name}` has {} operands, too few for its {} leading, {trailing} compile-time register, {} error slot, and {} captured root operands",
            operation.deref(ctx).get_num_operands(),
            edge.leading_operands(ctx),
            results - values,
            edge.trailing_captures(ctx)
        );
    };
    verify_captures(ctx, op, &name, &operands.captures)?;
    let (Some(flag), Some(slot)) = (edge.raise_flag(ctx), operands.error_slot) else {
        return Ok(());
    };
    if !is_condition(ctx, flag.get_type(ctx)) {
        return verify_err!(
            op.loc(ctx),
            "`{name}`'s raise flag is typed as a condition, not {}",
            flag.get_type(ctx).disp(ctx)
        );
    }
    if read::<PointerType>(ctx, slot.get_type(ctx)).is_none() && !is_slot(ctx, slot) {
        return verify_err!(
            op.loc(ctx),
            "`{name}`'s error slot is a `!kgen.pointer` or a slot, not {}",
            slot.get_type(ctx).disp(ctx)
        );
    }
    let produced: Vec<Value> = operation.deref(ctx).results().collect();
    let mut next = operation.deref(ctx).get_next();
    let mut between = Vec::new();
    let region = loop {
        let Some(candidate) = next else {
            break false;
        };
        let operands: Vec<Value> = candidate.deref(ctx).operands().collect();
        let on_flag = Operation::is_op::<IfOp>(candidate, ctx) && operands.first() == Some(&flag);
        let is_last = candidate.deref(ctx).get_next().is_none();
        if on_flag || (is_last && operands.contains(&flag)) {
            break true;
        }
        between.push((candidate, operands));
        next = candidate.deref(ctx).get_next();
    };
    if !region {
        return verify_err!(
            op.loc(ctx),
            "raising `{name}` has no error region on its flag"
        );
    }
    for (_, operands) in between {
        if operands.iter().any(|operand| produced.contains(operand)) {
            return verify_err!(
                op.loc(ctx),
                "a result of raising `{name}` is read before the error region decides it is defined"
            );
        }
    }
    Ok(())
}

/// CA1 and CA2: a call's [`CapturesAttr`] records an access, and each
/// access's root operand is a slot.
fn verify_captures(ctx: &Context, op: &dyn Op, name: &str, roots: &[Value]) -> Result<()> {
    let Some(CapturesAttr { accesses }) = captures(ctx, op.get_operation()) else {
        return Ok(());
    };
    if accesses.is_empty() {
        return verify_err!(
            op.loc(ctx),
            "`{name}` carries `mojito_captures` only when it records a captured-owner access"
        );
    }
    if roots.iter().any(|root| !is_slot(ctx, *root)) {
        return verify_err!(
            op.loc(ctx),
            "`{name}` names each captured owner's root by a slot"
        );
    }
    Ok(())
}

/// A call's `spread` names one of its arguments.
fn verify_spread(op: &dyn RaiseEdgeInterface, ctx: &Context, spread: Option<usize>) -> Result<()> {
    let (Some(position), Some(operands)) = (spread, op.call_operands(ctx)) else {
        return Ok(());
    };
    if position >= operands.arguments.len() {
        return verify_err!(
            op.loc(ctx),
            "`{}` spreads argument {position} but passes {} arguments",
            op_name(ctx, op.get_operation()),
            operands.arguments.len()
        );
    }
    Ok(())
}

/// Every callee symbol beneath `op`, in order ([`callee_symbol`]).
fn collect_symbol_uses(
    ctx: &Context,
    op: Ptr<Operation>,
    out: &mut Vec<(Ptr<Operation>, FuncSymbolAttr)>,
) {
    if let Some(callee) = callee_symbol(ctx, op) {
        out.push((op, callee));
    }
    for region in op.deref(ctx).regions() {
        for block in region.deref(ctx).iter(ctx) {
            for inner in block.deref(ctx).iter(ctx) {
                collect_symbol_uses(ctx, inner, out);
            }
        }
    }
}

pub(crate) mod verify;

#[cfg(test)]
pub(crate) mod tests;
