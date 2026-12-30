//! A slot and the value it holds are inverses.

use super::*;
use crate::registered_context;
use crate::samples::{self, binder};

#[test]
fn a_slot_reads_back_from_the_value_it_holds() {
    let ctx = &registered_context();
    let read = |name, ty| samples::read(ctx, &binder("S", 0, name), ty);

    for slot in [
        SimdDtypeSlot::Known(PayloadDtype(Dtype::Float32)),
        SimdDtypeSlot::Expr(read("dtype", named_types::dtype(ctx))),
    ] {
        let value = dtype_key(ctx, &slot).expect("a `DType`");
        assert_eq!(dtype_slot(ctx, value).expect("a slot"), slot);
    }
    assert!(dtype_key(ctx, &SimdDtypeSlot::Address).is_none());

    for slot in [
        SimdWidthSlot::Known(4),
        SimdWidthSlot::Expr(read("width", named_types::simd_length(ctx))),
    ] {
        let value = width_key(ctx, &slot);
        assert_eq!(width_slot(ctx, value).expect("a slot"), slot);
    }

    for slot in [
        PayloadAddressSpace::Known(3),
        PayloadAddressSpace::Expr(read("space", named_types::address_space(ctx))),
    ] {
        let value = address_space_key(ctx, &slot);
        assert_eq!(address_space_slot(ctx, value).expect("a slot"), slot);
    }
}

#[test]
fn the_wildcard_space_is_solved_by_no_other() {
    let ctx = &registered_context();
    let wildcard = PayloadAddressSpace::inferred(ctx);
    assert!(wildcard.is_inferred(ctx));
    assert!(!PayloadAddressSpace::GENERIC.is_inferred(ctx));
    assert_ne!(wildcard, PayloadAddressSpace::inferred(ctx));
    let value = address_space_key(ctx, &wildcard);
    assert_eq!(address_space_slot(ctx, value).expect("a slot"), wildcard);
}
