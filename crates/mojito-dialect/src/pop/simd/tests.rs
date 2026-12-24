//! The SIMD ops declare their effects, and a shuffle's mask crosses as its
//! lanes or its expression. What each op accepts and refuses is a case under
//! `tests/dialect_verifier/pop/`.

use pliron::context::Context;

use mojito_ir::effects::Effects;
use mojito_types::ct::CtValue;
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId};
use mojito_types::types::{ArraySize, LaneMask, Ty, TyKind};

use super::{export_mask, import_mask};
use crate::effects::tests::case_declares;
use crate::types::ExportContext;

/// Each op declares its core row's effects, and none is kept when nothing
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

/// A template's mask is its own expression, which crosses back.
#[test]
fn a_templates_mask_crosses() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let params = ParamContext::detached();
    let ty = Ty::new(TyKind::PopArray {
        size: ArraySize::Known(4),
        element: Ty::index(),
    });
    let expr = params.decl_ref(ParamId::new("f", 0), "mask", MetaTy::value(ty));
    let mask = LaneMask::Attribute(expr);
    let attr = import_mask(&ctx, &mask).unwrap();
    assert_eq!(
        export_mask(&ctx, &ExportContext::from(params.clone()), &attr).unwrap(),
        mask
    );
    let known = LaneMask::Known(vec![3, 1]);
    let attr = import_mask(&ctx, &known).unwrap();
    assert_eq!(
        export_mask(&ctx, &ExportContext::from(params.clone()), &attr).unwrap(),
        known
    );
}

/// A template's mask that is a constant would cross back as a known one.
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
