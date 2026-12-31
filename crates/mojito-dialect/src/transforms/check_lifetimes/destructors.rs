//! Drop elaboration's destructor insertion over one generator, upstream's
//! `DestructorInsertion`.
//!
//! One backward walk ([`walk_backward`]) of drop liveness ([`DropLiveness`])
//! over the bits of the body's slots and owned values ([`DropValues`]) finds
//! where each value dies, reading the forward facts of its register loans
//! ([`DropFacts`]); the splice ([`splice`]) then places a death at each: a
//! `mojito.destroy` of a slot or of an owned part of one, a `mojito.drop_reg`
//! of an owned value, after the op last using it, at the entry of a region
//! leaving it out, or before a terminator yielding its last use. The deaths
//! name no destructor; naming them and lowering them to calls are later steps.
//!
//! A place's steps and a slot's declaration take no step, and a death placed
//! after an op goes after the op itself, one placed before it before its first
//! step.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use super::facts::{Body, VarId};
use super::region_walk::{BackwardRecorder, BackwardScan, BlockLiveness, region_op, walk_backward};
use super::register_loans::DropFacts;
use super::register_loans::accesses::{Handle, OpAccesses, Used};
use super::values::DropValues;
use crate::export::ordered_ops;
use crate::hlcf::ops::{ReturnOp, UnreachableOp};
use crate::kgen::types::NeverType;
use crate::lit::ops::ErrorReturnOp;
use crate::loan_lattice::LoanGenerationState;
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr};
use crate::place::OwnedStep;
use crate::register_loan_lattice::{DropLoanGeneration, RegisterUses};
use crate::rewriter::region_blocks;
use crate::types::isa;
use crate::value::ErrorSlot;
use crate::value_set::{DenseSet, ValueSet};

pub(super) mod splice;
pub(super) mod stores;

/// The deaths of the generator `function`, read through `body`, its owned
/// values and their layout `values`, and its forward facts `facts`, as
/// the edits [`splice::apply`] makes, `exits` what the forward replay of its
/// moves says.
///
/// # Errors
///
/// A rewritten parameter whose referent is named through a step.
pub(super) fn plan(
    ctx: &Context,
    function: Ptr<Operation>,
    body: &Body<'_>,
    values: &DropValues,
    facts: &DropFacts,
    exits: Reached,
) -> Result<splice::Edits> {
    deaths(ctx, function, body, values, facts, exits, false).map(|(edits, _)| edits)
}

/// What upstream's `DestructorInsertion` could report of each value of the
/// generator `function` a part is missing from somewhere, in the order its
/// backward walk meets it, `values` laid out along the parts the body moves
/// out too, and `exits` as [`plan`] takes it.
///
/// Upstream finds them as it inserts the destructors. Here a caller may want
/// the verdict alone, so the same walk runs over the body before any goes in,
/// and its deaths are left out.
///
/// # Errors
///
/// As [`plan`].
pub(super) fn faults(
    ctx: &Context,
    function: Ptr<Operation>,
    body: &Body<'_>,
    values: &DropValues,
    facts: &DropFacts,
    exits: Reached,
) -> Result<Vec<Fault>> {
    let (_, mut faults) = deaths(ctx, function, body, values, facts, exits, true)?;
    let holed: HashSet<VarId> = faults
        .iter()
        .filter(|fault| !matches!(fault.kind, FaultKind::Death(_)))
        .map(|fault| fault.root)
        .collect();
    faults.retain(|fault| holed.contains(&fault.root));
    if !faults.is_empty() {
        let positions: HashMap<Ptr<Operation>, usize> =
            ordered_ops(ctx, function).into_iter().zip(1..).collect();
        faults.sort_by_key(|fault| fault.order(ctx, &positions));
    }
    Ok(faults)
}

/// The slots holding a whole value at the call that never returns ending each
/// block that ends in one, which are not destroyed on its path: upstream's
/// `liveValueIdsAfterNoReturnCallAttrName`.
pub(super) type Traps = HashMap<Ptr<BasicBlock>, Vec<VarId>>;

/// What the forward replay of moves says reaches the points where a value's
/// end depends on it.
#[derive(Default)]
pub(super) struct Reached {
    /// The ops an initializer's `out self` reaches partly built.
    pub partly_built: HashSet<Ptr<Operation>>,
    pub traps: Traps,
}

/// Something wrong with a slot's value at a point of the body.
pub(super) struct Fault {
    pub(super) root: VarId,
    pub(super) site: Site,
    pub(super) kind: FaultKind,
}

