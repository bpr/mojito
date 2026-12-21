//! What the lifetime scan reads of one body's interior origins: the
//! generations its `mojito.loans_establish` ops install, what each op does
//! to the generations reaching it, and the reference slots it reads, each
//! with the span MIR reports it at (MIR's `collect_interior_generations`,
//! `transfer_interior_instruction`, and `interior_reference_uses`).
//!
//! A place reads its root slot and the slot it is reached through, as a
//! reference-bearing aggregate slot can carry a generation as well as a
//! reference. The rules that stale and check the generations are
//! [`mojito_mir::mir::interior_lattice`]'s.

use std::collections::HashMap;

use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::{Context, Ptr};
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::value::Value;

use mojito_common::token::SourceSpan;
use mojito_mir::mir::MirInteriorOrigin;
use mojito_mir::mir::interior_lattice::{
    InteriorGeneration, InteriorGenerations, InteriorState, first_use_per_reference,
};
use mojito_mir::mir::loan_lattice::LoanPlace;

use super::facts::{Body, VarId, through};
use crate::export::value_register;
use crate::kgen::call::{CallIndirectOp, CallOp, CallParamOp, RaiseEdgeInterface};
use crate::kgen::pog::OptionalNumber;
use crate::lit::origin::PayloadSeg;
use crate::lit::ownership::MarkDestroyedOp;
use crate::lit::pack::RefPackCreateOp;
use crate::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp};
use crate::mojito::call::CallMethodOp;
use crate::mojito::lifecycle::DestroyOp;
use crate::mojito::loan::{InteriorsInvalidateOp, LoanOperands, LoansEstablishOp, OptionalPath};
use crate::mojito::slot::RefMakeOp;
use crate::rewriter::operands;
use crate::transforms::callees::deinit_receiver;

/// What the lifetime scan reads of one body's interior origins.
pub(super) struct InteriorFacts {
    pub(super) generations: InteriorGenerations,
    ops: HashMap<Ptr<Operation>, InteriorOp>,
}

impl InteriorFacts {
    /// The interior facts of the body `body` reads, its ops in MIR's order
    /// `ordered`; `None` when it installs no interior generation.
    ///
    /// # Errors
    ///
    /// A shape the scan cannot read: a place no chain of steps leads to
    /// from a slot, an access or a root without its slot, a marker not
    /// named after its register, or a path that does not export.
    pub(super) fn of(
        ctx: &Context,
        ordered: &[Ptr<Operation>],
        body: &Body<'_>,
    ) -> Result<Option<Self>> {
        let mut generations = InteriorGenerations::new();
        for &op in ordered {
            if let Some(establish) = Operation::get_op::<LoansEstablishOp>(op, ctx) {
                let attr = establish.loans(ctx).map_or_else(|| body.shape(), Ok)?;
                let lent = LoanOperands::of(ctx, op, attr.loans.len());
                let mut roots = lent.roots.into_iter();
                let mut origins = Vec::new();
                for loan in &attr.loans {
                    if let OptionalPath::Some(path) = &loan.interior {
                        let root = roots.next().map_or_else(|| body.shape(), Ok)?;
                        origins.push(origin(ctx, body, root, path)?);
                    }
                }
                if let Some(generation) = InteriorGeneration::of(origins) {
                    generations.insert(value_register(ctx, establish.get_result(ctx))?, generation);
                }
            }
        }
        if generations.is_empty() {
            return Ok(None);
        }
        let reader = OpReader { ctx, body };
        let mut ops = HashMap::new();
        for &op in ordered {
            let mut interior = reader.op(op)?;
            if interior.transfer.is_some() || !interior.uses.is_empty() {
                first_use_per_reference(&mut interior.uses);
                ops.insert(op, interior);
            }
        }
        Ok(Some(Self { generations, ops }))
    }

    /// Apply `op`'s transfer to `state`.
    pub(super) fn transfer(&self, state: &mut InteriorState, op: Ptr<Operation>) {
        let generations = &self.generations;
        match self.ops.get(&op).and_then(|op| op.transfer.as_ref()) {
            Some(Transfer::End(var)) => state.end(*var),
            Some(Transfer::Establish { reference, marker }) => {
                state.establish(*reference, *marker, generations);
            }
            Some(Transfer::MovedRoot { root, at, ends }) => {
                state.invalidate_rooted_at(*root, generations, || at.clone());
                if *ends {
                    state.end(*root);
                }
            }
            Some(Transfer::Invalidate {
                base,
                except,
                include_base_generation,
                at,
            }) => state.invalidate((base, *include_base_generation), *except, at, generations),
            None => {}
        }
    }

