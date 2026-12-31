//! The SIMD ops declare their effects, and a shuffle's known mask holds its
//! lanes. What each op accepts and refuses is a case under
//! `tests/dialect_verifier/pop/`.

use super::{known_lanes, known_mask};
use crate::effects::Effects;
use crate::effects::tests::case_declares;
use crate::kgen::param::ParamKey;
use crate::mojito::IndexType;
use crate::pop::attrs::ArrayAttr;
use crate::registered_context;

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
    let ctx = &registered_context();
    let lanes = [3, 1].map(|lane| ParamKey::index(ctx, lane)).to_vec();
    let lanes = ArrayAttr::get(ctx, lanes, IndexType::get(ctx).into());
    let known = known_mask(ctx, &[3, 1]);
    assert_eq!(known, lanes);
    assert_eq!(known_lanes(ctx, known), Some(vec![3, 1]));
}
