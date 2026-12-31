//! The message a failed compile-time assertion reports.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::constant::Constant;
use mojito_dialect::kgen::param::string::fold_data_to_str;
use mojito_dialect::kgen::param::value::{nested, spelled_value};

impl Specializer<'_> {
    /// The text of a failed assertion's `message` at the instance, as upstream
    /// evaluates the `kgen.param.assert` message once its condition fails: a
    /// closed one's, or the compile-time `String` or `StaticString` its
    /// applications compute.
    pub(super) fn assertion_message(
        &mut self,
        ctx: &Context,
        template: &str,
        message: &Constant,
        bindings: &Bindings,
    ) -> Result<String, MonoError> {
        let value = match message.as_expression(ctx) {
            Some(expression) => self.attempted(ctx, template, bindings, |this| {
                this.reached_value(ctx, expression, bindings)
            })??,
            None => match message.closed(ctx) {
                Some(value) => value.clone(),
                None => return Ok(String::new()),
            },
        };
        message_text(ctx, &value).ok_or_else(|| {
            self.error(
                Some(template),
                format!(
                    "a `comptime assert` message closes to `{}`, not a string",
                    spelled_value(ctx, &value)
                ),
            )
        })
    }
}

/// The text a compile-time string value holds: a `String`'s, a
/// `!kgen.string`'s, or, as upstream's `data_to_str` reads the message's
/// `StringSpan`, the bytes a view addresses.
fn message_text(ctx: &Context, value: &PayloadValue) -> Option<String> {
    match value {
        PayloadValue::Str(text) | PayloadValue::KgenString(text) => Some(text.clone()),
        view => {
            let [view, rest] =
                [view.clone(), PayloadValue::List(Vec::new())].map(|value| nested(ctx, value).ok());
            fold_data_to_str(ctx, view?, rest?).ok()
        }
    }
}
