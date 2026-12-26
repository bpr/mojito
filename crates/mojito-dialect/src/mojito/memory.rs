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

use mojito_ir::call_bindings::{
    call_operand_parameters, passes_receiver, signature_operand_parameters,
};
use mojito_ir::effects::Effects;
use mojito_ir::fold as rules;
use mojito_ir::type_facts::types_compatible;

use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult, defined_by};
use crate::hlcf::ops::new_op;
use crate::kgen::call::{CallIndirectOp, CallOp, CallOpInterface, RaiseEdgeInterface};
use crate::lit::pointer::{RefToPointerOp, is_reference_pointer};
use crate::mojito::call::spread_position;
use crate::mojito::slot::referent;
use crate::pop::memory::address_element;
use crate::types::{ExportContext, export_type, import_type};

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
        let params = ExportContext::default();
        let (found, made) = (
            export_type(ctx, &params, from)?,
            export_type(ctx, &params, to)?,
        );
        let (Some((from_element, from_space)), Some((to_element, to_space))) =
            (found.kind().address_parts(), made.kind().address_parts())
        else {
            return Ok(());
        };
        if !types_compatible(from_element, to_element) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_convert` from {found} to {made} changes the element type"
            );
        }
        if let (Some(from), Some(to)) = (from_space.known(), to_space.known())
            && from != to
        {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_convert` from {found} to {made} changes the address space"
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
    let dest = adaptor.ty(ctx, result)?;
    let converted = defined_by::<PointerConvertOp>(ctx, value)
        .map(|op| op.get_operand(ctx))
        .or_else(|| defined_by::<RefToPointerOp>(ctx, value).map(|op| op.get_operand(ctx)));
    if let Some(source) = converted
        && adaptor.ty(ctx, source).as_ref() == Some(&dest)
    {
        return adaptor.forward(ctx, source);
    }
    let found = adaptor.ty(ctx, value)?;
    if !rules::conversion_forwards(&found, &dest) {
        return None;
    }
    let passed = dest != found
        && result
            .uses(ctx)
            .iter()
            .any(|using| passes_address(ctx, using, result.get_type(ctx), adaptor));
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
        let declaration = adaptor.callee_declaration(ctx, &call.callee(ctx)?.symbol)?;
        let arguments = call.arguments(ctx).len();
        let spread = spread_position(&call.gap(ctx)?.spread);
        let parameters = call_operand_parameters(declaration, arguments, spread)?;
        let bound = position.checked_sub(usize::from(passes_receiver(declaration)))?;
        return import_type(ctx, declaration.value_ty((*parameters.get(bound)?)?)?).ok();
    }
    let call = Operation::get_op::<CallIndirectOp>(op, ctx)?;
    let operands = call.call_operands(ctx)?;
    let callee = adaptor.ty(ctx, operands.leading?)?;
    let signature = callee.as_func()?;
    let spread = spread_position(&call.gap(ctx)?.spread);
    let parameters = signature_operand_parameters(signature, operands.arguments.len(), spread)?;
    import_type(ctx, signature.params.get((*parameters.get(position)?)?)?).ok()
}

/// How many `!lit.ref`s deep `ty` is.
fn reference_depth(ctx: &Context, ty: TypeHandle) -> usize {
    std::iter::successors(referent(ctx, ty), |ty| referent(ctx, *ty)).count()
}
