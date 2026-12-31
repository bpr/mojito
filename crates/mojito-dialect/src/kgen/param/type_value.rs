//! A type as a parameter, upstream's `TypeParamAttr::get`, the type a
//! parameter denotes, and the queries over a type the elaborator answers.

use std::fmt;

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::ParamKey;
use super::attrs::ParamListSizeAttr;
use super::boolean::bool_constant;
use super::domain::{BoolDomain, spelled_type};
use super::error::ReflectError;
use super::type_attrs::{
    GetBaseTypeNameAttr, GetTypeNameAttr, GetWitnessAttr, IsStructTypeAttr,
    StructFieldIndexByNameAttr, StructFieldNamesAttr, StructFieldTypeByNameAttr,
    StructFieldTypesAttr, TypeParamAttr,
};
use super::value::{PayloadValue, constant, nested_type};
use crate::kgen::types::{ParamListType, ParamType, ParamTypeBody, StringType, TypeType};
use crate::kgen::utils::is_parametric;
use crate::lit::types::{StructType, TraitType};
use crate::mojito::MetaTupleType;
use crate::mojito::param::UnqualifiedTypeNameAttr;
use crate::named_types;
use crate::types::dyn_cast;

/// What a reflection asks of a type, which its class holds
/// ([`reflect`], [`reflection_of`]).
#[derive(Hash, PartialEq, Eq, Debug, Clone)]
pub enum ReflectionQuery {
    IsStruct,
    /// The length of the list of field types, as upstream's library reads it.
    FieldCount,
    FieldNames,
    FieldTypes,
    FieldIndex(String),
    FieldNamed(String),
    TypeName(TypeNameForm),
}

/// The call that asks it, as source spells it.
impl fmt::Display for ReflectionQuery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IsStruct => f.write_str("is_struct()"),
            Self::FieldCount => f.write_str("field_count()"),
            Self::FieldNames => f.write_str("field_names()"),
            Self::FieldTypes => f.write_str("field_types()"),
            Self::FieldIndex(name) => write!(f, "field_index[{name:?}]()"),
            Self::FieldNamed(name) => write!(f, "field[{name:?}].T"),
            Self::TypeName(form) => f.write_str(match form {
                TypeNameForm::Name {
                    qualified_builtins: false,
                } => "name()",
                TypeNameForm::Name {
                    qualified_builtins: true,
                } => "name[qualified_builtins=True]()",
                TypeNameForm::Base => "base_name()",
                TypeNameForm::Unqualified => "unqualified_name()",
            }),
        }
    }
}

/// Which spelling of a type a type-name query asks for.
#[derive(Hash, PartialEq, Eq, Debug, Clone)]
pub enum TypeNameForm {
    /// `name[qualified_builtins=…]()`: the module-qualified name with its
    /// parameters, the library's most common types (`SIMD`, `Bool`,
    /// `String`, `List`) bare unless `qualified_builtins`.
    Name { qualified_builtins: bool },
    /// `base_name()`: the unqualified name of the type's base type.
    Base,
    /// `_unqualified_type_name[T]()`: the name with its parameters, each
    /// struct unqualified by its module.
    Unqualified,
}

/// The type `ty` as a parameter of the type `kind`, `!kgen.type` or a trait:
/// a constant once `ty` is closed, and a [`TypeParamAttr`] while it has a free
/// parameter.
pub fn type_shape(ctx: &Context, ty: TypeHandle, kind: TypeHandle) -> ParamKey {
    if is_parametric(ctx, ty) {
        let type_value = ty;
        ParamKey::new(
            ctx,
            TypeParamAttr {
                type_value,
                ty: kind,
            },
        )
    } else {
        constant(ctx, kind, PayloadValue::Type(ty))
    }
}

/// The type the parameter `key` denotes: the one it holds, a trait constant's
/// trait, and otherwise the `!kgen.param` of `key`.
pub fn resolve(ctx: &Context, key: ParamKey) -> TypeHandle {
    as_type(ctx, key).unwrap_or_else(|| match key.value(ctx) {
        Some(PayloadValue::Trait(traits)) => TraitType::get(ctx, traits.clone()).into(),
        _ => ParamType::get(ctx, ParamTypeBody::Expr(key)).into(),
    })
}

