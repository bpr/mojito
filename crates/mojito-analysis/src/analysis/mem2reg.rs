//! `mem-2-reg`: upstream's `Mem2Reg` (`Mem2Reg.cpp`), which promotes a
//! stack allocation to SSA values when every user is a load or a store,
//! and `lower-arg-conventions`, upstream's `LowerArgConventions`. Both run
//! after `lower-lit`, whose allocations are `pop.stack_allocation`s.
//!
//!
//! An allocation is promoted when every user is a `pop.load` through it,
//! a `pop.store` through it of a value other than its address, or a
//! lifetime marker, which loses the promoted allocation, a marker left
//! naming none staying for `canonicalize` as upstream's does
//! (`canPromote`), each of the allocation's type, origins aside, and each
//! stored value defined once, an entry register included, as a lowered
//! body's registers are. Upstream asks nothing of the type, and neither does
//! this pass, as a load never runs a copy constructor.
//!
//! The walk is [`Promoter`], upstream's `processRegion`:
//! the allocation is a declaration, after which it holds nothing; a store
//! binds its current value; and a load's every use reads that value
//! instead (`replaceAllUsesWith`), or an `uninitmem` constant where it
//! holds nothing (`currValueOrUndef`). A store inside a region op makes
//! the allocation variant across each op between the store and the
//! allocation's own region, whose value the op's region arguments, init
//! operands, and results carry. Every region op is a control-flow node, so
//! no user crosses an opaque region (`userCrossesFunctionCFG`).

use super::canonicalize::definition_counts;
use super::pointer_uses::{Census, PointerUse, pointee, typed};
use super::pre_elaboration::BodyPass;
use mojito_mir::mir::verify::instruction_result_regs;
use mojito_mir::mir::{
    Const, MirBlock, MirCase, MirDeclarations, MirElif, MirFunction, MirInstr, MirTerm, OpBuilder,
    Reg, RegionFrame, instruction_regions, instruction_regions_mut,
    load_register_passable_operands, loop_continues_mut, match_nexts_mut, rebind_entry_registers,
    region_exit, remove_lifetime_operands, replace_register_reads, resolve_replacements,
    store_owned_in_memory_operands, try_raises_mut,
};
use mojito_types::types::{Ty, ref_pack_pointers};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

/// The pass, under upstream's flag spelling.
pub const MEM_2_REG: BodyPass = BodyPass {
    name: "mem-2-reg",
    run: mem_2_reg,
};

/// Upstream's `LowerArgConventions`, under its flag spelling.
///
/// The post-elaboration pipeline runs it before [`MEM_2_REG`]. It is
/// mandatory lowering, so the driver's pipeline with the pre- and
/// post-elaboration pipelines off runs it too.
pub const LOWER_ARG_CONVENTIONS: BodyPass = BodyPass {
    name: "lower-arg-conventions",
    run: lower_arg_conventions,
};

