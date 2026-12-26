//! The conversions of an exact literal to a vector: `#pop.int_literal_convert`
//! and `#pop<float_literal_convert>`, and the literal beside a `SIMD`
//! operand, which the operator's `rhs: Self` converts.

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::lang_items::LangMethod;
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::param_expr::{ParamError, ParamOp};
use mojito_types::types::laneless_simd_message;

use super::domain::{int_domain, known, laneless_dtype, spelled, storage, value_type, vector};
use super::operator::node;
use super::scalar::literal_vector;
use super::struct_value::{apply, struct_value};
use super::value::{PayloadValue, constant, constant_of, spelled_value, typed_constant};
use super::{ParamKey, ParamPayload, PayloadField, PayloadNode};
use crate::kgen::memory::is_parametric;
use crate::kgen::types::{SimdType, TypeType};
use crate::pop::types::{FloatLiteralType, IntLiteralType};
use crate::types::isa;

/// `op`, `#pop.int_literal_convert` or `#pop<float_literal_convert>`, of
/// `literal` at the `!kgen.simd` storage type `result` names.
///
/// It is the storage of the vector holding the literal in every lane once
/// both are constant, and otherwise the node, a value of that type.
pub fn literal_convert(
    ctx: &Context,
    op: ParamOp,
    result: ParamKey,
    literal: ParamKey,
) -> Result<ParamKey, ParamError> {
    let mismatch = |expected: String, found: ParamKey| ParamError::TypeMismatch {
        operation: op.name().to_string(),
        expected,
        found: spelled(ctx, found.get(ctx).ty),
    };
    let held = literal.get(ctx).ty;
    let (converts, expected): (_, TypeHandle) = if op == ParamOp::IntLiteralConvert {
        let expected = IntLiteralType::get(ctx).into();
        (isa::<IntLiteralType>(ctx, held), expected)
    } else {
        let expected = FloatLiteralType::get(ctx).into();
        (isa::<FloatLiteralType>(ctx, held), expected)
    };
    if !converts {
        return Err(mismatch(spelled(ctx, expected), literal));
    }
    let (PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty))) =
        &result.get(ctx).node
    else {
        return Err(mismatch("a type".to_string(), result));
    };
    if let Some(dtype) = laneless_dtype(ctx, *ty) {
        return Err(ParamError::Unsupported(format!(
            "{} are not supported yet",
            laneless_simd_message(dtype)
        )));
    }
    match (&result.get(ctx).node, literal.get(ctx).node.as_constant()) {
        (PayloadNode::Constant(_), Some(value)) => {
            let vector = storage(ctx, *ty)
                .or_else(|| vector(ctx, *ty))
                .and_then(|vector| known(ctx, &vector))
                .and_then(|(dtype, width)| literal_vector(op, value, dtype, width))
                .ok_or_else(|| {
                    ParamError::Unsupported(format!(
                        "'{}' of '{}' at '{}' has no compile-time value",
                        op.name(),
                        spelled_value(ctx, value),
                        spelled(ctx, *ty)
                    ))
                })?;
            typed_constant(ctx, vector, *ty)
        }
        _ => Ok(node(ctx, value_type(ctx, *ty), op, vec![result, literal])),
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
        return literal_vector(op, &slot, dtype, width)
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
