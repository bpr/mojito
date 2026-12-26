//! The operators that give every lane of a vector one value.
//!
//! The conversions of an exact literal (`#pop.int_literal_convert` and
//! `#pop<float_literal_convert>`) are among them. Here too are the literal
//! beside a `SIMD` operand, which the operator's `rhs: Self` converts, and
//! the attributes over one literal.

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::lang_items::LangMethod;
use mojito_common::literal::FloatLiteral;
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::param_expr::{ParamError, ParamOp};
use mojito_types::types::Ty;

use super::domain::{
    closed_type, int_domain, known, lane_type, spelled, spelled_type, storage, value_type, vector,
};
use super::operator::node;
use super::scalar::{lane_vector, unsupported};
use super::struct_value::{apply, struct_value};
use super::value::{
    PayloadValue, constant, constant_of, float_literal, int_literal, spelled_value, typed_constant,
};
use super::{ParamKey, ParamPayload, PayloadField, PayloadNode};
use crate::kgen::memory::is_parametric;
use crate::kgen::types::{SimdType, TypeType};
use crate::pop::types::{FloatLiteralType, IntLiteralType};

/// `op`, `#pop.int_literal_convert` or `#pop<float_literal_convert>`, of
/// `literal` at the `!kgen.simd` storage type `result` names.
pub fn literal_convert(
    ctx: &Context,
    op: ParamOp,
    result: ParamKey,
    literal: ParamKey,
) -> Result<ParamKey, ParamError> {
    let expected = if op == ParamOp::IntLiteralConvert {
        IntLiteralType::get(ctx).into()
    } else {
        FloatLiteralType::get(ctx).into()
    };
    require_type(ctx, op, literal, expected)?;
    lane_op(ctx, op, result, literal)
}

/// `op`, a literal conversion, `pop.simd.splat`, or `pop.cast`, of `value`
/// at the `!kgen.simd` storage type `result` names.
///
/// It is the storage of the vector holding the converted value in every lane
/// once both are constant, and otherwise the node, a value of that type.
pub fn lane_op(
    ctx: &Context,
    op: ParamOp,
    result: ParamKey,
    value: ParamKey,
) -> Result<ParamKey, ParamError> {
    let ty = lane_type(ctx, op, result)?;
    let closed = result.get(ctx).node.as_constant().is_some();
    let Some(constant) = value.get(ctx).node.as_constant().filter(|_| closed) else {
        return Ok(node(ctx, value_type(ctx, ty), op, vec![result, value]));
    };
    let vector = storage(ctx, ty)
        .or_else(|| vector(ctx, ty))
        .and_then(|vector| known(ctx, &vector))
        .and_then(|(dtype, width)| lane_vector(op, constant, dtype, width))
        .ok_or_else(|| {
            unsupported(&format!(
                "'{}' of '{}' at '{}' has no compile-time value",
                op.name(),
                spelled_value(ctx, constant),
                spelled_type(ctx, ty)
            ))
        })?;
    typed_constant(ctx, vector, ty)
}

/// `op`, a `#pop` attribute over one literal attribute: the conversion of
/// one kind of literal to the other, truncating toward zero, or a
/// `float_literal_isa` test.
///
/// It is folded once the operand is constant. A literal is finite, so
/// `isa<nan>` is always `False`.
pub fn literal_attribute(
    ctx: &Context,
    op: ParamOp,
    literal: ParamKey,
) -> Result<ParamKey, ParamError> {
    let int: TypeHandle = IntLiteralType::get(ctx).into();
    let float: TypeHandle = FloatLiteralType::get(ctx).into();
    let (operand, ty) = match op {
        ParamOp::IntToFloatLiteral => (int, float),
        ParamOp::FloatToIntLiteral => (float, int),
        _ => (float, closed_type(ctx, &Ty::bool())),
    };
    require_type(ctx, op, literal, operand)?;
    let folded = match literal.get(ctx).node.as_constant() {
        Some(PayloadValue::PopIntLiteral(digits)) => int_literal(digits).map(|value| {
            let value = FloatLiteral::from_int(&value);
            PayloadValue::PopFloatLiteral(value.to_string())
        }),
        Some(PayloadValue::PopFloatLiteral(text)) => float_literal(text).map(|value| match op {
            ParamOp::FloatToIntLiteral => {
                PayloadValue::PopIntLiteral(value.trunc_to_int().to_string())
            }
            ParamOp::FloatLiteralIsNegZero => PayloadValue::Bool(value.is_negative_zero()),
            ParamOp::FloatLiteralIsNormal => PayloadValue::Bool(!value.is_negative_zero()),
            _ => PayloadValue::Bool(false),
        }),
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
        operand.get(ctx).node.as_constant(),
        vector(ctx, other),
        int_domain(ctx, other),
    ) else {
        return operand;
    };
    let (op, init, slot) = match value {
        PayloadValue::IntLiteral(digits) => (
            ParamOp::IntLiteralConvert,
            LangMethod::SimdFromIntLiteral,
            PayloadValue::PopIntLiteral(digits.clone()),
        ),
        PayloadValue::FloatLiteral(text) => (
            ParamOp::FloatLiteralConvert,
            LangMethod::SimdFromFloatLiteral,
            PayloadValue::PopFloatLiteral(text.clone()),
        ),
        _ => return operand,
    };
    if let Some((dtype, width)) = known(ctx, &vector) {
        return lane_vector(op, &slot, dtype, width)
            .map_or(operand, |value| constant(ctx, other, value));
    }
    let converted = constant_of(ctx, slot).and_then(|literal| {
        let storage: TypeHandle = SimdType::get(ctx, vector.width, vector.dtype).into();
        literal_convert(ctx, op, type_shape(ctx, storage), literal).map(|value| (literal, value))
    });
    converted.map_or(operand, |(literal, value)| {
        let args = vec![type_shape(ctx, other), literal, operand];
        let spelling = apply(ctx, init.symbol(), args, other);
        let field = PayloadField {
            name: MLIR_VALUE_FIELD.to_string(),
            value,
        };
        struct_value(ctx, &[field], spelling)
    })
}

/// Refuse an operand of `op` whose type is not `expected`.
fn require_type(
    ctx: &Context,
    op: ParamOp,
    operand: ParamKey,
    expected: TypeHandle,
) -> Result<(), ParamError> {
    let found = operand.get(ctx).ty;
    if found == expected {
        return Ok(());
    }
    Err(ParamError::TypeMismatch {
        operation: op.name().to_string(),
        expected: spelled(ctx, expected),
        found: spelled(ctx, found),
    })
}

/// The type `ty`, no function's, as a parameter: a constant once it names no
/// parameter.
fn type_shape(ctx: &Context, ty: TypeHandle) -> ParamKey {
    let node = if is_parametric(ctx, ty) {
        PayloadNode::TypeShape(ty)
    } else {
        PayloadNode::Constant(PayloadValue::Type(ty))
    };
    let ty = TypeType::get(ctx).into();
    Uniqued::new(ctx, ParamPayload { ty, node })
}
