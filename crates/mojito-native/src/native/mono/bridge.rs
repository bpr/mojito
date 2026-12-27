//! The evaluator over what the declarations hold.
//!
//! A checked declaration still holds a [`Ty`], a [`TyArg`], a [`CtValue`], and
//! a [`ParamExpr`] (R3729). Each function here imports one, or imports it, asks
//! [`super::closing`] or [`super::evaluator`], and exports the answer. A
//! caller that holds the dialects' own form asks those directly.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::param::import_param;
use mojito_dialect::kgen::param::value::import_value;
use mojito_dialect::kgen::utils::is_elaborated_parametric;
use mojito_dialect::types::import_ty_args;
use mojito_types::ct::{CtValue, FuncSymbolRef};
use mojito_types::param_expr::ParamExpr;

impl Bindings {
    /// Bind the value binder `binder` to the elaborated value `value`
    /// ([`value_binding`]). An elaborated-symbolic value binds nothing, so
    /// a read of the binder fails as unresolved.
    pub(super) fn bind_constant(&mut self, ctx: &Context, binder: ParamRef, value: &CtValue) {
        if let Some(binding) = value_binding(ctx, value) {
            self.values.insert(binder, binding);
        }
    }
}

/// The attribute a value binder takes of the elaborated value `value`: its
/// constant, a function symbol over a closed application unevaluated
/// included ([`elaborated_constant`]). `None` for a value still symbolic
/// after elaboration.
pub(super) fn value_binding(ctx: &Context, value: &CtValue) -> Option<ParamKey> {
    elaborated_constant(ctx, import_value(ctx, value).ok()?)
}

/// The function symbol `symbol` at the instance: a specialization over a
/// binder (`twice[k]`) closes under it. `None` for one it leaves open.
pub(super) fn function_binding(
    ctx: &Context,
    symbol: &FuncSymbolRef,
    bindings: &Bindings,
) -> Result<Option<ParamKey>, MonoError> {
    let arguments = imported_args(ctx, &symbol.arguments)?
        .iter()
        .map(|argument| close_argument(ctx, argument, bindings))
        .collect::<Result<_, _>>()?;
    let symbol = symbol.symbol.to_string();
    let named = PayloadValue::FuncSymbol { symbol, arguments };
    Ok(elaborated_constant(ctx, named))
}

/// The parameter `expr` as the dialects hold it.
pub(super) fn imported_param(ctx: &Context, expr: &ParamExpr) -> Result<ParamKey, MonoError> {
    import_param(ctx, expr)
        .map(|attr| attr.0)
        .map_err(|error| unimported(ctx, expr, &error))
}

/// The type `ty` at the instance ([`close_type`]).
pub(super) fn substitute_ty(ctx: &Context, ty: &Ty, bindings: &Bindings) -> Result<Ty, MonoError> {
    exported_type(
        ctx,
        close_type(ctx, imported(ctx, ty)?, bindings)?,
        bindings,
    )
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

/// Whether the elaborated type `ty` still names a parameter
/// ([`is_elaborated_parametric`]). One the dialects do not hold does.
pub(super) fn is_symbolic(ctx: &Context, ty: &Ty) -> bool {
    imported(ctx, ty).is_ok_and(|ty| is_elaborated_parametric(ctx, ty))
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

/// The parameter argument `argument` at the instance ([`close_argument`]).
fn substitute_arg(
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

/// The arguments `arguments` as the dialects hold them.
fn imported_args(ctx: &Context, arguments: &[TyArg]) -> Result<Vec<PayloadTyArg>, MonoError> {
    import_ty_args(ctx, arguments).map_err(|error| unread(ctx, &error))
}

/// The failure of `named`, which no declaration holds.
fn unexported(named: impl std::fmt::Display) -> MonoError {
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: format!("`{named}` has no declared form"),
    }
}
