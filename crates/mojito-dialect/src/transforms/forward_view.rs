//! The view of a function op's body a census of its unused arguments or
//! parameters reads once each direct call passes nothing for its callee's
//! removals: upstream's `RemoveUnusedParams` reads each generator after its
//! walk callees first has rewritten the calls in it.
//!
//! The view drops the operands those calls no longer pass and erases
//! what only computed one, as MIR's `erase_forward_chains` erases each
//! instruction, allocation, and region result nothing reads
//! ([`Body::erase_forward_chains`]).
//!
//! [`erase_unread`] applies the same erasures to a whole function, a view
//! dropping nothing, as MIR's inliner sweeps a caller after a splice.

use std::collections::{BTreeSet, HashMap, HashSet};

use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::{Use, Value};

use crate::export::{ScalarForm, binary_operator, scalar_form, value_register};
use crate::hlcf::interfaces::parent_node;
use crate::hlcf::ops::{BreakOp, IfOp, LoopOp, YieldOp};
use crate::kgen::call::{CallOp, CallOpInterface, RaiseEdgeInterface};
use crate::kgen::pog::OptionalNumber;
use crate::kgen::variant::VariantCreateOp;
use crate::lit::ops::{ErrorReturnOp, TryOp};
use crate::lit::pointer::RefToPointerOp;
use crate::mojito::call::{CallMethodOp, name_of};
use crate::mojito::lifecycle::{ValueCopyOp, ValueMoveOp};
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::OperatorCallOp;
use crate::mojito::variant::VariantCopyOp;
use crate::pop::atomic::is_atomic_access;
use crate::pop::memory::{
    LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp,
    StackAllocationOp, StoreOp,
};
use crate::rewriter::{error_slots, nested_ops, remove_operands, remove_results};
use crate::transforms::callees::Callees;
use crate::transforms::trivial_types::TrivialTypes;
use mojito_mir::mir::{
    MirFunctionDeclaration, has_no_destructor, operator_method, passes_receiver,
    removed_argument_operands, removed_call_operands,
};

/// Erase from `function`, the function op `symbol` so declared, each op
/// nothing reads that only computes its results, each allocation only
/// stored to, and each `hlcf.if` or `hlcf.loop` result nothing reads, until
/// none is left ([`Body::erase_forward_chains`] over a view dropping
/// nothing), as MIR's `erase_removed_operands` sweeps a caller after a
/// splice before elaboration: the compile-time arguments of a spliced call
/// are attributes at the pin, so what computed only their values goes
/// with the call. `destroy_indexes` are the index constants a destroy still
/// reads ([`Body::destroy_indexes`]). Returns whether it erased one.
///
/// # Errors
///
/// A type the module cannot export.
pub fn erase_unread(
    ctx: &mut Context,
    (symbol, function): (&str, Ptr<Operation>),
    declaration: &MirFunctionDeclaration,
    (callees, types): (&Callees, &TrivialTypes),
    destroy_indexes: &HashSet<Ptr<Operation>>,
) -> Result<bool> {
    let ops = nested_ops(ctx, function);
    let mut view = View::default();
    Body {
        ctx,
        function,
        ops: ops.clone(),
        symbol,
        declaration,
        callees,
        types,
        destroy_indexes,
    }
    .erase_forward_chains(&mut view)?;
    if view.dead.is_empty() && view.dropped.is_empty() && view.unread_results.is_empty() {
        return Ok(false);
    }
    let dropped = apply_exits(ctx, &view);
    erase_dead(ctx, &ops, &view.dead);
    drop_results(ctx, dropped);
    Ok(true)
}

