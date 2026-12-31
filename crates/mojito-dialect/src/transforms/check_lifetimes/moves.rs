//! The lifetime scan: upstream's `UninitializedValueScan` carrying
//! `TrackedAndInteriorLiveness`, each slot's move/init place tree
//! ([`Node`]) and the interior-origin generations its references carry
//! ([`InteriorState`]), and the owned SSA values a path has ended, checked
//! together in walk order.
//!
//! Moves are field-sensitive: a value transferred with `^`, whole (`x^`)
//! or a field (`p.a^`), may not be read again on that path, but a
//! disjoint sibling (`p.b`) stays usable, to read or to write. A field
//! moved out of a value must be written back before the slot is redefined
//! and before the function exits; a `deinit` parameter's direct fields are
//! exempt because each is destroyed on its own. A reference parameter, and a local aliasing a borrowed
//! parameter's place, holds a whole value again on every way out. A use
//! through a reference whose interior origin a container mutation, or a
//! move of its root, staled on any path to it is rejected.
//!
//! An owned SSA value is one bit: an op that takes ownership of it ends it,
//! and a later read or a second end is a use of an uninitialized value. A
//! destruction ends a slot the same way, each part of it live.
//!
//! A call uses what the closures it reaches capture. The subscript forms the
//! emitter rewrites into their accessors' calls before it verifies are not
//! read.

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::LinkedList;
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result as PlironResult;
use pliron::value::Value;

use mojito_common::error::OwnershipError;
use mojito_common::token::SourceSpan;

use super::destructors::{Fault, FaultKind, Reached, Traps};
use super::facts::{Effect, MoveFacts, OpFacts, Touch, VarId};
use super::region_walk::{ForwardObserver, ForwardScan, walk_forward};
use crate::destructor_rules::{entry_states, refills_maybe_moved};
use crate::hlcf::ops::{ComptimeIfOp, IfOp};
use crate::interior_lattice::InteriorState;
use crate::kgen::call::CallOpInterface;
use crate::move_lattice::{Key, Node, Own, join_node, join_states, place_display};
use crate::place::OwnedStep;

/// Check the lifetimes of the body `facts` reads: every use against the
/// state reaching it, its moves first, then its interior origins; every
/// redefinition and every exit against the holes it would destroy; and
/// every way out against the caller's storage it leaves moved. An
/// initializer's `out self`, `receiver`, is the caller's where the function
/// returns, and where it raises dies field by field, whose holes
/// [`fault_error`] reports.
pub(super) fn check_lifetimes(
    ctx: &Context,
    facts: &MoveFacts,
    receiver: Option<(VarId, Node)>,
) -> Result<(), OwnershipError> {
    // The entry starts every slot `Owned`: the checker guarantees definite
    // assignment before use, so this never causes a false negative for
    // tracking transfers, and avoids a spurious "uninitialized" lattice. It
    // leaves an initializer's fields to this check, so `out self` enters with
    // none built.
    let mut moves = vec![Node::owned(); facts.names.len()];
    let receiver = receiver.map(|(slot, state)| {
        moves[slot as usize] = state;
        slot
    });
    let scan = LifetimeScan {
        ctx,
        facts,
        receiver,
    };
    let entry = LifetimeState {
        moves,
        taken: Node::owned(),
        interior: InteriorState::default(),
        ended: HashSet::new(),
    };
    let mut check = LifetimeObserver {
        ctx,
        facts,
        receiver,
    };
    let flow = walk_forward(ctx, &scan, entry, facts.entry, &mut check)?;
    // A reference parameter is the caller's storage, so it holds a whole
    // value again on each channel that leaves the function.
    for (state, raising) in [
        (&flow.normal, false),
        (&flow.exits, false),
        (&flow.raises, true),
    ] {
        for (var, node) in (0..).zip(state.iter().flat_map(|state| &state.moves)) {
            let caller_storage =
                facts.reference_parameters.contains(&var) || facts.caller_aliases.contains(&var);
            // A register-passable `out self` is returned by its own move.
            let built = receiver == Some(var) && !raising && node.field_hole().is_some();
            if caller_storage || built {
                check_reference_parameter_refilled(node, var, facts, raising)?;
            }
        }
    }
    // Every slot dies at the function's exit, on each channel that leaves
    // it: a value that gets there with a field moved out cannot be
    // destroyed as a whole.
    for state in [&flow.normal, &flow.exits, &flow.raises]
        .into_iter()
        .flatten()
    {
        for (var, node) in (0..).zip(&state.moves) {
            if receiver != Some(var) {
                check_whole_destruction(node, var, facts)?;
            }
        }
    }
    Ok(())
}

