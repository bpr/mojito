//! The constant of a value with parts: upstream's `#kgen.struct`,
//! `#kgen.variant`, and `#pop.array`.
//!
//! Each holds typed attributes, as `#kgen.param_list` and `#lit.struct` do.
//! [`AggregateConstant`] is what differs between the three, and
//! `aggregate_constants!` gives each class the interfaces from it. Upstream's
//! may hold any attribute, and one of them asks its own whether it is a constant.
//! Here each part is one, which the verifiers ask ([`verify_parts`]).

use std::fmt;

use pliron::attribute::verify_attr;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::is_nominal_instance;

use super::domain::{is_type, spelled};
use super::order::{Term, constants_term, form, number, same_type, types_term};
use super::{ParamKey, spelled_param};
use crate::display::{PrinterContext, write_constants};
use crate::kgen::types::{ParamListType, ParamType, StructType, VariantType};
use crate::lit;
use crate::lit::attrs::{LITStructAttr, PayloadField};
use crate::types::{PayloadTyArg, dyn_cast, isa};

use super::attrs::ParamListAttr;
use crate::pop::attrs::ArrayAttr;

/// What tells one class of such constants from another.
pub trait AggregateConstant: Clone {
    /// The parts, in order.
    fn parts(&self) -> Vec<ParamKey>;

    /// The type of the constant.
    fn constant_type(&self) -> TypeHandle;

    /// The constant of the same class over `parts`, at the type `ty`.
    #[must_use]
    fn over(&self, parts: Vec<ParamKey>, ty: TypeHandle) -> Self;

    /// What tells the constant from another of its class.
    fn term(&self, ctx: &Context) -> Term;

    /// Print the constant as a diagnostic spells it.
    ///
    /// # Errors
    ///
    /// As the formatter.
    fn spell(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result;
}

/// `#kgen.struct`: the constant of a `!kgen.struct`, by its elements.
#[pliron_attr(
    name = "kgen.struct",
    format = "`<` vec($values, CharSpace(`,`)) `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StructAttr {
    pub values: Vec<ParamKey>,
    pub ty: TypeHandle,
}

impl StructAttr {
    /// The constant struct of the constants `values`, of their types.
    pub fn get(ctx: &Context, values: Vec<ParamKey>) -> ParamKey {
        let types = values.iter().map(|value| value.ty(ctx)).collect();
        let ty = StructType::get(ctx, types).into();
        ParamKey::new(ctx, Self { values, ty })
    }
}

impl Verify for StructAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(held) = dyn_cast::<StructType>(ctx, self.ty) else {
            return input_err_noloc!(
                "a `kgen.struct` constant has type `{}`, not a `!kgen.struct`",
                spelled(ctx, self.ty)
            );
        };
        verify_parts(ctx, "kgen.struct", &self.values, &held.0)
    }
}

impl AggregateConstant for StructAttr {
    fn parts(&self) -> Vec<ParamKey> {
        self.values.clone()
    }

    fn constant_type(&self) -> TypeHandle {
        self.ty
    }

    fn over(&self, values: Vec<ParamKey>, ty: TypeHandle) -> Self {
        Self { values, ty }
    }

    fn term(&self, ctx: &Context) -> Term {
        form(6, [constants_term(ctx, &self.values)])
    }

    fn spell(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        write_constants(f, printer, "(", &self.values, ")")
    }
}

/// `#kgen.variant`: the constant of a `!kgen.variant` whose alternative `index`
/// holds `value`.
#[pliron_attr(name = "kgen.variant", format = "`<` $value `, ` $index `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct VariantAttr {
    pub value: ParamKey,
    pub index: u64,
    pub ty: TypeHandle,
}

impl VariantAttr {
    /// The variant of `alternatives` whose alternative `index` holds the
    /// constant `value`.
    pub fn get(
        ctx: &Context,
        value: ParamKey,
        index: u64,
        alternatives: Vec<TypeHandle>,
    ) -> ParamKey {
        let ty = VariantType::get(ctx, alternatives).into();
        ParamKey::new(ctx, Self { value, index, ty })
    }
}

