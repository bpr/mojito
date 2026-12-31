//! Template strings: a `t"…"` literal written as the call of the bundled
//! entry point `__make_tstring` over its interleaved segments and
//! interpolations, as upstream's `TStringExprNode` lowers one in a single
//! pass.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;

impl Checker<'_> {
    /// Type a template string as the construction it stands for: the call
    /// `__make_tstring(String("seg"), value, …)`, named by module path and
    /// checked as any call is. A literal segment is a `String`; an
    /// interpolation is its value, except that a place whose type is not
    /// `ImplicitlyCopyable` is captured as `String(place)`, formatted at
    /// creation, so the pack the call consumes leaves the place usable.
    pub(super) fn infer_template_string(
        &self,
        expression: &Expr,
        parts: &[TStringPart],
    ) -> Result<AstType, TypeError> {
        let entry = LangItem::MakeTString.linked();
        if !self.binds(entry) {
            return Err(TypeError::Unsupported(format!(
                "a t-string needs the bundled '{}' module",
                LangItem::MakeTString.module()
            )));
        }
        let mut ordinal = 0;
        let mut spelled = |kind, span| {
            ordinal += 1;
            initializer_list::spelled_node(expression, ordinal, kind, span)
        };
        // The linked `String`, so each segment is the construction a user's
        // `String(…)` is.
        let string = LangItem::String.linked();
        let mut args = Vec::with_capacity(parts.len());
        for part in parts {
            match part {
                TStringPart::Literal(text) => {
                    let text = spelled(ExprKind::Str(text.clone()), expression.span);
                    args.push(spelled(string_call(string, text), expression.span));
                }
                TStringPart::Expr(value) => {
                    let ty = self.infer(value)?;
                    // Each interpolation is an element of `TString`'s
                    // `Writable` pack, as upstream's initializer binds it.
                    let writable = LangItem::Writable.linked();
                    if !self.conforms_to(ty, writable) {
                        return Err(TypeError::TraitNotSatisfied {
                            param: "Ts".to_string(),
                            ty: ty.display(self.printer()).to_string(),
                            trait_name: writable.to_string(),
                            reason: self.trait_failure_reason(ty, writable),
                        });
                    }
                    let value = value.as_ref().clone();
                    if (is_place_expr(&value) || self.reads_through_reference(&value))
                        && !self.is_implicitly_copyable(ty)
                    {
                        let span = value.span;
                        args.push(spelled(string_call(string, value), span));
                    } else {
                        args.push(value);
                    }
                }
            }
        }
        let construction = initializer_list::spelled_node(
            expression,
            0,
            ExprKind::Call {
                name: entry.to_string(),
                param_args: Vec::new(),
                args,
                kwargs: Vec::new(),
            },
            expression.span,
        );
        let ty = self.infer(&construction)?;
        self.record_spelled_construction(expression, construction, ty)?;
        Ok(ty)
    }
}

/// The conversion `String(value)`, calling `string` by its linked name.
fn string_call(string: &str, value: Expr) -> ExprKind {
    ExprKind::Call {
        name: string.to_string(),
        param_args: Vec::new(),
        args: vec![value],
        kwargs: Vec::new(),
    }
}
