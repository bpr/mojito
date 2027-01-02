//! The classes of expression that are a type, bind or test one, or ask
//! something of its declaration, each under upstream's name for it
//! (`KGENAttrs.td`).

use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use super::domain::{
    BoolDomain, bool_domain, is_trait_metatype, is_type, is_type_list, spelled, spelled_type,
};
use super::error::ParamError;
use super::generator::{self, bind_params};
use super::order::{Term, form, names, optional_params, param, text, ty as type_term};
use super::type_query::{TypeQuery, type_queries, verify_type_value};
use super::type_value::{ReflectionQuery, TypeNameForm, resolve, type_expr};
use super::{ParamKey, PayloadSlot, proposition};
use crate::display::{PrinterContext, print_bind_params, print_conformance};
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
use crate::kgen::constant::is_array;
use crate::kgen::types::{GeneratorType, ParamListType, StringType};
use crate::kgen::utils::is_parametric;
use crate::lit::types::{MetaType, TraitType};
use crate::named_types;
use crate::registration::register_attr_interfaces;
use crate::types::{dyn_cast, isa};

/// `#kgen.type`: the type `type_value`, or the trait or composition of traits it
/// is, as a parameter of the type `ty`: `!kgen.type`, a trait, or a trait's
/// metatype.
///
/// Upstream's class also holds the type's layout apart from its value
/// (`mlirType`), which nothing here has.
#[pliron_attr(name = "kgen.type", format = "`<` $type_value `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct TypeParamAttr {
    pub type_value: TypeHandle,
    pub ty: TypeHandle,
}

impl TypeParamAttr {
    /// The type `type_value` as a parameter of the type `ty`.
    pub fn get(ctx: &Context, type_value: TypeHandle, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { type_value, ty })
    }

    /// The composition of the traits `traits`, a value of its own metatype.
    pub fn of_traits(ctx: &Context, traits: Vec<String>) -> ParamKey {
        let held = TraitType::get(ctx, traits).into();
        Self::get(ctx, held, MetaType::get(ctx, held).into())
    }
}

impl Verify for TypeParamAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let is_trait = isa::<TraitType>(ctx, self.type_value);
        if is_type(ctx, self.ty) || is_trait && is_trait_metatype(ctx, self.ty) {
            return Ok(());
        }
        input_err_noloc!(
            "the type `{}` is a value of type `{}`, not a metatype",
            spelled_type(ctx, self.type_value),
            spelled(ctx, self.ty)
        )
    }
}

impl TypedAttrInterface for TypeParamAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

/// The type held is no operand, so what reads an expression's types reads it
/// through [`as_type`](super::type_value::as_type).
impl ParameterAttr for TypeParamAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        Self::get(ctx, self.type_value, ty)
    }

    fn is_constant(&self, ctx: &Context) -> bool {
        !is_parametric(ctx, self.type_value)
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        self.is_constant(ctx)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let (type_value, ty) = (walk.ty(self.type_value)?, walk.declared(self.ty)?);
        Ok(if (type_value, ty) == (self.type_value, self.ty) {
            key
        } else {
            Self::get(ctx, type_value, ty)
        })
    }

    fn rank(&self, ctx: &Context) -> u8 {
        if self.is_constant(ctx) { 0 } else { 7 }
    }

    fn terms(&self, ctx: &Context) -> Vec<Term> {
        if !self.is_constant(ctx) {
            return vec![type_term(self.type_value)];
        }
        vec![match dyn_cast::<TraitType>(ctx, self.type_value) {
            Some(traits) => form(17, [names(&traits.0)]),
            None => form(16, [type_term(self.type_value)]),
        }]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        match dyn_cast::<TraitType>(printer.ctx, self.type_value) {
            Some(traits) => f.write_str(&traits.0.join(" & ")),
            None => write!(f, "{}", printer.source(self.type_value)),
        }
    }
}

/// `#kgen.bind_params`: the generator `generator` with `params` bound to its
/// parameters in order.
///
/// Upstream's class also lists the constraints the binding discharged, which
/// the checker proves here before it builds one.
#[pliron_attr(
    name = "kgen.bind_params",
    format = "`<` $generator ` [` vec($params, CharSpace(`,`)) `]> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct BindParamsAttr {
    pub generator: ParamKey,
    pub params: Vec<PayloadSlot>,
    pub ty: TypeHandle,
}

