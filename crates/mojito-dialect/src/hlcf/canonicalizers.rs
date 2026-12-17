//! The canonicalization patterns of the `hlcf` region ops, upstream's
//! `HLCFOpsCanonicalizers.cpp`.
//!
//! Each matches one op and rewrites it, and returns whether it did.
//! [`IF_PATTERNS`], [`LOOP_PATTERNS`], and [`COMPTIME_IF_PATTERNS`] list
//! them, as upstream's `getCanonicalizationPatterns` do, each under its
//! `--timings` counter, in the order MIR's `canonicalize` tries them.
//!
//! [`remove_unused_elif_operands`] alone is none of upstream's: no pattern
//! there drops a value an elif's condition carries on.

use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::Typed;
use pliron::value::Value;

use super::interfaces::parent_node;
use super::ops::{
    BreakOp, ComptimeForOp, ComptimeIfOp, ComptimeYieldOp, ContinueOp, IfElifCondYieldOp, IfOp,
    ReturnOp, UnreachableOp, YieldOp, label, set_label,
};
use crate::kgen::constant::constant_bool;
use crate::lit::ops::{ErrorReturnOp, TryRaiseOp};
use crate::rewriter::{
    Pattern, PatternRewriter, arguments, erase_ops_after, nested_ops, only_terminates,
    operand_types, operands, ops_after, region_block, remove_arguments, remove_operands,
    remove_results, replace_results, replace_with_region, results, terminator, unused,
};

/// The patterns of an `hlcf.if` whose condition is known, which upstream
/// tries first (`benefit` 10).
pub const STATIC_IF_PATTERNS: &[Pattern] =
    &[("removed_static_conditions", remove_static_condition)];

/// The other patterns of `hlcf.if`.
pub const IF_PATTERNS: &[Pattern] = &[
    ("hoisted_unconditional_exits", hoist_unconditional_return),
    ("hoisted_conditional_returns", hoist_conditional_return),
    ("hoisted_yield_results", hoist_yield_results),
    ("removed_unused_results", remove_unused_results),
    ("removed_unused_elif_operands", remove_unused_elif_operands),
];

/// The patterns of `hlcf.loop`.
pub const LOOP_PATTERNS: &[Pattern] = &[
    ("removed_dead_loops", remove_dead_loop),
    ("removed_unused_loop_results", remove_unused_loop_results),
    ("removed_unused_loop_args", remove_unused_loop_args),
];

/// `hlcf.comptime_if`'s one, `ComptimeIfOp::canonicalize`.
pub const COMPTIME_IF_PATTERNS: &[Pattern] = &[("folded_comptime_ifs", canonicalize_comptime_if)];

/// The exit an `if` arm ends in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exit {
    Return,
    Break,
    Continue,
}

/// The exit `term` is, and the loop it names.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ExitTarget {
    exit: Exit,
    label: Option<String>,
}

impl ExitTarget {
    fn of(ctx: &Context, term: Ptr<Operation>) -> Option<Self> {
        let exit = if Operation::is_op::<ReturnOp>(term, ctx) {
            Exit::Return
        } else if Operation::is_op::<BreakOp>(term, ctx) {
            Exit::Break
        } else if Operation::is_op::<ContinueOp>(term, ctx) {
            Exit::Continue
        } else {
            return None;
        };
        Some(Self {
            exit,
            label: label(ctx, term),
        })
    }

    /// Put the exit, carrying `values`, after `op`, the last op of its
    /// block.
    fn create_after(
        self,
        ctx: &mut Context,
        rewriter: &PatternRewriter<'_>,
        op: Ptr<Operation>,
        values: Vec<Value>,
    ) {
        let term = match self.exit {
            Exit::Return => rewriter.terminator::<ReturnOp>(ctx, op, values),
            Exit::Break => rewriter.terminator::<BreakOp>(ctx, op, values),
            Exit::Continue => rewriter.terminator::<ContinueOp>(ctx, op, values),
        };
        set_label(ctx, term, self.label);
        term.insert_after(ctx, op);
    }
}

