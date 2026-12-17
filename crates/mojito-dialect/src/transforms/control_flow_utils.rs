//! Upstream's `TransformUtils/ControlFlowUtils`: what a pass asks of the
//! region ops between a definition and its user.

use pliron::context::{Context, Ptr};
use pliron::op::op_impls;
use pliron::operation::Operation;

use crate::hlcf::interfaces::ControlFlowNode;

/// Whether `user` is across an opaque region from `op`
/// (`userCrossesFunctionCFG`).
///
/// It is when an op that is no control-flow node holds `user` beneath the
/// region holding `op`. Otherwise each node between the two is pushed onto
/// `enclosing`, innermost first.
pub fn user_crosses_function_cfg(
    ctx: &Context,
    op: Ptr<Operation>,
    user: Ptr<Operation>,
    mut enclosing: Option<&mut Vec<Ptr<Operation>>>,
) -> bool {
    let parent = op.deref(ctx).get_parent_op(ctx);
    let mut current = user.deref(ctx).get_parent_op(ctx);
    while current != parent {
        let Some(holder) = current else {
            return true;
        };
        if !op_impls::<dyn ControlFlowNode>(Operation::get_op_dyn(holder, ctx).as_ref()) {
            return true;
        }
        if let Some(enclosing) = enclosing.as_deref_mut() {
            enclosing.push(holder);
        }
        current = holder.deref(ctx).get_parent_op(ctx);
    }
    false
}