impl Fault {
    /// The sort key of the order the backward walk meets faults in: the op
    /// later in `positions` first, its deaths before what it moves out, and an
    /// op's regions, entered once each is walked, in their order.
    fn order(
        &self,
        ctx: &Context,
        positions: &HashMap<Ptr<Operation>, usize>,
    ) -> (Reverse<usize>, usize) {
        let position = |op: Option<Ptr<Operation>>| {
            Reverse(op.and_then(|op| positions.get(&op)).copied().unwrap_or(0))
        };
        match self.site {
            Site::Op(op) => {
                let moved = matches!(self.kind, FaultKind::LaterUse(_));
                (position(Some(op)), usize::from(moved))
            }
            Site::Entry(block) => {
                let holder = block.deref(ctx).get_parent_op(ctx);
                let region = holder.and_then(|op| {
                    region_blocks(ctx, op)
                        .iter()
                        .position(|region| *region == block)
                });
                (position(holder), region.unwrap_or(0))
            }
        }
    }
}

/// Where a value dies or loses a part.
#[derive(Clone, Copy)]
pub(super) enum Site {
    /// At an op of the body.
    Op(Ptr<Operation>),
    /// Entering a region.
    Entry(Ptr<BasicBlock>),
}

/// What is wrong with a value.
pub(super) enum FaultKind {
    /// The part an op moves out that a path from there needs and does not
    /// restore: `checkConsume`.
    LaterUse(Vec<OwnedStep>),
    /// The part missing where the value dies: `destroyValueIfNeeded`.
    Hole(Vec<OwnedStep>),
    /// The death of the value, or of the part whose type it is, which is wrong
    /// where that type must be explicitly destroyed: `emitDestructorCall`.
    Death(Option<TypeHandle>),
}

/// Whether `block` ends in `hlcf.unreachable` right after an op with a
/// result of type `Never`, a call that never returns, as upstream's trap
/// abandons the values alive there: the block destroys nothing, and the
/// values it reads stay live into it.
pub(super) fn ends_in_never_call(ctx: &Context, block: Ptr<BasicBlock>) -> bool {
    let Some(terminator) = block.deref(ctx).get_tail() else {
        return false;
    };
    if !Operation::is_op::<UnreachableOp>(terminator, ctx) {
        return false;
    }
    terminator.deref(ctx).get_prev().is_some_and(|last| {
        last.deref(ctx)
            .results()
            .any(|result| isa::<NeverType>(ctx, result.get_type(ctx)))
    })
}

/// The edits [`plan`] makes, and with `checks` the [`faults`], unordered.
fn deaths(
    ctx: &Context,
    function: Ptr<Operation>,
    body: &Body<'_>,
    values: &DropValues,
    facts: &DropFacts,
    Reached {
        partly_built,
        traps,
    }: Reached,
    checks: bool,
) -> Result<(splice::Edits, Vec<Fault>)> {
    let slots = body.slots;
    let signature = body.reader.types.module().signature(ctx, &slots.symbol)?;
    let receiver = slots.receiver(&signature);
    let set = values.set();
    let split_parameters = |flag: &dyn Fn(usize) -> bool| -> Vec<VarId> {
        (0..slots.params)
            .filter(|&slot| set.is_split(slot as VarId) && flag(slot))
            .map(|slot| slot as VarId)
            .collect()
    };
    // A `mut` or `ref` parameter laid out in parts, or rewritten whole
    // through its own reference, must be whole again wherever the function
    // leaves, as upstream's `checkTerminatorOp` demands a value live on
    // exit; a `deinit` parameter is marked destroyed there.
    let mut parameters = split_parameters(&|slot| signature.is_ref(slot));
    parameters.extend(values.rewritten().filter(|v| !set.is_split(*v)));
    let error = function
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .and_then(|attr| attr.error_slot.export())
        .and_then(ErrorSlot::var);
    let demands = ExitDemands {
        receiver,
        partly_built,
        error,
        parameters,
        deinit: split_parameters(&|slot| signature.is_deinit(slot)),
    };
    let liveness = DropLiveness {
        ctx,
        body,
        facts,
        values,
        set,
        loan_roots: facts.loan_roots(),
        demands: &demands,
        traps: &traps,
        checks,
    };
    let mut plan = DropPlan {
        ctx,
        ops: HashMap::new(),
        blocks: HashMap::new(),
    };
    walk_backward(ctx, &liveness, slots.entry, &mut plan);
    let splice = splice::Splice::new(&liveness, &plan, (&signature, receiver))?;
    let edits = splice.edits();
    Ok((edits, splice.into_faults()))
}