/// `RemoveStaticCondition`: an `if` on a constant becomes the arm it takes.
///
/// A false condition skips each elif whose condition is trivial and false,
/// takes the first trivial and true one's arm or else the `else`, and makes
/// the first elif of any other condition the `if`'s
/// ([`promote_elif_arm`]).
fn remove_static_condition(
    rewriter: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let cond = op.deref(ctx).get_operand(0);
    let Some(taken) = rewriter.constant_bool(ctx, cond) else {
        return false;
    };
    if taken {
        replace_with_region(ctx, op, region_block(ctx, op, 0));
        return true;
    }
    for index in elif_conditions(ctx, op) {
        let Some(cond) = trivial_elif_condition(ctx, op, index) else {
            return false;
        };
        match rewriter.constant_bool(ctx, cond) {
            Some(false) => {}
            Some(true) => {
                replace_with_region(ctx, op, region_block(ctx, op, index + 1));
                return true;
            }
            None => {
                promote_elif_arm(ctx, op, index, cond);
                return true;
            }
        }
    }
    replace_with_region(ctx, op, region_block(ctx, op, 1));
    true
}

/// `HoistUnconditionalReturn`, for each exit: when every arm ends in the
/// same one, carrying the same types, the arms yield what it carries, and
/// one exit after the `if` carries its results. The ops after the `if` go.
fn hoist_unconditional_return(
    rewriter: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let terms = body_terminators(ctx, op);
    let Some(target) = ExitTarget::of(ctx, terms[0]) else {
        return false;
    };
    let types = operand_types(ctx, terms[0]);
    let alike = terms.iter().all(|term| {
        ExitTarget::of(ctx, *term).as_ref() == Some(&target) && operand_types(ctx, *term) == types
    });
    if !alike {
        return false;
    }
    let like = operands(ctx, terms[0]).first().copied();
    erase_ops_after(ctx, op);
    for term in terms {
        let values = operands(ctx, term);
        rewriter.yield_instead(ctx, term, values);
    }
    let values = rewriter.new_results(ctx, op, &types, like);
    target.create_after(ctx, rewriter, op, values);
    true
}

/// `HoistConditionalReturn`: when one arm yields and the others `return`, or
/// `break` to one loop, the ops after the `if` move into the arm that
/// yields, and one exit after the `if` carries what every arm now yields.
fn hoist_conditional_return(
    rewriter: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let (yields, exits): (Vec<_>, Vec<_>) = body_terminators(ctx, op)
        .into_iter()
        .partition(|term| Operation::is_op::<YieldOp>(*term, ctx));
    let ([yielding], [sample, ..]) = (yields.as_slice(), exits.as_slice()) else {
        return false;
    };
    let (yielding, sample) = (*yielding, *sample);
    let Some(target) = ExitTarget::of(ctx, sample) else {
        return false;
    };
    let alike = target.exit != Exit::Continue
        && exits
            .iter()
            .all(|term| ExitTarget::of(ctx, *term).as_ref() == Some(&target));
    let block = op.deref(ctx).get_parent_block();
    let Some(block_term) = block.filter(|_| alike).map(|block| terminator(ctx, block)) else {
        return false;
    };
    let Some((parent, mut values)) = parent_exit(ctx, block_term) else {
        return false;
    };
    let types = operand_types(ctx, sample);
    if ExitTarget::of(ctx, parent).as_ref() != Some(&target) || operand_types(ctx, parent) != types
    {
        return false;
    }
    let yielded = operands(ctx, yielding);
    remap(&mut values, &results(ctx, op), &yielded);
    let like = operands(ctx, sample).first().copied();
    for moved in ops_after(ctx, op) {
        if moved != block_term {
            moved.unlink(ctx);
            moved.insert_before(ctx, yielding);
        }
    }
    replace_results(ctx, op, &yielded);
    Operation::erase(block_term, ctx);
    rewriter.yield_instead(ctx, yielding, values);
    for exit in exits {
        let values = operands(ctx, exit);
        rewriter.yield_instead(ctx, exit, values);
    }
    let values = rewriter.new_results(ctx, op, &types, like);
    target.create_after(ctx, rewriter, op, values);
    true
}

