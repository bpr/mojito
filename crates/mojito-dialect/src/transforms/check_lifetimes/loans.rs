//! The check of loans of places: MIR's `analyze_loans` over the ops the
//! parametric import makes, by the rules of
//! [`mojito_mir::mir::loan_lattice`].
//!
//! A reference slot holds the loan generations its `mojito.loans_establish`
//! markers install. The check walks each body twice, as MIR's does:
//! backward for the liveness of the reference slots ([`walk_backward`]),
//! and forward for the generations reaching each op ([`walk_forward`]),
//! checking each op's accesses ([`LoanFacts`]) against the loans of the
//! references live before it. Both walks follow a `lit.try`'s control
//! flow, but inside one only reads count: no op there kills a reference,
//! installs or ends a generation, or is checked.
//!
//! Upstream has no persistent-loan check: a live reference keeps its
//! origin alive inside `CheckLifetimes`, and argument exclusivity is
//! checked at the call. The port keeps MIR's verdicts and words.
//!
//! Forms the import never makes before the check are not read: MIR's
//! `ref.store` (no lowering builds it), a closure's captured places (the
//! import refuses them), and the subscript forms MIR lowering rewrites
//! into their accessors' calls before it verifies.

use std::collections::{BTreeMap, HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::{Context, Ptr};
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_common::error::OwnershipError;
use mojito_common::token::SourceSpan;
use mojito_mir::mir::loan_lattice::{
    CalleeRefParams, Lends, Loan, LoanAccess, LoanGenerationState, LoanPlace, access_conflict,
    convention_access, is_closure_storage, join_loan_generation_states, loan_conflict,
    mutable_reference_ty, reborrow_conflict, receiver_access,
};
use mojito_mir::mir::move_lattice::Key;
use mojito_mir::mir::{callable_bound_requirement, passes_receiver};
use mojito_types::origin::OriginSeg;
use mojito_types::types::Ty;

use super::facts::{Body, Reader, Slots, VarId, through};
use super::region_walk::{BackwardScan, ForwardScan, walk_backward, walk_forward};
use crate::export::{mir_ordered_ops, value_register};
use crate::kgen::call::{
    CallIndirectOp, CallOp, CallOpInterface, CallOperands, CallParamOp, RaiseEdgeInterface,
};
use crate::kgen::pog::OptionalNumber;
use crate::lit::ops::TryOp;
use crate::lit::origin::PayloadSeg;
use crate::lit::ownership::{MarkDestroyedOp, MarkInitializedOp, OwnershipUseOp};
use crate::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp};
use crate::mojito::call::{CallMethodOp, captures, name_of, spread_position};
use crate::mojito::lifecycle::DestroyOp;
use crate::mojito::loan::{LoanOperands, LoansEstablishOp, OptionalPath};
use crate::mojito::slot::{RefMakeOp, StorageGetOp, carried_place, referent};
use crate::rewriter::operands;
use crate::transforms::callees::{deinit_receiver, passed_by_address};

/// What the check of loans reads of one body beside its ops.
pub(super) struct LoanFacts {
    /// Each slot's source name.
    names: Vec<String>,
    /// The function's entry block.
    entry: Ptr<BasicBlock>,
    /// The ops outside every `lit.try`: the only ones the walks apply and
    /// check.
    outside: HashSet<Ptr<Operation>>,
    /// The loans of each generation installed outside every `lit.try`, by
    /// its marker's register.
    generations: BTreeMap<u32, Vec<Loan>>,
    /// The slots those generations are installed in.
    references: HashSet<VarId>,
    /// The interior domain of every generation's reference, by its
    /// marker's register.
    dests: BTreeMap<u32, Option<Vec<OriginSeg>>>,
    ops: HashMap<Ptr<Operation>, OpLoans>,
    /// The slots binding a mutable reference.
    mutable: HashSet<VarId>,
}

/// What the check of loans reads of one op.
#[derive(Default)]
struct OpLoans {
    /// The places it accesses, in MIR's order, each with its access and
    /// the span MIR reports it at.
    accesses: Vec<PlaceAccess>,
    /// The generation it installs.
    establish: Option<Establish>,
    /// What it does to the generations reaching it.
    transfer: Option<Transfer>,
    /// The slots it reads, which it keeps live before it.
    uses: Vec<VarId>,
    /// The slot it defines, which is dead before it.
    defines: Option<VarId>,
}