/// Reject a module-scope store that refills a field maybe moved out: no
/// decided drop can destroy the old value, and module scope has no drop walk
/// to destroy it on the paths that hold it. `facts` reads the body undeclared,
/// its parameters initialized and every other slot not.
pub(super) fn check_module_scope_refills(
    ctx: &Context,
    facts: &MoveFacts,
) -> Result<(), OwnershipError> {
    let entry = entry_states(facts.names.len(), facts.params, None);
    let mut refill = None;
    observe_move_states(ctx, facts, entry, &mut |state, op| {
        if refill.is_none()
            && let Some(store) = facts.ops.get(&op).and_then(|op| op.refill.as_ref())
            && refills_maybe_moved(&state[store.root as usize], &store.path)
        {
            refill = Some(OwnershipError::ConditionallyMoved {
                var: place_display(&facts.names[store.root as usize], &store.path),
                span: store.span.clone(),
            });
        }
    })?;
    refill.map_or(Ok(()), Err)
}

/// The first in source order of the errors of `faults`, in the order the
/// backward walk of the body `facts` reads meets them. A slot has one error, its
/// first, as upstream diagnoses a value once. `judge` says whether the death of
/// a value at a fault is one.
///
/// # Errors
///
/// As `judge`.
pub(super) fn fault_error(
    facts: &MoveFacts,
    faults: &[Fault],
    mut judge: impl FnMut(&Fault) -> PlironResult<Option<OwnershipError>>,
) -> PlironResult<Option<OwnershipError>> {
    let mut first: HashMap<VarId, OwnershipError> = HashMap::new();
    for fault in faults {
        if first.contains_key(&fault.root) {
            continue;
        }
        let name = &facts.names[fault.root as usize];
        let missing = |part: &[OwnedStep]| {
            let path: Vec<Key> = part.iter().map(owned_key).collect();
            let span = partial_move_span(facts, fault.root, &path);
            (place_display(name, &path), span)
        };
        let error = match &fault.kind {
            FaultKind::LaterUse(part) => {
                let (field, span) = missing(part);
                let var = name.clone();
                Some(OwnershipError::ConsumedFieldUsedLater { field, var, span })
            }
            FaultKind::Hole(part) => {
                let (field, span) = missing(part);
                Some(OwnershipError::FieldDestroyedOutOfTheMiddle { field, span })
            }
            FaultKind::Death(_) => judge(fault)?,
        };
        if let Some(error) = error {
            first.insert(fault.root, error);
        }
    }
    Ok(first.into_values().min_by_key(OwnershipError::span))
}

/// The slots holding a whole value at the call that never returns ending each
/// block of the body `facts` reads that ends in one ([`Traps`]), an
/// initializer's `out self` entering as `receiver` has it.
///
/// # Errors
///
/// None the replay makes: the observer reports nothing.
fn whole_at_traps(
    ctx: &Context,
    facts: &MoveFacts,
    receiver: Option<(VarId, Node)>,
    trap: &dyn Fn(Ptr<BasicBlock>) -> bool,
) -> Result<Traps, OwnershipError> {
    let mut traps = Traps::new();
    let entry = entry_states(facts.names.len(), facts.params, receiver);
    observe_move_states(ctx, facts, entry, &mut |state, op| {
        let last = op
            .deref(ctx)
            .get_next()
            .filter(|next| next.deref(ctx).get_next().is_none());
        let Some(block) = last.and_then(|last| last.deref(ctx).get_parent_block()) else {
            return;
        };
        if !trap(block) {
            return;
        }
        let effect = facts.ops.get(&op).and_then(|op| op.effect.as_ref());
        let whole = (0..).zip(state).filter(|(var, node)| {
            node.whole().0 == Own::Owned
                && !matches!(effect, Some(Effect::Move(moved, _)) if moved == var)
        });
        traps.insert(block, whole.map(|(var, _)| var).collect());
    })?;
    Ok(traps)
}

