//! `stack-reuse`: upstream's `StackReuse.cpp`, which elides a stack
//! allocation whose every load can read another allocation holding the
//! same value, then promotes an allocation that only ever holds a large
//! array constant to a global constant. It runs after `lower-lit`, whose
//! allocations are `pop.stack_allocation`s.
//!
//! `runAnalysis` tracks an allocation whose projection does not escape.
//! The walk visits the users of its address and of each view of it (a
//! `kgen.struct.gep`, `pop.array.gep`, `pop.offset`, or
//! `pop.pointer.bitcast`, each an alias of the allocation). Every user must
//! be a `pop.load` through it, a `pop.store` through it of a value other
//! than the address, a lifetime marker, or another view. Any other user is an escape, an error
//! slot's address and a call's operand included. An allocation stored
//! through inside a region op, outside its own region, is variant across
//! each op between.
//!
//! `scanRegion` walks the body in order, tracking each tracked
//! allocation's potential value. It starts uninitialized. A store through
//! the allocation's own address makes it the stored register. When that
//! register is a load through another allocation's own address, it is that
//! allocation's value then instead, which sees through a copy. A store
//! through a view makes it a fresh opaque value. Entering and leaving each
//! region of a region op, every allocation variant across the op takes a
//! fresh opaque value. At each load through an allocation or a view of it,
//! the allocation holding the same value that most dominates it could
//! serve the load instead, but for one whose
//! `pop.stack_alloc.lifetime.end` dominates the load. An allocation each of whose loads could be
//! served so is elided, unless another elided allocation reads it.
//!
//! `processRegion` and the erasure follow. Each load of an elided
//! allocation reads the allocation it reuses through a copy of its view
//! chain, cloned just before the load. Then the elided allocation, its
//! views, the stores through them, and its lifetime markers go.
//!
//! `optimizeReadOnlyMemory` ends the pass. A `#pop.array` constant of at
//! least [`PROMOTE_TO_GLOBAL_THRESHOLD`] bytes, whose elements are
//! scalars or structs of them, stored through the own address of a
//! tracked allocation that nothing else stores through, makes that
//! allocation a `pop.global_constant` of the constant, and the store and
//! the allocation's lifetime markers go.
//! Upstream builds the global after the constant and points the
//! allocation's users at it; MIR keeps the allocation's register, defined
//! by the global in the allocation's place, as the constant is closed.
//! Upstream counts only stores through the allocation's own address; a
//! store through a view counts here too, since it would write the
//! read-only global.
//!
//! Two allocations serve each other's loads only at one element type, as a
//! load's result is its pointer's element. MIR is not SSA: a stored
//! register is a potential value, and a loaded one is seen through, only
//! when it has one definition. A view whose result or index register has
//! more is an escape, and a constant is promoted only when its register
//! has one definition.

use super::pre_elaboration::BodyPass;
use crate::analysis::canonicalize::definition_counts;
use crate::analysis::pointer_uses::{Census, PointerUse};
use mojito_mir::mir::verify::instruction_result_regs;
use mojito_mir::mir::{
    Const, MirBlock, MirDeclarations, MirFunction, MirInstr, OpBuilder, Reg,
    erase_lifetime_markers, instruction_regions, instruction_regions_mut,
};
use mojito_types::ct::CtValue;
use mojito_types::mlir::PopOp;
use mojito_types::types::{ArraySize, Ty, TyKind};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The pass, under upstream's flag spelling.
pub const STACK_REUSE: BodyPass = BodyPass {
    name: "stack-reuse",
    run: stack_reuse,
};

/// The size in bytes from which a read-only array constant's allocation
/// becomes a global constant: upstream's
/// `kgen-stack-reuse-promote-to-global-threshold`, at its default.
pub const PROMOTE_TO_GLOBAL_THRESHOLD: u64 = 1024;

