//! Upstream POP's array value ops (`POPOps.td`).
//!
//! They are `pop.array.create`, `pop.array.repeat`, `pop.array.get`, and
//! `pop.array.replace`, spelled `pop.array_create`, `pop.array_repeat`,
//! `pop.array_get`, and `pop.array_replace` as Pliron's op names are
//! identifiers. Upstream declares each `Pure`; here the read and the replace
//! may trap ([`MemoryEffectsInterface`]), on an index out of bounds. An
//! element's type is upstream's `ArrayElementType`, compared by
//! [`accessible_as`]. A get's or a replace's index is upstream's `index`-typed
//! attribute, as a `kgen.struct_extract`'s is, its constant form the
//! `mojito_index_form` gap.

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::op::Op;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_types::types::TyKind;

use super::types::ArrayType;
use crate::effects::{Effects, MemoryEffectsInterface, side_effects};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult, rules};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::kgen::aggregate::index_value;
use crate::kgen::constant::{Constant, constant_of, replace_constant, set_constant};
use crate::kgen::memory::ATTR_KEY_INDEX;
use crate::mojito::aggregate::ATTR_KEY_MOJITO_INDEX_FORM;
use crate::type_facts::accessible_as;
use crate::types::{ExportContext, dyn_cast, export_type};

/// `pop.array.create`: an array of known size from one value per element,
/// in order.
#[pliron_op(
    name = "pop.array_create",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct ArrayCreateOp;

impl ArrayCreateOp {
    /// The `result` array of `elements`.
    pub fn new(ctx: &mut Context, elements: Vec<Value>, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], elements, 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for ArrayCreateOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

#[op_interface_impl]
impl SideEffects for ArrayCreateOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// `ArrayCreateOp::fold`: the array of constant elements.
#[op_interface_impl]
impl FoldInterface for ArrayCreateOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let elements: Vec<Value> = self.get_operation().deref(ctx).operands().collect();
        let elements = adaptor.constants(ctx, &elements)?;
        let result = self.get_result(ctx);
        let dest = adaptor.ty(ctx, result)?;
        rules::array_create(
            ctx,
            &elements,
            (result.get_type(ctx), &dest),
            adaptor.type_decl_info(),
        )
        .map(|k| FoldResult::constant(ctx, k, result))
    }
}

/// Upstream's `ArrayKnownSize` result, its verifier's operand count, and
/// `ArrayElementType` over the operands.
impl Verify for ArrayCreateOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let result = self.result_type(ctx);
        let element = array_element(self, ctx, result, "result")?;
        let Some(size) = known_size(ctx, result) else {
            return verify_err!(
                self.loc(ctx),
                "`pop.array_create` yields an array with known size, not {}",
                result.disp(ctx)
            );
        };
        let operands: Vec<_> = self.get_operation().deref(ctx).operands().collect();
        if u64::try_from(operands.len()).ok() != Some(size) {
            return verify_err!(
                self.loc(ctx),
                "`pop.array_create` expected {size} operands to create array but got {}",
                operands.len()
            );
        }
        verify_elements(self, ctx, &operands, element)
    }
}

/// `pop.array.repeat`: an array holding its operands, repeated in order until
/// it is full. The op here repeats one value.
#[pliron_op(
    name = "pop.array_repeat",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct ArrayRepeatOp;

impl ArrayRepeatOp {
    /// The `result` array repeating `values`.
    pub fn new(ctx: &mut Context, values: Vec<Value>, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], values, 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for ArrayRepeatOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

#[op_interface_impl]
impl SideEffects for ArrayRepeatOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// Upstream's verifier: no operand only for an array with no element; and
/// `ArrayElementType` over the operands. A template's open size is judged
/// by the instance that closes it.
impl Verify for ArrayRepeatOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let result = self.result_type(ctx);
        let element = array_element(self, ctx, result, "result")?;
        let operands: Vec<_> = self.get_operation().deref(ctx).operands().collect();
        if operands.is_empty() && known_size(ctx, result) != Some(0) {
            return verify_err!(
                self.loc(ctx),
                "`pop.array_repeat` requires at least one operand to create an array whose size is non-zero"
            );
        }
        verify_elements(self, ctx, &operands, element)
    }
}

/// `pop.array.get`: element `index` of its array operand. The result here is
/// the element's owned value.
#[pliron_op(
    name = "pop.array_get",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct ArrayGetOp;

impl ArrayGetOp {
    /// Element `index` of `array`, typed `result`.
    pub fn new(ctx: &mut Context, array: Value, index: Constant, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![array], 0);
        set_index(ctx, &op, index);
        op
    }

    /// The element index and its form gap.
    pub fn index(&self, ctx: &Context) -> Option<Constant> {
        index_of(ctx, self)
    }

    /// Replace the element index and its form gap with `index`, as an
    /// instance closes a template's.
    pub fn set_index(&self, ctx: &Context, index: Constant) {
        replace_index(ctx, self, index);
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for ArrayGetOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::MAY_TRAP
    }
}

#[op_interface_impl]
impl SideEffects for ArrayGetOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// `ArrayGetOp::fold`: the element of a constant array.
#[op_interface_impl]
impl FoldInterface for ArrayGetOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let array = adaptor.constants(ctx, &[self.get_operand(ctx)])?;
        let index = self.index(ctx)?.index(ctx)?;
        let result = self.get_result(ctx);
        let dest = adaptor.ty(ctx, result)?;
        rules::array_get(
            ctx,
            array.first()?,
            index,
            (result.get_type(ctx), &dest),
            adaptor.type_decl_info(),
        )
        .map(|k| FoldResult::constant(ctx, k, result))
    }
}

