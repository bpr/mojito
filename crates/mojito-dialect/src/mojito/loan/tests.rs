//! The loan markers: each malformed `mojito.loans_establish` and
//! `mojito.interiors_invalidate` is refused with its diagnostic, in the
//! body every reference and loan form round-trips in.

use pliron::operation::Operation;

use super::{ATTR_KEY_MOJITO_INVALIDATE, ATTR_KEY_MOJITO_LOANS};
use super::{InteriorsInvalidateOp, LoansEstablishOp};
use crate::kgen::call::tests::invalid;
use crate::lit::pack::tests::edited;

/// LE1 to LE3.
#[test]
fn a_malformed_loans_establish_is_refused() {
    let (ctx, module) = edited::<LoansEstablishOp>(|ctx, op, _| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_LOANS);
    });
    invalid(
        &ctx,
        module,
        "`mojito.loans_establish` carries its `mojito.loans`",
    );
    let (ctx, module) = edited::<LoansEstablishOp>(|ctx, op, constant| {
        Operation::push_operand(op, ctx, constant);
    });
    invalid(
        &ctx,
        module,
        "`mojito.loans_establish` of 3 loans takes 6 operands, not 7",
    );
    let (ctx, module) = edited::<LoansEstablishOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 0, constant);
    });
    invalid(
        &ctx,
        module,
        "`mojito.loans_establish` names its reference and each interior root by a slot",
    );
    let (ctx, module) = edited::<LoansEstablishOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 1, constant);
    });
    invalid(
        &ctx,
        module,
        "`mojito.loans_establish` lends each place by its reference",
    );
}

/// II1 and II2.
#[test]
fn a_malformed_invalidation_is_refused() {
    let (ctx, module) = edited::<InteriorsInvalidateOp>(|ctx, op, _| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_INVALIDATE);
    });
    invalid(
        &ctx,
        module,
        "`mojito.interiors_invalidate` carries its `mojito.invalidate`",
    );
    let (ctx, module) = edited::<InteriorsInvalidateOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 1, constant);
    });
    invalid(
        &ctx,
        module,
        "`mojito.interiors_invalidate` names its root, and the slot it spares, by slots",
    );
}
