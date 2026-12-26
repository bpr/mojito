//! Upstream HLCF's control-flow interfaces (`HLCFInterfaces.td`) and the
//! function-level verifier that checks every edge they describe
//! (`HLCFInterfaces.cpp`).
//!
//! A region op is a [`ControlFlowNode`]: it says which of its regions
//! control enters first and what each region's arguments and its own
//! results are. A terminator is a [`ControlFlowTerminator`]: it says which
//! enclosing node it belongs to, which need not be its parent op (a
//! `break` leaves every region between it and its loop), and where it
//! branches in that node. [`verify_control_flow`], run from a
//! `kgen.generator`'s `FunctionLike` verifier, walks the tree with a scope
//! stack, resolves each terminator to its nearest valid node, and compares
//! the types along each edge as `verifyTypesAlongEdge` compares the types
//! `LowerLIT` leaves: by identity, once their origins are erased
//! ([`alike_along_edge`]).
//!
//! Both take the constant each operand holds, where one is known, as
//! upstream's take the operands' attributes for its interpreter and for
//! `SCCP`: a constant condition selects one target. The verifier passes
//! none, so it checks every edge. `mem-2-reg` carries a promoted
//! allocation's value along the edges with each interface's
//! `insertVariants`, and into a region with `insertArgumentToRegion`.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::derive::op_interface;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{Op, op_cast, op_impls};
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_types::types::erase_origins;

use crate::kgen::ops::FunctionLikeInterface;
use crate::kgen::param::ParamAttr;
use crate::types::export_pair;

/// Where a control-flow edge goes, upstream's `ControlFlowTarget`: the
/// start of region `region` of the node, or after the node (`None`), with
/// the values the edge carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlFlowTarget {
    pub region: Option<usize>,
    pub inputs: Vec<Value>,
}

impl ControlFlowTarget {
    /// An edge to the start of region `region`, carrying `inputs`.
    pub const fn region(region: usize, inputs: Vec<Value>) -> Self {
        Self {
            region: Some(region),
            inputs,
        }
    }

    /// An edge to after the node, carrying `inputs`.
    pub const fn after(inputs: Vec<Value>) -> Self {
        Self {
            region: None,
            inputs,
        }
    }
}

/// An op whose regions are nodes of an HLCF control-flow tree.
#[op_interface]
pub trait ControlFlowNode {
    /// The regions control enters when it reaches the op, with the values
    /// it enters each with, when its operands hold the constants `operands`
    /// gives (`getEntryTargets`).
    fn entry_targets(
        &self,
        ctx: &Context,
        operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget>;

    /// The values an edge to `target` defines: the op's results for
    /// `None`, else the region's arguments (`getEntryArguments`).
    fn entry_arguments(&self, ctx: &Context, target: Option<usize>) -> Vec<Value> {
        let op = self.get_operation().deref(ctx);
        match target {
            None => op.results().collect(),
            Some(index) => region_arguments(ctx, self.get_operation(), index),
        }
    }

    /// Append `values` to the op's operands, the values its entry edges
    /// carry (`insertVariants`).
    fn insert_variants(&self, ctx: &Context, values: &[Value]) {
        push_operands(ctx, self.get_operation(), values);
    }

    /// Append an argument of `ty` to the block of region `index`, and
    /// return it (`insertArgumentToRegion`).
    fn insert_argument_to_region(&self, ctx: &Context, ty: TypeHandle, index: usize) -> Value {
        let region = self.get_operation().deref(ctx).get_region(index);
        let block = region.deref(ctx).get_head();
        let block = block.expect("a control-flow node's regions hold a block");
        let position = BasicBlock::push_argument(block, ctx, ty);
        block.deref(ctx).get_argument(position)
    }

    /// No region and no block is empty (`verifyControlFlowNode`).
    fn verify(op: &dyn Op, ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        let operation = op.get_operation();
        for (index, region) in operation.deref(ctx).regions().enumerate() {
            let region = region.deref(ctx);
            if region.get_head().is_none() {
                return verify_err!(
                    op.loc(ctx),
                    "`{}` has an unexpected empty region #{index}",
                    op_name(ctx, operation)
                );
            }
            if region
                .iter(ctx)
                .any(|block| block.deref(ctx).get_head().is_none())
            {
                return verify_err!(
                    op.loc(ctx),
                    "`{}` has an unexpected empty block",
                    op_name(ctx, operation)
                );
            }
        }
        Ok(())
    }
}

/// A terminator of an HLCF control-flow region, which says where it
/// branches.
#[op_interface]
pub trait ControlFlowTerminator {
    /// Whether `node`, an ancestor, is the node this terminator belongs to
    /// (`isParentNode`); the nearest ancestor for which it holds is.
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool;

