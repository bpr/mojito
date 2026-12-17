//! `stack-reuse`: upstream's `StackReuse` (`StackReuse.cpp`), nested on
//! each `kgen.func` `AUTOMATIC_INLINE_PIPELINE` inlines into.
//!
//! It elides a stack allocation whose every load can read another
//! allocation holding the same value, then promotes an allocation that
//! only ever holds a large array constant to a global constant.
//!
//! `runAnalysis` tracks an allocation whose projection does not escape.
//! The walk visits the users of its address and of each view of it (a
//! `kgen.struct_gep` of a known field, a `pop.array_gep`, a `pop.offset`,
//! or a bitcast, each an alias of the allocation), as the use lists of
//! [`super::pointer_uses`] give them. Every user must be a `pop.load`
//! through it, a `pop.store` through it of a value other than the address,
//! a lifetime marker, or another view. Any other user is an escape, as is
//! an error slot, which a raise hands out. An allocation stored through
//! inside a region op, outside its own region, is variant across each op
//! between.
//!
//! `scanRegion` walks the body in order, tracking each tracked
//! allocation's potential value. It starts uninitialized. A store through
//! the allocation's own address makes it the stored value, or, when that
//! value is a load through another allocation's own address, that
//! allocation's value then, which sees through a copy. A store through a
//! view makes it a fresh opaque value. Entering and leaving each region of
//! a region op, every allocation variant across the op takes a fresh
//! opaque value. At each load through an allocation or a view of it, the
//! allocation of its type holding the same value that most dominates it
//! could serve the load instead, but for one whose
//! `pop.stack_alloc_lifetime_end` dominates the load. An allocation each
//! of whose loads could be served so is elided, unless another elided
//! allocation reads it.
//!
//! `processRegion` and the erasure follow. Each load of an elided
//! allocation reads the allocation it reuses through a clone of its view
//! chain, made just before the load. Then the elided allocation, its views,
//! the stores through them, and its lifetime markers go.
//!
//! `optimizeReadOnlyMemory` ends the pass. A `#pop.array` constant that
//! `mojito_mir::mir::read_only_memory` admits, stored through the own
//! address of a tracked allocation that nothing else stores through, makes
//! that allocation a `pop.global_constant` of the constant, and the store
//! and the allocation's lifetime markers go. As MIR's pass, the global
//! takes the allocation's place and its value's name, and a store through a
//! view counts as a store too, since it would write the read-only global.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;
use std::collections::{HashMap, HashSet};

use mojito_common::timing;
use mojito_mir::mir::Const;
use mojito_mir::mir::read_only_memory::promotable;
use mojito_types::ct::CtValue;

use super::callees::Callees;
use super::pointer_uses::{PointerUse, pointee, pointer_uses};
use super::run_folding;
use super::trivial_types::TrivialTypes;
use crate::export::value_register;
use crate::fold::{FoldAdaptor, defined_by};
use crate::kgen::constant::{ParamConstantOp, export_constant, import_constant};
use crate::pop::atomic::is_atomic_access;
use crate::pop::memory::{
    GlobalConstantOp, LoadOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp,
    StackAllocationOp, StoreOp,
};
use crate::rewriter::{
    PatternRewriter, error_slots, nested_ops, operands, region_blocks, remove_operands,
};

/// The pass's name, upstream's flag spelling.
pub const PASS_NAME: &str = "stack-reuse";

/// `stack-reuse` over one function op of a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct StackReusePass;

impl Pass for StackReusePass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        run_folding(PASS_NAME, op, ctx, analyses, |ctx, types, callees| {
            stack_reuse(ctx, op, types, callees)
        })
    }
}