/// Drop what `view` says each `hlcf.if` or `hlcf.loop` exit no longer
/// carries, and each allocation `view` erases from the lifetime markers
/// naming it, a marker left naming none with it. Returns the unread
/// results `view` drops, whether or not an exit carried them, which an op
/// `view` erases may still read: drop them ([`drop_results`]) once
/// [`erase_dead`] has erased those ops.
#[must_use]
pub fn apply_exits(ctx: &mut Context, view: &View) -> DroppedResults {
    let mut exits: HashMap<Ptr<Operation>, Vec<usize>> = HashMap::new();
    let mut markers: HashMap<Ptr<Operation>, Vec<usize>> = HashMap::new();
    for &(op, index) in &view.dropped {
        if view.dead.contains(&op) {
            continue;
        }
        if Operation::is_op::<YieldOp>(op, ctx) || Operation::is_op::<BreakOp>(op, ctx) {
            exits.entry(op).or_default().push(index);
        } else if Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
            || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
        {
            markers.entry(op).or_default().push(index);
        }
    }
    let mut nodes: HashMap<Ptr<Operation>, BTreeSet<usize>> = HashMap::new();
    for &(node, index) in &view.unread_results {
        if !within_dead(ctx, node, &view.dead) {
            nodes.entry(node).or_default().insert(index);
        }
    }
    for (exit, mut positions) in exits {
        positions.sort_unstable();
        positions.dedup();
        remove_operands(ctx, exit, &positions);
    }
    for (marker, mut positions) in markers {
        positions.sort_unstable();
        positions.dedup();
        remove_operands(ctx, marker, &positions);
        if marker.deref(ctx).get_num_operands() == 0 {
            Operation::erase(marker, ctx);
        }
    }
    DroppedResults(
        nodes
            .into_iter()
            .map(|(node, positions)| (node, positions.into_iter().collect()))
            .collect(),
    )
}

/// The results of each `hlcf.if` or `hlcf.loop` nothing reads, which its
/// exits no longer carry ([`apply_exits`]).
pub struct DroppedResults(Vec<(Ptr<Operation>, Vec<usize>)>);

/// Drop the results `dropped` names, once no erased op reads them.
pub fn drop_results(ctx: &Context, dropped: DroppedResults) {
    for (node, positions) in dropped.0 {
        remove_results(ctx, node, &positions);
    }
}

/// Erase each op of `ops`, a body's ops each before those it nests, that
/// `dead` holds, readers before what they read; one nested in an erased op
/// goes with it.
pub fn erase_dead(ctx: &mut Context, ops: &[Ptr<Operation>], dead: &HashSet<Ptr<Operation>>) {
    let mut erased = Vec::new();
    for &op in ops.iter().rev() {
        if dead.contains(&op)
            && !op
                .deref(ctx)
                .get_parent_op(ctx)
                .is_some_and(|parent| within_dead(ctx, parent, dead))
        {
            erased.push(op);
        }
    }
    for op in erased {
        Operation::erase(op, ctx);
    }
}

/// A function's body, as the census reads it.
pub struct Body<'b> {
    pub ctx: &'b Context,
    pub function: Ptr<Operation>,
    /// Every op of the body, each before those in its regions.
    pub ops: Vec<Ptr<Operation>>,
    pub symbol: &'b str,
    pub declaration: &'b MirFunctionDeclaration,
    pub callees: &'b Callees,
    pub types: &'b TrivialTypes,
    /// The index constants a destroy reads: those an inliner's run minted
    /// for the destroys its binding folded
    /// ([`crate::transforms::lifecycle_calls::is_destroy_index`]), which
    /// MIR's transient `pointer.destroy` reads until the splice's
    /// lifecycles are lowered. Outside that window nothing reads one.
    pub destroy_indexes: &'b HashSet<Ptr<Operation>>,
}

