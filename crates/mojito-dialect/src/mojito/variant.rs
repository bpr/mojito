//! The gaps of the variant ops.
//!
//! - `mojito.variant_tag` ([`VariantTagOp`]) is the active case's index an
//!   `enum`'s storage reads. An `enum`'s storage is the intrinsic
//!   `Variant` whose `get_discriminant()` MIR lowers to `variant.tag`.
//!   Upstream's storage is a library struct beside an explicit
//!   `__EnumTag[n]` field, which its `get_discriminant` reads through a
//!   `kgen.struct.gep` and a `pop.load`, so no upstream op reads a
//!   `!kgen.variant` value's discriminant (R1408).
//! - `mojito.variant_take` ([`VariantTakeOp`]) moves a payload out of a
//!   consumed variant register, MIR's `variant.take`. Upstream's
//!   `_VariantStorage.unwrap` takes it from the storage's memory, a
//!   `pop.load` through `pop.variant.bitcast`.
//! - `mojito.variant_copy` ([`VariantCopyOp`]) is a fresh variant holding
//!   a copy of its operand's payload, MIR's `variant.copy`. Upstream's
//!   `_DefaultVariantStorage.__init__(copy=)` stores the discriminant and
//!   copies the payload in place through `pop.variant.bitcast`.
//! - `mojito_constructor` ([`ATTR_KEY_MOJITO_CONSTRUCTOR`]) is the member a
//!   `kgen.variant_create` or a `mojito.variant_copy` runs over the
//!   payload, MIR's `constructor`. Upstream runs it on the storage's
//!   memory, and its `kgen.variant.create` moves by bits.

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_mir::mir::core::{EffectRule, Effects, core_op};
use mojito_types::types::Ty;

use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::hlcf::ops::new_op;
use crate::kgen::call::FuncSymbolAttr;
use crate::kgen::memory::{GepIndex, gep_index, set_gep_index};
use crate::kgen::types::VariantType;
use crate::kgen::variant::{selected, verify_selected};
use crate::pop::memory::accessible_as;
use crate::types::{import_type, read};

pliron::dict_key!(
    /// The key of the member a `kgen.variant_create` or a
    /// `mojito.variant_copy` runs over its payload ([`FuncSymbolAttr`]).
    ATTR_KEY_MOJITO_CONSTRUCTOR,
    "mojito_constructor"
);

/// Give `op` the `mojito_constructor` `member`, or none.
pub fn set_constructor(ctx: &Context, op: Ptr<Operation>, member: Option<FuncSymbolAttr>) {
    if let Some(member) = member {
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_CONSTRUCTOR.clone(), member);
    }
}

/// Remove `op`'s `mojito_constructor`, if any.
pub fn clear_constructor(ctx: &Context, op: Ptr<Operation>) {
    op.deref_mut(ctx)
        .attributes
        .0
        .remove(&ATTR_KEY_MOJITO_CONSTRUCTOR);
}

/// `op`'s `mojito_constructor`; `None` without one.
pub fn constructor(ctx: &Context, op: Ptr<Operation>) -> Option<FuncSymbolAttr> {
    op.deref(ctx)
        .attributes
        .get::<FuncSymbolAttr>(&ATTR_KEY_MOJITO_CONSTRUCTOR)
        .cloned()
}

/// What `op`, standing for the MIR form `mnemonic` whose core row's
/// effects follow from its constructor, may do: the row's effects, and a
/// call when it names a constructor.
pub fn constructor_effects(ctx: &Context, op: Ptr<Operation>, mnemonic: &str) -> Effects {
    let Some(EffectRule::Constructor(effects)) = core_op(mnemonic).map(|row| row.effects) else {
        return Effects::ANY;
    };
    if constructor(ctx, op).is_some() {
        effects.with(Effects::CALLS)
    } else {
        effects
    }
}

/// `mojito.variant_tag`: the index of the case the `!kgen.variant`
/// operand holds, an `Int`, as MIR's `variant.tag` reads it.
#[pliron_op(
    name = "mojito.variant_tag",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct VariantTagOp;

