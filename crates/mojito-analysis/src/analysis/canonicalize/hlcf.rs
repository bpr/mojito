//! The canonicalization patterns of upstream's `hlcf` ops
//! (`HLCFOpsCanonicalizers.cpp`) and the generator `Canonicalizer`'s
//! `ConditionPropagation`, `EmptyIfToSelect`, `IfToSelect`, and
//! `IfYieldSelect`, over a structured body.
//!
//! Every region of a structured body is one block, as `verify` requires.
//! The patterns rewrite an op in place, splice a region into its parent
//! block, or move the rest of a block into an arm, so each reads one region
//! block at a time. The driver walks each block list innermost
//! regions first and applies the patterns at each op until none applies, as
//! MLIR's greedy driver does, then repeats the walk until a whole walk
//! changes nothing. A replaced result is rewritten to its replacement in
//! every reader once a walk ends.

use super::definition_counts;
use mojito_ast::ast::Dtype;
use mojito_common::timing;
use mojito_mir::mir::MirOp;
use mojito_mir::mir::verify::instruction_result_regs;
use mojito_mir::mir::{
    Const, LoopLabel, MirBlock, MirDeclarations, MirElif, MirFunction, MirInstr, MirTerm, Reg,
    count_register_reads, fresh_register, instruction_read_regs_mut, instruction_regions,
    instruction_regions_mut, loop_breaks_mut, loop_continues_mut, replace_register_reads,
    resolve_replacements, terminator_regs, try_raises_mut,
};
use mojito_types::types::{Ty, TyKind, kgen_simd_ty};
use std::collections::{HashMap, HashSet};

/// Apply the `hlcf` patterns to `function` until none applies; returns how
/// many rewrites applied. The registers the rewrites leave undefined join
/// `erased`.
pub(super) fn hlcf_patterns(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    erased: &mut HashSet<u32>,
) -> usize {
    let mut counts = Counts::default();
    loop {
        let mut reads = vec![0_u32; function.n_regs as usize];
        count_register_reads(&mut function.body, &mut reads);
        let mut blocks = std::mem::take(&mut function.body);
        let definitions = definition_counts(&mut blocks, function.n_regs, &function.entry_regs);
        let mut constants = HashMap::new();
        bool_constants(&blocks, &definitions, &mut constants);
        let mut walk = Walk {
            function,
            declarations,
            reads,
            definitions,
            constants,
            replaced: HashMap::new(),
            erased,
            counts: Counts::default(),
        };
        walk.list(&mut blocks, &[]);
        let Walk {
            function: _,
            replaced,
            counts: round,
            ..
        } = walk;
        let resolved = resolve_replacements(&replaced);
        replace_register_reads(&mut blocks, &resolved);
        function.body = blocks;
        erased.extend(replaced.keys());
        if round.total() == 0 {
            break;
        }
        counts.add(&round);
    }
    function.reg_types.retain(|reg, _| !erased.contains(reg));
    function.spans.0.retain(|reg, _| !erased.contains(reg));
    counts.report();
    counts.total()
}

/// Add the results `instruction` and its regions define to `erased`.
pub(in crate::analysis) fn erased_results(instruction: &MirInstr, erased: &mut HashSet<u32>) {
    let mut results = Vec::new();
    instruction_result_regs(instruction, &mut results);
    erased.extend(results.iter().map(|reg| reg.0));
    for region in instruction_regions(instruction) {
        for nested in &region.instrs {
            erased_results(nested, erased);
        }
    }
}

/// How many times each pattern applied.
#[derive(Default)]
struct Counts {
    static_conditions: usize,
    condition_propagations: usize,
    unconditional_returns: usize,
    conditional_returns: usize,
    yield_results: usize,
    unused_results: usize,
    unused_elif_operands: usize,
    empty_ifs_to_selects: usize,
    ifs_to_selects: usize,
    if_yield_selects: usize,
    dead_loops: usize,
    unused_loop_results: usize,
    unused_loop_args: usize,
    unused_try_results: usize,
    unused_try_args: usize,
    comptime_ifs: usize,
}

impl Counts {
    const fn total(&self) -> usize {
        self.static_conditions
            + self.condition_propagations
            + self.unconditional_returns
            + self.conditional_returns
            + self.yield_results
            + self.unused_results
            + self.unused_elif_operands
            + self.empty_ifs_to_selects
            + self.ifs_to_selects
            + self.if_yield_selects
            + self.dead_loops
            + self.unused_loop_results
            + self.unused_loop_args
            + self.unused_try_results
            + self.unused_try_args
            + self.comptime_ifs
    }

    const fn add(&mut self, other: &Self) {
        self.static_conditions += other.static_conditions;
        self.condition_propagations += other.condition_propagations;
        self.unconditional_returns += other.unconditional_returns;
        self.conditional_returns += other.conditional_returns;
        self.yield_results += other.yield_results;
        self.unused_results += other.unused_results;
        self.unused_elif_operands += other.unused_elif_operands;
        self.empty_ifs_to_selects += other.empty_ifs_to_selects;
        self.ifs_to_selects += other.ifs_to_selects;
        self.if_yield_selects += other.if_yield_selects;
        self.dead_loops += other.dead_loops;
        self.unused_loop_results += other.unused_loop_results;
        self.unused_loop_args += other.unused_loop_args;
        self.unused_try_results += other.unused_try_results;
        self.unused_try_args += other.unused_try_args;
        self.comptime_ifs += other.comptime_ifs;
    }

    fn report(&self) {
        for (name, count) in [
            ("removed_static_conditions", self.static_conditions),
            ("propagated_conditions", self.condition_propagations),
            ("hoisted_unconditional_exits", self.unconditional_returns),
            ("hoisted_conditional_returns", self.conditional_returns),
            ("hoisted_yield_results", self.yield_results),
            ("removed_unused_results", self.unused_results),
            ("removed_unused_elif_operands", self.unused_elif_operands),
            ("empty_ifs_to_selects", self.empty_ifs_to_selects),
            ("ifs_to_selects", self.ifs_to_selects),
            ("if_yield_selects", self.if_yield_selects),
            ("removed_dead_loops", self.dead_loops),
            ("removed_unused_loop_results", self.unused_loop_results),
            ("removed_unused_loop_args", self.unused_loop_args),
            ("removed_unused_try_results", self.unused_try_results),
            ("removed_unused_try_args", self.unused_try_args),
            ("folded_comptime_ifs", self.comptime_ifs),
        ] {
            timing::count(name, count as u64);
        }
    }
}

/// An `if` whose body arm holds the block being walked, as
/// `HoistConditionalReturn`'s `findParentTermOp` climbs out through it.
#[derive(Clone)]
struct Enclosing {
    results: Vec<Reg>,
    has_elifs: bool,
    /// Whether the `if` is the last instruction of its block.
    last: bool,
    /// The terminator of the `if`'s block.
    term: MirTerm,
}