/// What the replay of the body `facts` reads says reaches its exits, its
/// initializer's `out self` entering as `receiver` has it and `trap` telling
/// the blocks that end in a call that never returns.
///
/// # Errors
///
/// None the replays make: their observers report nothing.
pub(super) fn reached(
    ctx: &Context,
    facts: &MoveFacts,
    receiver: Option<(VarId, Node)>,
    trap: &dyn Fn(Ptr<BasicBlock>) -> bool,
) -> Result<Reached, OwnershipError> {
    Ok(Reached {
        traps: whole_at_traps(ctx, facts, receiver.clone(), trap)?,
        partly_built: partly_built(ctx, facts, receiver)?,
    })
}

/// The ops of the body `facts` reads that its initializer's `out self`,
/// entering as `receiver` has it, reaches with some part of it not
/// initialized on every path.
///
/// # Errors
///
/// None the replay makes: the observer reports nothing.
fn partly_built(
    ctx: &Context,
    facts: &MoveFacts,
    receiver: Option<(VarId, Node)>,
) -> Result<HashSet<Ptr<Operation>>, OwnershipError> {
    let Some((slot, _)) = receiver else {
        return Ok(HashSet::new());
    };
    let scan = LifetimeScan {
        ctx,
        facts,
        receiver: None,
    };
    let entry = LifetimeState {
        moves: entry_states(facts.names.len(), facts.params, receiver),
        taken: Node::owned(),
        interior: InteriorState::default(),
        ended: HashSet::new(),
    };
    let mut built = PartlyBuilt {
        slot,
        ops: HashSet::new(),
    };
    walk_forward(ctx, &scan, entry, facts.entry, &mut built)?;
    Ok(built.ops)
}

/// Replay the moves of the body `facts` reads from `entry`, each slot's state
/// entering it, handing every op and the slots' states reaching it to
/// `observer` exactly once.
///
/// # Errors
///
/// None the replay makes: the observer reports nothing.
pub(super) fn observe_move_states(
    ctx: &Context,
    facts: &MoveFacts,
    entry: Vec<Node>,
    observer: &mut dyn FnMut(&[Node], Ptr<Operation>),
) -> Result<(), OwnershipError> {
    let scan = LifetimeScan {
        ctx,
        facts,
        receiver: None,
    };
    let entry = LifetimeState {
        moves: entry,
        taken: Node::owned(),
        interior: InteriorState::default(),
        ended: HashSet::new(),
    };
    let mut observe = |state: &LifetimeState, op: Ptr<Operation>| -> Result<(), OwnershipError> {
        observer(&state.moves, op);
        Ok(())
    };
    walk_forward(ctx, &scan, entry, facts.entry, &mut observe).map(|_| ())
}

/// What [`partly_built`] collects.
struct PartlyBuilt {
    slot: VarId,
    ops: HashSet<Ptr<Operation>>,
}

impl ForwardObserver<LifetimeState> for PartlyBuilt {
    fn op(&mut self, state: &LifetimeState, op: Ptr<Operation>) -> Result<(), OwnershipError> {
        if state.moves[self.slot as usize].whole().0 != Own::Owned {
            self.ops.insert(op);
        }
        Ok(())
    }

    fn region_op(
        &mut self,
        state: &LifetimeState,
        op: Ptr<Operation>,
    ) -> Result<(), OwnershipError> {
        self.op(state, op)
    }

    fn terminator(
        &mut self,
        state: &LifetimeState,
        op: Ptr<Operation>,
    ) -> Result<(), OwnershipError> {
        self.op(state, op)
    }
}

/// The state one program point carries in the lifetime scan.
#[derive(Clone, PartialEq)]
struct LifetimeState {
    /// Each slot's move/init place tree.
    moves: Vec<Node>,
    /// The parts moved out of an initializer's `out self` and not refilled,
    /// apart from those never built.
    taken: Node,
    /// The interior-origin generations each reference may carry.
    interior: InteriorState,
    /// The owned values some path here has ended since it last defined
    /// them.
    ended: HashSet<Value>,
}

/// The check of each op against the state reaching it.
struct LifetimeObserver<'a> {
    ctx: &'a Context,
    facts: &'a MoveFacts,
    /// An initializer's `out self`, whose redefinition destroys the fields
    /// built so far one by one, but trips over one moved out.
    receiver: Option<VarId>,
}

