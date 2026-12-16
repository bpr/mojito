//! Upstream KGEN's variant value ops (`KGENOps.td`).
//!
//! `kgen.variant.create`, `kgen.variant.is`, and `kgen.variant.get` are
//! spelled `kgen.variant_create`, `kgen.variant_is`, and
//! `kgen.variant_get`, as Pliron's op names are identifiers.
//!
//! Each reads or builds a `!kgen.variant` register value, selecting an
//! alternative by its `index`: an integer, or a `kgen.param_expr` a
//! template's instantiation closes, as a `pop.variant.bitcast`'s is
//! ([`crate::kgen::memory::set_gep_index`]). MIR's `variant.make`,
//! `variant.is`, and `variant.get` are these ops.
//!
//! - A `variant.make` naming the `__moveinit__` that moves its payload in
//!   carries it as the `mojito_constructor` gap
//!   ([`crate::mojito::variant::ATTR_KEY_MOJITO_CONSTRUCTOR`]): upstream
//!   moves a payload that runs code into the storage's memory
//!   (`init_pointee_move` through `pop.variant.bitcast`), and its
//!   `kgen.variant.create` moves by bits.
//! - MIR's `variant.get` traps on a wrong tag, where upstream's
//!   `kgen.variant.get` is poison; the trap is its core row's effect.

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

use mojito_mir::mir::core::Effects;

use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::hlcf::ops::{is_condition, new_op};
use crate::kgen::call::FuncSymbolAttr;
use crate::kgen::memory::{GepIndex, gep_index, is_parametric, set_gep_index};
use crate::kgen::types::VariantType;
use crate::mojito::variant::{constructor, constructor_effects, set_constructor};
use crate::pop::memory::accessible_as;
use crate::types::read;

/// `kgen.variant.create`: a `!kgen.variant` holding its operand as
/// alternative `index`'s payload.
#[pliron_op(
    name = "kgen.variant_create",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct VariantCreateOp;

impl VariantCreateOp {
    /// The variant typed `result` holding `payload` as alternative
    /// `index`, moved in by `moved_by`, the `__moveinit__` MIR names.
    pub fn new(
        ctx: &mut Context,
        payload: Value,
        index: GepIndex,
        moved_by: Option<FuncSymbolAttr>,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![payload], 0);
        set_gep_index(ctx, op.get_operation(), index);
        set_constructor(ctx, op.get_operation(), moved_by);
        op
    }

    /// The alternative's index.
    pub fn index(&self, ctx: &Context) -> Option<GepIndex> {
        gep_index(ctx, self.get_operation())
    }

    /// The `__moveinit__` that moves the payload in, when MIR names one.
    pub fn constructor(&self, ctx: &Context) -> Option<FuncSymbolAttr> {
        constructor(ctx, self.get_operation())
    }

    /// What the construction may do, by MIR's `variant.make` core row: it
    /// is pure, and calls the constructor it names.
    pub fn effects(&self, ctx: &Context) -> Effects {
        constructor_effects(ctx, self.get_operation(), "variant.make")
    }
}

/// Upstream's op is `Pure`; one naming a constructor calls it.
#[op_interface_impl]
impl SideEffects for VariantCreateOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// VC1 to VC4, upstream's verifier over the types MIR keeps: the result
/// is a `!kgen.variant`, and a known index is in bounds and selects the
/// operand's type.
impl Verify for VariantCreateOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let result = self.result_type(ctx);
        let payload = self.get_operand(ctx).get_type(ctx);
        verify_selected(self, ctx, "kgen.variant_create", result, payload, "operand")
    }
}

/// `kgen.variant.is`: whether its `!kgen.variant` operand holds
/// alternative `index`.
#[pliron_op(
    name = "kgen.variant_is",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct VariantIsOp;

impl VariantIsOp {
    /// Whether `variant` holds alternative `index`, typed `result`.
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
impl MemoryEffectsInterface for VariantIsOp {
    fn core_mnemonic(&self) -> &'static str {
        "variant.is"
    }
}