/// One walk's state. Register reads and constants are counted when the walk
/// starts; a result a pattern replaces is rewritten once it ends.
struct Walk<'a> {
    function: &'a mut MirFunction,
    declarations: &'a MirDeclarations,
    reads: Vec<u32>,
    /// How many instructions define each register when the walk starts: a
    /// rewrite moves or removes definitions, never adds one to an existing
    /// register, so each count stays an upper bound.
    definitions: Vec<u32>,
    /// The registers defined once, by a `const bool`.
    constants: HashMap<u32, bool>,
    replaced: HashMap<u32, Reg>,
    erased: &'a mut HashSet<u32>,
    counts: Counts,
}

/// The exit an `if` arm ends in, for the hoisting patterns.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExitKind {
    Return,
    Break,
    Continue,
}

impl Walk<'_> {
    /// Canonicalize each block of `blocks`, whose enclosing `if` arms are
    /// `enclosing`, innermost last.
    fn list(&mut self, block: &mut MirBlock, enclosing: &[Enclosing]) {
        self.block(block, enclosing);
    }

    /// Canonicalize the regions `block`'s ops hold, then apply the patterns
    /// at each op until none applies.
    fn block(&mut self, block: &mut MirBlock, enclosing: &[Enclosing]) {
        let last = block.instrs.len().saturating_sub(1);
        for index in 0..block.instrs.len() {
            let term = block.term.clone();
            let instruction = &mut block.instrs[index];
            if let MirInstr::If {
                results,
                then,
                elifs,
                orelse,
                ..
            } = &mut **instruction
            {
                let frame = Enclosing {
                    results: results.clone(),
                    has_elifs: !elifs.is_empty(),
                    last: index == last,
                    term,
                };
                let mut nested = enclosing.to_vec();
                nested.push(frame);
                self.list(then, &nested);
                for elif in elifs {
                    self.list(&mut elif.cond, &[]);
                    self.list(&mut elif.then, &nested);
                }
                self.list(orelse, &nested);
            } else {
                for region in instruction_regions_mut(instruction) {
                    self.list(region, &[]);
                }
            }
        }
        let mut index = 0;
        while index < block.instrs.len() {
            if !self.apply(block, index, enclosing) {
                index += 1;
            }
        }
    }

    /// Apply the first pattern that matches the op at `index` of `block`,
    /// in upstream's order: `RemoveStaticCondition`, `ConditionPropagation`,
    /// the hoists, `HoistYieldResults`, `RemoveUnusedResults`, the
    /// unused `if.elifcond.yield` operands' removal, `EmptyIfToSelect`, `IfToSelect`, and `IfYieldSelect` for an `if`;
    /// `RemoveDeadLoop`, `RemoveUnusedLoopResults`, and
    /// `RemoveUnusedLoopArgs` for a loop; their counterparts over a
    /// `try`'s results and its handlers' and `else`'s arguments for a
    /// `try`; `ComptimeIfOp::canonicalize` for a `comptime if`.
    fn apply(&mut self, block: &mut MirBlock, index: usize, enclosing: &[Enclosing]) -> bool {
        match &*block.instrs[index] {
            MirInstr::If { .. } => {
                self.remove_static_condition(block, index)
                    || self.propagate_condition(block, index)
                    || self.hoist_unconditional_exit(block, index)
                    || self.hoist_conditional_return(block, index, enclosing)
                    || self.hoist_yield_results(block, index)
                    || self.remove_unused_results(block, index)
                    || self.remove_unused_elif_operands(block, index)
                    || self.empty_if_to_select(block, index)
                    || self.if_to_select(block, index)
                    || self.if_yield_select(block, index)
            }
            MirInstr::Loop { .. } => {
                self.remove_dead_loop(block, index)
                    || self.remove_unused_loop_results(block, index)
                    || self.remove_unused_loop_args(block, index)
            }
            MirInstr::Try { .. } => {
                self.remove_unused_try_results(block, index)
                    || self.remove_unused_try_args(block, index)
            }
            MirInstr::ComptimeIf { .. } => self.canonicalize_comptime_if(block, index),
            _ => false,
        }
    }

    /// `RemoveStaticCondition`: an `if` on a constant takes the arm it
    /// selects. A false condition skips each elif whose condition region is
    /// trivial and constant false, takes the first trivial and constant
    /// true one or the else, and makes the first other elif the `if`'s
    /// condition, which needs a trivial condition region: the pattern fails
    /// without one. An elif whose condition carries values is never trivial,
    /// so every region the pattern splices or promotes takes no arguments.
    fn remove_static_condition(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::If { cond, elifs, .. } = &*block.instrs[index] else {
            return false;
        };
        let Some(&taken) = self.constants.get(&cond.0) else {
            return false;
        };
        let decided: Vec<Option<bool>> = elifs
            .iter()
            .map(|elif| self.trivial_constant_condition(&elif.cond))
            .collect();
        let promote = match decided.iter().position(|value| *value != Some(false)) {
            Some(at) if !taken && decided[at].is_none() => {
                let Some(cond) = trivial_condition(&elifs[at].cond) else {
                    return false;
                };
                Some((at, cond))
            }
            _ => None,
        };
        let Some(IfParts {
            results,
            then,
            elifs,
            else_args,
            orelse,
        }) = take_if(block, index)
        else {
            return false;
        };
        if taken {
            for elif in elifs {
                self.erase_elif(&elif);
            }
            self.erased.extend(else_args.iter().map(|arg| arg.0));
            self.erase_ops(&orelse.instrs);
            return self.replace_with_region(block, index, &results, then);
        }
        self.erase_ops(&then.instrs);
        let mut elifs = elifs.into_iter().enumerate();
        while let Some((at, mut elif)) = elifs.next() {
            match (decided[at], promote) {
                (Some(true), _) => {
                    let then = std::mem::take(&mut elif.then);
                    self.erase_elif(&elif);
                    for (_, rest) in elifs {
                        self.erase_elif(&rest);
                    }
                    self.erased.extend(else_args.iter().map(|arg| arg.0));
                    self.erase_ops(&orelse.instrs);
                    return self.replace_with_region(block, index, &results, then);
                }
                (_, Some((promoted, cond))) if promoted == at => {
                    let promoted = MirInstr::If {
                        results,
                        cond,
                        then: Box::new(elif.then),
                        elifs: elifs.map(|(_, rest)| rest).collect(),
                        else_args,
                        orelse: Box::new(orelse),
                    };
                    block.instrs.insert(index, promoted.into());
                    self.counts.static_conditions += 1;
                    return true;
                }
                _ => self.erase_elif(&elif),
            }
        }
        self.replace_with_region(block, index, &results, orelse)
    }

    /// The constant an elif condition region yields when it is trivial
    /// and its condition a `const bool`.
    fn trivial_constant_condition(&self, region: &MirBlock) -> Option<bool> {
        self.constants.get(&trivial_condition(region)?.0).copied()
    }

    /// `ConditionPropagation`: inside the `then` arm of an `if` without
    /// elifs its condition is true, and inside the `else` arm false, so each
    /// read there reads a constant, created before the `if` and
    /// materialized at the body's entry by the next round, as the greedy
    /// driver's next iteration does.
    fn propagate_condition(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::If {
            cond,
            then,
            elifs,
            orelse,
            ..
        } = &mut *block.instrs[index]
        else {
            return false;
        };
        if !elifs.is_empty() || self.constants.contains_key(&cond.0) {
            return false;
        }
        let cond = *cond;
        let arms = [reads_register(then, cond), reads_register(orelse, cond)];
        if arms == [false, false] {
            return false;
        }
        let ty = self
            .function
            .reg_types
            .get(&cond.0)
            .cloned()
            .unwrap_or_else(Ty::bool);
        let span = self
            .function
            .spans
            .0
            .get(&cond.0)
            .map(|(span, _)| span.clone());
        let mut constants = Vec::new();
        for (at, value) in [true, false].into_iter().enumerate() {
            if !arms[at] {
                continue;
            }
            let dest = fresh_register(self.function, ty.clone(), span.as_ref());
            self.reads.push(1);
            if let MirInstr::If { then, orelse, .. } = &mut *block.instrs[index] {
                let arm = if value { then } else { orelse };
                replace_register_reads(arm, &HashMap::from([(cond.0, dest)]));
            }
            constants.push(MirInstr::Const {
                dest,
                k: Const::Bool(value),
            });
        }
        block.splice_for(index..index, index, constants);
        self.counts.condition_propagations += 1;
        true
    }

    /// `HoistUnconditionalReturn`: when every body arm ends in the same
    /// kind of exit, with the same operand types and, for a `break` or
    /// `continue`, the same label, the arms yield the exit's operands to a
    /// new `if`, which one exit follows; the rest of the block goes.
    fn hoist_unconditional_exit(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::If {
            then,
            elifs,
            orelse,
            ..
        } = &*block.instrs[index]
        else {
            return false;
        };
        let mut terms = Vec::new();
        for region in body_regions(then, elifs, orelse) {
            terms.push(&region.term);
        }
        let Some((kind, label, operands)) = exit_of(terms[0]) else {
            return false;
        };
        let types = |operands: &[Reg]| -> Vec<Option<Ty>> {
            operands
                .iter()
                .map(|reg| self.function.reg_types.get(&reg.0).cloned())
                .collect()
        };
        let first_types = types(&operands);
        let same = terms[1..].iter().all(|term| {
            exit_of(term).is_some_and(|(other_kind, other_label, other)| {
                other_kind == kind
                    && (kind == ExitKind::Return || other_label == label)
                    && types(&other) == first_types
            })
        });
        if !same {
            return false;
        }
        let span = operands
            .first()
            .and_then(|reg| self.function.spans.0.get(&reg.0))
            .map(|(span, _)| span.clone());
        let MirInstr::If {
            results,
            then,
            elifs,
            orelse,
            ..
        } = &mut *block.instrs[index]
        else {
            return false;
        };
        let new_results: Vec<Reg> = first_types
            .into_iter()
            .map(|ty| {
                self.reads.push(1);
                fresh_register(self.function, ty.unwrap_or_else(Ty::none), span.as_ref())
            })
            .collect();
        for region in body_regions_mut(then, elifs, orelse) {
            let operands = exit_of(&region.term).map(|(_, _, operands)| operands);
            region.term = MirTerm::Yield(operands.unwrap_or_default());
        }
        let old_results = std::mem::replace(results, new_results.clone());
        self.erased.extend(old_results.iter().map(|reg| reg.0));
        let tail = block.instrs.split_off(index + 1);
        self.erase_ops(&tail);
        block.term = match kind {
            ExitKind::Return => MirTerm::Return(new_results.first().copied()),
            ExitKind::Break => MirTerm::Break {
                label,
                values: new_results,
            },
            ExitKind::Continue => MirTerm::Continue {
                label,
                values: new_results,
            },
        };
        self.counts.unconditional_returns += 1;
        true
    }

    /// `HoistConditionalReturn`: when exactly one body arm yields and the
    /// others `return` (or `break` to one loop), the rest of the block moves
    /// into the yielding arm, and one exit after a new `if` returns what
    /// every arm now yields. The exit the yielding arm reaches is found by
    /// climbing out through enclosing `if`s without elifs, each the last op
    /// of its block, as `findParentTermOp` climbs.
    fn hoist_conditional_return(
        &mut self,
        block: &mut MirBlock,
        index: usize,
        enclosing: &[Enclosing],
    ) -> bool {
        let MirInstr::If {
            results,
            then,
            elifs,
            orelse,
            ..
        } = &*block.instrs[index]
        else {
            return false;
        };
        let mut yielding = None;
        let mut exit: Option<(ExitKind, Option<LoopLabel>, Vec<Reg>)> = None;
        for (at, region) in body_regions(then, elifs, orelse).into_iter().enumerate() {
            match &region.term {
                MirTerm::Yield(values) => {
                    if yielding.is_some() {
                        return false;
                    }
                    yielding = Some((at, values.clone()));
                }
                term @ (MirTerm::Return(_) | MirTerm::Break { .. }) => {
                    let Some(found) = exit_of(term) else {
                        return false;
                    };
                    if let Some((kind, label, _)) = &exit
                        && (*kind != found.0 || *label != found.1)
                    {
                        return false;
                    }
                    exit.get_or_insert(found);
                }
                _ => return false,
            }
        }
        let (Some((yield_arm, yielded)), Some((kind, label, sample))) = (yielding, exit) else {
            return false;
        };
        let Some((parent, mut operands)) = climb(&block.term, enclosing) else {
            return false;
        };
        for operand in &mut operands {
            if let Some(at) = results.iter().position(|result| result == operand) {
                let Some(value) = yielded.get(at) else {
                    return false;
                };
                *operand = *value;
            }
        }
        let Some((parent_kind, parent_label, parent_operands)) = exit_of(&parent) else {
            return false;
        };
        let types = |operands: &[Reg]| -> Vec<Option<Ty>> {
            operands
                .iter()
                .map(|reg| self.function.reg_types.get(&reg.0).cloned())
                .collect()
        };
        if parent_kind != kind
            || (kind == ExitKind::Break && parent_label != label)
            || types(&sample) != types(&parent_operands)
            || yielded.len() != results.len()
            || operands.len() != sample.len()
        {
            return false;
        }
        let span = sample
            .first()
            .and_then(|reg| self.function.spans.0.get(&reg.0))
            .map(|(span, _)| span.clone());
        let result_types = types(&sample);
        let mut tail = Some(block.instrs.split_off(index + 1));
        let MirInstr::If {
            results,
            then,
            elifs,
            orelse,
            ..
        } = &mut *block.instrs[index]
        else {
            block.instrs.extend(tail.into_iter().flatten());
            return false;
        };
        let new_results: Vec<Reg> = result_types
            .into_iter()
            .map(|ty| {
                self.reads.push(1);
                fresh_register(self.function, ty.unwrap_or_else(Ty::none), span.as_ref())
            })
            .collect();
        for (at, region) in body_regions_mut(then, elifs, orelse)
            .into_iter()
            .enumerate()
        {
            if at == yield_arm {
                region.instrs.extend(tail.take().into_iter().flatten());
                region.term = MirTerm::Yield(operands.clone());
            } else {
                let operands = exit_of(&region.term).map(|(_, _, operands)| operands);
                region.term = MirTerm::Yield(operands.unwrap_or_default());
            }
        }
        let old_results = std::mem::replace(results, new_results.clone());
        for (result, value) in old_results.iter().zip(&yielded) {
            self.replaced.insert(result.0, *value);
        }
        block.term = match kind {
            ExitKind::Return => MirTerm::Return(new_results.first().copied()),
            ExitKind::Break | ExitKind::Continue => MirTerm::Break {
                label,
                values: new_results,
            },
        };
        self.counts.conditional_returns += 1;
        true
    }

    /// `HoistYieldResults`: when every body arm is a bare `yield`, a result
    /// all arms yield one value for becomes that value, and with two arms
    /// yielding constant true and false a `Bool` result becomes the
    /// condition. A result nothing reads has no use to replace, which
    /// `RemoveUnusedResults` removes instead. An `if` left without a read
    /// result goes when no elif condition region computes anything: the pin
    /// runs a call in such a condition.
    fn hoist_yield_results(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::If {
            results,
            cond,
            then,
            elifs,
            orelse,
            ..
        } = &*block.instrs[index]
        else {
            return false;
        };
        let mut yields = Vec::new();
        for region in body_regions(then, elifs, orelse) {
            match region {
                MirBlock {
                    instrs,
                    term: MirTerm::Yield(values),
                } if instrs.is_empty() => yields.push(values),
                _ => return false,
            }
        }
        let cond_ty = self.function.reg_types.get(&cond.0);
        let mut changed = false;
        let mut unread = true;
        for (at, result) in results.iter().enumerate() {
            if self.replaced.contains_key(&result.0) {
                continue;
            }
            if self.reads.get(result.0 as usize) == Some(&0) {
                continue;
            }
            let first = yields[0][at];
            let flag = |values: &Vec<Reg>| self.constants.get(&values[at].0).copied();
            let replacement = if yields.len() == 2
                && self.function.reg_types.get(&result.0) == cond_ty
                && flag(yields[0]) == Some(true)
                && flag(yields[1]) == Some(false)
            {
                Some(*cond)
            } else {
                yields
                    .iter()
                    .all(|values| values[at] == first)
                    .then_some(first)
            };
            match replacement {
                Some(value) => {
                    self.replaced.insert(result.0, value);
                    changed = true;
                }
                None => unread = false,
            }
        }
        let conditions_compute = elifs.iter().any(|elif| !elif.cond.instrs.is_empty());
        if unread && !conditions_compute {
            let removed = block.instrs.remove(index);
            self.erase_ops(std::slice::from_ref(&removed));
            self.counts.yield_results += 1;
            return true;
        }
        if changed {
            self.counts.yield_results += 1;
        }
        changed
    }

    /// `RemoveUnusedResults`: an `if` result nothing reads goes, with its
    /// operand of every yielding body arm.
    fn remove_unused_results(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::If {
            results,
            then,
            elifs,
            orelse,
            ..
        } = &mut *block.instrs[index]
        else {
            return false;
        };
        let unused: Vec<bool> = results
            .iter()
            .map(|result| {
                self.reads.get(result.0 as usize) == Some(&0)
                    && !self.replaced.contains_key(&result.0)
            })
            .collect();
        if !unused.contains(&true) {
            return false;
        }
        for region in body_regions_mut(then, elifs, orelse) {
            if let MirTerm::Yield(values) = &mut region.term
                && values.len() == unused.len()
            {
                let mut at = 0;
                values.retain(|_| {
                    at += 1;
                    !unused[at - 1]
                });
            }
        }
        let mut at = 0;
        results.retain(|result| {
            at += 1;
            if unused[at - 1] {
                self.erased.insert(result.0);
            }
            !unused[at - 1]
        });
        self.counts.unused_results += 1;
        true
    }

    /// An `if.elifcond.yield` operand that neither its elif's arm nor the
    /// region after the elif reads goes, with the argument it defines in
    /// each, as upstream's canonicalizer drops an unused `if.elifcond`
    /// operand. The region after the last elif is the else region.
    fn remove_unused_elif_operands(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::If {
            elifs, else_args, ..
        } = &mut *block.instrs[index]
        else {
            return false;
        };
        let mut changed = false;
        for at in 0..elifs.len() {
            let (current, rest) = elifs[at..].split_at_mut(1);
            let elif = &mut current[0];
            let next = match rest.first_mut() {
                Some(next) => &mut next.cond_args,
                None => &mut *else_args,
            };
            let MirTerm::ElifCond { values, .. } = &mut elif.cond.term else {
                continue;
            };
            if values.len() != elif.then_args.len() || values.len() != next.len() {
                continue;
            }
            let unused: Vec<bool> = self
                .unused(&elif.then_args)
                .into_iter()
                .zip(self.unused(next))
                .map(|(arm, after)| arm && after)
                .collect();
            if !unused.contains(&true) {
                continue;
            }
            retain_used(values, &unused);
            self.erase_unused(&mut elif.then_args, &unused);
            self.erase_unused(next, &unused);
            changed = true;
        }
        if changed {
            self.counts.unused_elif_operands += 1;
        }
        changed
    }

    /// `EmptyIfToSelect`: an `if` without elifs whose arms hold only their
    /// `yield` becomes one `pop.select` per result, on the condition's
    /// `!kgen.scalar<bool>` storage, and goes. Every result is of a
    /// register-passable trivial type ([`Self::selectable`]); one
    /// `HoistYieldResults` replaced takes no select. A raising
    /// instruction's error region stays the `if` on its flag that hands its
    /// error on, whatever its arms hold.
    fn empty_if_to_select(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::If {
            results,
            cond,
            then,
            elifs,
            else_args,
            orelse,
        } = &*block.instrs[index]
        else {
            return false;
        };
        if results.is_empty() || !elifs.is_empty() || !else_args.is_empty() {
            return false;
        }
        let (Some(on_true), Some(on_false)) = (
            yield_only_arm(then, results.len()),
            yield_only_arm(orelse, results.len()),
        ) else {
            return false;
        };
        let live: Vec<(Reg, Reg, Reg)> = results
            .iter()
            .zip(on_true.iter().zip(on_false))
            .filter(|(result, _)| !self.replaced.contains_key(&result.0))
            .map(|(result, (on_true, on_false))| (*result, *on_true, *on_false))
            .collect();
        let cond = *cond;
        if error_region(block, index, cond)
            || !self.condition_selects(cond)
            || !live
                .iter()
                .all(|(result, on_true, on_false)| self.selectable(*result, [*on_true, *on_false]))
        {
            return false;
        }
        let loc = block.instrs[index].loc.clone();
        if take_if(block, index).is_none() {
            return false;
        }
        let (storage, convert) = self.condition_storage(cond);
        let selects = live
            .into_iter()
            .map(|(dest, on_true, on_false)| MirInstr::Select {
                dest,
                condition: storage,
                on_true,
                on_false,
            });
        let rewritten = std::iter::once(convert)
            .chain(selects)
            .map(|instr| MirOp::located(instr, loc.as_ref()));
        block.instrs.splice(index..index, rewritten);
        self.counts.empty_ifs_to_selects += 1;
        true
    }

    /// `IfToSelect`: an `if` without elifs, of one result, whose arms each
    /// hold at most one op beside the `yield`, which yields that op's one
    /// result, becomes a `pop.select` of what the arms yield, their ops
    /// moved before it, so they run unconditionally. Each moved op is pure
    /// (`isPure`: free of effects and unable to trap, as
    /// [`mojito_mir::mir::core::effects`] reads it) and not a
    /// `kgen.variant.get`, and its result has one definition; the result
    /// is selectable as [`Self::empty_if_to_select`] requires. A raising
    /// instruction's error region stays the `if` on its flag.
    fn if_to_select(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::If {
            results,
            cond,
            then,
            elifs,
            else_args,
            orelse,
        } = &*block.instrs[index]
        else {
            return false;
        };
        let ([result], [], []) = (&results[..], &elifs[..], &else_args[..]) else {
            return false;
        };
        let (MirTerm::Yield(on_true), MirTerm::Yield(on_false)) = (&then.term, &orelse.term) else {
            return false;
        };
        let ([on_true], [on_false]) = (&on_true[..], &on_false[..]) else {
            return false;
        };
        let hoistable = |arm: &MirBlock, yielded: Reg| match &arm.instrs[..] {
            [] => true,
            [op] => {
                let mut defined = Vec::new();
                instruction_result_regs(op, &mut defined);
                defined == [yielded]
                    && self.defined_at_most_once(yielded)
                    && !matches!(&**op, MirInstr::VariantGet { .. })
                    && mojito_mir::mir::core::effects(op, &self.function.reg_types).speculatable()
            }
            _ => false,
        };
        let (result, on_true, on_false, cond) = (*result, *on_true, *on_false, *cond);
        if (then.instrs.is_empty() && orelse.instrs.is_empty())
            || self.replaced.contains_key(&result.0)
            || !hoistable(then, on_true)
            || !hoistable(orelse, on_false)
            || error_region(block, index, cond)
            || !self.condition_selects(cond)
            || !self.selectable(result, [on_true, on_false])
        {
            return false;
        }
        let loc = block.instrs[index].loc.clone();
        let Some(parts) = take_if(block, index) else {
            return false;
        };
        let (storage, convert) = self.condition_storage(cond);
        let select = MirInstr::Select {
            dest: result,
            condition: storage,
            on_true,
            on_false,
        };
        let rewritten: Vec<MirOp> = parts
            .then
            .instrs
            .into_iter()
            .chain(parts.orelse.instrs)
            .chain([convert, select].map(|instr| MirOp::located(instr, loc.as_ref())))
            .collect();
        block.instrs.splice(index..index, rewritten);
        self.counts.ifs_to_selects += 1;
        true
    }

    /// `IfYieldSelect`: a result of an `if` without elifs whose arms both
    /// yield a value defined outside the `if` becomes a `pop.select` after
    /// the `if`, which keeps its effects without that result. MIR is not
    /// SSA, so
    /// a yielded value and the condition must have one definition: one an
    /// arm redefines is not the value it held before the `if`, and one the
    /// walk replaced waits for its replacement's walk. The condition's
    /// storage is read after the `if`. A raising instruction's error
    /// region keeps its results: the error it yields is the value its
    /// raise hands on.
    fn if_yield_select(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::If {
            results,
            cond,
            then,
            elifs,
            else_args,
            orelse,
        } = &*block.instrs[index]
        else {
            return false;
        };
        if results.is_empty() || !elifs.is_empty() || !else_args.is_empty() {
            return false;
        }
        let (MirTerm::Yield(on_true), MirTerm::Yield(on_false)) = (&then.term, &orelse.term) else {
            return false;
        };
        if on_true.len() != results.len() || on_false.len() != results.len() {
            return false;
        }
        let mut inside = HashSet::new();
        for region in [then, orelse] {
            for nested in &region.instrs {
                erased_results(nested, &mut inside);
            }
        }
        let mut chosen = Vec::new();
        // A value this walk replaced lost its definition but not its reads,
        // and its replacement may be defined in the arm: the next walk reads
        // the replacement.
        let outside = |value: Reg| {
            self.defined_at_most_once(value)
                && !inside.contains(&value.0)
                && !self.replaced.contains_key(&value.0)
        };
        for (at, result) in results.iter().enumerate() {
            if self.replaced.contains_key(&result.0)
                || self.reads.get(result.0 as usize) == Some(&0)
                || !self.selectable(*result, [on_true[at], on_false[at]])
            {
                continue;
            }
            if outside(on_true[at]) && outside(on_false[at]) {
                chosen.push(at);
            }
        }
        let cond = *cond;
        if chosen.is_empty()
            || error_region(block, index, cond)
            || !self.condition_selects(cond)
            || !self.defined_at_most_once(cond)
        {
            return false;
        }
        let (storage, convert) = self.condition_storage(cond);
        let MirInstr::If {
            results,
            then,
            orelse,
            ..
        } = &mut *block.instrs[index]
        else {
            return false;
        };
        let mut selects = Vec::new();
        for arm in [&mut **then, &mut **orelse] {
            if let MirTerm::Yield(values) = &mut arm.term {
                selects.push(take_positions(values, &chosen));
            }
        }
        let dests = take_positions(results, &chosen);
        let after = dests
            .into_iter()
            .zip(selects[0].iter().zip(&selects[1]))
            .map(|(dest, (on_true, on_false))| MirInstr::Select {
                dest,
                condition: storage,
                on_true: *on_true,
                on_false: *on_false,
            });
        let tail = block.instrs.split_off(index + 1);
        let loc = block.instrs[index].loc.clone();
        block.instrs.extend(
            std::iter::once(convert)
                .chain(after)
                .map(|instr| MirOp::located(instr, loc.as_ref()))
                .chain(tail),
        );
        self.counts.if_yield_selects += 1;
        true
    }

    /// Whether `reg` has at most one definition.
    fn defined_at_most_once(&self, reg: Reg) -> bool {
        self.definitions
            .get(reg.0 as usize)
            .is_none_or(|count| *count <= 1)
    }

    /// Whether `result` and its two `cases` can be a `pop.select`: the
    /// result is of a register-passable trivial type, which `pop.select`
    /// moves as one value, and each case is held as the result is.
    fn selectable(&self, result: Reg, cases: [Reg; 2]) -> bool {
        let types = &self.function.reg_types;
        let Some(ty) = types.get(&result.0) else {
            return false;
        };
        self.declarations.copy_is_identity(ty)
            && cases.iter().all(|case| {
                types
                    .get(&case.0)
                    .is_some_and(|found| mojito_types::types::held_alike(found, ty))
            })
    }

    /// Whether `cond`, an `if`'s condition, converts to a `pop.select`
    /// condition: a `Bool` or the builtin `i1`.
    fn condition_selects(&self, cond: Reg) -> bool {
        self.function
            .reg_types
            .get(&cond.0)
            .is_some_and(|ty| ty.is_bool() || matches!(ty.kind(), TyKind::I1))
    }

    /// A fresh register holding `cond`'s `!kgen.scalar<bool>` storage and
    /// the instruction defining it: a `Bool`'s `_mlir_value` field, the
    /// body of its `__mlir_bool__`, or `pop.cast_from_builtin` of an `i1`,
    /// as `_select_register_value` spells the condition of its
    /// `pop.select`. [`Self::condition_selects`] holds of `cond`.
    fn condition_storage(&mut self, cond: Reg) -> (Reg, MirInstr) {
        let is_bool = self
            .function
            .reg_types
            .get(&cond.0)
            .is_some_and(|ty| ty.is_bool());
        let span = self
            .function
            .spans
            .0
            .get(&cond.0)
            .map(|(span, _)| span.clone());
        let dest = fresh_register(self.function, kgen_simd_ty(Dtype::Bool, 1), span.as_ref());
        self.reads.push(1);
        let convert = if is_bool {
            MirInstr::GetField {
                dest,
                base: cond,
                field: "_mlir_value".to_string(),
            }
        } else {
            MirInstr::BuiltinCast { dest, value: cond }
        };
        (dest, convert)
    }

    /// `RemoveDeadLoop`: a loop whose body is just a `break` goes. A break
    /// out of it replaces its results by the values it carries; one naming
    /// an outer loop replaces the loop and the rest of the block. Either
    /// way the body runs once, entered with the loop's operands, so each
    /// argument is replaced by its operand, as inlining the body block with
    /// them does.
    fn remove_dead_loop(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::Loop {
            label,
            operands,
            args,
            results,
            body,
        } = &*block.instrs[index]
        else {
            return false;
        };
        let MirBlock {
            instrs,
            term:
                term @ MirTerm::Break {
                    label: target,
                    values,
                },
        } = &**body
        else {
            return false;
        };
        if !instrs.is_empty() {
            return false;
        }
        for (arg, operand) in args.iter().zip(operands) {
            self.replaced.insert(arg.0, *operand);
        }
        if target.is_none() || target == label {
            for (result, value) in results.iter().zip(values) {
                self.replaced.insert(result.0, *value);
            }
            block.instrs.remove(index);
        } else {
            let term = term.clone();
            let tail = block.instrs.split_off(index);
            self.erase_ops(&tail);
            block.term = term;
        }
        self.counts.dead_loops += 1;
        true
    }

    /// `RemoveUnusedLoopResults`: a loop result nothing reads goes, with
    /// its operand of every `break` that leaves the loop.
    fn remove_unused_loop_results(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::Loop {
            label,
            results,
            body,
            ..
        } = &mut *block.instrs[index]
        else {
            return false;
        };
        let unused: Vec<bool> = results
            .iter()
            .map(|result| {
                self.reads.get(result.0 as usize) == Some(&0)
                    && !self.replaced.contains_key(&result.0)
            })
            .collect();
        if !unused.contains(&true) {
            return false;
        }
        loop_breaks_mut(body, *label, &mut |values, _| {
            if values.len() == unused.len() {
                let mut at = 0;
                values.retain(|_| {
                    at += 1;
                    !unused[at - 1]
                });
            }
        });
        let mut at = 0;
        results.retain(|result| {
            at += 1;
            if unused[at - 1] {
                self.erased.insert(result.0);
            }
            !unused[at - 1]
        });
        self.counts.unused_loop_results += 1;
        true
    }

    /// `RemoveUnusedLoopArgs`: a loop argument nothing reads goes, with its
    /// operand and its value in every `continue` that resumes the loop.
    fn remove_unused_loop_args(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::Loop {
            label,
            operands,
            args,
            body,
            ..
        } = &mut *block.instrs[index]
        else {
            return false;
        };
        let unused: Vec<bool> = args
            .iter()
            .map(|arg| {
                self.reads.get(arg.0 as usize) == Some(&0) && !self.replaced.contains_key(&arg.0)
            })
            .collect();
        if !unused.contains(&true) || operands.len() != unused.len() {
            return false;
        }
        let keep = |values: &mut Vec<Reg>| {
            let mut at = 0;
            values.retain(|_| {
                at += 1;
                !unused[at - 1]
            });
        };
        loop_continues_mut(body, *label, &mut |values, _| {
            if values.len() == unused.len() {
                keep(values);
            }
        });
        keep(operands);
        let mut at = 0;
        args.retain(|arg| {
            at += 1;
            if unused[at - 1] {
                self.erased.insert(arg.0);
            }
            !unused[at - 1]
        });
        self.counts.unused_loop_args += 1;
        true
    }

    /// A `try` result nothing reads goes, with its operand of the
    /// `try.yield` of every region that completes the `try`: each handler,
    /// and the `else` or, without one, the body. The pin's cleaned `try`
    /// carries no value its caller does not read, as an `if` and a loop do
    /// not (`RemoveUnusedResults`, `RemoveUnusedLoopResults`).
    fn remove_unused_try_results(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::Try {
            results,
            body,
            handlers,
            orelse,
            ..
        } = &mut *block.instrs[index]
        else {
            return false;
        };
        let unused = self.unused(results);
        if !unused.contains(&true) {
            return false;
        }
        let completing = handlers
            .iter_mut()
            .map(|handler| &mut handler.block)
            .chain(Some(orelse.as_deref_mut().unwrap_or(&mut **body)));
        for region in completing {
            if let MirTerm::TryYield(values) = &mut region.term
                && values.len() == unused.len()
            {
                retain_used(values, &unused);
            }
        }
        for (result, unused) in results.iter().zip(&unused) {
            if *unused {
                self.erased.insert(result.0);
            }
        }
        retain_used(results, &unused);
        self.counts.unused_try_results += 1;
        true
    }

    /// A `try` handler's or `else`'s argument nothing reads goes, with its
    /// value of every `try.raise` naming the handler, or of the body's
    /// `try.yield` entering the `else`, as `RemoveUnusedLoopArgs` removes
    /// a loop's.
    fn remove_unused_try_args(&mut self, block: &mut MirBlock, index: usize) -> bool {
        let MirInstr::Try {
            label,
            body,
            handlers,
            else_args,
            orelse,
            ..
        } = &mut *block.instrs[index]
        else {
            return false;
        };
        let mut changed = false;
        for (at, handler) in handlers.iter_mut().enumerate() {
            let unused = self.unused(&handler.args);
            if !unused.contains(&true) {
                continue;
            }
            try_raises_mut(body, *label, &mut |raised, values| {
                if raised as usize == at && values.len() == unused.len() {
                    retain_used(values, &unused);
                }
            });
            self.erase_unused(&mut handler.args, &unused);
            changed = true;
        }
        let unused = self.unused(else_args);
        if orelse.is_some() && unused.contains(&true) {
            if let MirTerm::TryYield(values) = &mut body.term
                && values.len() == unused.len()
            {
                retain_used(values, &unused);
            }
            self.erase_unused(else_args, &unused);
            changed = true;
        }
        if changed {
            self.counts.unused_try_args += 1;
        }
        changed
    }

    /// Which of `registers` nothing reads and no rewrite replaced.
    fn unused(&self, registers: &[Reg]) -> Vec<bool> {
        registers
            .iter()
            .map(|reg| {
                self.reads.get(reg.0 as usize) == Some(&0) && !self.replaced.contains_key(&reg.0)
            })
            .collect()
    }

    /// Remove from `registers`, region arguments, each `unused` marks,
    /// which then no op defines.
    fn erase_unused(&mut self, registers: &mut Vec<Reg>, unused: &[bool]) {
        for (reg, unused) in registers.iter().zip(unused) {
            if *unused {
                self.erased.insert(reg.0);
            }
        }
        retain_used(registers, unused);
    }

    /// `ComptimeIfOp::canonicalize`. A `comptime if` without results whose
    /// regions are bare `comptime.yield`s goes, as does one whose regions
    /// are bare yields or `break`s when a `break` follows it
    /// (`checkTrivialBlocks`). Otherwise a single condition that is a
    /// constant `Bool` hoists the live arm's instructions before the op,
    /// stopping at a `comptime for`, which declares a parameter. A live arm
    /// left a bare yield replaces the op by its values; one left a bare
    /// `unreachable`, `return`, `break`, `continue`, or `raise` replaces the
    /// op and the rest of the block, as `replaceOpWithRegion` does; otherwise
    /// the dead arm becomes one `unreachable` block and the op stays, a
    /// parameter scope. A dead arm another pass already purged (the
    /// parametric splice's) still lets the live arm hoist.
    fn canonicalize_comptime_if(&mut self, block: &mut MirBlock, index: usize) -> bool {
        if trivial_comptime_if(block, index) {
            let removed = block.instrs.remove(index);
            self.erase_ops(std::slice::from_ref(&removed));
            self.counts.comptime_ifs += 1;
            return true;
        }
        let MirInstr::ComptimeIf {
            results,
            values,
            arms,
            orelse,
        } = &mut *block.instrs[index]
        else {
            return false;
        };
        let [Const::Bool(value)] = values.as_slice() else {
            return false;
        };
        let value = *value;
        let (live, dead) = if value {
            (&mut arms[0], &mut **orelse)
        } else {
            (&mut **orelse, &mut arms[0])
        };
        let stop = live
            .instrs
            .iter()
            .position(|instruction| matches!(&**instruction, MirInstr::ComptimeFor { .. }))
            .unwrap_or(live.instrs.len());
        let replaces = live.instrs.is_empty() && replaces_comptime_if(&live.term);
        // A purged dead arm with nothing left to hoist is the kept scope.
        if dead.instrs.is_empty()
            && matches!(dead.term, MirTerm::Unreachable)
            && stop == 0
            && !replaces
        {
            return false;
        }
        let hoisted: Vec<MirOp> = live.instrs.drain(..stop).collect();
        let bare = live.instrs.is_empty();
        let live_term = live.term.clone();
        let results = results.clone();
        let count = hoisted.len();
        block.instrs.splice(index..index, hoisted);
        let index = index + count;
        match live_term {
            MirTerm::ComptimeYield(values) if bare => {
                let removed = block.instrs.remove(index);
                for (result, value) in results.iter().zip(values) {
                    self.replaced.insert(result.0, value);
                }
                self.erase_ops(std::slice::from_ref(&removed));
            }
            term if bare && replaces_comptime_if(&term) => {
                let tail = block.instrs.split_off(index);
                self.erase_ops(&tail);
                block.term = term;
            }
            _ => {
                if let MirInstr::ComptimeIf { arms, orelse, .. } = &mut *block.instrs[index] {
                    let dead = if value { &mut **orelse } else { &mut arms[0] };
                    let purged = std::mem::replace(
                        dead,
                        MirBlock {
                            instrs: Vec::new(),
                            term: MirTerm::Unreachable,
                        },
                    );
                    self.erase_ops(&purged.instrs);
                }
            }
        }
        self.counts.comptime_ifs += 1;
        true
    }

    /// `replaceOpWithRegion`: splice the block of `region` at `index`.
    /// A `yield` replaces `results` by its values; any other terminator
    /// ends `block`, whose rest (already removed by the caller when it
    /// differs) goes.
    fn replace_with_region(
        &mut self,
        block: &mut MirBlock,
        index: usize,
        results: &[Reg],
        region: MirBlock,
    ) -> bool {
        let MirBlock { instrs, term } = region;
        match term {
            MirTerm::Yield(values) | MirTerm::ComptimeYield(values) => {
                for (result, value) in results.iter().zip(values) {
                    self.replaced.insert(result.0, value);
                }
                block.instrs.splice(index..index, instrs);
            }
            term => {
                let tail = block.instrs.split_off(index);
                self.erase_ops(&tail);
                block.instrs.extend(instrs);
                block.term = term;
            }
        }
        self.counts.static_conditions += 1;
        true
    }

    /// Record the results `instructions` and their regions define as
    /// erased.
    fn erase_ops(&mut self, instructions: &[MirOp]) {
        for instruction in instructions {
            erased_results(instruction, self.erased);
        }
    }

    /// [`Self::erase_ops`] over a dropped elif's regions, and its arguments
    /// with them.
    fn erase_elif(&mut self, elif: &MirElif) {
        let args = elif.cond_args.iter().chain(&elif.then_args);
        self.erased.extend(args.map(|arg| arg.0));
        self.erase_ops(&elif.cond.instrs);
        self.erase_ops(&elif.then.instrs);
    }
}

