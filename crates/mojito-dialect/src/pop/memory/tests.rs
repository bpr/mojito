//! The memory ops declare their effects. What each op accepts and refuses is
//! a case under `tests/dialect_verifier/`.

use mojito_ir::effects::Effects;

use crate::effects::tests::case_declares;

/// Each op declares its core row's effects, and only a store and a lifetime
/// marker are kept when nothing reads them.
#[test]
fn each_op_declares_its_core_rows_effects() {
    case_declares("pop/memory", |op| match op {
        "pop.stack_allocation" => (Effects::ALLOCATES, true),
        "pop.stack_alloc_lifetime_start" => (Effects::ALLOCATES, false),
        "pop.stack_alloc_lifetime_end" => (Effects::FREES, false),
        "pop.store" => (Effects::WRITES, false),
        "pop.load" => (Effects::READS, true),
        "pop.array_gep" => (Effects::MAY_TRAP, true),
        "kgen.struct_gep"
        | "pop.pointer_bitcast"
        | "lit.ref_to_pointer"
        | "mojito.pointer_convert"
        | "pop.global_constant" => (Effects::PURE, true),
        other => panic!("`{other}` is no memory op"),
    });
}

/// A lifetime marker's effects fall on each allocation it names, so one
/// naming none has none and is dead, as upstream's `getEffects` adds one
/// per operand.
#[test]
fn a_lifetime_marker_naming_no_allocation_is_dead() {
    case_declares("pop/stack_alloc_lifetime_of_nothing", |_| {
        (Effects::PURE, true)
    });
}
