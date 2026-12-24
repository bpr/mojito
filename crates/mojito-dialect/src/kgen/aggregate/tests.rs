//! The aggregate ops declare their effects. What each op accepts and
//! refuses is a case under `tests/dialect_verifier/`.

use pliron::op::Op;
use pliron::operation::Operation;

use mojito_ir::effects::Effects;

use super::{StructConcatOp, StructCreateOp, StructExtractOp, StructLoadIndirectOp};
use crate::effects::{op_effects, would_be_trivially_dead};
use crate::mojito::aggregate::{ClosureMakeOp, FieldGetOp};
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;

/// Each op declares its core row's effects, or any where it has none, and
/// none is kept when nothing reads it; a field read through a reference
/// reads.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, module) = verifier_case("kgen/aggregate");
    let ops = nested_ops(&ctx, module.get_operation());
    let effects = |is: fn(_, &_) -> bool| -> Vec<Effects> {
        ops.iter()
            .filter(|op| is(**op, &ctx))
            .inspect(|op| assert!(would_be_trivially_dead(&ctx, **op)))
            .map(|op| op_effects(&ctx, *op))
            .collect()
    };
    assert_eq!(
        effects(Operation::is_op::<StructCreateOp>),
        [Effects::PURE; 2]
    );
    assert_eq!(
        effects(Operation::is_op::<StructExtractOp>),
        [Effects::PURE; 3]
    );
    assert_eq!(effects(Operation::is_op::<StructConcatOp>), [Effects::ANY]);
    assert_eq!(
        effects(Operation::is_op::<StructLoadIndirectOp>),
        [Effects::ANY]
    );
    assert_eq!(
        effects(Operation::is_op::<FieldGetOp>),
        [Effects::PURE, Effects::READS]
    );
    assert_eq!(effects(Operation::is_op::<ClosureMakeOp>), [Effects::READS]);
}
