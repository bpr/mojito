//! What an argument of an application is, asked of the attribute it is.
//!
//! A bracket binds each parameter to one typed attribute, as upstream's
//! `ParamInf::inferAndEmitOneParam` gives a `TypedAttr` for each. A value
//! argument is a constant when it is closed, and otherwise the expression that
//! computes it.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::param::boolean::read_binder;
use super::param::domain::{holds_value, is_trait_metatype, is_type, is_type_list};
use super::param::value::{PayloadValue, constant, type_of};
use super::param::{ParamKey, PayloadBinder, list, type_value};
use super::types::{DeferredType, FuncType, GeneratorType, ParamListType, TargetType, TypeType};
use super::utils::{is_parametric_argument, mentions};
use crate::kgen::declared_params::holds_place;
use crate::kgen::param::error::ParamError;
use crate::kgen::types::StringType;
use crate::lit::origin::{cast_to, mut_cast};
use crate::lit::types::{MetaType, OriginMutSlot, TraitType};
use crate::pop::types::{FloatLiteralType, IntLiteralType};
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// The attribute a value argument holds for `key` ([`PayloadTyArg::value`]).
pub fn argument_key(ctx: &Context, key: ParamKey) -> ParamKey {
    type_value::as_type(ctx, key).map_or(key, |ty| {
        type_value::type_shape(ctx, ty, TypeType::get(ctx).into())
    })
}

/// The constructors of an argument.
impl PayloadTyArg {
    /// The value argument `key` is.
    ///
    /// A type is one of `!kgen.type`, whichever trait typed it where it was
    /// read: an element of a list of a trait's types is bound as a plain type.
    pub fn value(ctx: &Context, key: ParamKey) -> Self {
        Self::Val(argument_key(ctx, key))
    }

    /// The value argument holding `value`, typed by the value alone. A
    /// placeholder, a function symbol over a parameter among them, is one.
    ///
    /// # Errors
    ///
    /// A value no type of the dialects has.
    pub fn constant(ctx: &Context, value: PayloadValue) -> Result<Self, ParamError> {
        if let PayloadValue::Type(ty) = value {
            return Ok(Self::type_value(ctx, ty));
        }
        type_of(ctx, &value)
            .map(|ty| Self::Val(constant(ctx, ty, value)))
            .map_err(|error| ParamError::Unsupported(error.to_string()))
    }

    /// The value argument holding the type `ty`, closed or not.
    pub fn type_value(ctx: &Context, ty: TypeHandle) -> Self {
        Self::Val(type_value::type_shape(ctx, ty, TypeType::get(ctx).into()))
    }

    /// The argument of a parameter that takes a type of the trait `bound`: the
    /// trait or composition `traits`, converted to the parameter's type.
    pub fn trait_value(ctx: &Context, traits: Vec<String>, bound: Vec<String>) -> Self {
        let bound = TraitType::get(ctx, bound).into();
        let ty = MetaType::get(ctx, bound).into();
        Self::Val(constant(ctx, ty, PayloadValue::Trait(traits)))
    }

    /// The trait argument of a `type_of(AnyType)` slot: a type pack's
    /// `TypeList` trait, or `VariadicPack`'s `element_trait`.
    pub fn pack_trait(ctx: &Context, traits: Vec<String>) -> Self {
        Self::trait_value(ctx, traits, vec!["AnyType".to_string()])
    }

    /// A type pack's element list ([`list::type_list`]).
    pub fn type_list(ctx: &Context, elements: &[TypeHandle]) -> Self {
        Self::Val(list::type_list(ctx, elements))
    }

