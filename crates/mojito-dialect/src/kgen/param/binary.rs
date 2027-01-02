//! An operation over two operands that is an attribute class of its own.
//!
//! Upstream's `POP_ExprAttr` classes over a `$lhs` and a `$rhs`
//! (`#pop.simd_sub`, `#pop.int_literal_bin`) differ in their fold, their types,
//! and their spelling. [`BinaryOperation`] is what differs, and
//! `binary_operations!` gives each class the interfaces from it.

use std::fmt;

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::ParamKey;
use super::error::ParamError;
use crate::display::PrinterContext;
use crate::kgen::attr_interfaces::SubElementReplacer;

/// What tells one class of operation over two operands from another. The
/// operands decide the type of each.
pub trait BinaryOperation: Clone {
    /// The operation's place among the operations in the canonical order.
    fn place(&self) -> u8;

    /// The operation's name in a diagnostic.
    fn name(&self) -> &'static str;

    /// The left and the right operand.
    fn sides(&self) -> [ParamKey; 2];

    /// The type of the value.
    fn result_type(&self, ctx: &Context) -> TypeHandle;

    /// Whether evaluation can fail on well-typed operands.
    fn is_partial(&self) -> bool {
        false
    }

    /// The class's folding `get` over `lhs` and `rhs`.
    ///
    /// # Errors
    ///
    /// As the constructor.
    fn fold(
        &self,
        ctx: &Context,
        lhs: ParamKey,
        rhs: ParamKey,
    ) -> std::result::Result<ParamKey, ParamError>;

    /// Print the operation as source spells it, where an operator of precedence
    /// `parent` holds it.
    ///
    /// # Errors
    ///
    /// As the formatter.
    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result;
}

/// `held`, which is `key`, over its replaced operands.
pub fn replace<A: BinaryOperation>(
    held: &A,
    ctx: &Context,
    key: ParamKey,
    walk: &mut dyn SubElementReplacer,
) -> std::result::Result<ParamKey, ParamError> {
    let [lhs, rhs] = held.sides();
    let replaced = [walk.param(lhs)?, walk.param(rhs)?];
    if replaced == [lhs, rhs] {
        Ok(key)
    } else {
        held.fold(ctx, replaced[0], replaced[1])
    }
}

/// `held` over the two operands of `operands`.
pub fn fold<A: BinaryOperation>(
    held: &A,
    ctx: &Context,
    operands: &[ParamKey],
) -> std::result::Result<ParamKey, ParamError> {
    match operands {
        [lhs, rhs] => held.fold(ctx, *lhs, *rhs),
        _ => Err(ParamError::Arity {
            operation: held.name().to_string(),
            found: operands.len(),
        }),
    }
}

/// The interfaces of a parameter expression for each class that is a
/// [`BinaryOperation`].
macro_rules! binary_operations {
    ($($class:ident),+ $(,)?) => { $( const _: () = {
        use $crate::kgen::param::binary::interfaces::*;

        impl TypedAttrInterface for $class {
            fn get_type(&self, ctx: &Context) -> TypeHandle {
                self.result_type(ctx)
            }
        }

        impl ParameterAttr for $class {
            fn key(&self, ctx: &Context) -> ParamKey {
                ParamKey::new(ctx, self.clone())
            }

            /// The type is the operands' own.
            fn retyped(&self, ctx: &Context, _: TypeHandle) -> ParamKey {
                self.key(ctx)
            }

            fn operands(&self, _: &Context) -> Vec<ParamKey> {
                self.sides().to_vec()
            }

            fn is_closed(&self, ctx: &Context) -> bool {
                self.sides().into_iter().all(|side| is_closed(ctx, side))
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
                OPERATION_RANK
            }

            fn terms(&self, _: &Context) -> Vec<Term> {
                operation(BinaryOperation::place(self), &self.sides())
            }

            fn print_display_value(
                &self,
                f: &mut fmt::Formatter<'_>,
                printer: PrinterContext<'_>,
                _: ParamKey,
                parent: u8,
            ) -> fmt::Result {
                self.print(f, printer, parent)
            }
        }

        impl OperationAttr for $class {
            fn place(&self) -> u8 {
                BinaryOperation::place(self)
            }

            fn is_typed_apart(&self) -> bool {
                false
            }

            fn is_partial(&self) -> bool {
                BinaryOperation::is_partial(self)
            }

            fn fold_over(
                &self,
                ctx: &Context,
                operands: &[ParamKey],
                _: TypeHandle,
            ) -> std::result::Result<ParamKey, ParamError> {
                fold(self, ctx, operands)
            }
        }
    }; )*

        $crate::registration::register_attr_interfaces! {
            ::pliron::builtin::attr_interfaces::TypedAttrInterface => [$($class),+],
            $crate::kgen::attr_interfaces::ParameterAttr => [$($class),+],
            $crate::kgen::attr_interfaces::OperationAttr => [$($class),+],
        }
    };
}
pub(crate) use binary_operations;

/// What the implementations `binary_operations!` writes name.
pub(crate) mod interfaces {
    pub use std::fmt;

    pub use pliron::builtin::attr_interfaces::TypedAttrInterface;
    pub use pliron::context::Context;
    pub use pliron::r#type::TypeHandle;

    pub use super::super::ParamKey;
    pub use super::super::error::ParamError;
    pub use super::super::generator::is_closed;
    pub use super::super::order::{OPERATION_RANK, Term, operation};
    pub use super::{BinaryOperation, fold, replace};
    pub use crate::display::PrinterContext;
    pub use crate::kgen::attr_interfaces::{OperationAttr, ParameterAttr, SubElementReplacer};
}