/// The type the parameter `key` holds, closed or not: a type constant's or a
/// [`TypeParamAttr`]'s. `None` for a value, and for an expression that computes
/// a type.
pub fn as_type(ctx: &Context, key: ParamKey) -> Option<TypeHandle> {
    match key.value(ctx) {
        Some(PayloadValue::Type(ty)) => Some(*ty),
        Some(_) => None,
        None => open_type(ctx, key),
    }
}

/// The type the parameter `key` holds while a parameter occurs in it. `None`
/// for a closed type.
pub fn open_type(ctx: &Context, key: ParamKey) -> Option<TypeHandle> {
    (key.dyn_cast::<TypeParamAttr>(ctx)).map(|held| held.type_value)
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
pub fn reflect(ctx: &Context, subject: ParamKey, query: &ReflectionQuery) -> ParamKey {
    let type_value = subject;
    let string = StringType::get(ctx).into();
    let list = |element| ParamListType::get(ctx, element).into();
    let types = || StructFieldTypesAttr {
        type_value,
        ty: list(TypeType::get(ctx).into()),
    };
    let named = |name: &str| constant(ctx, string, PayloadValue::KgenString(name.to_string()));
    match query {
        ReflectionQuery::IsStruct => ParamKey::new(ctx, IsStructTypeAttr { type_value }),
        ReflectionQuery::FieldCount => {
            let param_list = ParamKey::new(ctx, types());
            ParamKey::new(ctx, ParamListSizeAttr { param_list })
        }
        ReflectionQuery::FieldNames => {
            let ty = list(string);
            ParamKey::new(ctx, StructFieldNamesAttr { type_value, ty })
        }
        ReflectionQuery::FieldTypes => ParamKey::new(ctx, types()),
        ReflectionQuery::FieldIndex(name) => {
            let field_name = named(name);
            ParamKey::new(
                ctx,
                StructFieldIndexByNameAttr {
                    type_value,
                    field_name,
                },
            )
        }
        ReflectionQuery::FieldNamed(name) => {
            let (field_name, ty) = (named(name), TypeType::get(ctx).into());
            ParamKey::new(
                ctx,
                StructFieldTypeByNameAttr {
                    type_value,
                    field_name,
                    ty,
                },
            )
        }
        ReflectionQuery::TypeName(TypeNameForm::Name { qualified_builtins }) => {
            let qualified_builtins = bool_constant(ctx, BoolDomain::Bool, *qualified_builtins);
            ParamKey::new(
                ctx,
                GetTypeNameAttr {
                    type_value,
                    qualified_builtins,
                },
            )
        }
        ReflectionQuery::TypeName(TypeNameForm::Base) => {
            ParamKey::new(ctx, GetBaseTypeNameAttr { type_value })
        }
        ReflectionQuery::TypeName(TypeNameForm::Unqualified) => {
            ParamKey::new(ctx, UnqualifiedTypeNameAttr { type_value })
        }
    }
}

/// The type the reflection `key` asks of, and what it asks.
///
/// The inverse of [`reflect`]. `None` for any other parameter, a field count
/// among them, and while the field's name or the flag it is asked by is still a
/// parameter.
pub fn reflection_of(ctx: &Context, key: ParamKey) -> Option<(ParamKey, ReflectionQuery)> {
    let held = key.0.get(ctx);
    let text = |name: ParamKey| match name.value(ctx) {
        Some(PayloadValue::KgenString(text)) => Some(text.clone()),
        _ => None,
    };
    if let Some(held) = held.downcast_ref::<StructFieldTypesAttr>() {
        Some((held.type_value, ReflectionQuery::FieldTypes))
    } else if let Some(held) = held.downcast_ref::<StructFieldNamesAttr>() {
        Some((held.type_value, ReflectionQuery::FieldNames))
    } else if let Some(held) = held.downcast_ref::<IsStructTypeAttr>() {
        Some((held.type_value, ReflectionQuery::IsStruct))
    } else if let Some(held) = held.downcast_ref::<StructFieldIndexByNameAttr>() {
        let query = ReflectionQuery::FieldIndex(text(held.field_name)?);
        Some((held.type_value, query))
    } else if let Some(held) = held.downcast_ref::<StructFieldTypeByNameAttr>() {
        let query = ReflectionQuery::FieldNamed(text(held.field_name)?);
        Some((held.type_value, query))
    } else {
        let (type_value, form) = type_name_of(ctx, key)?;
        Some((type_value, ReflectionQuery::TypeName(form)))
    }
}

/// The answer to the reflection `query` of the closed type `subject`.
///
/// `fields` are a struct's, their types at the subject's arguments. Any other
/// type has none and answers `is_struct()` alone, `True`, beside the type-name
/// queries, which `type_name` spells for every type.
pub fn reflection_value(
    ctx: &Context,
    subject: TypeHandle,
    query: &ReflectionQuery,
    fields: Option<&[(String, TypeHandle)]>,
    type_name: &dyn Fn(TypeHandle, &TypeNameForm) -> String,
) -> Result<ParamKey, ReflectError> {
    match query {
        ReflectionQuery::IsStruct => return Ok(ParamKey::boolean(ctx, true)),
        ReflectionQuery::TypeName(form) => {
            let name = PayloadValue::KgenString(type_name(subject, form));
            return Ok(constant(ctx, StringType::get(ctx).into(), name));
        }
        _ => {}
    }
    let fields = fields.ok_or_else(|| ReflectError::NotStruct {
        subject: spelled_type(ctx, subject),
        query: query.to_string(),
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
    let list = |values: Vec<ParamKey>| {
        let types = values.iter().map(|value| value.ty(ctx)).collect();
        let ty = MetaTupleType::get(ctx, types).into();
        constant(ctx, ty, PayloadValue::Tuple(values))
    };
    Ok(match query {
        ReflectionQuery::FieldNames => list(
            fields
                .iter()
                .map(|(name, _)| {
                    let ty = named_types::string_literal_of(ctx, name.clone());
                    constant(ctx, ty, PayloadValue::Str(name.clone()))
                })
                .collect(),
        ),
        ReflectionQuery::FieldTypes => {
            list(fields.iter().map(|(_, ty)| nested_type(ctx, *ty)).collect())
        }
        ReflectionQuery::FieldIndex(name) => ParamKey::int(ctx, position(name)? as i64),
        ReflectionQuery::FieldNamed(name) => nested_type(ctx, fields[position(name)?].1),
        ReflectionQuery::FieldCount | ReflectionQuery::IsStruct | ReflectionQuery::TypeName(_) => {
            ParamKey::int(ctx, fields.len() as i64)
        }
    })
}

/// The compile-time member `name` of the type `subject`, which the trait
/// `declared_by` declares of the type `ty`. The elaborator answers it from the
/// subject's witness table.
pub fn type_member(
    ctx: &Context,
    subject: ParamKey,
    (declared_by, name): (&str, &str),
    ty: TypeHandle,
) -> ParamKey {
    let witness = GetWitnessAttr {
        type_value: subject,
        trait_symbol: declared_by.to_string(),
        witness_name: name.to_string(),
        ty,
    };
    ParamKey::new(ctx, witness)
}

/// The type whose name `key` asks for, and the spelling it asks.
fn type_name_of(ctx: &Context, key: ParamKey) -> Option<(ParamKey, TypeNameForm)> {
    let held = key.0.get(ctx);
    if let Some(held) = held.downcast_ref::<GetTypeNameAttr>() {
        let qualified_builtins = held.qualified_builtins.as_bool(ctx)?;
        Some((held.type_value, TypeNameForm::Name { qualified_builtins }))
    } else if let Some(held) = held.downcast_ref::<GetBaseTypeNameAttr>() {
        Some((held.type_value, TypeNameForm::Base))
    } else {
        (held.downcast_ref::<UnqualifiedTypeNameAttr>())
            .map(|held| (held.type_value, TypeNameForm::Unqualified))
    }
}
