//! A constant at the type that declares it: the literal `3` and `Int(3)`
//! bound to `n: Int` are one parameter.
//!
//! `mojito_types::param_expr::ParamContext::{constant_as, bool_at}` and
//! `mojito_types::ct::CtValue::materialize_as` are the check's copies, and a
//! change to one goes in both.

use pliron::builtin::types::IntegerType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_types::ct::CtLane;
use mojito_types::param_expr::{ParamError, ParamOp};
use mojito_types::types::{is_nominal_instance, struct_template};

use super::boolean::{bool_constant, image, truth};
use super::domain::{
    LiteralKind, bool_domain, is_function, is_string, is_struct, known, literal_slot, spelled_type,
    storage, value_type, vector,
};
use super::scalar::{host_scalar, lane_vector, vector as lanes_of};
use super::value::{
    PayloadEntry, PayloadValue, constant, constant_of, is_symbolic, spelled_value, type_of,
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
pub fn constant_as(
    ctx: &Context,
    value: &PayloadValue,
    ty: TypeHandle,
) -> Result<ParamKey, ParamError> {
    // A pack of callables' list holds each bound function's symbol, and a
    // `!kgen.simd` its own vector's lanes, an `Int`'s, a `UInt`'s, and a
    // `Float64`'s as the host scalar.
    let symbols = dyn_cast::<ParamListType>(ctx, ty).is_some_and(|list| is_function(ctx, list.0))
        && matches!(value, PayloadValue::Tuple(values)
            if values.iter().all(|value| matches!(value, PayloadValue::FuncSymbol { .. })));
    if symbols {
        return Ok(constant(ctx, ty, value.clone()));
    }
    let lanes = |value: &PayloadValue| match value {
        PayloadValue::Simd { dtype, lanes } => Some((dtype.0, lanes.len() as i64)),
        PayloadValue::Int(_) => Some((Dtype::Int, 1)),
        PayloadValue::UInt(_) => Some((Dtype::UInt, 1)),
        PayloadValue::Float(_) => Some((Dtype::Float64, 1)),
        _ => None,
    };
    if let Some(held) = lanes(value)
        && storage(ctx, ty).and_then(|storage| known(ctx, &storage)) == Some(held)
    {
        return typed_constant(ctx, value.clone(), ty);
    }
    let value = materialized(ctx, value, ty).ok_or_else(|| ParamError::TypeMismatch {
        operation: "parameter value".to_string(),
        expected: spelled_type(ctx, ty),
        found: spelled_value(ctx, value),
    })?;
    if isa::<DTypeType>(ctx, ty) || is_byte(ctx, ty) {
        return typed_constant(ctx, value, ty);
    }
    let named = arguments_of(ctx, ty, LangItem::Tuple).is_some()
        || is_string(ctx, ty)
        || is_function(ctx, ty)
        || matches!(value, PayloadValue::Struct { .. } | PayloadValue::Trait(_));
    if named && !is_symbolic(ctx, &value, false) {
        return Ok(constant(ctx, value_type(ctx, ty), value));
    }
    constant_of(ctx, value)
}

/// `value` read where a value of the type `to` is declared.
///
/// A `Bool` and its `!kgen.scalar<bool>` storage convert to each other, and a
/// closed one-lane `bool` vector at either is that truth. Any other value is
/// itself.
pub fn bool_at(ctx: &Context, value: ParamKey, to: TypeHandle) -> Result<ParamKey, ParamError> {
    match (
        bool_domain(ctx, value.get(ctx).ty),
        bool_domain(ctx, to),
        truth(ctx, value),
    ) {
        (Some(from), Some(to), _) if from != to => image(ctx, from, value, None),
        (None, Some(to), Some(truth)) => Ok(bool_constant(ctx, to, truth)),
        _ => Ok(value),
    }
}

/// `value` as a value of the declared type `ty`: an exact literal converted,
/// and a value `ty` already holds as it is.
fn materialized(ctx: &Context, value: &PayloadValue, ty: TypeHandle) -> Option<PayloadValue> {
    use PayloadValue as Value;
    let vector = vector(ctx, ty).and_then(|vector| known(ctx, &vector));
    let literal = literal_slot(ctx, ty).map(|(kind, _)| kind);
    let each = |values: &[Value], element: TypeHandle| {
        values
            .iter()
            .map(|value| materialized(ctx, value, element))
            .collect::<Option<Vec<_>>>()
    };
    let paired = |values: &[Value], types: &[TypeHandle]| {
        (values.len() == types.len())
            .then(|| {
                values
                    .iter()
                    .zip(types)
                    .map(|(value, ty)| materialized(ctx, value, *ty))
                    .collect::<Option<Vec<_>>>()
            })
            .flatten()
    };
    let holds = match value {
        Value::Int(_) => vector == Some((Dtype::Int, 1)),
        Value::UInt(_) => vector == Some((Dtype::UInt, 1)),
        Value::Float(_) => vector == Some((Dtype::Float64, 1)),
        Value::Bool(value) => match vector {
            Some((Dtype::Bool, width)) => {
                let width = usize::try_from(width).ok()?;
                return Some(lanes_of(Dtype::Bool, &vec![CtLane::Bool(*value); width]));
            }
            _ => is_struct(ctx, ty, LangItem::Bool) || is_integer(ctx, ty, 1),
        },
        Value::IntLiteral(_) | Value::FloatLiteral(_) => {
            let own = if matches!(value, Value::IntLiteral(_)) {
                LiteralKind::Int
            } else {
                LiteralKind::Float
            };
            if literal != Some(own) {
                let (dtype, _) = vector.filter(|(_, width)| *width == 1)?;
                return lane_vector(ParamOp::Cast, value, dtype, 1);
            }
            true
        }
        Value::Index(_) => isa::<IndexType>(ctx, ty),
        Value::None => isa::<NoneType>(ctx, ty) || is_struct(ctx, ty, LangItem::NoneType),
        Value::Str(_) => literal == Some(LiteralKind::String) || is_string(ctx, ty),
        Value::Dtype(_) => isa::<DTypeType>(ctx, ty),
        Value::Simd { dtype, lanes } => {
            let held = (dtype.0, lanes.len() as i64);
            if vector == Some(held)
                && let [lane] = lanes.as_slice()
                && matches!(held.0, Dtype::Int | Dtype::UInt | Dtype::Float64)
            {
                return host_scalar(held.0, &lane.lane());
            }
            vector == Some(held) || held.0 == Dtype::UInt8 && is_byte(ctx, ty)
        }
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
        Value::PopArray { .. } => {
            isa::<ArrayType>(ctx, ty)
                && type_of(ctx, value).is_ok_and(|own| order::same_type(ctx, own, ty))
        }
        Value::Generator { .. } => isa::<GeneratorType>(ctx, ty) && !is_function(ctx, ty),
        Value::FuncSymbol { .. } => is_function(ctx, ty),
        Value::Tuple(values) => {
            let held = dyn_cast::<LiteralStructType>(ctx, ty)
                .map(|held| held.0.clone())
                .or_else(|| arguments_of(ctx, ty, LangItem::Tuple));
            return match held {
                Some(types) => paired(values, &types),
                None => each(values, dyn_cast::<ParamListType>(ctx, ty)?.0),
            }
            .map(Value::Tuple);
        }
        Value::List(values) => {
            let element = match dyn_cast::<ComptimeListType>(ctx, ty) {
                Some(list) => list.0,
                None => match arguments_of(ctx, ty, LangItem::List)?.as_slice() {
                    [element] => *element,
                    _ => return None,
                },
            };
            return each(values, element).map(Value::List);
        }
        Value::Set { elements, .. } => {
            let arguments = arguments_of(ctx, ty, LangItem::Set)?;
            let ([element] | [element, _]) = arguments.as_slice() else {
                return None;
            };
            let mut distinct: Vec<Value> = Vec::with_capacity(elements.len());
            for element in each(elements, *element)? {
                if !distinct
                    .iter()
                    .any(|held| order::same_value(ctx, held, &element))
                {
                    distinct.push(element);
                }
            }
            return Some(Value::Set {
                spelling: Some(ty),
                elements: distinct,
            });
        }
        Value::Dict { entries, .. } => {
            let arguments = arguments_of(ctx, ty, LangItem::Dict)?;
            let ([key_type, value_type] | [key_type, value_type, _]) = arguments.as_slice() else {
                return None;
            };
            let mut distinct: Vec<PayloadEntry> = Vec::with_capacity(entries.len());
            for entry in entries {
                let key = materialized(ctx, &entry.key, *key_type)?;
                let value = materialized(ctx, &entry.value, *value_type)?;
                match distinct
                    .iter_mut()
                    .find(|held| order::same_value(ctx, &held.key, &key))
                {
                    Some(held) => held.value = value,
                    None => distinct.push(PayloadEntry { key, value }),
                }
            }
            return Some(Value::Dict {
                spelling: Some(ty),
                entries: distinct,
            });
        }
        Value::Variant { .. }
        | Value::Pointer { .. }
        | Value::StoreToMem(_)
        | Value::RemovedArg => false,
    };
    holds.then(|| value.clone())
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
            PayloadTyArg::Val(_) | PayloadTyArg::Origin { .. } => None,
        })
        .collect()
}

fn is_byte(ctx: &Context, ty: TypeHandle) -> bool {
    is_integer(ctx, ty, 8)
}

fn is_integer(ctx: &Context, ty: TypeHandle, width: u32) -> bool {
    dyn_cast::<IntegerType>(ctx, ty).is_some_and(|ty| ty.width() == width)
}