/// A place an op accesses, its access, and the span MIR reports it at.
type PlaceAccess = (LoanPlace, LoanAccess, SourceSpan);

/// A call's accesses, and the storage its captures are reached through.
type CallAccesses = (Vec<PlaceAccess>, Option<VarId>);

/// A generation a `mojito.loans_establish` installs.
struct Establish {
    reference: VarId,
    loans: Vec<Loan>,
    span: SourceSpan,
}

/// What an op does to the generations reaching it.
enum Transfer {
    /// The generation `marker` replaces those of `reference` its domain
    /// `dest` overlaps.
    Establish {
        reference: VarId,
        marker: u32,
        dest: Option<Vec<OriginSeg>>,
    },
    /// A write of the place at a path below a slot releases the interior
    /// generations it covers.
    Release(VarId, Vec<Key>),
    /// A slot's value is replaced or consumed: its generations end.
    End(VarId),
}

impl LoanFacts {
    /// The facts of the generator `function`, its calls classified by
    /// `callees`.
    ///
    /// # Errors
    ///
    /// A shape the check cannot read: a place no chain of steps leads to
    /// from a slot, an access without its slot, a marker not named after
    /// its register, or a type that does not export.
    pub(super) fn of(
        ctx: &Context,
        function: Ptr<Operation>,
        reader: &Reader<'_>,
        callees: &CalleeRefParams<'_>,
    ) -> Result<Self> {
        let slots = Slots::of(ctx, function)?;
        let body = Body::new(ctx, &slots, reader);
        let read = OpReader {
            ctx,
            body: &body,
            callees,
        };
        let mut facts = Self {
            names: slots.names.clone(),
            entry: slots.entry,
            outside: HashSet::new(),
            generations: BTreeMap::new(),
            references: HashSet::new(),
            dests: BTreeMap::new(),
            ops: HashMap::new(),
            mutable: HashSet::new(),
        };
        for (value, slot) in &slots.ref_bindings {
            if let Some(ty) = referent(ctx, value.get_type(ctx))
                && mutable_reference_ty(&reader.types.export(ctx, ty)?)
            {
                facts.mutable.insert(*slot);
            }
        }
        for op in mir_ordered_ops(ctx, function) {
            let outside = outside_try(ctx, op, function);
            if outside {
                facts.outside.insert(op);
            }
            let op_loans = read.op(op)?;
            if let Some(Transfer::Establish { marker, dest, .. }) = &op_loans.transfer {
                facts.dests.insert(*marker, dest.clone());
                if outside && let Some(establish) = &op_loans.establish {
                    facts.references.insert(establish.reference);
                    facts.generations.insert(*marker, establish.loans.clone());
                }
            }
            facts.ops.insert(op, op_loans);
        }
        Ok(facts)
    }
}