/// Upstream's op is `Pure`.
#[op_interface_impl]
impl SideEffects for VariantIsOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        side_effects(self.effects())
    }
}

/// VI1 to VI3, upstream's verifier: the operand is a `!kgen.variant`, a
/// known index is in bounds, and the result a condition, upstream's
/// `BoolScalar` or the `Bool` MIR's tests yield (R3079).
impl Verify for VariantIsOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let variant = self.get_operand(ctx).get_type(ctx);
        selected(self, ctx, "kgen.variant_is", variant)?;
        let result = self.result_type(ctx);
        if !is_condition(ctx, result) {
            return verify_err!(
                self.loc(ctx),
                "`kgen.variant_is` yields a condition, not {}",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `kgen.variant.get`: alternative `index`'s payload of its `!kgen.variant`
/// operand, which MIR's `variant.get` checks the tag of.
#[pliron_op(
    name = "kgen.variant_get",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct VariantGetOp;

impl VariantGetOp {
    /// Alternative `index`'s payload of `variant`, typed `result`.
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
impl MemoryEffectsInterface for VariantGetOp {
    fn core_mnemonic(&self) -> &'static str {
        "variant.get"
    }
}

/// Upstream's op is `Pure`; MIR's traps on a wrong tag, which writes
/// nothing.
#[op_interface_impl]
impl SideEffects for VariantGetOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        side_effects(self.effects())
    }
}

/// VG1 to VG4, upstream's verifier over the types MIR keeps: the operand
/// is a `!kgen.variant`, and a known index is in bounds and selects the
/// result's type.
impl Verify for VariantGetOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let variant = self.get_operand(ctx).get_type(ctx);
        let result = self.result_type(ctx);
        verify_selected(self, ctx, "kgen.variant_get", variant, result, "result")
    }
}

/// Verify the alternative `op` selects against its payload.
///
/// `op`, named `name`, selects of the `!kgen.variant` typed `variant` an
/// alternative that a value typed `payload`, its `role`, is accessed as
/// ([`accessible_as`]), when its index is known and the alternative is
/// not parametric.
pub fn verify_selected(
    op: &dyn Op,
    ctx: &Context,
    name: &str,
    variant: TypeHandle,
    payload: TypeHandle,
    role: &str,
) -> Result<()> {
    let Some((index, alternative)) = selected(op, ctx, name, variant)? else {
        return Ok(());
    };
    if !is_parametric(ctx, alternative) && !accessible_as(ctx, payload, alternative) {
        return verify_err!(
            op.loc(ctx),
            "`{name}`'s {role} type {} does not match alternative {index}, {}",
            payload.disp(ctx),
            alternative.disp(ctx)
        );
    }
    Ok(())
}

/// The known index `op` carries and the alternative it selects.
///
/// The alternative is of the `!kgen.variant` typed `variant`, and `None`
/// stands for a parametric index. A variant of another type, a missing
/// index, and one out of bounds are refused, naming `op` as `name`.
pub fn selected(
    op: &dyn Op,
    ctx: &Context,
    name: &str,
    variant: TypeHandle,
) -> Result<Option<(u64, TypeHandle)>> {
    let Some(VariantType(alternatives)) = read::<VariantType>(ctx, variant) else {
        return verify_err!(
            op.loc(ctx),
            "`{name}` takes a `!kgen.variant`, not {}",
            variant.disp(ctx)
        );
    };
    let Some(index) = gep_index(ctx, op.get_operation()) else {
        return verify_err!(op.loc(ctx), "`{name}` carries its `index`");
    };
    let GepIndex::Known(index) = index else {
        return Ok(None);
    };
    let Some(alternative) = usize::try_from(index)
        .ok()
        .and_then(|index| alternatives.get(index))
    else {
        return verify_err!(
            op.loc(ctx),
            "`{name}`'s index {index} is out of bounds of {} alternatives",
            alternatives.len()
        );
    };
    Ok(Some((index, *alternative)))
}

#[cfg(test)]
mod tests;
