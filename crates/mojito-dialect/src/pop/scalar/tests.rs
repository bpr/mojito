//! The scalar ops declare their effects. What each op accepts and refuses is
//! a case under `tests/dialect_verifier/`.

use mojito_ir::effects::Effects;

use crate::effects::tests::case_declares;

/// A division or remainder may trap, a resolved operator may do anything,
/// and every other op is pure; only the resolved operator is kept when
/// nothing reads it. A truth test declares no effects, as MIR's
/// `scalar.cast` has no core row, and is dead when nothing reads it.
#[test]
fn each_op_declares_its_effects() {
    case_declares("pop/scalar", |op| match op {
        "pop.div" | "pop.floordiv" | "pop.rem" | "index.divs" => (Effects::MAY_TRAP, true),
        "mojito.operator_call" => (Effects::ANY, false),
        "mojito.scalar_truth" => (Effects::ANY, true),
        _ => (Effects::PURE, true),
    });
}