impl Verify for VariantAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(held) = dyn_cast::<VariantType>(ctx, self.ty) else {
            return input_err_noloc!(
                "a `kgen.variant` constant has type `{}`, not a `!kgen.variant`",
                spelled(ctx, self.ty)
            );
        };
        let position = usize::try_from(self.index).unwrap_or(usize::MAX);
        let Some(alternative) = held.0.get(position) else {
            return input_err_noloc!("variant index {} is out of bounds", self.index);
        };
        verify_parts(ctx, "kgen.variant", &[self.value], &[*alternative])
    }
}

impl AggregateConstant for VariantAttr {
    fn parts(&self) -> Vec<ParamKey> {
        vec![self.value]
    }

    fn constant_type(&self) -> TypeHandle {
        self.ty
    }

    fn over(&self, parts: Vec<ParamKey>, ty: TypeHandle) -> Self {
        Self {
            value: parts.first().copied().unwrap_or(self.value),
            index: self.index,
            ty,
        }
    }

    fn term(&self, ctx: &Context) -> Term {
        let value = constants_term(ctx, &[self.value]);
        form(13, [types_term(ctx, self.ty), number(self.index), value])
    }

    fn spell(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        write!(f, "variant[{}]", self.index)?;
        if self.value.is_none(printer.ctx) {
            return Ok(());
        }
        write_constants(f, printer, "(", &[self.value], ")")
    }
}

/// The parts of a constant aggregate.
impl ParamKey {
    /// The elements of a constant list, a `#kgen.param_list` whose every element
    /// is a constant.
    pub fn as_list(self, ctx: &Context) -> Option<&[Self]> {
        self.dyn_cast::<ParamListAttr>(ctx)
            .filter(|_| self.is_constant(ctx))
            .map(|held| held.values.as_slice())
    }

    /// The elements of a constant `!kgen.struct`.
    pub fn as_storage(self, ctx: &Context) -> Option<&[Self]> {
        self.dyn_cast::<StructAttr>(ctx)
            .map(|held| held.values.as_slice())
    }

    /// The elements of a constant list or of a constant `!kgen.struct`.
    pub fn as_sequence(self, ctx: &Context) -> Option<&[Self]> {
        if let Some(held) = self.as_struct(ctx)
            && held.is(ctx, LangItem::Tuple)
        {
            return held.field("storage")?.as_storage(ctx);
        }
        self.as_list(ctx).or_else(|| self.as_storage(ctx))
    }

    /// Whether this is a constant with parts, a literal of the library's among
    /// them.
    pub fn is_aggregate(self, ctx: &Context) -> bool {
        self.as_list(ctx).is_some()
            || self.isa::<StructAttr>(ctx)
            || self.isa::<ArrayAttr>(ctx)
            || self.isa::<VariantAttr>(ctx)
            || (self.dyn_cast::<LITStructAttr>(ctx)).is_some_and(|held| held.spelling.is_none())
    }

    /// The elements of a constant `!pop.array`.
    pub fn as_array(self, ctx: &Context) -> Option<&[Self]> {
        self.dyn_cast::<ArrayAttr>(ctx)
            .map(|held| held.values.as_slice())
    }

    /// The constant struct of the library or the program, but for a literal of
    /// the library's ([`Self::as_literal`]).
    pub fn as_struct(self, ctx: &Context) -> Option<&LITStructAttr> {
        self.dyn_cast::<LITStructAttr>(ctx)
            .filter(|held| held.spelling.is_none() && !held.is_literal(ctx))
    }

