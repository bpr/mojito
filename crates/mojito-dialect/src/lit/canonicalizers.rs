//! The canonicalization patterns of `lit.try`.
//!
//! Upstream's op declares none. MIR's pass drops a value a `try` carries and
//! nothing reads, as one an `hlcf.loop` carries is dropped
//! ([`crate::hlcf::canonicalizers`]), and these do the same.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;

use super::ops::{ELSE_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryRaiseOp, TryYieldOp};
use crate::rewriter::{
    Pattern, PatternRewriter, arguments, nested_ops, region_block, remove_arguments,
    remove_operands, remove_results, results, terminator, unused,
};

/// The patterns of `lit.try`, in the order MIR's `canonicalize` tries them.
pub const TRY_PATTERNS: &[Pattern] = &[
    ("removed_unused_try_results", remove_unused_try_results),
    ("removed_unused_try_args", remove_unused_try_args),
];

/// A result nothing reads goes, with what the `else` and each handler yield
/// for it.
fn remove_unused_try_results(
    _: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let unused = unused(ctx, &results(ctx, op));
    if unused.is_empty() {
        return false;
    }
    let handlers = FIRST_HANDLER_REGION..op.deref(ctx).num_regions();
    for region in std::iter::once(ELSE_REGION).chain(handlers) {
        remove_yielded(ctx, op, region, &unused);
    }
    remove_results(ctx, op, &unused);
    true
}

/// An argument of a handler or of the `else` nothing reads goes, with what
/// each `lit.try_raise` to the handler, or the `try` region's
/// `lit.try_yield`, carries for it.
fn remove_unused_try_args(
    _: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let mut changed = false;
    let regions = op.deref(ctx).num_regions();
    for region in FIRST_HANDLER_REGION..regions {
        let handler = region_block(ctx, op, region);
        let unused = unused(ctx, &arguments(ctx, handler));
        if unused.is_empty() {
            continue;
        }
        let index = (region - FIRST_HANDLER_REGION) as u64;
        for raise in nested_ops(ctx, op) {
            let enters = Operation::get_op::<TryRaiseOp>(raise, ctx).is_some_and(|raise| {
                let matching = raise.matching_try(ctx);
                raise.handler(ctx) == Some(index)
                    && matching.is_some_and(|found| found.get_operation() == op)
            });
            if enters {
                remove_operands(ctx, raise, &unused);
            }
        }
        remove_arguments(ctx, handler, &unused);
        changed = true;
    }
    let orelse = region_block(ctx, op, ELSE_REGION);
    let unused = unused(ctx, &arguments(ctx, orelse));
    if !unused.is_empty() {
        remove_yielded(ctx, op, TRY_REGION, &unused);
        remove_arguments(ctx, orelse, &unused);
        changed = true;
    }
    changed
}

/// Remove what region `index` of `op` yields at `positions`, when it ends in
/// a `lit.try_yield`.
fn remove_yielded(ctx: &Context, op: Ptr<Operation>, index: usize, positions: &[usize]) {
    let term = terminator(ctx, region_block(ctx, op, index));
    if Operation::is_op::<TryYieldOp>(term, ctx) {
        remove_operands(ctx, term, positions);
    }
}
