//! A constant at the type that declares it: the literal `3` and `Int(3)`
//! bound to `n: Int` are one parameter.

use pliron::builtin::types::IntegerType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::{is_nominal_instance, struct_template};

use super::boolean::{bool_constant, image, truth};
use super::domain::{
    LiteralKind, bool_domain, is_function, is_string, is_struct, known, literal_slot, spelled_type,
    storage, value_type, vector,
};
use super::error::ParamError;
use super::lane::CtLane;
use super::scalar::cast_lanes;
use super::value::{
    PayloadValue, ScalarValue, nested, nested_key, self_typed, spelled_constant, type_of,
    typed_constant,
};
use super::{ParamKey, order};
use crate::kgen::types::{
    DTypeType, DeferredType, GeneratorType, NoneType, ParamListType, StringType,
    StructType as LiteralStructType, TargetType,
};
use crate::lit::types::{MetaType, StructType, TraitType};
use crate::mojito::{ComptimeListType, IndexType};
use crate::pop::types::{ArrayType, FloatLiteralType, IntLiteralType};
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// The constant `value` is where the type `ty` is declared, its literals
/// converted to it.
pub fn constant_as(ctx: &Context, value: ParamKey, ty: TypeHandle) -> Result<ParamKey, ParamError> {
    // A pack of callables' list holds each bound function's symbol, and a
    // `!kgen.simd` its own vector's lanes, an `Int`'s, a `UInt`'s, and a
    // `Float64`'s as the host scalar.
    let symbols = dyn_cast::<ParamListType>(ctx, ty).is_some_and(|list| is_function(ctx, list.0))
        && matches!(value.value(ctx), Some(PayloadValue::Tuple(values))
        if values.iter().all(|value| {
            matches!(value.value(ctx), Some(PayloadValue::FuncSymbol { .. }))
        }));
    if symbols {
        return Ok(value.retyped(ctx, ty));
    }
    let lanes = match value.as_scalar(ctx) {
        Some(ScalarValue::Index(_) | ScalarValue::Bool(_)) => None,
        _ => value.lanes(ctx),
    };
    if let Some((dtype, lanes)) = lanes
        && storage(ctx, ty).and_then(|storage| known(ctx, &storage))
            == Some((dtype, lanes.len() as i64))
    {
        return typed_constant(ctx, value, ty);
    }
    let value = materialized(ctx, value, ty).ok_or_else(|| ParamError::TypeMismatch {
        operation: "parameter value".to_string(),
        expected: spelled_type(ctx, ty),
        found: spelled_constant(ctx, value),
    })?;
    if isa::<DTypeType>(ctx, ty) || is_byte(ctx, ty) {
        return typed_constant(ctx, value, ty);
    }
    let named = arguments_of(ctx, ty, LangItem::Tuple).is_some()
        || is_string(ctx, ty)
        || is_function(ctx, ty)
        || matches!(
            value.value(ctx),
            Some(PayloadValue::Struct { .. } | PayloadValue::Trait(_))
        );
    let value = self_typed(ctx, value)?;
    Ok(if named {
        value.retyped(ctx, value_type(ctx, ty))
    } else {
        value
    })
}

/// `value` read where a value of the type `to` is declared.
///
/// A `Bool` and its `!kgen.scalar<bool>` storage convert to each other, and a
/// closed one-lane `bool` vector at either is that truth. Any other value is
/// itself.
pub fn bool_at(ctx: &Context, value: ParamKey, to: TypeHandle) -> Result<ParamKey, ParamError> {
    match (
        bool_domain(ctx, value.ty(ctx)),
        bool_domain(ctx, to),
        truth(ctx, value),
    ) {
        (Some(from), Some(to), _) if from != to => image(ctx, from, value, None),
        (None, Some(to), Some(truth)) => Ok(bool_constant(ctx, to, truth)),
        _ => Ok(value),
    }
}

