//! The interfaces of a parameter expression's attribute, upstream's
//! `KGENAttrInterfaces.td`.
//!
//! Upstream derives one attribute class per kind of expression
//! (`KGEN_ExprAttr`), and what reads an expression of any kind goes through
//! these interfaces. MLIR also gives each class the walk and the replacement
//! of its sub-elements, which Pliron does not, so [`ParameterAttr`] has them
//! too.

use std::fmt;

use pliron::attribute::Attribute;
use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::context::Context;
use pliron::derive::attr_interface;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::kgen::types::GeneratorType;
use crate::types::PayloadTyArg;

use super::param::ParamKey;
use super::param::error::ParamError;
use super::param::order::Term;
use super::parameter_evaluation_context::{Evaluation, ParameterEvaluationContext};
use super::parameter_replacer::Replaced;
use crate::display::PrinterContext;

/// An attribute that is a parameter expression, upstream's
/// `ParameterAttrInterface`.
///
/// Each method that rebuilds or prints the attribute is given its own `key`,
/// since a Pliron attribute does not know the handle it is uniqued under.
#[attr_interface]
pub trait ParameterAttr: TypedAttrInterface {
    /// The handle of this attribute in `ctx`.
    fn key(&self, ctx: &Context) -> ParamKey;

    /// The same expression typed `ty`.
    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey;

    /// The parameters directly below this one, in order. The parameters
    /// within its types are none.
    fn operands(&self, _ctx: &Context) -> Vec<ParamKey> {
        Vec::new()
    }

    /// Whether it is a constant, a value with no expression left to evaluate,
    /// upstream's `isConstant`.
    fn is_constant(&self, _: &Context) -> bool {
        false
    }

    /// Whether no parameter, index, or hole occurs in it.
    fn is_closed(&self, ctx: &Context) -> bool;

    /// The attribute over its replaced parts, MLIR's `replaceSubElements`. An
    /// unchanged one is `key`, and a changed one goes through its class's
    /// folding constructor.
    ///
    /// # Errors
    ///
    /// A fold or a replacement that has no value.
    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError>;

    /// The place of the attribute's class in the canonical order, which
    /// upstream's `ParameterAttr::compare` takes from the class's name.
    fn rank(&self, ctx: &Context) -> u8;

    /// What tells the attribute from another of its class and its type,
    /// upstream's `isLessThan`.
    fn terms(&self, ctx: &Context) -> Vec<Term>;

    /// Print the attribute as source spells it where an operator of
    /// precedence `parent` holds it, upstream's `printDisplayValue`.
    ///
    /// # Errors
    ///
    /// As the formatter.
    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        key: ParamKey,
        parent: u8,
    ) -> fmt::Result;

    fn verify(_attr: &dyn Attribute, _ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// An attribute whose fold may need the program's declarations, upstream's
/// `ContextuallyEvaluatedAttrInterface`.
#[attr_interface]
pub trait ContextuallyEvaluatedAttrInterface: ParameterAttr {
    /// The attribute's value from `context`; `Ok(None)` for one that stays as
    /// it is, upstream's `failure()`.
    ///
    /// # Errors
    ///
    /// As [`ParameterEvaluationContext`].
    fn evaluate_with_context(
        &self,
        ctx: &Context,
        context: &dyn ParameterEvaluationContext,
    ) -> Replaced<ParamKey>;

    fn verify(_attr: &dyn Attribute, _ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// An attribute that is the value an operation gives over its operands, an
/// operator or a class with one of its own (`#pop.cast`, `#kgen.simd_splat`),
/// so it can be built again over others.
///
/// MLIR rebuilds any attribute over other sub-elements
/// (`replaceImmediateSubElements`). An expression that is no such value (a
/// reference, a query, a list) is not read this way.
#[attr_interface]
pub trait OperationAttr: ParameterAttr {
    /// The operation's place among the operations in the canonical order, which
    /// also tells it from every other one: a [`ParamOp`]'s discriminant or an
    /// [`OperationPlace`].
    ///
    /// [`ParamOp`]: super::param::param_op::ParamOp
    /// [`OperationPlace`]: super::param::param_op::OperationPlace
    fn place(&self) -> u8;

    /// Whether the operation is given its result's type, the operands not
    /// deciding it.
    fn is_typed_apart(&self) -> bool;

    /// Whether evaluation can fail on well-typed operands.
    fn is_partial(&self) -> bool {
        false
    }

    /// The same operation over `operands`, folded, of the type `ty` where they
    /// do not decide it.
    ///
    /// # Errors
    ///
    /// Operands it does not take, and a fold that has no value.
    fn fold_over(
        &self,
        ctx: &Context,
        operands: &[ParamKey],
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError>;

    fn verify(_attr: &dyn Attribute, _ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// The replacement under way, as [`ParameterAttr::replace_sub_elements`]
/// replaces an attribute's parts: a
/// [`Replacing`](super::parameter_replacer::Replacing) of any replacer.
pub trait SubElementReplacer {
    /// The parameter `key` with its parts replaced.
    ///
    /// # Errors
    ///
    /// As the replacer.
    fn param(&mut self, key: ParamKey) -> std::result::Result<ParamKey, ParamError>;

    /// The parameter `key` of a scope the attribute opens, with its parts
    /// replaced.
    ///
    /// # Errors
    ///
    /// As the replacer.
    fn scoped_param(&mut self, key: ParamKey) -> std::result::Result<ParamKey, ParamError>;

    /// The type `ty` with its parts replaced.
    ///
    /// # Errors
    ///
    /// As the replacer.
    fn ty(&mut self, ty: TypeHandle) -> std::result::Result<TypeHandle, ParamError>;

    /// `ty`, the type of a parameter, with its parts replaced.
    ///
    /// # Errors
    ///
    /// As the replacer.
    fn declared(&mut self, ty: TypeHandle) -> std::result::Result<TypeHandle, ParamError>;

    /// A reference to the function `symbol` at `arguments` with its parts
    /// replaced.
    ///
    /// # Errors
    ///
    /// As the replacer, and arguments that no longer make the reference.
    fn symbol(
        &mut self,
        symbol: &str,
        arguments: &[PayloadTyArg],
    ) -> std::result::Result<(String, Vec<PayloadTyArg>), ParamError>;

    /// The parameters `list` declares and the parameter `body` in their scope,
    /// each with its parts replaced.
    ///
    /// # Errors
    ///
    /// As the replacer.
    fn generator(
        &mut self,
        list: &GeneratorType,
        body: ParamKey,
    ) -> std::result::Result<(GeneratorType, ParamKey), ParamError>;

    /// The context a fold that binds a scope's parameters evaluates in.
    fn evaluation_context(&self) -> Evaluation<'_>;
}

/// `key`, a constant or a reference the replacement leaves in place, with its
/// type replaced: one typed by the binders it was declared under is typed at
/// their values.
///
/// # Errors
///
/// As the replacer.
pub fn replace_type(
    ctx: &Context,
    key: ParamKey,
    walk: &mut dyn SubElementReplacer,
) -> std::result::Result<ParamKey, ParamError> {
    let ty = key.ty(ctx);
    let replaced = walk.declared(ty)?;
    Ok(if replaced == ty {
        key
    } else {
        key.retyped(ctx, replaced)
    })
}
