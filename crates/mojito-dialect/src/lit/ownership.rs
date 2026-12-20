//! Upstream LIT's ownership ops (`LITOps.td`).
//!
//! They are `lit.ownership.use`, `lit.ownership.mark_initialized`, and
//! `lit.ownership.mark_destroyed`, spelled `lit.ownership_use`,
//! `lit.ownership_mark_initialized`, and `lit.ownership_mark_destroyed`, as
//! Pliron's op names are identifiers.
//!
//! Each reads or writes no storage: `CheckLifetimes` and destructor
//! insertion read them, and `LowerLIT` erases them.
//!
//! - `lit.ownership.use` uses a slot, which stays live up to it, as
//!   upstream's parser marks a binding it keeps alive. It stands for MIR's
//!   `lifetime.keep_alive`, which extends an owner's live range through a
//!   closure invocation.
//! - `lit.ownership.mark_initialized` marks a place initialized without
//!   writing it, so a constructor may fill its storage through pointers.
//!   It stands for MIR's `ownership.mark_initialized`, carrying the place's
//!   `mojito.place`.
//! - `lit.ownership.mark_destroyed` ends a place's value without running
//!   its destructor. Carrying the place's `mojito.place`, it stands for
//!   MIR's `ownership.mark_destroyed`. Carrying none, its operand a slot,
//!   it is the exit `mark_destroyed` upstream ends a `deinit` parameter or
//!   pack with once its parts are destroyed, MIR's `consume.var`.

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::pliron_op;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::value::Value;
use pliron::verify_err;

use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::mojito::slot::{PlaceAttr, carried_place, is_place_reference, is_slot, set_place};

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

/// `lit.ownership.mark_initialized`: the place its operand, a place's
/// reference, refers to, initialized from here without a write.
#[pliron_op(
    name = "lit.ownership_mark_initialized",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<0>
    ]
)]
pub struct MarkInitializedOp;

impl MarkInitializedOp {
    /// The place `reference` refers to, keeping `place`, marked
    /// initialized.
    pub fn new(ctx: &mut Context, reference: Value, place: PlaceAttr) -> Self {
        let op: Self = new_op(ctx, Vec::new(), vec![reference], 0);
        set_place(ctx, op.get_operation(), place);
        op
    }
}

/// MI1 and MI2: the op carries its `mojito.place`, and marks a place's
/// reference.
impl Verify for MarkInitializedOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation();
        if carried_place(ctx, op).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`lit.ownership_mark_initialized` carries its `mojito.place`"
            );
        }
        verify_marked_place(ctx, op, self.get_operand(ctx))
    }
}

/// `lit.ownership.mark_destroyed`: the value of the place its operand, a
/// place's reference, refers to, ended without its destructor.
#[pliron_op(
    name = "lit.ownership_mark_destroyed",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<0>
    ]
)]
pub struct MarkDestroyedOp;

impl MarkDestroyedOp {
    /// The value `reference` refers to ended: a place's, keeping `place`,
    /// or with none, the value of the slot `reference` is.
    pub fn new(ctx: &mut Context, reference: Value, place: Option<PlaceAttr>) -> Self {
        let op: Self = new_op(ctx, Vec::new(), vec![reference], 0);
        if let Some(place) = place {
            set_place(ctx, op.get_operation(), place);
        }
        op
    }

    /// What the place it ends keeps beyond its steps; `None` for a slot's
    /// exit.
    pub fn place(&self, ctx: &Context) -> Option<PlaceAttr> {
        carried_place(ctx, self.get_operation())
    }
}

/// MD1 and MD2: the op marks a place's reference, and, carrying no
/// `mojito.place`, a slot.
impl Verify for MarkDestroyedOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operand = self.get_operand(ctx);
        verify_marked_place(ctx, self.get_operation(), operand)?;
        if self.place(ctx).is_none() && !is_slot(ctx, operand) {
            return verify_err!(
                self.loc(ctx),
                "`lit.ownership_mark_destroyed` carrying no `mojito.place` ends a slot"
            );
        }
        Ok(())
    }
}

/// `reference`, the operand of the marker `op`, is a place's reference.
pub(crate) fn verify_marked_place(
    ctx: &Context,
    op: Ptr<Operation>,
    reference: Value,
) -> Result<()> {
    if !is_place_reference(ctx, reference) {
        return verify_err!(
            op.deref(ctx).loc(),
            "`{}` marks a place's reference, a slot or its step",
            op_name(ctx, op)
        );
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
