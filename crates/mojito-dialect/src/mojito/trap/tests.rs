//! The malformed shapes of `mojito.trap_if`.

use pliron::builtin::ops::FuncOp;
use pliron::builtin::types::{FunctionType, IntegerType, Signedness};
use pliron::context::Context;
use pliron::identifier::Identifier;
use pliron::op::Op;
use pliron::operation::verify_operation;
use pliron::printable::Printable;

use super::{ATTR_KEY_MOJITO_TRAP_CATEGORY, TrapIfOp};

/// What the verifier says of a trap on a `width`-bit condition, its
/// category dropped unless `named`.
fn verified(width: u32, named: bool) -> Result<(), String> {
    let ctx = &mut Context::new();
    crate::register(ctx).unwrap();
    let condition = IntegerType::get(ctx, width, Signedness::Signless).into();
    let ty = FunctionType::get(ctx, vec![condition], Vec::new());
    let func = FuncOp::new(ctx, Identifier::try_from("f").unwrap(), ty);
    let entry = func.get_entry_block(ctx);
    let condition = entry.deref(ctx).get_argument(0);
    let trap = TrapIfOp::new(ctx, condition, 1).get_operation();
    trap.insert_at_back(entry, ctx);
    if !named {
        trap.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_TRAP_CATEGORY);
    }
    verify_operation(trap, ctx).map_err(|error| error.disp(ctx).to_string())
}

#[test]
fn a_trap_on_an_i1_is_well_formed() {
    assert_eq!(verified(1, true), Ok(()));
}

/// TI1.
#[test]
fn a_trap_on_another_condition_is_refused() {
    let message = verified(8, true).unwrap_err();
    assert!(message.contains("expected an `i1` condition"), "{message}");
}

/// TI2.
#[test]
fn a_trap_without_its_category_is_refused() {
    let message = verified(1, false).unwrap_err();
    assert!(message.contains("`mojito_trap_category`"), "{message}");
}
