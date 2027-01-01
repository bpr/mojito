//! The order `DestructorInsertion` meets the points of a body in, which is the
//! order it reports their faults in.
//!
//! A block is scanned from its last op back, and a region op's regions ahead of
//! the op itself. Which region comes first is the op's: a plain `hlcf.if` and
//! an `hlcf.comptime_if` scan their arms first to last (`checkIfLikeOp`), an
//! `hlcf.if` with `elif`s its `else`, then each `elif` last to first, then its
//! first arm (`checkIfOp`), an `hlcf.match` its `else`, then its cases last to
//! first (`checkMatchOp`), and a `lit.try` its handlers, its `else`, then its
//! body (`checkTryOp`). What one arm leaves for another's entry to end is known
//! once both are scanned, so an entry comes after the arms it joins.

use std::collections::HashMap;

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::operation::Operation;

use super::facts::place_step;
use super::region_walk::region_op;
use crate::hlcf::ops::{IfOp, MatchOp};
use crate::lit::ops::{ELSE_REGION, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp};
use crate::mojito::lifecycle::{DestroyOp, DropRegOp};
use crate::rewriter::indexed_region_blocks;

/// The rank of each op and each block's entry of one body in the scan's order.
pub(super) struct ScanOrder {
    ops: HashMap<Ptr<Operation>, usize>,
    entries: HashMap<Ptr<BasicBlock>, usize>,
    next: usize,
}

impl ScanOrder {
    /// The order of the body of the generator `function`.
    pub(super) fn of(ctx: &Context, function: Ptr<Operation>) -> Self {
        let mut order = Self {
            ops: HashMap::new(),
            entries: HashMap::new(),
            next: 0,
        };
        for (_, block) in indexed_region_blocks(ctx, function) {
            order.block(ctx, block);
            order.entry(block);
        }
        order
    }

    /// The rank of `op`.
    pub(super) fn op(&self, op: Ptr<Operation>) -> usize {
        self.ops.get(&op).copied().unwrap_or(self.next)
    }

    /// The rank of the entry of `block`.
    pub(super) fn block_entry(&self, block: Ptr<BasicBlock>) -> usize {
        self.entries.get(&block).copied().unwrap_or(self.next)
    }

    /// The rank of the placed death `op`: its block's entry where nothing but
    /// deaths and places' steps stands ahead of it, else its own.
    pub(super) fn death(&self, ctx: &Context, op: Ptr<Operation>) -> usize {
        let enters = |op: &Ptr<Operation>| {
            place_step(ctx, *op)
                || Operation::is_op::<DestroyOp>(*op, ctx)
                || Operation::is_op::<DropRegOp>(*op, ctx)
        };
        let mut ahead =
            std::iter::successors(op.deref(ctx).get_prev(), |op| op.deref(ctx).get_prev());
        match op.deref(ctx).get_parent_block() {
            Some(block) if ahead.all(|op| enters(&op)) => self.block_entry(block),
            _ => self.op(op),
        }
    }

    fn block(&mut self, ctx: &Context, block: Ptr<BasicBlock>) {
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        for op in ops.into_iter().rev() {
            if region_op(ctx, op) {
                self.regions(ctx, op);
            }
            self.ops.insert(op, self.next);
            self.next += 1;
        }
    }

    fn entry(&mut self, block: Ptr<BasicBlock>) {
        self.entries.insert(block, self.next);
        self.next += 1;
    }

    fn regions(&mut self, ctx: &Context, op: Ptr<Operation>) {
        let regions = indexed_region_blocks(ctx, op);
        let block = |index: usize| {
            (regions.iter())
                .find(|(region, _)| *region == index)
                .map(|(_, block)| *block)
        };
        let elifs = Operation::get_op::<IfOp>(op, ctx).map_or(0, |branch| branch.elifs(ctx));
        let count = op.deref(ctx).num_regions();
        let scanned: Vec<usize> = if elifs > 0 {
            let pairs = (1..=elifs).rev().flat_map(|elif| [2 * elif + 1, 2 * elif]);
            std::iter::once(1).chain(pairs).chain([0]).collect()
        } else if Operation::is_op::<MatchOp>(op, ctx) {
            std::iter::once(0).chain((1..count).rev()).collect()
        } else if Operation::is_op::<TryOp>(op, ctx) {
            (FIRST_HANDLER_REGION..count)
                .chain([ELSE_REGION, TRY_REGION, FINALLY_REGION])
                .collect()
        } else {
            (0..count).collect()
        };
        for block in scanned.into_iter().filter_map(block) {
            self.block(ctx, block);
        }
        for (_, block) in &regions {
            self.entry(*block);
        }
    }
}