/// Whether the `if` at `index` of `block`, on `cond`, is the error region
/// of a raising instruction before it, whose flag `cond` is.
fn error_region(block: &MirBlock, index: usize, cond: Reg) -> bool {
    block.instrs[..index].iter().any(|instruction| {
        instruction
            .raise_edge()
            .is_some_and(|raises| raises.flag == cond)
    })
}

/// Whether a bare live arm ending in `term` replaces its `comptime if`:
/// a yield by its values, an exit with the rest of the block.
const fn replaces_comptime_if(term: &MirTerm) -> bool {
    matches!(
        term,
        MirTerm::ComptimeYield(_)
            | MirTerm::Unreachable
            | MirTerm::Return(_)
            | MirTerm::Break { .. }
            | MirTerm::Continue { .. }
            | MirTerm::TryRaise { .. }
            | MirTerm::ErrorReturn
    )
}

/// `checkTrivialBlocks`: the `comptime if` at `index` has no results,
/// and each region is a bare `comptime.yield` (or `break`, when a
/// `break` follows the op).
fn trivial_comptime_if(block: &MirBlock, index: usize) -> bool {
    let MirInstr::ComptimeIf {
        results,
        arms,
        orelse,
        ..
    } = &*block.instrs[index]
    else {
        return false;
    };
    if !results.is_empty() {
        return false;
    }
    let mut all_yield = true;
    for region in arms.iter().chain(std::iter::once(&**orelse)) {
        if !region.instrs.is_empty() {
            return false;
        }
        match &region.term {
            MirTerm::ComptimeYield(values) if values.is_empty() => {}
            MirTerm::Break { values, .. } if values.is_empty() => all_yield = false,
            _ => return false,
        }
    }
    all_yield || (index + 1 == block.instrs.len() && matches!(block.term, MirTerm::Break { .. }))
}