/// What the backward walk reports for the splice.
struct DropPlan<'a> {
    ctx: &'a Context,
    /// The live-in of each region op.
    ops: HashMap<Ptr<Operation>, DenseSet>,
    blocks: HashMap<Ptr<BasicBlock>, BlockPlan>,
}

/// The liveness around one block.
struct BlockPlan {
    live_in: DenseSet,
    live_out: DenseSet,
}

impl BackwardRecorder<DenseSet> for DropPlan<'_> {
    fn op(&mut self, op: Ptr<Operation>, live: &DenseSet) {
        if region_op(self.ctx, op) {
            self.ops.insert(op, live.clone());
        }
    }

    fn block(&mut self, block: Ptr<BasicBlock>, live: BlockLiveness<'_, DenseSet>) {
        self.blocks.insert(
            block,
            BlockPlan {
                live_in: live.live_in.clone(),
                live_out: live.live_out.clone(),
            },
        );
    }
}

/// Backward drop liveness over the bits of [`DropValues`]: a value is live
/// from a use to its definition, a part laid out in a split root from a use to
/// the store defining it. A use is a direct read, a pending teardown, or a
/// root an op consumes through its operand values ([`DropFacts::uses`]),
/// counted at its exact consuming point. Loan-generation owners are not folded
/// in; the splice adds them per point, and a `lit.try` part's live-in as the
/// `try` sees it. A return reads an initializer's receiver, the value it
/// returns, and every exit a split or rewritten `mut` parameter and a split
/// `deinit` parameter's whole-object bit.
struct DropLiveness<'a> {
    ctx: &'a Context,
    body: &'a Body<'a>,
    facts: &'a DropFacts,
    values: &'a DropValues,
    set: &'a ValueSet,
    loan_roots: &'a BTreeMap<u32, DropLoanGeneration>,
    demands: &'a ExitDemands,
    /// What each call that never returns leaves whole.
    traps: &'a Traps,
    /// Whether it is the check of holes: a moved part is then live alone
    /// before its move (`checkConsume`), where drop elaboration, whose bodies
    /// have no hole, may mark its whole value.
    checks: bool,
}

impl DropLiveness<'_> {
    /// Undo `op` on `live` ([`effects`]).
    fn effects(&self, live: &mut DenseSet, op: &OpAccesses, uses: &RegisterUses) -> Effects {
        effects(self.set, live, op, uses, self.checks)
    }

    /// Mark in `live` the values the call that never returns ending `block`
    /// leaves whole.
    fn at_trap(&self, live: &mut DenseSet, block: Ptr<BasicBlock>) {
        for slot in self.traps.get(&block).into_iter().flatten() {
            self.set.mark_all(live, *slot);
        }
    }
}

impl BackwardScan for DropLiveness<'_> {
    type State = DenseSet;

    fn join(&self, state: &mut DenseSet, other: &DenseSet) {
        self.set.unify(state, other);
    }

    fn transfer(&self, live: &mut DenseSet, op: Ptr<Operation>) {
        self.effects(live, self.facts.accesses(op), self.facts.uses(op));
        self.demands.keep_unbuilt(self.set, live, op);
    }

    fn terminate(&self, live: &mut DenseSet, terminator: Ptr<Operation>) {
        let Some(block) = terminator.deref(self.ctx).get_parent_block() else {
            return;
        };
        for part in self
            .facts
            .yielded(block)
            .retained
            .iter()
            .chain(self.facts.term_ended(block))
        {
            self.set.mark_ref(live, *part);
        }
        self.demands.at_exit(self.ctx, self.set, live, terminator);
        // A path ending in a call that never returns joins its siblings as
        // a reached path, so the values it reads stay live into it.
        if ends_in_never_call(self.ctx, block) {
            self.set.mark_reached(live);
            self.at_trap(live, block);
        }
    }

    fn enter(&self, live: &mut DenseSet, part: Ptr<BasicBlock>) {
        let extras = loan_extras(live, self.facts.entry(part), self.loan_roots, self.set);
        live.union(&extras);
    }

    fn loop_entry(&self, live: &mut DenseSet) {
        self.set.mark_reached(live);
    }

    fn reached(&self, live: &DenseSet) -> bool {
        self.set.is_reached(live)
    }

    fn op_defines(&self, live: &mut DenseSet, op: Ptr<Operation>) {
        for part in self.facts.op_defined(op) {
            for bit in part.bits() {
                live.remove(bit);
            }
        }
    }

    fn op_uses(&self, live: &mut DenseSet, op: Ptr<Operation>) {
        for part in self.facts.op_ended(op) {
            self.set.mark_ref(live, *part);
        }
        self.demands.keep_unbuilt(self.set, live, op);
    }

    fn region_args(&self, live: &mut DenseSet, args: &[Value]) {
        for part in self.values.register_refs(args.iter().copied()) {
            for bit in part.bits() {
                live.remove(bit);
            }
        }
    }
}