    /// Where the terminator branches, relative to its node, when its
    /// operands hold the constants `operands` gives (`getBranchTargets`).
    fn branch_targets(
        &self,
        ctx: &Context,
        operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget>;

    /// Append `values` to the values the terminator's edges carry
    /// (`insertVariants`).
    fn insert_variants(&self, ctx: &Context, values: &[Value]) {
        push_operands(ctx, self.get_operation(), values);
    }

    /// The parent op is a control-flow node, or the terminator is a return
    /// or `hlcf.unreachable` ending a function-like op's body
    /// (`verifyControlFlowTerminator`).
    fn verify(op: &dyn Op, ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        let operation = op.get_operation();
        let Some(parent) = operation.deref(ctx).get_parent_op(ctx) else {
            return verify_err!(
                op.loc(ctx),
                "`{}` expected a control-flow operation as its parent",
                op_name(ctx, operation)
            );
        };
        let parent_op = Operation::get_op_dyn(parent, ctx);
        if op_impls::<dyn ControlFlowNode>(parent_op.as_ref()) {
            return Ok(());
        }
        let returns = op_impls::<dyn ReturnLikeInterface>(op)
            || Operation::is_op::<super::ops::UnreachableOp>(operation, ctx);
        if returns && op_impls::<dyn FunctionLikeInterface>(parent_op.as_ref()) {
            return Ok(());
        }
        verify_err!(
            op.loc(ctx),
            "`{}` expected parent operation to be a control-flow operation but got `{}`",
            op_name(ctx, operation),
            op_name(ctx, parent)
        )
    }
}

/// MLIR's `ReturnLike`: a terminator that leaves the function, whose edge
/// the control-flow verifier does not check.
#[op_interface]
pub trait ReturnLikeInterface {
    fn verify(_op: &dyn Op, _ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// Verify every control-flow edge beneath the function-like op `root`
/// (`verifyControlFlow`): each terminator has a valid node, and the values
/// along each edge match what they define in number and type.
pub fn verify_control_flow(ctx: &Context, root: Ptr<Operation>) -> Result<()> {
    let mut verifier = ControlFlowVerifier {
        root,
        scopes: Vec::new(),
    };
    for region in root.deref(ctx).regions() {
        for block in region.deref(ctx).iter(ctx) {
            for op in block.deref(ctx).iter(ctx) {
                if is_node(ctx, op) {
                    verifier.verify_node(ctx, op)?;
                }
            }
        }
    }
    Ok(())
}

/// Whether `op` carries `value` along a control-flow edge, where its type
/// must be that of the result or argument it defines
/// (`verifyTypesAlongEdge`).
pub fn is_branch_input(ctx: &Context, op: Ptr<Operation>, value: Value) -> bool {
    let dynamic = Operation::get_op_dyn(op, ctx);
    let targets = if let Some(node) = op_cast::<dyn ControlFlowNode>(dynamic.as_ref()) {
        node.entry_targets(ctx, &[])
    } else if op_impls::<dyn ReturnLikeInterface>(dynamic.as_ref()) {
        Vec::new()
    } else {
        op_cast::<dyn ControlFlowTerminator>(dynamic.as_ref())
            .map_or_else(Vec::new, |terminator| terminator.branch_targets(ctx, &[]))
    };
    targets.iter().any(|target| target.inputs.contains(&value))
}

/// Whether a value of type `found` may flow along a control-flow edge into
/// a value of type `expected` (`verifyTypesAlongEdge`).
///
/// Upstream compares the types `LowerLIT` leaves by identity, and those hold
/// no origins. The dialects' types keep their origins (R3096), so the edge
/// compares them with their origins erased. It does not compare them as
/// `LowerLIT` lowers them in full: the check still tells a reference's
/// mutability apart, and a reference from a pointer.
pub fn alike_along_edge(ctx: &Context, found: TypeHandle, expected: TypeHandle) -> bool {
    found == expected
        || export_pair(ctx, found, expected)
            .is_some_and(|(found, expected)| erase_origins(&found) == erase_origins(&expected))
}

/// The node `terminator` belongs to: its nearest ancestor for which
/// `is_parent_node` holds (`getParentNode`).
pub fn parent_node(ctx: &Context, terminator: Ptr<Operation>) -> Option<Ptr<Operation>> {
    let op = Operation::get_op_dyn(terminator, ctx);
    let terminator_op = op_cast::<dyn ControlFlowTerminator>(op.as_ref())?;
    let mut ancestor = terminator.deref(ctx).get_parent_op(ctx);
    while let Some(candidate) = ancestor {
        if terminator_op.is_parent_node(ctx, candidate) {
            return Some(candidate);
        }
        ancestor = candidate.deref(ctx).get_parent_op(ctx);
    }
    None
}

/// The index of the region of `ancestor` that holds `op`, at any depth;
/// `None` when `ancestor` does not hold it.
pub fn region_index_holding(
    ctx: &Context,
    op: Ptr<Operation>,
    ancestor: Ptr<Operation>,
) -> Option<usize> {
    let mut current = op;
    loop {
        let region = current.deref(ctx).get_parent_region(ctx)?;
        let parent = region.deref(ctx).get_parent_op();
        if parent == ancestor {
            return ancestor
                .deref(ctx)
                .regions()
                .position(|candidate| candidate == region);
        }
        current = parent;
    }
}

/// The arguments of the block of region `index` of `op`, none for a region
/// without a block.
pub fn region_arguments(ctx: &Context, op: Ptr<Operation>, index: usize) -> Vec<Value> {
    let operation = op.deref(ctx);
    if index >= operation.num_regions() {
        return Vec::new();
    }
    operation
        .get_region(index)
        .deref(ctx)
        .get_head()
        .map_or_else(Vec::new, |block| block.deref(ctx).arguments().collect())
}

/// The op's name, `dialect.mnemonic`, for a diagnostic.
pub fn op_name(ctx: &Context, op: Ptr<Operation>) -> String {
    Operation::get_opid(op, ctx).to_string()
}

/// The scope stack of `ControlFlowVerifier`, rooted at a function-like op.
struct ControlFlowVerifier {
    root: Ptr<Operation>,
    scopes: Vec<Ptr<Operation>>,
}

impl ControlFlowVerifier {
    /// `verifyNode`: the node's entry edges, then each block's terminator
    /// and the nodes before it.
    fn verify_node(&mut self, ctx: &Context, node: Ptr<Operation>) -> Result<()> {
        self.scopes.push(node);
        let node_op = Operation::get_op_dyn(node, ctx);
        let node_interface = op_cast::<dyn ControlFlowNode>(node_op.as_ref())
            .expect("a control-flow node implements `ControlFlowNode`");
        for target in node_interface.entry_targets(ctx, &[]) {
            let arguments = node_interface.entry_arguments(ctx, target.region);
            verify_types_along_edge(ctx, &target, &arguments, node)?;
        }
        for region in node.deref(ctx).regions() {
            for block in region.deref(ctx).iter(ctx) {
                let Some(last) = block.deref(ctx).get_terminator(ctx) else {
                    // Pliron's block verifier reports the missing terminator.
                    return Ok(());
                };
                self.verify_terminator(ctx, last)?;
                for op in block.deref(ctx).iter(ctx) {
                    if op != last && is_node(ctx, op) {
                        self.verify_node(ctx, op)?;
                    }
                }
            }
        }
        self.scopes.pop();
        Ok(())
    }

    /// `verifyTerminator`: a return leaves the function; any other
    /// terminator has a node on the stack, and its edges match it.
    fn verify_terminator(&self, ctx: &Context, terminator: Ptr<Operation>) -> Result<()> {
        let op = Operation::get_op_dyn(terminator, ctx);
        if op_impls::<dyn ReturnLikeInterface>(op.as_ref()) {
            return Ok(());
        }
        let Some(terminator_op) = op_cast::<dyn ControlFlowTerminator>(op.as_ref()) else {
            return Ok(());
        };
        let Some(parent) = self
            .scopes
            .iter()
            .rev()
            .copied()
            .find(|node| terminator_op.is_parent_node(ctx, *node))
        else {
            return verify_err!(
                op.loc(ctx),
                "`{}` is not nested within a suitable parent operation of `{}`",
                op_name(ctx, terminator),
                op_name(ctx, self.root)
            );
        };
        let parent_op = Operation::get_op_dyn(parent, ctx);
        let parent_interface = op_cast::<dyn ControlFlowNode>(parent_op.as_ref())
            .expect("a control-flow node implements `ControlFlowNode`");
        for target in terminator_op.branch_targets(ctx, &[]) {
            let arguments = parent_interface.entry_arguments(ctx, target.region);
            verify_types_along_edge(ctx, &target, &arguments, terminator)?;
        }
        Ok(())
    }
}

/// Append `values` to the operands of `op`.
fn push_operands(ctx: &Context, op: Ptr<Operation>, values: &[Value]) {
    for value in values {
        Operation::push_operand(op, ctx, *value);
    }
}

fn is_node(ctx: &Context, op: Ptr<Operation>) -> bool {
    op_impls::<dyn ControlFlowNode>(Operation::get_op_dyn(op, ctx).as_ref())
}

/// `verifyTypesAlongEdge`: the edge from `source` carries as many values
/// as `arguments`, each of a type alike along the edge
/// ([`alike_along_edge`]).
fn verify_types_along_edge(
    ctx: &Context,
    target: &ControlFlowTarget,
    arguments: &[Value],
    source: Ptr<Operation>,
) -> Result<()> {
    let edge = target.region.map_or_else(
        || "to the end of the parent operation".to_string(),
        |index| format!("to the beginning of region #{index}"),
    );
    let loc = source.deref(ctx).loc().clone();
    if target.inputs.len() != arguments.len() {
        return verify_err!(
            loc,
            "`{}` specifies {} branch inputs but target expected {} along the control-flow edge {edge}",
            op_name(ctx, source),
            target.inputs.len(),
            arguments.len()
        );
    }
    for (index, (input, argument)) in target.inputs.iter().zip(arguments).enumerate() {
        let (found, expected) = (input.get_type(ctx), argument.get_type(ctx));
        if !alike_along_edge(ctx, found, expected) {
            return verify_err!(
                loc,
                "`{}` branch input #{index} has type {} but target expected {} along the control-flow edge {edge}",
                op_name(ctx, source),
                found.disp(ctx),
                expected.disp(ctx)
            );
        }
    }
    Ok(())
}
