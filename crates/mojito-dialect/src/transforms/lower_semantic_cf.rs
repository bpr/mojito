//! `lower-semantic-cf`: upstream's `LowerSemanticCF`
//! (`lib/LowerLIT/LowerSemanticCF.cpp`) over a module's `kgen.generator`s.
//!
//! It is the first pass of upstream's `buildCheckLITPipeline`, ahead of
//! `CheckLifetimes`. Of that pass Mojito ports `lowerTryFinally`, which
//! copies each `lit.try`'s `finally` onto every path leaving the op, and then
//! what `lowerBlock` does to the ops no path reaches ([`lower_block`]).
//!
//! An arm of an `hlcf.if` or an `hlcf.comptime_if` its constant condition
//! never takes, and a case of an `hlcf.match` no earlier case goes on to,
//! becomes one `hlcf.unreachable`. So `while True`'s exit goes, and the code after a
//! region op control never leaves, such as a loop nothing breaks from, is
//! erased for an `hlcf.unreachable` too. A handler no raise enters stays, as
//! does an arm of an `hlcf.comptime_if` on a condition still a parameter,
//! which the elaborator selects.
//! Upstream also warns of the code it erases; Mojito does not (R1242).
//!
//! Each `lit.try` is lowered after every `lit.try` it holds, the ones in
//! its `finally` included, as `lowerBlock` lowers them post-order, so the
//! `finally` of an inner `try` stands before an exit ahead of the outer
//! one's. A non-trivial `finally` ([`TryOp::has_trivial_finally`]) is
//! copied, without its terminator, before each terminator of the `try`,
//! `except`, and `else` regions, at any depth, whose parent node is a
//! proper ancestor of the op, then before the `lit.try_yield` ending each
//! `except` region and the `else` region. Before an `hlcf.return`, the
//! copy goes ahead of the run of `lit.ownership_use` ops ending the block,
//! which keep a loop's iterators alive through the return (R828). When
//! the `finally` ends in an exit, that exit is copied in place of the
//! terminator, after that run, and the replaced terminator is erased; a
//! value it returned is left to `check-lifetimes`, as upstream leaves it
//! to `CheckLifetimes`. Every `finally` region is then one
//! `hlcf.unreachable` block, which is all a `kgen.func`'s may hold.
//!
//! The first copy keeps the names of the values the `finally` defined;
//! each later copy names its values after fresh registers past the
//! function's last, as upstream's `IRMapping` makes fresh values, and the
//! error slots a copied `lit.try` names follow them. Upstream also renames
//! the parameter declarations of each later copy (`mangle`); Mojito's
//! keep their names (R3395).

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::value::Value;

use crate::export::{ops_defined_values, value_register};
use crate::fold::defined_by;
use crate::hlcf::interfaces::parent_node;
use crate::hlcf::ops::{
    ComptimeForOp, ComptimeIfOp, IfElifCondYieldOp, IfOp, LoopOp, MatchOp, ReturnOp, UnreachableOp,
    new_op,
};
use crate::import::register_name;
use crate::kgen::constant::{ParamConstantOp, constant_bool, export_constant};
use crate::kgen::ops::GeneratorOp;
use crate::lit::ops::{
    ELSE_REGION, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp, TryYieldOp,
};
use crate::lit::ownership::OwnershipUseOp;
use crate::rewriter::{
    named_register_bound, only_terminates, region_block, region_blocks, terminator, truth,
};
use crate::transforms::check_lifetimes::region_walk::{frame_exit, normal_terminator};
use crate::types::ExportContext;
use crate::value::Const;
use crate::{rename_error_slots, rewriter::nested_ops};

/// The pass's name, upstream's `LowerSemanticCF`'s argument.
pub const PASS_NAME: &str = "lower-semantic-cf";

/// [`lower_semantic_cf`] as a pass over a `builtin.module`.
pub struct LowerSemanticCfPass;

impl Pass for LowerSemanticCfPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(lower_semantic_cf(ctx, module));
        Ok(result)
    }
}

/// Copy the `finally` of each `lit.try` of every `kgen.generator` of
/// `module` onto the paths leaving it, then erase what no path reaches.
///
/// The copies are upstream's `lowerTryFinally`'s, which leave the `finally`
/// region empty. Returns whether the module changed.
pub fn lower_semantic_cf(ctx: &mut Context, module: ModuleOp) -> bool {
    let generators: Vec<Ptr<Operation>> = region_blocks(ctx, module.get_operation())
        .into_iter()
        .flat_map(|block| block.deref(ctx).iter(ctx).collect::<Vec<_>>())
        .filter(|&op| Operation::is_op::<GeneratorOp>(op, ctx))
        .collect();
    let mut changed = false;
    for generator in generators {
        let mut tries = Vec::new();
        for block in region_blocks(ctx, generator) {
            post_order_tries(ctx, block, &mut tries);
        }
        let mut next = named_register_bound(ctx, generator);
        for try_op in tries {
            changed |= lower_try_finally(ctx, try_op, &mut next);
        }
        for block in region_blocks(ctx, generator) {
            lower_block(ctx, block, &mut changed);
        }
    }
    changed
}

