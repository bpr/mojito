//! The gap of a run-time check: `mojito.trap_if`.
//!
//! The VM traps on a zero divisor, a dangling or freed pointer, a lane past
//! its vector, and a `Variant` read at another tag. Upstream checks none of
//! these in an op: its library asserts them or leaves them undefined. The
//! passes of the lowering to LLVM write each check as one of these ops, and
//! `lower-control-flow`, which makes every other block, branches from it to
//! the function's one block for its category. No import builds one: MIR has
//! no form it stands for.

use pliron::builtin::attributes::IntegerAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface,
};
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::pliron_op;
use pliron::op::Op;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::utils::apint::{APInt, bw};
use pliron::value::Value;
use pliron::verify_err;

use crate::hlcf::ops::new_op;

pliron::dict_key!(
    /// The key of a `mojito.trap_if`'s category, the `i32` the runtime's
    /// `mjrt_trap` takes ([`IntegerAttr`]).
    ATTR_KEY_MOJITO_TRAP_CATEGORY,
    "mojito_trap_category"
);

/// `mojito.trap_if`: ends the program with its trap category when its `i1`
/// operand holds, and does nothing otherwise.
#[pliron_op(
    name = "mojito.trap_if",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<0>
    ]
)]
pub struct TrapIfOp;

impl TrapIfOp {
    /// A trap with the runtime's code `category` when `condition` holds.
    pub fn new(ctx: &mut Context, condition: Value, category: u32) -> Self {
        let op: Self = new_op(ctx, Vec::new(), vec![condition], 0);
        let ty = IntegerType::get(ctx, 32, Signedness::Signless);
        let category = IntegerAttr::new(ty, APInt::from_u32(category, bw(32)));
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_TRAP_CATEGORY.clone(), category);
        op
    }

    /// The category it traps with; `None` in a malformed op.
    pub fn category(&self, ctx: &Context) -> Option<IntegerAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<IntegerAttr>(&ATTR_KEY_MOJITO_TRAP_CATEGORY)
            .cloned()
    }
}

/// TI1: its condition is an `i1`. TI2: it names its category, an `i32`.
impl Verify for TrapIfOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let condition = self.get_operand(ctx).get_type(ctx);
        if condition
            .deref(ctx)
            .downcast_ref::<IntegerType>()
            .is_none_or(|ty| ty.width() != 1)
        {
            return verify_err!(self.loc(ctx), "`mojito.trap_if` expected an `i1` condition");
        }
        if self
            .category(ctx)
            .is_none_or(|category| category.get_type().deref(ctx).width() != 32)
        {
            return verify_err!(
                self.loc(ctx),
                "`mojito.trap_if` expected an `i32` `mojito_trap_category`"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
