//! The variant ops declare their effects. What each op accepts and refuses
//! is a case under `tests/dialect_verifier/`.

use mojito_ir::effects::Effects;

use crate::effects::tests::case_declares;

/// Each op declares its core row's effects, and none is kept when nothing
/// reads it.
#[test]
fn each_op_declares_its_core_rows_effects() {
    case_declares("pop/variant", |op| match op {
        "pop.variant_bitcast" | "pop.variant_discr_gep" | "mojito.variant_tag" => {
            (Effects::PURE, true)
        }
        other => panic!("`{other}` is no variant op"),
    });
}