impl LifetimeObserver<'_> {
    /// Reject a use of an owned value some path here has ended, operand by
    /// operand, as `scanBlock` calls `checkUse` for a read one and
    /// `checkConsume` for a taken one.
    fn registers(&self, state: &LifetimeState, op: Ptr<Operation>) -> Result<(), OwnershipError> {
        let Some(op) = self.facts.registers.ops.get(&op) else {
            return Ok(());
        };
        let taken_before = |at: usize| {
            let (earlier, value) = (&op.operands[..at], op.operands[at].value);
            earlier.iter().any(|o| o.taken && o.value == value)
        };
        (0..op.operands.len())
            .find(|at| state.ended.contains(&op.operands[*at].value) || taken_before(*at))
            .map_or(Ok(()), |at| {
                Err(OwnershipError::UseAfterMove {
                    var: value_name(self.ctx, op.operands[at].value).to_string(),
                    span: op.span.clone(),
                })
            })
    }
}

impl ForwardObserver<LifetimeState> for LifetimeObserver<'_> {
    fn op(&mut self, state: &LifetimeState, op: Ptr<Operation>) -> Result<(), OwnershipError> {
        let facts = self.facts;
        if let Some(op_facts) = facts.ops.get(&op) {
            check_uses(&state.moves, op_facts, facts)?;
            if let Some(var) = op_facts.defines {
                let held = if self.receiver == Some(var) {
                    &state.taken
                } else {
                    &state.moves[var as usize]
                };
                check_whole_destruction(held, var, facts)?;
            }
        }
        if let Some(interior) = &facts.interior {
            state
                .interior
                .check_uses(self.ctx, interior.uses(op), SourceSpan::clone, |var| {
                    facts.names[var as usize].clone()
                })?;
        }
        self.registers(state, op)
    }

    fn region_op(
        &mut self,
        state: &LifetimeState,
        op: Ptr<Operation>,
    ) -> Result<(), OwnershipError> {
        self.registers(state, op)
    }

    fn terminator(
        &mut self,
        state: &LifetimeState,
        op: Ptr<Operation>,
    ) -> Result<(), OwnershipError> {
        self.registers(state, op)
    }
}

/// The lifetime scan of one body: each slot's place tree, moved and
/// redefined by the effects its facts record, and the interior
/// generations its references carry, when the body installs any.
struct LifetimeScan<'f> {
    ctx: &'f Context,
    facts: &'f MoveFacts,
    /// An initializer's `out self`, whose moved parts it tells from the
    /// unbuilt ones.
    receiver: Option<VarId>,
}

impl ForwardScan for LifetimeScan<'_> {
    type State = LifetimeState;

    fn join(&self, state: &LifetimeState, other: &LifetimeState) -> LifetimeState {
        LifetimeState {
            moves: join_states(&state.moves, &other.moves),
            taken: join_node(&state.taken, &other.taken),
            interior: state.interior.clone().join(self.ctx, &other.interior),
            ended: state.ended.union(&other.ended).copied().collect(),
        }
    }

    fn transfer(&self, state: &mut LifetimeState, op: Ptr<Operation>) {
        match self.facts.ops.get(&op).and_then(|op| op.effect.as_ref()) {
            Some(Effect::Move(var, path)) => {
                state.moves[*var as usize].do_move(path);
                if self.receiver == Some(*var) {
                    state.taken.do_move(path);
                }
            }
            Some(Effect::Def(var, path)) => {
                state.moves[*var as usize].do_def(path);
                if self.receiver == Some(*var) {
                    state.taken.do_def(path);
                }
            }
            None => {}
        }
        if let Some(interior) = &self.facts.interior {
            interior.transfer(self.ctx, &mut state.interior, op);
        }
        self.end(state, op);
        self.define(state, op);
    }

    fn enter_op(&self, state: &mut LifetimeState, op: Ptr<Operation>) {
        self.end(state, op);
    }

    fn leave_op(&self, state: &mut LifetimeState, op: Ptr<Operation>) {
        self.define(state, op);
    }

    fn terminate(&self, state: &mut LifetimeState, op: Ptr<Operation>) {
        self.end(state, op);
    }

    fn enter_block(&self, state: &mut LifetimeState, block: Ptr<BasicBlock>) {
        for value in self
            .facts
            .registers
            .arguments
            .get(&block)
            .into_iter()
            .flatten()
        {
            state.ended.remove(value);
        }
    }
}

