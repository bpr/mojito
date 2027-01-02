//! A question asked of a type that is an attribute class of its own.
//!
//! Upstream's reflection classes (`#kgen.struct_field_types`,
//! `#kgen.get_type_name`) hold a type value, at most one more parameter, and
//! the type of the answer. [`TypeQuery`] is what differs, and `type_queries!`
//! gives each class the interfaces from it.

use std::fmt;

use pliron::context::Context;
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use super::ParamKey;
use super::domain::{is_type, spelled};
use super::error::ParamError;
use super::generator;
use super::order::Term;
use crate::display::PrinterContext;
use crate::kgen::attr_interfaces::SubElementReplacer;

/// What tells one class of question from another.
pub trait TypeQuery: Clone {
    /// The place of the class in the canonical order.
    const RANK: u8;

    /// The type asked of, then what else the question names.
    fn parts(&self) -> Vec<ParamKey>;

    /// The type of the answer.
    fn answer_type(&self, ctx: &Context) -> TypeHandle;

    /// The same question, whose answer has the type `ty`. A class with one
    /// type keeps it.
    #[must_use]
    fn at_type(&self, _ty: TypeHandle) -> Self {
        self.clone()
    }

    /// The same question of `parts`, answered at the type `ty` where the class
    /// is given it.
    ///
    /// # Errors
    ///
    /// As the class's constructor.
    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError>;

    /// What tells the question from another of its rank.
    fn terms(&self) -> Vec<Term>;

    /// Print the question as source spells it.
    ///
    /// # Errors
    ///
    /// As the formatter.
    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result;
}

/// Refuse the subject `type_value` of the question `query` when it is no type.
pub fn verify_type_value(ctx: &Context, query: &str, type_value: ParamKey) -> Result<()> {
    let ty = type_value.ty(ctx);
    if is_type(ctx, ty) {
        return Ok(());
    }
    input_err_noloc!(
        "`{query}` is asked of a value of type `{}`, not of a type",
        spelled(ctx, ty)
    )
}

/// `held`, which is `key`, over its replaced parts and the replaced type of its
/// answer.
pub fn replace<A: TypeQuery>(
    held: &A,
    ctx: &Context,
    key: ParamKey,
    walk: &mut dyn SubElementReplacer,
) -> std::result::Result<ParamKey, ParamError> {
    let (parts, ty) = (held.parts(), held.answer_type(ctx));
    let replaced = (parts.iter())
        .map(|part| walk.param(*part))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let declared = walk.declared(ty)?;
    if replaced == parts && declared == ty {
        Ok(key)
    } else {
        held.over(ctx, &replaced, declared)
    }
}

/// Whether no parameter, index, or hole occurs in `held`.
pub fn is_closed<A: TypeQuery>(held: &A, ctx: &Context) -> bool {
    (held.parts().into_iter()).all(|part| generator::is_closed(ctx, part))
}

/// The interfaces of a parameter expression for each class that is a
/// [`TypeQuery`].
macro_rules! type_queries {
    ($($class:ident),+ $(,)?) => { $( const _: () = {
        use $crate::kgen::param::type_query::interfaces::*;

        impl TypedAttrInterface for $class {
            fn get_type(&self, ctx: &Context) -> TypeHandle {
                self.answer_type(ctx)
            }
        }

        impl ParameterAttr for $class {
            fn key(&self, ctx: &Context) -> ParamKey {
                ParamKey::new(ctx, self.clone())
            }

            fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
                ParamKey::new(ctx, self.at_type(ty))
            }

            fn operands(&self, _: &Context) -> Vec<ParamKey> {
                self.parts()
            }

            fn is_closed(&self, ctx: &Context) -> bool {
                is_closed(self, ctx)
            }

            fn replace_sub_elements(
                &self,
                ctx: &Context,
                key: ParamKey,
                walk: &mut dyn SubElementReplacer,
            ) -> std::result::Result<ParamKey, ParamError> {
                replace(self, ctx, key, walk)
            }

            fn rank(&self, _: &Context) -> u8 {
                Self::RANK
            }

            fn terms(&self, _: &Context) -> Vec<Term> {
                TypeQuery::terms(self)
            }

            fn print_display_value(
                &self,
                f: &mut fmt::Formatter<'_>,
                printer: PrinterContext<'_>,
                _: ParamKey,
                _: u8,
            ) -> fmt::Result {
                self.print(f, printer)
            }
        }
    }; )*

        $crate::registration::register_attr_interfaces! {
            ::pliron::builtin::attr_interfaces::TypedAttrInterface => [$($class),+],
            $crate::kgen::attr_interfaces::ParameterAttr => [$($class),+],
        }
    };
}
pub(crate) use type_queries;

/// What the implementations `type_queries!` writes name.
pub(crate) mod interfaces {
    pub use std::fmt;

    pub use pliron::builtin::attr_interfaces::TypedAttrInterface;
    pub use pliron::context::Context;
    pub use pliron::r#type::TypeHandle;

    pub use super::super::ParamKey;
    pub use super::super::error::ParamError;
    pub use super::super::order::Term;
    pub use super::{TypeQuery, is_closed, replace};
    pub use crate::display::PrinterContext;
    pub use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
}
