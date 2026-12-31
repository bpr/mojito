//! The lanes of a constant, whose type alone tells a mask from a `Bool`.

use mojito_ast::ast::ExprKind;
use pliron::attribute::verify_attr;
use pliron::builtin::types::{IntegerType, Signedness};

use super::*;
use crate::kgen::param::lane::CtLane;
use crate::kgen::param::simd::{DTypeValue, PayloadLane, SIMDAttr, Wide};
use crate::kgen::param::struct_value::field;
use crate::kgen::param::value::{ScalarValue, nested_key, self_typed};
use crate::kgen::types::SimdType;
use crate::library_names::MLIR_VALUE_FIELD;
use crate::lit::application::simd;
use crate::mojito::IndexType;
use crate::source_expr::value_expr;
use crate::types::PayloadDtype;

/// The class of a constant follows its type, and retyping it moves it between
/// the classes.
#[test]
fn the_type_picks_the_class() {
    let ctx = &registered_context();
    let i1 = IntegerType::get(ctx, 1, Signedness::Signless).into();
    let truth = ParamKey::boolean(ctx, true);
    let mask = ParamKey::vector(ctx, Dtype::Bool, &[CtLane::Bool(true)]);
    let stored = truth.retyped(ctx, bool_storage(ctx));
    let flag = truth.retyped(ctx, i1);
    for held in [truth, mask, stored] {
        assert!(held.isa::<SIMDAttr>(ctx) && held.is_constant(ctx));
        assert!(held.value(ctx).is_none());
        assert_eq!(held.retyped(ctx, i1), flag);
        assert_eq!(flag.retyped(ctx, held.ty(ctx)), held);
    }
    assert!(flag.isa::<IntegerAttr>(ctx));
    // A `ui8` and an `index` hold no `bool` lane.
    for ty in [named_types::ui8(ctx), IndexType::get(ctx).into()] {
        assert!(truth.retyped(ctx, ty).isa::<SIMDAttr>(ctx));
    }
}

/// A `bool` lane is a scalar at each of its types, and a vector at a `SIMD`
/// and its storage, which an aggregate holds as a `Bool`.
#[test]
fn a_bool_lane_is_read_by_its_type() {
    let ctx = &registered_context();
    let truth = ParamKey::boolean(ctx, true);
    let mask = ParamKey::vector(ctx, Dtype::Bool, &[CtLane::Bool(true)]);
    let storage = bool_storage(ctx);
    let stored = truth.retyped(ctx, storage);
    let lanes = Some((Dtype::Bool, vec![CtLane::Bool(true)]));
    for (held, vector, typed) in [
        (truth, None, truth),
        (mask, lanes.clone(), mask),
        (stored, lanes.clone(), truth),
    ] {
        assert_eq!(held.as_scalar(ctx), Some(ScalarValue::Bool(true)));
        assert_eq!(held.as_bool(ctx), Some(true));
        assert_eq!(held.lanes(ctx), lanes);
        assert_eq!(held.as_vector(ctx), vector);
        assert_eq!(self_typed(ctx, held), Ok(typed));
        assert_eq!(nested_key(ctx, held), Some(typed));
    }
    assert_eq!(field(ctx, mask, MLIR_VALUE_FIELD, storage), Ok(stored));
    let spelled = |key| value_expr(ctx, key, Default::default()).map(|it| it.kind);
    assert_eq!(spelled(truth), Some(ExprKind::Bool(true)));
    assert!(matches!(spelled(mask), Some(ExprKind::Call { .. })));
}

/// Upstream's `SIMDAttr::verify`: the type is a known vector's, each value is
/// of its dtype, and there are as many as its lanes. The text gives a lane the
/// type's dtype, so it spells no constant of another.
#[test]
fn lanes_are_those_of_the_type() {
    let ctx = &registered_context();
    let refusal = |ty, dtype, count| {
        let values = vec![
            DTypeValue {
                dtype: PayloadDtype(dtype),
                lane: PayloadLane::Int(Wide(1)),
            };
            count
        ];
        let held: AttrObj = Box::new(SIMDAttr { values, ty });
        verify_attr(&*held, ctx)
            .err()
            .map(|error| error.err.to_string())
    };
    let pair = simd(ctx, Dtype::Int32, 2);
    assert_eq!(refusal(pair, Dtype::Int32, 2), None);
    for (ty, dtype, count, expected) in [
        (
            pair,
            Dtype::Int64,
            2,
            "all elements must have dtype int32 but the first element is int64",
        ),
        (
            pair,
            Dtype::Int32,
            1,
            "wrong number of elements, got 1 but expected 2",
        ),
        (
            TypeType::get(ctx).into(),
            Dtype::Int32,
            1,
            "SIMD attribute requires fully-resolved SIMD type",
        ),
    ] {
        assert_eq!(refusal(ty, dtype, count).as_deref(), Some(expected));
    }
}

/// `!kgen.scalar<bool>`.
fn bool_storage(ctx: &Context) -> TypeHandle {
    let dtype = SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool));
    SimdType::get(ctx, SimdWidthSlot::Known(1), dtype).into()
}
