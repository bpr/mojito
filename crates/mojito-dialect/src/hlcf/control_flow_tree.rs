//! Upstream HLCF's `ControlFlowTree` analysis
//! (`HLCFDialect/Analysis/ControlFlowTree.cpp`).
//!
//! It holds the control-flow nodes beneath a root node, and where each of
//! their branching terminators goes, resolved before anything rewrites
//! them.
//!
//! The tree is built pre-order: a node, then the terminators of its own
//! blocks, then each nested node in turn. `lower-control-flow` consumes
//! the targets in the same order. A terminator's targets are computed
//! here, while the nesting it reads (an `hlcf.match_next`'s next case, a
//! `lit.try_raise`'s handler) is still in place. Upstream's
//! `ControlFlowTreeAnalysis`, a cache of trees by root, is not ported:
//! only `lower-control-flow` asks for a tree.

use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{op_cast, op_impls};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::verify_err;

use super::interfaces::{
    ControlFlowNode, ControlFlowTarget, ControlFlowTerminator, ReturnLikeInterface, op_name,
};
use super::ops::UnreachableOp;

/// The control-flow tree rooted at one node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlFlowTree {
    /// The nodes, by their pre-order visit index.
    pub nodes: Vec<Ptr<Operation>>,
    /// Each branching terminator's node, by its index in `nodes`, and its
    /// branch targets, in the order the tree visits them. A return and
    /// `hlcf.unreachable` branch nowhere in the tree and have no entry.
    pub targets: Vec<(usize, Vec<ControlFlowTarget>)>,
}

impl ControlFlowTree {
    /// The tree rooted at the control-flow node `root`.
    ///
    /// # Errors
    ///
    /// A branching terminator no node on its path accepts as its parent,
    /// which the control-flow verifier also refuses.
    pub fn new(ctx: &Context, root: Ptr<Operation>) -> Result<Self> {
        let mut tree = Self {
            nodes: Vec::new(),
            targets: Vec::new(),
        };
        tree.build(ctx, root, &mut Vec::new())?;
        Ok(tree)
    }

    /// `buildTree`: push `node`, record the immediate terminators of its
    /// blocks against the nearest node on `stack` each belongs to, then
    /// visit each nested node.
    fn build(&mut self, ctx: &Context, node: Ptr<Operation>, stack: &mut Vec<usize>) -> Result<()> {
        stack.push(self.nodes.len());
        self.nodes.push(node);
        for region in node.deref(ctx).regions() {
            for block in region.deref(ctx).iter(ctx) {
                let Some(terminator) = block.deref(ctx).get_terminator(ctx) else {
                    continue;
                };
                let op = Operation::get_op_dyn(terminator, ctx);
                let Some(branching) = op_cast::<dyn ControlFlowTerminator>(op.as_ref()) else {
                    continue;
                };
                if op_impls::<dyn ReturnLikeInterface>(op.as_ref())
                    || Operation::is_op::<UnreachableOp>(terminator, ctx)
                {
                    continue;
                }
                let Some(parent) = stack
                    .iter()
                    .rev()
                    .copied()
                    .find(|id| branching.is_parent_node(ctx, self.nodes[*id]))
                else {
                    return verify_err!(
                        op.loc(ctx),
                        "`{}` is not nested within a suitable parent operation of `{}`",
                        op_name(ctx, terminator),
                        op_name(ctx, self.nodes[stack[0]])
                    );
                };
                self.targets
                    .push((parent, branching.branch_targets(ctx, &[])));
            }
        }
        for region in node.deref(ctx).regions() {
            for block in region.deref(ctx).iter(ctx) {
                for op in block.deref(ctx).iter(ctx) {
                    if op_impls::<dyn ControlFlowNode>(Operation::get_op_dyn(op, ctx).as_ref()) {
                        self.build(ctx, op, stack)?;
                    }
                }
            }
        }
        stack.pop();
        Ok(())
    }
}