/// Upstream's `lowerTryFinally` over `try_op`: copy its `finally` before
/// each terminator leaving it, naming each copy's values but the first's
/// after the registers from `next` on, and leave its `finally` region one
/// `hlcf.unreachable` block. Whether it changed the op.
fn lower_try_finally(ctx: &mut Context, try_op: TryOp, next: &mut Option<u32>) -> bool {
    if !try_op.has_finally(ctx) {
        return false;
    }
    let op = try_op.get_operation();
    let finally = region_block(ctx, op, FINALLY_REGION);
    if !try_op.has_trivial_finally(ctx) {
        let handlers = (0..try_op.handlers(ctx)).map(|index| FIRST_HANDLER_REGION + index);
        let parts: Vec<usize> = std::iter::once(TRY_REGION)
            .chain(handlers.clone())
            .chain([ELSE_REGION])
            .collect();
        let mut exits: Vec<Ptr<Operation>> = parts
            .iter()
            .flat_map(|&index| region_ops(ctx, op, index))
            .filter(|&candidate| {
                parent_node(ctx, candidate).is_some_and(|node| is_proper_ancestor(ctx, node, op))
            })
            .collect();
        exits.extend(
            handlers
                .chain([ELSE_REGION])
                .map(|index| terminator(ctx, region_block(ctx, op, index)))
                .filter(|&last| Operation::is_op::<TryYieldOp>(last, ctx)),
        );
        for (count, exit) in exits.into_iter().enumerate() {
            let copies = paste_finally(ctx, finally, exit);
            if count > 0
                && let Some(next) = next.as_mut()
            {
                rename_copy(ctx, &copies, next);
            }
        }
    }
    mark_unreachable(ctx, finally, None, op);
    true
}

/// How control leaves a block, upstream's `CodeEffects`.
#[derive(Default)]
struct CodeEffects {
    /// Whether it falls off the block's end.
    falls_through: bool,
    /// The region ops it leaves to, each with whether to its resume set (a
    /// loop's `continue`, a `match`'s next case) or past it ([`frame_exit`]).
    exits: HashSet<(Ptr<Operation>, bool)>,
}

/// Upstream's `lowerBlock` over the ops `block` holds once each `finally` is
/// copied: lower its region ops, and erase what follows the first that
/// control does not leave.
fn lower_block(ctx: &mut Context, block: Ptr<BasicBlock>, changed: &mut bool) -> CodeEffects {
    let mut effects = CodeEffects::default();
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    for op in ops {
        if !lower_region_op(ctx, op, &mut effects, changed) {
            let next = op.deref(ctx).get_next();
            if next.is_some_and(|next| !Operation::is_op::<UnreachableOp>(next, ctx)) {
                mark_unreachable(ctx, block, next, op);
                *changed = true;
            }
            return effects;
        }
    }
    let last = terminator(ctx, block);
    if let Some(resume) = frame_exit(ctx, last) {
        effects
            .exits
            .extend(parent_node(ctx, last).map(|node| (node, resume)));
    }
    effects.falls_through = normal_terminator(ctx, last);
    effects
}

