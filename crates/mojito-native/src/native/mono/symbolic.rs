//! The names and the values of an instance the rest of the specializer asks
//! about: its template's, and whether it binds one unevaluated.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::param::generator::is_closed_application;

/// The name of the template an instance's symbol `name` extends.
pub(super) fn nominal_template(name: &str) -> &str {
    name.split("$mono").next().unwrap_or(name)
}

/// Whether `binding` is an application [`closed_argument`] keys an instance
/// by.
pub(super) fn is_closed_residual(ctx: &Context, binding: ParamKey) -> bool {
    ParamAttr(binding).value(ctx).is_none() && is_closed_application(ctx, binding)
}
