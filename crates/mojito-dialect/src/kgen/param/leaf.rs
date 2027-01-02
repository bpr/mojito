//! A constant that is one attribute with no part to replace, of an attribute
//! class of its own.
//!
//! Upstream's `#kgen.none`, `#kgen.dtype.constant`, `#kgen.target`,
//! `#kgen.deferred`, `#pop.int_literal`, and `#pop.float_literal` differ in
//! what they hold, their type, and their spelling. [`LeafConstant`] is what
//! differs, and `leaf_constants!` gives each class the interfaces from it.

use std::fmt;

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::ParamKey;
use super::order::Term;

/// What tells one class of such constants from another.
pub trait LeafConstant: Clone {
    /// The type of the constant.
    fn constant_type(&self, ctx: &Context) -> TypeHandle;

    /// The constant `key`, which `self` is, at the type `ty`. A class with one
    /// type keeps it.
    fn at_type(&self, _: &Context, key: ParamKey, _: TypeHandle) -> ParamKey {
        key
    }

    /// What tells the constant from another of its class.
    fn term(&self, ctx: &Context) -> Term;

    /// Print the constant as source spells it.
    ///
    /// # Errors
    ///
    /// As the formatter.
    fn spell(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result;
}

/// Give each class of [`LeafConstant`] listed the interfaces of a parameter
/// expression.
macro_rules! leaf_constants {
    ($($class:ident),+ $(,)?) => { $(
        const _: () = {
            use pliron::builtin::attr_interfaces::TypedAttrInterface;
            use pliron::context::Context;
            use pliron::r#type::TypeHandle;
            use $crate::display::PrinterContext;
            use $crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
            use $crate::kgen::param::ParamKey;
            use $crate::kgen::param::error::ParamError;
            use $crate::kgen::param::leaf::LeafConstant;
            use $crate::kgen::param::order::Term;

            impl TypedAttrInterface for $class {
                fn get_type(&self, ctx: &Context) -> TypeHandle {
                    self.constant_type(ctx)
                }
            }

            impl ParameterAttr for $class {
                fn key(&self, ctx: &Context) -> ParamKey {
                    ParamKey::new(ctx, self.clone())
                }

                fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
                    self.at_type(ctx, self.key(ctx), ty)
                }

                fn is_constant(&self, _: &Context) -> bool {
                    true
                }

                fn is_closed(&self, _: &Context) -> bool {
                    true
                }

                fn replace_sub_elements(
                    &self,
                    _: &Context,
                    key: ParamKey,
                    _: &mut dyn SubElementReplacer,
                ) -> std::result::Result<ParamKey, ParamError> {
                    Ok(key)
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
                    _: PrinterContext<'_>,
                    _: ParamKey,
                    _: u8,
                ) -> std::fmt::Result {
                    self.spell(f)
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
pub(crate) use leaf_constants;
