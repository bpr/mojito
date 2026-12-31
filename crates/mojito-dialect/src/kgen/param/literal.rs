//! The operators that give every lane of a vector one value, and those over
//! `!pop` literals.
//!
//! The conversions of an exact literal (`#pop.int_literal_convert` and
//! `#pop<float_literal_convert>`) are among them. Here too are the literal
//! beside a `SIMD` operand, which the operator's `rhs: Self` converts, and
//! the attributes over one literal.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::{Dtype, InfixOp};
use mojito_ast::lang_items::LangMethod;
use mojito_common::literal::{FloatLiteral, IntLiteral};

use super::ParamKey;
use super::arithmetic::{ExactNumber, fold_float_literal, fold_int_literal};
use super::attrs::SIMDSplatAttr;
use super::domain::{held_vector, int_domain, known, require_lanes, spelled, spelled_type, vector};
use super::error::ParamError;
use super::scalar::{cast_lanes, compare, converted_lanes, unsupported};
use super::struct_value::{apply, struct_value};
use super::type_value::type_shape;
use super::value::{
    PayloadValue, constant_of, float_literal, int_literal, spelled_constant, typed_constant,
};
use crate::kgen::types::{SimdType, TypeType};
use crate::kgen::utils::is_parametric;
use crate::library_names::MLIR_VALUE_FIELD;
use crate::lit::attrs::PayloadField;
use crate::pop::attrs::{
    CastAttr, FloatLiteralBinAttr, FloatLiteralCmpAttr, FloatLiteralConvertAttr,
    FloatLiteralIsaAttr, FloatToIntLiteralAttr, IntLiteralBinAttr, IntLiteralCmpAttr,
    IntLiteralConvertAttr, IntToFloatLiteralAttr,
};
use crate::pop::enums::{
    FloatLiteralBinKind, FloatLiteralCmpPred, FloatLiteralSpecialValues, IntLiteralBinKind,
    IntLiteralCmpPred,
};
use crate::pop::types::{FloatLiteralType, IntLiteralType};

impl IntLiteralConvertAttr {
    /// The `!pop.int_literal` `input` in every lane of the `!kgen.simd` type
    /// `ty`: the constant once both are closed, and otherwise the node.
    ///
    /// # Errors
    ///
    /// An `input` of another type, and lanes the literal has no value in.
    pub fn get(ctx: &Context, ty: TypeHandle, input: ParamKey) -> Result<ParamKey, ParamError> {
        let operation = "int_literal_convert";
        require_type(ctx, operation, input, IntLiteralType::get(ctx).into())?;
        let lanes = every_lane(ctx, operation, (input, ty), converted_lanes)?;
        Ok(lanes.unwrap_or_else(|| ParamKey::new(ctx, Self { ty, input })))
    }
}

impl FloatLiteralConvertAttr {
    /// The `!pop.float_literal` `input` in every lane of the `!kgen.simd` type
    /// `ty`: the constant once both are closed, and otherwise the node.
    ///
    /// # Errors
    ///
    /// An `input` of another type, and lanes the literal has no value in.
    pub fn get(ctx: &Context, ty: TypeHandle, input: ParamKey) -> Result<ParamKey, ParamError> {
        let operation = "float_literal_convert";
        require_type(ctx, operation, input, FloatLiteralType::get(ctx).into())?;
        let lanes = every_lane(ctx, operation, (input, ty), converted_lanes)?;
        Ok(lanes.unwrap_or_else(|| ParamKey::new(ctx, Self { ty, input })))
    }
}

impl SIMDSplatAttr {
    /// The one-lane `arg` in every lane of the `!kgen.simd` type `ty`: `arg`
    /// itself where `ty` is its type, the constant once both are closed, and
    /// otherwise the node.
    ///
    /// # Errors
    ///
    /// Lanes `arg` has no value in.
    pub fn get(ctx: &Context, arg: ParamKey, ty: TypeHandle) -> Result<ParamKey, ParamError> {
        require_lanes(ctx, ty)?;
        if arg.ty(ctx) == ty {
            return Ok(arg);
        }
        let lanes = every_lane(ctx, "simd_splat", (arg, ty), cast_lanes)?;
        Ok(lanes.unwrap_or_else(|| ParamKey::new(ctx, Self { arg, ty })))
    }
}