/// Run upstream's `StackReuse` over `function`; returns whether it changed
/// the body.
fn stack_reuse(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    callees: &Callees,
) -> Result<bool> {
    let constants = |_: &Context, _: Value| None;
    let adaptor = FoldAdaptor::new(types, callees, &constants);
    let mut rewriter = PatternRewriter::new(ctx, function, adaptor);
    let elided = elide_reused(ctx, function, &mut rewriter)?;
    let promoted = optimize_read_only_memory(ctx, function, &rewriter, types)?;
    Ok(elided || promoted)
}

/// The one result of `op`.
fn result(ctx: &Context, op: Ptr<Operation>) -> Value {
    op.deref(ctx).get_result(0)
}

/// The block holding `op`, which a function's body holds at some depth.
fn block_of(ctx: &Context, op: Ptr<Operation>) -> Result<Ptr<BasicBlock>> {
    op.deref(ctx).get_parent_block().map_or_else(
        || pliron::input_err_noloc!("`{PASS_NAME}` walks only the ops of a body"),
        Ok,
    )
}

/// Upstream's elision: each allocation every load of which can read
/// another allocation holding the same value goes; returns whether any
/// did.
fn elide_reused(
    ctx: &mut Context,
    function: Ptr<Operation>,
    rewriter: &mut PatternRewriter<'_>,
) -> Result<bool> {
    let analysis = Analysis::of(ctx, function)?;
    if analysis.order.is_empty() {
        return Ok(false);
    }
    let outcome = Scan::run(ctx, function, &analysis);
    if outcome.elided.is_empty() {
        return Ok(false);
    }
    let dead: HashSet<Value> = analysis
        .aliases
        .iter()
        .filter(|(_, alloc)| outcome.elided.contains(alloc))
        .map(|(&pointer, _)| pointer)
        .collect();
    for &op in &analysis.ops {
        if let Some(&reuse) = outcome.reuses.get(&op) {
            let pointer = op.deref(ctx).get_operand(0);
            let reused = analysis.clone_chain(ctx, rewriter, op, pointer, reuse)?;
            Operation::replace_operand(op, ctx, 0, reused);
        }
    }
    let erased: Vec<Ptr<Operation>> = analysis
        .ops
        .iter()
        .copied()
        .filter(|&op| erases(ctx, op, &dead))
        .collect();
    erase_from_markers(ctx, &analysis.ops, &dead);
    for &op in erased.iter().rev() {
        Operation::erase(op, ctx);
    }
    timing::count("elided_stack_allocations", outcome.elided.len() as u64);
    timing::count("erased_stack_allocation_instructions", erased.len() as u64);
    Ok(true)
}

/// Upstream's `optimizeReadOnlyMemory`: each tracked allocation whose one
/// store, through its own address, stores a large array constant becomes
/// a global constant of it, and the store goes; returns whether any did.
fn optimize_read_only_memory(
    ctx: &mut Context,
    function: Ptr<Operation>,
    rewriter: &PatternRewriter<'_>,
    types: &TrivialTypes,
) -> Result<bool> {
    let analysis = Analysis::of(ctx, function)?;
    let mut stores: HashMap<Value, Vec<(Value, Value)>> = HashMap::new();
    for &op in &analysis.ops {
        if Operation::is_op::<StoreOp>(op, ctx) && !is_atomic_access(ctx, op) {
            let [value, pointer] = operands(ctx, op)[..] else {
                continue;
            };
            if let Some(&alloc) = analysis.aliases.get(&pointer) {
                stores.entry(alloc).or_default().push((value, pointer));
            }
        }
    }
    let promoted: Vec<(Value, Const)> = analysis
        .allocations
        .iter()
        .filter_map(|&alloc| {
            let [(value, pointer)] = stores.get(&alloc)?.as_slice() else {
                return None;
            };
            if *pointer != alloc {
                return None;
            }
            let constant = defined_by::<ParamConstantOp>(ctx, *value)?.constant(ctx)?;
            let k = export_constant(ctx, types.params(), &constant).ok()?;
            let ty = types.export(ctx, value.get_type(ctx)).ok()?;
            (matches!(k, Const::Value(CtValue::PopArray { .. }))
                && promotable(&ty, types.declarations()))
            .then_some((alloc, k))
        })
        .collect();
    if promoted.is_empty() {
        return Ok(false);
    }
    let addresses: HashSet<Value> = promoted.iter().map(|(alloc, _)| *alloc).collect();
    let promoted_stores: Vec<Ptr<Operation>> = analysis
        .ops
        .iter()
        .copied()
        .filter(|&op| {
            Operation::is_op::<StoreOp>(op, ctx)
                && addresses.contains(&op.deref(ctx).get_operand(1))
        })
        .collect();
    erase_from_markers(ctx, &analysis.ops, &addresses);
    for op in promoted_stores {
        Operation::erase(op, ctx);
    }
    for (alloc, k) in &promoted {
        let Some(at) = alloc.defining_op() else {
            return pliron::input_err_noloc!("`{PASS_NAME}` promotes only an op's result");
        };
        let ty = alloc.get_type(ctx);
        let element = pointee(ctx, *alloc).unwrap_or(ty);
        let constant = import_constant(ctx, k, element)?;
        let made = GlobalConstantOp::new(ctx, constant, ty).get_operation();
        made.insert_before(ctx, at);
        rewriter.replace_result(ctx, at, *alloc, made);
        Operation::erase(at, ctx);
    }
    timing::count("promoted_read_only_allocations", promoted.len() as u64);
    Ok(true)
}

