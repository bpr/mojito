//! The gap of the memory ops: `mojito.pointer_convert`, the address
//! retyping upstream spells with a `Pointer`'s `kgen.struct.create` and
//! `kgen.struct.extract`.
//!
//! `mojito.pointer_convert` ([`PointerConvertOp`]) retypes an address
//! among a `Pointer`, a `!kgen.pointer`, and a `!lit.ref`. Upstream's
//! `lit.ref.to_pointer` ([`crate::lit::pointer`]) is the one form an op
//! names; a `Pointer` is a one-field struct upstream builds and reads.

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::{Use, Value};
use pliron::verify_err;

use crate::call_bindings::signature_operand_parameters;
use crate::call_contract::CalleeSignature;
use crate::effects::{Effects, MemoryEffectsInterface, side_effects};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult, defined_by, rules};
use crate::hlcf::ops::new_op;
use crate::kgen::call::{CallIndirectOp, CallOp, CallOpInterface, RaiseEdgeInterface};
use crate::kgen::param::domain::spelled_type;
use crate::kgen::param::order::same_type;
use crate::kgen::types::FuncType;
use crate::lit::pointer::{RefToPointerOp, is_reference_pointer};
use crate::mojito::call::spread_position;
use crate::mojito::slot::referent;
use crate::pop::memory::{address_element, address_space};
use crate::type_facts::types_compatible;
use crate::types::{PayloadAddressSpace, dyn_cast};

/// `mojito.pointer_convert`: its operand's address retyped among a `Pointer`,
/// a `!kgen.pointer`, and a `!lit.ref` of one element, where no
/// `lit.ref.to_pointer` stands for it.
#[pliron_op(
    name = "mojito.pointer_convert",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct PointerConvertOp;

impl PointerConvertOp {
    /// `value` retyped to `result`.
    pub fn new(ctx: &mut Context, value: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![value], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for PointerConvertOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

#[op_interface_impl]
impl SideEffects for PointerConvertOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

#[op_interface_impl]
impl FoldInterface for PointerConvertOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        fold_conversion(ctx, self.get_operation(), adaptor)
    }
}

/// The conversion is among the three address types, stands for no
/// `lit.ref.to_pointer`, and keeps the element and a known address space.
/// Origins are not compared: a `!kgen.pointer` has none.
impl Verify for PointerConvertOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let from = self.get_operand(ctx).get_type(ctx);
        let to = self.result_type(ctx);
        if address_element(ctx, from).is_none() || address_element(ctx, to).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_convert` from {} to {} is not among `Pointer`, `!kgen.pointer`, and `!lit.ref`",
                from.disp(ctx),
                to.disp(ctx)
            );
        }
        if is_reference_pointer(ctx, from, to) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_convert` from {} to its pointer is `lit.ref_to_pointer`",
                from.disp(ctx)
            );
        }
        let spelled = |ty| spelled_type(ctx, ty);
        let elements = address_element(ctx, from).zip(address_element(ctx, to));
        if elements.is_some_and(|(from, to)| !types_compatible(ctx, from, to)) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_convert` from {} to {} changes the element type",
                spelled(from),
                spelled(to)
            );
        }
        let spaces = address_space(ctx, from).zip(address_space(ctx, to));
        if let Some((PayloadAddressSpace::Known(held), PayloadAddressSpace::Known(made))) = spaces
            && held != made
        {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_convert` from {} to {} changes the address space",
                spelled(from),
                spelled(to)
            );
        }
        Ok(())
    }
}

