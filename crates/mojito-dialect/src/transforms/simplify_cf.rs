//! `simplify-cf`: upstream's `SimplifyCF` (`lib/Transforms/SimplifyCF.cpp`),
//! which its `AutomaticInline` function pipeline runs first on each
//! `kgen.func`.
//!
//! It removes the structured control flow inlining leaves behind, in
//! upstream's three steps:
//!
//! - **Trivial loops** (`tryRemovingLoop`). One preorder walk counts, for
//!   each `hlcf.loop`, the `hlcf.break`s and `hlcf.continue`s that resolve
//!   to it ([`parent_node`]). Then, in reverse preorder, a loop whose body
//!   ends in its one `break` is replaced by its body, the body's arguments
//!   by the loop's operands and the loop's results by the break's values; a
//!   loop nothing jumps to is replaced by its body too, whose terminator
//!   then ends the enclosing block, and what followed the loop goes.
//! - **Trivial `try`s** (`removeTrivialTry`). A `lit.try` no
//!   `lit.try_raise` in its `try` region names is replaced, in reverse
//!   preorder, by its `try` region and, when that ends in `lit.try_yield`,
//!   its `else` region, the yield's values standing for the `else`'s
//!   arguments, and the `else`'s yield's for the op's results; a part that
//!   leaves instead ends the enclosing block. In a module for the lowering,
//!   which names the error slots alone, a removed `try`'s slot is then
//!   named no longer ([`forget_removed_slots`]), so the passes after it
//!   still read the function as one for the lowering.
//! - **Implied conditions** (`propagateImpliedCondition`). After an
//!   `hlcf.if` whose condition no `kgen.param_constant` defines and whose
//!   `then` region cannot fall through (it ends in `hlcf.return`,
//!   `lit.try_raise`, `lit.error_return`, `hlcf.break`, `hlcf.continue`, or
//!   `hlcf.unreachable`), the condition is `false` wherever the `if`'s
//!   block reads it later; with no elifs and an `else` region that cannot
//!   fall through, it is `true`. `canonicalize` then folds what reads it.
//!
//! The walks are those of MIR's pass of the name, so the two leave the same
//! program.
//!
//! [`fold_inlined_scopes`] is the first step alone, over the scopes an
//! inliner before elaboration leaves: upstream's inliners fold each
//! single-exit scope `inlineRegion` reports (`foldTrivialLoop`).

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::utils::table::{HMap, HSet};
use pliron::value::Value;

use mojito_common::timing;
use mojito_mir::mir::Const;

use super::callees::Callees;
use super::run_folding;
use super::trivial_types::TrivialTypes;
use crate::fold::{FoldAdaptor, defined_by};
use crate::hlcf::interfaces::{parent_node, region_index_holding};
use crate::hlcf::ops::{
    BreakOp, ContinueOp, INLINED_CF_SCOPE, IfOp, LoopOp, ReturnOp, UnreachableOp, label,
};
use crate::kgen::constant::ParamConstantOp;
use crate::lit::ops::{ELSE_REGION, ErrorReturnOp, TRY_REGION, TryOp, TryRaiseOp, TryYieldOp};
use crate::rewriter::{
    PatternRewriter, arguments, erase_ops_after, forget_removed_slots, nested_ops, operands,
    ops_after, region_block, region_blocks, replace_results, terminator,
};

/// The pass's name, upstream's flag spelling.
pub const PASS_NAME: &str = "simplify-cf";

/// `simplify-cf` over one function op of a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SimplifyCfPass;

impl Pass for SimplifyCfPass {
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
            Ok(simplify_cf(ctx, op, types, callees))
        })
    }
}

/// Fold into its block each loop of `function` labeled `inlined_cf_scope`
/// whose one jump is the `break` ending it; returns whether one went.
///
/// This is MIR's `fold_inlined_scopes`: `tryRemovingLoop` over the
/// single-exit scopes a splice leaves alone.
pub fn fold_inlined_scopes(ctx: &mut Context, function: Ptr<Operation>) -> bool {
    let census = Census::of(ctx, function);
    census.remove_loops(ctx, function, true) > 0
}

