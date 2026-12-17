//! The walk that applies the patterns of the region ops.
//!
//! MLIR's greedy driver takes an op off a worklist and tries its patterns by
//! benefit. This walk tries them in MIR's order, over each block's ops
//! innermost regions first, and again until a whole walk changes nothing, so
//! the two copies of the pass make the same registers in the same order.

use std::collections::BTreeMap;

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::operation::Operation;

use mojito_common::timing;

use super::patterns::{CONDITION_PATTERNS, SELECT_PATTERNS};
use crate::hlcf::canonicalizers::{
    COMPTIME_IF_PATTERNS, IF_PATTERNS, LOOP_PATTERNS, STATIC_IF_PATTERNS,
};
use crate::hlcf::ops::{ComptimeIfOp, IfOp, LoopOp};
use crate::lit::canonicalizers::TRY_PATTERNS;
use crate::lit::ops::TryOp;
use crate::rewriter::{Pattern, PatternRewriter, region_blocks};

/// How many times each pattern has rewritten an op.
#[derive(Debug, Default)]
pub struct RegionPatterns(BTreeMap<&'static str, usize>);

impl RegionPatterns {
    /// Apply the patterns to the region ops of `function` until none
    /// applies; returns how many did.
    pub fn apply(
        &mut self,
        ctx: &mut Context,
        rewriter: &mut PatternRewriter<'_>,
        function: Ptr<Operation>,
    ) -> usize {
        let mut applied = 0;
        loop {
            let before = applied;
            for block in region_blocks(ctx, function) {
                applied += self.apply_in(ctx, rewriter, block);
            }
            if applied == before {
                return applied;
            }
        }
    }

    /// Count each pattern under its `--timings` counter.
    pub fn report(&self) {
        for (name, _) in [
            STATIC_IF_PATTERNS,
            CONDITION_PATTERNS,
            IF_PATTERNS,
            SELECT_PATTERNS,
            LOOP_PATTERNS,
            TRY_PATTERNS,
            COMPTIME_IF_PATTERNS,
        ]
        .into_iter()
        .flatten()
        {
            timing::count(name, self.0.get(name).copied().unwrap_or(0) as u64);
        }
    }

    /// Apply the patterns once to the regions `block`'s ops hold, then at
    /// each op of `block` until none applies; returns how many did.
    fn apply_in(
        &mut self,
        ctx: &mut Context,
        rewriter: &mut PatternRewriter<'_>,
        block: Ptr<BasicBlock>,
    ) -> usize {
        let mut applied = 0;
        let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
        for op in ops {
            for inner in region_blocks(ctx, op) {
                applied += self.apply_in(ctx, rewriter, inner);
            }
        }
        let mut next = block.deref(ctx).get_head();
        while let Some(op) = next {
            // A rewrite may erase the op, and puts what it makes after the
            // one before it.
            let before = op.deref(ctx).get_prev();
            next = if self.rewrite(ctx, rewriter, op) {
                applied += 1;
                before.map_or_else(
                    || block.deref(ctx).get_head(),
                    |before| before.deref(ctx).get_next(),
                )
            } else {
                op.deref(ctx).get_next()
            };
        }
        applied
    }

    /// Apply the first pattern that matches `op`; returns whether one did.
    fn rewrite(
        &mut self,
        ctx: &mut Context,
        rewriter: &mut PatternRewriter<'_>,
        op: Ptr<Operation>,
    ) -> bool {
        for (name, pattern) in patterns(ctx, op).iter().copied().flatten() {
            if pattern(rewriter, ctx, op) {
                *self.0.entry(name).or_default() += 1;
                return true;
            }
        }
        false
    }
}

/// The patterns that may match `op`, in order.
fn patterns(ctx: &Context, op: Ptr<Operation>) -> &'static [&'static [Pattern]] {
    if Operation::is_op::<IfOp>(op, ctx) {
        &[
            STATIC_IF_PATTERNS,
            CONDITION_PATTERNS,
            IF_PATTERNS,
            SELECT_PATTERNS,
        ]
    } else if Operation::is_op::<LoopOp>(op, ctx) {
        &[LOOP_PATTERNS]
    } else if Operation::is_op::<TryOp>(op, ctx) {
        &[TRY_PATTERNS]
    } else if Operation::is_op::<ComptimeIfOp>(op, ctx) {
        &[COMPTIME_IF_PATTERNS]
    } else {
        &[]
    }
}
