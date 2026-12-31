//! What an argument of an application is, asked of the attribute it is.
//!
//! A bracket binds each parameter to one typed attribute, as upstream's
//! `ParamInf::inferAndEmitOneParam` gives a `TypedAttr` for each. A value
//! argument is a constant when it is closed, and otherwise the expression that
//! computes it.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::param::boolean::read_binder;
use super::param::domain::{holds_value, is_trait_metatype, is_type, is_type_list, vector};
use super::param::value::{PayloadValue, ScalarValue, constant, nested_key};
use super::param::{ParamKey, PayloadBinder, list, spelled_param, type_value};
use super::types::{
    DeferredType, FuncType, GeneratorType, ParamListType, StringType, TargetType, TypeType,
};
use super::utils::{is_parametric_argument, mentions};
use crate::kgen::declared_params::holds_place;
use crate::kgen::param::error::ParamError;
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

    /// The value argument holding the constant `key`, typed by its value alone.
    /// A placeholder, a function symbol over a parameter among them, is one.
    ///
    /// # Errors
    ///
    /// An expression, and a value no type of the dialects has.
    pub fn constant(ctx: &Context, key: ParamKey) -> Result<Self, ParamError> {
        match key.value(ctx) {
            Some(PayloadValue::Type(ty)) => Ok(Self::type_value(ctx, *ty)),
            _ => nested_key(ctx, key)
                .map(Self::Val)
                .ok_or_else(|| ParamError::NotConstant(spelled_param(ctx, key))),
        }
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
    pub fn as_constant(&self, ctx: &Context) -> Option<ParamKey> {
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

    /// The `Bool` a value argument is, which a one-lane mask is not.
    pub fn as_bool(&self, ctx: &Context) -> Option<bool> {
        let key = self.as_key()?;
        match key.as_scalar(ctx)? {
            ScalarValue::Bool(value) if vector(ctx, key.ty(ctx)).is_none() => Some(value),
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
        if let Some(PayloadValue::Tuple(values)) = list.value(ctx) {
            return (values.iter())
                .map(|value| Self::constant(ctx, *value).ok())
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
        self.as_key().is_some_and(|key| match key.value(ctx) {
            Some(value) => matches!(value, PayloadValue::Tuple(_)),
            None => isa::<ParamListType>(ctx, key.ty(ctx)),
        })
    }

    /// Whether this value argument is a trait, or an expression whose value is
    /// one.
    pub fn is_trait_valued(&self, ctx: &Context) -> bool {
        self.as_key().is_some_and(|key| match key.value(ctx) {
            Some(value) => matches!(value, PayloadValue::Trait(_)),
            None => is_trait_metatype(ctx, key.ty(ctx)),
        })
    }

    /// Whether this value argument is a trait or a list of types.
    pub fn is_metatype_valued(&self, ctx: &Context) -> bool {
        self.as_key().is_some_and(|key| match key.value(ctx) {
            Some(value) => matches!(value, PayloadValue::Trait(_)),
            None => is_metatype_valued(ctx, key),
        })
    }

    /// Whether this value argument is compile-time data no run-time value
    /// holds: a trait, a list of types, a `!kgen.string`, a literal's
    /// attribute, or a generator that yields no function.
    pub fn is_compile_time_only(&self, ctx: &Context) -> bool {
        (self.as_key()).is_some_and(|key| is_compile_time_only(ctx, key))
    }

    /// Whether this value argument has no run-time form at its call, which
    /// carries it as a parameter attribute alone: a function or closed data a
    /// constant holds whole, beside what is
    /// [compile-time only](Self::is_compile_time_only).
    pub fn is_parameter_attribute(&self, ctx: &Context) -> bool {
        self.as_key().is_some_and(|key| match key.value(ctx) {
            Some(PayloadValue::FuncSymbol { .. }) => true,
            Some(_) => {
                key.as_string(ctx).is_some()
                    || is_compile_time_only(ctx, key)
                    || key.is_closed_data(ctx)
            }
            None if key.is_constant(ctx) => true,
            None => isa::<FuncType>(ctx, key.ty(ctx)) || is_compile_time_only(ctx, key),
        })
    }

    /// Whether this value argument names a parameter or an unsolved slot
    /// anywhere below it.
    pub fn is_symbolic(&self, ctx: &Context) -> bool {
        self.is_value() && is_parametric_argument(ctx, self, false)
    }
}

impl ParamKey {
    /// Whether this constant is data held whole: a scalar, a vector, or an
    /// aggregate of those, a struct or a tuple holding strings among them. A
    /// string alone is not, since it owns a buffer.
    pub fn is_closed_data(self, ctx: &Context) -> bool {
        let aggregate = matches!(
            self.value(ctx),
            Some(PayloadValue::Struct { .. } | PayloadValue::Tuple(_))
        );
        self.is_closed_leaf(ctx) || aggregate && self.owns_string_buffer(ctx)
    }

    /// Whether this constant is a scalar, a vector, frozen memory, a bare
    /// function's symbol, or an aggregate of those. An expression is none.
    fn is_closed_leaf(self, ctx: &Context) -> bool {
        if self.as_string(ctx).is_some() {
            return false;
        }
        let closed = |key: Self| key.is_closed_leaf(ctx);
        let Some(value) = self.value(ctx) else {
            return self.is_constant(ctx) && !is_compile_time_only(ctx, self);
        };
        match value {
            PayloadValue::FuncSymbol { arguments, .. } => arguments.is_empty(),
            PayloadValue::Variant { payload, .. } => payload.iter().copied().all(closed),
            PayloadValue::Pointer { memory, .. } => {
                (memory.written()).all(|slot| slot.is_frozen_memory_slot(ctx))
            }
            PayloadValue::Struct { fields, .. } => fields.iter().all(|field| closed(field.value)),
            PayloadValue::Tuple(elements) | PayloadValue::PopArray { elements, .. } => {
                elements.iter().copied().all(closed)
            }
            _ => false,
        }
    }

    /// Whether this constant is a struct, a tuple, or a `#pop.array` whose
    /// leaves are closed or strings, at least one a string.
    fn owns_string_buffer(self, ctx: &Context) -> bool {
        let leaves: Vec<_> = match self.value(ctx) {
            Some(PayloadValue::Struct { fields, .. }) => {
                fields.iter().map(|field| field.value).collect()
            }
            Some(PayloadValue::Tuple(elements) | PayloadValue::PopArray { elements, .. }) => {
                elements.clone()
            }
            _ => return false,
        };
        let owns = |key: &Self| key.as_string(ctx).is_some() || key.owns_string_buffer(ctx);
        leaves
            .iter()
            .all(|key| owns(key) || key.is_closed_leaf(ctx))
            && leaves.iter().any(owns)
    }

    /// Whether a written slot of frozen memory holds this constant: a closed
    /// leaf, a string, or a struct or a tuple of such slots.
    fn is_frozen_memory_slot(self, ctx: &Context) -> bool {
        if self.as_string(ctx).is_some() {
            return true;
        }
        let slot = |key: Self| key.is_frozen_memory_slot(ctx);
        match self.value(ctx) {
            Some(PayloadValue::Struct { fields, .. }) => {
                fields.iter().all(|field| slot(field.value))
            }
            Some(PayloadValue::Tuple(elements)) => elements.iter().copied().all(slot),
            _ => self.is_closed_leaf(ctx),
        }
    }
}

fn is_metatype_valued(ctx: &Context, key: ParamKey) -> bool {
    let ty = key.ty(ctx);
    is_trait_metatype(ctx, ty) || is_type_list(ctx, ty)
}

/// [`PayloadTyArg::is_compile_time_only`] of a parameter: what a list or a
/// tuple holds, and what the type of any other says.
fn is_compile_time_only(ctx: &Context, key: ParamKey) -> bool {
    if let Some(value) = key.value(ctx) {
        let only = |key: &ParamKey| {
            !key.is_constant(ctx)
                || matches!(key.value(ctx), Some(PayloadValue::Type(_)))
                || is_compile_time_only(ctx, *key)
        };
        return match value {
            PayloadValue::Trait(_) | PayloadValue::Generator { .. } => true,
            PayloadValue::List(values) | PayloadValue::Tuple(values) => values.iter().any(only),
            _ => false,
        };
    }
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