impl VariantTagOp {
    /// The index of the case `variant` holds, typed `result`.
    pub fn new(ctx: &mut Context, variant: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![variant], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for VariantTagOp {
    fn core_mnemonic(&self) -> &'static str {
        "variant.tag"
    }
}

#[op_interface_impl]
impl SideEffects for VariantTagOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        side_effects(self.effects())
    }
}

/// VT1 and VT2, MIR's rule: the operand is a `!kgen.variant` and the result
/// an `Int`.
impl Verify for VariantTagOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operand = self.get_operand(ctx).get_type(ctx);
        if read::<VariantType>(ctx, operand).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`mojito.variant_tag` reads a `!kgen.variant`, not {}",
                operand.disp(ctx)
            );
        }
        let result = self.result_type(ctx);
        if result != import_type(ctx, &Ty::int())? {
            return verify_err!(
                self.loc(ctx),
                "`mojito.variant_tag` yields an `Int`, not {}",
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `mojito.variant_take`: alternative `index`'s payload moved out of the
/// consumed `!kgen.variant` operand, whatever its tag.
#[pliron_op(
    name = "mojito.variant_take",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct VariantTakeOp;

impl VariantTakeOp {
    /// Alternative `index`'s payload moved out of `variant`, typed
    /// `result`.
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
impl MemoryEffectsInterface for VariantTakeOp {
    fn core_mnemonic(&self) -> &'static str {
        "variant.take"
    }
}

#[op_interface_impl]
impl SideEffects for VariantTakeOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        side_effects(self.effects())
    }
}

/// VK1 to VK4, MIR's rule: the operand is a `!kgen.variant`, and a known
/// index is in bounds and selects the result's type.
impl Verify for VariantTakeOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let variant = self.get_operand(ctx).get_type(ctx);
        let result = self.result_type(ctx);
        verify_selected(self, ctx, "mojito.variant_take", variant, result, "result")
    }
}

/// `mojito.variant_copy`: a fresh `!kgen.variant` holding alternative
/// `index`, its payload a copy of the operand's, which holds that
/// alternative.
#[pliron_op(
    name = "mojito.variant_copy",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct VariantCopyOp;

impl VariantCopyOp {
    /// A copy of `variant`, which holds alternative `index`, its payload
    /// copied by `copied_by`, the `__copyinit__` MIR names, typed
    /// `result`.
    pub fn new(
        ctx: &mut Context,
        variant: Value,
        index: GepIndex,
        copied_by: Option<FuncSymbolAttr>,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![variant], 0);
        set_gep_index(ctx, op.get_operation(), index);
        set_constructor(ctx, op.get_operation(), copied_by);
        op
    }

    /// The alternative's index.
    pub fn index(&self, ctx: &Context) -> Option<GepIndex> {
        gep_index(ctx, self.get_operation())
    }

    /// The `__copyinit__` that copies the payload, when MIR names one.
    pub fn constructor(&self, ctx: &Context) -> Option<FuncSymbolAttr> {
        constructor(ctx, self.get_operation())
    }

    /// What the copy may do, by MIR's `variant.copy` core row: it reads,
    /// and calls the constructor it names.
    pub fn effects(&self, ctx: &Context) -> Effects {
        constructor_effects(ctx, self.get_operation(), "variant.copy")
    }
}

#[op_interface_impl]
impl SideEffects for VariantCopyOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// VY1 to VY3, MIR's rule: the operand is a `!kgen.variant`, a known index
/// is in bounds, and the copy is of the operand's type.
impl Verify for VariantCopyOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let variant = self.get_operand(ctx).get_type(ctx);
        selected(self, ctx, "mojito.variant_copy", variant)?;
        let result = self.result_type(ctx);
        if !accessible_as(ctx, variant, result) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.variant_copy` copies a {} into a {}",
                variant.disp(ctx),
                result.disp(ctx)
            );
        }
        Ok(())
    }
}