/// `HoistYieldResults`: when each arm only yields, a result every arm gives
/// one value is that value, and one two arms give true and false is the
/// condition, when it has its type. An `if` left unread goes, but for one
/// whose elif condition computes anything.
fn hoist_yield_results(
    rewriter: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let yields: Option<Vec<Vec<Value>>> = body_indices(ctx, op)
        .into_iter()
        .map(|index| yielded_alone(ctx, op, index))
        .collect();
    let Some(yields) = yields else {
        return false;
    };
    let cond = op.deref(ctx).get_operand(0);
    let mut changed = false;
    for (at, result) in results(ctx, op).into_iter().enumerate() {
        if !result.is_used(ctx) {
            continue;
        }
        let is_condition = || {
            let [on_true, on_false] = yields.as_slice() else {
                return false;
            };
            result.get_type(ctx) == cond.get_type(ctx)
                && rewriter.constant_bool(ctx, on_true[at]) == Some(true)
                && rewriter.constant_bool(ctx, on_false[at]) == Some(false)
        };
        let first = yields[0][at];
        let value = if is_condition() {
            cond
        } else if yields.iter().all(|values| values[at] == first) {
            first
        } else {
            continue;
        };
        result.replace_all_uses_with(ctx, &value);
        changed = true;
    }
    let computes =
        elif_conditions(ctx, op).any(|index| !only_terminates(ctx, region_block(ctx, op, index)));
    if op.deref(ctx).has_use() || computes {
        return changed;
    }
    Operation::erase(op, ctx);
    true
}

/// `RemoveUnusedResults`: a result nothing reads goes, with what each arm
/// yields for it.
fn remove_unused_results(
    _: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let unused = unused(ctx, &results(ctx, op));
    if unused.is_empty() {
        return false;
    }
    for term in body_terminators(ctx, op) {
        if Operation::is_op::<YieldOp>(term, ctx) {
            remove_operands(ctx, term, &unused);
        }
    }
    remove_results(ctx, op, &unused);
    true
}

/// A value an elif's condition carries that neither the elif's arm nor the
/// region after it reads goes, with the argument it defines in each. The
/// region after the last elif is the `else`.
fn remove_unused_elif_operands(
    _: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let regions = op.deref(ctx).num_regions();
    let mut changed = false;
    for index in elif_conditions(ctx, op) {
        let term = terminator(ctx, region_block(ctx, op, index));
        if !Operation::is_op::<IfElifCondYieldOp>(term, ctx) {
            continue;
        }
        let next = if index + 2 == regions { 1 } else { index + 2 };
        let targets = [index + 1, next].map(|index| region_block(ctx, op, index));
        let [arm, after] = targets.map(|block| unused(ctx, &arguments(ctx, block)));
        let unused: Vec<usize> = arm.into_iter().filter(|at| after.contains(at)).collect();
        if unused.is_empty() {
            continue;
        }
        // The yield's first operand is the condition.
        let carried: Vec<usize> = unused.iter().map(|at| at + 1).collect();
        remove_operands(ctx, term, &carried);
        for block in targets {
            remove_arguments(ctx, block, &unused);
        }
        changed = true;
    }
    changed
}

/// `RemoveDeadLoop`: a loop whose body is an `hlcf.break` alone goes. A
/// break out of it gives its results their values, and one out of a loop
/// around it ends the block there.
fn remove_dead_loop(_: &mut PatternRewriter<'_>, ctx: &mut Context, op: Ptr<Operation>) -> bool {
    let body = region_block(ctx, op, 0);
    let term = terminator(ctx, body);
    if !only_terminates(ctx, body) || !Operation::is_op::<BreakOp>(term, ctx) {
        return false;
    }
    for (argument, operand) in arguments(ctx, body).into_iter().zip(operands(ctx, op)) {
        argument.replace_all_uses_with(ctx, &operand);
    }
    let target = label(ctx, term);
    if target.is_none() || target == label(ctx, op) {
        replace_results(ctx, op, &operands(ctx, term));
        Operation::erase(op, ctx);
    } else {
        replace_with_region(ctx, op, body);
    }
    true
}

/// `RemoveUnusedLoopResults`: a result nothing reads goes, with what each
/// `hlcf.break` out of the loop carries for it.
fn remove_unused_loop_results(
    _: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let unused = unused(ctx, &results(ctx, op));
    if unused.is_empty() {
        return false;
    }
    remove_exit_operands::<BreakOp>(ctx, op, &unused);
    remove_results(ctx, op, &unused);
    true
}

/// `RemoveUnusedLoopArgs`: an argument nothing reads goes, with its operand
/// and what each `hlcf.continue` of the loop carries for it.
fn remove_unused_loop_args(
    _: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let body = region_block(ctx, op, 0);
    let unused = unused(ctx, &arguments(ctx, body));
    if unused.is_empty() {
        return false;
    }
    remove_exit_operands::<ContinueOp>(ctx, op, &unused);
    remove_operands(ctx, op, &unused);
    remove_arguments(ctx, body, &unused);
    true
}