/// The exit a body arm ends in: its kind, its label, and its operands.
fn exit_of(term: &MirTerm) -> Option<(ExitKind, Option<LoopLabel>, Vec<Reg>)> {
    match term {
        MirTerm::Return(value) => Some((ExitKind::Return, None, value.iter().copied().collect())),
        MirTerm::Break { label, values } => Some((ExitKind::Break, *label, values.clone())),
        MirTerm::Continue { label, values } => Some((ExitKind::Continue, *label, values.clone())),
        _ => None,
    }
}

/// `findParentTermOp` from the terminator `term` of the block holding the
/// `if` being rewritten: a `return` or `break` is the exit, and a `yield`
/// climbs to the enclosing `if`, which must have no elifs and end its
/// block, its results remapped to the yielded values.
fn climb(term: &MirTerm, enclosing: &[Enclosing]) -> Option<(MirTerm, Vec<Reg>)> {
    match term {
        MirTerm::Return(value) => Some((term.clone(), value.iter().copied().collect())),
        MirTerm::Break { values, .. } => Some((term.clone(), values.clone())),
        MirTerm::Yield(values) => {
            let (parent, outer) = enclosing.split_last()?;
            if parent.has_elifs || !parent.last {
                return None;
            }
            let (found, mut operands) = climb(&parent.term, outer)?;
            for operand in &mut operands {
                if let Some(at) = parent.results.iter().position(|result| result == operand) {
                    *operand = *values.get(at)?;
                }
            }
            Some((found, operands))
        }
        _ => None,
    }
}