/// Run upstream's `StackReuse` over `function`; returns whether it
/// changed the body.
///
/// Each allocation every load of which can read another allocation
/// holding the same value is elided, then each allocation that only ever
/// holds a large array constant becomes a global constant.
pub fn stack_reuse(
    _name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) -> bool {
    let elided = elide_reused(function);
    let promoted = optimize_read_only_memory(function, declarations);
    elided || promoted
}

/// Upstream's elision: each allocation every load of which can read
/// another allocation holding the same value goes; returns whether any
/// did.
fn elide_reused(function: &mut MirFunction) -> bool {
    let analysis = Analysis::of(function);
    if analysis.allocations.is_empty() {
        return false;
    }
    let outcome = Scan::run(&function.body, &analysis);
    if outcome.elided.is_empty() {
        return false;
    }
    let dead: HashSet<u32> = analysis
        .aliases
        .iter()
        .filter(|(_, alloc)| outcome.elided.contains(alloc))
        .map(|(&reg, _)| reg)
        .collect();
    let mut rewrite = Rewrite {
        analysis: &analysis,
        outcome: &outcome,
        dead: &dead,
        reg_types: &function.reg_types,
        next: 0,
        n_regs: function.n_regs,
        fresh: Vec::new(),
        erased_results: HashSet::new(),
        erased: 0,
    };
    let mut body = std::mem::take(&mut function.body);
    rewrite.block(&mut body);
    erase_lifetime_markers(&mut body, &|value| dead.contains(&value.0));
    let Rewrite {
        n_regs,
        fresh,
        erased_results,
        erased,
        ..
    } = rewrite;
    function.body = body;
    function.n_regs = n_regs;
    function.reg_types.extend(fresh);
    function
        .reg_types
        .retain(|reg, _| !erased_results.contains(reg));
    function
        .spans
        .0
        .retain(|reg, _| !erased_results.contains(reg));
    mojito_common::timing::count("elided_stack_allocations", outcome.elided.len() as u64);
    mojito_common::timing::count("erased_stack_allocation_instructions", erased as u64);
    true
}

/// Upstream's `optimizeReadOnlyMemory`: each tracked allocation whose one
/// store, through its own address, stores a large array constant becomes
/// a global constant of it, and the store goes; returns whether any did.
fn optimize_read_only_memory(function: &mut MirFunction, declarations: &MirDeclarations) -> bool {
    let analysis = Analysis::of(function);
    if analysis.allocations.is_empty() {
        return false;
    }
    let mut census = ReadOnly::default();
    census.walk(&function.body, &analysis);
    let promoted: HashMap<u32, Const> = census
        .stores
        .into_iter()
        .filter_map(|(alloc, stores)| {
            let [(value, pointer)] = stores.as_slice() else {
                return None;
            };
            if pointer.0 != alloc || !analysis.defined_once(*value) {
                return None;
            }
            let constant = census.constants.get(&value.0)?;
            promotable(function.reg_types.get(&value.0)?, declarations)
                .then(|| (alloc, constant.clone()))
        })
        .collect();
    if promoted.is_empty() {
        return false;
    }
    promote(&mut function.body, &promoted);
    mojito_common::timing::count("promoted_read_only_allocations", promoted.len() as u64);
    true
}

/// Where a tracked allocation is: its op's number, in preorder, and its
/// region's.
#[derive(Clone, Copy)]
struct Allocation {
    id: usize,
    region: usize,
}

/// What `runAnalysis` finds.
///
/// Instructions are numbered in preorder, each before the regions it
/// holds, and regions in preorder from the function's body, 0, as
/// [`Census`] numbers them.
struct Analysis {
    /// Each tracked allocation, by its address register.
    allocations: BTreeMap<u32, Allocation>,
    /// Each pointer into a tracked allocation (its address, or a view of
    /// it), by register: the allocation's address register.
    aliases: HashMap<u32, u32>,
    /// Each view's defining instruction, and the pointer it views, by the
    /// view's register.
    views: HashMap<u32, (Reg, MirInstr)>,
    /// The tracked allocations variant across each region op, by its
    /// number.
    variants: HashMap<usize, Vec<u32>>,
    /// Each region's holder: the region holding its op, and the op's
    /// number.
    regions: Vec<Option<(usize, usize)>>,
    /// Each pointer register's type.
    pointer_types: HashMap<u32, Ty>,
    /// How many times the function defines each register.
    definitions: Vec<u32>,
}

