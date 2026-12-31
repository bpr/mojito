//! The splice of drop elaboration's deaths: where each value the walk found
//! dying dies, read off a generator's ops as [`Edit`]s, and the ops those
//! edits insert ([`apply`]).
//!
//! A death after an op takes the op's location; a death at a region's entry or
//! at the function's entry is unlocated.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::OneOpdInterface;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::r#type::Typed;
use pliron::value::Value;

use super::super::facts::{VarId, place_step};
use super::super::region_walk::region_op;
use super::super::register_loans::accesses::OpAccesses;
use super::super::values::Death;
use super::{
    DropLiveness, DropPlan, Exit, Fault, FaultKind, Site, ends_in_never_call, loan_extras,
};
use crate::call_contract::CalleeSignature;
use crate::hlcf::ops::{ComptimeIfOp, IfOp, UnreachableOp};
use crate::import::place_reference;
use crate::lit::ops::{ELSE_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp};
use crate::lit::ownership::MarkDestroyedOp;
use crate::lit::var::VarDeclOp;
use crate::loan_lattice::LoanGenerationState;
use crate::location::fused_location;
use crate::mojito::lifecycle::{DestroyOp, DropRegOp};
use crate::mojito::slot::{PlaceAttr, RefMakeOp, referent};
use crate::place::{OwnedStep, Place, Proj};
use crate::register_loan_lattice::{RegisterUses, active_drop_loan_roots};
use crate::rewriter::{nested_ops, region_block, region_blocks};
use crate::value_set::{DenseSet, Part, ValueRef, droppable_root, level_fields, overlap};

/// The edits drop elaboration makes to one body: where its deaths go, and
/// which of its slots are `deinit` parameters, whose whole death ends them
/// rather than destroying them.
pub(in super::super) struct Edits {
    name: String,
    changes: Vec<Edit>,
    deinit: Vec<Value>,
}

/// Make `edits` in the body of `function`: each death's ops, in order, at
/// its place, then every whole death of a `deinit` parameter an end of it
/// (`lit.ownership.mark_destroyed`), as upstream consumes a `DeinitMem`
/// argument rather than destroying it.
///
/// # Errors
///
/// A part's place whose steps do not import.
pub(in super::super) fn apply(
    ctx: &mut Context,
    function: Ptr<Operation>,
    edits: Edits,
) -> Result<()> {
    let Edits {
        name,
        changes,
        deinit,
    } = edits;
    for edit in changes {
        match edit {
            Edit::Block { block, items } => {
                let mut cursor = None;
                for (index, item) in items.iter().enumerate() {
                    match item {
                        Item::Op(op) => cursor = Some(*op),
                        Item::Death(death) => {
                            let at = match cursor {
                                Some(op) => At::After(op),
                                None => items[index..]
                                    .iter()
                                    .find_map(|item| match item {
                                        Item::Op(op) => Some(At::Before(first_step(ctx, *op))),
                                        Item::Death(_) => None,
                                    })
                                    .unwrap_or_else(|| At::Before(terminator(ctx, block))),
                            };
                            cursor = Some(death.insert(ctx, &name, at)?);
                        }
                    }
                }
            }
            Edit::Front { block, deaths } => {
                let first = block.deref(ctx).get_head();
                insert_all(
                    ctx,
                    &name,
                    &deaths,
                    first.map_or(At::End(block), At::Before),
                )?;
            }
            Edit::Entry { block, deaths } => {
                let declared = block
                    .deref(ctx)
                    .iter(ctx)
                    .take_while(|op| Operation::is_op::<VarDeclOp>(*op, ctx))
                    .last();
                let at = match (declared, block.deref(ctx).get_head()) {
                    (Some(op), _) => At::After(op),
                    (None, Some(op)) => At::Before(op),
                    (None, None) => At::End(block),
                };
                insert_all(ctx, &name, &deaths, at)?;
            }
            Edit::Exit { block, deaths } => {
                insert_all(ctx, &name, &deaths, At::Before(terminator(ctx, block)))?;
            }
        }
    }
    if !deinit.is_empty() {
        for op in nested_ops(ctx, function) {
            let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) else {
                continue;
            };
            let slot = destroy.get_operand(ctx);
            if destroy.place(ctx).is_none() && deinit.contains(&slot) {
                let end = MarkDestroyedOp::new(ctx, slot, None).get_operation();
                let location = op.deref(ctx).loc().clone();
                end.deref_mut(ctx).set_loc(location);
                end.insert_before(ctx, op);
                Operation::erase(op, ctx);
            }
        }
    }
    Ok(())
}

/// One edit of a body.
pub(in super::super) enum Edit {
    /// A block's ops, and its region ops, with the deaths among them: each
    /// after the op before it, or before the first step of the op after it.
    Block {
        block: Ptr<BasicBlock>,
        items: Vec<Item>,
    },
    /// Deaths at a region's entry, first in its block.
    Front {
        block: Ptr<BasicBlock>,
        deaths: Vec<Placed>,
    },
    /// Deaths at the function's entry, after its slots' declarations.
    Entry {
        block: Ptr<BasicBlock>,
        deaths: Vec<Placed>,
    },
    /// Ends before a block's terminator.
    Exit {
        block: Ptr<BasicBlock>,
        deaths: Vec<Placed>,
    },
}