    /// The reference slots `op` reads, each at the span MIR reports it at,
    /// first use first.
    pub(super) fn uses(&self, op: Ptr<Operation>) -> &[(VarId, SourceSpan)] {
        self.ops.get(&op).map_or(&[], |op| op.uses.as_slice())
    }
}

/// What the lifetime scan reads of one op's interior origins.
#[derive(Default)]
struct InteriorOp {
    /// The reference slots it reads, each at the span MIR reports it at.
    uses: Vec<(VarId, SourceSpan)>,
    transfer: Option<Transfer>,
}

/// What an op does to the interior generations reaching it.
enum Transfer {
    /// A slot's value ends: it carries no generation.
    End(VarId),
    /// The slot `reference` now holds the generation `marker`.
    Establish { reference: VarId, marker: u32 },
    /// The storage of `root` is moved away at `at`, staling every
    /// generation rooted at it; `ends` when the move also ends the slot's
    /// own value.
    MovedRoot {
        root: VarId,
        at: SourceSpan,
        ends: bool,
    },
    /// A mutation of `base` at `at` stales the generations it reaches,
    /// sparing `except`'s own.
    Invalidate {
        base: MirInteriorOrigin,
        except: Option<VarId>,
        include_base_generation: bool,
        at: SourceSpan,
    },
}

/// The reader of one body's ops.
struct OpReader<'a> {
    ctx: &'a Context,
    body: &'a Body<'a>,
}