impl CastAttr {
    /// The one-lane `arg` converted to the `!kgen.simd` type `ty`: `arg` itself
    /// where `ty` is its type, the constant once both are closed, and otherwise
    /// the node.
    ///
    /// # Errors
    ///
    /// Lanes `arg` has no value in.
    pub fn get(ctx: &Context, arg: ParamKey, ty: TypeHandle) -> Result<ParamKey, ParamError> {
        require_lanes(ctx, ty)?;
        if arg.ty(ctx) == ty {
            return Ok(arg);
        }
        let lanes = every_lane(ctx, "cast", (arg, ty), cast_lanes)?;
        Ok(lanes.unwrap_or_else(|| ParamKey::new(ctx, Self { arg, ty })))
    }
}

impl FloatLiteralIsaAttr {
    /// Whether the `!pop.float_literal` `input` is of `kind`, a `Bool` once it
    /// is constant. A literal is finite, so none is not a number.
    ///
    /// # Errors
    ///
    /// An `input` of another type.
    pub fn get(
        ctx: &Context,
        kind: FloatLiteralSpecialValues,
        input: ParamKey,
    ) -> Result<ParamKey, ParamError> {
        let operation = format!("float_literal_isa_{}", kind.mnemonic());
        require_type(ctx, &operation, input, FloatLiteralType::get(ctx).into())?;
        let Some(PayloadValue::PopFloatLiteral(text)) = input.value(ctx) else {
            return Ok(ParamKey::new(ctx, Self { kind, input }));
        };
        let value = float_of(text)?;
        let holds = match kind {
            FloatLiteralSpecialValues::Nan => false,
            FloatLiteralSpecialValues::NegZero => value.is_negative_zero(),
            FloatLiteralSpecialValues::Normal => !value.is_negative_zero(),
        };
        Ok(ParamKey::boolean(ctx, holds))
    }
}

impl IntToFloatLiteralAttr {
    /// The `!pop.int_literal` `input` as a `!pop.float_literal`, folded once it
    /// is constant.
    ///
    /// # Errors
    ///
    /// An `input` of another type.
    pub fn get(ctx: &Context, input: ParamKey) -> Result<ParamKey, ParamError> {
        let literal = IntLiteralType::get(ctx).into();
        require_type(ctx, "int_to_float_literal", input, literal)?;
        match input.value(ctx) {
            Some(PayloadValue::PopIntLiteral(digits)) => {
                let value = FloatLiteral::from_int(&int_of(digits)?);
                constant_of(ctx, PayloadValue::PopFloatLiteral(value.to_string()))
            }
            _ => Ok(ParamKey::new(ctx, Self { input })),
        }
    }
}

impl FloatToIntLiteralAttr {
    /// The `!pop.float_literal` `input` truncated toward zero, folded once it is
    /// constant.
    ///
    /// # Errors
    ///
    /// An `input` of another type.
    pub fn get(ctx: &Context, input: ParamKey) -> Result<ParamKey, ParamError> {
        let literal = FloatLiteralType::get(ctx).into();
        require_type(ctx, "float_to_int_literal", input, literal)?;
        match input.value(ctx) {
            Some(PayloadValue::PopFloatLiteral(text)) => {
                let value = float_of(text)?.trunc_to_int();
                constant_of(ctx, PayloadValue::PopIntLiteral(value.to_string()))
            }
            _ => Ok(ParamKey::new(ctx, Self { input })),
        }
    }
}

impl IntLiteralBinAttr {
    /// `lhs oper rhs`, folded exactly once both are constant.
    ///
    /// As upstream folds them, a division or a remainder by zero, a shift by a
    /// negative amount, and a negative power of zero are `0`. Any other closed
    /// operation with no value stays the node: a negative power, and a shift too
    /// wide to hold.
    ///
    /// # Errors
    ///
    /// An operand that is no `!pop.int_literal`.
    pub fn get(
        ctx: &Context,
        lhs: ParamKey,
        rhs: ParamKey,
        oper: IntLiteralBinKind,
    ) -> Result<ParamKey, ParamError> {
        use IntLiteralBinKind::{FloorDiv, Lshift, Mod, Pow, Rshift};
        let literal = IntLiteralType::get(ctx).into();
        require_type(ctx, oper.mnemonic(), lhs, literal)?;
        require_type(ctx, oper.mnemonic(), rhs, literal)?;
        if let (Some(PayloadValue::PopIntLiteral(left)), Some(PayloadValue::PopIntLiteral(right))) =
            (lhs.value(ctx), rhs.value(ctx))
        {
            let (left, right) = (int_of(left)?, int_of(right)?);
            let folds_to_zero = match oper {
                FloorDiv | Mod => right.is_zero(),
                Lshift | Rshift => right.is_negative(),
                Pow => left.is_zero() && right.is_negative(),
                _ => false,
            };
            let folded = if folds_to_zero {
                Ok(ExactNumber::Int(IntLiteral::from(0_i64)))
            } else {
                fold_int_literal(oper.infix(), &left, &right)
            };
            if let Ok(ExactNumber::Int(value)) = folded {
                return constant_of(ctx, PayloadValue::PopIntLiteral(value.to_string()));
            }
        }
        Ok(ParamKey::new(ctx, Self { lhs, rhs, oper }))
    }
}

