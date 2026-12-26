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

use mojito_common::literal::IntLiteral;
use mojito_types::ct::{CtLane, CtValue, ScalarConversion};
use mojito_types::types::{SimdDtype, SimdWidth, Ty, kgen_simd_slots, simd_storage};

use crate::fold::rules::ct_const;
use crate::value::Const;

/// What the truth test of a value of type `operand` lowers to; `None` for a literal of a symbolic
/// value, and for a type with no one-lane storage.
#[derive(Debug, Clone, PartialEq)]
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
        storage: Ty,
        in_storage: bool,
        zero: Option<Const>,
    },
}

/// What the truth test of a value of type `operand` lowers to.
pub fn truth_lowering(operand: &Ty) -> Option<TruthLowering> {
    if operand.is_bool() {
        return Some(TruthLowering::Itself);
    }
    if let Some(literal) = literal_value(operand) {
        let CtValue::Bool(truth) = literal.folded_conversion(ScalarConversion::Bool)? else {
            return None;
        };
        return Some(TruthLowering::Constant(truth));
    }
    let in_storage = kgen_simd_slots(operand.kind()).is_some();
    let storage = if in_storage {
        operand.clone()
    } else {
        simd_storage(operand)?
    };
    let Some((dtype, SimdWidth::Known(1))) = kgen_simd_slots(storage.kind()) else {
        return None;
    };
    let zero = match dtype {
        SimdDtype::Known(dtype) => {
            let lane = CtLane::from_value(&CtValue::IntLiteral(IntLiteral::from(0)), dtype)?;
            Some(ct_const(
                CtValue::Simd {
                    dtype,
                    lanes: vec![lane],
                },
                &storage,
            )?)
        }
        SimdDtype::Expr(_) => None,
    };
    Some(TruthLowering::Compare {
        storage,
        in_storage,
        zero,
    })
}

/// The literal `Self(0)` materializes at a symbolic `dtype`.
pub fn zero_literal() -> IntLiteral {
    IntLiteral::from(0)
}

/// The value a numeric literal type carries, `None` for any other type and
/// for a literal of a symbolic value.
fn literal_value(ty: &Ty) -> Option<CtValue> {
    ty.int_literal_value()
        .map(|value| CtValue::IntLiteral(value.clone()))
        .or_else(|| {
            ty.float_literal_value()
                .map(|value| CtValue::FloatLiteral(value.clone()))
        })
}