/// `ComptimeIfOp::canonicalize`: a trivial one goes ([`is_trivial`]), and
/// one on a constant hoists its live arm.
///
/// The arm's ops move before the op, up to an `hlcf.comptime_for`, which
/// declares a parameter the op scopes. An arm left its terminator alone
/// takes the op's place ([`replace_with_region`]). Otherwise the op stays,
/// its dead arm an `hlcf.unreachable`.
fn canonicalize_comptime_if(
    rewriter: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    if is_trivial(ctx, op) {
        Operation::erase(op, ctx);
        return true;
    }
    let conds = Operation::get_op::<ComptimeIfOp>(op, ctx).and_then(|op| op.conds(ctx));
    let Some(cond) = conds.as_deref().and_then(|conds| match conds {
        [cond] => constant_bool(ctx, cond),
        _ => None,
    }) else {
        return false;
    };
    let [live, dead] = [!cond, cond].map(|index| region_block(ctx, op, usize::from(index)));
    let live_term = terminator(ctx, live);
    let hoisted: Vec<_> = live
        .deref(ctx)
        .iter(ctx)
        .take_while(|inner| *inner != live_term && !Operation::is_op::<ComptimeForOp>(*inner, ctx))
        .collect();
    let purged = dead
        .deref(ctx)
        .get_head()
        .is_some_and(|head| Operation::is_op::<UnreachableOp>(head, ctx));
    let hoists = !hoisted.is_empty();
    for inner in hoisted {
        inner.unlink(ctx);
        inner.insert_before(ctx, op);
    }
    if only_terminates(ctx, live) && replaces_comptime_if(ctx, live_term) {
        replace_with_region(ctx, op, live);
        return true;
    }
    if purged {
        return hoists;
    }
    let unreachable = rewriter.terminator::<UnreachableOp>(ctx, op, Vec::new());
    let purged: Vec<_> = dead.deref(ctx).iter(ctx).collect();
    for inner in purged.into_iter().rev() {
        Operation::erase(inner, ctx);
    }
    unreachable.insert_at_back(dead, ctx);
    true
}

/// `promoteElifArmToIf`: an `if` on `cond`, which the elif condition in
/// region `index` yields, in place of `op`, with the elif's arm, the elifs
/// after it, and the `else`.
fn promote_elif_arm(ctx: &mut Context, op: Ptr<Operation>, index: usize, cond: Value) {
    let regions = op.deref(ctx).num_regions();
    let types = op.deref(ctx).result_types().collect();
    let promoted = IfOp::new(ctx, cond, types, (regions - index - 2) / 2).get_operation();
    let moved = [(index + 1, 0), (1, 1)]
        .into_iter()
        .chain((index + 2..regions).map(|from| (from, from - index)));
    for (from, to) in moved {
        let block = region_block(ctx, op, from);
        block.unlink(ctx);
        block.insert_at_back(promoted.deref(ctx).get_region(to), ctx);
    }
    let location = op.deref(ctx).loc().clone();
    promoted.deref_mut(ctx).set_loc(location);
    promoted.insert_before(ctx, op);
    let results = results(ctx, promoted);
    for (old, new) in op.deref(ctx).results().zip(&results) {
        new.set_name(ctx, old.given_name(ctx));
    }
    replace_results(ctx, op, &results);
    Operation::erase(op, ctx);
}

/// `findParentTermOp`: the `return` or `break` reached from `term`, the
/// terminator of a block, and what it carries when `term` does.
///
/// An `hlcf.yield` is followed out of its `if` when that has no elifs and
/// only its block's terminator follows it.
fn parent_exit(ctx: &Context, term: Ptr<Operation>) -> Option<(Ptr<Operation>, Vec<Value>)> {
    if Operation::is_op::<ReturnOp>(term, ctx) || Operation::is_op::<BreakOp>(term, ctx) {
        return Some((term, operands(ctx, term)));
    }
    if !Operation::is_op::<YieldOp>(term, ctx) {
        return None;
    }
    let parent = term.deref(ctx).get_parent_op(ctx)?;
    let outer = terminator(ctx, parent.deref(ctx).get_parent_block()?);
    let climbs = Operation::get_op::<IfOp>(parent, ctx).is_some_and(|op| op.elifs(ctx) == 0)
        && parent.deref(ctx).get_next() == Some(outer);
    let (exit, mut values) = climbs.then(|| parent_exit(ctx, outer)).flatten()?;
    remap(&mut values, &results(ctx, parent), &operands(ctx, term));
    Some((exit, values))
}