/// Promote each allocation of `function` that upstream's `Mem2Reg` would
/// promote to registers, and remove it; returns whether any was.
///
/// The bodies spliced into `function` since its last run are cleaned from
/// here on, so its [`MirFunction::fresh_splices`] goes, which changes it
/// too.
pub fn mem_2_reg(_name: &str, function: &mut MirFunction, _declarations: &MirDeclarations) -> bool {
    let cleaned = !function.fresh_splices.is_empty();
    function.fresh_splices.clear();
    let census = Census::of(function);
    let definitions = definition_counts(&mut function.body, function.n_regs, &function.entry_regs);
    let mut regions = Vec::new();
    collect_regions(&function.body, None, &mut regions, &mut 0);
    let mut promoted = BTreeSet::new();
    let mut types = HashMap::new();
    let mut variants: HashMap<usize, Vec<u32>> = HashMap::new();
    for &(allocation, home) in &census.allocations {
        let Some(element) = pointee(function, allocation) else {
            continue;
        };
        let uses = census.uses_of(allocation);
        let promotable = uses.iter().all(|(_, used)| match used {
            PointerUse::Load { dest } => typed(function, *dest, &element),
            PointerUse::Store { value } => {
                typed(function, *value, &element) && definitions.get(value.0 as usize) == Some(&1)
            }
            PointerUse::Lifetime => true,
            _ => false,
        });
        if !promotable {
            continue;
        }
        let mut crossed = BTreeSet::new();
        for &(region, ref used) in uses {
            if !matches!(used, PointerUse::Store { .. }) {
                continue;
            }
            let mut at = region;
            while at != home {
                let Some((holder, op)) = regions[at] else {
                    break;
                };
                crossed.insert(op);
                at = holder;
            }
        }
        for op in crossed {
            variants.entry(op).or_default().push(allocation.0);
        }
        promoted.insert(allocation.0);
        types.insert(allocation.0, element);
    }
    if promoted.is_empty() {
        return cleaned;
    }
    let mention = |instruction: &MirInstr| match instruction {
        MirInstr::StackAllocation { dest, .. } => Some((dest.0, Mention::Declare)),
        MirInstr::PopLoad { dest, pointer } => Some((pointer.0, Mention::Read { dest: *dest })),
        MirInstr::PopStore { value, pointer } => Some((pointer.0, Mention::Store(*value))),
        _ => None,
    };
    let mut blocks = std::mem::take(&mut function.body);
    let mut promoter = Promoter {
        var_tys: &types,
        reg_types: &function.reg_types,
        slots: &promoted,
        mention: &mention,
        replaced: HashMap::new(),
        variants,
        scopes: Vec::new(),
        frames: Vec::new(),
        next_op: 0,
        n_regs: function.n_regs,
        fresh: Vec::new(),
        erased_results: HashSet::new(),
        erased: 0,
    };
    promoter.walk_region(&mut blocks, None, &Rc::from([]), &[]);
    let Promoter {
        replaced,
        n_regs,
        fresh,
        erased_results,
        erased,
        ..
    } = promoter;
    replace_register_reads(&mut blocks, &resolve_replacements(&replaced));
    remove_lifetime_operands(&mut blocks, &|value| promoted.contains(&value.0));
    function.body = blocks;
    function.n_regs = n_regs;
    function.reg_types.extend(fresh);
    function
        .reg_types
        .retain(|reg, _| !erased_results.contains(reg));
    function
        .spans
        .0
        .retain(|reg, _| !erased_results.contains(reg));
    mojito_common::timing::count("promoted_allocations", promoted.len() as u64);
    mojito_common::timing::count("erased_allocation_instructions", erased as u64);
    true
}

/// Upstream's `LowerArgConventions` over `function`, named `name`;
/// returns whether it rebound an entry register or moved any operand.
///
/// It runs the callee half, then the caller half, as upstream's
/// `LowerArgConventionsPass` runs `lowerFuncOp` before it walks the calls.
///
/// The callee half rebinds each entry register a body lowered before the
/// elaborator instantiated it binds as its generator did, not as the
/// instance does ([`rebind_entry_registers`]): a value the instance passes
/// where the generator took an address is stored into an allocation of its
/// own at the entry, which `sroa` and `mem-2-reg` take from there, and an
/// address it passes where the generator took the value is loaded from.
///
/// In the caller half, each call operand passing a reference where the instance's callee takes
/// the parameter by value — a `read x: T` at `T = Int` — is loaded through
/// with a `pop.load` ([`load_register_passable_operands`]), and each owned
/// operand of a register-passable type over `mem-to-reg-size-limit` is
/// stored into a temporary whose address it passes
/// ([`store_owned_in_memory_operands`]).
pub fn lower_arg_conventions(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) -> bool {
    let rebound = rebind_entry_registers(name, function, declarations);
    let loaded = load_register_passable_operands(function, declarations);
    store_owned_in_memory_operands(function, declarations) || loaded || rebound
}

/// A location the walk promotes: an allocation, by its register's number.
type Location = u32;

/// One mention of a promoted allocation.
#[derive(Clone, Copy)]
enum Mention {
    /// A store of the register.
    Store(Reg),
    /// A load into the register.
    Read { dest: Reg },
    /// The allocation itself: it holds nothing after it.
    Declare,
}

/// The parent of every region of `block` in preorder, `block` first: the
/// region holding the op that holds it, and that op's preorder number.
/// `ops` counts the region ops numbered so far, in preorder.
fn collect_regions(
    block: &MirBlock,
    parent: Option<(usize, usize)>,
    regions: &mut Vec<Option<(usize, usize)>>,
    ops: &mut usize,
) {
    let list = regions.len();
    regions.push(parent);
    for instruction in &block.instrs {
        let held = instruction_regions(instruction);
        if held.is_empty() {
            continue;
        }
        let op = *ops;
        *ops += 1;
        for region in held {
            collect_regions(region, Some((list, op)), regions, ops);
        }
    }
}