/// An op of a block, or a death among them.
pub(in super::super) enum Item {
    Op(Ptr<Operation>),
    Death(Placed),
}

/// A death to insert, at its location.
pub(in super::super) struct Placed {
    kill: Kill,
    location: Location,
}

impl Placed {
    /// The death `kill` at `location`.
    pub(super) const fn new(kill: Kill, location: Location) -> Self {
        Self { kill, location }
    }

    /// Insert this death's ops at `at`; the last of them.
    pub(super) fn insert(&self, ctx: &mut Context, name: &str, at: At) -> Result<Ptr<Operation>> {
        let ops = self.kill.ops(ctx, name)?;
        if let Some(last) = ops.last() {
            last.deref_mut(ctx).set_loc(self.location.clone());
        }
        let mut cursor = at;
        let mut last = None;
        for op in ops {
            match cursor {
                At::After(anchor) => op.insert_after(ctx, anchor),
                At::Before(anchor) => op.insert_before(ctx, anchor),
                At::End(block) => op.insert_at_back(block, ctx),
            }
            cursor = At::After(op);
            last = Some(op);
        }
        last.map_or_else(|| input_err_noloc!("`{name}`'s death makes an op"), Ok)
    }
}

/// What one death destroys or ends.
pub(super) enum Kill {
    /// A slot's value, `mojito.destroy`.
    Slot(Value),
    /// A `deinit` parameter's end, `lit.ownership.mark_destroyed` of its
    /// slot.
    End(Value),
    /// An owned value, `mojito.drop_reg`.
    Register(Value),
    /// An owned part of a slot, `mojito.destroy` of its place.
    Part { slot: Value, place: Place },
    /// A rewritten parameter's whole referent, `mojito.destroy` of its
    /// place through its own reference.
    Referent { slot: Value, place: PlaceAttr },
    /// The old value of the place a write reaches through `reference`,
    /// `mojito.destroy` of `place` after a copy of the write's own steps,
    /// their indices its operands.
    Stored { reference: Value, place: PlaceAttr },
}

impl Kill {
    /// The ops this death is, a place's steps before its destruction.
    fn ops(&self, ctx: &mut Context, name: &str) -> Result<Vec<Ptr<Operation>>> {
        Ok(match self {
            Self::Slot(slot) => vec![DestroyOp::new(ctx, *slot, None, None).get_operation()],
            Self::End(slot) => vec![MarkDestroyedOp::new(ctx, *slot, None).get_operation()],
            Self::Register(value) => vec![DropRegOp::new(ctx, *value).get_operation()],
            Self::Part { slot, place } => {
                let mut ops = Vec::new();
                let no_index =
                    |_| input_err_noloc!("`{name}`'s death of an owned part indexes nothing");
                let (reference, attr) =
                    place_reference(ctx, name, (*slot, place), &no_index, &mut ops)?;
                ops.push(DestroyOp::new(ctx, reference, Some(attr), None).get_operation());
                ops
            }
            Self::Referent { slot, place } => {
                vec![DestroyOp::new(ctx, *slot, Some(place.clone()), None).get_operation()]
            }
            Self::Stored { reference, place } => {
                let mut chain = Vec::new();
                let mut at = *reference;
                while let Some(step) = at.defining_op().filter(|op| place_step(ctx, *op)) {
                    chain.push(step);
                    at = step.deref(ctx).get_operand(0);
                }
                let mut mapping = IrMapping::new();
                let mut ops = Vec::new();
                for step in chain.into_iter().rev() {
                    let made = clone_operation(
                        step,
                        ctx,
                        &mut IRRewriter::<DummyListener>::default(),
                        &mut mapping,
                    );
                    made.deref_mut(ctx).set_loc(Location::Unknown);
                    at = made.deref(ctx).get_result(0);
                    ops.push(made);
                }
                ops.push(DestroyOp::new(ctx, at, Some(place.clone()), None).get_operation());
                ops
            }
        })
    }
}

/// Where a death's ops go.
#[derive(Clone, Copy)]
pub(super) enum At {
    After(Ptr<Operation>),
    Before(Ptr<Operation>),
    End(Ptr<BasicBlock>),
}

/// The first op of `op`'s run of place steps before it, or `op` itself.
pub(super) fn first_step(ctx: &Context, op: Ptr<Operation>) -> Ptr<Operation> {
    let mut first = op;
    while let Some(previous) = first.deref(ctx).get_prev()
        && place_step(ctx, previous)
    {
        first = previous;
    }
    first
}

/// The location of a death placed after `op`: `op`'s own.
pub(super) fn located_at(ctx: &Context, op: Ptr<Operation>) -> Location {
    let location = match op.deref(ctx).loc().clone() {
        Location::Named { child_loc, .. } => *child_loc,
        location => location,
    };
    fused_location(&location, Vec::new())
}

/// Insert `deaths` in order at `at`.
fn insert_all(ctx: &mut Context, name: &str, deaths: &[Placed], at: At) -> Result<()> {
    let mut at = at;
    for death in deaths {
        at = At::After(death.insert(ctx, name, at)?);
    }
    Ok(())
}

