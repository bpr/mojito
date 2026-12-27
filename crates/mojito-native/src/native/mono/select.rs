//! The message a failed compile-time assertion reports.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl Specializer<'_> {
    /// The text of a failed assertion's message expression at the
    /// instance, as upstream evaluates the `kgen.param.assert` message
    /// once its condition fails: the compile-time `String` or
    /// `StaticString` the expression's applications compute.
    pub(super) fn assertion_message(
        &mut self,
        ctx: &Context,
        template: &str,
        expression: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<String, MonoError> {
        let applied = self.applied(ctx, template, expression, bindings)?;
        let value = symbolic::eval_reached_ct(ctx, &applied, bindings)?;
        message_text(&value).ok_or_else(|| {
            self.error(
                Some(template),
                format!("a `comptime assert` message closes to `{value}`, not a string"),
            )
        })
    }
}

/// The text a compile-time string value holds: a `String`'s, a
/// `!kgen.string`'s, or, as upstream's `data_to_str` reads the message's
/// `StringSpan`, the bytes a view addresses.
fn message_text(value: &CtValue) -> Option<String> {
    match value {
        CtValue::Str(text) | CtValue::KgenString(text) => Some(text.clone()),
        view => {
            match mojito_types::param_expr::fold::fold_data_to_str(view, &CtValue::List(Vec::new()))
            {
                Ok(CtValue::KgenString(text)) => Some(text),
                _ => None,
            }
        }
    }
}