/// What the address conversion `op` folds to: the address its operand was
/// converted from, when that has its result's type, as MLIR folds a cast of
/// a cast that round-trips; or its operand, whose address it is
/// (`rules::conversion_forwards`).
///
/// Upstream's lowered pointers hold no reference type. Mojito's do, so a
/// conversion that changes its operand's type stays where a call passes it as
/// an address ([`passes_address`]), whose passing that type keys.
pub(crate) fn fold_conversion(
    ctx: &Context,
    op: Ptr<Operation>,
    adaptor: &FoldAdaptor<'_>,
) -> Option<FoldResult> {
    let (value, result) = (op.deref(ctx).get_operand(0), op.deref(ctx).get_result(0));
    let dest = result.get_type(ctx);
    let converted = defined_by::<PointerConvertOp>(ctx, value)
        .map(|op| op.get_operand(ctx))
        .or_else(|| defined_by::<RefToPointerOp>(ctx, value).map(|op| op.get_operand(ctx)));
    if let Some(source) = converted
        && same_type(ctx, source.get_type(ctx), dest)
    {
        return adaptor.forward(ctx, source);
    }
    let found = value.get_type(ctx);
    if !rules::conversion_forwards(ctx, found, dest) {
        return None;
    }
    let passed = !same_type(ctx, dest, found)
        && result
            .uses(ctx)
            .iter()
            .any(|using| passes_address(ctx, using, dest, adaptor));
    (!passed).then(|| adaptor.forward(ctx, value)).flatten()
}

/// Whether operand `index` of `op`, of type `operand`, is a call's operand
/// that passes the address of the value its parameter takes: a `!lit.ref`
/// whose referent is as many references deep as the parameter, as upstream's
/// `ref<P>` argument is at a `P` parameter. A receiver, a callee, and an
/// operand whose parameter the call does not name are when they are
/// references.
pub(crate) fn passes_address_at(
    ctx: &Context,
    op: Ptr<Operation>,
    index: usize,
    operand: TypeHandle,
    adaptor: &FoldAdaptor<'_>,
) -> bool {
    let Some(value) = referent(ctx, operand) else {
        return false;
    };
    let dynamic = Operation::get_op_dyn(op, ctx);
    let Some(call) = op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()) else {
        return false;
    };
    index
        .checked_sub(call.leading_operands(ctx))
        .and_then(|position| parameter_ty(ctx, op, position, adaptor))
        .is_none_or(|parameter| reference_depth(ctx, value) == reference_depth(ctx, parameter))
}

/// Whether `using`, of a value of type `operand`, is a call's operand that
/// passes the address of the value its parameter takes
/// ([`passes_address_at`]).
fn passes_address(
    ctx: &Context,
    using: &Use<Value>,
    operand: TypeHandle,
    adaptor: &FoldAdaptor<'_>,
) -> bool {
    passes_address_at(
        ctx,
        using.user_op(),
        using.find_index(ctx),
        operand,
        adaptor,
    )
}

/// The type of the parameter argument `position` of the call `op` binds;
/// `None` for a receiver, a collector's argument, and a call naming no
/// signature.
fn parameter_ty(
    ctx: &Context,
    op: Ptr<Operation>,
    position: usize,
    adaptor: &FoldAdaptor<'_>,
) -> Option<TypeHandle> {
    if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
        let callee = adaptor.declared_callee(ctx, &call.callee(ctx)?.symbol)?;
        let receiver = usize::from(callee.passes_receiver());
        let arguments = call.arguments(ctx).len().checked_sub(receiver)?;
        let spread = match spread_position(&call.gap(ctx)?.spread) {
            Some(position) => Some(position.checked_sub(receiver)?),
            None => None,
        };
        let parameters = signature_operand_parameters(&callee.operands, arguments, spread)?;
        let parameter = (*parameters.get(position.checked_sub(receiver)?)?)?;
        return Some(callee.operands.parameters.get(parameter)?.ty);
    }
    let call = Operation::get_op::<CallIndirectOp>(op, ctx)?;
    let operands = call.call_operands(ctx)?;
    let callee = operands.leading?.get_type(ctx);
    let signature = CalleeSignature::of_value(ctx, &*dyn_cast::<FuncType>(ctx, callee)?)?;
    let spread = spread_position(&call.gap(ctx)?.spread);
    let parameters = signature_operand_parameters(&signature, operands.arguments.len(), spread)?;
    Some(signature.parameters.get((*parameters.get(position)?)?)?.ty)
}

/// How many `!lit.ref`s deep `ty` is.
pub(crate) fn reference_depth(ctx: &Context, ty: TypeHandle) -> usize {
    std::iter::successors(referent(ctx, ty), |ty| referent(ctx, *ty)).count()
}
