//! The lifecycle ops declare their effects. What each op accepts and
//! refuses is a case under `tests/dialect_verifier/mojito/`.

use mojito_ir::effects::Effects;

use crate::effects::tests::case_declares;

/// A copy only reads, so one unread is dead; a move and a drop declare no
/// effects, so they may do anything.
#[test]
fn each_op_declares_its_effects() {
    case_declares("mojito/lifecycle_lowered", |op| match op {
        "mojito.value_copy" => (Effects::READS, true),
        "mojito.value_move" | "mojito.drop_reg" => (Effects::ANY, false),
        other => panic!("`{other}` is no lifecycle op"),
    });
}