impl Verify for BindParamsAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let ty = self.generator.ty(ctx);
        let Some(generator) = dyn_cast::<GeneratorType>(ctx, ty) else {
            return input_err_noloc!(
                "parameters are bound to a value of type `{}`, not a generator's",
                spelled(ctx, ty)
            );
        };
        if self.params.len() != generator.inputs.len() {
            return input_err_noloc!(
                "a generator of {} parameters is given {} bindings",
                generator.inputs.len(),
                self.params.len()
            );
        }
        Ok(())
    }
}

impl TypedAttrInterface for BindParamsAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

impl ParameterAttr for BindParamsAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        std::iter::once(self.generator)
            .chain(self.params.iter().filter_map(PayloadSlot::value))
            .collect()
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        (self.operands(ctx).into_iter()).all(|part| generator::is_closed(ctx, part))
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let generator = walk.param(self.generator)?;
        let params = (self.params.iter())
            .map(|slot| {
                Ok(match slot {
                    PayloadSlot::Bound(value) => PayloadSlot::Bound(walk.param(*value)?),
                    PayloadSlot::Unbound => PayloadSlot::Unbound,
                })
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if generator == self.generator && params == self.params {
            Ok(key)
        } else {
            bind_params(ctx, generator, &params, walk.evaluation_context())
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        18
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        let params = self.params.iter().map(PayloadSlot::value);
        vec![param(self.generator), optional_params(params)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        print_bind_params(f, printer, self.generator, &self.params)
    }
}

/// `#kgen.type_conforms_to_trait`: whether the type `type_value`, or every type
/// of the open list it is, conforms to the trait `trait_type`, a `Bool` where
/// upstream's is an `i1`.
#[pliron_attr(
    name = "kgen.type_conforms_to_trait",
    format = "`<` $type_value `, ` $trait_type `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct TypeConformsToTraitAttr {
    pub type_value: ParamKey,
    pub trait_type: ParamKey,
}

impl TypeConformsToTraitAttr {
    /// The name of the one trait asked of; `None` while `trait_type` is still a
    /// parameter.
    pub fn trait_name(&self, ctx: &Context) -> Option<String> {
        match self.trait_type.as_traits(ctx)?.as_slice() {
            [name] => Some(name.clone()),
            _ => None,
        }
    }
}

impl Verify for TypeConformsToTraitAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let ty = self.type_value.ty(ctx);
        if !(is_type(ctx, ty) || is_type_list(ctx, ty)) {
            return input_err_noloc!(
                "a value of type `{}` is asked to conform to a trait, not a type",
                spelled(ctx, ty)
            );
        }
        let ty = self.trait_type.ty(ctx);
        if !is_trait_metatype(ctx, ty) {
            return input_err_noloc!(
                "a type is asked to conform to a value of type `{}`, not to a trait",
                spelled(ctx, ty)
            );
        }
        match self.trait_type.as_traits(ctx) {
            Some(names) if names.len() != 1 => input_err_noloc!(
                "a type is asked to conform to {} traits at once, not one",
                names.len()
            ),
            _ => Ok(()),
        }
    }
}

impl TypedAttrInterface for TypeConformsToTraitAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        named_types::bool(ctx)
    }
}

impl ParameterAttr for TypeConformsToTraitAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The type is the class's own.
    fn retyped(&self, ctx: &Context, _: TypeHandle) -> ParamKey {
        self.key(ctx)
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.type_value, self.trait_type]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        generator::is_closed(ctx, self.type_value) && generator::is_closed(ctx, self.trait_type)
    }

    /// A list whose types the walk's context knows is asked type by type, so
    /// an unchanged one is built again too.
    fn replace_sub_elements(
        &self,
        ctx: &Context,
        _: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let type_value = walk.param(self.type_value)?;
        let trait_type = walk.param(self.trait_type)?;
        proposition::conforms_to(ctx, type_value, trait_type, walk.evaluation_context())
    }

    fn rank(&self, _: &Context) -> u8 {
        5
    }

    /// A trait is known by its name, a constant having no other part.
    fn terms(&self, ctx: &Context) -> Vec<Term> {
        let named = self.trait_name(ctx).map(|name| text(&name));
        vec![
            param(self.type_value),
            named.unwrap_or_else(|| param(self.trait_type)),
        ]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        print_conformance(f, printer, self)
    }
}