impl Body<'_> {
    /// The body read with each direct call passing no operand for its
    /// callee's `removed` arguments, and with what only computed one
    /// erased; the body as it stands when no call drops one.
    pub fn view<'r>(&self, removed: &dyn Fn(&str) -> Option<&'r [u32]>) -> Result<View> {
        let mut view = View::default();
        for &op in &self.ops {
            for index in self.removed_operands(op, removed)? {
                view.dropped.insert((op, index));
            }
        }
        if !view.dropped.is_empty() {
            self.erase_forward_chains(&mut view)?;
        }
        Ok(view)
    }

    /// Erase in `view` each op only its dropped operands read, as MIR's
    /// `erase_forward_chains` erases each instruction, allocation, and
    /// region result nothing reads, until none is left.
    ///
    /// An op goes when it only computes its results ([`Self::erasable`])
    /// and nothing reads them; an allocation goes with its stores when
    /// nothing but a store into it or a lifetime marker names it; and an
    /// `hlcf.if` or `hlcf.loop` result nothing reads goes, taking its arms'
    /// yielded values or its breaks' carried ones with it, and goes with
    /// none when no exit carries it, as from a loop no `break` leaves: MIR's
    /// `prune_unread_results` and upstream's `RemoveUnusedLoopResults` drop
    /// an unread result whatever its exits are. A `lit.try`'s error slot
    /// reads its allocation, as MIR's `try` reads its error register; the
    /// function's own is read when a `lit.error_return`, which reads it
    /// without an operand, stands in the body, as MIR's
    /// `function_register_reads` counts it once per error return; and no
    /// error slot goes by the store-only rule.
    pub fn erase_forward_chains(&self, view: &mut View) -> Result<()> {
        let ctx = self.ctx;
        let slots = error_slots(ctx, self.function);
        let returns_error = self
            .ops
            .iter()
            .any(|&op| Operation::is_op::<ErrorReturnOp>(op, ctx));
        let caught: HashSet<u32> = self
            .ops
            .iter()
            .filter_map(|&op| Operation::get_op::<TryOp>(op, ctx)?.error_slots(ctx))
            .flat_map(|slots| slots.0)
            .filter_map(|slot| match slot {
                OptionalNumber::Some(slot) => Some(slot),
                OptionalNumber::Absent => None,
            })
            .collect();
        let mut exits: HashMap<Ptr<Operation>, Vec<Ptr<Operation>>> = HashMap::new();
        for &op in &self.ops {
            let yields = Operation::is_op::<YieldOp>(op, ctx);
            if (yields || Operation::is_op::<BreakOp>(op, ctx))
                && let Some(node) = parent_node(ctx, op)
                && (if yields {
                    Operation::is_op::<IfOp>(node, ctx)
                } else {
                    Operation::is_op::<LoopOp>(node, ctx)
                })
            {
                exits.entry(node).or_default().push(op);
            }
        }
        loop {
            let mut changed = false;
            for &op in self.ops.iter().rev() {
                if view.dead.contains(&op) {
                    continue;
                }
                let results: Vec<Value> = op.deref(ctx).results().collect();
                if Operation::is_op::<IfOp>(op, ctx) || Operation::is_op::<LoopOp>(op, ctx) {
                    for (index, result) in results.iter().enumerate() {
                        if view.read(ctx, *result) {
                            continue;
                        }
                        changed |= view.unread_results.insert((op, index));
                        for exit in exits.get(&op).into_iter().flatten() {
                            changed |= view.dropped.insert((*exit, index));
                        }
                    }
                }
                if Operation::is_op::<StackAllocationOp>(op, ctx) {
                    let address = op.deref(ctx).get_result(0);
                    let register = value_register(ctx, address).ok();
                    let slot = register.is_some_and(|register| slots.contains(&register));
                    if (returns_error && slot)
                        || register.is_some_and(|register| caught.contains(&register))
                    {
                        continue;
                    }
                    if !slot && let Some(stores) = view.stores_alone(ctx, address) {
                        view.dead.insert(op);
                        view.dead.extend(stores);
                        for using in address.uses(ctx) {
                            view.dropped
                                .insert((using.user_op(), using.find_index(ctx)));
                        }
                        changed = true;
                        continue;
                    }
                }
                if !results.is_empty()
                    && results.iter().all(|result| !view.read(ctx, *result))
                    && self.erasable(op)?
                {
                    view.dead.insert(op);
                    changed = true;
                }
            }
            if !changed {
                return Ok(());
            }
        }
    }

    /// The arguments, by slot, of the body `arguments` enters that every
    /// call of the function itself passes back at their own position
    /// ([`SelfCall`]); none when it never calls itself, or calls itself
    /// through a spread, which binds as many arguments as its pack holds.
    ///
    /// An operand passes an argument back when it holds it as the body
    /// received it ([`Self::argument_views`]).
    pub fn self_forwarded_arguments(&self, arguments: &[Value]) -> Vec<u32> {
        let views = self.argument_views(arguments);
        let itself = |slot: u32, value: Value| views.get(&value) == Some(&slot);
        let declaration = self.declaration;
        let mut forwarded: Option<Vec<u32>> = None;
        for &op in &self.ops {
            let Some(call) = SelfCall::of(self.ctx, op, self.symbol, declaration) else {
                continue;
            };
            let passed: Vec<u32> = (0..arguments.len() as u32)
                .filter(|&slot| {
                    if call.spread {
                        return false;
                    }
                    if declaration.has_receiver && slot == 0 {
                        return call.receiver.is_some_and(|receiver| itself(slot, receiver));
                    }
                    let positional =
                        removed_argument_operands(declaration, &[slot], call.arguments.len());
                    positional.len() == 1
                        && positional
                            .iter()
                            .all(|&index| itself(slot, call.arguments[index]))
                })
                .collect();
            match &mut forwarded {
                Some(slots) => slots.retain(|slot| passed.contains(slot)),
                None => forwarded = Some(passed),
            }
        }
        forwarded.unwrap_or_default()
    }

    /// The operand indexes of `op` that bind its callee's `removed`
    /// arguments, when it is a direct call: a `kgen.call`'s, whose operand
    /// 0 is a method's receiver ([`passes_receiver`]); a resolved
    /// `mojito.call_method`'s, whose receiver leads; or a resolved
    /// `mojito.operator_call`'s, the call of the dunder its operator names
    /// on its left operand.
    fn removed_operands<'r>(
        &self,
        op: Ptr<Operation>,
        removed: &dyn Fn(&str) -> Option<&'r [u32]>,
    ) -> Result<Vec<usize>> {
        let ctx = self.ctx;
        if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            let (Some(callee), Some(operands)) = (call.callee(ctx), call.call_operands(ctx)) else {
                return Ok(Vec::new());
            };
            return Ok(self.callee(&callee.symbol, removed)?.map_or_else(
                Vec::new,
                |(slots, declaration)| {
                    removed_call_operands(declaration, slots, operands.arguments.len())
                        .into_iter()
                        .collect()
                },
            ));
        }
        let (target, arguments) = if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            let target = call.gap(ctx).and_then(|gap| name_of(&gap.resolved));
            let arguments = call
                .call_operands(ctx)
                .map_or(0, |operands| operands.arguments.len());
            (target, arguments)
        } else if let Some(gap) =
            Operation::get_op::<OperatorCallOp>(op, ctx).and_then(|call| call.gap(ctx))
        {
            let dunder = binary_operator(ctx, op).and_then(operator_method);
            (dunder.map(|_| gap.resolved), 1)
        } else {
            return Ok(Vec::new());
        };
        let Some(target) = target else {
            return Ok(Vec::new());
        };
        let Some((slots, declaration)) = self.callee(&target, removed)? else {
            return Ok(Vec::new());
        };
        // The receiver leads the operands.
        let receiver = (declaration.has_receiver && slots.contains(&0)).then_some(0);
        Ok(receiver
            .into_iter()
            .chain(
                removed_argument_operands(declaration, slots, arguments)
                    .into_iter()
                    .map(|position| position + 1),
            )
            .collect())
    }

    /// The `removed` arguments of the callee `target` and its declaration,
    /// when it removes any: the body's own for a call of itself.
    fn callee<'r>(
        &self,
        target: &str,
        removed: &dyn Fn(&str) -> Option<&'r [u32]>,
    ) -> Result<Option<(&'r [u32], &MirFunctionDeclaration)>> {
        let Some(slots) = removed(target).filter(|slots| !slots.is_empty()) else {
            return Ok(None);
        };
        if target == self.symbol {
            return Ok(Some((slots, self.declaration)));
        }
        Ok(self
            .callees
            .callee(self.ctx, target)?
            .map(|callee| (slots, &callee.declaration)))
    }

    /// Whether `op` only computes its results, as MIR's
    /// `erase_forward_chains` asks of an instruction: one that would be
    /// trivially dead but a move or a variant's construction or copy, a
    /// built-in operator over values with no destructor, which a division's
    /// trap does not keep, and a copy that is its value's bits
    /// ([`TrivialTypes::copy_is_identity`]). A destroy's index the view
    /// holds ([`Self::destroy_indexes`]), which MIR's destroy reads, is not.
    fn erasable(&self, op: Ptr<Operation>) -> Result<bool> {
        let ctx = self.ctx;
        if self.destroy_indexes.contains(&op) {
            return Ok(false);
        }
        // A copy runs the `__copyinit__` its instance's type decides, which
        // only a copy of the value's bits does not.
        if Operation::is_op::<ValueCopyOp>(op, ctx) {
            let copied = op.deref(ctx).get_operand(0).get_type(ctx);
            return self.types.copy_is_identity(ctx, copied);
        }
        // A move, and a variant's construction or copy, may run a
        // constructor an instance decides, which MIR's view keeps.
        if Operation::is_op::<ValueMoveOp>(op, ctx)
            || Operation::is_op::<VariantCreateOp>(op, ctx)
            || Operation::is_op::<VariantCopyOp>(op, ctx)
        {
            return Ok(false);
        }
        if crate::effects::would_be_trivially_dead(ctx, op) {
            return Ok(true);
        }
        if !matches!(
            scalar_form(ctx, op),
            Some(ScalarForm::Binary(_) | ScalarForm::Unary(_))
        ) {
            return Ok(false);
        }
        for operand in op.deref(ctx).operands() {
            if !has_no_destructor(&self.types.export(ctx, operand.get_type(ctx))?) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The argument, by slot, each value of the body holds as the body
    /// received it: its entry block argument among `arguments`, a pointer
    /// conversion or bitcast of one, or a load of the allocation it spills
    /// into ([`Self::argument_spills`]), as MIR's `parameter_views` reads
    /// the forwards upstream sees a self-recursive call pass back.
    fn argument_views(&self, arguments: &[Value]) -> HashMap<Value, u32> {
        let ctx = self.ctx;
        let mut views: HashMap<Value, u32> = arguments
            .iter()
            .enumerate()
            .map(|(slot, argument)| (*argument, slot as u32))
            .collect();
        let spills = self.argument_spills(&views);
        for &op in &self.ops {
            let source = if Operation::is_op::<PointerConvertOp>(op, ctx)
                || Operation::is_op::<RefToPointerOp>(op, ctx)
                || Operation::is_op::<PointerBitcastOp>(op, ctx)
            {
                views.get(&op.deref(ctx).get_operand(0)).copied()
            } else if Operation::is_op::<LoadOp>(op, ctx) && !is_atomic_access(ctx, op) {
                spills.get(&op.deref(ctx).get_operand(0)).copied()
            } else {
                None
            };
            if let Some(slot) = source {
                views.insert(op.deref(ctx).get_result(0), slot);
            }
        }
        views
    }

    /// Each allocation of the body that holds an entry argument among
    /// `entries` throughout: that argument's store is its one store, and
    /// every other use but a lifetime marker is a load.
    fn argument_spills(&self, entries: &HashMap<Value, u32>) -> HashMap<Value, u32> {
        let ctx = self.ctx;
        let mut spills = HashMap::new();
        for &op in &self.ops {
            if !Operation::is_op::<StackAllocationOp>(op, ctx) {
                continue;
            }
            let address = op.deref(ctx).get_result(0);
            let mut stored = Vec::new();
            let mut held = true;
            for using in address.uses(ctx) {
                let user = using.user_op();
                if is_lifetime_marker(ctx, user) {
                    continue;
                }
                let plain = !is_atomic_access(ctx, user);
                let index = using.find_index(ctx);
                if plain && index == 1 && Operation::is_op::<StoreOp>(user, ctx) {
                    stored.push(user.deref(ctx).get_operand(0));
                } else if !(plain && index == 0 && Operation::is_op::<LoadOp>(user, ctx)) {
                    held = false;
                }
            }
            if let ([value], true) = (stored.as_slice(), held)
                && let Some(&slot) = entries.get(value)
            {
                spills.insert(address, slot);
            }
        }
        spills
    }
}

/// The body a census reads: the operands its calls drop for their callees'
/// removed arguments, and the ops erased as only serving one.
#[derive(Clone, Default)]
pub struct View {
    /// Each use, as its op and operand index, the view no longer counts.
    pub dropped: HashSet<(Ptr<Operation>, usize)>,
    pub dead: HashSet<Ptr<Operation>>,
    /// Each `hlcf.if` or `hlcf.loop` result, as its node and result index,
    /// the view drops as unread, whether or not an exit carries it.
    pub unread_results: HashSet<(Ptr<Operation>, usize)>,
}

impl View {
    /// Whether the view still counts `using`.
    pub fn counts(&self, ctx: &Context, using: &Use<Value>) -> bool {
        let user = using.user_op();
        !self.dead.contains(&user) && !self.dropped.contains(&(user, using.find_index(ctx)))
    }

    /// Whether some use of `value` still counts.
    pub fn read(&self, ctx: &Context, value: Value) -> bool {
        value.uses(ctx).iter().any(|using| self.counts(ctx, using))
    }

    /// Whether some use of the entry argument `argument` counts and is no
    /// dead spill of it ([`Self::is_dead_spill`]).
    pub fn uses(&self, ctx: &Context, argument: Value) -> bool {
        argument
            .uses(ctx)
            .iter()
            .any(|using| self.counts(ctx, using) && !self.is_dead_spill(ctx, using))
    }

    /// Whether `using` is the value operand of a `pop.store` into a
    /// `pop.stack_allocation` whose every other counted use is a lifetime
    /// marker.
    pub fn is_dead_spill(&self, ctx: &Context, using: &Use<Value>) -> bool {
        let store = using.user_op();
        if !Operation::is_op::<StoreOp>(store, ctx)
            || is_atomic_access(ctx, store)
            || using.find_index(ctx) != 0
        {
            return false;
        }
        let address = store.deref(ctx).get_operand(1);
        address
            .defining_op()
            .is_some_and(|allocation| Operation::is_op::<StackAllocationOp>(allocation, ctx))
            && self
                .stores_alone(ctx, address)
                .is_some_and(|stores| stores == [store])
    }

    /// The stores into the allocation `address` when nothing else the view
    /// counts names it but a lifetime marker: none reads it.
    fn stores_alone(&self, ctx: &Context, address: Value) -> Option<Vec<Ptr<Operation>>> {
        let mut stores = Vec::new();
        for using in address.uses(ctx) {
            if !self.counts(ctx, &using) {
                continue;
            }
            let user = using.user_op();
            if Operation::is_op::<StoreOp>(user, ctx)
                && !is_atomic_access(ctx, user)
                && using.find_index(ctx) == 1
            {
                stores.push(user);
            } else if !is_lifetime_marker(ctx, user) {
                return None;
            }
        }
        Some(stores)
    }
}

/// The operands a call of the function itself passes it.
struct SelfCall {
    receiver: Option<Value>,
    arguments: Vec<Value>,
    /// Whether the call spreads a pack, which binds as many arguments as
    /// it holds.
    spread: bool,
}

impl SelfCall {
    /// The operands `op` passes `symbol`, so declared, if it calls it: a
    /// `kgen.call`, whose operand 0 is the receiver of a method
    /// ([`passes_receiver`]), a resolved `mojito.call_method`, or a
    /// resolved `mojito.operator_call`, whose left operand is the receiver.
    fn of(
        ctx: &Context,
        op: Ptr<Operation>,
        symbol: &str,
        declaration: &MirFunctionDeclaration,
    ) -> Option<Self> {
        if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            if call.callee(ctx)?.symbol != symbol {
                return None;
            }
            let spread = call
                .gap(ctx)
                .is_some_and(|gap| gap.spread != OptionalNumber::Absent);
            let mut arguments = call.call_operands(ctx)?.arguments;
            let receiver = (passes_receiver(declaration) && !arguments.is_empty())
                .then(|| arguments.remove(0));
            return Some(Self {
                receiver,
                arguments,
                spread,
            });
        }
        if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            let gap = call.gap(ctx)?;
            if name_of(&gap.resolved).as_deref() != Some(symbol) {
                return None;
            }
            let operands = call.call_operands(ctx)?;
            return Some(Self {
                receiver: operands.leading,
                arguments: operands.arguments,
                spread: gap.spread != OptionalNumber::Absent,
            });
        }
        let gap = Operation::get_op::<OperatorCallOp>(op, ctx)?.gap(ctx)?;
        if gap.resolved != symbol || binary_operator(ctx, op).and_then(operator_method).is_none() {
            return None;
        }
        let operation = op.deref(ctx);
        Some(Self {
            receiver: Some(operation.get_operand(0)),
            arguments: vec![operation.get_operand(1)],
            spread: false,
        })
    }
}

/// Whether `op` is a lifetime marker, which reads nothing of the
/// allocations it names.
fn is_lifetime_marker(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
        || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
}

/// Whether `op` or an op enclosing it is one `dead` holds.
fn within_dead(ctx: &Context, op: Ptr<Operation>, dead: &HashSet<Ptr<Operation>>) -> bool {
    let mut current = Some(op);
    while let Some(op) = current {
        if dead.contains(&op) {
            return true;
        }
        current = op.deref(ctx).get_parent_op(ctx);
    }
    false
}