impl Analysis {
    fn of(function: &mut MirFunction) -> Self {
        let census = Census::of(function);
        let definitions =
            definition_counts(&mut function.body, function.n_regs, &function.entry_regs);
        let mut layout = Layout::default();
        layout.region(&function.body, None);
        let Layout {
            regions,
            allocations: candidates,
            views,
            ..
        } = layout;
        let once = |reg: Reg| definitions.get(reg.0 as usize) == Some(&1);
        let mut allocations = BTreeMap::new();
        let mut aliases = HashMap::new();
        let mut variants: HashMap<usize, Vec<u32>> = HashMap::new();
        for (address, allocation) in candidates {
            let Some((projection, stores)) = projection(&census, Reg(address), &once) else {
                continue;
            };
            aliases.extend(projection.into_iter().map(|reg| (reg, address)));
            let crossed: BTreeSet<usize> = stores
                .into_iter()
                .flat_map(|region| crossings(&regions, region, allocation.region))
                .collect();
            for op in crossed {
                variants.entry(op).or_default().push(address);
            }
            allocations.insert(address, allocation);
        }
        let pointer_types = aliases
            .keys()
            .filter_map(|reg| Some((*reg, function.reg_types.get(reg)?.clone())))
            .collect();
        Self {
            allocations,
            aliases,
            views,
            variants,
            regions,
            pointer_types,
            definitions,
        }
    }

    /// Whether the tracked allocation `a` properly dominates the tracked
    /// allocation `b`: `a`'s region holds `b`'s and `a` comes first.
    fn dominates(&self, a: u32, b: u32) -> bool {
        let (first, second) = (self.allocations[&a], self.allocations[&b]);
        first.id < second.id && self.encloses(first.region, second.region)
    }

    /// Whether the region `outer` is `inner` or holds it at any depth.
    fn encloses(&self, outer: usize, inner: usize) -> bool {
        let mut region = Some(inner);
        while let Some(at) = region {
            if at == outer {
                return true;
            }
            region = self.regions[at].map(|(holder, _)| holder);
        }
        false
    }

    /// Whether the register `reg` has one definition.
    fn defined_once(&self, reg: Reg) -> bool {
        self.definitions.get(reg.0 as usize) == Some(&1)
    }
}

/// The pointers of the allocation at `address` and the regions of the
/// stores through them, when its projection does not escape.
fn projection(
    census: &Census,
    address: Reg,
    once: &dyn Fn(Reg) -> bool,
) -> Option<(Vec<u32>, Vec<usize>)> {
    let mut pointers = Vec::new();
    let mut stores = Vec::new();
    let mut to_check = vec![address];
    while let Some(pointer) = to_check.pop() {
        pointers.push(pointer.0);
        for (region, used) in census.uses_of(pointer) {
            match used {
                PointerUse::Load { .. } | PointerUse::Lifetime => {}
                PointerUse::Store { .. } => stores.push(*region),
                PointerUse::StructGep { dest, .. } | PointerUse::Bitcast { dest }
                    if once(*dest) =>
                {
                    to_check.push(*dest);
                }
                PointerUse::ArrayGep { dest, index }
                | PointerUse::Offset { dest, delta: index }
                    if once(*dest) && once(*index) =>
                {
                    to_check.push(*dest);
                }
                _ => return None,
            }
        }
    }
    Some((pointers, stores))
}

/// The region ops crossed climbing from the region `from` to its enclosing
/// region `to`, by number.
fn crossings(regions: &[Option<(usize, usize)>], from: usize, to: usize) -> Vec<usize> {
    let mut crossed = Vec::new();
    let mut at = from;
    while at != to
        && let Some((holder, op)) = regions[at]
    {
        crossed.push(op);
        at = holder;
    }
    crossed
}

