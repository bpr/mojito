//! The SIMD ops declare their effects, and a shuffle's mask crosses as its
//! lanes or its expression. What each op accepts and refuses is a case under
//! `tests/dialect_verifier/pop/`.

use pliron::context::Context;

use mojito_types::ct::CtValue;
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId};
use mojito_types::types::{ArraySize, LaneMask, Ty, TyKind};

use super::import_mask;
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

/// A template's mask is its own expression, and a known one the constant
/// `!pop.array` of its lanes.
#[test]
fn a_mask_is_its_expression_or_its_lanes() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let params = ParamContext::detached();
    let ty = Ty::new(TyKind::PopArray {
        size: ArraySize::Known(4),
        element: Ty::index(),
    });
    let expr = params.decl_ref(ParamId::new("f", 0), "mask", MetaTy::value(ty));
    let template = import_param(&ctx, &expr).unwrap();
    let mask = LaneMask::Attribute(expr);
    assert_eq!(import_mask(&ctx, &mask).unwrap(), template);
    let lanes = CtValue::PopArray {
        element: Ty::index(),
        elements: vec![CtValue::Index(3), CtValue::Index(1)],
    };
    let lanes = import_param(&ctx, &params.constant(lanes).unwrap()).unwrap();
    let known = import_mask(&ctx, &LaneMask::Known(vec![3, 1])).unwrap();
    assert_eq!(known, lanes);
}

/// A template's mask that is a constant would be spelled as a known one is.
#[test]
fn a_constant_template_mask_is_refused() {
    let ctx = Context::new();
    let lanes = CtValue::PopArray {
        element: Ty::index(),
        elements: vec![CtValue::Index(0)],
    };
    let expr = ParamContext::detached().constant(lanes).unwrap();
    let error = import_mask(&ctx, &LaneMask::Attribute(expr)).unwrap_err();
    assert!(error.to_string().contains("is a constant"), "{error}");
}