/// Remove each of `erased` from the lifetime markers among `ops`, and
/// erase each marker that names nothing then
/// (`mojito_mir::mir::erase_lifetime_markers`).
fn erase_from_markers(ctx: &mut Context, ops: &[Ptr<Operation>], erased: &HashSet<Value>) {
    for &op in ops {
        if !Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
            && !Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
        {
            continue;
        }
        let values = operands(ctx, op);
        let positions: Vec<usize> = values
            .iter()
            .enumerate()
            .filter(|(_, value)| erased.contains(*value))
            .map(|(at, _)| at)
            .collect();
        if positions.is_empty() {
            continue;
        }
        if positions.len() == values.len() {
            Operation::erase(op, ctx);
        } else {
            remove_operands(ctx, op, &positions);
        }
    }
}

/// Whether `op` goes with the elided allocations whose pointers are
/// `dead`: one of them, a view of one, or a store through either.
fn erases(ctx: &Context, op: Ptr<Operation>, dead: &HashSet<Value>) -> bool {
    if Operation::is_op::<StoreOp>(op, ctx) {
        return dead.contains(&op.deref(ctx).get_operand(1));
    }
    let lifetime = Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
        || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx);
    !lifetime && op.deref(ctx).get_num_results() == 1 && dead.contains(&result(ctx, op))
}

/// Where a tracked allocation is: its op's number, in preorder, and the
/// block holding it.
#[derive(Clone, Copy)]
struct Allocation {
    id: usize,
    block: Ptr<BasicBlock>,
}

/// What `runAnalysis` finds.
struct Analysis {
    function: Ptr<Operation>,
    /// Every op of the body, in preorder, each before those its regions
    /// hold, as MIR's pass numbers them.
    ops: Vec<Ptr<Operation>>,
    /// Each tracked allocation, by its address, in preorder.
    allocations: Vec<Value>,
    order: HashMap<Value, Allocation>,
    /// Each pointer into a tracked allocation (its address, or a view of
    /// it): the allocation's address.
    aliases: HashMap<Value, Value>,
    /// The tracked allocations variant across each region op.
    variants: HashMap<Ptr<Operation>, Vec<Value>>,
}

