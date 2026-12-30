//! The operators that give every lane of a vector one value.
//!
//! The conversions of an exact literal (`#pop.int_literal_convert` and
//! `#pop<float_literal_convert>`) are among them. Here too are the literal
//! beside a `SIMD` operand, which the operator's `rhs: Self` converts, and
//! the attributes over one literal.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangMethod;
use mojito_common::literal::FloatLiteral;

use super::attrs::SIMDSplatAttr;
use super::domain::{held_vector, int_domain, known, require_lanes, spelled, spelled_type, vector};
use super::error::ParamError;
use super::operator::node;
use super::param_op::ParamOp;
use super::scalar::{cast_lanes, converted_lanes, unsupported};
use super::struct_value::{apply, struct_value};
use super::type_value::type_shape;
use super::value::{
    PayloadValue, constant, constant_of, float_literal, int_literal, spelled_value, typed_constant,
};
use super::{ParamKey, PayloadField};
use crate::kgen::types::{SimdType, TypeType};
use crate::kgen::utils::is_parametric;
use crate::library_names::MLIR_VALUE_FIELD;
use crate::pop::attrs::{
    CastAttr, FloatLiteralConvertAttr, FloatLiteralIsaAttr, FloatLiteralSpecialValues,
    IntLiteralConvertAttr,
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
    /// The one-lane `arg` in every lane of the `!kgen.simd` type `ty`: the
    /// constant once both are closed, and otherwise the node.
    ///
    /// # Errors
    ///
    /// Lanes `arg` has no value in.
    pub fn get(ctx: &Context, arg: ParamKey, ty: TypeHandle) -> Result<ParamKey, ParamError> {
        let lanes = every_lane(ctx, "simd_splat", (arg, ty), cast_lanes)?;
        Ok(lanes.unwrap_or_else(|| ParamKey::new(ctx, Self { arg, ty })))
    }
}

impl CastAttr {
    /// The one-lane `arg` converted to the `!kgen.simd` type `ty`: the constant
    /// once both are closed, and otherwise the node.
    ///
    /// # Errors
    ///
    /// Lanes `arg` has no value in.
    pub fn get(ctx: &Context, arg: ParamKey, ty: TypeHandle) -> Result<ParamKey, ParamError> {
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
        let value = float_literal(text).map_err(|error| unsupported(&error.to_string()))?;
        let holds = match kind {
            FloatLiteralSpecialValues::Nan => false,
            FloatLiteralSpecialValues::NegZero => value.is_negative_zero(),
            FloatLiteralSpecialValues::Normal => !value.is_negative_zero(),
        };
        constant_of(ctx, PayloadValue::Bool(holds))
    }
}

/// `op`, `#pop<int_to_float_literal>` or `#pop<float_to_int_literal>`: the
/// literal of one kind as the other's, truncated toward zero.
///
/// It is folded once the operand is constant.
pub fn literal_kind_change(
    ctx: &Context,
    op: ParamOp,
    literal: ParamKey,
) -> Result<ParamKey, ParamError> {
    let int: TypeHandle = IntLiteralType::get(ctx).into();
    let float: TypeHandle = FloatLiteralType::get(ctx).into();
    let (operand, ty) = if op == ParamOp::IntToFloatLiteral {
        (int, float)
    } else {
        (float, int)
    };
    require_type(ctx, op.name(), literal, operand)?;
    let folded = match literal.value(ctx) {
        Some(PayloadValue::PopIntLiteral(digits)) => int_literal(digits).map(|value| {
            let value = FloatLiteral::from_int(&value);
            PayloadValue::PopFloatLiteral(value.to_string())
        }),
        Some(PayloadValue::PopFloatLiteral(text)) => float_literal(text)
            .map(|value| PayloadValue::PopIntLiteral(value.trunc_to_int().to_string())),
        _ => return Ok(node(ctx, ty, op, vec![literal])),
    };
    constant_of(
        ctx,
        folded.map_err(|error| unsupported(&error.to_string()))?,
    )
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
    if let Some((dtype, width)) = known(ctx, &vector) {
        return converted_lanes(&slot, dtype, width)
            .map_or(operand, |value| constant(ctx, other, value));
    }
    let converted = constant_of(ctx, slot).and_then(|literal| {
        let storage = SimdType::get(ctx, vector.width, vector.dtype).into();
        convert(ctx, storage, literal).map(|value| (literal, value))
    });
    converted.map_or(operand, |(literal, value)| {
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
    lanes: fn(&PayloadValue, Dtype, i64) -> Option<PayloadValue>,
) -> Result<Option<ParamKey>, ParamError> {
    require_lanes(ctx, ty)?;
    let Some(constant) = value.value(ctx).filter(|_| !is_parametric(ctx, ty)) else {
        return Ok(None);
    };
    let vector = held_vector(ctx, ty)
        .and_then(|vector| known(ctx, &vector))
        .and_then(|(dtype, width)| lanes(constant, dtype, width))
        .ok_or_else(|| {
            unsupported(&format!(
                "'{operation}' of '{}' at '{}' has no compile-time value",
                spelled_value(ctx, constant),
                spelled_type(ctx, ty)
            ))
        })?;
    typed_constant(ctx, vector, ty).map(Some)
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