/// Remove the trivial loops and `try`s of `function` and propagate the
/// conditions its `if`s imply; returns whether any of these applied.
fn simplify_cf(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    callees: &Callees,
) -> bool {
    let constants = |_: &Context, _: Value| None;
    // The rewriter numbers what it makes after every register the function
    // holds before the removals, as MIR's pass never reuses a register.
    let mut rewriter =
        PatternRewriter::new(ctx, function, FoldAdaptor::new(types, callees, &constants));
    let census = Census::of(ctx, function);
    let erased_loops = census.remove_loops(ctx, function, false);
    let erased_tries = census.remove_tries(ctx, function);
    if erased_tries > 0 && !rewriter.names_values() {
        forget_removed_slots(ctx, function);
    }
    let mut implication = Implication {
        rewriter: &mut rewriter,
        implied: 0,
    };
    implication.walk(ctx, region_block(ctx, function, 0));
    let implied = implication.implied;
    timing::count("erased_loops", erased_loops as u64);
    timing::count("erased_tries", erased_tries as u64);
    timing::count("implied_conditions", implied as u64);
    erased_loops + erased_tries + implied > 0
}

/// Whether a region ending in `term` cannot fall through to its op's end:
/// it returns, raises, leaves or resumes a loop, or never ends.
fn exits_early(ctx: &Context, term: Ptr<Operation>) -> bool {
    Operation::is_op::<ReturnOp>(term, ctx)
        || Operation::is_op::<TryRaiseOp>(term, ctx)
        || Operation::is_op::<ErrorReturnOp>(term, ctx)
        || Operation::is_op::<BreakOp>(term, ctx)
        || Operation::is_op::<ContinueOp>(term, ctx)
        || Operation::is_op::<UnreachableOp>(term, ctx)
}

/// Replace `op` by the ops of `block`, one of its regions' blocks, but its
/// terminator `term`, which then ends the block holding `op`: what followed
/// `op` goes, and `op` with it.
fn end_block_with(ctx: &mut Context, op: Ptr<Operation>, block: Ptr<BasicBlock>) {
    let term = terminator(ctx, block);
    move_before(ctx, block, op);
    erase_ops_after(ctx, op);
    term.unlink(ctx);
    term.insert_after(ctx, op);
}

/// Move every op of `block` but its terminator before `op`.
fn move_before(ctx: &Context, block: Ptr<BasicBlock>, op: Ptr<Operation>) {
    let term = terminator(ctx, block);
    let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
    for inner in ops.into_iter().filter(|inner| *inner != term) {
        inner.unlink(ctx);
        inner.insert_before(ctx, op);
    }
}

/// Upstream's `walkPreorder`: the jumps that resolve to each loop and the
/// `try`s a raise keeps.
struct Census {
    /// For each loop, the `break`s and `continue`s that resolve to it.
    jumps: HMap<Ptr<Operation>, usize>,
    /// The `try`s a raise in their `try` region names.
    raised: HSet<Ptr<Operation>>,
}

impl Census {
    fn of(ctx: &Context, function: Ptr<Operation>) -> Self {
        let mut census = Self {
            jumps: HMap::default(),
            raised: HSet::default(),
        };
        for op in nested_ops(ctx, function) {
            if Operation::is_op::<BreakOp>(op, ctx) || Operation::is_op::<ContinueOp>(op, ctx) {
                if let Some(target) = parent_node(ctx, op) {
                    *census.jumps.entry(target).or_default() += 1;
                }
            } else if Operation::is_op::<TryRaiseOp>(op, ctx)
                && let Some(target) = parent_node(ctx, op)
                && region_index_holding(ctx, op, target) == Some(TRY_REGION)
            {
                census.raised.insert(target);
            }
        }
        census
    }

    /// `tryRemovingLoop` over every loop of `function`, in reverse preorder,
    /// so that a removal moves only what the walk has already visited, of
    /// the single-exit inlined call scopes alone when `inlined_scopes`
    /// holds; returns how many went.
    fn remove_loops(
        &self,
        ctx: &mut Context,
        function: Ptr<Operation>,
        inlined_scopes: bool,
    ) -> usize {
        let loops: Vec<_> = nested_ops(ctx, function)
            .into_iter()
            .filter(|op| Operation::is_op::<LoopOp>(*op, ctx))
            .collect();
        let mut erased = 0;
        for op in loops.into_iter().rev() {
            if self.try_removing_loop(ctx, op, inlined_scopes) {
                erased += 1;
            }
        }
        erased
    }