/// The terminator of `block`.
fn terminator(ctx: &Context, block: Ptr<BasicBlock>) -> Ptr<Operation> {
    crate::rewriter::terminator(ctx, block)
}

/// The arguments of `block`.
fn arguments(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<Value> {
    block.deref(ctx).arguments().collect()
}

/// The splice: the plan's deaths, placed in the body as edits, nested
/// regions before the blocks holding them.
pub(super) struct Splice<'a> {
    ctx: &'a Context,
    liveness: &'a DropLiveness<'a>,
    plan: &'a DropPlan<'a>,
    signature: &'a CalleeSignature,
    /// An initializer's `out self`, which a path leaving without returning
    /// destroys.
    receiver: Option<VarId>,
    /// Each slot's value, by its index.
    slots: Vec<Value>,
    /// Each rewritten parameter's whole referent through itself.
    referents: HashMap<VarId, PlaceAttr>,
    /// What the deaths placed so far could be wrong for, for their check.
    faults: RefCell<Vec<Fault>>,
}

impl<'a> Splice<'a> {
    /// The splice of the plan `plan` the walk of `liveness` recorded over
    /// a generator whose signature and initializer's receiver are
    /// `signature` and `receiver`.
    ///
    /// # Errors
    ///
    /// A rewritten parameter whose referent is named through a step.
    pub(super) fn new(
        liveness: &'a DropLiveness<'a>,
        plan: &'a DropPlan<'a>,
        (signature, receiver): (&'a CalleeSignature, Option<VarId>),
    ) -> Result<Self> {
        let ctx = liveness.ctx;
        let body = liveness.body;
        let mut slots = vec![None; body.slots.names.len()];
        for (value, slot) in &body.slots.values {
            slots[*slot as usize] = Some(*value);
        }
        let slots: Vec<Value> = slots
            .into_iter()
            .map(|slot| slot.map_or_else(|| body.shape(), Ok))
            .collect::<Result<_>>()?;
        let mut referents = HashMap::new();
        for v in liveness.values.rewritten() {
            let make = liveness
                .values
                .rewritten_place(v)
                .and_then(|op| Operation::get_op::<RefMakeOp>(op, ctx))
                .map_or_else(|| body.shape(), Ok)?;
            let place = make.place(ctx).map_or_else(|| body.shape(), Ok)?;
            if make.get_operand(ctx) != slots[v as usize] {
                return input_err_noloc!(
                    "`{}` rewrites parameter ${v} through a step, which drop elaboration does not destroy",
                    body.slots.symbol
                );
            }
            referents.insert(v, place);
        }
        Ok(Self {
            ctx,
            liveness,
            plan,
            signature,
            receiver,
            slots,
            referents,
            faults: RefCell::default(),
        })
    }

    /// The faults of the deaths [`Self::edits`] placed.
    pub(super) fn into_faults(self) -> Vec<Fault> {
        self.faults.into_inner()
    }

    /// Whether the splice is for the check of faults.
    const fn checks(&self) -> bool {
        self.liveness.checks
    }

    /// The edits placing every death of the body.
    ///
    /// A consuming parameter the body never uses is dead on arrival: Mojo
    /// destroys an unused `deinit self`'s fields before the first statement
    /// runs, so it dies at the function's entry; so does a parameter's
    /// part the body redefines before reading it (upstream's
    /// `scanFunction`). An initializer's `out self` holds nothing on
    /// entry, so it never dies there.
    pub(super) fn edits(&self) -> Edits {
        let liveness = self.liveness;
        let slots = liveness.body.slots;
        let set = liveness.set;
        let entry = slots.entry;
        let mut entry_dead = Vec::new();
        if let Some(plan) = self.plan.blocks.get(&entry) {
            let live = self.effective(&plan.live_in, liveness.facts.entry(entry));
            let parameters = (0..slots.params as VarId).filter(|v| self.receiver != Some(*v));
            let dying: DenseSet = parameters
                .clone()
                .flat_map(|v| set.range(v))
                .filter(|bit| !live.contains(*bit))
                .collect();
            for v in parameters {
                self.deaths(v, &dying, Site::Entry(entry), &mut entry_dead);
            }
        }
        let mut edits = Vec::new();
        self.block(entry, &mut edits);
        order_deaths(&mut entry_dead);
        edits.push(Edit::Entry {
            block: entry,
            deaths: self.unlocated(entry_dead),
        });
        let deinit = (0..slots.params)
            .filter(|slot| self.signature.is_deinit(*slot))
            .map(|slot| self.slots[slot])
            .collect();
        Edits {
            name: slots.symbol.clone(),
            changes: edits,
            deinit,
        }
    }

    /// Whether the body destroys the root `v` whole: an owned value, a
    /// droppable slot ([`droppable_root`]), an initializer's receiver, or
    /// a rewritten parameter, whose death destroys the referent.
    fn droppable(&self, v: VarId) -> bool {
        let slots = self.liveness.body.slots;
        self.liveness.set.is_register_root(v)
            || self.receiver == Some(v)
            || droppable_root(slots.params, &slots.names, self.signature, v)
            || self.liveness.values.is_rewritten(v)
    }

    /// The deaths at `site` of `root` whose bits in `dying` die, whole only
    /// where it is droppable. The check records them, or the hole in the way of
    /// them, which leaves no death.
    fn deaths(&self, root: VarId, dying: &DenseSet, site: Site, out: &mut Vec<Death>) {
        let first = out.len();
        self.liveness
            .values
            .deaths(root, dying, self.droppable(root), out);
        if !self.checks() || self.liveness.set.is_register_root(root) {
            return;
        }
        let fault = |kind| Fault { root, site, kind };
        let mut faults = self.faults.borrow_mut();
        if let Some(part) = self.liveness.set.hole(root, dying) {
            out.truncate(first);
            faults.push(fault(FaultKind::Hole(self.innermost(part))));
            return;
        }
        faults.extend(out[first..].iter().map(|death| {
            let part = death.part().map(Part::ty);
            let whole = || referent(self.ctx, self.slots[root as usize].get_type(self.ctx));
            fault(FaultKind::Death(part.or_else(whole)))
        }));
    }

    /// The path a diagnostic names the missing `part` by, as upstream's
    /// `digIntoTypeAtFieldOffset` follows it to the first run of missing bits:
    /// down to the value that run starts and covers, or whose whole-object bit
    /// it starts at.
    fn innermost(&self, mut part: Part) -> Vec<OwnedStep> {
        let bits = self.missing_bits(part.ty());
        let mut first = bits.iter().take_while(|missing| !**missing).count();
        let mut end = first + bits[first..].iter().take_while(|missing| **missing).count();
        let mut size = bits.len();
        while if first == 0 {
            end < size
        } else {
            first + 1 < size
        } {
            let mut start = 0;
            let Some((step, ty, width)) = self.fields(part.ty()).find_map(|(step, ty)| {
                let width = self.missing_bits(ty).len();
                start += width;
                (first < start).then_some((step, ty, width))
            }) else {
                break;
            };
            let offset = start - width;
            (first, end, size) = (first - offset, end - offset, width);
            part.steps.push((step, ty));
        }
        part.steps.into_iter().map(|(step, _)| step).collect()
    }

    /// Whether each bit of a consumed value of type `ty` is missing: its
    /// fields', then its whole-object bit. Upstream's bits of a value whose
    /// destruction runs no code never are.
    fn missing_bits(&self, ty: TypeHandle) -> Vec<bool> {
        let info = self.liveness.body.reader.types.type_decl_info();
        let missing = !info.drop_runs_no_code(self.ctx, ty).unwrap_or(true);
        let mut bits: Vec<_> = self
            .fields(ty)
            .flat_map(|(_, field)| self.missing_bits(field))
            .map(|bit| bit && missing)
            .collect();
        bits.push(missing);
        bits
    }

    /// The fields of a value of type `ty`, none when it has no layout.
    fn fields(&self, ty: TypeHandle) -> impl Iterator<Item = (OwnedStep, TypeHandle)> + use<> {
        let info = self.liveness.body.reader.types.type_decl_info();
        level_fields(self.ctx, info, ty).into_iter().flatten()
    }

    /// Record the parts `consumed` the op `op` moves out while `live`, live
    /// after it, still holds some of them: a path from the op needs the value
    /// and does not restore them.
    fn used_later(
        &self,
        op: Ptr<Operation>,
        consumed: &[(VarId, std::ops::Range<u32>)],
        live: &DenseSet,
    ) {
        let set = self.liveness.set;
        self.faults.borrow_mut().extend(
            consumed
                .iter()
                .filter(|(_, bits)| bits.clone().any(|bit| live.contains(bit)))
                .filter_map(|(root, bits)| Some((*root, set.path(*root, bits)?)))
                .map(|(root, part)| Fault {
                    root,
                    site: Site::Op(op),
                    kind: FaultKind::LaterUse(part),
                }),
        );
    }

    /// The deaths at `site` of every root with bits in `dying`.
    fn all_deaths(&self, dying: &DenseSet, site: Site) -> Vec<Death> {
        let set = self.liveness.set;
        let mut roots: Vec<VarId> = dying
            .iter()
            .filter(|bit| set.is_value_bit(*bit))
            .map(|bit| set.owner(bit))
            .collect();
        roots.dedup();
        let mut deaths = Vec::new();
        for root in roots {
            self.deaths(root, dying, site, &mut deaths);
        }
        deaths
    }

    /// `live` with the owners the loan generations of `state` keep alive
    /// through it.
    fn effective(&self, live: &DenseSet, state: &LoanGenerationState) -> DenseSet {
        let mut effective = live.clone();
        effective.union(&loan_extras(
            live,
            state,
            self.liveness.loan_roots,
            self.liveness.set,
        ));
        effective
    }

    /// A region's effective live-in, its generations those at `state`.
    fn region_live_in(&self, region: Ptr<BasicBlock>, state: &LoanGenerationState) -> DenseSet {
        self.plan
            .blocks
            .get(&region)
            .map_or_else(DenseSet::default, |plan| {
                self.effective(&plan.live_in, state)
            })
    }

    /// What `death` destroys.
    fn kill(&self, death: &Death) -> Kill {
        let slot = |v: VarId| self.slots[v as usize];
        if let Some(value) = death.register() {
            return Kill::Register(value);
        }
        if let Some(part) = death.part() {
            let mut place = Place::root(death.root, Some(part.root_ty));
            for (step, ty) in &part.steps {
                let projection = match step {
                    OwnedStep::Field(name) => Proj::Field(name.clone()),
                    OwnedStep::Element(index) => Proj::ConstIndex(*index),
                };
                place.project(projection, *ty);
            }
            return Kill::Part {
                slot: slot(death.root),
                place,
            };
        }
        let slot = slot(death.root);
        match self.referents.get(&death.root) {
            Some(place) => Kill::Referent {
                slot,
                place: place.clone(),
            },
            None => Kill::Slot(slot),
        }
    }

    /// `deaths`, each unlocated.
    fn unlocated(&self, deaths: Vec<Death>) -> Vec<Placed> {
        deaths
            .into_iter()
            .map(|death| Placed {
                kill: self.kill(&death),
                location: Location::Unknown,
            })
            .collect()
    }

    /// Place the deaths of one block: its region ops' first, then its own.
    fn block(&self, block: Ptr<BasicBlock>, edits: &mut Vec<Edit>) {
        let ctx = self.ctx;
        let liveness = self.liveness;
        let facts = liveness.facts;
        let Some(plan) = self.plan.blocks.get(&block) else {
            return;
        };
        let terminator = terminator(ctx, block);
        let units: Vec<Ptr<Operation>> = block
            .deref(ctx)
            .iter(ctx)
            .filter(|op| *op != terminator && (region_op(ctx, *op) || facts.stands(*op)))
            .collect();
        let steps: Vec<Step<'_>> = units
            .iter()
            .map(|op| Step {
                generations: facts.before(*op),
                uses: facts.uses(*op),
                accesses: facts.accesses(*op),
                op: region_op(ctx, *op).then(|| self.plan.ops.get(op)).flatten(),
                op_defined: facts.op_defined(*op),
            })
            .collect();
        for (unit, step) in units.iter().zip(&steps) {
            if step.op.is_some() {
                self.op(*unit, edits);
            }
        }
        let trapped = ends_in_never_call(ctx, block);
        let exit = Exit::of(ctx, terminator);
        let mut live_out = plan.live_out.clone();
        liveness
            .demands
            .at_exit(ctx, liveness.set, &mut live_out, terminator);
        if trapped {
            liveness.at_trap(&mut live_out, block);
        }
        let replay = BlockReplay {
            units,
            steps,
            terminator,
            end: facts.end(block),
            yielded: facts.yielded(block),
            term_ended: facts.term_ended(block),
            splice: self,
        };
        edits.push(Edit::Block {
            block,
            items: replay.elaborate(&live_out),
        });
        if let Some(ended) = facts.ended(block) {
            let consumed = liveness.demands.consumed_at_exit(exit, ended);
            if !consumed.is_empty() {
                edits.push(Edit::Exit {
                    block,
                    deaths: consumed
                        .into_iter()
                        .map(|v| Placed {
                            kill: Kill::End(self.slots[v as usize]),
                            location: Location::Unknown,
                        })
                        .collect(),
                });
            }
        }
    }

    /// Place the deaths of one region op's regions. An `hlcf.if` or
    /// `hlcf.comptime_if` destroys at each arm's entry what the arms'
    /// unified live-in keeps and it does not, as
    /// `destroyValuesAtEntryIfNeeded` does; a region destroys on arrival
    /// each owned argument its entry defines that it never reads. A region
    /// ending in a call that never returns destroys nothing on arrival.
    fn op(&self, op: Ptr<Operation>, edits: &mut Vec<Edit>) {
        let ctx = self.ctx;
        if Operation::is_op::<TryOp>(op, ctx) {
            self.try_op(op, edits);
            return;
        }
        let regions = region_blocks(ctx, op);
        for region in &regions {
            self.block(*region, edits);
        }
        let comptime_if = Operation::is_op::<ComptimeIfOp>(op, ctx);
        // A `comptime if`'s regions have none listed.
        let arguments: Vec<Vec<Value>> = if comptime_if {
            Vec::new()
        } else {
            regions
                .iter()
                .map(|region| arguments(ctx, *region))
                .collect()
        };
        let values = self.liveness.values;
        let defined: HashSet<VarId> = arguments
            .iter()
            .flatten()
            .filter_map(|value| values.register_root(*value))
            .collect();
        let mut entries = if Operation::is_op::<IfOp>(op, ctx) {
            self.if_entry_drops(&regions)
        } else if comptime_if {
            self.comptime_if_entry_drops(&regions)
        } else {
            vec![Vec::new(); regions.len()]
        };
        for (deaths, (region, args)) in entries.iter_mut().zip(regions.iter().zip(&arguments)) {
            if ends_in_never_call(ctx, *region) {
                deaths.clear();
                continue;
            }
            deaths.retain(|death| !defined.contains(&death.root));
            deaths.extend(self.unread_arguments(*region, args));
        }
        for (region, deaths) in regions.into_iter().zip(entries) {
            if !deaths.is_empty() {
                edits.push(Edit::Front {
                    block: region,
                    deaths: self.unlocated(deaths),
                });
            }
        }
    }

    /// The deaths on arrival in `region` of the owned arguments `args` its
    /// entry defines and it never reads, in drop order.
    fn unread_arguments(&self, region: Ptr<BasicBlock>, args: &[Value]) -> Vec<Death> {
        let Some(live) = self.plan.blocks.get(&region).map(|plan| &plan.live_in) else {
            return Vec::new();
        };
        let dying: DenseSet = self
            .liveness
            .values
            .register_refs(args.iter().copied())
            .into_iter()
            .flat_map(ValueRef::bits)
            .filter(|bit| !live.contains(*bit))
            .collect();
        let mut deaths = self.all_deaths(&dying, Site::Entry(region));
        order_deaths(&mut deaths);
        deaths
    }

    /// The entry deaths of an `hlcf.if`'s regions, listed in source order:
    /// `then`, each elif's condition and arm, and `else`. As `checkIfOp`
    /// unifies them, each step's arm against the next condition (or the
    /// `else`).
    fn if_entry_drops(&self, regions: &[Ptr<BasicBlock>]) -> Vec<Vec<Death>> {
        let facts = self.liveness.facts;
        let mut deaths = vec![Vec::new(); regions.len()];
        // Step `k` takes the branch to arm `regions[2k]` or on to
        // `regions[2k + 1]`.
        for arm in (0..regions.len() - 1).step_by(2) {
            let state = facts.entry(regions[arm]);
            let taken = self.region_live_in(regions[arm], state);
            let next = self.region_live_in(regions[arm + 1], state);
            let mut unified = taken.clone();
            self.liveness.set.unify(&mut unified, &next);
            deaths[arm] = self.dying(regions[arm], &taken, &unified);
            deaths[arm + 1] = self.dying(regions[arm + 1], &next, &unified);
        }
        deaths
    }

    /// The entry deaths of an `hlcf.comptime_if`'s arms and `else`: each
    /// arm is unified against the arms after it and the `else` in turn,
    /// and what a step destroys on the way on dies before each later
    /// arm's own.
    fn comptime_if_entry_drops(&self, regions: &[Ptr<BasicBlock>]) -> Vec<Vec<Death>> {
        let facts = self.liveness.facts;
        let set = self.liveness.set;
        let mut deaths: Vec<Vec<Death>> = vec![Vec::new(); regions.len()];
        for arm in 0..regions.len() - 1 {
            let state = facts.entry(regions[arm]);
            let taken = self.region_live_in(regions[arm], state);
            let mut rest = DenseSet::default();
            for region in &regions[arm + 1..] {
                set.unify(&mut rest, &self.region_live_in(*region, state));
            }
            let mut unified = taken.clone();
            set.unify(&mut unified, &rest);
            deaths[arm].extend(self.dying(regions[arm], &taken, &unified));
            let on = self.dying(regions[arm + 1], &rest, &unified);
            for later in &mut deaths[arm + 1..] {
                later.extend(on.iter().cloned());
            }
        }
        for (region, deaths) in regions.iter().zip(&mut deaths) {
            if self.destroys_nothing(*region) {
                deaths.clear();
            }
        }
        deaths
    }

    /// Whether nothing dies entering `region`: it is only `hlcf.unreachable`,
    /// where no control arrives, or ends in a call that never returns.
    fn destroys_nothing(&self, region: Ptr<BasicBlock>) -> bool {
        let first = region.deref(self.ctx).get_head();
        first.is_some_and(|op| Operation::is_op::<UnreachableOp>(op, self.ctx))
            || ends_in_never_call(self.ctx, region)
    }

    /// What dies entering `region`, whose effective live-in is `live`, when
    /// the unified live-in of it and its siblings is `unified`, in drop
    /// order: nothing where the region [`Self::destroys_nothing`].
    fn dying(&self, region: Ptr<BasicBlock>, live: &DenseSet, unified: &DenseSet) -> Vec<Death> {
        if self.destroys_nothing(region) {
            return Vec::new();
        }
        let dying: DenseSet = unified.iter().filter(|bit| !live.contains(*bit)).collect();
        let mut deaths = self.all_deaths(&dying, Site::Entry(region));
        order_deaths(&mut deaths);
        deaths
    }

    /// Place the deaths of a `lit.try`'s parts: each handler and a real
    /// `else` destroys on arrival the owned arguments it never reads.
    fn try_op(&self, op: Ptr<Operation>, edits: &mut Vec<Edit>) {
        let ctx = self.ctx;
        if !self.plan.ops.contains_key(&op) {
            return;
        }
        let mut parts: Vec<Ptr<BasicBlock>> = (FIRST_HANDLER_REGION..op.deref(ctx).num_regions())
            .map(|index| region_block(ctx, op, index))
            .collect();
        if !Operation::get_op::<TryOp>(op, ctx).is_some_and(|op| op.has_stub_else(ctx)) {
            parts.push(region_block(ctx, op, ELSE_REGION));
        }
        for part in parts {
            self.block(part, edits);
            let unread = self.unread_arguments(part, &arguments(ctx, part));
            if !unread.is_empty() {
                edits.push(Edit::Front {
                    block: part,
                    deaths: self.unlocated(unread),
                });
            }
        }
        self.block(region_block(ctx, op, TRY_REGION), edits);
    }
}

/// One op's facts as its block's replay reads them.
struct Step<'a> {
    /// The loan generations reaching it.
    generations: &'a LoanGenerationState,
    /// The parts it consumes through its operand values.
    uses: &'a RegisterUses,
    accesses: &'a OpAccesses,
    /// For a region op: its live-in.
    op: Option<&'a DenseSet>,
    /// For a region op: the owned values it defines.
    op_defined: &'a [ValueRef],
}

