//! A loop label's name, and the control-flow tree of a region op. What each
//! region op accepts and refuses is a case under
//! `tests/dialect_verifier/{hlcf,lit}/`.

use pliron::op::Op;
use pliron::operation::Operation;

use super::control_flow_tree::ControlFlowTree;
use super::ops::{LoopOp, loop_label, loop_label_name};
use crate::kgen::call::tests::first;
use crate::lit::ops::{ELSE_REGION, FIRST_HANDLER_REGION, TryOp};
use crate::place::LoopLabel;
use crate::print::tests::verifier_case;

/// Each branching terminator's node index and the regions it targets
/// (`None` for after the node).
type TargetRegions = Vec<(usize, Vec<Option<usize>>)>;

/// The control-flow tree of the first `T` of the case `case`, as the op
/// names of its nodes and its [`TargetRegions`].
fn tree_of<T: Op>(case: &str) -> (Vec<String>, TargetRegions) {
    let (ctx, module) = verifier_case(case);
    let root = first::<T>(&ctx, module.get_operation()).unwrap();
    let tree = ControlFlowTree::new(&ctx, root).unwrap();
    let nodes = tree
        .nodes
        .iter()
        .map(|node| Operation::get_opid(*node, &ctx).to_string())
        .collect();
    let targets = tree
        .targets
        .iter()
        .map(|(node, targets)| (*node, targets.iter().map(|target| target.region).collect()))
        .collect();
    (nodes, targets)
}

#[test]
fn loop_labels_cross_both_ways() {
    for label in [
        LoopLabel(7),
        LoopLabel::INLINED_CF_SCOPE,
        LoopLabel::PARAM_FOR_OUTER,
    ] {
        assert_eq!(loop_label(&loop_label_name(label)).unwrap(), label);
    }
    assert!(loop_label(&format!("loop<{}>", u32::MAX)).is_err());
    assert!(loop_label("outer").is_err());
}

/// A node's own terminators come before its nested nodes', and a `break`
/// in a nested `if` resolves to the loop, after it.
#[test]
fn a_control_flow_tree_orders_terminators_before_nested_nodes() {
    let (nodes, targets) = tree_of::<LoopOp>("hlcf/loop");
    assert_eq!(nodes, ["hlcf.loop", "hlcf.if"]);
    assert_eq!(
        targets,
        [(0, vec![Some(0)]), (0, vec![None]), (1, vec![None])],
        "the continue, then the break and the yield"
    );
}

/// A `lit.try_raise` under an `hlcf.if` resolves to its `lit.try`'s
/// handler region, and the handler's `lit.try_yield` to after the try.
#[test]
fn a_control_flow_tree_resolves_a_raise_to_its_try() {
    let (nodes, targets) = tree_of::<TryOp>("lit/try_raise_in_an_arm");
    assert_eq!(nodes, ["lit.try", "hlcf.if"]);
    assert_eq!(
        targets,
        [
            (0, vec![Some(ELSE_REGION)]),
            (0, vec![None]),
            (0, vec![None]),
            (0, vec![Some(FIRST_HANDLER_REGION)]),
            (1, vec![None]),
        ],
        "the try's yield to its else, the else stub's and the handler's yields, then the if's raise and yield"
    );
}