/// The walk numbering a body's instructions and regions, and finding its
/// allocations and views.
#[derive(Default)]
struct Layout {
    next: usize,
    regions: Vec<Option<(usize, usize)>>,
    allocations: Vec<(u32, Allocation)>,
    views: HashMap<u32, (Reg, MirInstr)>,
}

impl Layout {
    fn region(&mut self, block: &MirBlock, parent: Option<(usize, usize)>) {
        let region = self.regions.len();
        self.regions.push(parent);
        for instruction in &block.instrs {
            let id = self.next;
            self.next += 1;
            if let MirInstr::StackAllocation { dest, .. } = &**instruction {
                self.allocations.push((dest.0, Allocation { id, region }));
            } else if let Some((dest, base)) = view(instruction) {
                self.views.insert(dest.0, (base, instruction.instr.clone()));
            }
            for held in instruction_regions(instruction) {
                self.region(held, Some((region, id)));
            }
        }
    }
}

/// The result and the viewed pointer of `instruction`, when it is a view.
fn view(instruction: &MirInstr) -> Option<(Reg, Reg)> {
    match instruction {
        MirInstr::StructGep {
            dest, container, ..
        } => Some((*dest, *container)),
        MirInstr::ArrayGep { dest, array, .. } => Some((*dest, *array)),
        MirInstr::PointerBitcast { dest, value } | MirInstr::PointerConvert { dest, value } => {
            Some((*dest, *value))
        }
        MirInstr::Pop {
            dest,
            op: PopOp::Offset,
            operands,
            ..
        } => operands.first().map(|base| (*dest, *base)),
        _ => None,
    }
}

/// `instruction`, a view, with its result `dest` and its viewed pointer
/// `base`.
fn rebased(mut instruction: MirInstr, dest: Reg, base: Reg) -> MirInstr {
    match &mut instruction {
        MirInstr::StructGep {
            dest: at,
            container: from,
            ..
        }
        | MirInstr::ArrayGep {
            dest: at,
            array: from,
            ..
        }
        | MirInstr::PointerBitcast {
            dest: at,
            value: from,
        }
        | MirInstr::PointerConvert {
            dest: at,
            value: from,
        } => {
            *at = dest;
            *from = base;
        }
        MirInstr::Pop {
            dest: at, operands, ..
        } => {
            *at = dest;
            if let Some(from) = operands.first_mut() {
                *from = base;
            }
        }
        _ => {}
    }
    instruction
}

/// What the scan finds: the elided allocations, and the allocation each
/// load of one reads instead, by the load's number.
struct Outcome {
    elided: BTreeSet<u32>,
    reuses: HashMap<usize, u32>,
}

/// An allocation's potential value.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Potential {
    /// Nothing stored yet: upstream's null `Value()`.
    Uninitialized,
    /// A register stored through its own address.
    Reg(u32),
    /// Some value no register names, comparable with itself.
    Opaque(u32),
}

/// Upstream's `scanRegion`.
struct Scan<'a> {
    analysis: &'a Analysis,
    next: usize,
    /// The number the next region the scan enters takes, in preorder as
    /// [`Layout`] numbers them.
    next_region: usize,
    /// The regions holding each `pop.stack_alloc.lifetime.end` of a
    /// tracked allocation the scan has passed, by the allocation.
    ended: HashMap<u32, Vec<usize>>,
    values: HashMap<u32, Potential>,
    holders: HashMap<Potential, BTreeSet<u32>>,
    /// The value each load through an allocation's own address read, by
    /// the load's register.
    loaded: HashMap<u32, Potential>,
    opaque: u32,
    /// Each allocation that may be elided, and the allocations its loads
    /// would read.
    elidable: BTreeMap<u32, BTreeSet<u32>>,
    /// Each load of an allocation that may be elided, by number: the
    /// allocation, and the one it would read.
    reuses: HashMap<usize, (u32, u32)>,
}