/// Check the loans of the body `facts` reads: at each op outside every
/// `lit.try`, a mutable reborrow of a shared reference, a write through a
/// reference that holds no mutable loan, or the end of a value a live
/// whole-place loan keeps alive conflicts.
pub(super) fn check_loans(
    ctx: &Context,
    facts: &LoanFacts,
) -> std::result::Result<(), OwnershipError> {
    if facts.generations.is_empty() {
        return Ok(());
    }
    // The references live just before each op, in slot order, so a
    // conflict names the same one on every run.
    let mut live_references: HashMap<Ptr<Operation>, Vec<VarId>> = HashMap::new();
    let liveness = ReferenceLiveness { facts };
    walk_backward(
        ctx,
        &liveness,
        facts.entry,
        &mut |op: Ptr<Operation>, live: &HashSet<VarId>| {
            let mut active: Vec<VarId> = live
                .iter()
                .copied()
                .filter(|var| facts.references.contains(var))
                .collect();
            if !active.is_empty() {
                active.sort_unstable();
                live_references.insert(op, active);
            }
        },
    );
    let conflict = |place: &LoanPlace, reference: VarId, span: SourceSpan| {
        loan_conflict(
            &facts.names[place.root as usize],
            &facts.names[reference as usize],
            place,
            span,
        )
    };
    let mut check = |state: &LoanGenerationState,
                     op: Ptr<Operation>|
     -> std::result::Result<(), OwnershipError> {
        if !facts.outside.contains(&op) {
            return Ok(());
        }
        let Some(op_loans) = facts.ops.get(&op) else {
            return Ok(());
        };
        let active = live_references.get(&op).map_or(&[][..], Vec::as_slice);
        let generations = &facts.generations;
        if let Some(establish) = &op_loans.establish {
            for loan in &establish.loans {
                if let Some(other) =
                    reborrow_conflict(state, generations, active, establish.reference, loan)
                {
                    return Err(conflict(&loan.place, other, establish.span.clone()));
                }
            }
            return Ok(());
        }
        for (place, access, span) in &op_loans.accesses {
            if let Some(reference) =
                access_conflict(state, generations, active, (place, *access), |reference| {
                    facts.mutable.contains(&reference)
                })
            {
                return Err(conflict(place, reference, span.clone()));
            }
        }
        Ok(())
    };
    let scan = LoanScan { facts };
    walk_forward(
        ctx,
        &scan,
        LoanGenerationState::default(),
        facts.entry,
        &mut check,
    )
    .map(|_| ())
}

/// The backward liveness of the reference slots the check reads: an op
/// outside every `lit.try` kills what it defines, and every op keeps live
/// the slots it reads.
struct ReferenceLiveness<'a> {
    facts: &'a LoanFacts,
}

impl BackwardScan for ReferenceLiveness<'_> {
    type State = HashSet<VarId>;

    fn join(&self, state: &mut HashSet<VarId>, other: &HashSet<VarId>) {
        state.extend(other);
    }

    fn transfer(&self, live: &mut HashSet<VarId>, op: Ptr<Operation>) {
        let Some(op_loans) = self.facts.ops.get(&op) else {
            return;
        };
        if self.facts.outside.contains(&op)
            && let Some(defined) = op_loans.defines
        {
            live.remove(&defined);
        }
        live.extend(&op_loans.uses);
    }
}

/// The loan generations reaching each op, which no op inside a `lit.try`
/// changes.
struct LoanScan<'a> {
    facts: &'a LoanFacts,
}

impl ForwardScan for LoanScan<'_> {
    type State = LoanGenerationState;

    fn join(
        &self,
        state: &LoanGenerationState,
        other: &LoanGenerationState,
    ) -> LoanGenerationState {
        join_loan_generation_states(state.clone(), other)
    }

    fn transfer(&self, state: &mut LoanGenerationState, op: Ptr<Operation>) {
        if !self.facts.outside.contains(&op) {
            return;
        }
        let Some(transfer) = self.facts.ops.get(&op).and_then(|op| op.transfer.as_ref()) else {
            return;
        };
        let dests = &self.facts.dests;
        let domain_of = |marker: u32| dests.get(&marker).and_then(|dest| dest.as_deref());
        match transfer {
            Transfer::Establish {
                reference,
                marker,
                dest,
            } => state.establish(*reference, *marker, dest.as_deref(), domain_of),
            Transfer::Release(root, path) => state.release_covered(*root, path, domain_of),
            Transfer::End(var) => state.end(*var),
        }
    }
}

/// The reader of one body's ops.
struct OpReader<'a> {
    ctx: &'a Context,
    body: &'a Body<'a>,
    callees: &'a CalleeRefParams<'a>,
}