impl OpReader<'_> {
    /// What `op` reads and does to the generations reaching it, as MIR's
    /// `interior_reference_uses` and `transfer_interior_instruction` read
    /// the instruction it stands for.
    fn op(&self, op: Ptr<Operation>) -> Result<InteriorOp> {
        let ctx = self.ctx;
        let body = self.body;
        let mut interior = InteriorOp::default();
        if let Some(establish) = Operation::get_op::<LoansEstablishOp>(op, ctx) {
            let attr = establish.loans(ctx).map_or_else(|| body.shape(), Ok)?;
            let lent = LoanOperands::of(ctx, op, attr.loans.len());
            let marker = establish.get_result(ctx);
            let span = body.span(marker)?;
            for (loan, place) in attr.loans.iter().zip(lent.places) {
                let place = body.place(place, through_slot(&loan.through))?;
                read(&mut interior, &place, &span);
            }
            let reference = lent.reference.map_or_else(|| body.shape(), Ok)?;
            interior.transfer = Some(Transfer::Establish {
                reference: body.slot(reference)?,
                marker: value_register(ctx, marker)?,
            });
        } else if let Some(make) = Operation::get_op::<RefMakeOp>(op, ctx) {
            let place = body.made(make)?;
            read(&mut interior, &place, &body.span(make.get_result(ctx))?);
        } else if Operation::is_op::<RefLoadOp>(op, ctx)
            || Operation::is_op::<LoadConsumeOp>(op, ctx)
        {
            let consumes = Operation::is_op::<LoadConsumeOp>(op, ctx);
            let reference = op.deref(ctx).get_operand(0);
            let span = body.span(op.deref(ctx).get_result(0))?;
            match &Access::carried(ctx, op)[..] {
                [Access::Use(attr)] => {
                    let var = body.slot(reference)?;
                    interior.uses.push((var, span.clone()));
                    // Moving a slot out relocates the storage its interior
                    // generations designate: each rooted at it is stale.
                    if attr.mode.export().moves() {
                        interior.transfer = Some(Transfer::MovedRoot {
                            root: var,
                            at: span,
                            ends: true,
                        });
                    }
                }
                [Access::Place(attr)] => {
                    let place = body.place(reference, through(attr))?;
                    read(&mut interior, &place, &span);
                    if consumes && place.path.is_empty() {
                        interior.transfer = Some(Transfer::MovedRoot {
                            root: place.root,
                            at: span,
                            ends: false,
                        });
                    }
                }
                _ => {}
            }
        } else if Operation::is_op::<RefStoreOp>(op, ctx) {
            if let [Access::Place(attr)] = &Access::carried(ctx, op)[..] {
                let [value, reference] = operands(ctx, op)[..] else {
                    return body.shape();
                };
                let place = body.place(reference, through(attr))?;
                read(&mut interior, &place, &body.span(value)?);
            }
        } else if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) {
            let reference = destroy.get_operand(ctx);
            match destroy.place(ctx) {
                Some(attr) => {
                    let place = body.place(reference, through(&attr))?;
                    read(&mut interior, &place, &body.slots.register_zero);
                }
                None => interior.transfer = Some(Transfer::End(body.slot(reference)?)),
            }
        } else if let Some(mark) = Operation::get_op::<MarkDestroyedOp>(op, ctx) {
            // A `deinit` parameter's or pack's end before the exit.
            if mark.place(ctx).is_none() {
                interior.transfer = Some(Transfer::End(body.slot(mark.get_operand(ctx))?));
            }
        } else if let Some(create) = Operation::get_op::<RefPackCreateOp>(op, ctx) {
            // A variadic pack is formed once every argument is evaluated,
            // so it reads each element reference there.
            let span = body.span(create.get_result(ctx))?;
            for element in operands(ctx, op) {
                if let Some(make) = element
                    .defining_op()
                    .and_then(|make| Operation::get_op::<RefMakeOp>(make, ctx))
                {
                    read(&mut interior, &body.made(make)?, &span);
                }
            }
        } else if let Some(invalidate) = Operation::get_op::<InteriorsInvalidateOp>(op, ctx) {
            let attr = invalidate
                .invalidate(ctx)
                .map_or_else(|| body.shape(), Ok)?;
            let (root, except) = match operands(ctx, op)[..] {
                [root] => (root, None),
                [root, except] => (root, Some(body.slot(except)?)),
                _ => return body.shape(),
            };
            interior.transfer = Some(Transfer::Invalidate {
                base: origin(ctx, body, root, &attr.path)?,
                except,
                include_base_generation: attr.include_base_generation,
                at: body.span(invalidate.get_result(ctx))?,
            });
        } else {
            self.call(op, &mut interior)?;
        }
        Ok(interior)
    }

    /// A call's reads: a `deinit`-receiver method call consuming a part of
    /// its receiver reads it there, as upstream's `checkConsume` checks the
    /// interior origins reachable through a consumed operand; then every
    /// call reads each by-address operand once every argument is
    /// evaluated, as upstream's call reads its `!lit.ref` operands. A whole
    /// `deinit` receiver's value ends.
    fn call(&self, op: Ptr<Operation>, interior: &mut InteriorOp) -> Result<()> {
        let ctx = self.ctx;
        let body = self.body;
        let method =
            Operation::is_op::<CallMethodOp>(op, ctx) || Operation::is_op::<CallParamOp>(op, ctx);
        let direct =
            Operation::is_op::<CallOp>(op, ctx) || Operation::is_op::<CallIndirectOp>(op, ctx);
        if !method && !direct {
            return Ok(());
        }
        let dynamic = Operation::get_op_dyn(op, ctx);
        let Some(call) = op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())
            .and_then(|call| call.call_operands(ctx))
        else {
            return Ok(());
        };
        let Some(dest) = op.deref(ctx).results().last() else {
            return body.shape();
        };
        let receiver = deinit_receiver(ctx, op, body.reader.types.declarations())
            .map(|receiver| Ok::<_, pliron::result::Error>((receiver, body.addressed(receiver)?)))
            .transpose()?;
        if method
            && let Some((receiver, Some(place))) = &receiver
            && !place.path.is_empty()
        {
            read(interior, place, &body.span(*receiver)?);
        }
        let span = body.span(dest)?;
        let leading = call.leading.filter(|_| method);
        for operand in leading.into_iter().chain(call.arguments) {
            if let Some(place) = body.addressed(operand)? {
                read(interior, &place, &span);
            }
        }
        if let Some((_, Some(place))) = receiver
            && place.path.is_empty()
        {
            interior.transfer = Some(Transfer::End(place.root));
        }
        Ok(())
    }
}

/// Read `place` at `span`: its root slot, then the slot it is reached
/// through.
fn read(interior: &mut InteriorOp, place: &LoanPlace, span: &SourceSpan) {
    interior.uses.push((place.root, span.clone()));
    if let Some(reference) = place.through {
        interior.uses.push((reference, span.clone()));
    }
}

/// The interior origin at `path` below the slot `root`.
fn origin(
    ctx: &Context,
    body: &Body<'_>,
    root: Value,
    path: &[PayloadSeg],
) -> Result<MirInteriorOrigin> {
    let params = body.reader.types.params();
    Ok(MirInteriorOrigin {
        root: body.slot(root)?,
        path: path
            .iter()
            .map(|segment| segment.export(ctx, params))
            .collect::<Result<_>>()?,
    })
}

/// The slot a loan is accessed through, when it is.
const fn through_slot(through: &OptionalNumber) -> Option<VarId> {
    match through {
        OptionalNumber::Some(slot) => Some(*slot),
        OptionalNumber::Absent => None,
    }
}