/// Lower the regions of `op`, adding how they leave to the ops around it to
/// `effects`. Whether control goes on past `op`: always when it holds no
/// region control enters.
fn lower_region_op(
    ctx: &mut Context,
    op: Ptr<Operation>,
    effects: &mut CodeEffects,
    changed: &mut bool,
) -> bool {
    let regions = op.deref(ctx).num_regions();
    let mut lower = |ctx: &mut Context, index: usize| -> bool {
        let block = region_block(ctx, op, index);
        let region = lower_block(ctx, block, changed);
        effects.exits.extend(region.exits);
        region.falls_through
    };
    if let Some(if_op) = Operation::get_op::<IfOp>(op, ctx) {
        let mut dead = Vec::new();
        let falls_through = lower_if(ctx, if_op, &mut dead, &mut lower);
        for region in dead {
            *changed |= mark_region_dead(ctx, op, region);
        }
        return falls_through;
    }
    if Operation::is_op::<LoopOp>(op, ctx) || Operation::is_op::<ComptimeForOp>(op, ctx) {
        lower(ctx, 0);
        effects.exits.remove(&(op, true));
        let breaks = effects.exits.remove(&(op, false));
        return breaks || Operation::is_op::<ComptimeForOp>(op, ctx);
    }
    if Operation::is_op::<MatchOp>(op, ctx) {
        // The first case is always entered, and a later one, or the `else`
        // (region 0), when the case before it may go on to it.
        let mut next_live = true;
        let mut completes = false;
        for case in 1..regions {
            if next_live {
                let block = region_block(ctx, op, case);
                let mut region = lower_block(ctx, block, changed);
                next_live = region.exits.remove(&(op, true));
                completes |= region.exits.remove(&(op, false));
                effects.exits.extend(region.exits);
            } else {
                *changed |= mark_region_dead(ctx, op, case);
            }
        }
        if next_live {
            let block = region_block(ctx, op, 0);
            let region = lower_block(ctx, block, changed);
            effects.exits.extend(region.exits);
            return completes || region.falls_through;
        }
        *changed |= mark_region_dead(ctx, op, 0);
        return completes;
    }
    if Operation::is_op::<TryOp>(op, ctx) {
        let body = lower(ctx, TRY_REGION);
        let orelse = lower(ctx, ELSE_REGION);
        return (FIRST_HANDLER_REGION..regions).fold(body && orelse, |falls, handler| {
            lower(ctx, handler) || falls
        });
    }
    if let Some(if_op) = Operation::get_op::<ComptimeIfOp>(op, ctx) {
        // Every arm is entered up to the first whose condition is a constant
        // `True`, but those of a constant `False`.
        let conds = if_op.conds(ctx).unwrap_or_default();
        let conds = conds.iter().map(|cond| constant_bool(ctx, cond));
        let mut next_live = true;
        let live: Vec<bool> = conds
            .chain([None])
            .map(|cond| {
                let live = next_live && cond != Some(false);
                next_live &= cond != Some(true);
                live
            })
            .collect();
        let mut falls_through = false;
        for arm in (0..regions).filter(|&arm| live[arm]) {
            falls_through |= lower(ctx, arm);
        }
        for arm in (0..regions).filter(|&arm| !live[arm]) {
            *changed |= mark_region_dead(ctx, op, arm);
        }
        return falls_through;
    }
    true
}

/// Upstream's `lowerIfOp`: lower each region of `if_op` by `lower`, but those
/// a constant condition never takes, which go to `dead`. Whether control goes
/// on past it.
fn lower_if(
    ctx: &mut Context,
    if_op: IfOp,
    dead: &mut Vec<usize>,
    lower: &mut dyn FnMut(&mut Context, usize) -> bool,
) -> bool {
    let op = if_op.get_operation();
    let mut falls_through = false;
    // The condition of step `k` selects its arm, region 0 or `2k + 1`, or
    // goes on to the next step; the `else` is region 1.
    let condition = op.deref(ctx).get_operand(0);
    let mut taken = constant_condition(ctx, condition);
    if taken == Some(false) {
        dead.push(0);
    } else {
        falls_through |= lower(ctx, 0);
    }
    let mut next_live = taken != Some(true);
    for elif in 1..=if_op.elifs(ctx) {
        let (condition, arm) = (2 * elif, 2 * elif + 1);
        if !next_live {
            dead.extend([condition, arm]);
            continue;
        }
        lower(ctx, condition);
        let last = terminator(ctx, region_block(ctx, op, condition));
        taken = Operation::is_op::<IfElifCondYieldOp>(last, ctx)
            .then(|| last.deref(ctx).get_operand(0))
            .and_then(|condition| constant_condition(ctx, condition));
        if taken == Some(false) {
            dead.push(arm);
            continue;
        }
        next_live = taken != Some(true);
        falls_through |= lower(ctx, arm);
    }
    if next_live {
        falls_through |= lower(ctx, 1);
    } else {
        dead.push(1);
    }
    falls_through
}

/// What an `hlcf.if`'s condition `value` always is, as `m_Constant` matches a
/// materialized constant.
fn constant_condition(ctx: &Context, value: Value) -> Option<bool> {
    let constant = defined_by::<ParamConstantOp>(ctx, value)?.constant(ctx)?;
    let constant = export_constant(ctx, &ExportContext::default(), &constant).ok()?;
    match constant.as_closed_param() {
        Some(value) => truth(&Const::Value(value)),
        None => truth(&constant),
    }
}

/// Upstream's `markRegionDeadDueToConstantCond`: leave region `index` of `op`
/// one `hlcf.unreachable`. Whether it was not that already.
fn mark_region_dead(ctx: &mut Context, op: Ptr<Operation>, index: usize) -> bool {
    let block = region_block(ctx, op, index);
    let dead = only_terminates(ctx, block)
        && Operation::is_op::<UnreachableOp>(terminator(ctx, block), ctx);
    if !dead {
        mark_unreachable(ctx, block, None, op);
    }
    !dead
}

