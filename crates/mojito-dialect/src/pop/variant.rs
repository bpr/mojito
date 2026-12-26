//! Upstream POP's variant addressing ops (`POPOps.td`):
//! `pop.variant.bitcast` and `pop.variant.discr_gep`, spelled
//! `pop.variant_bitcast` and `pop.variant_discr_gep` as Pliron's op names
//! are identifiers.
//!
//! Each takes a `!kgen.pointer` to a `!kgen.variant` and yields a
//! `!kgen.pointer` into it, reading nothing: the first to one
//! alternative's payload, the second to the discriminant. `lower-memory`
//! emits them for a `Variant` payload's place step and `std`'s variant
//! storage bodies; a payload is then read with `pop.load`, as upstream's
//! `_VariantStorage.unwrap` reads one.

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

use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::hlcf::ops::new_op;
use crate::kgen::memory::{GepIndex, gep_index, is_parametric, set_gep_index};
use crate::kgen::types::{PointerType, SimdDtypeSlot, SimdType, SimdWidthSlot, VariantType};
use crate::pop::memory::accessible_as;
use crate::types::dyn_cast;
use mojito_ir::effects::Effects;

/// `pop.variant.bitcast`: the `!kgen.pointer` to alternative `index`'s
/// payload of the `!kgen.variant` its operand addresses. It reads nothing
/// and checks no tag.
#[pliron_op(
    name = "pop.variant_bitcast",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct VariantBitcastOp;

impl VariantBitcastOp {
    /// The address of alternative `index`'s payload of the variant
    /// `variant` addresses, typed `result`.
    pub fn new(ctx: &mut Context, variant: Value, index: GepIndex, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![variant], 0);
        set_gep_index(ctx, op.get_operation(), index);
        op
    }

    /// The alternative's index.
    pub fn index(&self, ctx: &Context) -> Option<GepIndex> {
        gep_index(ctx, self.get_operation())
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for VariantBitcastOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

/// Upstream's op is `Pure`.
#[op_interface_impl]
impl SideEffects for VariantBitcastOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// V1 to V5, upstream's verifier over the types Mojito keeps: a known index
/// into a variant that is not parametric is in bounds and yields that
/// alternative's pointer.
impl Verify for VariantBitcastOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let alternatives = variant_operand(self, ctx, "pop.variant_bitcast")?;
        let result = self.result_type(ctx);
        let Some(payload) = dyn_cast::<PointerType>(ctx, result).map(|pointer| pointer.element)
        else {
            return verify_err!(
                self.loc(ctx),
                "`pop.variant_bitcast` yields a `!kgen.pointer`, not {}",
                result.disp(ctx)
            );
        };
        let Some(index) = self.index(ctx) else {
            return verify_err!(self.loc(ctx), "`pop.variant_bitcast` carries its `index`");
        };
        let GepIndex::Known(index) = index else {
            return Ok(());
        };
        let Some(expected) = usize::try_from(index)
            .ok()
            .and_then(|index| alternatives.get(index))
        else {
            return verify_err!(
                self.loc(ctx),
                "`pop.variant_bitcast`'s index {index} is out of bounds of {} alternatives",
                alternatives.len()
            );
        };
        if !is_parametric(ctx, *expected) && !accessible_as(ctx, payload, *expected) {
            return verify_err!(
                self.loc(ctx),
                "`pop.variant_bitcast`'s result element type {} does not match alternative {index}, {}",
                payload.disp(ctx),
                expected.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `pop.variant.discr_gep`: the `!kgen.pointer` to the discriminant of
/// the `!kgen.variant` its operand addresses, an unsigned integer
/// `!kgen.scalar`. It reads nothing.
#[pliron_op(
    name = "pop.variant_discr_gep",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct VariantDiscrGepOp;

impl VariantDiscrGepOp {
    /// The address of the discriminant of the variant `variant`
    /// addresses, typed `result`.
    pub fn new(ctx: &mut Context, variant: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![variant], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for VariantDiscrGepOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

/// Upstream's op is `Pure`.
#[op_interface_impl]
impl SideEffects for VariantDiscrGepOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// D1 and D2: upstream's `PointerOf<KGEN_VariantType>` operand and
/// `PointerOf<ScalarOfDType<UnboundOr<UIntDType>>>` result.
impl Verify for VariantDiscrGepOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        variant_operand(self, ctx, "pop.variant_discr_gep")?;
        let result = self.result_type(ctx);
        let unsigned_scalar = dyn_cast::<PointerType>(ctx, result)
            .and_then(|pointer| dyn_cast::<SimdType>(ctx, pointer.element))
            .is_some_and(|simd| {
                simd.width == SimdWidthSlot::Known(1)
                    && match &simd.dtype {
                        SimdDtypeSlot::Known(dtype) => dtype.0.is_unsigned(),
                        SimdDtypeSlot::Expr(_) => true,
                        SimdDtypeSlot::Address => false,
                    }
            });
        if !unsigned_scalar {
            return verify_err!(
                self.loc(ctx),
                "`pop.variant_discr_gep` yields a `!kgen.pointer` to an unsigned integer scalar, not {}",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// The alternatives of the `!kgen.variant` `op`'s one operand addresses
/// (V1, D1).
fn variant_operand(op: &dyn Op, ctx: &Context, name: &str) -> Result<Vec<TypeHandle>> {
    let operand = op.get_operation().deref(ctx).get_operand(0).get_type(ctx);
    match dyn_cast::<PointerType>(ctx, operand)
        .and_then(|pointer| dyn_cast::<VariantType>(ctx, pointer.element))
    {
        Some(variant) => Ok(variant.0.clone()),
        None => verify_err!(
            op.loc(ctx),
            "`{name}` expects a `!kgen.pointer` to a `!kgen.variant`, not {}",
            operand.disp(ctx)
        ),
    }
}

#[cfg(test)]
mod tests;