    /// A value pack's list of the arguments its elements bound
    /// ([`list::value_list`]).
    ///
    ///
    /// # Errors
    ///
    /// An element that is an origin, or a placeholder beside an expression,
    /// which no list attribute holds, and elements that differ in type.
    pub fn value_list(ctx: &Context, elements: &[Self]) -> Result<Self, ParamError> {
        let unlisted = |element: &str| ParamError::Unsupported(format!("a pack lists {element}"));
        let keys = elements
            .iter()
            .map(|element| match element {
                Self::Ty(ty) => Ok(type_value::type_shape(ctx, *ty, TypeType::get(ctx).into())),
                Self::Val(key) => Ok(*key),
                Self::Origin(_) => Err(unlisted("an origin")),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let closed = keys.iter().all(|key| key.is_constant(ctx));
        if !closed && keys.iter().any(|key| holds_place(ctx, *key)) {
            return Err(unlisted("a value nothing is known of"));
        }
        list::value_list(ctx, keys).map(Self::Val)
    }

    /// The argument of an `Origin[mut=mutability]` parameter, `origin`.
    pub fn origin(ctx: &Context, origin: ParamKey, mutability: OriginMutSlot) -> Self {
        Self::Origin(mut_cast(ctx, origin, mutability))
    }

    /// `origin` in place of this argument, cast to the type of the origin this
    /// one holds, if it holds one.
    #[must_use]
    pub fn with_origin(&self, ctx: &Context, origin: ParamKey) -> Self {
        match self {
            Self::Origin(held) => Self::Origin(cast_to(ctx, origin, held.ty(ctx))),
            _ => Self::Origin(origin),
        }
    }
}

/// What an argument holds.
impl PayloadTyArg {
    /// The type of a type argument.
    pub const fn as_type(&self) -> Option<TypeHandle> {
        match self {
            Self::Ty(ty) => Some(*ty),
            _ => None,
        }
    }

    /// The origin of an origin argument, a set's included.
    pub const fn as_origin(&self) -> Option<ParamKey> {
        match self {
            Self::Origin(origin) => Some(*origin),
            _ => None,
        }
    }

    /// The attribute a value argument is, a placeholder's included.
    pub const fn as_key(&self) -> Option<ParamKey> {
        match self {
            Self::Val(key) => Some(*key),
            _ => None,
        }
    }

    /// The constant a value argument is, a placeholder's included.
    pub fn as_constant<'c>(&self, ctx: &'c Context) -> Option<&'c PayloadValue> {
        self.as_key()?.value(ctx)
    }

    /// [`Self::as_constant`] as the attribute it is.
    pub fn as_constant_key(&self, ctx: &Context) -> Option<ParamKey> {
        self.as_key().filter(|key| key.is_constant(ctx))
    }

    /// The expression a value argument is, when it is no constant.
    pub fn as_residual(&self, ctx: &Context) -> Option<ParamKey> {
        self.as_key().filter(|key| !key.is_constant(ctx))
    }

    /// The type a value argument holds, closed or not.
    pub fn as_type_value(&self, ctx: &Context) -> Option<TypeHandle> {
        type_value::as_type(ctx, self.as_key()?)
    }

    /// The `Bool` a value argument is.
    pub fn as_bool(&self, ctx: &Context) -> Option<bool> {
        match self.as_constant(ctx)? {
            PayloadValue::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// The parameter a value argument is exactly a read of.
    pub fn as_binder<'c>(&self, ctx: &'c Context) -> Option<&'c PayloadBinder> {
        read_binder(ctx, self.as_key()?)
    }

    /// The attribute a value parameter bound to this argument takes. `None` for
    /// a placeholder, a type, or an origin.
    pub fn bound_value(&self, ctx: &Context) -> Option<ParamKey> {
        self.as_key().filter(|key| !holds_place(ctx, *key))
    }

    /// The types of a type pack's element list, when each is known.
    pub fn type_list_elements(&self, ctx: &Context) -> Option<Vec<TypeHandle>> {
        list::known_types(ctx, self.as_key()?, None)
    }

    /// The elements of a list of values whose length is known, a type among
    /// them as a value argument holds it ([`Self::value`]).
    pub fn value_list_elements(&self, ctx: &Context) -> Option<Vec<Self>> {
        let list = self.as_key().filter(|_| self.is_parameter_list(ctx))?;
        if let Some(PayloadValue::Tuple(values)) = self.as_constant(ctx) {
            return (values.iter())
                .map(|value| Self::constant(ctx, value.value(ctx)?.clone()).ok())
                .collect();
        }
        let elements = list::elements(ctx, list, None).ok().flatten()?;
        let argument = |element: ParamKey| {
            if is_type(ctx, element.ty(ctx)) {
                Self::type_value(ctx, type_value::resolve(ctx, element))
            } else {
                Self::value(ctx, element)
            }
        };
        Some(elements.into_iter().map(argument).collect())
    }
}