impl IntLiteralCmpAttr {
    /// Whether `lhs` compares to `rhs` as `pred`, a `Bool` once both are
    /// constant.
    ///
    /// # Errors
    ///
    /// An operand that is no `!pop.int_literal`.
    pub fn get(
        ctx: &Context,
        pred: IntLiteralCmpPred,
        lhs: ParamKey,
        rhs: ParamKey,
    ) -> Result<ParamKey, ParamError> {
        let literal = IntLiteralType::get(ctx).into();
        let holds = compared(ctx, (pred.mnemonic(), pred.infix()), (lhs, rhs), literal)?;
        Ok(holds.unwrap_or_else(|| ParamKey::new(ctx, Self { pred, lhs, rhs })))
    }
}

impl FloatLiteralBinAttr {
    /// `lhs oper rhs`, folded exactly once both are constant. A closed division
    /// by zero, which upstream folds to a value no exact rational is, stays the
    /// node.
    ///
    /// # Errors
    ///
    /// An operand that is no `!pop.float_literal`.
    pub fn get(
        ctx: &Context,
        lhs: ParamKey,
        rhs: ParamKey,
        oper: FloatLiteralBinKind,
    ) -> Result<ParamKey, ParamError> {
        let literal = FloatLiteralType::get(ctx).into();
        require_type(ctx, oper.mnemonic(), lhs, literal)?;
        require_type(ctx, oper.mnemonic(), rhs, literal)?;
        if let (
            Some(PayloadValue::PopFloatLiteral(left)),
            Some(PayloadValue::PopFloatLiteral(right)),
        ) = (lhs.value(ctx), rhs.value(ctx))
            && let Ok(value) = fold_float_literal(oper.infix(), &float_of(left)?, &float_of(right)?)
        {
            return constant_of(ctx, PayloadValue::PopFloatLiteral(value.to_string()));
        }
        Ok(ParamKey::new(ctx, Self { lhs, rhs, oper }))
    }
}

impl FloatLiteralCmpAttr {
    /// Whether `lhs` compares to `rhs` as `pred`, a `Bool` once both are
    /// constant.
    ///
    /// # Errors
    ///
    /// An operand that is no `!pop.float_literal`.
    pub fn get(
        ctx: &Context,
        pred: FloatLiteralCmpPred,
        lhs: ParamKey,
        rhs: ParamKey,
    ) -> Result<ParamKey, ParamError> {
        let literal = FloatLiteralType::get(ctx).into();
        let holds = compared(ctx, (pred.mnemonic(), pred.infix()), (lhs, rhs), literal)?;
        Ok(holds.unwrap_or_else(|| ParamKey::new(ctx, Self { pred, lhs, rhs })))
    }
}