/// Replace each of `values` that is one of `results` by the one of `yielded`
/// at its position.
fn remap(values: &mut [Value], results: &[Value], yielded: &[Value]) {
    for value in values {
        if let Some(at) = results.iter().position(|result| result == value) {
            *value = yielded[at];
        }
    }
}

/// Remove what each `T`, an exit of the loop `op`, carries at `positions`.
fn remove_exit_operands<T: Op>(ctx: &Context, op: Ptr<Operation>, positions: &[usize]) {
    for exit in nested_ops(ctx, op) {
        if Operation::is_op::<T>(exit, ctx) && parent_node(ctx, exit) == Some(op) {
            remove_operands(ctx, exit, positions);
        }
    }
}

/// `checkTrivialBlocks`: whether the `hlcf.comptime_if` `op` has no results
/// and each of its arms is a bare yield, or, when an `hlcf.break` follows
/// it, a bare `hlcf.break`.
fn is_trivial(ctx: &Context, op: Ptr<Operation>) -> bool {
    let followed_by_break = || {
        let next = op.deref(ctx).get_next();
        next.is_some_and(|next| Operation::is_op::<BreakOp>(next, ctx))
    };
    op.deref(ctx).get_num_results() == 0
        && (0..op.deref(ctx).num_regions()).all(|index| {
            let block = region_block(ctx, op, index);
            let term = terminator(ctx, block);
            only_terminates(ctx, block)
                && term.deref(ctx).get_num_operands() == 0
                && (Operation::is_op::<ComptimeYieldOp>(term, ctx)
                    || Operation::is_op::<BreakOp>(term, ctx) && followed_by_break())
        })
}

/// Whether a live arm ending in `term` can take its `hlcf.comptime_if`'s
/// place: a yield by its values, an exit with the ops after the op.
fn replaces_comptime_if(ctx: &Context, term: Ptr<Operation>) -> bool {
    Operation::is_op::<ComptimeYieldOp>(term, ctx)
        || Operation::is_op::<UnreachableOp>(term, ctx)
        || Operation::is_op::<TryRaiseOp>(term, ctx)
        || Operation::is_op::<ErrorReturnOp>(term, ctx)
        || ExitTarget::of(ctx, term).is_some()
}

/// The indices of an `if`'s elif condition regions.
fn elif_conditions(ctx: &Context, op: Ptr<Operation>) -> impl Iterator<Item = usize> + use<> {
    (2..op.deref(ctx).num_regions()).step_by(2)
}

/// `getIfBodyRegions`: the indices of an `if`'s arms, the `else` last.
fn body_indices(ctx: &Context, op: Ptr<Operation>) -> Vec<usize> {
    let elifs = elif_conditions(ctx, op).map(|index| index + 1);
    std::iter::once(0).chain(elifs).chain([1]).collect()
}

/// The terminator of each of an `if`'s arms, the `else`'s last.
fn body_terminators(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    body_indices(ctx, op)
        .into_iter()
        .map(|index| terminator(ctx, region_block(ctx, op, index)))
        .collect()
}

/// The condition the elif condition in region `index` yields, when it holds
/// its terminator alone, carrying no values.
fn trivial_elif_condition(ctx: &Context, op: Ptr<Operation>, index: usize) -> Option<Value> {
    let block = region_block(ctx, op, index);
    let term = terminator(ctx, block);
    let [cond] = operands(ctx, term)[..] else {
        return None;
    };
    (only_terminates(ctx, block) && Operation::is_op::<IfElifCondYieldOp>(term, ctx))
        .then_some(cond)
}

/// What region `index` of an `if` yields, when it holds its `hlcf.yield`
/// alone.
pub fn yielded_alone(ctx: &Context, op: Ptr<Operation>, index: usize) -> Option<Vec<Value>> {
    let block = region_block(ctx, op, index);
    let term = terminator(ctx, block);
    (only_terminates(ctx, block) && Operation::is_op::<YieldOp>(term, ctx))
        .then(|| operands(ctx, term))
}