/// Upstream's `ArrayElementType` between the array and the result, its
/// `AttrOfType<Index>` index, and its verifier's bound.
impl Verify for ArrayGetOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let array = self.get_operand(ctx).get_type(ctx);
        let element = array_element(self, ctx, array, "array")?;
        verify_bound(self, ctx, self.index(ctx), array)?;
        verify_elements(self, ctx, &[self.get_result(ctx)], element)
    }
}

/// `pop.array.replace`: its array operand 1 with element `index` replaced
/// by its value operand 0.
#[pliron_op(
    name = "pop.array_replace",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct ArrayReplaceOp;

impl ArrayReplaceOp {
    /// `array` with element `index` replaced by `value`, typed `result`.
    pub fn new(
        ctx: &mut Context,
        value: Value,
        array: Value,
        index: Constant,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![value, array], 0);
        set_index(ctx, &op, index);
        op
    }

    /// The replaced element's index and its form gap.
    pub fn index(&self, ctx: &Context) -> Option<Constant> {
        index_of(ctx, self)
    }

    /// Replace the replaced element's index and its form gap with `index`,
    /// as an instance closes a template's.
    pub fn set_index(&self, ctx: &Context, index: Constant) {
        replace_index(ctx, self, index);
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for ArrayReplaceOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::MAY_TRAP
    }
}

#[op_interface_impl]
impl SideEffects for ArrayReplaceOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// Upstream's `AllTypesMatch` between the array and the result,
/// `ArrayElementType` over the value, its `AttrOfType<Index>` index, and its
/// verifier's bound.
impl Verify for ArrayReplaceOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        let value = op.get_operand(0);
        let array = op.get_operand(1).get_type(ctx);
        drop(op);
        let result = self.result_type(ctx);
        let element = array_element(self, ctx, array, "array")?;
        if !accessible_as(ctx, result, array) {
            return verify_err!(
                self.loc(ctx),
                "`pop.array_replace`'s result {} is not its array's type {}",
                result.disp(ctx),
                array.disp(ctx)
            );
        }
        verify_bound(self, ctx, self.index(ctx), array)?;
        verify_elements(self, ctx, &[value], element)
    }
}

/// The element type of `ty`, the `!pop.array` an op's `what` is.
fn array_element(op: &dyn Op, ctx: &Context, ty: TypeHandle, what: &str) -> Result<TypeHandle> {
    match dyn_cast::<ArrayType>(ctx, ty) {
        Some(array) => Ok(array.element),
        None => verify_err!(
            op.loc(ctx),
            "`{}`'s {what} is a `!pop.array`, not {}",
            op_name(ctx, op.get_operation()),
            ty.disp(ctx)
        ),
    }
}

/// Upstream's `ArrayElementType`: each of `values` is the array's
/// `element`.
fn verify_elements(
    op: &dyn Op,
    ctx: &Context,
    values: &[Value],
    element: TypeHandle,
) -> Result<()> {
    for value in values {
        let found = value.get_type(ctx);
        if !accessible_as(ctx, found, element) {
            return verify_err!(
                op.loc(ctx),
                "`{}`'s value type {} does not match the array element type {}",
                op_name(ctx, op.get_operation()),
                found.disp(ctx),
                element.disp(ctx)
            );
        }
    }
    Ok(())
}

/// The element count of the `!pop.array` `ty`, once it is known.
fn known_size(ctx: &Context, ty: TypeHandle) -> Option<u64> {
    export_type(ctx, &ExportContext::default(), ty)
        .ok()
        .and_then(|ty| match ty.kind() {
            TyKind::PopArray { size, .. } => size.known(),
            _ => None,
        })
}

/// A get's or a replace's `index`, an `index`, is in bounds of `array`
/// once both are known.
fn verify_bound(
    op: &dyn Op,
    ctx: &Context,
    index: Option<Constant>,
    array: TypeHandle,
) -> Result<()> {
    let (Some(at), Some(size)) = (index_value(op, ctx, index)?, known_size(ctx, array)) else {
        return Ok(());
    };
    if u64::try_from(at).is_ok_and(|at| at < size) {
        return Ok(());
    }
    verify_err!(
        op.loc(ctx),
        "`{}` array index out of bounds: {at}",
        op_name(ctx, op.get_operation())
    )
}

fn set_index(ctx: &Context, op: &dyn Op, index: Constant) {
    set_constant(
        ctx,
        op.get_operation(),
        &ATTR_KEY_INDEX,
        &ATTR_KEY_MOJITO_INDEX_FORM,
        index,
    );
}

fn replace_index(ctx: &Context, op: &dyn Op, index: Constant) {
    replace_constant(
        ctx,
        op.get_operation(),
        &ATTR_KEY_INDEX,
        &ATTR_KEY_MOJITO_INDEX_FORM,
        index,
    );
}

fn index_of(ctx: &Context, op: &dyn Op) -> Option<Constant> {
    constant_of(
        ctx,
        op.get_operation(),
        &ATTR_KEY_INDEX,
        &ATTR_KEY_MOJITO_INDEX_FORM,
    )
}

#[cfg(test)]
mod tests;
