//! The SIMD ops declare their effects, and a shuffle's known mask holds its
//! lanes. What each op accepts and refuses is a case under
//! `tests/dialect_verifier/pop/`.

use pliron::context::Context;

use mojito_types::ct::CtValue;
use mojito_types::param_expr::ParamContext;
use mojito_types::types::Ty;

use super::{known_lanes, known_mask};
use crate::effects::Effects;
use crate::effects::tests::case_declares;
use crate::kgen::param::import_param;

/// Each op declares its effects, and none is kept when nothing
/// reads it.
#[test]
fn each_op_declares_its_effects() {
    case_declares("pop/simd", |op| match op {
        "pop.simd_shuffle" | "pop.simd_extractelement" | "pop.simd_insertelement" => {
            (Effects::MAY_TRAP, true)
        }
        _ => (Effects::PURE, true),
    });
}

/// A known mask is the constant `!pop.array` of its lanes, which reads back.
#[test]
fn a_known_mask_is_its_lanes() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let lanes = CtValue::PopArray {
        element: Ty::index(),
        elements: vec![CtValue::Index(3), CtValue::Index(1)],
    };
    let lanes = ParamContext::shared().constant(lanes).unwrap();
    let known = known_mask(&ctx, &[3, 1]);
    assert_eq!(known, import_param(&ctx, &lanes).unwrap());
    assert_eq!(known_lanes(&ctx, &known), Some(vec![3, 1]));
}