impl Analysis {
    fn of(ctx: &Context, function: Ptr<Operation>) -> Result<Self> {
        let ops = nested_ops(ctx, function);
        let slots = error_slots(ctx, function);
        let mut analysis = Self {
            function,
            ops: Vec::new(),
            allocations: Vec::new(),
            order: HashMap::new(),
            aliases: HashMap::new(),
            variants: HashMap::new(),
        };
        for (id, &op) in ops.iter().enumerate() {
            if !Operation::is_op::<StackAllocationOp>(op, ctx) {
                continue;
            }
            let address = result(ctx, op);
            if value_register(ctx, address).is_ok_and(|reg| slots.contains(&reg)) {
                continue;
            }
            let Some((pointers, stores)) = projection(ctx, address) else {
                continue;
            };
            let block = block_of(ctx, op)?;
            analysis
                .aliases
                .extend(pointers.into_iter().map(|pointer| (pointer, address)));
            let mut crossed: Vec<Ptr<Operation>> = Vec::new();
            for store in stores {
                for op in analysis.crossings(ctx, store, block) {
                    if !crossed.contains(&op) {
                        crossed.push(op);
                    }
                }
            }
            for op in crossed {
                analysis.variants.entry(op).or_default().push(address);
            }
            analysis.allocations.push(address);
            analysis.order.insert(address, Allocation { id, block });
        }
        analysis.ops = ops;
        Ok(analysis)
    }

    /// The op holding the region of `block`, when the function's body does
    /// not hold it directly.
    fn holder(&self, ctx: &Context, block: Ptr<BasicBlock>) -> Option<Ptr<Operation>> {
        block
            .deref(ctx)
            .get_parent_op(ctx)
            .filter(|&op| op != self.function)
    }

    /// The region ops crossed climbing from `from` to `to`, which holds it.
    fn crossings(
        &self,
        ctx: &Context,
        from: Ptr<BasicBlock>,
        to: Ptr<BasicBlock>,
    ) -> Vec<Ptr<Operation>> {
        let mut crossed = Vec::new();
        let mut at = from;
        while at != to
            && let Some(op) = self.holder(ctx, at)
            && let Some(block) = op.deref(ctx).get_parent_block()
        {
            crossed.push(op);
            at = block;
        }
        crossed
    }

    /// Whether `outer` is `inner` or holds it at any depth.
    fn encloses(&self, ctx: &Context, outer: Ptr<BasicBlock>, inner: Ptr<BasicBlock>) -> bool {
        let mut at = Some(inner);
        while let Some(block) = at {
            if block == outer {
                return true;
            }
            at = self
                .holder(ctx, block)
                .and_then(|op| op.deref(ctx).get_parent_block());
        }
        false
    }

    /// Whether the tracked allocation `a` properly dominates the tracked
    /// allocation `b`: `a`'s block holds `b`'s and `a` comes first.
    fn dominates(&self, ctx: &Context, a: Value, b: Value) -> bool {
        let (first, second) = (self.order[&a], self.order[&b]);
        first.id < second.id && self.encloses(ctx, first.block, second.block)
    }

    /// The pointer into `reuse` that `pointer` addresses in its own
    /// allocation, its view chain cloned onto `reuse` just before `load`.
    fn clone_chain(
        &self,
        ctx: &mut Context,
        rewriter: &mut PatternRewriter<'_>,
        load: Ptr<Operation>,
        pointer: Value,
        reuse: Value,
    ) -> Result<Value> {
        let view = match pointer.defining_op() {
            Some(view) if self.aliases.get(&pointer) != Some(&pointer) => view,
            _ => return Ok(reuse),
        };
        let base = view.deref(ctx).get_operand(0);
        let base = self.clone_chain(ctx, rewriter, load, base, reuse)?;
        let mut mapping = IrMapping::new();
        mapping.map_value(view.deref(ctx).get_operand(0), base);
        let made = clone_operation(
            view,
            ctx,
            &mut IRRewriter::<DummyListener>::default(),
            &mut mapping,
        );
        let value = rewriter.define_unspanned(ctx, load, made);
        made.insert_before(ctx, load);
        Ok(value)
    }
}