/// How a terminator leaves its region, as the exits' demands read it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Exit {
    /// An `hlcf.return`.
    Return,
    /// A raise out of the function, `lit.error_return`.
    Raise,
    /// Any other terminator.
    Other,
}

impl Exit {
    fn of(ctx: &Context, terminator: Ptr<Operation>) -> Self {
        if Operation::is_op::<ReturnOp>(terminator, ctx) {
            Self::Return
        } else if Operation::is_op::<ErrorReturnOp>(terminator, ctx) {
            Self::Raise
        } else {
            Self::Other
        }
    }

    /// Whether it leaves the function.
    fn leaves(self) -> bool {
        self != Self::Other
    }
}

/// The values a function's exits read: an initializer's receiver, which a
/// return returns, the error slot, which a raise out of the function hands
/// out, the `mut` and `ref` parameters split in parts or rewritten whole,
/// which every exit hands back whole, and the whole-object bit of each split
/// `deinit` parameter, which every exit marks destroyed.
struct ExitDemands {
    receiver: Option<VarId>,
    /// The ops the receiver reaches with some field not built
    /// ([`ExitDemands::keep_unbuilt`]).
    partly_built: HashSet<Ptr<Operation>>,
    error: Option<VarId>,
    parameters: Vec<VarId>,
    deinit: Vec<VarId>,
}

impl ExitDemands {
    /// Add to `live` what the terminator `terminator` demands.
    fn at_exit(
        &self,
        ctx: &Context,
        set: &ValueSet,
        live: &mut DenseSet,
        terminator: Ptr<Operation>,
    ) {
        let exit = Exit::of(ctx, terminator);
        if let (Some(receiver), Exit::Return) = (self.receiver, exit) {
            set.mark_all(live, receiver);
        }
        self.keep_unbuilt(set, live, terminator);
        if let (Some(error), Exit::Raise) = (self.error, exit) {
            set.mark_all(live, error);
        }
        if exit.leaves() {
            set.mark_reached(live);
            for parameter in &self.parameters {
                set.mark_all(live, *parameter);
            }
            for parameter in &self.deinit {
                set.mark_whole_bit(live, *parameter);
            }
        }
    }

    /// Keep the receiver's whole-object bit in `live`, the state before `op`,
    /// when it reaches `op` partly built: no destructor runs on it there, and
    /// each field it holds dies alone. Where it reaches `op` whole and no
    /// field is needed later, what a later join keeps of the bit goes, and it
    /// dies whole. Upstream demands the bit at a raise alone
    /// (`selfPartiallyInitializedAttrName`), and destroys a partly built
    /// `self` whole where a path never leaves or stores it whole.
    fn keep_unbuilt(&self, set: &ValueSet, live: &mut DenseSet, op: Ptr<Operation>) {
        let Some(receiver) = self.receiver else {
            return;
        };
        if self.partly_built.contains(&op) {
            set.mark_whole_bit(live, receiver);
        } else {
            set.clear_lone_whole_bit(live, receiver);
        }
    }

    /// The `deinit` parameters to end before a terminator leaving by
    /// `exit` that no path to it has ended already (`ended`).
    fn consumed_at_exit(&self, exit: Exit, ended: &BTreeSet<VarId>) -> Vec<VarId> {
        if !exit.leaves() {
            return Vec::new();
        }
        self.deinit
            .iter()
            .filter(|parameter| !ended.contains(parameter))
            .copied()
            .collect()
    }
}

/// What one op does to the live bits, walked backward.
#[derive(Default)]
struct Effects {
    /// The slot it defines whole.
    def: Option<VarId>,
    /// The bits it defines: its slot's, or a laid-out part a store fills.
    defined: Vec<Range<u32>>,
    /// The bits its uses make live.
    marked: Vec<Range<u32>>,
    /// The laid-out parts it moves out or ends, which their new owner
    /// destroys.
    consumed: Vec<(VarId, Range<u32>)>,
    /// The bits its own places and slots make live, beside those its
    /// operand values do.
    direct: Vec<Range<u32>>,
    /// The slots it moves out or tears down whole.
    moved: Vec<VarId>,
}

impl Effects {
    /// Record bits the op's own places or slots make live.
    fn mark(&mut self, bits: Range<u32>) {
        self.marked.push(bits.clone());
        self.direct.push(bits);
    }
}