/// `value` as a value of the declared type `ty`, typed by itself: an exact
/// literal converted, and a value `ty` already holds as it is.
pub fn materialized(ctx: &Context, value: ParamKey, ty: TypeHandle) -> Option<ParamKey> {
    use PayloadValue as Value;
    let vector = vector(ctx, ty).and_then(|vector| known(ctx, &vector));
    let literal = literal_slot(ctx, ty).map(|(kind, _)| kind);
    let each = |values: &[ParamKey], element: TypeHandle| {
        values
            .iter()
            .map(|value| materialized(ctx, *value, element))
            .collect::<Option<Vec<_>>>()
    };
    let paired = |values: &[ParamKey], types: &[TypeHandle]| {
        (values.len() == types.len())
            .then(|| {
                values
                    .iter()
                    .zip(types)
                    .map(|(value, ty)| materialized(ctx, *value, *ty))
                    .collect::<Option<Vec<_>>>()
            })
            .flatten()
    };
    if let Some(scalar) = value.as_scalar(ctx) {
        let holds = match scalar {
            ScalarValue::Int(_) => vector == Some((Dtype::Int, 1)),
            ScalarValue::UInt(_) => vector == Some((Dtype::UInt, 1)),
            ScalarValue::Float(_) => vector == Some((Dtype::Float64, 1)),
            ScalarValue::Index(_) => isa::<IndexType>(ctx, ty),
            ScalarValue::Bool(value) => match vector {
                Some((Dtype::Bool, width)) => {
                    let lanes = vec![CtLane::Bool(value); usize::try_from(width).ok()?];
                    return Some(ParamKey::vector(ctx, Dtype::Bool, &lanes));
                }
                _ if is_struct(ctx, ty, LangItem::Bool) => {
                    return Some(ParamKey::boolean(ctx, value));
                }
                _ => is_integer(ctx, ty, 1),
            },
        };
        return holds.then(|| nested_key(ctx, value)).flatten();
    }
    if let Some((dtype, lanes)) = value.as_vector(ctx) {
        let held = vector == Some((dtype, lanes.len() as i64));
        if held
            && let [lane] = lanes.as_slice()
            && matches!(dtype, Dtype::Int | Dtype::UInt | Dtype::Float64)
        {
            return ParamKey::host_scalar(ctx, dtype, lane);
        }
        let holds = held || dtype == Dtype::UInt8 && is_byte(ctx, ty);
        return holds.then(|| ParamKey::vector(ctx, dtype, &lanes));
    }
    let holds = match value.value(ctx)? {
        Value::IntLiteral(_) | Value::FloatLiteral(_) => {
            let own = if matches!(value.value(ctx), Some(Value::IntLiteral(_))) {
                LiteralKind::Int
            } else {
                LiteralKind::Float
            };
            if literal != Some(own) {
                let (dtype, _) = vector.filter(|(_, width)| *width == 1)?;
                return cast_lanes(ctx, value, dtype, 1);
            }
            true
        }
        Value::None => isa::<NoneType>(ctx, ty) || is_struct(ctx, ty, LangItem::NoneType),
        Value::Str(_) => literal == Some(LiteralKind::String) || is_string(ctx, ty),
        Value::Dtype(_) => isa::<DTypeType>(ctx, ty),
        Value::Struct { name, .. } => dyn_cast::<StructType>(ctx, ty)
            .is_some_and(|target| struct_template(name) == struct_template(&target.symbol)),
        Value::Trait(_) => {
            dyn_cast::<MetaType>(ctx, ty).is_some_and(|meta| isa::<TraitType>(ctx, meta.0))
        }
        Value::Type(_) => isa::<TraitType>(ctx, ty),
        Value::KgenString(_) => isa::<StringType>(ctx, ty),
        Value::PopIntLiteral(_) => isa::<IntLiteralType>(ctx, ty),
        Value::PopFloatLiteral(_) => isa::<FloatLiteralType>(ctx, ty),
        Value::MlirAttr(_) => isa::<DeferredType>(ctx, ty),
        Value::KgenTarget(_) => isa::<TargetType>(ctx, ty),
        held @ Value::PopArray { .. } => {
            isa::<ArrayType>(ctx, ty)
                && type_of(ctx, held).is_ok_and(|own| order::same_type(ctx, own, ty))
        }
        Value::Generator { .. } => isa::<GeneratorType>(ctx, ty) && !is_function(ctx, ty),
        Value::FuncSymbol { .. } => is_function(ctx, ty),
        Value::Tuple(values) => {
            let types = dyn_cast::<LiteralStructType>(ctx, ty)
                .map(|held| held.0.clone())
                .or_else(|| arguments_of(ctx, ty, LangItem::Tuple));
            let values = match types {
                Some(types) => paired(values, &types),
                None => each(values, dyn_cast::<ParamListType>(ctx, ty)?.0),
            };
            return nested(ctx, Value::Tuple(values?)).ok();
        }
        Value::List(values) => {
            let element = match dyn_cast::<ComptimeListType>(ctx, ty) {
                Some(list) => list.0,
                None => match arguments_of(ctx, ty, LangItem::List)?.as_slice() {
                    [element] => *element,
                    _ => return None,
                },
            };
            return nested(ctx, Value::List(each(values, element)?)).ok();
        }
        _ => false,
    };
    holds.then(|| nested_key(ctx, value)).flatten()
}

/// The type arguments of `ty` when it applies the struct `item` to types
/// alone.
fn arguments_of(ctx: &Context, ty: TypeHandle, item: LangItem) -> Option<Vec<TypeHandle>> {
    let applied = dyn_cast::<StructType>(ctx, ty)
        .filter(|applied| is_nominal_instance(&applied.symbol, item.linked()))?;
    applied
        .args
        .iter()
        .map(|argument| match argument {
            PayloadTyArg::Ty(ty) => Some(*ty),
            PayloadTyArg::Val(_) | PayloadTyArg::Origin(_) => None,
        })
        .collect()
}

fn is_byte(ctx: &Context, ty: TypeHandle) -> bool {
    is_integer(ctx, ty, 8)
}

fn is_integer(ctx: &Context, ty: TypeHandle, width: u32) -> bool {
    dyn_cast::<IntegerType>(ctx, ty).is_some_and(|ty| ty.width() == width)
}