/// One region the [`Promoter`] is walking: the frame a terminator leaving
/// it by name resolves to, and its op's variant slots.
struct Frame {
    kind: Option<RegionFrame>,
    variant: Rc<[Location]>,
}

/// Upstream's `processRegion` over a structured body: one scoped walk that
/// replaces each promoted location's stores, reads, and lifetime markers by
/// the location's current value, carrying each value variant across a
/// region op through the op's region arguments, init operands, and
/// results.
///
/// A location is an allocation, by its register's number.
struct Promoter<'a> {
    /// Each location's type.
    var_tys: &'a HashMap<Location, Ty>,
    /// The body's register types.
    reg_types: &'a HashMap<u32, Ty>,
    slots: &'a BTreeSet<Location>,
    /// The location an instruction mentions as a promotable use, and how.
    mention: &'a dyn Fn(&MirInstr) -> Option<(Location, Mention)>,
    /// Each load's dest by the value that replaces its every use, as
    /// upstream's `replaceAllUsesWith` replaces a load's.
    replaced: HashMap<u32, Reg>,
    /// The variant slots of each region op not yet walked, by preorder
    /// number.
    variants: HashMap<usize, Vec<Location>>,
    /// Each open region's bindings, innermost last; `None` is undefined.
    scopes: Vec<HashMap<Location, Option<Reg>>>,
    frames: Vec<Frame>,
    next_op: usize,
    n_regs: u32,
    /// The type of each register the walk defines.
    fresh: Vec<(u32, Ty)>,
    erased_results: HashSet<u32>,
    erased: usize,
}