/// An `if`'s body regions: `then`, each elif's `then`, and `orelse`.
fn body_regions<'a>(
    then: &'a MirBlock,
    elifs: &'a [MirElif],
    orelse: &'a MirBlock,
) -> Vec<&'a MirBlock> {
    std::iter::once(then)
        .chain(elifs.iter().map(|elif| &elif.then))
        .chain(std::iter::once(orelse))
        .collect()
}

/// [`body_regions`], mutably.
fn body_regions_mut<'a>(
    then: &'a mut MirBlock,
    elifs: &'a mut [MirElif],
    orelse: &'a mut MirBlock,
) -> Vec<&'a mut MirBlock> {
    std::iter::once(then)
        .chain(elifs.iter_mut().map(|elif| &mut elif.then))
        .chain(std::iter::once(orelse))
        .collect()
}

/// The condition an elif condition region yields when the region is
/// trivial: it holds only its `if.elifcond.yield`, carrying no values, the
/// shape MLIR's folder leaves once it materializes the region's constants
/// at the body's entry.
const fn trivial_condition(region: &MirBlock) -> Option<Reg> {
    match region {
        MirBlock {
            instrs,
            term: MirTerm::ElifCond { cond, values },
        } if values.is_empty() && instrs.is_empty() => Some(*cond),
        _ => None,
    }
}

