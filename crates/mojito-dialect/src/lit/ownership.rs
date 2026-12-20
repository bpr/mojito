//! Upstream LIT's `lit.ownership.use` (`LITOps.td`), spelled
//! `lit.ownership_use`, as Pliron's op names are identifiers.
//!
//! It is a use of a slot that reads nothing: the value stays live up to
//! it, as upstream's parser marks a binding it keeps alive, and
//! `CheckLifetimes` reads it as a use. It stands for MIR's
//! `lifetime.keep_alive`, which extends an owner's live range through a
//! closure invocation, and `lower-lit` erases it after drop elaboration.

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface,
};
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::pliron_op;
use pliron::op::Op;
use pliron::result::Result;
use pliron::value::Value;
use pliron::verify_err;

use crate::hlcf::ops::new_op;
use crate::mojito::slot::is_slot;

/// `lit.ownership.use`: its operand, a slot, used and kept live.
#[pliron_op(
    name = "lit.ownership_use",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<0>
    ]
)]
pub struct OwnershipUseOp;

impl OwnershipUseOp {
    /// The use of `slot`.
    pub fn new(ctx: &mut Context, slot: Value) -> Self {
        new_op(ctx, Vec::new(), vec![slot], 0)
    }
}

/// OU1: the op uses a slot.
impl Verify for OwnershipUseOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if !is_slot(ctx, self.get_operand(ctx)) {
            return verify_err!(self.loc(ctx), "`lit.ownership_use` uses no slot");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
