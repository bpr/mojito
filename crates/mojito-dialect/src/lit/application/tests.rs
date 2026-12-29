//! A slot and the value it holds are inverses.

use mojito_types::param_expr::{MetaTy, ParamContext, ParamId};
use mojito_types::types::{Ty, address_space_ty};

use super::*;
use crate::kgen::param::import_param;

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

#[test]
fn a_slot_reads_back_from_the_value_it_holds() {
    let ctx = &context();
    let read = |name: &str, ty| {
        let id = ParamId::new("S", 0);
        let read = ParamContext::shared().decl_ref(id, name, MetaTy::value(ty));
        import_param(ctx, &read).expect("imports").0
    };

    for slot in [
        SimdDtypeSlot::Known(PayloadDtype(Dtype::Float32)),
        SimdDtypeSlot::Expr(read("dtype", Ty::dtype())),
    ] {
        let value = dtype_key(ctx, &slot).expect("a `DType`");
        assert_eq!(dtype_slot(ctx, value).expect("a slot"), slot);
    }
    assert!(dtype_key(ctx, &SimdDtypeSlot::Address).is_none());

    for slot in [
        SimdWidthSlot::Known(4),
        SimdWidthSlot::Expr(read("width", simd_length_ty())),
    ] {
        let value = width_key(ctx, &slot).expect("a `SIMDLength`");
        assert_eq!(width_slot(ctx, value).expect("a slot"), slot);
    }

    for slot in [
        PayloadAddressSpace::Known(3),
        PayloadAddressSpace::Expr(read("space", address_space_ty())),
    ] {
        let value = address_space_key(ctx, &slot).expect("an `AddressSpace`");
        assert_eq!(address_space_slot(ctx, value).expect("a slot"), slot);
    }
}

#[test]
fn the_wildcard_space_is_solved_by_no_other() {
    let ctx = &context();
    let wildcard = PayloadAddressSpace::inferred(ctx);
    assert!(wildcard.is_inferred(ctx));
    assert!(!PayloadAddressSpace::GENERIC.is_inferred(ctx));
    assert_ne!(wildcard, PayloadAddressSpace::inferred(ctx));
    let value = address_space_key(ctx, &wildcard).expect("an `AddressSpace`");
    assert_eq!(address_space_slot(ctx, value).expect("a slot"), wildcard);
    let checked = mojito_types::types::AddressSpaceSlot::inferred(&ParamContext::shared());
    let imported = PayloadAddressSpace::import(ctx, &checked).expect("imports");
    assert!(imported.is_inferred(ctx));
}