impl LifetimeScan<'_> {
    /// End the owned values `op` takes.
    fn end(&self, state: &mut LifetimeState, op: Ptr<Operation>) {
        if let Some(op) = self.facts.registers.ops.get(&op) {
            let taken = op.operands.iter().filter(|operand| operand.taken);
            state.ended.extend(taken.map(|operand| operand.value));
        }
    }

    /// Give each owned value `op` yields its value.
    fn define(&self, state: &mut LifetimeState, op: Ptr<Operation>) {
        for value in self
            .facts
            .registers
            .ops
            .get(&op)
            .into_iter()
            .flat_map(|op| &op.defines)
        {
            state.ended.remove(value);
        }
    }
}

/// The name upstream's `OriginTrackable` gives an owned value.
fn value_name(ctx: &Context, value: Value) -> &'static str {
    let Some(op) = value.defining_op() else {
        return OwnershipError::ANONYMOUS;
    };
    let dynamic = Operation::get_op_dyn(op, ctx);
    if op_cast::<dyn CallOpInterface>(dynamic.as_ref()).is_some() {
        "(call result)"
    } else if Operation::is_op::<IfOp>(op, ctx) || Operation::is_op::<ComptimeIfOp>(op, ctx) {
        "(if result)"
    } else {
        OwnershipError::ANONYMOUS
    }
}

/// Check one op's uses against the current state, returning the first
/// violation: a read or write through a moved place. A use beside a hole is
/// none.
fn check_uses(state: &[Node], op: &OpFacts, facts: &MoveFacts) -> Result<(), OwnershipError> {
    for used in &op.uses {
        let node = &state[used.root as usize];
        let name = &facts.names[used.root as usize];
        let (sev, blame) = match &used.touch {
            Touch::Read => node.read(&used.path),
            Touch::Write { parent } => node.base_at(parent),
        };
        if sev != Own::Owned {
            let var = place_display(name, &blame);
            let span = used.span.clone();
            return Err(match sev {
                Own::Moved => OwnershipError::UseAfterMove { var, span },
                _ => OwnershipError::ConditionallyMoved { var, span },
            });
        }
    }
    Ok(())
}

/// Reject leaving the function with `var`, holding the caller's storage,
/// or a field of it, transferred away and not written back.
fn check_reference_parameter_refilled(
    node: &Node,
    var: VarId,
    facts: &MoveFacts,
    raising: bool,
) -> Result<(), OwnershipError> {
    let (own, path) = node.whole();
    if own == Own::Owned {
        return Ok(());
    }
    let var_name = place_display(&facts.names[var as usize], &path);
    let span = partial_move_span(facts, var, &path);
    Err(if raising {
        OwnershipError::UseAfterMove {
            var: var_name,
            span,
        }
    } else {
        OwnershipError::ReferenceParameterLeftUninitialized {
            var: var_name,
            span,
        }
    })
}

/// Reject a whole destruction or redefinition of `var` while a field of
/// it (or, for a `deinit` parameter, a field of one of its direct fields)
/// is moved out and not reinitialized.
fn check_whole_destruction(
    node: &Node,
    var: VarId,
    facts: &MoveFacts,
) -> Result<(), OwnershipError> {
    let hole = if facts.deinit_parameters.contains(&var) {
        node.direct_field_hole()
    } else {
        node.field_hole()
    };
    hole.map_or(Ok(()), |path| {
        Err(OwnershipError::FieldDestroyedOutOfTheMiddle {
            field: place_display(&facts.names[var as usize], &path),
            span: partial_move_span(facts, var, &path),
        })
    })
}

/// The key of an owned step.
fn owned_key(step: &OwnedStep) -> Key {
    match step {
        OwnedStep::Field(name) => Key::Field(name.clone()),
        OwnedStep::Element(index) => Key::ConstIndex(*index),
    }
}

/// The source span of the transfer that moved `path`, or what holds it, out of
/// `var`: the blamed hole's own `^`, the first in source order.
fn partial_move_span(facts: &MoveFacts, var: VarId, path: &[Key]) -> SourceSpan {
    facts
        .consumers
        .iter()
        .find(|(root, moved, _)| *root == var && path.starts_with(moved))
        .map_or_else(
            || SourceSpan::new(None, (0, 0)),
            |(_, _, span)| span.clone(),
        )
}
