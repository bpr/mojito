//! What a scalar's truth test lowers to: the `__bool__` body it stands for.
//!
//! `mojito.scalar_truth` to `Bool` is the truthiness test the emitter emits
//! for a numeric scalar, a numeric literal, or a `Bool`, where upstream's IR
//! generation calls the operand's `@always_inline("builtin")` `__bool__` and
//! inlines it on the spot, so `LowerLIT`'s output holds only that body. The
//! dialects' `lower-lit` writes it by this rule ([`truth_lowering`]):
//! `SIMD.__bool__`'s `pop.cmp ne` of the operand's storage (or of a
//! `!kgen.simd` operand itself) against `Self(0)`'s, a `pop.cmp ne`, and the
//! `Bool` built from the mask (a width-one `pop.simd.reduce_or` is the mask
//! itself); a literal's test, which upstream folds at compile time, as its
//! `kgen.param_constant`; and a `Bool`'s, whose `__bool__` returns `self`, as the value
//! itself.
//!
//! A `Scalar[dtype]` of a symbolic `dtype` compares against `Self(0)` as
//! `SIMD.__init__(IntLiteral)` writes it, `#pop.int_literal_convert<0>` at the
//! operand's storage, a `mojito.literal_materialize` each instance folds.
//!
//! A literal of a symbolic value, whose `IntLiteral.__bool__` is a
//! `#pop<int_literal_cmp>` expression no op has a form for, stays for the
//! elaborator's instances. Concrete verification refuses
//! `mojito.scalar_truth`.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;
use mojito_common::literal::IntLiteral;

use crate::kgen::param::ParamKey;
use crate::kgen::param::domain::{is_struct, literal_slot, storage, vector};
use crate::kgen::param::scalar::converted_lanes;
use crate::kgen::param::value::{PayloadValue, constant_of, float_literal, int_literal};
use crate::kgen::types::{SimdDtypeSlot, SimdType, SimdWidthSlot};

/// What a scalar's truth test lowers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TruthLowering {
    /// A `Bool`'s test, whose `__bool__` returns `self`: a copy of the
    /// value itself.
    Itself,
    /// A literal's test, folded at compile time.
    Constant(bool),
    /// `SIMD.__bool__`: the `pop.cmp ne` of the one-lane `storage` (the
    /// operand itself when `in_storage`, else its `_mlir_value` field)
    /// against `Self(0)`, the constant `zero`, or, at a symbolic `dtype`,
    /// the literal 0 materialized at the storage
    /// ([`zero_literal`]), and the `Bool` built from the mask.
    Compare {
        storage: TypeHandle,
        in_storage: bool,
        zero: Option<ParamKey>,
    },
}

/// What the truth test of a value of type `operand` lowers to; `None` for a
/// literal of a symbolic value, and for a type with no one-lane storage.
pub fn truth_lowering(ctx: &Context, operand: TypeHandle) -> Option<TruthLowering> {
    if is_struct(ctx, operand, LangItem::Bool) {
        return Some(TruthLowering::Itself);
    }
    if let Some((_, value)) = literal_slot(ctx, operand) {
        return literal_truth(ctx, value).map(TruthLowering::Constant);
    }
    let held = storage(ctx, operand);
    let in_storage = held.is_some();
    let SimdType { width, dtype } = held.or_else(|| vector(ctx, operand))?;
    if width != SimdWidthSlot::Known(1) {
        return None;
    }
    let zero = match &dtype {
        SimdDtypeSlot::Known(dtype) => {
            let zero = PayloadValue::PopIntLiteral(zero_literal().to_string());
            let zero = constant_of(ctx, zero).ok()?;
            Some(converted_lanes(ctx, zero, dtype.0, 1)?)
        }
        SimdDtypeSlot::Expr(_) => None,
        SimdDtypeSlot::Address => return None,
    };
    Some(TruthLowering::Compare {
        storage: SimdType::get(ctx, width, dtype).into(),
        in_storage,
        zero,
    })
}

/// The literal `Self(0)` materializes at a symbolic `dtype`.
pub fn zero_literal() -> IntLiteral {
    IntLiteral::from(0)
}

/// Whether the numeric literal `value` is not zero.
fn literal_truth(ctx: &Context, value: ParamKey) -> Option<bool> {
    match value.value(ctx)? {
        PayloadValue::PopIntLiteral(text) => Some(!int_literal(text).ok()?.is_zero()),
        PayloadValue::PopFloatLiteral(text) => Some(!float_literal(text).ok()?.is_zero()),
        _ => None,
    }
}
