//! Upstream HLCF's `CFGAnalysis` (`Analysis/CFG.cpp`): the control-flow
//! edges of a function's region tree, from each node's entry targets and
//! each terminator's branch targets, with no operand known.

use pliron::context::{Context, Ptr};
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::utils::table::HMap;

use super::interfaces::{ControlFlowNode, ControlFlowTerminator, parent_node};
use crate::rewriter::nested_ops;

/// A place control reaches in a node, upstream's `CFGNode`: the start of
/// region `index` of `node`, or after `node` (`None`).
pub type CfgNode = (Ptr<Operation>, Option<usize>);

/// The edges of one function's control-flow tree.
#[derive(Default)]
pub struct CfgAnalysis {
    /// The ops that branch to each place: the node itself for an entry
    /// target, else a terminator. Every node and each of its regions has a
    /// list, though it be empty.
    pub predecessors: HMap<CfgNode, Vec<Ptr<Operation>>>,
    /// The places each node and terminator branches to.
    pub successors: HMap<Ptr<Operation>, Vec<CfgNode>>,
}

impl CfgAnalysis {
    /// The edges beneath `op`. A terminator whose node is not a
    /// control-flow node, as a return's function is not, has none.
    pub fn new(ctx: &Context, op: Ptr<Operation>) -> Self {
        let mut analysis = Self::default();
        for inner in nested_ops(ctx, op) {
            let dynamic = Operation::get_op_dyn(inner, ctx);
            if let Some(node) = op_cast::<dyn ControlFlowNode>(dynamic.as_ref()) {
                analysis.predecessors.entry((inner, None)).or_default();
                for index in 0..inner.deref(ctx).num_regions() {
                    analysis
                        .predecessors
                        .entry((inner, Some(index)))
                        .or_default();
                }
                let targets = node.entry_targets(ctx, &[]);
                analysis.add(inner, inner, targets.iter().map(|target| target.region));
            } else if let Some(terminator) = op_cast::<dyn ControlFlowTerminator>(dynamic.as_ref())
            {
                let Some(node) = parent_node(ctx, inner).filter(|node| {
                    op_cast::<dyn ControlFlowNode>(Operation::get_op_dyn(*node, ctx).as_ref())
                        .is_some()
                }) else {
                    continue;
                };
                let targets = terminator.branch_targets(ctx, &[]);
                analysis.add(inner, node, targets.iter().map(|target| target.region));
            }
        }
        analysis
    }

    /// The ops that branch to `place`.
    pub fn predecessors_of(&self, place: CfgNode) -> &[Ptr<Operation>] {
        self.predecessors.get(&place).map_or(&[], Vec::as_slice)
    }

    /// Record the edges from `source` to the places `regions` of `node`.
    fn add(
        &mut self,
        source: Ptr<Operation>,
        node: Ptr<Operation>,
        regions: impl Iterator<Item = Option<usize>>,
    ) {
        let successors: Vec<CfgNode> = regions.map(|region| (node, region)).collect();
        for successor in &successors {
            self.predecessors
                .entry(*successor)
                .or_default()
                .push(source);
        }
        self.successors.insert(source, successors);
    }
}