    /// The constants directly below an aggregate, in order; none for any other
    /// parameter, a list that is no constant among them.
    pub fn parts(self, ctx: &Context) -> Vec<Self> {
        let values = (self.as_list(ctx))
            .or_else(|| self.as_storage(ctx))
            .or_else(|| self.as_array(ctx));
        if let Some(values) = values {
            return values.to_vec();
        }
        if let Some(held) = self.dyn_cast::<VariantAttr>(ctx) {
            return held.parts();
        }
        self.dyn_cast::<LITStructAttr>(ctx)
            .filter(|held| held.spelling.is_none())
            .map_or_else(Vec::new, |held| {
                held.fields.iter().map(|field| field.value).collect()
            })
    }

    /// The aggregate over `parts` in place of its own, at the type `ty`; any
    /// other parameter as it is.
    #[must_use]
    pub fn over_parts(self, ctx: &Context, parts: Vec<Self>, ty: TypeHandle) -> Self {
        if let Some(held) = self.dyn_cast::<StructAttr>(ctx) {
            return Self::new(ctx, held.over(parts, ty));
        }
        if let Some(held) = self.dyn_cast::<ArrayAttr>(ctx) {
            return Self::new(ctx, held.over(parts, ty));
        }
        if let Some(held) = self.dyn_cast::<VariantAttr>(ctx) {
            return Self::new(ctx, held.over(parts, ty));
        }
        if self.isa::<ParamListAttr>(ctx) {
            return Self::new(ctx, ParamListAttr { values: parts, ty });
        }
        match self.dyn_cast::<LITStructAttr>(ctx) {
            Some(held) if held.spelling.is_none() => Self::new(ctx, held.over(&parts, ty)),
            _ => self,
        }
    }
}

/// The storage `key` at the struct type `ty` that has it for its one field: the
/// `storage` of a `Tuple`, or the `_array` of an `Array`, whose list of names is
/// its elements. `None` at any other type.
pub fn in_struct(ctx: &Context, key: ParamKey, ty: TypeHandle) -> Option<ParamKey> {
    // Of a type the function reading it still has a parameter for, the constant
    // keeps its own.
    if isa::<ParamType>(ctx, ty) {
        return Some(key);
    }
    if let Some(list) = dyn_cast::<ParamListType>(ctx, ty).map(|list| list.0) {
        let values = key.as_sequence(ctx).or_else(|| key.as_array(ctx))?;
        let values: Vec<_> = (values.iter())
            .map(|value| match (value.as_text(ctx), is_type(ctx, list)) {
                (Some(_), false) => value.retyped(ctx, list),
                _ => *value,
            })
            .collect();
        return Some(ParamListAttr::constant(ctx, &values, list));
    }
    let (symbol, element) = {
        let held = dyn_cast::<lit::types::StructType>(ctx, ty)?;
        let element = held.args.first().and_then(|argument| match argument {
            PayloadTyArg::Ty(ty) => Some(*ty),
            _ => None,
        });
        (held.symbol.clone(), element)
    };
    let (name, value) = if is_nominal_instance(&symbol, LangItem::Tuple.linked()) {
        (
            "storage",
            StructAttr::get(ctx, key.as_sequence(ctx)?.to_vec()),
        )
    } else if is_nominal_instance(&symbol, LangItem::Array.linked()) {
        let array = if key.isa::<ArrayAttr>(ctx) {
            key
        } else {
            let values = key.as_sequence(ctx)?;
            let element = element.unwrap_or_else(|| {
                let string = LangItem::String.linked().to_string();
                lit::types::StructType::get(ctx, string, Vec::new()).into()
            });
            let values = (values.iter())
                .map(|value| value.retyped(ctx, element))
                .collect();
            ArrayAttr::get(ctx, values, element)
        };
        ("_array", array)
    } else {
        return None;
    };
    let name = name.to_string();
    Some(LITStructAttr::constant(
        ctx,
        ty,
        vec![PayloadField { name, value }],
    ))
}