/// `operand`, a literal constant, materialized at the `SIMD` type `other`,
/// as the pin's implicit `SIMD.__init__(IntLiteral)` and
/// `SIMD.__init__(FloatLiteral)` fold it, splatting across the lanes.
///
/// Any other operand, or one beside an integer, which the polynomial
/// converts, is itself. At a `SIMD` whose dtype or width is still symbolic
/// the materialized literal is that `__init__`'s struct value, which folds
/// to the vector once the type closes.
pub fn literal_at(ctx: &Context, operand: ParamKey, other: TypeHandle) -> ParamKey {
    let (Some(value), Some(vector), None) = (
        operand.value(ctx),
        vector(ctx, other),
        int_domain(ctx, other),
    ) else {
        return operand;
    };
    let (convert, init, slot): (fn(&_, _, _) -> _, _, _) = match value {
        PayloadValue::IntLiteral(digits) => (
            IntLiteralConvertAttr::get,
            LangMethod::SimdFromIntLiteral,
            PayloadValue::PopIntLiteral(digits.clone()),
        ),
        PayloadValue::FloatLiteral(text) => (
            FloatLiteralConvertAttr::get,
            LangMethod::SimdFromFloatLiteral,
            PayloadValue::PopFloatLiteral(text.clone()),
        ),
        _ => return operand,
    };
    let Ok(literal) = constant_of(ctx, slot) else {
        return operand;
    };
    if let Some((dtype, width)) = known(ctx, &vector) {
        return converted_lanes(ctx, literal, dtype, width)
            .map_or(operand, |value| value.retyped(ctx, other));
    }
    let storage = SimdType::get(ctx, vector.width, vector.dtype).into();
    let converted = convert(ctx, storage, literal);
    converted.map_or(operand, |value| {
        let args = vec![
            type_shape(ctx, other, TypeType::get(ctx).into()),
            literal,
            operand,
        ];
        let spelling = apply(ctx, init.symbol(), args, other);
        let field = PayloadField {
            name: MLIR_VALUE_FIELD.to_string(),
            value,
        };
        struct_value(ctx, &[field], spelling)
    })
}

/// The storage of the vector of the type `ty` that `lanes` gives the constant
/// `value`, for `operation`; `None` while either is open.
fn every_lane(
    ctx: &Context,
    operation: &str,
    (value, ty): (ParamKey, TypeHandle),
    lanes: fn(&Context, ParamKey, Dtype, i64) -> Option<ParamKey>,
) -> Result<Option<ParamKey>, ParamError> {
    require_lanes(ctx, ty)?;
    if !value.is_constant(ctx) || is_parametric(ctx, ty) {
        return Ok(None);
    }
    let vector = held_vector(ctx, ty)
        .and_then(|vector| known(ctx, &vector))
        .and_then(|(dtype, width)| lanes(ctx, value, dtype, width))
        .ok_or_else(|| {
            unsupported(&format!(
                "'{operation}' of '{}' at '{}' has no compile-time value",
                spelled_constant(ctx, value),
                spelled_type(ctx, ty)
            ))
        })?;
    typed_constant(ctx, vector, ty).map(Some)
}

/// The `Bool` that says whether two operands of the `!pop` literal type
/// `literal` compare as the operator of the comparison `name`; `None` while
/// either is open.
fn compared(
    ctx: &Context,
    (name, op): (&str, InfixOp),
    (lhs, rhs): (ParamKey, ParamKey),
    literal: TypeHandle,
) -> Result<Option<ParamKey>, ParamError> {
    require_type(ctx, name, lhs, literal)?;
    require_type(ctx, name, rhs, literal)?;
    let exact = |side: ParamKey| match side.value(ctx)? {
        PayloadValue::PopIntLiteral(digits) => {
            constant_of(ctx, PayloadValue::IntLiteral(digits.clone())).ok()
        }
        PayloadValue::PopFloatLiteral(text) => {
            constant_of(ctx, PayloadValue::FloatLiteral(text.clone())).ok()
        }
        _ => None,
    };
    let Some((left, right)) = exact(lhs).zip(exact(rhs)) else {
        return Ok(None);
    };
    let holds = compare(ctx, op, left, right)?;
    Ok(Some(ParamKey::boolean(ctx, holds)))
}

/// The exact integer `digits` spell.
fn int_of(digits: &str) -> Result<IntLiteral, ParamError> {
    int_literal(digits).map_err(|error| unsupported(&error.to_string()))
}

/// The exact rational `text` spells.
fn float_of(text: &str) -> Result<FloatLiteral, ParamError> {
    float_literal(text).map_err(|error| unsupported(&error.to_string()))
}

/// Refuse an operand of `operation` whose type is not `expected`.
fn require_type(
    ctx: &Context,
    operation: &str,
    operand: ParamKey,
    expected: TypeHandle,
) -> Result<(), ParamError> {
    let found = operand.ty(ctx);
    if found == expected {
        return Ok(());
    }
    Err(ParamError::TypeMismatch {
        operation: operation.to_string(),
        expected: spelled(ctx, expected),
        found: spelled(ctx, found),
    })
}