impl OpReader<'_> {
    /// What `op` accesses, installs, uses, and defines, as MIR's
    /// `loan_accesses`, `transfer_loan_generation`, and `instruction_uses`
    /// read the instruction it stands for.
    fn op(&self, op: Ptr<Operation>) -> Result<OpLoans> {
        let ctx = self.ctx;
        let body = self.body;
        let mut loans = OpLoans::default();
        if let Some(establish) = Operation::get_op::<LoansEstablishOp>(op, ctx) {
            self.establish(op, establish, &mut loans)?;
        } else if let Some(make) = Operation::get_op::<RefMakeOp>(op, ctx) {
            let place = self.made(make)?;
            loans.uses.extend(place_uses(&place));
        } else if Operation::is_op::<RefLoadOp>(op, ctx)
            || Operation::is_op::<LoadConsumeOp>(op, ctx)
        {
            let consumes = Operation::is_op::<LoadConsumeOp>(op, ctx);
            let reference = op.deref(ctx).get_operand(0);
            let span = body.span(op.deref(ctx).get_result(0))?;
            match &Access::carried(ctx, op)[..] {
                // A read through a reference register reads no place.
                [] => {}
                [Access::Use(attr)] => {
                    let var = body.slot(reference)?;
                    let access = if attr.mode.export().moves() {
                        LoanAccess::End
                    } else {
                        LoanAccess::Read
                    };
                    loans
                        .accesses
                        .push((LoanPlace::root(var, None), access, span));
                    loans.uses.push(var);
                }
                [Access::Place(attr)] => {
                    let place = self.place(reference, through(attr))?;
                    let access = if consumes {
                        LoanAccess::End
                    } else {
                        LoanAccess::Read
                    };
                    loans.uses.extend(place_uses(&place));
                    loans.accesses.push((place, access, span));
                }
                _ => return body.shape(),
            }
        } else if Operation::is_op::<RefStoreOp>(op, ctx) {
            let [value, reference] = operands(ctx, op)[..] else {
                return body.shape();
            };
            match &Access::carried(ctx, op)[..] {
                // A write through a reference register writes no place.
                [] => {}
                [Access::Store(_)] => {
                    let var = body.slot(reference)?;
                    let span = body.span(value)?;
                    loans
                        .accesses
                        .push((LoanPlace::root(var, None), LoanAccess::Write, span));
                    loans.defines = Some(var);
                    loans.transfer = Some(Transfer::End(var));
                }
                [Access::Place(attr)] => {
                    let place = self.place(reference, through(attr))?;
                    loans.uses.extend(place_uses(&place));
                    loans.transfer = Some(Transfer::Release(place.root, place.path.clone()));
                    loans
                        .accesses
                        .push((place, LoanAccess::Write, body.span(value)?));
                }
                _ => return body.shape(),
            }
        } else if Operation::is_op::<OwnershipUseOp>(op, ctx) {
            loans.uses.push(body.slot(op.deref(ctx).get_operand(0))?);
        } else if Operation::is_op::<MarkInitializedOp>(op, ctx) {
            let attr = carried_place(ctx, op).map_or_else(|| body.shape(), Ok)?;
            let place = self.place(op.deref(ctx).get_operand(0), through(&attr))?;
            self.marked(place, LoanAccess::Write, &mut loans);
        } else if let Some(mark) = Operation::get_op::<MarkDestroyedOp>(op, ctx) {
            let reference = mark.get_operand(ctx);
            match mark.place(ctx) {
                Some(attr) => {
                    let place = self.place(reference, through(&attr))?;
                    self.marked(place, LoanAccess::End, &mut loans);
                }
                // A `deinit` parameter's or pack's end before the exit.
                None => loans.transfer = Some(Transfer::End(body.slot(reference)?)),
            }
        } else if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) {
            let reference = destroy.get_operand(ctx);
            if let Some(attr) = destroy.place(ctx) {
                let place = self.place(reference, through(&attr))?;
                self.marked(place, LoanAccess::End, &mut loans);
            } else {
                let var = body.slot(reference)?;
                let span = SourceSpan::new(None, (0, 0));
                loans
                    .accesses
                    .push((LoanPlace::root(var, None), LoanAccess::End, span));
                loans.transfer = Some(Transfer::End(var));
            }
        } else if Operation::is_op::<StorageGetOp>(op, ctx) {
            // A subscript no contract binds reads each storage its operands
            // address.
            let span = body.span(op.deref(ctx).get_result(0))?;
            for operand in operands(ctx, op) {
                if let Some(place) = self.subscripted(operand)? {
                    loans.uses.extend(place_uses(&place));
                    loans.accesses.push((place, LoanAccess::Read, span.clone()));
                }
            }
        } else if let Some(call) = self.call_operands(op) {
            self.call(op, &call, &mut loans)?;
        }
        Ok(loans)
    }

    /// A `mojito.loans_establish`'s generation: its loans, the uses of
    /// their places, and its transfer.
    fn establish(
        &self,
        op: Ptr<Operation>,
        establish: LoansEstablishOp,
        loans: &mut OpLoans,
    ) -> Result<()> {
        let ctx = self.ctx;
        let body = self.body;
        let attr = establish.loans(ctx).map_or_else(|| body.shape(), Ok)?;
        let lent = LoanOperands::of(ctx, op, attr.loans.len());
        let reference = body.slot(lent.reference.map_or_else(|| body.shape(), Ok)?)?;
        let marker = establish.get_result(ctx);
        let mut generation = Vec::with_capacity(attr.loans.len());
        for (loan, place) in attr.loans.iter().zip(lent.places) {
            let through = match loan.through {
                OptionalNumber::Some(slot) => Some(slot),
                OptionalNumber::Absent => None,
            };
            let place = self.place(place, through)?;
            loans.uses.extend(place_uses(&place));
            generation.push(Loan {
                place,
                mutable: loan.mutable,
                lends: match loan.interior {
                    OptionalPath::Some(_) => Lends::InteriorOrigin,
                    OptionalPath::Absent => Lends::Place,
                },
                shared: loan.shared,
                setup: loan.setup,
            });
        }
        let dest = match &attr.dest_interior {
            OptionalPath::Some(path) => Some(self.origin_path(path)?),
            OptionalPath::Absent => None,
        };
        loans.defines = Some(reference);
        loans.transfer = Some(Transfer::Establish {
            reference,
            marker: value_register(ctx, marker)?,
            dest,
        });
        loans.establish = Some(Establish {
            reference,
            loans: generation,
            span: body.span(marker)?,
        });
        Ok(())
    }

    /// A call's accesses, as MIR's `loan_accesses` reads its call arms; the
    /// slots its addressed operands and captured owners keep live; and the
    /// end of a whole `deinit` receiver's generations.
    fn call(&self, op: Ptr<Operation>, call: &CallOperands, loans: &mut OpLoans) -> Result<()> {
        let ctx = self.ctx;
        let body = self.body;
        let Some(dest) = op.deref(ctx).results().last() else {
            return body.shape();
        };
        let span = body.span(dest)?;
        let leading = call
            .leading
            .map(|leading| self.addressed(leading))
            .transpose()?
            .flatten();
        let mut arguments = Vec::with_capacity(call.arguments.len());
        for &argument in &call.arguments {
            arguments.push(self.addressed(argument)?);
        }
        // A call reads the storage each by-address operand addresses, as
        // upstream's `lit.call` uses its `!lit.ref` operands, so those
        // slots stay alive through the call.
        for place in leading.iter().chain(arguments.iter().flatten()) {
            loans.uses.extend(place_uses(place));
        }
        let (mut accesses, storage) = if let Some(direct) = Operation::get_op::<CallOp>(op, ctx) {
            self.direct_call(direct, call, arguments, &span)?
        } else if Operation::is_op::<CallIndirectOp>(op, ctx) {
            self.indirect_call(call, arguments, &span)?
        } else {
            self.method_call(op, call, (leading.as_ref(), arguments), &span)?
        };
        let captured = captures(ctx, op).map_or_else(Vec::new, |captures| captures.accesses);
        for (access, root) in captured.iter().zip(&call.captures) {
            let root = body.slot(*root)?;
            loans.uses.push(root);
            let mut place = LoanPlace::root(root, storage);
            // A concrete field prefix improves precision. Abstract indices,
            // element projections (an access to the whole base, as
            // upstream's `CheckLifetimes` treats one), and interior-storage
            // markers collapse to their owner prefix, which is the
            // conservative overlap relation required for call-side effects.
            for segment in &access.path {
                let PayloadSeg::Field(field) = segment else {
                    break;
                };
                place.path.push(Key::Field(field.clone()));
            }
            let access = if access.write {
                LoanAccess::Write
            } else {
                LoanAccess::Read
            };
            accesses.push((place, access, span.clone()));
        }
        loans.accesses = accesses;
        if let Some(receiver) = deinit_receiver(ctx, op, self.body.reader.types.declarations())
            && let Some(place) = self.addressed(receiver)?
            && place.path.is_empty()
        {
            loans.transfer = Some(Transfer::End(place.root));
        }
        Ok(())
    }

    /// A `kgen.call`'s accesses and the storage its captures are reached
    /// through. A retained place is classified by the callee's declaration
    /// at the parameter its operand binds: a write where that parameter
    /// writes through its place, a shared read elsewhere, unclassified for
    /// an unknown callee. A call of a method passes its receiver as
    /// operand 0, which writes through its place where the method's
    /// receiver convention does ([`receiver_access`]), and a closure
    /// storage's own body charges its capture accesses to that storage.
    fn direct_call(
        &self,
        direct: CallOp,
        call: &CallOperands,
        places: Vec<Option<LoanPlace>>,
        span: &SourceSpan,
    ) -> Result<CallAccesses> {
        let ctx = self.ctx;
        let body = self.body;
        let (Some(callee), Some(gap)) = (direct.callee(ctx), direct.gap(ctx)) else {
            return body.shape();
        };
        let symbol = callee.symbol;
        let method = self
            .callees
            .declaration(&symbol)
            .filter(|declaration| passes_receiver(declaration));
        let mut places = places.into_iter();
        let receiver = method.and_then(|_| places.next()).flatten();
        let spread = spread_position(&gap.spread);
        let spread = match method {
            Some(_) => spread.and_then(|position| position.checked_sub(1)),
            None => spread,
        };
        let receiver_ty = method
            .and_then(|_| call.arguments.first())
            .map(|value| self.type_of(*value))
            .transpose()?;
        let mut accesses = Vec::new();
        if let (Some(place), Some(declaration)) = (&receiver, method) {
            let access = receiver_access(declaration, receiver_ty.as_ref());
            accesses.push((place.clone(), access, span.clone()));
        }
        for (parameter, place) in places.enumerate() {
            if let Some(place) = place {
                let access = self
                    .callees
                    .positional_access(&symbol, parameter, false, spread);
                accesses.push((place, access, span.clone()));
            }
        }
        let storage = receiver
            .filter(|_| receiver_ty.as_ref().is_some_and(is_closure_storage))
            .map(|place| place.root);
        Ok((accesses, storage))
    }

    /// A `kgen.call_indirect`'s accesses and the storage its captures are
    /// reached through: a retained place is classified by the convention
    /// the callee's function type declares at that slot, unclassified where
    /// the type declares none, and the closure's storage is the slot its
    /// callee's defining load reads.
    fn indirect_call(
        &self,
        call: &CallOperands,
        places: Vec<Option<LoanPlace>>,
        span: &SourceSpan,
    ) -> Result<CallAccesses> {
        let Some(callee) = call.leading else {
            return self.body.shape();
        };
        let callee_ty = self.type_of(callee)?;
        let conventions = callee_ty.callable().map(|func| func.conventions.as_slice());
        let accesses = places
            .into_iter()
            .enumerate()
            .filter_map(|(parameter, place)| {
                let access = conventions
                    .and_then(|conventions| conventions.get(parameter).copied())
                    .map_or(LoanAccess::Unclassified, convention_access);
                place.map(|place| (place, access, span.clone()))
            })
            .collect();
        Ok((accesses, self.callee_slot(callee)?))
    }

    /// A `mojito.call_method`'s or `kgen.call_param`'s accesses and the
    /// storage its captures are reached through. A borrowed `self`
    /// receiver reads its retained place, and only a `mut`, mutable `ref`,
    /// or consuming one writes through it; retained argument places are
    /// classified by the resolved callee's declaration at the parameter
    /// each binds. A `def(...)` bound's `__call__` requirement call
    /// classifies its arguments by the bound's signature, and it and a
    /// closure storage's own `__call__` charge their capture accesses to
    /// the storage their receiver names.
    fn method_call(
        &self,
        op: Ptr<Operation>,
        call: &CallOperands,
        (receiver, places): (Option<&LoanPlace>, Vec<Option<LoanPlace>>),
        span: &SourceSpan,
    ) -> Result<CallAccesses> {
        let ctx = self.ctx;
        let body = self.body;
        let (method, resolved, recv_writes, spread, bound_call) = if let Some(method_call) =
            Operation::get_op::<CallMethodOp>(op, ctx)
        {
            let gap = method_call.gap(ctx).map_or_else(|| body.shape(), Ok)?;
            let resolved = name_of(&gap.resolved);
            let bound_call = gap.method == "__call__" && resolved.is_some();
            (
                gap.method,
                resolved,
                gap.recv_writes,
                spread_position(&gap.spread),
                bound_call,
            )
        } else if let Some(param_call) = Operation::get_op::<CallParamOp>(op, ctx) {
            let (Some(witness), Some(gap)) = (param_call.callee(ctx), param_call.gap(ctx)) else {
                return body.shape();
            };
            let witness = witness.export(ctx, body.reader.types.params())?;
            (
                witness.method().to_string(),
                Some(witness.requirement.as_str().to_string()),
                gap.recv_writes,
                spread_position(&gap.spread),
                false,
            )
        } else {
            return Ok((Vec::new(), None));
        };
        let receiver_ty = call.leading.map(|value| self.type_of(value)).transpose()?;
        let bound = receiver_ty
            .as_ref()
            .filter(|_| bound_call)
            .zip(resolved.as_deref())
            .and_then(|(receiver, target)| callable_bound_requirement(receiver, target));
        let calls_closure =
            method == "__call__" && receiver_ty.as_ref().is_some_and(is_closure_storage);
        let argument_access = |argument: usize| match bound {
            Some(contract) => contract
                .conventions
                .get(argument)
                .copied()
                .map_or(LoanAccess::Unclassified, convention_access),
            None => resolved
                .as_deref()
                .map_or(LoanAccess::Unclassified, |callee| {
                    self.callees
                        .positional_access(callee, argument, true, spread)
                }),
        };
        let receiver_access = if recv_writes {
            LoanAccess::Write
        } else {
            LoanAccess::Read
        };
        let accesses = receiver
            .cloned()
            .map(|place| (place, receiver_access, span.clone()))
            .into_iter()
            .chain(
                places
                    .into_iter()
                    .enumerate()
                    .filter_map(|(argument, place)| {
                        place.map(|place| (place, argument_access(argument), span.clone()))
                    }),
            )
            .collect();
        let storage = (bound.is_some() || calls_closure)
            .then_some(receiver)
            .flatten()
            .map(|place| place.root);
        Ok((accesses, storage))
    }

    /// A mark's or a drop's access of `place`, at MIR's register 0.
    fn marked(&self, place: LoanPlace, access: LoanAccess, loans: &mut OpLoans) {
        loans.uses.extend(place_uses(&place));
        loans
            .accesses
            .push((place, access, self.body.slots.register_zero.clone()));
    }

    /// The operands of `op` when it is a call: a `kgen.call`,
    /// `kgen.call_indirect`, `kgen.call_param`, or `mojito.call_method`.
    fn call_operands(&self, op: Ptr<Operation>) -> Option<CallOperands> {
        let ctx = self.ctx;
        let call = Operation::is_op::<CallOp>(op, ctx)
            || Operation::is_op::<CallIndirectOp>(op, ctx)
            || Operation::is_op::<CallParamOp>(op, ctx)
            || Operation::is_op::<CallMethodOp>(op, ctx);
        if !call {
            return None;
        }
        let dynamic = Operation::get_op_dyn(op, ctx);
        op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())?.call_operands(ctx)
    }

    /// The place the reference `reference` reaches, accessed through the
    /// slot `through`.
    fn place(&self, reference: Value, through: Option<VarId>) -> Result<LoanPlace> {
        let (root, path) = self.body.place_keys(reference)?;
        Ok(LoanPlace {
            root,
            path,
            through,
        })
    }

    /// The place a `mojito.ref_make` addresses.
    fn made(&self, make: RefMakeOp) -> Result<LoanPlace> {
        let attr = make.place(self.ctx).map_or_else(|| self.body.shape(), Ok)?;
        self.place(make.get_operand(self.ctx), through(&attr))
    }

    /// The storage a call operand `value` addresses: the place of the
    /// `mojito.ref_make` it is, when every call reading it passes it by
    /// address, as MIR's `operand_addresses` reads its register.
    fn addressed(&self, value: Value) -> Result<Option<LoanPlace>> {
        let ctx = self.ctx;
        let Some(make) = value
            .defining_op()
            .and_then(|op| Operation::get_op::<RefMakeOp>(op, ctx))
        else {
            return Ok(None);
        };
        let reader = self.body.reader;
        if !passed_by_address(ctx, value, reader.types, reader.adaptor)? {
            return Ok(None);
        }
        self.made(make).map(Some)
    }

    /// The storage a `mojito.storage_get` operand `value` addresses: the
    /// place of the `mojito.ref_make` it is, unless a call reads it by
    /// value.
    fn subscripted(&self, value: Value) -> Result<Option<LoanPlace>> {
        let ctx = self.ctx;
        let called = value.uses(ctx).iter().any(|using| {
            let dynamic = Operation::get_op_dyn(using.user_op(), ctx);
            op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()).is_some()
        });
        if called {
            return self.addressed(value);
        }
        value
            .defining_op()
            .and_then(|op| Operation::get_op::<RefMakeOp>(op, ctx))
            .map(|make| self.made(make))
            .transpose()
    }

    /// The slot an indirect call's callee value was read from whole: the
    /// slot of a `lit.ref.load` carrying its `mojito.var_use`, or a whole
    /// place not reached through a reference, or of a read through a
    /// `mojito.ref_make` addressing such a slot.
    fn callee_slot(&self, callee: Value) -> Result<Option<VarId>> {
        let ctx = self.ctx;
        let Some(load) = callee
            .defining_op()
            .filter(|op| Operation::is_op::<RefLoadOp>(*op, ctx))
        else {
            return Ok(None);
        };
        let reference = load.deref(ctx).get_operand(0);
        match &Access::carried(ctx, load)[..] {
            [Access::Use(_)] => self.body.slot(reference).map(Some),
            [Access::Place(attr)] => {
                let place = self.place(reference, through(attr))?;
                Ok(whole_slot(&place))
            }
            [] => {
                let Some(make) = reference
                    .defining_op()
                    .and_then(|op| Operation::get_op::<RefMakeOp>(op, ctx))
                else {
                    return Ok(None);
                };
                Ok(whole_slot(&self.made(make)?))
            }
            _ => Ok(None),
        }
    }

    /// The MIR type of `value`.
    fn type_of(&self, value: Value) -> Result<Ty> {
        self.body
            .reader
            .types
            .export(self.ctx, value.get_type(self.ctx))
    }

    /// An interior domain's path.
    fn origin_path(&self, path: &[PayloadSeg]) -> Result<Vec<OriginSeg>> {
        let params = self.body.reader.types.params();
        path.iter()
            .map(|segment| segment.export(self.ctx, params))
            .collect()
    }
}

/// The slots a read of `place` keeps live: its root and the reference it
/// is reached through.
fn place_uses(place: &LoanPlace) -> impl Iterator<Item = VarId> {
    std::iter::once(place.root).chain(place.through)
}

/// The slot `place` is, whole and not reached through a reference.
fn whole_slot(place: &LoanPlace) -> Option<VarId> {
    (place.path.is_empty() && place.through.is_none()).then_some(place.root)
}

/// Whether no ancestor of `op` up to `function` is a `lit.try`.
fn outside_try(ctx: &Context, op: Ptr<Operation>, function: Ptr<Operation>) -> bool {
    let mut ancestor = op.deref(ctx).get_parent_op(ctx);
    while let Some(parent) = ancestor {
        if parent == function {
            return true;
        }
        if Operation::is_op::<TryOp>(parent, ctx) {
            return false;
        }
        ancestor = parent.deref(ctx).get_parent_op(ctx);
    }
    true
}
