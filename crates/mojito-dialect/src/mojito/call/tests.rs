//! How a call splits its captured owners' roots from its arguments. What a
//! call's `mojito.captures` accepts and refuses is a case under
//! `tests/dialect_verifier/kgen/`.

use pliron::op::Op;
use pliron::operation::Operation;

use super::captures;
use crate::kgen::call::tests::first;
use crate::kgen::call::{CallOp, RaiseEdgeInterface};
use crate::print::tests::verifier_case;

#[test]
fn a_call_s_captured_roots_trail_its_operands() {
    let (ctx, module) = verifier_case("kgen/call_captures");
    let op = first::<CallOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallOp>(op, &ctx).unwrap();
    let operands = call.call_operands(&ctx).unwrap();
    assert_eq!(operands.arguments.len(), 1);
    assert_eq!(operands.captures.len(), 2);
    assert_eq!(captures(&ctx, op).unwrap().accesses.len(), 2);
}
