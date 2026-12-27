//! What an instance leaves open: whether a parameter still applies a
//! function, and the applications the elaborator is to run in one.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::param::generator::is_closed_application;
use mojito_types::param_expr::ParamError;
use mojito_types::symbol_ref::SymbolRef;

/// The name of the template an instance's symbol `name` extends.
pub(super) fn nominal_template(name: &str) -> &str {
    name.split("$mono").next().unwrap_or(name)
}

/// Whether `binding` is an application [`closed_argument`] keys an instance
/// by.
pub(super) fn is_closed_residual(ctx: &Context, binding: ParamKey) -> bool {
    ParamAttr(binding).value(ctx).is_none() && is_closed_application(ctx, binding)
}

/// The applications a value argument of a struct type embedded in `expr`
/// holds, at any depth: each keys its instance unevaluated
/// ([`closed_argument`]), so nothing demands it for the type. A `SIMD`'s
/// slots are its layout, not such a key.
pub(super) fn keyed_applications(expr: &ParamExpr) -> Vec<(SymbolRef, Vec<ParamExpr>)> {
    let found = RefCell::new(Vec::new());
    let collect = |ty: &Ty| {
        if let Some((_, args)) = ty.kind().as_non_simd_struct() {
            for arg in args {
                if let Some(value) = arg.as_residual() {
                    value.visit(&mut |node| {
                        if let ParamKind::Apply { function, args } = node.kind() {
                            found.borrow_mut().push((function.clone(), args.clone()));
                        }
                    });
                }
            }
        }
        false
    };
    expr.visit(&mut |node| {
        for ty in node.embedded_types() {
            mojito_types::types::mentions(ty, &collect);
        }
    });
    found.into_inner()
}

/// The expression of the compile-time member `name` of `subject` at the
/// instance, closed over the member's bindings ([`evaluator::member_body`]),
/// when it applies a function `runs` names (`P(2)` of `comptime V = P(2)`,
/// `P(i + 1)` of `comptime get[i: Int] = P(i + 1)` read as `T.get[3]`): the
/// elaborator runs that application, where a folded member is the evaluator's
/// answer. Any other read, one the bindings leave symbolic or one
/// `member_body` rejects, is kept for that answer.
pub(super) fn type_member_application(
    ctx: &Context,
    subject: &ParamExpr,
    name: &str,
    args: &[ParamExpr],
    bindings: &Bindings,
    runs: &dyn Fn(&str) -> bool,
) -> Result<Option<ParamExpr>, ParamError> {
    let imported =
        |expr| imported_param(ctx, expr).map_err(|error| ParamError::Unsupported(error.construct));
    let subject = imported(subject)?;
    let args = args.iter().map(imported).collect::<Result<Vec<_>, _>>()?;
    let Ok(Some((body, member_bindings))) =
        evaluator::member_body(ctx, subject, name, &args, bindings)
    else {
        return Ok(None);
    };
    let Some(body) = member_bindings.exported_value(ctx, body) else {
        return Ok(None);
    };
    let mut applies = false;
    body.visit(&mut |node| {
        applies |= matches!(node.kind(), ParamKind::Apply { function, .. } if runs(function));
    });
    if !applies {
        return Ok(None);
    }
    ParamContext::detached()
        .replace(&body, &ct_bindings(ctx, &member_bindings))
        .map(Some)
}