/// One block's ops with the facts their deaths read.
struct BlockReplay<'a> {
    /// Its ops, and its region ops.
    units: Vec<Ptr<Operation>>,
    steps: Vec<Step<'a>>,
    terminator: Ptr<Operation>,
    /// The generations at the terminator; `None` when it is unreachable.
    end: Option<&'a LoanGenerationState>,
    /// The parts the values the terminator hands on consume.
    yielded: &'a RegisterUses,
    /// The owned values the terminator takes ownership of.
    term_ended: &'a [ValueRef],
    splice: &'a Splice<'a>,
}

impl BlockReplay<'_> {
    /// The block's ops with a death after each one for every value or part
    /// that dies there, in one backward walk from `live_out`.
    ///
    /// A value dies at an op when it is live (loan-aware) before it, or
    /// the op touches or defines it, or a loan generation keeping it alive
    /// retires there, and it is dead after it. A region op is no death
    /// point: its regions end what it uses, and an owned value it defines
    /// that nothing reads dies right after it. What the terminator takes
    /// ownership of is a use there, not a death.
    fn elaborate(self, live_out: &DenseSet) -> Vec<Item> {
        let splice = self.splice;
        let ctx = splice.ctx;
        let set = splice.liveness.set;
        let loan_roots = splice.liveness.loan_roots;
        let mut live = live_out.clone();
        let mut reversed: Vec<Item> = Vec::with_capacity(self.units.len());
        let term_ended: DenseSet = self
            .term_ended
            .iter()
            .copied()
            .flat_map(ValueRef::bits)
            .collect();
        // The terminator reads the values it yields: an owner whose last
        // use that is dies before it.
        if let Some(end) = self.end
            && !self.yielded.retained.is_empty()
        {
            let extra_after = loan_extras(&live, end, loan_roots, set);
            let mut live_after = live.clone();
            live_after.union(&extra_after);
            let marked: Vec<std::ops::Range<u32>> = self
                .yielded
                .retained
                .iter()
                .map(|part| set.mark_ref(&mut live, *part))
                .collect();
            let extra_before = loan_extras(&live, end, loan_roots, set);
            let dying: DenseSet = marked
                .into_iter()
                .flatten()
                .chain(extra_before.iter())
                .filter(|bit| !live_after.contains(*bit) && !term_ended.contains(*bit))
                .collect();
            let deaths = splice.all_deaths(&dying, Site::Op(self.terminator));
            splice.push_reversed(&mut reversed, deaths, &Location::Unknown);
        }
        live.union(&term_ended);
        // An in-place binding's deaths, held until its producer is reached
        // so the producer's deaths join them after the binding.
        let mut pending: Option<InPlaceDeaths> = None;
        let count = self.units.len();
        for (i, op) in self.units.iter().copied().enumerate().rev() {
            let step = &self.steps[i];
            let location = located_at(ctx, op);
            let generation_before = step.generations;
            if let Some(live_in) = step.op {
                if let Some(binding) = pending.take() {
                    binding.splice(splice, &mut reversed, Vec::new());
                }
                let unread: DenseSet = step
                    .op_defined
                    .iter()
                    .copied()
                    .flat_map(ValueRef::bits)
                    .filter(|bit| !live.contains(*bit))
                    .collect();
                splice.push_reversed(
                    &mut reversed,
                    splice.all_deaths(&unread, Site::Op(op)),
                    &location,
                );
                live = live_in.clone();
                reversed.push(Item::Op(op));
                continue;
            }
            let generation_after = if i + 1 < count {
                self.steps[i + 1].generations
            } else {
                self.end.unwrap_or(generation_before)
            };
            let extra_after = loan_extras(&live, generation_after, loan_roots, set);
            let mut live_after = live.clone();
            live_after.union(&extra_after);

            // The backward step.
            let register_uses = step.uses;
            let effects = splice
                .liveness
                .effects(&mut live, step.accesses, register_uses);
            splice.liveness.demands.keep_unbuilt(set, &mut live, op);
            if splice.checks() {
                splice.used_later(op, &effects.consumed, &live_after);
            }
            let extra_before = loan_extras(&live, generation_before, loan_roots, set);

            let retired: Vec<ValueRef> = if std::ptr::eq(generation_before, generation_after)
                || generation_before == generation_after
            {
                Vec::new()
            } else {
                let roots_after = active_drop_loan_roots(generation_after, loan_roots);
                active_drop_loan_roots(generation_before, loan_roots)
                    .difference(&roots_after)
                    .copied()
                    .collect()
            };
            let mut ended = DenseSet::default();
            for (_, range) in &effects.consumed {
                ended.extend(range.clone());
            }
            for v in &effects.moved {
                ended.extend(set.range(*v));
            }
            let dying: DenseSet = effects
                .defined
                .iter()
                .chain(&effects.marked)
                .flat_map(Clone::clone)
                .chain(extra_before.iter())
                // A retired generation's owner dies here only while it is
                // live before: one dead on both sides has died on this
                // path already, at its own last use or its borrower's.
                .chain(
                    retired
                        .iter()
                        .flat_map(|part| set.ref_bits(&live, *part))
                        .filter(|bit| live.contains(*bit) || extra_before.contains(*bit)),
                )
                .filter(|bit| !live_after.contains(*bit) && !ended.contains(*bit))
                .collect();
            let mut dying = splice.all_deaths(&dying, Site::Op(op));
            // An owner whose last use is a scalar the op loads by value
            // dies at that load, before the op runs: the first loaded part
            // its bits hold ranks it.
            let load_rank = |death: &Death| {
                let bits = death.bits();
                if effects.def == Some(death.root)
                    || effects.direct.iter().any(|marked| overlap(marked, &bits))
                    || retired.iter().any(|part| part.overlaps(&bits))
                    || bits.clone().any(|bit| extra_before.contains(bit))
                {
                    return None;
                }
                register_uses
                    .loaded
                    .iter()
                    .find(|(_, part)| part.overlaps(&bits))
                    .map(|(rank, _)| *rank)
            };
            let (mut loaded_deaths, kept): (Vec<Death>, Vec<Death>) = dying
                .into_iter()
                .partition(|death| load_rank(death).is_some());
            dying = kept;
            if let Some(held) = pending.take() {
                // The slot's previous value dying at the producer must die
                // before the binding overwrites it, so that death point
                // stays.
                if held.produced_by(ctx, op) && !dying.iter().any(|death| death.root == held.var) {
                    held.splice(splice, &mut reversed, std::mem::take(&mut dying));
                } else {
                    held.splice(splice, &mut reversed, Vec::new());
                }
            }
            match (step.accesses.in_place, step.accesses.def) {
                (Some(src), Some(var)) => {
                    pending = Some(InPlaceDeaths {
                        mark: reversed.len(),
                        var,
                        src,
                        dying,
                        location: location.clone(),
                    });
                }
                _ => splice.push_reversed(&mut reversed, dying, &location),
            }
            // In the order the op loads them, before it, the owners one
            // operand reads in drop order.
            loaded_deaths.sort_by_key(|death| (load_rank(death), death.order()));
            reversed.push(Item::Op(op));
            splice.push(&mut reversed, &loaded_deaths, &location);
        }
        if let Some(held) = pending {
            held.splice(splice, &mut reversed, Vec::new());
        }
        reversed.reverse();
        reversed
    }
}