/// The pointers of the allocation at `address` and the blocks of the
/// stores through them, when its projection does not escape.
fn projection(ctx: &Context, address: Value) -> Option<(Vec<Value>, Vec<Ptr<BasicBlock>>)> {
    let mut pointers = Vec::new();
    let mut stores = Vec::new();
    let mut to_check = vec![address];
    while let Some(pointer) = to_check.pop() {
        pointers.push(pointer);
        for (user, used) in pointer_uses(ctx, pointer) {
            match used {
                PointerUse::Load | PointerUse::Lifetime => {}
                PointerUse::Store { .. } => stores.push(user.deref(ctx).get_parent_block()?),
                PointerUse::StructGep { .. }
                | PointerUse::Bitcast
                | PointerUse::ArrayGep { .. }
                | PointerUse::Offset { .. } => to_check.push(result(ctx, user)),
                _ => return None,
            }
        }
    }
    Some((pointers, stores))
}

/// What the scan finds: the elided allocations, and the allocation each
/// load of one reads instead.
struct Outcome {
    elided: HashSet<Value>,
    reuses: HashMap<Ptr<Operation>, Value>,
}

/// An allocation's potential value.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Potential {
    /// Nothing stored yet: upstream's null `Value()`.
    Uninitialized,
    /// A value stored through its own address.
    Value(Value),
    /// Some value nothing names, comparable with itself.
    Opaque(u32),
}

/// Upstream's `scanRegion`.
struct Scan<'a> {
    analysis: &'a Analysis,
    /// The blocks holding each `pop.stack_alloc_lifetime_end` of a tracked
    /// allocation the scan has passed, by the allocation.
    ended: HashMap<Value, Vec<Ptr<BasicBlock>>>,
    values: HashMap<Value, Potential>,
    holders: HashMap<Potential, Vec<Value>>,
    /// The value each load through an allocation's own address read, by
    /// the load's result.
    loaded: HashMap<Value, Potential>,
    opaque: u32,
    /// Each allocation that may be elided, and the allocations its loads
    /// would read.
    elidable: HashMap<Value, HashSet<Value>>,
    /// Each load of an allocation that may be elided: the allocation, and
    /// the one it would read.
    reuses: HashMap<Ptr<Operation>, (Value, Value)>,
}