impl Scan<'_> {
    fn run(block: &MirBlock, analysis: &Analysis) -> Outcome {
        let allocations = analysis.allocations.keys().copied();
        let mut scan = Scan {
            analysis,
            next: 0,
            next_region: 0,
            ended: HashMap::new(),
            values: allocations
                .clone()
                .map(|alloc| (alloc, Potential::Uninitialized))
                .collect(),
            holders: HashMap::from([(Potential::Uninitialized, allocations.clone().collect())]),
            loaded: HashMap::new(),
            opaque: 0,
            elidable: allocations.map(|alloc| (alloc, BTreeSet::new())).collect(),
            reuses: HashMap::new(),
        };
        scan.region(block);
        let Scan {
            mut elidable,
            reuses,
            ..
        } = scan;
        // An allocation another reads stays; as each reads the most
        // dominating holder, none read is itself elidable by another.
        let read: BTreeSet<u32> = elidable.values().flatten().copied().collect();
        elidable.retain(|alloc, _| !read.contains(alloc));
        Outcome {
            reuses: reuses
                .into_iter()
                .filter(|(_, (alloc, _))| elidable.contains_key(alloc))
                .map(|(id, (_, reuse))| (id, reuse))
                .collect(),
            elided: elidable.into_keys().collect(),
        }
    }

    fn region(&mut self, block: &MirBlock) {
        let region = self.next_region;
        self.next_region += 1;
        for instruction in &block.instrs {
            let id = self.next;
            self.next += 1;
            match &**instruction {
                MirInstr::PopLoad { dest, pointer } => self.load((id, region), *dest, *pointer),
                MirInstr::PopStore { value, pointer } => self.store(*value, *pointer),
                MirInstr::StackAllocLifetimeEnd { values } => {
                    for value in values {
                        if self.analysis.allocations.contains_key(&value.0) {
                            self.ended.entry(value.0).or_default().push(region);
                        }
                    }
                }
                _ => {}
            }
            let held = instruction_regions(instruction);
            if held.is_empty() {
                continue;
            }
            let variant = self.analysis.variants.get(&id).cloned().unwrap_or_default();
            for region in held {
                self.mark_opaque(&variant);
                self.region(region);
            }
            self.mark_opaque(&variant);
        }
    }

    /// A load, the `id`th op, in `region`, into `dest` through `pointer`.
    fn load(&mut self, (id, region): (usize, usize), dest: Reg, pointer: Reg) {
        let Some(&alloc) = self.analysis.aliases.get(&pointer.0) else {
            return;
        };
        let value = self.values[&alloc];
        let reuse = self.most_dominating(alloc, value, region);
        match self.elidable.get_mut(&alloc) {
            Some(read) if reuse != alloc => {
                read.insert(reuse);
                self.reuses.insert(id, (alloc, reuse));
            }
            _ => {
                self.elidable.remove(&alloc);
            }
        }
        if pointer.0 == alloc && self.analysis.defined_once(dest) {
            self.loaded.insert(dest.0, value);
        }
    }

    fn store(&mut self, value: Reg, pointer: Reg) {
        let Some(&alloc) = self.analysis.aliases.get(&pointer.0) else {
            return;
        };
        let potential = if pointer.0 != alloc || !self.analysis.defined_once(value) {
            self.next_opaque()
        } else {
            self.loaded
                .get(&value.0)
                .copied()
                .unwrap_or(Potential::Reg(value.0))
        };
        self.set(alloc, potential);
    }

    /// The allocation holding `value` that most dominates `alloc`, which
    /// holds it, at `alloc`'s type, for a load in `region`: `alloc` itself
    /// when none does. A holder whose lifetime ends at an op dominating
    /// the load is none (`mostDominatingAlloc`): the scan has passed the
    /// end, and its region holds the load's.
    fn most_dominating(&self, alloc: u32, value: Potential, region: usize) -> u32 {
        let ty = self.analysis.pointer_types.get(&alloc);
        let ended = |other: &u32| {
            self.ended.get(other).is_some_and(|regions| {
                regions
                    .iter()
                    .any(|&end| self.analysis.encloses(end, region))
            })
        };
        let mut holders: Vec<u32> = self
            .holders
            .get(&value)
            .into_iter()
            .flatten()
            .copied()
            .filter(|other| self.analysis.pointer_types.get(other) == ty && !ended(other))
            .collect();
        holders.sort_by_key(|other| self.analysis.allocations[other].id);
        holders.into_iter().fold(alloc, |best, other| {
            if self.analysis.dominates(other, best) {
                other
            } else {
                best
            }
        })
    }

    /// Upstream's `markVariantPvsOpaque`.
    fn mark_opaque(&mut self, variant: &[u32]) {
        for &alloc in variant {
            let value = self.next_opaque();
            self.set(alloc, value);
        }
    }

    const fn next_opaque(&mut self) -> Potential {
        self.opaque += 1;
        Potential::Opaque(self.opaque)
    }

    fn set(&mut self, alloc: u32, value: Potential) {
        if let Some(old) = self.values.insert(alloc, value)
            && let Some(holders) = self.holders.get_mut(&old)
        {
            holders.remove(&alloc);
        }
        self.holders.entry(value).or_default().insert(alloc);
    }
}