impl Splice<'_> {
    /// Push `deaths` in drop order ([`order_deaths`]) onto a block being
    /// built back to front, each at `location`.
    fn push_reversed(&self, reversed: &mut Vec<Item>, mut deaths: Vec<Death>, location: &Location) {
        order_deaths(&mut deaths);
        self.push(reversed, &deaths, location);
    }

    /// Push `deaths`, already in the order they die, as
    /// [`Self::push_reversed`] does.
    fn push(&self, reversed: &mut Vec<Item>, deaths: &[Death], location: &Location) {
        for death in deaths.iter().rev() {
            reversed.push(Item::Death(Placed {
                kill: self.kill(death),
                location: location.clone(),
            }));
        }
    }
}

/// The deaths at an in-place definition, held in the backward walk until
/// its producer: Mojo initializes the binding as the call's result
/// storage, so the call's own deaths come after the binding, and the
/// binding's slot, dead at its definition, dies ahead of them.
struct InPlaceDeaths {
    /// Where the binding's trailing deaths belong in the reversed output.
    mark: usize,
    var: VarId,
    src: Value,
    dying: Vec<Death>,
    /// The binding's location, which its deaths take.
    location: Location,
}

impl InPlaceDeaths {
    fn produced_by(&self, ctx: &Context, op: Ptr<Operation>) -> bool {
        op.deref(ctx).results().any(|result| result == self.src)
    }

    /// Splice the binding's deaths and its producer's into `reversed`: the
    /// binding's slot first, the rest in drop order ([`order_deaths`]).
    fn splice(self, splice: &Splice<'_>, reversed: &mut Vec<Item>, producer: Vec<Death>) {
        let var = self.var;
        let (mut own, rest): (Vec<Death>, Vec<Death>) =
            self.dying.into_iter().partition(|death| death.root == var);
        let mut rest: Vec<Death> = rest.into_iter().chain(producer).collect();
        rest.sort_by_key(Death::order);
        rest.dedup_by(|a, b| a.root == b.root && a.order() == b.order());
        order_deaths(&mut own);
        let mut deaths = Vec::new();
        splice.push(&mut deaths, &rest, &self.location);
        splice.push(&mut deaths, &own, &self.location);
        reversed.splice(self.mark..self.mark, deaths);
    }
}

/// Sort the deaths at one point into the order they die: reverse discovery
/// order, a root's parts in the order its fields are declared, as
/// `destroyValueIfNeeded` walks them.
fn order_deaths(deaths: &mut [Death]) {
    deaths.sort_by_key(Death::order);
}
