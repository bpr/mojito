//! The integer attributes, constants of a class of their own.

use pliron::builtin::types::{IntegerType, Signedness};
use pliron::utils::apint::{APInt, bw};

use super::*;
use crate::kgen::param::lane::CtLane;
use crate::kgen::param::value::{constant, nested_key, self_typed};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::mojito::IndexType;

/// An `index`, an `i1`, and a `ui8`, each from the constant it converts.
#[test]
fn a_constant_is_of_the_class_of_its_type() {
    let ctx = &registered_context();
    let (index, i1, ui8) = types(ctx);
    let byte = ParamKey::vector(ctx, Dtype::UInt8, &[CtLane::Int(200)]);
    let truth = ParamKey::boolean(ctx, true);
    let three = int(ctx, 3);
    assert_eq!(three.retyped(ctx, index), ParamKey::index(ctx, 3));
    for (from, at) in [(three, index), (truth, i1), (byte, ui8)] {
        let built = from.retyped(ctx, at);
        assert!(built.is_constant(ctx) && built.value(ctx).is_none());
        assert_eq!(built.ty(ctx), at);
        assert_eq!(built.lanes(ctx), from.lanes(ctx));
        assert_eq!(built.retyped(ctx, from.ty(ctx)), from);
        assert_eq!(nested_key(ctx, built), Some(built));
        assert_eq!(self_typed(ctx, built), Ok(built));
    }
    let other = constant(ctx, index, PayloadValue::RemovedArg);
    assert!(other.isa::<ParamNodeAttr>(ctx));
}

/// Upstream's `Int` and `index` of one number are two attributes, so two
/// values. An `i1` and a `Bool` hold one.
#[test]
fn an_index_is_no_int() {
    let ctx = &registered_context();
    let (_, i1, _) = types(ctx);
    let index = |value| ParamKey::index(ctx, value);
    assert!(!order::same_value(ctx, int(ctx, 3), index(3)));
    assert!(order::same_value(ctx, index(3), index(3)));
    let truth = |value| ParamKey::boolean(ctx, value);
    let flag = truth(true).retyped(ctx, i1);
    assert!(order::same_value(ctx, truth(true), flag));
    assert!(!order::same_value(ctx, truth(false), flag));
    assert!(!order::same(ctx, truth(true), flag));
}

/// An op's `i64` is a parameter expression too, one whose value no reader has.
#[test]
fn an_integer_of_another_width_is_a_constant_alone() {
    let ctx = &registered_context();
    let of = |width, signedness, value| {
        let ty = IntegerType::get(ctx, width, signedness);
        let value = APInt::from_i64(value, bw(width as usize));
        ParamKey::new(ctx, IntegerAttr::new(ty, value))
    };
    let five = of(64, Signedness::Signless, 5);
    assert!(five.is_constant(ctx) && five.value(ctx).is_none());
    assert!(five.as_scalar(ctx).is_none());
    assert_eq!(five.lanes(ctx), None);
    assert!(!order::same(ctx, five, of(64, Signedness::Signless, 6)));
    assert!(!order::same(ctx, five, of(32, Signedness::Signless, 5)));
    let byte = of(8, Signedness::Signless, -1);
    assert_eq!(byte.lanes(ctx), None);
    assert_eq!(spelled_param(ctx, byte), "-1");
    assert_eq!(
        spelled_param(ctx, of(8, Signedness::Unsigned, -1)),
        "[255] : SIMD[DType.uint8, 1]"
    );
}

/// A replacer that hands every parameter to [`Replacing::constant`].
struct Constants;

impl ParameterReplacer for Constants {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        walk.constant(key).map(Some)
    }
}

/// A constant with no parts is itself: the walk does not take it for an
/// expression and ask the replacer again.
#[test]
fn an_integer_replaces_to_itself() {
    let ctx = &registered_context();
    let (_, i1, _) = types(ctx);
    for key in [
        ParamKey::boolean(ctx, true).retyped(ctx, i1),
        ParamKey::index(ctx, 3),
    ] {
        assert_eq!(Replacing::new(ctx, &Constants).param(key), Ok(key));
    }
}

/// `index`, `i1`, and `ui8`.
fn types(ctx: &Context) -> (TypeHandle, TypeHandle, TypeHandle) {
    (
        IndexType::get(ctx).into(),
        IntegerType::get(ctx, 1, Signedness::Signless).into(),
        named_types::ui8(ctx),
    )
}
