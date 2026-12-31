//! A constant at the type that declares it: the literal `3` and `Int(3)`
//! bound to `n: Int` are one parameter.

use pliron::builtin::types::IntegerType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::{is_nominal_instance, struct_template};

use super::attrs::ParamListAttr;
use super::boolean::{bool_constant, image, truth};
use super::domain::{
    LiteralKind, bool_domain, is_function, is_string, is_struct, known, literal_slot, spelled_type,
    storage, value_type, vector,
};
use super::error::ParamError;
use super::lane::CtLane;
use super::scalar::cast_lanes;
use super::value::{
    PayloadValue, ScalarValue, nested_key, self_typed, spelled_constant, typed_constant,
};
use super::{ParamKey, order};
use crate::kgen::param::aggregate::StructAttr;
use crate::kgen::types::{
    DTypeType, GeneratorType, NoneType, ParamListType, StructType as LiteralStructType,
};
use crate::lit::types::{MetaType, StructType, TraitType};
use crate::mojito::IndexType;
use crate::pop::attrs::ArrayAttr;
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// The constant `value` is where the type `ty` is declared, its literals
/// converted to it.
pub fn constant_as(ctx: &Context, value: ParamKey, ty: TypeHandle) -> Result<ParamKey, ParamError> {
    // A pack of callables' list holds each bound function's symbol, and a
    // `!kgen.simd` its own lanes. A `Bool` converts to its storage below.
    if let Some(list) = dyn_cast::<ParamListType>(ctx, ty)
        && is_function(ctx, list.0)
        && let Some(values) = value.as_sequence(ctx)
        && values
            .iter()
            .all(|value| matches!(value.value(ctx), Some(PayloadValue::FuncSymbol { .. })))
    {
        return Ok(ParamListAttr::constant(ctx, values, list.0));
    }
    let lanes = match value.as_scalar(ctx) {
        Some(ScalarValue::Index(_)) => None,
        Some(ScalarValue::Bool(_)) if value.as_vector(ctx).is_none() => None,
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
    // A function's symbol is a value of the type over an open parameter too.
    if matches!(value.value(ctx), Some(PayloadValue::FuncSymbol { .. })) {
        return Ok(value.retyped(ctx, value_type(ctx, ty)));
    }
    let named = arguments_of(ctx, ty, LangItem::Tuple).is_some()
        || is_string(ctx, ty)
        || value.value(ctx).is_some_and(PayloadValue::is_typed_apart)
        || value.as_struct(ctx).is_some()
        || matches!(value.value(ctx), Some(PayloadValue::Trait(_)));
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
        let holds = vector == Some((dtype, lanes.len() as i64))
            || dtype == Dtype::UInt8 && is_byte(ctx, ty);
        return holds.then(|| ParamKey::vector(ctx, dtype, &lanes));
    }
    if value.as_string(ctx).is_some() {
        let holds = literal == Some(LiteralKind::String) || is_string(ctx, ty);
        return holds.then(|| nested_key(ctx, value)).flatten();
    }
    if let Some((own, _)) = literal_slot(ctx, value.ty(ctx)).filter(|_| value.is_constant(ctx)) {
        if literal == Some(own) {
            return Some(value);
        }
        let (dtype, _) = vector.filter(|(_, width)| *width == 1)?;
        return cast_lanes(ctx, value, dtype, 1);
    }
    if value.is_none(ctx) {
        let holds = isa::<NoneType>(ctx, ty) || is_struct(ctx, ty, LangItem::NoneType);
        return holds.then(|| ParamKey::none(ctx));
    }
    if let Some(held) = value.as_struct(ctx) {
        let symbol = held.symbol(ctx)?;
        return dyn_cast::<StructType>(ctx, ty)
            .is_some_and(|target| struct_template(&symbol) == struct_template(&target.symbol))
            .then_some(value);
    }
    if value.isa::<ArrayAttr>(ctx) {
        return order::same_type(ctx, value.ty(ctx), ty).then_some(value);
    }
    if let Some(values) = value.as_sequence(ctx) {
        let types = dyn_cast::<LiteralStructType>(ctx, ty)
            .map(|held| held.0.clone())
            .or_else(|| arguments_of(ctx, ty, LangItem::Tuple));
        let Some(types) = types else {
            let element = dyn_cast::<ParamListType>(ctx, ty)?.0;
            return Some(ParamListAttr::constant(
                ctx,
                &each(values, element)?,
                element,
            ));
        };
        return Some(StructAttr::get(ctx, paired(values, &types)?));
    }
    if value.value(ctx).is_none() && value.is_constant(ctx) {
        return (value.ty(ctx) == value_type(ctx, ty)).then_some(value);
    }
    let holds = match value.value(ctx)? {
        Value::Trait(_) => {
            dyn_cast::<MetaType>(ctx, ty).is_some_and(|meta| isa::<TraitType>(ctx, meta.0))
        }
        Value::Type(_) => isa::<TraitType>(ctx, ty),
        Value::Generator { .. } => isa::<GeneratorType>(ctx, ty) && !is_function(ctx, ty),
        Value::FuncSymbol { .. } => is_function(ctx, ty),
        Value::Pointer { .. } | Value::StoreToMem(_) => order::same_type(ctx, value.ty(ctx), ty),
        Value::RemovedArg => false,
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
