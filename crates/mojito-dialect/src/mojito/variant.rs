//! The gap of the variant reads: `mojito.variant_tag`, the active case's
//! index an `enum`'s storage reads.
//!
//! An `enum`'s storage is the intrinsic `Variant` whose
//! `get_discriminant()` MIR lowers to `variant.tag`. Upstream's storage is
//! a library struct beside an explicit `__EnumTag[n]` field, which its
//! `get_discriminant` reads through a `kgen.struct.gep` and a `pop.load`,
//! so no upstream op reads a `!kgen.variant` value's discriminant (R1408).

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

use mojito_types::types::Ty;

use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::hlcf::ops::new_op;
use crate::kgen::types::VariantType;
use crate::types::{import_type, read};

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