/// Upstream's `processRegion` and its erasure of the elided allocations.
struct Rewrite<'a> {
    analysis: &'a Analysis,
    outcome: &'a Outcome,
    /// Every pointer into an elided allocation.
    dead: &'a HashSet<u32>,
    reg_types: &'a HashMap<u32, Ty>,
    next: usize,
    n_regs: u32,
    fresh: Vec<(u32, Ty)>,
    erased_results: HashSet<u32>,
    erased: usize,
}

impl Rewrite<'_> {
    fn block(&mut self, block: &mut MirBlock) {
        let mut out = OpBuilder::with_capacity(block.instrs.len());
        for mut instruction in std::mem::take(&mut block.instrs) {
            out.at(&instruction);
            let id = self.next;
            self.next += 1;
            if self.erases(&instruction) {
                let mut results = Vec::new();
                instruction_result_regs(&instruction, &mut results);
                self.erased_results.extend(results.iter().map(|reg| reg.0));
                self.erased += 1;
                continue;
            }
            if let Some(&reuse) = self.outcome.reuses.get(&id)
                && let MirInstr::PopLoad { pointer, .. } = &mut *instruction
            {
                *pointer = self.clone_chain(*pointer, reuse, &mut out);
            }
            for region in instruction_regions_mut(&mut instruction) {
                self.block(region);
            }
            out.push_op(instruction);
        }
        block.instrs = out.finish();
    }

    /// Whether `instruction` goes: an elided allocation, a view of one, or
    /// a store through either.
    fn erases(&self, instruction: &MirInstr) -> bool {
        let pointer = match instruction {
            MirInstr::StackAllocation { dest, .. } => *dest,
            MirInstr::PopStore { pointer, .. } => *pointer,
            other => match view(other) {
                Some((dest, _)) => dest,
                None => return false,
            },
        };
        self.dead.contains(&pointer.0)
    }

    /// The pointer into `reuse` that `pointer` addresses in its own
    /// allocation, its view chain cloned onto `reuse` at the end of `out`.
    fn clone_chain(&mut self, pointer: Reg, reuse: u32, out: &mut OpBuilder) -> Reg {
        let Some((base, instruction)) = self.analysis.views.get(&pointer.0).cloned() else {
            return Reg(reuse);
        };
        let base = self.clone_chain(base, reuse, out);
        let dest = Reg(self.n_regs);
        self.n_regs += 1;
        if let Some(ty) = self.reg_types.get(&pointer.0) {
            self.fresh.push((dest.0, ty.clone()));
        }
        out.push(rebased(instruction, dest, base));
        dest
    }
}