/// The values an `if` arm yields when the arm holds only its `yield`, of
/// `count` values.
const fn yield_only_arm(region: &MirBlock, count: usize) -> Option<&[Reg]> {
    match region {
        MirBlock {
            instrs,
            term: MirTerm::Yield(values),
        } if instrs.is_empty() && values.len() == count => Some(values.as_slice()),
        _ => None,
    }
}

/// The parts of an `if`.
struct IfParts {
    results: Vec<Reg>,
    then: MirBlock,
    elifs: Vec<MirElif>,
    else_args: Vec<Reg>,
    orelse: MirBlock,
}

/// Remove the `if` at `index` of `block` and return its parts; any other
/// instruction stays.
fn take_if(block: &mut MirBlock, index: usize) -> Option<IfParts> {
    let op = block.instrs.remove(index);
    match op.instr {
        MirInstr::If {
            results,
            then,
            elifs,
            else_args,
            orelse,
            ..
        } => Some(IfParts {
            results,
            then: *then,
            elifs,
            else_args,
            orelse: *orelse,
        }),
        other => {
            block.instrs.insert(index, MirOp::new(other, op.loc));
            None
        }
    }
}

/// Collect the registers of `block`, at any depth, defined once by a
/// `const bool`, a constant one-lane `bool` storage, or a `struct.create`
/// of a `Bool` over such storage.
fn bool_constants(block: &MirBlock, definitions: &[u32], out: &mut HashMap<u32, bool>) {
    for instruction in &block.instrs {
        let known = match &**instruction {
            MirInstr::Const {
                dest,
                k: Const::Bool(value),
            } => Some((dest, *value)),
            MirInstr::Const {
                dest,
                k:
                    Const::Value(mojito_types::ct::CtValue::Simd {
                        dtype: mojito_ast::ast::Dtype::Bool,
                        lanes,
                    }),
            } => match lanes.as_slice() {
                [mojito_types::ct::CtLane::Bool(value)] => Some((dest, *value)),
                _ => None,
            },
            MirInstr::MakeStruct { dest, fields } => match fields.as_slice() {
                [field] => out.get(&field.0).map(|value| (dest, *value)),
                _ => None,
            },
            _ => None,
        };
        if let Some((dest, value)) = known
            && definitions.get(dest.0 as usize) == Some(&1)
        {
            out.insert(dest.0, value);
        }
        for region in instruction_regions(instruction) {
            bool_constants(region, definitions, out);
        }
    }
}

/// Whether some instruction or terminator of `block`, at any depth, reads
/// `reg`.
fn reads_register(block: &mut MirBlock, reg: Reg) -> bool {
    for instruction in &mut block.instrs {
        if instruction_read_regs_mut(instruction)
            .iter()
            .any(|read| **read == reg)
        {
            return true;
        }
        if instruction_regions_mut(instruction)
            .into_iter()
            .any(|region| reads_register(region, reg))
        {
            return true;
        }
    }
    terminator_regs(&block.term).contains(&reg)
}

/// Remove the elements of `values` at the ascending positions `at` and
/// return them in order.
fn take_positions(values: &mut Vec<Reg>, at: &[usize]) -> Vec<Reg> {
    let mut taken = Vec::with_capacity(at.len());
    let mut position = 0;
    values.retain(|value| {
        let keep = !at.contains(&position);
        if !keep {
            taken.push(*value);
        }
        position += 1;
        keep
    });
    taken
}

/// Keep the entries of `values` that `unused` does not mark, position by
/// position.
fn retain_used(values: &mut Vec<Reg>, unused: &[bool]) {
    let mut at = 0;
    values.retain(|_| {
        at += 1;
        !unused[at - 1]
    });
}
