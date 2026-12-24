//! The compile-time KGEN ops declare their effects. What each op accepts
//! and refuses is a case under `tests/dialect_verifier/`.

use pliron::op::Op;

use super::{ParamAssertOp, RebindOp};
use crate::effects::would_be_trivially_dead;
use crate::kgen::call::tests::first;
use crate::print::tests::verifier_case;

/// Upstream's rebind is `Pure`, so it is dead when unread; its assertion
/// fails an instance, so it is kept.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, module) = verifier_case("kgen/comptime");
    let root = module.get_operation();
    let rebind = first::<RebindOp>(&ctx, root).unwrap();
    assert!(would_be_trivially_dead(&ctx, rebind));
    let assertion = first::<ParamAssertOp>(&ctx, root).unwrap();
    assert!(!would_be_trivially_dead(&ctx, assertion));
}
