//! A type as a parameter, upstream's `TypeParamAttr::get`, the type a
//! parameter denotes, and the queries over a type the elaborator answers.
//!
//! `mojito_types::param_expr::ParamContext::{type_shape_as, type_expr,
//! reflect_query, type_member}` and `mojito_types::types::DependentType::resolve` are the
//! check's copies, and a change to one goes in both.

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_types::param_expr::ReflectError;
use mojito_types::types::Ty;

use super::domain::{closed_type, spelled_type};
use super::value::{PayloadValue, constant};
use super::{ParamKey, ParamPayload, PayloadNode, PayloadReflect, PayloadTypeName};
use crate::kgen::types::{ParamListType, ParamType, ParamTypeBody, StringType, TypeType};
use crate::kgen::utils::is_parametric;
use crate::lit::types::{StructType, TraitType};
use crate::types::dyn_cast;

/// The type `ty` as a parameter of the type `kind`, `!kgen.type` or a trait:
/// a constant once `ty` is closed, and a shape while it has a free
/// parameter.
pub fn type_shape(ctx: &Context, ty: TypeHandle, kind: TypeHandle) -> ParamKey {
    if is_parametric(ctx, ty) {
        let node = PayloadNode::TypeShape(ty);
        Uniqued::new(ctx, ParamPayload { ty: kind, node })
    } else {
        constant(ctx, kind, PayloadValue::Type(ty))
    }
}

/// The type the parameter `key` denotes: the one a constant or a shape
/// holds, a trait constant's trait, and otherwise the `!kgen.param` of `key`.
pub fn resolve(ctx: &Context, key: ParamKey) -> TypeHandle {
    match &key.get(ctx).node {
        PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty)) => *ty,
        PayloadNode::Constant(PayloadValue::Trait(traits)) => {
            TraitType::get(ctx, traits.clone()).into()
        }
        _ => ParamType::get(ctx, ParamTypeBody::Expr(key)).into(),
    }
}

/// The type the parameter `key` holds, closed or not: a type constant's or a
/// shape's. `None` for a value, and for an expression that computes a type.
pub fn as_type(ctx: &Context, key: ParamKey) -> Option<TypeHandle> {
    match key.get(ctx).node {
        PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty)) => Some(ty),
        _ => None,
    }
}

/// The parameter whose type value `ty` is, the inverse of [`resolve`]: a
/// `!kgen.param`'s own, and any other type's [`type_shape`].
pub fn type_expr(ctx: &Context, ty: TypeHandle) -> ParamKey {
    match dyn_cast::<ParamType>(ctx, ty).as_deref() {
        Some(ParamType(ParamTypeBody::Expr(key))) => *key,
        _ => type_shape(ctx, ty, TypeType::get(ctx).into()),
    }
}

/// The reflection `query` of the type `subject`, which the elaborator
/// answers.
pub fn reflect(ctx: &Context, subject: ParamKey, query: PayloadReflect) -> ParamKey {
    let ty = match &query {
        PayloadReflect::IsStruct => closed_type(ctx, &Ty::bool()),
        PayloadReflect::FieldCount | PayloadReflect::FieldIndex(_) => closed_type(ctx, &Ty::int()),
        PayloadReflect::FieldTypes => ParamListType::get(ctx, TypeType::get(ctx).into()).into(),
        PayloadReflect::FieldNames => ParamListType::get(ctx, StringType::get(ctx).into()).into(),
        PayloadReflect::FieldNamed(_) => TypeType::get(ctx).into(),
        PayloadReflect::TypeName(_) => StringType::get(ctx).into(),
    };
    let node = PayloadNode::Reflect { subject, query };
    Uniqued::new(ctx, ParamPayload { ty, node })
}

/// The answer to the reflection `query` of the closed type `subject`.
///
/// `fields` are a struct's, their types at the subject's arguments. Any other
/// type has none and answers `is_struct()` alone, `True`, beside the type-name
/// queries, which `type_name` spells for every type.
pub fn reflection_value(
    ctx: &Context,
    subject: TypeHandle,
    query: &PayloadReflect,
    fields: Option<&[(String, TypeHandle)]>,
    type_name: &dyn Fn(TypeHandle, &PayloadTypeName) -> String,
) -> Result<PayloadValue, ReflectError> {
    match query {
        PayloadReflect::IsStruct => return Ok(PayloadValue::Bool(true)),
        PayloadReflect::TypeName(form) => {
            return Ok(PayloadValue::KgenString(type_name(subject, form)));
        }
        _ => {}
    }
    let fields = fields.ok_or_else(|| ReflectError::NotStruct {
        subject: spelled_type(ctx, subject),
        query: query.query().to_string(),
    })?;
    let position = |wanted: &str| {
        fields
            .iter()
            .position(|(name, _)| name == wanted)
            .ok_or_else(|| ReflectError::NoField {
                owner: dyn_cast::<StructType>(ctx, subject)
                    .map_or_else(|| spelled_type(ctx, subject), |held| held.symbol.clone()),
                field: wanted.to_string(),
            })
    };
    Ok(match query {
        PayloadReflect::FieldNames => PayloadValue::Tuple(
            fields
                .iter()
                .map(|(name, _)| PayloadValue::Str(name.clone()))
                .collect(),
        ),
        PayloadReflect::FieldTypes => PayloadValue::Tuple(
            fields
                .iter()
                .map(|(_, ty)| PayloadValue::Type(*ty))
                .collect(),
        ),
        PayloadReflect::FieldIndex(name) => PayloadValue::Int(position(name)? as i64),
        PayloadReflect::FieldNamed(name) => PayloadValue::Type(fields[position(name)?].1),
        PayloadReflect::FieldCount | PayloadReflect::IsStruct | PayloadReflect::TypeName(_) => {
            PayloadValue::Int(fields.len() as i64)
        }
    })
}

/// The compile-time member `name` of the type `subject`, applied to `args`
/// when it is parameterized, of its declared type `ty`. The elaborator
/// answers it from the subject's witness table.
pub fn type_member(
    ctx: &Context,
    subject: ParamKey,
    name: &str,
    args: Vec<ParamKey>,
    ty: TypeHandle,
) -> ParamKey {
    let node = PayloadNode::TypeMember {
        subject,
        name: name.to_string(),
        args,
    };
    Uniqued::new(ctx, ParamPayload { ty, node })
}