/// Erase the ops of `block` from `first` on, every one for `None`, and end it
/// in an `hlcf.unreachable` at the location of `at`.
fn mark_unreachable(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    first: Option<Ptr<Operation>>,
    at: Ptr<Operation>,
) {
    let ops: Vec<Ptr<Operation>> = block
        .deref(ctx)
        .iter(ctx)
        .skip_while(|op| first.is_some_and(|first| first != *op))
        .collect();
    for op in ops.into_iter().rev() {
        Operation::erase(op, ctx);
    }
    let unreachable = new_op::<UnreachableOp>(ctx, Vec::new(), Vec::new(), 0).get_operation();
    let location = at.deref(ctx).loc().clone();
    unreachable.deref_mut(ctx).set_loc(location);
    unreachable.insert_at_back(block, ctx);
}

/// Paste a copy of `finally`'s ops before the terminator `exit`, or before
/// the run of `lit.ownership_use` ops ending its block when it is an
/// `hlcf.return`; when `finally` ends in an exit, a copy of it replaces
/// `exit`. The ops the copy made.
fn paste_finally(
    ctx: &mut Context,
    finally: Ptr<BasicBlock>,
    exit: Ptr<Operation>,
) -> Vec<Ptr<Operation>> {
    let at = if Operation::is_op::<ReturnOp>(exit, ctx) {
        keep_alive_run(ctx, exit)
    } else {
        exit
    };
    let ending = terminator(ctx, finally);
    let ops: Vec<Ptr<Operation>> = finally
        .deref(ctx)
        .iter(ctx)
        .filter(|&op| op != ending)
        .collect();
    let mut map = IrMapping::new();
    let mut rewriter = IRRewriter::<DummyListener>::default();
    let mut copies = Vec::with_capacity(ops.len());
    for op in ops {
        let copy = clone_operation(op, ctx, &mut rewriter, &mut map);
        copy.insert_before(ctx, at);
        copies.push(copy);
    }
    if !Operation::is_op::<TryYieldOp>(ending, ctx) {
        let copy = clone_operation(ending, ctx, &mut rewriter, &mut map);
        copy.insert_before(ctx, exit);
        copies.push(copy);
        Operation::erase(exit, ctx);
    }
    copies
}

/// Name each value `copies` define after a fresh register from `next` on,
/// and make the error slots they name follow.
fn rename_copy(ctx: &Context, copies: &[Ptr<Operation>], next: &mut u32) {
    let mut renamed = HashMap::new();
    for value in ops_defined_values(ctx, copies) {
        let Ok(old) = value_register(ctx, value) else {
            continue;
        };
        let fresh = *renamed.entry(old).or_insert_with(|| {
            *next += 1;
            *next - 1
        });
        value.set_name(ctx, Some(register_name(fresh)));
    }
    rename_error_slots(ctx, copies, &renamed);
}

/// The first of the `lit.ownership_use` ops ending the block of the
/// terminator `exit` right before it, or `exit` when none does.
fn keep_alive_run(ctx: &Context, exit: Ptr<Operation>) -> Ptr<Operation> {
    let mut first = exit;
    while let Some(previous) = first.deref(ctx).get_prev()
        && Operation::is_op::<OwnershipUseOp>(previous, ctx)
    {
        first = previous;
    }
    first
}

/// Every `lit.try` in `block`, at any depth, each after those it holds.
fn post_order_tries(ctx: &Context, block: Ptr<BasicBlock>, tries: &mut Vec<TryOp>) {
    for op in block.deref(ctx).iter(ctx) {
        for inner in region_blocks(ctx, op) {
            post_order_tries(ctx, inner, tries);
        }
        tries.extend(Operation::get_op::<TryOp>(op, ctx));
    }
}

/// Every op in region `index` of `op`, at any depth, each before those it
/// holds.
fn region_ops(ctx: &Context, op: Ptr<Operation>, index: usize) -> Vec<Ptr<Operation>> {
    let block = region_block(ctx, op, index);
    block
        .deref(ctx)
        .iter(ctx)
        .flat_map(|inner| std::iter::once(inner).chain(nested_ops(ctx, inner)))
        .collect()
}

/// Whether `ancestor` holds `op` in one of its regions, at any depth.
fn is_proper_ancestor(ctx: &Context, ancestor: Ptr<Operation>, op: Ptr<Operation>) -> bool {
    let mut parent = op.deref(ctx).get_parent_op(ctx);
    while let Some(current) = parent {
        if current == ancestor {
            return true;
        }
        parent = current.deref(ctx).get_parent_op(ctx);
    }
    false
}