/// What `optimizeReadOnlyMemory` walks for: each array constant, by its
/// register, and each tracked allocation's stores, as the stored register
/// and the pointer stored through.
#[derive(Default)]
struct ReadOnly {
    constants: HashMap<u32, Const>,
    stores: BTreeMap<u32, Vec<(Reg, Reg)>>,
}

impl ReadOnly {
    fn walk(&mut self, block: &MirBlock, analysis: &Analysis) {
        for instruction in &block.instrs {
            match &**instruction {
                MirInstr::Const {
                    dest,
                    k: k @ Const::Value(CtValue::PopArray { .. }),
                } => {
                    self.constants.insert(dest.0, k.clone());
                }
                MirInstr::PopStore { value, pointer } => {
                    if let Some(&alloc) = analysis.aliases.get(&pointer.0) {
                        self.stores
                            .entry(alloc)
                            .or_default()
                            .push((*value, *pointer));
                    }
                }
                _ => {}
            }
            for region in instruction_regions(instruction) {
                self.walk(region, analysis);
            }
        }
    }
}

/// Whether an array constant of `ty` is promoted: a `!pop.array` of at
/// least [`PROMOTE_TO_GLOBAL_THRESHOLD`] bytes whose element type
/// upstream's `isSupportedType` admits.
fn promotable(ty: &Ty, declarations: &MirDeclarations) -> bool {
    let TyKind::PopArray {
        size: ArraySize::Known(count),
        element,
    } = ty.kind()
    else {
        return false;
    };
    supported_layout(element, declarations).is_some_and(|(size, align)| {
        size.next_multiple_of(align).saturating_mul(*count) >= PROMOTE_TO_GLOBAL_THRESHOLD
    })
}

/// The size and alignment of `ty` when upstream's `isSupportedType`
/// admits it into a `pop.global_constant`: a scalar (an integer, a float,
/// or a one-lane vector), or a struct of such types.
fn supported_layout(ty: &Ty, declarations: &MirDeclarations) -> Option<(u64, u64)> {
    let lane = |bits: u32| {
        let bytes = u64::from(bits.div_ceil(8)).next_power_of_two();
        (bytes, bytes)
    };
    match ty.kind() {
        TyKind::Index => Some((8, 8)),
        TyKind::I1 | TyKind::Ui8 => Some((1, 1)),
        TyKind::KgenSimd { dtype, width } => match (dtype.known(), width.known()) {
            (Some(dtype), Some(1)) => Some(lane(dtype.bit_width())),
            _ => None,
        },
        TyKind::Struct(..) => {
            let (mut size, mut align) = (0_u64, 1_u64);
            for field in declarations.struct_gep_fields(ty)? {
                let (field_size, field_align) = supported_layout(&field, declarations)?;
                size = size.next_multiple_of(field_align) + field_size;
                align = align.max(field_align);
            }
            Some((size.next_multiple_of(align), align))
        }
        _ => None,
    }
}

/// Make each allocation of `block` that `promoted` names the global
/// constant it holds, and erase the stores through them and their
/// lifetime markers.
fn promote(block: &mut MirBlock, promoted: &HashMap<u32, Const>) {
    erase_lifetime_markers(block, &|value| promoted.contains_key(&value.0));
    block.instrs.retain_mut(|instruction| {
        match &mut **instruction {
            MirInstr::StackAllocation { dest, .. } => {
                if let Some(value) = promoted.get(&dest.0) {
                    **instruction = MirInstr::GlobalConstant {
                        dest: *dest,
                        value: value.clone(),
                    };
                }
            }
            MirInstr::PopStore { pointer, .. } if promoted.contains_key(&pointer.0) => {
                return false;
            }
            _ => {}
        }
        for region in instruction_regions_mut(instruction) {
            promote(region, promoted);
        }
        true
    });
}
