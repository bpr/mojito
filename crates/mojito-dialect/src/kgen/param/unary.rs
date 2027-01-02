//! An operation over one operand that is an attribute class of its own.
//!
//! Upstream's `KGEN_ExprAttr` and `POP_ExprAttr` classes over one `$arg`
//! (`#pop.cast`, `#kgen.cast_to_builtin`) differ in their fold, their types,
//! and their spelling. [`UnaryOperation`] is what differs, and
//! `unary_operations!` gives each class the interfaces from it.

use std::fmt;

use pliron::context::Context;
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use super::domain::spelled;
use super::error::ParamError;
use super::param_op::OperationPlace;
use super::{ParamKey, generator};
use crate::display::PrinterContext;
use crate::kgen::attr_interfaces::SubElementReplacer;
use crate::kgen::utils::is_parametric;

/// What tells one class of operation over one operand from another.
pub trait UnaryOperation: Clone {
    /// Whether the class is given its type, the operand not deciding it.
    const IS_TYPED_APART: bool;

    fn place(&self) -> OperationPlace;

    fn operand(&self) -> ParamKey;

    /// The type of the value.
    fn result_type(&self, ctx: &Context) -> TypeHandle;

    /// The same operation, unfolded, whose value has the type `ty`. A class
    /// with one type keeps it.
    #[must_use]
    fn at_type(&self, ty: TypeHandle) -> Self;

    /// The class's folding `get` over `operand`, at the type `ty` where the
    /// operand does not decide it.
    ///
    /// # Errors
    ///
    /// As the constructor.
    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        ty: TypeHandle,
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

/// Refuse the operand `operand` of `operation`, whose type is not `expected`
/// unless `holds`.
pub fn verify_operand(
    ctx: &Context,
    operation: &str,
    operand: ParamKey,
    expected: &str,
    holds: bool,
) -> Result<()> {
    if holds {
        return Ok(());
    }
    input_err_noloc!(
        "the operand of `{operation}` has type `{}`, not {expected}",
        spelled(ctx, operand.ty(ctx))
    )
}

/// Refuse the type `ty` of `operation`, which is not `expected` unless `holds`.
pub fn verify_result(
    ctx: &Context,
    operation: &str,
    ty: TypeHandle,
    expected: &str,
    holds: bool,
) -> Result<()> {
    if holds {
        return Ok(());
    }
    input_err_noloc!(
        "`{operation}` has type `{}`, not {expected}",
        spelled(ctx, ty)
    )
}

/// Whether no parameter, index, or hole occurs in `held`, or in the type it is
/// given.
pub fn is_closed<A: UnaryOperation>(held: &A, ctx: &Context) -> bool {
    generator::is_closed(ctx, held.operand())
        && !(A::IS_TYPED_APART && is_parametric(ctx, held.result_type(ctx)))
}

/// `held`, which is `key`, over its replaced operand and the replaced type it
/// is given.
pub fn replace<A: UnaryOperation>(
    held: &A,
    ctx: &Context,
    key: ParamKey,
    walk: &mut dyn SubElementReplacer,
) -> std::result::Result<ParamKey, ParamError> {
    let given = held.result_type(ctx);
    let ty = if A::IS_TYPED_APART {
        walk.declared(given)?
    } else {
        given
    };
    let operand = walk.param(held.operand())?;
    if (operand, ty) == (held.operand(), given) {
        Ok(key)
    } else {
        held.fold(ctx, operand, ty)
    }
}

/// `held` over the one operand of `operands`.
pub fn fold<A: UnaryOperation>(
    held: &A,
    ctx: &Context,
    operands: &[ParamKey],
    ty: TypeHandle,
) -> std::result::Result<ParamKey, ParamError> {
    match operands {
        [operand] => held.fold(ctx, *operand, ty),
        _ => Err(ParamError::Arity {
            operation: format!("{:?}", held.place()),
            found: operands.len(),
        }),
    }
}

/// The interfaces of a parameter expression for each class that is a
/// [`UnaryOperation`].
macro_rules! unary_operations {
    ($($class:ident),+ $(,)?) => { $( const _: () = {
        use $crate::kgen::param::unary::interfaces::*;

        impl TypedAttrInterface for $class {
            fn get_type(&self, ctx: &Context) -> TypeHandle {
                self.result_type(ctx)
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
                vec![self.operand()]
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
                OPERATION_RANK
            }

            fn terms(&self, _: &Context) -> Vec<Term> {
                operation(UnaryOperation::place(self) as u8, &[self.operand()])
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
                UnaryOperation::place(self) as u8
            }

            fn is_typed_apart(&self) -> bool {
                Self::IS_TYPED_APART
            }

            fn fold_over(
                &self,
                ctx: &Context,
                operands: &[ParamKey],
                ty: TypeHandle,
            ) -> std::result::Result<ParamKey, ParamError> {
                fold(self, ctx, operands, ty)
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
pub(crate) use unary_operations;

/// What the implementations `unary_operations!` writes name.
pub(crate) mod interfaces {
    pub use std::fmt;

    pub use pliron::builtin::attr_interfaces::TypedAttrInterface;
    pub use pliron::context::Context;
    pub use pliron::r#type::TypeHandle;

    pub use super::super::ParamKey;
    pub use super::super::error::ParamError;
    pub use super::super::order::{OPERATION_RANK, Term, operation};
    pub use super::{UnaryOperation, fold, is_closed, replace};
    pub use crate::display::PrinterContext;
    pub use crate::kgen::attr_interfaces::{OperationAttr, ParameterAttr, SubElementReplacer};
}