/// Undo the op whose accesses are `op` and whose register uses are `uses`
/// on `live`, upstream's `scanBlock` operand effects: kill what it
/// defines, a store into a laid-out part that part alone, then add what it
/// uses, a use of the part a place reaches as [`ValueSet::mark_ref`] marks
/// it, and with `exact` a consumed part as that part alone.
fn effects(
    set: &ValueSet,
    live: &mut DenseSet,
    op: &OpAccesses,
    uses: &RegisterUses,
    exact: bool,
) -> Effects {
    // A rewritten parameter's write handle is an address, not a use; the
    // write through it defines the parameter, as upstream's `checkDef`.
    // Nor is the address of a receiver its call consumes.
    let unread = match op.handle {
        Some(Handle::Write) => true,
        Some(Handle::Receiver) => exact,
        None => false,
    };
    if unread {
        return Effects::default();
    }
    let mut effects = Effects {
        def: op.def.or(op.marked_whole).or(op.rewrite),
        ..Effects::default()
    };
    if let Some(def) = effects.def {
        set.clear_all(live, def);
        effects.defined.push(set.range(def));
    }
    if op.marked_whole.is_some() {
        return effects;
    }
    for part in &uses.defined {
        for bit in part.bits() {
            live.remove(bit);
        }
        effects.defined.push(part.bits());
    }
    let stored = |used: &Used| match used {
        Used::Place(place) if op.store => place.part.clone(),
        _ => None,
    };
    for used in &op.used {
        if let (Some(part), Used::Place(place)) = (stored(used), used) {
            // As `checkDef`: what is dead after the store dies there, the
            // whole value when its whole-object bit is, and the part holds
            // no live value before it.
            effects.mark(set.mark_ref(live, place.access));
            for bit in part.clone() {
                live.remove(bit);
            }
            effects.defined.push(part);
        }
    }
    for used in &op.used {
        if stored(used).is_some() {
            continue;
        }
        match used {
            Used::Var(v) => effects.mark(set.mark_ref(live, set.whole(*v))),
            Used::Place(place) => {
                if let Some(through) = place.through {
                    effects.mark(set.mark_ref(live, set.whole(through)));
                }
                // A `deinit`-receiver call consumes the storage its
                // receiver operand addresses alone.
                let consumes = op.consuming || place.receiver;
                match &place.part {
                    Some(part) if exact && consumes => {
                        live.extend(part.clone());
                        effects.mark(part.clone());
                    }
                    _ => effects.mark(set.mark_ref(live, place.access)),
                }
                if consumes && place.rewrites {
                    effects.moved.push(place.access.root);
                } else if consumes && let Some(part) = &place.part {
                    effects.consumed.push((place.access.root, part.clone()));
                }
            }
        }
    }
    // A pending teardown keeps its slot live up to that point so no
    // earlier death splices a competing one.
    if let Some(v) = op.teardown {
        effects.mark(set.mark_ref(live, set.whole(v)));
        effects.moved.push(v);
    }
    effects.moved.extend(&op.moved);
    effects.moved.extend(&uses.ended);
    for part in uses
        .retained
        .iter()
        .chain(uses.loaded.iter().map(|(_, part)| part))
        .filter(|part| op.rewrite != Some(part.root))
    {
        // What the call consumes is no borrow of the rest of its value.
        let ended = |(root, bits): &(VarId, Range<u32>)| {
            *root == part.root && bits.start <= part.bits().start && part.bits().end <= bits.end
        };
        if exact && effects.consumed.iter().any(ended) {
            continue;
        }
        effects.marked.push(set.mark_ref(live, *part));
    }
    effects
}

/// The bits `live` keeps alive through the loan generations of `state`
/// beyond itself: every bit of the owner roots of every generation a live
/// reference (or a root kept alive this way) holds, closed transitively.
fn loan_extras(
    live: &DenseSet,
    state: &LoanGenerationState,
    roots_by_generation: &BTreeMap<u32, DropLoanGeneration>,
    set: &ValueSet,
) -> DenseSet {
    let mut extras = DenseSet::default();
    loop {
        let mut changed = false;
        for (reference, generations) in &state.active {
            if !set.any_live(live, *reference) && !set.any_live(&extras, *reference) {
                continue;
            }
            for generation in generations {
                let Some(generation) = roots_by_generation.get(generation) else {
                    continue;
                };
                for part in &generation.roots {
                    for bit in set.ref_bits(live, *part) {
                        if !live.contains(bit) {
                            changed |= extras.insert(bit);
                        }
                    }
                }
            }
        }
        if !changed {
            return extras;
        }
    }
}