/// What kind of argument one is.
impl PayloadTyArg {
    /// Whether this is a value argument.
    pub const fn is_value(&self) -> bool {
        matches!(self, Self::Val(_))
    }

    /// Whether this is an origin argument, a set's included.
    pub const fn is_origin(&self) -> bool {
        matches!(self, Self::Origin { .. })
    }

    /// Whether this value argument is a list of values or types, closed or not.
    pub fn is_parameter_list(&self, ctx: &Context) -> bool {
        self.query(
            ctx,
            |value| matches!(value, PayloadValue::Tuple(_)),
            |key| isa::<ParamListType>(ctx, key.ty(ctx)),
        )
    }

    /// Whether this value argument is a trait, or an expression whose value is
    /// one.
    pub fn is_trait_valued(&self, ctx: &Context) -> bool {
        self.query(
            ctx,
            |value| matches!(value, PayloadValue::Trait(_)),
            |key| is_trait_metatype(ctx, key.ty(ctx)),
        )
    }

    /// Whether this value argument is a trait or a list of types.
    pub fn is_metatype_valued(&self, ctx: &Context) -> bool {
        self.query(
            ctx,
            |value| matches!(value, PayloadValue::Trait(_)),
            |key| is_metatype_valued(ctx, key),
        )
    }

    /// Whether this value argument is compile-time data no run-time value
    /// holds: a trait, a list of types, a `!kgen.string`, a literal's
    /// attribute, or a generator that yields no function.
    pub fn is_compile_time_only(&self, ctx: &Context) -> bool {
        self.query(
            ctx,
            |value| value.is_compile_time_only(ctx),
            |key| is_compile_time_only(ctx, key),
        )
    }

    /// Whether this value argument has no run-time form at its call, which
    /// carries it as a parameter attribute alone: a function or closed data a
    /// constant holds whole, beside what is
    /// [compile-time only](Self::is_compile_time_only).
    pub fn is_parameter_attribute(&self, ctx: &Context) -> bool {
        self.query(
            ctx,
            |value| value.is_parameter_attribute(ctx),
            |key| isa::<FuncType>(ctx, key.ty(ctx)) || is_compile_time_only(ctx, key),
        )
    }

    /// Whether this value argument names a parameter or an unsolved slot
    /// anywhere below it.
    pub fn is_symbolic(&self, ctx: &Context) -> bool {
        self.is_value() && is_parametric_argument(ctx, self, false)
    }

    /// The answer of `closed` for a constant, of `open` for any other value
    /// argument, and `false` for a type or an origin.
    fn query(
        &self,
        ctx: &Context,
        closed: impl FnOnce(&PayloadValue) -> bool,
        open: impl FnOnce(ParamKey) -> bool,
    ) -> bool {
        self.as_key().is_some_and(|key| match key.value(ctx) {
            Some(value) => closed(value),
            None => open(key),
        })
    }
}

impl PayloadValue {
    /// [`PayloadTyArg::is_compile_time_only`] of a constant.
    pub fn is_compile_time_only(&self, ctx: &Context) -> bool {
        match self {
            Self::Trait(_)
            | Self::KgenString(_)
            | Self::PopIntLiteral(_)
            | Self::PopFloatLiteral(_)
            | Self::MlirAttr(_)
            | Self::KgenTarget(_)
            | Self::Generator { .. } => true,
            Self::List(values) | Self::Tuple(values) => values.iter().any(|value| {
                !value.is_constant(ctx)
                    || value.value(ctx).is_some_and(|value| {
                        matches!(value, Self::Type(_)) || value.is_compile_time_only(ctx)
                    })
            }),
            _ => false,
        }
    }

    /// [`PayloadTyArg::is_parameter_attribute`] of a constant.
    pub fn is_parameter_attribute(&self, ctx: &Context) -> bool {
        matches!(self, Self::Str(_) | Self::FuncSymbol { .. })
            || self.is_compile_time_only(ctx)
            || self.is_closed_data(ctx)
    }

