//! The slot, place, reference, and ownership ops declare their effects.
//! What each op accepts and refuses is a case under
//! `tests/dialect_verifier/{lit,mojito}/`.

use pliron::op::Op;

use mojito_ir::effects::Effects;

use crate::effects::op_effects;
use crate::hlcf::interfaces::op_name;
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;

/// Each access declares its effects: a slot's use in each mode, its store and
/// its declaration, a place's load, move, and store, `mojito.ref_make`, and a
/// load and a store through a reference.
#[test]
fn each_access_declares_its_effects() {
    let mut accesses = 0;
    for case in ["lit/slots", "lit/load_consume_forward", "lit/references"] {
        let (ctx, module) = verifier_case(case);
        for op in nested_ops(&ctx, module.get_operation()) {
            let name = op_name(&ctx, op);
            let expected = match name.as_str() {
                "lit.ref_load" | "mojito.ref_make" => Effects::READS,
                "lit.load_consume" => Effects::READS.with(Effects::WRITES),
                "lit.ref_store" => Effects::WRITES,
                "mojito.var_declare" => Effects::PURE,
                _ => continue,
            };
            assert_eq!(op_effects(&ctx, op), expected, "`{name}` of {case}");
            accesses += 1;
        }
    }
    assert!(accesses > 20, "{accesses}");
}
