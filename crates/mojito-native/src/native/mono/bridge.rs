//! The evaluator over what the declarations and the instance keys hold.
//!
//! A checked declaration, an [`InstanceArg`], and a compile-time application
//! the elaborator demands still hold a [`Ty`], a [`TyArg`], and a
//! [`ParamExpr`] (R3559). Each function here imports one, asks
//! [`super::closing`] or [`super::evaluator`], and exports the answer. A
//! caller that holds the dialects' own form asks those directly.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::param::value::export_value;
use mojito_dialect::kgen::utils::is_elaborated_parametric;

/// The type `ty` at the instance ([`close_type`]).
pub(super) fn substitute_ty(ctx: &Context, ty: &Ty, bindings: &Bindings) -> Result<Ty, MonoError> {
    exported_type(
        ctx,
        close_type(ctx, imported(ctx, ty)?, bindings)?,
        bindings,
    )
}

/// The struct field's type `ty` at the instance ([`close_field`]).
pub(super) fn substitute_field(
    ctx: &Context,
    ty: &Ty,
    bindings: &Bindings,
) -> Result<Ty, MonoError> {
    exported_type(
        ctx,
        close_field(ctx, imported(ctx, ty)?, bindings)?,
        bindings,
    )
}

/// The parameter argument `argument` at the instance ([`close_argument`]).
pub(super) fn substitute_arg(
    ctx: &Context,
    argument: &TyArg,
    bindings: &Bindings,
) -> Result<TyArg, MonoError> {
    let imported = imported_args(ctx, std::slice::from_ref(argument))?;
    let closed = close_argument(ctx, &imported[0], bindings)?;
    let exported = export_ty_args(ctx, &bindings.exports, std::slice::from_ref(&closed));
    exported
        .ok()
        .and_then(|args| args.into_iter().next())
        .ok_or_else(|| unexported(source(ctx, &closed)))
}

/// A function reference with its applied arguments at the instance: a
/// specialization over a binder (`twice[k]`) closes under it.
pub(super) fn substitute_func_ref(
    ctx: &Context,
    function: &mojito_types::ct::FuncSymbolRef,
    bindings: &Bindings,
) -> Result<mojito_types::ct::FuncSymbolRef, MonoError> {
    Ok(mojito_types::ct::FuncSymbolRef {
        symbol: function.symbol.clone(),
        arguments: function
            .arguments
            .iter()
            .map(|argument| substitute_arg(ctx, argument, bindings))
            .collect::<Result<_, _>>()?,
    })
}

/// Each type of the function declaration `decl` at the instance.
pub(super) fn substitute_declaration(
    ctx: &Context,
    decl: &mut FunctionDeclaration,
    bindings: &Bindings,
) -> Result<(), MonoError> {
    // The receiver's `!lit.ref` is over `Self`, which its instance stays:
    // only its mutability and address space close.
    if let Some(reference) = &mut decl.receiver_ref {
        let held = mojito_types::origin::RefTy {
            referent: Ty::none(),
            ..reference.clone()
        };
        let closed = substitute_ty(ctx, &Ty::lit_ref(held), bindings)?;
        if let mojito_types::types::TyKind::Ref(closed) = closed.kind() {
            reference.mutability = closed.mutability.clone();
            reference.address_space = closed.address_space.clone();
        }
    }
    let types = decl
        .param_types
        .iter_mut()
        .chain(&mut decl.variadic)
        .chain(&mut decl.kw_variadic)
        .chain(std::iter::once(&mut decl.ret_ty))
        .chain(&mut decl.error_ty);
    for ty in types {
        *ty = substitute_ty(ctx, ty, bindings)?;
    }
    for default in decl.defaults.iter_mut().flatten() {
        if let CheckedConst::Construct {
            parameter,
            instantiated_args,
            ..
        } = default
        {
            if let Some(ty) = parameter {
                *ty = substitute_ty(ctx, ty, bindings)?;
            }
            for argument in instantiated_args {
                *argument = substitute_arg(ctx, argument, bindings)?;
            }
        }
    }
    Ok(())
}

/// The constant the parameter expression `expr` is at the instance
/// ([`evaluator::evaluate`]).
pub(super) fn eval_ct(
    ctx: &Context,
    expr: &ParamExpr,
    bindings: &Bindings,
) -> Result<CtValue, MonoError> {
    let value = evaluator::evaluate(ctx, imported_param(ctx, expr)?, bindings)?;
    exported_constant(ctx, &value, bindings)
}

/// [`eval_ct`] of a value the instance reaches
/// ([`evaluator::evaluate_reached`]).
pub(super) fn eval_reached_ct(
    ctx: &Context,
    expr: &ParamExpr,
    bindings: &Bindings,
) -> Result<CtValue, MonoError> {
    let value = evaluator::evaluate_reached(ctx, imported_param(ctx, expr)?, bindings)?;
    exported_constant(ctx, &value, bindings)
}

/// The argument the parameter expression `expr` keys an instance by
/// ([`evaluator::closed_argument`]).
pub(super) fn closed_expr(
    ctx: &Context,
    expr: &ParamExpr,
    bindings: &Bindings,
) -> Result<ParamExpr, MonoError> {
    let closed = evaluator::closed_argument(ctx, imported_param(ctx, expr)?, bindings)?;
    bindings
        .exported_value(ctx, closed)
        .ok_or_else(|| unexported(source(ctx, closed)))
}

/// The instance's solutions as parameter-expression bindings, each binder
/// by its identity: a value binder's constant, and a type binder's closed
/// type, which a type position inside an expression (a struct member's
/// `TypeList.of[Trait=AnyType, NoneType, Self.T].values`) reads. A value
/// binder binds as `ParamContext::constant` admits its attribute: a
/// constant still holding an application unevaluated is left out (R2152).
pub(super) fn ct_bindings(ctx: &Context, bindings: &Bindings) -> ParamBindings {
    let mut bound = ParamBindings::new();
    for (binder, value) in &bindings.values {
        if let Some(value) = bindings.exported_value(ctx, *value)
            && !value
                .as_constant()
                .is_some_and(mojito_types::types::ct_value_is_symbolic)
        {
            bound.bind(binder.id.clone(), value);
        }
    }
    for (binder, ty) in &bindings.types {
        if !is_elaborated_parametric(ctx, *ty)
            && let Some(ty) = bindings.exported(ctx, *ty)
        {
            bound.bind_type(binder.id.clone(), ty);
        }
    }
    bound
}

/// Whether the elaborated type `ty` still names a parameter
/// ([`is_elaborated_parametric`]). One the dialects do not hold does.
pub(super) fn is_symbolic(ctx: &Context, ty: &Ty) -> bool {
    imported(ctx, ty).is_ok_and(|ty| is_elaborated_parametric(ctx, ty))
}

/// `value`, a constant an evaluation gave, as a [`CtValue`].
pub(super) fn exported_constant(
    ctx: &Context,
    value: &PayloadValue,
    bindings: &Bindings,
) -> Result<CtValue, MonoError> {
    export_value(ctx, &bindings.exports, value).map_err(|error| MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: error.disp(ctx).to_string(),
    })
}

/// The closed type `ty` as a [`Ty`].
pub(super) fn exported_type(
    ctx: &Context,
    ty: TypeHandle,
    bindings: &Bindings,
) -> Result<Ty, MonoError> {
    bindings
        .exported(ctx, ty)
        .ok_or_else(|| unexported(source(ctx, ty)))
}

/// The failure of `named`, which no declaration holds.
fn unexported(named: impl std::fmt::Display) -> MonoError {
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: format!("`{named}` has no declared form"),
    }
}
