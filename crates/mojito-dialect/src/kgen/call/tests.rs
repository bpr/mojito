//! How a call splits its operands. What each call op accepts and refuses
//! is a case under `tests/dialect_verifier/`.

use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;

use super::{CallIndirectOp, CallOp, RaiseEdgeInterface};
use crate::print::tests::verifier_case;

/// The first op of `T` beneath `op`.
pub fn first<T: Op>(ctx: &Context, op: Ptr<Operation>) -> Option<Ptr<Operation>> {
    if Operation::is_op::<T>(op, ctx) {
        return Some(op);
    }
    op.deref(ctx).regions().find_map(|region| {
        region.deref(ctx).iter(ctx).find_map(|block| {
            block
                .deref(ctx)
                .iter(ctx)
                .find_map(|inner| first::<T>(ctx, inner))
        })
    })
}

#[test]
fn a_raise_edge_splits_its_operands() {
    let (ctx, module) = verifier_case("kgen/call_raising");
    let op = first::<CallOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallOp>(op, &ctx).unwrap();
    let operands = call.call_operands(&ctx).unwrap();
    assert_eq!(operands.arguments.len(), 1);
    assert!(operands.error_slot.is_some());
    assert_eq!(call.raise_flag(&ctx), Some(op.deref(&ctx).get_result(0)));
    assert_eq!(call.value_result(&ctx), Some(op.deref(&ctx).get_result(1)));
}

#[test]
fn an_indirect_call_keeps_its_callee_first() {
    let (ctx, module) = verifier_case("kgen/call_indirect_value");
    let op = first::<CallIndirectOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallIndirectOp>(op, &ctx).unwrap();
    let operands = call.call_operands(&ctx).unwrap();
    assert_eq!(operands.leading, Some(op.deref(&ctx).get_operand(0)));
    assert_eq!(operands.arguments, vec![op.deref(&ctx).get_operand(1)]);
}