/// `#kgen.get_witness`: the member `witness_name` of the type `type_value`, of
/// the type `ty`, as the table of its conformance to the trait `trait_symbol`
/// records it.
///
/// - A type's compile-time member (`T.K`) names the trait that declares it, so
///   one name read through two traits is two members, as upstream's are.
/// - A `kgen.call_param`'s callee names a requirement by its dispatch symbol,
///   which tells it from the trait's overloads of its name, and `ty` is the
///   requirement's `!kgen.generator`.
///
/// The trait and the member are strings, where upstream's are a trait symbol
/// and a `StringAttr` (`docs/notes/hlcf-dialect.md`, "Symbol names").
#[pliron_attr(
    name = "kgen.get_witness",
    format = "`<` $type_value `, ` $trait_symbol `, ` $witness_name `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct GetWitnessAttr {
    pub type_value: ParamKey,
    pub trait_symbol: String,
    pub witness_name: String,
    pub ty: TypeHandle,
}

impl GetWitnessAttr {
    /// The type whose member it is.
    pub fn subject(&self, ctx: &Context) -> TypeHandle {
        resolve(ctx, self.type_value)
    }

    /// The same member of `subject`.
    #[must_use]
    pub fn of_subject(&self, ctx: &Context, subject: TypeHandle) -> Self {
        Self {
            type_value: type_expr(ctx, subject),
            ..self.clone()
        }
    }
}

impl Verify for GetWitnessAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_type_value(ctx, "kgen.get_witness", self.type_value)
    }
}

impl TypeQuery for GetWitnessAttr {
    const RANK: u8 = 17;

    fn parts(&self) -> Vec<ParamKey> {
        vec![self.type_value]
    }

    fn answer_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        let type_value = parts[0];
        Ok(ParamKey::new(
            ctx,
            Self {
                type_value,
                ty,
                ..self.clone()
            },
        ))
    }

    fn terms(&self) -> Vec<Term> {
        vec![
            param(self.type_value),
            text(&self.trait_symbol),
            text(&self.witness_name),
        ]
    }

    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        let subject = printer.source(self.type_value);
        write!(f, "{subject}.{}", self.witness_name)
    }
}

/// `#kgen.is_struct_type`: whether the type `type_value` is a struct's, a `Bool`
/// where upstream's is an `i1`.
#[pliron_attr(name = "kgen.is_struct_type", format = "`<` $type_value `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct IsStructTypeAttr {
    pub type_value: ParamKey,
}

impl Verify for IsStructTypeAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_type_value(ctx, "kgen.is_struct_type", self.type_value)
    }
}

impl TypeQuery for IsStructTypeAttr {
    const RANK: u8 = REFLECTION_RANK;

    fn parts(&self) -> Vec<ParamKey> {
        vec![self.type_value]
    }

    fn answer_type(&self, ctx: &Context) -> TypeHandle {
        named_types::bool(ctx)
    }

    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        let type_value = parts[0];
        Ok(ParamKey::new(ctx, Self { type_value }))
    }

    fn terms(&self) -> Vec<Term> {
        vec![param(self.type_value), form(0, [])]
    }

    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        write_reflection(f, printer, self.type_value, &ReflectionQuery::IsStruct)
    }
}

/// `#kgen.struct_field_names`: the names of the fields of the struct `type_value`,
/// a list of `!kgen.string`.
///
/// A constant op that reads one at an `Array` holds it at that type.
#[pliron_attr(
    name = "kgen.struct_field_names",
    format = "`<` $type_value `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StructFieldNamesAttr {
    pub type_value: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for StructFieldNamesAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_type_value(ctx, "kgen.struct_field_names", self.type_value)?;
        let is_list = dyn_cast::<ParamListType>(ctx, self.ty)
            .is_some_and(|list| isa::<StringType>(ctx, list.0));
        if is_list || is_array(ctx, self.ty) {
            return Ok(());
        }
        input_err_noloc!(
            "a struct's field names have type `{}`, not a list of strings'",
            spelled(ctx, self.ty)
        )
    }
}

impl TypeQuery for StructFieldNamesAttr {
    const RANK: u8 = REFLECTION_RANK;

    fn parts(&self) -> Vec<ParamKey> {
        vec![self.type_value]
    }

    fn answer_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        let type_value = parts[0];
        Ok(ParamKey::new(ctx, Self { type_value, ty }))
    }

    fn terms(&self) -> Vec<Term> {
        vec![param(self.type_value), form(2, [])]
    }

    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        write_reflection(f, printer, self.type_value, &ReflectionQuery::FieldNames)
    }
}

