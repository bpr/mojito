//! `lit.ownership.use`: one of a value that is no slot is refused, in the
//! body every reference and loan form round-trips in.

use pliron::operation::Operation;

use super::OwnershipUseOp;
use crate::kgen::call::tests::invalid;
use crate::lit::pack::tests::edited;

/// OU1.
#[test]
fn a_use_of_no_slot_is_refused() {
    let (ctx, module) = edited::<OwnershipUseOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 0, constant);
    });
    invalid(&ctx, module, "`lit.ownership_use` uses no slot");
}
