//! `lower-semantic-cf`: upstream's `LowerSemanticCF`
//! (`lib/LowerLIT/LowerSemanticCF.cpp`) over a module's `kgen.generator`s.
//!
//! It is the first pass of upstream's `buildCheckLITPipeline`, ahead of
//! `CheckLifetimes`. Of that pass Mojito ports `lowerTryFinally`, which
//! copies each `lit.try`'s `finally` onto every path leaving the op.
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

use std::collections::HashMap;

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

use crate::export::{ops_defined_values, value_register};
use crate::hlcf::interfaces::parent_node;
use crate::hlcf::ops::{ReturnOp, UnreachableOp, new_op};
use crate::import::register_name;
use crate::kgen::ops::GeneratorOp;
use crate::lit::ops::{
    ELSE_REGION, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp, TryYieldOp,
};
use crate::lit::ownership::OwnershipUseOp;
use crate::rewriter::{named_register_bound, region_block, region_blocks, terminator};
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
/// `module` onto the paths leaving it, as upstream's `lowerTryFinally`
/// does, and empty its region. Whether it changed the module.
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
    let ops: Vec<Ptr<Operation>> = finally.deref(ctx).iter(ctx).collect();
    for op in ops.into_iter().rev() {
        Operation::erase(op, ctx);
    }
    let unreachable = new_op::<UnreachableOp>(ctx, Vec::new(), Vec::new(), 0).get_operation();
    let location = op.deref(ctx).loc().clone();
    unreachable.deref_mut(ctx).set_loc(location);
    unreachable.insert_at_back(finally, ctx);
    true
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