    /// Replace the loop `op` by its body when its one jump is the `break`
    /// ending it, or when nothing jumps to it, and only in the first case
    /// and when it is labeled `inlined_cf_scope` if `inlined_scopes` holds;
    /// returns whether it was.
    fn try_removing_loop(
        &self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        inlined_scopes: bool,
    ) -> bool {
        let count = self.jumps.get(&op).copied().unwrap_or(0);
        let body = region_block(ctx, op, 0);
        let term = terminator(ctx, body);
        let single_break = count == 1
            && Operation::is_op::<BreakOp>(term, ctx)
            && label(ctx, term).is_none_or(|named| label(ctx, op) == Some(named));
        let inlined = label(ctx, op).as_deref() == Some(INLINED_CF_SCOPE);
        if inlined_scopes && !(inlined && single_break) || !single_break && count != 0 {
            return false;
        }
        for (argument, operand) in arguments(ctx, body).into_iter().zip(operands(ctx, op)) {
            argument.replace_all_uses_with(ctx, &operand);
        }
        if single_break {
            move_before(ctx, body, op);
            replace_results(ctx, op, &operands(ctx, term));
        } else {
            end_block_with(ctx, op, body);
        }
        Operation::erase(op, ctx);
        true
    }

    /// `removeTrivialTry` over every `try` of `function` no raise names, in
    /// reverse preorder; returns how many went.
    fn remove_tries(&self, ctx: &mut Context, function: Ptr<Operation>) -> usize {
        let tries: Vec<_> = nested_ops(ctx, function)
            .into_iter()
            .filter(|op| Operation::is_op::<TryOp>(*op, ctx) && !self.raised.contains(op))
            .collect();
        let count = tries.len();
        for op in tries.into_iter().rev() {
            remove_trivial_try(ctx, op);
        }
        count
    }
}

/// Replace the `try` `op` by its `try` region and, when that completes, its
/// `else` region: each `lit.try_yield`'s values replace the `else`'s
/// arguments or the op's results.
fn remove_trivial_try(ctx: &mut Context, op: Ptr<Operation>) {
    let parts = [TRY_REGION, ELSE_REGION].map(|index| region_block(ctx, op, index));
    for (part, next) in parts.into_iter().zip([Some(parts[1]), None]) {
        let term = terminator(ctx, part);
        if !Operation::is_op::<TryYieldOp>(term, ctx) {
            end_block_with(ctx, op, part);
            break;
        }
        move_before(ctx, part, op);
        let values = operands(ctx, term);
        match next {
            Some(next) => {
                for (argument, value) in arguments(ctx, next).into_iter().zip(&values) {
                    argument.replace_all_uses_with(ctx, value);
                }
            }
            None => replace_results(ctx, op, &values),
        }
    }
    Operation::erase(op, ctx);
}

/// The implied-condition walk.
struct Implication<'r, 'a> {
    rewriter: &'r mut PatternRewriter<'a>,
    implied: usize,
}

impl Implication<'_, '_> {
    /// `propagateImpliedCondition` over every `if` of `block`, in
    /// postorder.
    fn walk(&mut self, ctx: &mut Context, block: Ptr<BasicBlock>) {
        let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
        for op in ops {
            for inner in region_blocks(ctx, op) {
                self.walk(ctx, inner);
            }
            if let Some((cond, value)) = Self::implied_value(ctx, op) {
                self.imply(ctx, op, cond, value);
            }
        }
    }

    /// The condition of the `if` `op` and the value it implies after it, if
    /// any.
    fn implied_value(ctx: &Context, op: Ptr<Operation>) -> Option<(Value, bool)> {
        let if_op = Operation::get_op::<IfOp>(op, ctx)?;
        let cond = op.deref(ctx).get_operand(0);
        if defined_by::<ParamConstantOp>(ctx, cond).is_some() {
            return None;
        }
        let ends_early = |index| exits_early(ctx, terminator(ctx, region_block(ctx, op, index)));
        if ends_early(0) {
            Some((cond, false))
        } else if if_op.elifs(ctx) == 0 && ends_early(1) {
            Some((cond, true))
        } else {
            None
        }
    }

    /// Replace the reads of `cond` after the `if` `op` in its block, at any
    /// depth, by a constant of `value` made before the `if`.
    fn imply(&mut self, ctx: &mut Context, op: Ptr<Operation>, cond: Value, value: bool) {
        let tail: HSet<Ptr<Operation>> = ops_after(ctx, op).into_iter().collect();
        let after = |ctx: &Context, user: Ptr<Operation>| {
            std::iter::successors(Some(user), |inner| inner.deref(ctx).get_parent_op(ctx))
                .any(|ancestor| tail.contains(&ancestor))
        };
        let read = cond.uses(ctx).iter().any(|use_| after(ctx, use_.user_op()));
        if !read {
            return;
        }
        let Some(constant) = self
            .rewriter
            .constant_before(ctx, op, &Const::Bool(value), cond)
        else {
            return;
        };
        cond.replace_some_uses_with(ctx, |ctx, use_| after(ctx, use_.user_op()), &constant);
        self.implied += 1;
    }
}