/// `#kgen.struct_field_types`: the types of the fields of the struct
/// `type_value`, a list of types.
#[pliron_attr(
    name = "kgen.struct_field_types",
    format = "`<` $type_value `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StructFieldTypesAttr {
    pub type_value: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for StructFieldTypesAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_type_value(ctx, "kgen.struct_field_types", self.type_value)?;
        if is_type_list(ctx, self.ty) {
            return Ok(());
        }
        input_err_noloc!(
            "a struct's field types have type `{}`, not a list of types'",
            spelled(ctx, self.ty)
        )
    }
}

impl TypeQuery for StructFieldTypesAttr {
    const RANK: u8 = REFLECTION_RANK;

    fn parts(&self) -> Vec<ParamKey> {
        vec![self.type_value]
    }

    fn answer_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        let type_value = parts[0];
        Ok(ParamKey::new(ctx, Self { type_value, ty }))
    }

    fn terms(&self) -> Vec<Term> {
        vec![param(self.type_value), form(3, [])]
    }

    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        write_reflection(f, printer, self.type_value, &ReflectionQuery::FieldTypes)
    }
}

/// `#kgen.struct_field_index_by_name`: the position of the field `field_name` of
/// the struct `type_value`, an `Int` where upstream's is an `index`.
#[pliron_attr(
    name = "kgen.struct_field_index_by_name",
    format = "`<` $type_value `, ` $field_name `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StructFieldIndexByNameAttr {
    pub type_value: ParamKey,
    pub field_name: ParamKey,
}

impl Verify for StructFieldIndexByNameAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_type_value(ctx, "kgen.struct_field_index_by_name", self.type_value)?;
        verify_field_name(ctx, self.field_name)
    }
}

impl TypeQuery for StructFieldIndexByNameAttr {
    const RANK: u8 = REFLECTION_RANK;

    fn parts(&self) -> Vec<ParamKey> {
        vec![self.type_value, self.field_name]
    }

    fn answer_type(&self, ctx: &Context) -> TypeHandle {
        named_types::int(ctx)
    }

    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        let (type_value, field_name) = (parts[0], parts[1]);
        Ok(ParamKey::new(
            ctx,
            Self {
                type_value,
                field_name,
            },
        ))
    }

    fn terms(&self) -> Vec<Term> {
        vec![param(self.type_value), form(4, [param(self.field_name)])]
    }

    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        let field_name = printer.source(self.field_name);
        write_reflection(
            f,
            printer,
            self.type_value,
            &format_args!("field_index[{field_name}]()"),
        )
    }
}

/// `#kgen.struct_field_type_by_name`: the type of the field `field_name` of the
/// struct `type_value`.
#[pliron_attr(
    name = "kgen.struct_field_type_by_name",
    format = "`<` $type_value `, ` $field_name `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StructFieldTypeByNameAttr {
    pub type_value: ParamKey,
    pub field_name: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for StructFieldTypeByNameAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_type_value(ctx, "kgen.struct_field_type_by_name", self.type_value)?;
        verify_field_name(ctx, self.field_name)?;
        if is_type(ctx, self.ty) {
            return Ok(());
        }
        input_err_noloc!(
            "a struct's field type has type `{}`, not a metatype",
            spelled(ctx, self.ty)
        )
    }
}

impl TypeQuery for StructFieldTypeByNameAttr {
    const RANK: u8 = REFLECTION_RANK;

    fn parts(&self) -> Vec<ParamKey> {
        vec![self.type_value, self.field_name]
    }

    fn answer_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        let (type_value, field_name) = (parts[0], parts[1]);
        Ok(ParamKey::new(
            ctx,
            Self {
                type_value,
                field_name,
                ty,
            },
        ))
    }

    fn terms(&self) -> Vec<Term> {
        vec![param(self.type_value), form(5, [param(self.field_name)])]
    }

    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        let field_name = printer.source(self.field_name);
        write_reflection(
            f,
            printer,
            self.type_value,
            &format_args!("field[{field_name}].T"),
        )
    }
}

/// `#kgen.get_type_name`: the name of the type `type_value` qualified by its
/// module, a `!kgen.string`. The library's most common types (`SIMD`, `Bool`,
/// `String`, `List`) are bare unless `qualified_builtins`, a `Bool`.
#[pliron_attr(
    name = "kgen.get_type_name",
    format = "`<` $type_value `, ` $qualified_builtins `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct GetTypeNameAttr {
    pub type_value: ParamKey,
    pub qualified_builtins: ParamKey,
}

