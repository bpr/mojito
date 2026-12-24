//! The variant value ops declare their effects. What each op accepts and
//! refuses is a case under `tests/dialect_verifier/`.

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::op::Op;

use mojito_ir::effects::Effects;

use super::{VariantCreateOp, VariantGetOp, VariantIsOp};
use crate::effects::{op_effects, would_be_trivially_dead};
use crate::kgen::call::tests::first;
use crate::mojito::variant::{VariantCopyOp, VariantTakeOp};
use crate::print::tests::verifier_case;

/// Each op declares its core row's effects: the test and the take
/// theirs, the checked read a trap, and a construction and a copy a call
/// when they name a constructor.
#[test]
fn each_op_declares_its_core_rows_effects() {
    let (ctx, plain) = verifier_case("kgen/variant");
    assert_eq!(declared::<VariantIsOp>(&ctx, plain), (Effects::PURE, true));
    assert_eq!(
        declared::<VariantGetOp>(&ctx, plain),
        (Effects::MAY_TRAP, true)
    );
    assert_eq!(
        declared::<VariantTakeOp>(&ctx, plain),
        (Effects::READS.with(Effects::WRITES), false)
    );
    assert_eq!(
        declared::<VariantCreateOp>(&ctx, plain),
        (Effects::PURE, true)
    );
    assert_eq!(declared::<VariantCopyOp>(&ctx, plain).0, Effects::READS);
    let (ctx, named) = verifier_case("kgen/variant_constructor");
    assert_eq!(
        declared::<VariantCreateOp>(&ctx, named),
        (Effects::PURE.with(Effects::CALLS), false)
    );
    assert_eq!(
        declared::<VariantCopyOp>(&ctx, named).0,
        Effects::READS.with(Effects::CALLS)
    );
}

/// What the first `T` of `module` does, and whether it is dead when
/// nothing reads it.
fn declared<T: Op>(ctx: &Context, module: ModuleOp) -> (Effects, bool) {
    let op = first::<T>(ctx, module.get_operation()).unwrap();
    (op_effects(ctx, op), would_be_trivially_dead(ctx, op))
}