    /// Whether this value is data a constant holds whole: a scalar, a vector,
    /// or an aggregate of those, a struct or a tuple holding strings among
    /// them. A string alone is not, since it owns a buffer.
    pub fn is_closed_data(&self, ctx: &Context) -> bool {
        self.is_closed_leaf(ctx)
            || matches!(self, Self::Struct { .. } | Self::Tuple(_)) && self.owns_string_buffer(ctx)
    }

    /// Whether this value is a scalar, a vector, frozen memory, a bare
    /// function's symbol, or an aggregate of those.
    fn is_closed_leaf(&self, ctx: &Context) -> bool {
        let closed = |key: ParamKey| {
            key.value(ctx)
                .is_some_and(|value| value.is_closed_leaf(ctx))
        };
        match self {
            Self::Int(_)
            | Self::UInt(_)
            | Self::Index(_)
            | Self::Float(_)
            | Self::IntLiteral(_)
            | Self::FloatLiteral(_)
            | Self::Bool(_)
            | Self::None
            | Self::Dtype(_)
            | Self::Simd { .. } => true,
            Self::FuncSymbol { arguments, .. } => arguments.is_empty(),
            Self::Variant { payload, .. } => payload.iter().copied().all(closed),
            Self::Pointer { memory, .. } => memory.written().all(|slot| {
                slot.value(ctx)
                    .is_some_and(|value| value.is_frozen_memory_slot(ctx))
            }),
            Self::Struct { fields, .. } => fields.iter().all(|field| closed(field.value)),
            Self::Tuple(elements) | Self::PopArray { elements, .. } => {
                elements.iter().copied().all(closed)
            }
            _ => false,
        }
    }

    /// Whether this value is a struct, a tuple, or a `#pop.array` whose leaves
    /// are closed or strings, at least one a string.
    fn owns_string_buffer(&self, ctx: &Context) -> bool {
        let leaves: Option<Vec<&Self>> = match self {
            Self::Struct { fields, .. } => (fields.iter())
                .map(|field| field.value.value(ctx))
                .collect(),
            Self::Tuple(elements) | Self::PopArray { elements, .. } => {
                elements.iter().map(|element| element.value(ctx)).collect()
            }
            _ => None,
        };
        let owns = |value: &Self| matches!(value, Self::Str(_)) || value.owns_string_buffer(ctx);
        leaves.is_some_and(|leaves| {
            (leaves.iter()).all(|value| owns(value) || value.is_closed_leaf(ctx))
                && leaves.into_iter().any(owns)
        })
    }

    /// Whether a written slot of frozen memory holds this value: a closed leaf,
    /// a string, or a struct or a tuple of such slots.
    fn is_frozen_memory_slot(&self, ctx: &Context) -> bool {
        let slot = |key: ParamKey| {
            key.value(ctx)
                .is_some_and(|value| value.is_frozen_memory_slot(ctx))
        };
        match self {
            Self::Str(_) => true,
            Self::Struct { fields, .. } => fields.iter().all(|field| slot(field.value)),
            Self::Tuple(elements) => elements.iter().copied().all(slot),
            _ => self.is_closed_leaf(ctx),
        }
    }
}

fn is_metatype_valued(ctx: &Context, key: ParamKey) -> bool {
    let ty = key.ty(ctx);
    is_trait_metatype(ctx, ty) || is_type_list(ctx, ty)
}

/// [`PayloadTyArg::is_compile_time_only`] of an expression.
fn is_compile_time_only(ctx: &Context, key: ParamKey) -> bool {
    let ty = key.ty(ctx);
    let only = |ty| {
        isa::<StringType>(ctx, ty)
            || isa::<IntLiteralType>(ctx, ty)
            || isa::<FloatLiteralType>(ctx, ty)
            || isa::<DeferredType>(ctx, ty)
            || isa::<TargetType>(ctx, ty)
            || dyn_cast::<GeneratorType>(ctx, ty)
                .is_some_and(|generator| !isa::<FuncType>(ctx, generator.body))
    };
    is_metatype_valued(ctx, key) || holds_value(ctx, ty) && mentions(ctx, ty, &only)
}

#[cfg(test)]
mod tests;
