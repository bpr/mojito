//! What drop elaboration's liveness reads of each op standing for a MIR
//! instruction, beside its register-loan step.
//!
//! That is the slots and places it reads (MIR's `instruction_uses`), the
//! slot it defines whole, the slots it moves out or tears down, and
//! whether it consumes the places it reads, as MIR's `effects` reads the
//! instruction.

use std::ops::Range;

use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::Ptr;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::value::Value;

use mojito_mir::mir::value_set::ValueRef;

use super::super::facts::{VarId, through};
use super::{StepReader, call_split};
use crate::kgen::pog::OptionalNumber;
use crate::lit::ownership::{MarkDestroyedOp, MarkInitializedOp, OwnershipUseOp};
use crate::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp};
use crate::mojito::lifecycle::DestroyOp;
use crate::mojito::loan::{LoanOperands, LoansEstablishOp};
use crate::mojito::slot::RefMakeOp;
use crate::transforms::callees::deinit_receiver;

/// What drop liveness reads of one op, MIR's reading of the instruction
/// it stands for. An op standing for none reads, defines, and ends
/// nothing.
#[derive(Default)]
pub struct OpAccesses {
    /// The slots and places it reads, in MIR's order.
    pub used: Vec<Used>,
    /// Whether it is a store into a place, MIR's `place.store`, whose one
    /// place's owned part it defines.
    pub store: bool,
    /// Whether it consumes the places it reads: a move out of a place, a
    /// place's death, or a place marked destroyed.
    pub consuming: bool,
    /// Whether it makes a handle only a rewritten parameter's whole
    /// writes go through, which reads nothing.
    pub write_handle: bool,
    /// The rewritten parameter it writes whole.
    pub rewrite: Option<VarId>,
    /// The slot a mark of its whole value initializes.
    pub marked_whole: Option<VarId>,
    /// The slot it defines whole, MIR's `var.def`.
    pub def: Option<VarId>,
    /// For an in-place definition: the value it binds.
    pub in_place: Option<Value>,
    /// The slot it tears down: a death of a slot, or its end.
    pub teardown: Option<VarId>,
    /// The slots it moves out or ends whole, MIR's `vars_moved`.
    pub moved: Vec<VarId>,
}

/// One read of an op: a slot, or a place.
pub enum Used {
    Var(VarId),
    Place(PlaceUse),
}

/// A place an op reads, as drop liveness reads it.
pub struct PlaceUse {
    /// The part its leading owned steps reach ([`ValueSet::reach`]).
    ///
    /// [`ValueSet::reach`]: mojito_mir::mir::value_set::ValueSet::reach
    pub access: ValueRef,
    /// The slot it is reached through.
    pub through: Option<VarId>,
    /// The laid-out part it names exactly, not through a reference.
    pub part: Option<Range<u32>>,
    /// Whether it is a rewritten parameter's whole referent.
    pub rewrites: bool,
    /// Whether it is the place a `deinit`-receiver call consumes.
    pub receiver: bool,
}