impl Promoter<'_> {
    /// Walk the region `blocks`, entered with `args` bound to its variant
    /// slots `variant`.
    fn walk_region(
        &mut self,
        block: &mut MirBlock,
        kind: Option<RegionFrame>,
        variant: &Rc<[Location]>,
        args: &[Reg],
    ) {
        let scope = variant
            .iter()
            .zip(args)
            .map(|(&var, &arg)| (var, Some(arg)))
            .collect();
        self.scopes.push(scope);
        self.frames.push(Frame {
            kind,
            variant: Rc::clone(variant),
        });
        self.walk_block(block);

        self.frames.pop();
        self.scopes.pop();
    }

    fn walk_block(&mut self, block: &mut MirBlock) {
        let mut out = OpBuilder::with_capacity(block.instrs.len());
        for mut instruction in std::mem::take(&mut block.instrs) {
            out.at(&instruction);
            if let Some((var, mention)) = (self.mention)(&instruction)
                && self.slots.contains(&var)
            {
                match mention {
                    Mention::Store(src) => self.bind(var, Some(src)),
                    Mention::Declare => self.bind(var, None),
                    Mention::Read { dest } => {
                        let value = self.current_or_undef(var, &mut out);
                        // A reference pack's slot read at the `!kgen.struct`
                        // of pointers it lowers to (a discharged
                        // `get_as_kgen_pack` rebind) is a copy at that type.
                        if self
                            .var_tys
                            .get(&var)
                            .and_then(ref_pack_pointers)
                            .is_some_and(|pointers| self.reg_types.get(&dest.0) == Some(&pointers))
                        {
                            out.push(MirInstr::CopyValue {
                                dest,
                                value,
                                constructor: None,
                            });
                            self.erased += 1;
                            continue;
                        }
                        self.replaced.insert(dest.0, value);
                    }
                }
                let mut results = Vec::new();
                instruction_result_regs(&instruction, &mut results);
                self.erased_results.extend(results.iter().map(|reg| reg.0));
                self.erased += 1;
                continue;
            }
            if !instruction_regions(&instruction).is_empty() {
                self.walk_op(&mut instruction, &mut out);
            }
            out.push_op(instruction);
        }
        out.at_loc(None);
        self.carry(&mut block.term, &mut out);
        block.instrs = out.finish();
    }

    /// Walk the regions of the region op `instruction`, giving each region
    /// a terminator enters one argument per variant slot, and the op one
    /// result per variant slot, which holds the slot after it.
    fn walk_op(&mut self, instruction: &mut MirInstr, out: &mut OpBuilder) {
        let op = self.next_op;
        self.next_op += 1;
        let variant: Rc<[Location]> = self.variants.remove(&op).unwrap_or_default().into();
        let results = match instruction {
            MirInstr::If {
                results,
                then,
                elifs,
                else_args,
                orelse,
                ..
            } => {
                self.walk_if(&variant, then, elifs, else_args, orelse);
                results
            }
            MirInstr::Loop {
                label,
                operands,
                args,
                results,
                body,
            } => {
                let continued = !variant.is_empty() && {
                    let mut found = false;
                    loop_continues_mut(body, *label, &mut |_, _| found = true);
                    found
                };
                let args = self.entry_arguments(&variant, continued, operands, args, out);
                let frame = Some(RegionFrame::Loop(*label));
                self.walk_region(body, frame, &variant, &args);
                results
            }
            MirInstr::ComptimeIf {
                results,
                arms,
                orelse,
                ..
            } => {
                for arm in arms.iter_mut().chain(std::iter::once(&mut **orelse)) {
                    self.walk_region(arm, None, &variant, &[]);
                }
                results
            }
            // A `comptime for`'s operands and results agree in number, so
            // its body takes the variant slots even when no continue
            // resumes it.
            MirInstr::ComptimeFor {
                operands,
                args,
                results,
                body,
                orelse,
                ..
            } => {
                let carried = !variant.is_empty();
                let args = self.entry_arguments(&variant, carried, operands, args, out);
                self.walk_region(body, Some(RegionFrame::ComptimeFor), &variant, &args);
                self.walk_region(orelse, None, &variant, &[]);
                results
            }
            MirInstr::Match {
                results,
                cases,
                else_args,
                orelse,
            } => {
                self.walk_match(&variant, cases, else_args, orelse);
                results
            }
            MirInstr::Try {
                label,
                results,
                body,
                handlers,
                else_args,
                orelse,
                ..
            } => {
                let carried = !variant.is_empty();
                let mut raised = vec![false; handlers.len()];
                if carried {
                    try_raises_mut(body, *label, &mut |handler, _| {
                        if let Some(entered) = raised.get_mut(handler as usize) {
                            *entered = true;
                        }
                    });
                }
                let completes = carried && matches!(body.term, MirTerm::TryYield(_));
                self.walk_region(body, Some(RegionFrame::Try(*label)), &variant, &[]);
                for (handler, raised) in handlers.iter_mut().zip(raised) {
                    let args = self.arguments(&variant, raised, &mut handler.args);
                    self.walk_region(&mut handler.block, None, &variant, &args);
                }
                if let Some(blocks) = orelse {
                    let args = self.arguments(&variant, completes, else_args);
                    self.walk_region(blocks, None, &variant, &args);
                }
                results
            }
            _ => {
                for region in instruction_regions_mut(instruction) {
                    self.walk_region(region, None, &variant, &[]);
                }
                return;
            }
        };
        for &var in variant.iter() {
            let result = self.fresh_register(var);
            results.push(result);
            self.bind(var, Some(result));
        }
    }

    /// An `if`'s regions: each elif's arm, each elif condition after the
    /// first, and, after elifs, the else region are entered by an
    /// `if.elifcond.yield`, so they take the variant slots.
    fn walk_if(
        &mut self,
        variant: &Rc<[Location]>,
        then: &mut MirBlock,
        elifs: &mut [MirElif],
        else_args: &mut Vec<Reg>,
        orelse: &mut MirBlock,
    ) {
        let carried = !variant.is_empty();
        self.walk_region(then, None, variant, &[]);
        for (index, elif) in elifs.iter_mut().enumerate() {
            let args = self.arguments(variant, carried && index > 0, &mut elif.cond_args);
            self.walk_region(&mut elif.cond, None, variant, &args);
            let args = self.arguments(variant, carried, &mut elif.then_args);
            self.walk_region(&mut elif.then, None, variant, &args);
        }
        let args = self.arguments(variant, carried && !elifs.is_empty(), else_args);
        self.walk_region(orelse, None, variant, &args);
    }

    /// A `match`'s regions: each case after one a `match.next` leaves, and
    /// the else region after the last, take the variant slots.
    fn walk_match(
        &mut self,
        variant: &Rc<[Location]>,
        cases: &mut [MirCase],
        else_args: &mut Vec<Reg>,
        orelse: &mut MirBlock,
    ) {
        let carried = !variant.is_empty();
        let mut entered = false;
        for case in cases {
            let args = self.arguments(variant, carried && entered, &mut case.args);
            entered = false;
            match_nexts_mut(&mut case.body, &mut |_, _| entered = true);
            let frame = Some(RegionFrame::MatchCase);
            self.walk_region(&mut case.body, frame, variant, &args);
        }
        let args = self.arguments(variant, carried && entered, else_args);
        self.walk_region(orelse, None, variant, &args);
    }

    /// A loop body's or `comptime for` body's arguments when `carried`:
    /// the variant slots' current values become the op's init operands,
    /// materialized before it in `out`.
    fn entry_arguments(
        &mut self,
        variant: &[Location],
        carried: bool,
        operands: &mut Vec<Reg>,
        args: &mut Vec<Reg>,
        out: &mut OpBuilder,
    ) -> Vec<Reg> {
        if carried {
            for &var in variant {
                let value = self.current_or_undef(var, out);
                operands.push(value);
            }
        }
        self.arguments(variant, carried, args)
    }

    /// One fresh argument per variant slot when `carried`, appended to the
    /// region's `args`.
    fn arguments(&mut self, variant: &[Location], carried: bool, args: &mut Vec<Reg>) -> Vec<Reg> {
        if !carried {
            return Vec::new();
        }
        let added: Vec<Reg> = variant
            .iter()
            .map(|&var| self.fresh_register(var))
            .collect();
        args.extend(&added);
        added
    }

    /// Append the current value of each variant slot of the op a region
    /// terminator enters or leaves to its values (`insertVariants`): a
    /// `try.raise` enters the handler of the `try` it names.
    fn carry(&mut self, term: &mut MirTerm, out: &mut OpBuilder) {
        let target = match term {
            MirTerm::TryRaise { label, .. } => Some(RegionFrame::Try(*label)),
            _ => region_exit(term).map(|(target, _)| target),
        };
        let frame = match target {
            Some(target) => self
                .frames
                .iter()
                .rev()
                .find(|frame| frame.kind.is_some_and(|kind| target.names(kind))),
            None if matches!(
                term,
                MirTerm::Yield(_)
                    | MirTerm::ElifCond { .. }
                    | MirTerm::ComptimeYield(_)
                    | MirTerm::TryYield(_)
            ) =>
            {
                self.frames.last()
            }
            None => None,
        };
        let Some(variant) = frame.map(|frame| Rc::clone(&frame.variant)) else {
            return;
        };
        let carried: Vec<Reg> = variant
            .iter()
            .map(|&var| self.current_or_undef(var, out))
            .collect();
        if let Some(values) = edge_values_mut(term) {
            values.extend(carried);
        }
    }

    /// Bind `var` to `value` in the innermost scope (upstream's `forWrite`).
    fn bind(&mut self, var: Location, value: Option<Reg>) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(var, value);
        }
    }

    /// The current value of `var`, or an `uninitmem` constant pushed onto
    /// `out` and bound in the innermost scope when it holds nothing
    /// (`currValueOrUndef`).
    fn current_or_undef(&mut self, var: Location, out: &mut OpBuilder) -> Reg {
        if let Some(value) = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(&var))
            .copied()
            .flatten()
        {
            return value;
        }
        let dest = self.fresh_register(var);
        out.push(MirInstr::Const {
            dest,
            k: Const::UninitMem,
        });
        self.bind(var, Some(dest));
        dest
    }

    /// A fresh register of `var`'s type.
    fn fresh_register(&mut self, var: Location) -> Reg {
        let reg = Reg(self.n_regs);
        self.n_regs += 1;
        if let Some(ty) = self.var_tys.get(&var) {
            self.fresh.push((reg.0, ty.clone()));
        }
        reg
    }
}

/// The values a region terminator carries along its edge.
const fn edge_values_mut(term: &mut MirTerm) -> Option<&mut Vec<Reg>> {
    match term {
        MirTerm::Yield(values)
        | MirTerm::TryYield(values)
        | MirTerm::TryRaise { values, .. }
        | MirTerm::ComptimeYield(values)
        | MirTerm::MatchNext(values)
        | MirTerm::MatchComplete(values)
        | MirTerm::ComptimeBreak(values)
        | MirTerm::ComptimeContinue(values)
        | MirTerm::ElifCond { values, .. }
        | MirTerm::Break { values, .. }
        | MirTerm::Continue { values, .. } => Some(values),
        _ => None,
    }
}