impl Verify for GetTypeNameAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_type_value(ctx, "kgen.get_type_name", self.type_value)?;
        let ty = self.qualified_builtins.ty(ctx);
        if bool_domain(ctx, ty) == Some(BoolDomain::Bool) {
            return Ok(());
        }
        input_err_noloc!(
            "whether a type's name qualifies the builtins has type `{}`, not `Bool`",
            spelled(ctx, ty)
        )
    }
}

impl TypeQuery for GetTypeNameAttr {
    const RANK: u8 = REFLECTION_RANK;

    fn parts(&self) -> Vec<ParamKey> {
        vec![self.type_value, self.qualified_builtins]
    }

    fn answer_type(&self, ctx: &Context) -> TypeHandle {
        StringType::get(ctx).into()
    }

    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        let (type_value, qualified_builtins) = (parts[0], parts[1]);
        Ok(ParamKey::new(
            ctx,
            Self {
                type_value,
                qualified_builtins,
            },
        ))
    }

    fn terms(&self) -> Vec<Term> {
        vec![
            param(self.type_value),
            form(6, [param(self.qualified_builtins)]),
        ]
    }

    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        if let Some(qualified_builtins) = self.qualified_builtins.as_bool(printer.ctx) {
            let form = TypeNameForm::Name { qualified_builtins };
            let query = ReflectionQuery::TypeName(form);
            return write_reflection(f, printer, self.type_value, &query);
        }
        let flag = printer.source(self.qualified_builtins);
        write_reflection(
            f,
            printer,
            self.type_value,
            &format_args!("name[qualified_builtins={flag}]()"),
        )
    }
}

/// `#kgen.get_base_type_name`: the unqualified name of the type `type_value` is
/// an instance of, a `!kgen.string`.
#[pliron_attr(name = "kgen.get_base_type_name", format = "`<` $type_value `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct GetBaseTypeNameAttr {
    pub type_value: ParamKey,
}

impl Verify for GetBaseTypeNameAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_type_value(ctx, "kgen.get_base_type_name", self.type_value)
    }
}

impl TypeQuery for GetBaseTypeNameAttr {
    const RANK: u8 = REFLECTION_RANK;

    fn parts(&self) -> Vec<ParamKey> {
        vec![self.type_value]
    }

    fn answer_type(&self, ctx: &Context) -> TypeHandle {
        StringType::get(ctx).into()
    }

    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        let type_value = parts[0];
        Ok(ParamKey::new(ctx, Self { type_value }))
    }

    fn terms(&self) -> Vec<Term> {
        vec![param(self.type_value), form(7, [])]
    }

    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        write_reflection(
            f,
            printer,
            self.type_value,
            &ReflectionQuery::TypeName(TypeNameForm::Base),
        )
    }
}

type_queries!(
    GetWitnessAttr,
    IsStructTypeAttr,
    StructFieldNamesAttr,
    StructFieldTypesAttr,
    StructFieldIndexByNameAttr,
    StructFieldTypeByNameAttr,
    GetTypeNameAttr,
    GetBaseTypeNameAttr,
);

/// The place in the canonical order of every reflection of a type, whichever
/// class it is of.
pub(crate) const REFLECTION_RANK: u8 = 10;

/// Write the reflection `query` of the type `type_value` as the call that asks
/// it.
pub(crate) fn write_reflection(
    f: &mut fmt::Formatter<'_>,
    printer: PrinterContext<'_>,
    type_value: ParamKey,
    query: &dyn fmt::Display,
) -> fmt::Result {
    write!(f, "reflect[{}].{query}", printer.source(type_value))
}

/// Refuse the name `field_name` of a struct's field when it is no string.
fn verify_field_name(ctx: &Context, field_name: ParamKey) -> Result<()> {
    let ty = field_name.ty(ctx);
    if isa::<StringType>(ctx, ty) {
        return Ok(());
    }
    input_err_noloc!(
        "a field is named by a value of type `{}`, not `!kgen.string`",
        spelled(ctx, ty)
    )
}

register_attr_interfaces! {
    TypedAttrInterface => [TypeParamAttr, BindParamsAttr, TypeConformsToTraitAttr],
    ParameterAttr => [TypeParamAttr, BindParamsAttr, TypeConformsToTraitAttr],
}