/// Refuse a constant of the class `class` a part of which is no constant or has
/// not the type `types` gives it.
pub fn verify_parts(
    ctx: &Context,
    class: &str,
    parts: &[ParamKey],
    types: &[TypeHandle],
) -> Result<()> {
    if parts.len() != types.len() {
        return input_err_noloc!(
            "a `{class}` constant holds {} element(s) where its type has {}",
            parts.len(),
            types.len()
        );
    }
    verify_constants(ctx, class, parts)?;
    for (position, (part, expected)) in parts.iter().zip(types).enumerate() {
        let found = part.ty(ctx);
        if !same_type(ctx, found, *expected) {
            return input_err_noloc!(
                "element {position} of a `{class}` constant has type `{}`, not `{}`",
                spelled(ctx, found),
                spelled(ctx, *expected)
            );
        }
    }
    Ok(())
}

/// Refuse a constant of the class `class` that holds what is no constant.
pub fn verify_constants(ctx: &Context, class: &str, parts: &[ParamKey]) -> Result<()> {
    for part in parts {
        verify_attr(&*part.attribute(ctx), ctx)?;
    }
    match parts.iter().find(|part| !part.is_constant(ctx)) {
        Some(open) => input_err_noloc!(
            "a `{class}` constant holds `{}`, which is no constant",
            spelled_param(ctx, *open)
        ),
        None => Ok(()),
    }
}

/// Give each class of [`AggregateConstant`] listed the interfaces of a parameter
/// expression.
macro_rules! aggregate_constants {
    ($($class:ident),+ $(,)?) => { $(
        const _: () = {
            use pliron::builtin::attr_interfaces::TypedAttrInterface;
            use pliron::context::Context;
            use pliron::r#type::TypeHandle;
            use $crate::display::PrinterContext;
            use $crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
            use $crate::kgen::param::ParamKey;
            use $crate::kgen::param::aggregate::{AggregateConstant, in_struct};
            use $crate::kgen::param::error::ParamError;
            use $crate::kgen::param::order::Term;

            impl TypedAttrInterface for $class {
                fn get_type(&self, _: &Context) -> TypeHandle {
                    self.constant_type()
                }
            }

            impl ParameterAttr for $class {
                fn key(&self, ctx: &Context) -> ParamKey {
                    ParamKey::new(ctx, self.clone())
                }

                fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
                    in_struct(ctx, self.clone().key(ctx), ty)
                        .unwrap_or_else(|| ParamKey::new(ctx, self.over(self.parts(), ty)))
                }

                fn is_constant(&self, _: &Context) -> bool {
                    true
                }

                fn is_closed(&self, _: &Context) -> bool {
                    true
                }

                fn replace_sub_elements(
                    &self,
                    ctx: &Context,
                    key: ParamKey,
                    walk: &mut dyn SubElementReplacer,
                ) -> std::result::Result<ParamKey, ParamError> {
                    let parts = self.parts();
                    let replaced = (parts.iter())
                        .map(|part| walk.param(*part))
                        .collect::<std::result::Result<Vec<_>, _>>()?;
                    let ty = walk.declared(self.constant_type())?;
                    Ok(if replaced == parts && ty == self.constant_type() {
                        key
                    } else {
                        ParamKey::new(ctx, self.over(replaced, ty))
                    })
                }

                fn rank(&self, _: &Context) -> u8 {
                    0
                }

                fn terms(&self, ctx: &Context) -> Vec<Term> {
                    vec![self.term(ctx)]
                }

                fn print_display_value(
                    &self,
                    f: &mut std::fmt::Formatter<'_>,
                    printer: PrinterContext<'_>,
                    _: ParamKey,
                    _: u8,
                ) -> std::fmt::Result {
                    self.spell(f, printer)
                }
            }
        };
    )*

        $crate::registration::register_attr_interfaces! {
            ::pliron::builtin::attr_interfaces::TypedAttrInterface => [$($class),+],
            $crate::kgen::attr_interfaces::ParameterAttr => [$($class),+],
        }
    };
}
pub(crate) use aggregate_constants;

aggregate_constants!(StructAttr, VariantAttr);