impl StepReader<'_> {
    /// What drop liveness reads of `op`, an op standing for a MIR
    /// instruction.
    pub(super) fn accesses(&self, op: Ptr<Operation>) -> Result<OpAccesses> {
        let ctx = self.ctx;
        let body = self.body;
        let values = self.values;
        let mut accesses = OpAccesses {
            moved: self.body.moved_slots(op)?,
            def: self.body.defined_slot(op)?,
            ..OpAccesses::default()
        };
        if let Some(establish) = Operation::get_op::<LoansEstablishOp>(op, ctx) {
            let attr = establish.loans(ctx).map_or_else(|| body.shape(), Ok)?;
            let lent = LoanOperands::of(ctx, op, attr.loans.len());
            for (loan, place) in attr.loans.iter().zip(lent.places) {
                let through = match loan.through {
                    OptionalNumber::Some(slot) => Some(slot),
                    OptionalNumber::Absent => None,
                };
                accesses.used.push(self.place_use(place, through, false)?);
            }
        } else if let Some(make) = Operation::get_op::<RefMakeOp>(op, ctx) {
            if values.is_write_handle(make.get_result(ctx)) {
                accesses.write_handle = true;
            } else {
                let attr = make.place(ctx).map_or_else(|| body.shape(), Ok)?;
                let place = self.place_use(make.get_operand(ctx), through(&attr), false)?;
                accesses.used.push(place);
            }
        } else if Operation::is_op::<RefLoadOp>(op, ctx)
            || Operation::is_op::<LoadConsumeOp>(op, ctx)
        {
            let reference = op.deref(ctx).get_operand(0);
            match &Access::carried(ctx, op)[..] {
                [Access::Use(_)] => accesses.used.push(Used::Var(body.slot(reference)?)),
                [Access::Place(attr)] => {
                    accesses.consuming = Operation::is_op::<LoadConsumeOp>(op, ctx);
                    accesses
                        .used
                        .push(self.place_use(reference, through(attr), false)?);
                }
                _ => {}
            }
        } else if Operation::is_op::<RefStoreOp>(op, ctx) {
            let operation = op.deref(ctx);
            let (value, reference) = (operation.get_operand(0), operation.get_operand(1));
            match &Access::carried(ctx, op)[..] {
                [Access::Place(attr)] => {
                    accesses.store = true;
                    accesses
                        .used
                        .push(self.place_use(reference, through(attr), false)?);
                }
                [Access::Store(attr)] if attr.in_place => accesses.in_place = Some(value),
                [] => accesses.rewrite = values.rewrite(ctx, op),
                _ => {}
            }
        } else if let Some(keep) = Operation::get_op::<OwnershipUseOp>(op, ctx) {
            accesses
                .used
                .push(Used::Var(body.slot(keep.get_operand(ctx))?));
        } else if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) {
            let reference = destroy.get_operand(ctx);
            match destroy.place(ctx) {
                Some(attr) => {
                    accesses.consuming = true;
                    accesses
                        .used
                        .push(self.place_use(reference, through(&attr), false)?);
                }
                None => accesses.teardown = Some(body.slot(reference)?),
            }
        } else if let Some(mark) = Operation::get_op::<MarkInitializedOp>(op, ctx) {
            let reference = mark.get_operand(ctx);
            let attr =
                crate::mojito::slot::carried_place(ctx, op).map_or_else(|| body.shape(), Ok)?;
            let (root, path) = body.place_keys(reference)?;
            if path.is_empty() {
                accesses.marked_whole = Some(root);
            }
            accesses
                .used
                .push(self.place_use(reference, through(&attr), false)?);
        } else if let Some(mark) = Operation::get_op::<MarkDestroyedOp>(op, ctx) {
            let reference = mark.get_operand(ctx);
            match mark.place(ctx) {
                Some(attr) => {
                    accesses.consuming = true;
                    accesses
                        .used
                        .push(self.place_use(reference, through(&attr), false)?);
                }
                None => accesses.teardown = Some(body.slot(reference)?),
            }
        } else if let Some(call) = call_split(ctx, op) {
            // A call reads the storage each by-address operand addresses,
            // as upstream's `lit.call` uses its `!lit.ref` operands, and
            // the root of each captured owner.
            let receiver = deinit_receiver(ctx, op, self.declarations);
            for operand in call
                .leading
                .into_iter()
                .chain(call.arguments.iter().copied())
            {
                let Some(make) = operand
                    .defining_op()
                    .and_then(|defining| Operation::get_op::<RefMakeOp>(defining, ctx))
                else {
                    continue;
                };
                if body.addressed(operand)?.is_none() {
                    continue;
                }
                let attr = make.place(ctx).map_or_else(|| body.shape(), Ok)?;
                let place = self.place_use(
                    make.get_operand(ctx),
                    through(&attr),
                    receiver == Some(operand),
                )?;
                accesses.used.push(place);
            }
            for root in &call.captures {
                accesses.used.push(Used::Var(body.slot(*root)?));
            }
        }
        Ok(accesses)
    }

    /// The place `reference` reaches, accessed through `through`, as drop
    /// liveness reads it; `receiver` when a `deinit`-receiver call
    /// consumes it.
    fn place_use(&self, reference: Value, through: Option<VarId>, receiver: bool) -> Result<Used> {
        let body = self.body;
        let values = self.values;
        let (root, path) = body.place_keys(reference)?;
        let part = match through {
            Some(_) => None,
            None => match body.owned_path(reference)? {
                (root, Some(path)) => values.set().part(root, &path),
                (_, None) => None,
            },
        };
        Ok(Used::Place(PlaceUse {
            access: values.access(body, reference)?,
            through,
            part,
            rewrites: path.is_empty() && through == Some(root) && values.is_rewritten(root),
            receiver,
        }))
    }
}
