//! Postfix parsing: call/index/member bracket suffixes, slices,
//! comparisons, and call arguments.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl<I: Iterator<Item = Result<(Token, Span), LexError>>> Parser<I> {
    #[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
    pub(super) fn parse_bracket_suffix(
        &mut self,
        object: Expr,
        start: usize,
    ) -> Result<Expr, ParseError> {
        self.expect(&Token::LBracket, "Expected '['")?;
        if matches!(self.peek_token()?, Some(Token::RBracket)) {
            self.next_token()?;
            // Empty brackets are the pointer-dereference subscript `p[]`. The
            // marker is distinct from `ExprKind::None` so `p[None]` stays an
            // ordinary (rejected) index expression.
            return Ok(self.node(
                ExprKind::Index {
                    object: Box::new(object),
                    index: Box::new(Expr::new(ExprKind::EmptySubscript, self.last_span)),
                },
                start,
            ));
        }

        // Each operand is an expression, a slice literal among them
        // (upstream's `SliceLiteralNode`), positional or by keyword.
        let mut items = Vec::new();
        loop {
            let item_start = self.peek_start();
            if matches!(self.peek_token()?, Some(Token::Colon)) {
                items.push(mojito_ast::ast::ParamArg::Value(
                    self.parse_slice_literal(None, item_start)?,
                ));
            } else {
                let mut argument = self.parse_param_arg()?;
                if matches!(self.peek_token()?, Some(Token::Assign)) {
                    let name = param_argument_name(&argument)?;
                    self.next_token()?;
                    // `s[byte=a:b]` and `s[byte=:b]` are keyword slices.
                    let value_start = self.peek_start();
                    let value = if matches!(self.peek_token()?, Some(Token::Colon)) {
                        self.parse_slice_literal(None, value_start)?
                    } else {
                        let value = self.parse_expression(Precedence::Lowest)?;
                        if matches!(self.peek_token()?, Some(Token::Colon)) {
                            self.parse_slice_literal(Some(value), value_start)?
                        } else {
                            value
                        }
                    };
                    argument = mojito_ast::ast::ParamArg::Named {
                        name,
                        value: Box::new(mojito_ast::ast::ParamArg::Value(value)),
                    };
                } else if matches!(self.peek_token()?, Some(Token::Colon)) {
                    let mojito_ast::ast::ParamArg::Value(lower) = argument else {
                        return Err(ParseError::UnexpectedToken(
                            Token::Colon,
                            "a slice bound must be an expression".into(),
                        ));
                    };
                    argument = mojito_ast::ast::ParamArg::Value(
                        self.parse_slice_literal(Some(lower), item_start)?,
                    );
                }
                items.push(argument);
            }

            if !matches!(self.peek_token()?, Some(Token::Comma)) {
                break;
            }
            self.next_token()?;
            if matches!(self.peek_token()?, Some(Token::RBracket)) {
                break;
            }
        }
        self.expect(&Token::RBracket, "expected ']' in call argument list")?;

        if matches!(self.peek_token()?, Some(Token::LParen)) {
            if items.iter().any(spells_slice_literal) {
                return Err(ParseError::UnexpectedToken(
                    Token::LParen,
                    "slice expressions cannot be compile-time call parameters".into(),
                ));
            }
            self.next_token()?;
            let (args, kwargs) = self.parse_call_args()?;
            self.expect(&Token::RParen, "Expected ')' after arguments")?;
            let kind = match object.kind {
                ExprKind::Identifier(name) => ExprKind::Call {
                    name,
                    param_args: items,
                    args,
                    kwargs,
                },
                _ => ExprKind::Invoke {
                    callee: Box::new(object),
                    param_args: items,
                    args,
                    kwargs,
                },
            };
            return Ok(self.node(kind, start));
        }

        // Every other bracket is one subscript node, as upstream's
        // `SubscriptNode`: sema classifies it by its base (a parameter
        // application, a callable's binding, or `__getitem__`).
        let kind = mojito_ast::ast::subscript_application(object, items, self.last_span)
            .ok_or_else(|| {
                ParseError::UnexpectedToken(
                    Token::RBracket,
                    "a keyword argument takes one compile-time value".to_string(),
                )
            })?;
        Ok(self.node(kind, start))
    }

    /// Parse the rest of a slice literal whose lower bound, if written, is
    /// `lower`, from its first `:`; the literal starts at `start`.
    fn parse_slice_literal(
        &mut self,
        lower: Option<Expr>,
        start: usize,
    ) -> Result<Expr, ParseError> {
        let (upper, step) = self.parse_slice_components()?;
        Ok(self.node(
            ExprKind::SliceLiteral {
                lower: lower.map(Box::new),
                upper,
                step,
            },
            start,
        ))
    }

    /// Parse the tail after the first `:` of one slice item. Comma ends the item
    /// for a multi-dimensional subscript; a second colon with no step
    /// expression is accepted and, as upstream, means the same as none.
    pub(super) fn parse_slice_components(&mut self) -> Result<ParsedSliceTail, ParseError> {
        self.expect(&Token::Colon, "Expected ':' in a slice")?;
        let upper = if matches!(
            self.peek_token()?,
            Some(Token::Colon | Token::Comma | Token::RBracket)
        ) {
            None
        } else {
            Some(Box::new(self.parse_expression(Precedence::Lowest)?))
        };
        let step = if matches!(self.peek_token()?, Some(Token::Colon)) {
            self.next_token()?;
            if matches!(self.peek_token()?, Some(Token::Comma | Token::RBracket)) {
                None
            } else {
                Some(Box::new(self.parse_expression(Precedence::Lowest)?))
            }
        } else {
            None
        };
        Ok((upper, step))
    }

    /// Whether the next token begins a comparison operator (`== != < > <= >=`,
    /// `in`, `is`, or `not` — which in infix position can only start `not in`).
    pub(super) fn peek_is_comparison(&mut self) -> Result<bool, ParseError> {
        Ok(matches!(
            self.peek_token()?,
            Some(
                Token::EqEq
                    | Token::NotEq
                    | Token::Lt
                    | Token::Gt
                    | Token::Le
                    | Token::Ge
                    | Token::In
                    | Token::Is
                    | Token::Not
            )
        ))
    }

    /// Consume one comparison operator, resolving `not in` (two words).
    pub(super) fn parse_comparison_op(&mut self) -> Result<InfixOp, ParseError> {
        let op = match self.next_token()? {
            Token::EqEq => InfixOp::Eq,
            Token::NotEq => InfixOp::Ne,
            Token::Lt => InfixOp::Lt,
            Token::Gt => InfixOp::Gt,
            Token::Le => InfixOp::Le,
            Token::Ge => InfixOp::Ge,
            Token::In => InfixOp::In,
            // `is` / `is not` (two words): identity comparison dispatching to
            // `__is__` / `__isnot__` on the left operand.
            Token::Is => {
                if matches!(self.peek_token()?, Some(Token::Not)) {
                    self.next_token()?;
                    InfixOp::IsNot
                } else {
                    InfixOp::Is
                }
            }
            Token::Not => {
                self.expect(&Token::In, "Expected 'in' after 'not' in a membership test")?;
                InfixOp::NotIn
            }
            other => {
                return Err(ParseError::UnexpectedToken(
                    other,
                    "Expected a comparison operator".into(),
                ));
            }
        };
        Ok(op)
    }

    /// Precedence of whatever operator is next, or `Lowest` if the next token
    /// does not continue an expression (so the climbing loop stops).
    pub(super) fn peek_precedence(&mut self) -> Result<Precedence, ParseError> {
        let prec = match self.peek_token()? {
            Some(Token::ColonEq) => Precedence::Walrus,
            // `if` in infix position (after an operand) begins a ternary.
            Some(Token::If) => Precedence::Conditional,
            Some(Token::Or) => Precedence::Or,
            Some(Token::And) => Precedence::And,
            Some(Token::EqEq | Token::NotEq | Token::Lt | Token::Gt | Token::Le | Token::Ge) => {
                Precedence::Comparison
            }
            // Membership `in` / `not in` and identity `is` / `is not` share
            // comparison precedence. In infix position (after an operand)
            // `not` can only start `not in`.
            Some(Token::In | Token::Not | Token::Is) => Precedence::Comparison,
            Some(Token::Pipe) => Precedence::BitOr,
            Some(Token::Caret) => Precedence::BitXor,
            Some(Token::Amp) => Precedence::BitAnd,
            Some(Token::Shl | Token::Shr) => Precedence::Shift,
            Some(Token::Plus | Token::Minus) => Precedence::Sum,
            Some(Token::Star | Token::Slash | Token::DoubleSlash | Token::Percent | Token::At) => {
                Precedence::Product
            }
            Some(Token::DoubleStar) => Precedence::Power,
            // `[` begins an explicit compile-time parameter list on a call.
            Some(Token::LParen | Token::LBracket | Token::Dot) => Precedence::Call,
            _ => Precedence::Lowest,
        };
        Ok(prec)
    }

    /// Parses call arguments: positional expressions and keyword arguments. Both
    /// the older Python-like `name=value` spelling and Mojo's `name: value`
    /// spelling are accepted and represented as [`KwArg`]. A positional argument
    /// may not follow a keyword one.
    pub(super) fn parse_call_args(&mut self) -> Result<(Vec<Expr>, Vec<KwArg>), ParseError> {
        let mut args = Vec::new();
        let mut kwargs = Vec::new();
        if matches!(self.peek_token()?, Some(Token::RParen)) {
            return Ok((args, kwargs));
        }
        loop {
            if matches!(self.peek_token()?, Some(Token::DoubleStar)) {
                self.next_token()?;
                let value = self.parse_expression(Precedence::Lowest)?;
                if !matches!(&value.kind, ExprKind::Transfer(_)) {
                    return Err(ParseError::UnexpectedToken(
                        Token::DoubleStar,
                        "keyword forwarding requires a transferred StringDict (`**kwargs^`)".into(),
                    ));
                }
                kwargs.push(KwArg {
                    name: mojito_ast::ast::FORWARDED_KWARGS_NAME.to_string(),
                    value,
                });
                if matches!(self.peek_token()?, Some(Token::Comma)) {
                    self.next_token()?;
                    if !matches!(self.peek_token()?, Some(Token::RParen)) {
                        return Err(ParseError::UnexpectedToken(
                            Token::Comma,
                            "`**kwargs^` must be the final call argument".into(),
                        ));
                    }
                }
                break;
            }
            let expr = if matches!(self.peek_token()?, Some(Token::Star)) {
                let start = self.peek_start();
                self.next_token()?;
                let value = self.parse_expression(Precedence::Lowest)?;
                self.node(ExprKind::Spread(Box::new(value)), start)
            } else {
                self.parse_expression(Precedence::Lowest)?
            };
            if let ExprKind::Identifier(name) = &expr.kind
                && matches!(self.peek_token()?, Some(Token::Assign | Token::Colon))
            {
                self.next_token()?; // consume '=' or ':'
                let value = self.parse_expression(Precedence::Lowest)?;
                kwargs.push(KwArg {
                    name: name.clone(),
                    value,
                });
            } else {
                if !kwargs.is_empty() {
                    return Err(ParseError::UnexpectedToken(
                        Token::Comma,
                        "a positional argument cannot follow a keyword argument".into(),
                    ));
                }
                args.push(expr);
            }
            if matches!(self.peek_token()?, Some(Token::Comma)) {
                self.next_token()?; // consume ','
                if matches!(self.peek_token()?, Some(Token::RParen)) {
                    break; // trailing comma
                }
            } else {
                break;
            }
        }
        Ok((args, kwargs))
    }

    /// Ensures a statement is cleanly terminated by a Newline or EOF
    pub(super) fn expect_stmt_end(&mut self) -> Result<(), ParseError> {
        let token = self.next_token()?;
        match token {
            Token::Semicolon => {
                self.last_stmt_ended_with_semicolon = true;
                Ok(())
            }
            Token::Newline | Token::Eof => {
                self.last_stmt_ended_with_semicolon = false;
                Ok(())
            }
            _ => Err(ParseError::UnexpectedToken(
                token,
                "Expected newline, ';', or EOF at the end of statement".into(),
            )),
        }
    }
}

/// Whether the bracket operand `argument` is a slice literal, positional or
/// by keyword.
fn spells_slice_literal(argument: &mojito_ast::ast::ParamArg) -> bool {
    match argument {
        mojito_ast::ast::ParamArg::Value(value) => value.is_slice_literal(),
        mojito_ast::ast::ParamArg::Named { value, .. } => spells_slice_literal(value),
    }
}
