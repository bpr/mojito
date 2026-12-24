//! The array ops declare their effects. What each op accepts and refuses is
//! a case under `tests/dialect_verifier/pop/`.

use mojito_ir::effects::Effects;

use crate::effects::tests::case_declares;

/// Each op declares its core row's effects, and none is kept when nothing
/// reads it.
#[test]
fn each_op_declares_its_effects() {
    case_declares("pop/array", |op| match op {
        "pop.array_create" | "pop.array_repeat" => (Effects::PURE, true),
        "pop.array_get" | "pop.array_replace" => (Effects::MAY_TRAP, true),
        other => panic!("`{other}` is no array op"),
    });
}