impl Scan<'_> {
    fn run(ctx: &Context, function: Ptr<Operation>, analysis: &Analysis) -> Outcome {
        let allocations = &analysis.allocations;
        let mut scan = Scan {
            analysis,
            ended: HashMap::new(),
            values: allocations
                .iter()
                .map(|&alloc| (alloc, Potential::Uninitialized))
                .collect(),
            holders: std::iter::once((Potential::Uninitialized, allocations.clone())).collect(),
            loaded: HashMap::new(),
            opaque: 0,
            elidable: allocations
                .iter()
                .map(|&alloc| (alloc, HashSet::new()))
                .collect(),
            reuses: HashMap::new(),
        };
        for block in region_blocks(ctx, function) {
            scan.block(ctx, block);
        }
        let Scan {
            mut elidable,
            reuses,
            ..
        } = scan;
        // An allocation another reads stays; as each reads the most
        // dominating holder, none read is itself elidable by another.
        let read: HashSet<Value> = elidable.values().flatten().copied().collect();
        elidable.retain(|alloc, _| !read.contains(alloc));
        Outcome {
            reuses: reuses
                .into_iter()
                .filter(|(_, (alloc, _))| elidable.contains_key(alloc))
                .map(|(load, (_, reuse))| (load, reuse))
                .collect(),
            elided: elidable.into_keys().collect(),
        }
    }

    fn block(&mut self, ctx: &Context, block: Ptr<BasicBlock>) {
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        for op in ops {
            let atomic = is_atomic_access(ctx, op);
            if Operation::is_op::<LoadOp>(op, ctx) && !atomic {
                let pointer = op.deref(ctx).get_operand(0);
                self.load(ctx, block, op, pointer);
            } else if Operation::is_op::<StoreOp>(op, ctx) && !atomic {
                if let [value, pointer] = operands(ctx, op)[..] {
                    self.store(value, pointer);
                }
            } else if Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx) {
                for value in operands(ctx, op) {
                    if self.analysis.order.contains_key(&value) {
                        self.ended.entry(value).or_default().push(block);
                    }
                }
            }
            let held = region_blocks(ctx, op);
            if held.is_empty() {
                continue;
            }
            let variant = self.analysis.variants.get(&op).cloned().unwrap_or_default();
            for region in held {
                self.mark_opaque(&variant);
                self.block(ctx, region);
            }
            self.mark_opaque(&variant);
        }
    }

    /// The load `op`, in `block`, through `pointer`.
    fn load(&mut self, ctx: &Context, block: Ptr<BasicBlock>, op: Ptr<Operation>, pointer: Value) {
        let Some(&alloc) = self.analysis.aliases.get(&pointer) else {
            return;
        };
        let value = self.values[&alloc];
        let reuse = self.most_dominating(ctx, alloc, value, block);
        match self.elidable.get_mut(&alloc) {
            Some(read) if reuse != alloc => {
                read.insert(reuse);
                self.reuses.insert(op, (alloc, reuse));
            }
            _ => {
                self.elidable.remove(&alloc);
            }
        }
        if pointer == alloc {
            self.loaded.insert(result(ctx, op), value);
        }
    }

    fn store(&mut self, value: Value, pointer: Value) {
        let Some(&alloc) = self.analysis.aliases.get(&pointer) else {
            return;
        };
        let potential = if pointer == alloc {
            self.loaded
                .get(&value)
                .copied()
                .unwrap_or(Potential::Value(value))
        } else {
            self.next_opaque()
        };
        self.set(alloc, potential);
    }

    /// The allocation holding `value` that most dominates `alloc`, which
    /// holds it, at `alloc`'s type, for a load in `block`: `alloc` itself
    /// when none does. A holder whose lifetime ends at an op dominating
    /// the load is none (`mostDominatingAlloc`): the scan has passed the
    /// end, and its block holds the load's.
    fn most_dominating(
        &self,
        ctx: &Context,
        alloc: Value,
        value: Potential,
        block: Ptr<BasicBlock>,
    ) -> Value {
        let ty = alloc.get_type(ctx);
        let ended = |other: &Value| {
            self.ended.get(other).is_some_and(|blocks| {
                blocks
                    .iter()
                    .any(|&end| self.analysis.encloses(ctx, end, block))
            })
        };
        let mut holders: Vec<Value> = self
            .holders
            .get(&value)
            .into_iter()
            .flatten()
            .copied()
            .filter(|other| other.get_type(ctx) == ty && !ended(other))
            .collect();
        holders.sort_by_key(|other| self.analysis.order[other].id);
        holders.into_iter().fold(alloc, |best, other| {
            if self.analysis.dominates(ctx, other, best) {
                other
            } else {
                best
            }
        })
    }

    /// Upstream's `markVariantPvsOpaque`.
    fn mark_opaque(&mut self, variant: &[Value]) {
        for &alloc in variant {
            let value = self.next_opaque();
            self.set(alloc, value);
        }
    }

    const fn next_opaque(&mut self) -> Potential {
        self.opaque += 1;
        Potential::Opaque(self.opaque)
    }

    fn set(&mut self, alloc: Value, value: Potential) {
        if let Some(old) = self.values.insert(alloc, value)
            && let Some(holders) = self.holders.get_mut(&old)
        {
            holders.retain(|held| *held != alloc);
        }
        let holders = self.holders.entry(value).or_default();
        if !holders.contains(&alloc) {
            holders.push(alloc);
        }
    }
}
