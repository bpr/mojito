//! Statement parsing: assignments, declarations, comptime blocks,
//! decorators, defs, imports, with/try, and control flow.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{
    AccessEntry, AccessKind, AccessesClause, ExceptClause, ExceptHead, MatchCase, MatchPattern,
    MatchPatternKind, UncheckedAccess,
};

impl<I: Iterator<Item = Result<(Token, Span), LexError>>> Parser<I> {
    /// Consume one raw lexer item even when it is an error, guaranteeing forward
    /// progress during recovery.
    pub(super) fn discard_one(&mut self) {
        if let Some(Ok((token, span))) = self.tokens.next() {
            self.last_span = span;
            if !matches!(
                token,
                Token::Newline | Token::Indent | Token::Dedent | Token::Eof
            ) {
                self.last_significant_end = span.1;
            }
        }
    }

    /// Panic-mode synchronization. Newlines and layout boundaries are reliable
    /// because the lexer suppresses newlines while delimiters remain open.
    pub(super) fn synchronize_statement(&mut self) {
        loop {
            match self.tokens.next() {
                Some(Ok((token, span))) => {
                    self.last_span = span;
                    if matches!(
                        token,
                        Token::Newline | Token::Semicolon | Token::Dedent | Token::Eof
                    ) {
                        break;
                    }
                }
                Some(Err(_)) => continue,
                None => break,
            }
        }
    }

    // --- Statements ---

    /// Parses a single statement.
    pub(super) fn parse_statement(&mut self) -> Result<Stmt, ParseError> {
        // A statement spans from its first token to the last token consumed. Each
        // sub-parser returns a bare `StmtKind`; the span is stamped once, here.
        let start = self.peek_start();
        let kind = (|| -> Result<StmtKind, ParseError> {
            Ok(match self.peek_token()? {
                Some(Token::Var) => self.parse_var_decl()?,
                Some(Token::Identifier(word)) if word == "ref" => self.parse_ref_decl()?,
                Some(Token::Def) => self.parse_def(Vec::new())?,
                Some(Token::Struct | Token::Enum | Token::Union) => self.parse_struct(Vec::new())?,
                // A decorator list precedes a `def`, `struct`, or `enum`.
                Some(Token::At) => {
                    let decorators = self.parse_decorators()?;
                    match self.peek_token()? {
                        Some(Token::Def) => self.parse_def(decorators)?,
                        Some(Token::Struct | Token::Enum | Token::Union) => {
                            self.parse_struct(decorators)?
                        }
                        other => {
                            return Err(ParseError::UnexpectedToken(
                                other.cloned().unwrap_or(Token::Eof),
                                "a decorator must precede a 'def' or 'struct'".into(),
                            ));
                        }
                    }
                }
                Some(Token::Trait) => self.parse_trait()?,
                Some(Token::Comptime) => self.parse_comptime()?,
                Some(Token::If) => self.parse_if()?,
                Some(Token::Guard) => self.parse_guard(false)?,
                Some(Token::UnderscoreGuard) => {
                    return Err(
                        ParseError::Message("'__guard' is deprecated; use 'guard'".into())
                            .at((start, start + "__guard".len())),
                    );
                }
                Some(Token::Match) => self.parse_match(false)?,
                Some(Token::Case) => {
                    return Err(ParseError::UnexpectedToken(
                        Token::Case,
                        "'case' outside of a 'match' statement".into(),
                    ));
                }
                Some(Token::While) => self.parse_while()?,
                Some(Token::For) => self.parse_for()?,
                Some(Token::With) => self.parse_with()?,
                Some(Token::Try) => self.parse_try()?,
                Some(Token::Return) => self.parse_return()?,
                Some(Token::Raise) => self.parse_raise()?,
                Some(Token::Assert) => {
                    let (cond, message) = self.parse_assert_operands()?;
                    StmtKind::Assert { cond, message }
                }
                Some(Token::Import) => self.parse_import()?,
                Some(Token::From) => self.parse_from_import()?,
                Some(Token::Pass) => {
                    self.next_token()?;
                    self.expect_stmt_end()?;
                    StmtKind::Pass
                }
                Some(Token::Break) => {
                    self.next_token()?;
                    self.expect_stmt_end()?;
                    StmtKind::Break
                }
                Some(Token::Continue) => {
                    self.next_token()?;
                    self.expect_stmt_end()?;
                    StmtKind::Continue
                }
                Some(Token::Ellipsis) => {
                    self.next_token()?;
                    self.expect_stmt_end()?;
                    self.placeholder_statements.insert(start);
                    StmtKind::Pass
                }
                // Mojo docstrings are triple-quoted string statements placed at
                // the start of a module/declaration body. Documentation metadata
                // is not retained yet, but it has no runtime effect.
                Some(Token::TripleStringLiteral(..)) => {
                    self.next_token()?;
                    self.expect_stmt_end()?;
                    self.docstring_statements.insert(start);
                    StmtKind::Pass
                }
                _ => self.parse_expr_or_assign()?,
            })
        })()
        .map_err(|err| err.at(self.last_span))?;
        // End at the last significant token so the trailing newline (consumed by
        // `expect_stmt_end`) isn't included in the statement's span.
        Ok(Stmt::new(kind, (start, self.last_significant_end)))
    }

    /// A bare expression statement, or an assignment `target = value`. The two
    /// share a leading expression, so we parse that first and then look for `=`.
    /// A target is a variable (`x = e`) or a **place** — a field/index chain
    /// rooted at a variable (`p.x = e`, `xs[i] = e`, `p.items[i].x = e`). A
    /// top-level comma after the first target starts a **tuple unpacking**
    /// (`a, b = t`).
    pub(super) fn parse_expr_or_assign(&mut self) -> Result<StmtKind, ParseError> {
        // A leading `(` or `[` may open a destructuring target
        // (`(var a, (ref b, _)) = pair`, `[x, y] = values`), which is not an
        // expression; a display without binding leaves continues as one.
        let expr = if matches!(self.peek_token()?, Some(Token::LParen | Token::LBracket)) {
            match self.parse_target_display(None)? {
                TargetItem::Target(target) => return self.parse_destructure_tail(target, None),
                TargetItem::Expr(expr) => self.parse_expression_from(expr, Precedence::Lowest)?,
            }
        } else {
            self.parse_expression(Precedence::Lowest)?
        };

        // Tuple-unpacking target list: `a, b, … = value`. A top-level comma
        // (the Pratt parser never consumes one) after the first target starts an
        // unpack; collect the remaining comma-separated targets, then require `=`.
        if matches!(self.peek_token()?, Some(Token::Comma)) {
            let mut items = vec![TargetItem::Expr(expr)];
            while matches!(self.peek_token()?, Some(Token::Comma)) {
                // A trailing comma before `=` is allowed (`a, = t`, `a, b, = t`).
                // Without a following `=`, the same comma syntax is a bare tuple
                // display (`a, b`), because the comma creates the tuple.
                self.next_token()?; // consume ','
                if matches!(
                    self.peek_token()?,
                    Some(Token::Assign | Token::Newline | Token::Semicolon | Token::Eof) | None
                ) {
                    break;
                }
                items.push(self.parse_target_item(None, Precedence::Lowest)?);
            }
            if !matches!(self.peek_token()?, Some(Token::Assign)) {
                let elements = items
                    .into_iter()
                    .map(|item| match item {
                        TargetItem::Expr(value) => Ok(value),
                        TargetItem::Target(_) => Err(ParseError::UnexpectedToken(
                            Token::Comma,
                            "expected '=' after a destructuring target".to_string(),
                        )),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let start = elements[0].span.0;
                let display = self.node(ExprKind::TupleLit(elements), start);
                self.expect_stmt_end()?;
                return Ok(StmtKind::Expr(display));
            }
            // The comma list is a tuple target; each element is a name or
            // place to write, a declaring leaf, or a nested display.
            let start = self.peek_start();
            let targets = items
                .into_iter()
                .map(item_to_target)
                .collect::<Result<Vec<_>, _>>()?;
            let start = targets.first().map_or(start, |target| target.span.0);
            let target = DestructureTarget::new(
                DestructureTargetKind::Tuple(targets),
                (start, self.last_significant_end),
            );
            return self.finish_destructure(target);
        }

        if matches!(self.peek_token()?, Some(Token::Assign)) {
            // A tuple or list display is a destructuring target.
            if matches!(expr.kind, ExprKind::TupleLit(_) | ExprKind::ListLit(_)) {
                return self.finish_destructure(expr_to_target(expr)?);
            }
            self.next_token()?; // consume '='
            let value = self.parse_tuple_display()?;
            // Any other expression is a place to write: the checker decides
            // whether it is an lvalue, as upstream's `emitExprLValue` does.
            let stmt = match expr.kind {
                ExprKind::Identifier(name) => StmtKind::Assign { name, value },
                _ => StmtKind::SetPlace { place: expr, value },
            };
            self.expect_stmt_end()?;
            return Ok(stmt);
        }

        // Augmented assignment `target OP= value` over any target expression;
        // the checker decides whether it is an lvalue.
        if let Some(op) = self.peek_token()?.and_then(aug_assign_op) {
            self.next_token()?; // consume the `OP=` token
            let value = self.parse_expression(Precedence::Lowest)?;
            self.expect_stmt_end()?;
            return Ok(StmtKind::AugAssign {
                place: expr,
                op,
                value,
            });
        }

        self.expect_stmt_end()?;
        Ok(StmtKind::Expr(expr))
    }

    /// `var name[: Type] = value` — the annotation is optional (inferred `var`).
    pub(super) fn parse_var_decl(&mut self) -> Result<StmtKind, ParseError> {
        let start = self.peek_start();
        self.expect(&Token::Var, "Statements must begin with a keyword")?;
        // `var (a, (b, _)) = e` / `var [x, *rest] = e`: every leaf declares.
        if matches!(self.peek_token()?, Some(Token::LParen | Token::LBracket)) {
            let TargetItem::Target(target) = self.parse_declared_target(BindingMode::Var, start)?
            else {
                return Err(ParseError::UnexpectedToken(
                    Token::Var,
                    "expected a destructuring target after 'var'".into(),
                ));
            };
            return self.parse_destructure_tail(target, Some(BindingMode::Var));
        }
        let name = self.expect_identifier("Expected identifier after 'var'")?;
        // `var a, b = e`: a tuple target whose every leaf declares.
        if matches!(self.peek_token()?, Some(Token::Comma)) {
            let first = DestructureTarget::new(
                DestructureTargetKind::Declare {
                    name,
                    mode: BindingMode::Var,
                },
                self.last_span,
            );
            return self.parse_destructure_tail(first, Some(BindingMode::Var));
        }
        // An optional `: Type`; omitting it infers the type from `value`.
        let ty = if matches!(self.peek_token()?, Some(Token::Colon)) {
            self.next_token()?; // consume ':'
            Some(self.parse_annotation()?)
        } else {
            None
        };
        let value = if matches!(self.peek_token()?, Some(Token::Assign)) {
            self.next_token()?;
            self.parse_tuple_display()?
        } else {
            Expr::new(ExprKind::Uninitialized, self.last_span)
        };
        self.expect_stmt_end()?;
        Ok(StmtKind::VarDecl { name, ty, value })
    }

    /// Parse an expression in a statement-RHS position, where a top-level comma
    /// forms a tuple without requiring parentheses (`var pair = 1, "one"`).
    /// Delimited expression lists (call arguments, list elements, and so on) keep
    /// using `parse_expression` so their commas remain delimiters.
    pub(super) fn parse_tuple_display(&mut self) -> Result<Expr, ParseError> {
        let first = self.parse_expression(Precedence::Lowest)?;
        if !matches!(self.peek_token()?, Some(Token::Comma)) {
            return Ok(first);
        }
        let start = first.span.0;
        let mut elements = vec![first];
        while matches!(self.peek_token()?, Some(Token::Comma)) {
            self.next_token()?;
            if matches!(
                self.peek_token()?,
                Some(Token::Newline | Token::Semicolon | Token::Eof) | None
            ) {
                break;
            }
            elements.push(self.parse_expression(Precedence::Lowest)?);
        }
        Ok(self.node(ExprKind::TupleLit(elements), start))
    }

    /// `ref name = expression` — Mojo's explicit reference binding. The AST
    /// preserves the distinction from an owned `var` so later phases cannot
    /// accidentally give it copy semantics.
    pub(super) fn parse_ref_decl(&mut self) -> Result<StmtKind, ParseError> {
        let start = self.peek_start();
        let keyword = self.expect_identifier("Expected 'ref'")?;
        debug_assert_eq!(keyword, "ref");
        // `ref (a, b) = e`: every leaf is a reference binding.
        if matches!(self.peek_token()?, Some(Token::LParen | Token::LBracket)) {
            let TargetItem::Target(target) = self.parse_declared_target(BindingMode::Ref, start)?
            else {
                return Err(ParseError::UnexpectedToken(
                    Token::Identifier("ref".into()),
                    "expected a destructuring target after 'ref'".into(),
                ));
            };
            return self.parse_destructure_tail(target, Some(BindingMode::Ref));
        }
        let name = self.expect_identifier("Expected a name after 'ref'")?;
        self.expect(&Token::Assign, "Expected '=' after the reference name")?;
        let value = self.parse_expression(Precedence::Lowest)?;
        self.expect_stmt_end()?;
        Ok(StmtKind::RefDecl { name, value })
    }

    /// `comptime NAME[: Type] = value` — a compile-time constant.
    /// `comptime`, which introduces one of three forms: a compile-time constant
    /// `comptime NAME[: Type] = expr`, a compile-time conditional `comptime if …`,
    /// or a compile-time (unrolled) loop `comptime for …` (Mojo's modern spellings
    /// — the older `@parameter if`/`@parameter for` are deprecated).
    pub(super) fn parse_comptime(&mut self) -> Result<StmtKind, ParseError> {
        self.expect(&Token::Comptime, "Expected 'comptime'")?;
        match self.peek_token()? {
            Some(Token::If) => {
                let (branches, orelse) = self.parse_if_rest()?;
                Ok(comptime_if_chain(branches, orelse))
            }
            Some(Token::Match) => self.parse_match(true),
            Some(Token::Guard) => self.parse_guard(true),
            // The expression form `comptime(expr)` in statement position.
            Some(Token::LParen) => {
                let start = self.last_span.0;
                self.next_token()?; // consume '('
                let inner = self.parse_expression(Precedence::Lowest)?;
                self.expect(&Token::RParen, "Expected ')' after the comptime expression")?;
                let call = self.node(
                    ExprKind::Call {
                        name: "comptime".to_string(),
                        param_args: Vec::new(),
                        args: vec![inner],
                        kwargs: Vec::new(),
                    },
                    start,
                );
                self.expect_stmt_end()?;
                Ok(StmtKind::Expr(call))
            }
            Some(Token::For) => {
                let (target, iter) = self.parse_for_head()?;
                let var = match target.kind {
                    DestructureTargetKind::Declare {
                        name,
                        mode: BindingMode::Immutable,
                    } => name,
                    DestructureTargetKind::Discard => "_".to_string(),
                    DestructureTargetKind::Declare { .. } => {
                        return Err(ParseError::UnexpectedToken(
                            Token::For,
                            "comptime for cannot use an explicit ref/var binding".to_string(),
                        ));
                    }
                    _ => {
                        return Err(ParseError::UnexpectedToken(
                            Token::For,
                            "a destructuring 'comptime for' target is not supported".to_string(),
                        ));
                    }
                };
                let body = self.parse_suite()?;
                Ok(StmtKind::ComptimeFor { var, iter, body })
            }
            Some(Token::Assert) => {
                let (cond, message) = self.parse_assert_operands()?;
                Ok(StmtKind::ComptimeAssert { cond, message })
            }
            _ => {
                let name =
                    self.expect_identifier("Expected a name, 'if', or 'for' after 'comptime'")?;
                let type_params = if matches!(self.peek_token()?, Some(Token::LBracket)) {
                    self.parse_type_params()?
                } else {
                    Vec::new()
                };
                // Mojo permits an optional annotation (`comptime N: Int = 1`).
                // Retain it with the declaration so checked constraints and future
                // generic-alias expansion never need to reconstruct source syntax.
                let ty = if matches!(self.peek_token()?, Some(Token::Colon)) {
                    self.next_token()?; // consume ':'
                    Some(self.parse_annotation()?)
                } else {
                    None
                };
                let where_clauses = self.parse_where_clauses()?;
                self.expect(
                    &Token::Assign,
                    "Expected '=' after the comptime constant name (or its ': Type')",
                )?;
                let value = self.parse_expression(Precedence::Lowest)?;
                self.expect_stmt_end()?;
                Ok(StmtKind::Comptime {
                    name,
                    type_params,
                    ty,
                    where_clauses,
                    value,
                })
            }
        }
    }

    /// `def name(params) -> ret: <block>`
    /// Parses one or more decorators, each on its own line: `@` followed by a
    /// dotted name and optional call arguments. A general grammar — the parser
    /// keeps every decorator, and the checker validates each site.
    pub(super) fn parse_decorators(&mut self) -> Result<Vec<Decorator>, ParseError> {
        let mut decorators = Vec::new();
        while matches!(self.peek_token()?, Some(Token::At)) {
            self.next_token()?; // consume '@'
            let mut path = vec![self.expect_identifier("Expected a decorator name after '@'")?];
            while matches!(self.peek_token()?, Some(Token::Dot)) {
                self.next_token()?; // consume '.'
                path.push(self.expect_identifier("Expected a name after '.' in a decorator")?);
            }
            let (args, kwargs) = if matches!(self.peek_token()?, Some(Token::LParen)) {
                self.next_token()?; // consume '('
                let call = self.parse_call_args()?;
                self.expect(&Token::RParen, "Expected ')' after decorator arguments")?;
                call
            } else {
                (Vec::new(), Vec::new())
            };
            self.expect_stmt_end()?;
            decorators.push(Decorator { path, args, kwargs });
        }
        Ok(decorators)
    }

    pub(super) fn parse_def(&mut self, decorators: Vec<Decorator>) -> Result<StmtKind, ParseError> {
        super::reject_removed_closure_decorators(&decorators)?;
        self.expect(&Token::Def, "Expected 'def'")?;
        let name = self.expect_member_name("Expected function name after 'def'")?;
        let type_params = self.parse_type_params()?;

        self.expect(&Token::LParen, "Expected '(' after function name")?;
        let ParamList {
            params,
            positional_only,
            keyword_only,
        } = self.parse_params()?;
        self.expect(&Token::RParen, "Expected ')' after parameters")?;

        // Current Mojo removed the `unified` keyword; the capture list is a
        // bare `{...}` after the effects clause.
        if matches!(self.peek_token()?, Some(Token::Identifier(word)) if word == "unified") {
            return Err(ParseError::UnexpectedToken(
                Token::Identifier("unified".to_string()),
                "the removed 'unified {...}' capture spelling is not accepted; \
                 write the capture list after the effects clause, e.g. 'def f() {mut x}:'"
                    .to_string(),
            ));
        }
        let (raises, raises_type) = self.parse_callable_effects()?;
        let captures = self.parse_capture_list()?;
        let (ret, ret_reference) = if matches!(self.peek_token()?, Some(Token::Arrow)) {
            self.next_token()?; // consume '->'
            let (ret, reference) = self.parse_result()?;
            (Some(ret), reference)
        } else {
            (None, None)
        };

        if matches!(self.peek_token()?, Some(Token::LBrace)) {
            self.next_token()?;
            while !matches!(self.peek_token()?, Some(Token::RBrace) | None) {
                self.next_token()?;
            }
            self.expect(&Token::RBrace, "Expected '}' after function effects")?;
        }

        let where_clauses = self.parse_where_clauses()?;
        let accesses = self.parse_accesses_clause()?;

        self.expect(&Token::Colon, "Expected ':' before the function body")?;
        let body = self.parse_suite()?;

        Ok(StmtKind::Def {
            name,
            decorators,
            type_params,
            params,
            positional_only,
            keyword_only,
            captures,
            raises,
            raises_type,
            ret,
            ret_reference,
            where_clauses,
            accesses,
            body,
        })
    }

    /// Parse the trailing declaration constraints, one per `where` clause; each
    /// clause is retained independently. `where` remains contextual rather than
    /// becoming a lexer keyword so future syntax can continue to use the
    /// identifier in ordinary positions.
    pub(super) fn parse_where_clauses(&mut self) -> Result<Vec<Expr>, ParseError> {
        let mut clauses = Vec::new();
        while matches!(self.peek_token()?, Some(Token::Identifier(word)) if word == "where") {
            self.next_token()?;
            clauses.push(self.parse_expression(Precedence::Lowest)?);
        }
        Ok(clauses)
    }

    /// Whether the next token is the contextual word `__accesses`.
    pub(super) fn at_accesses_clause(&mut self) -> Result<bool, ParseError> {
        Ok(matches!(self.peek_token()?, Some(Token::Identifier(word)) if word == "__accesses"))
    }

    /// Parse the optional `__accesses(...)` clause that ends a signature: a
    /// comma-separated list of `none`, `imm`, or `mut` origin paths and a
    /// `nested_origins=` mode, or the name of a nested-origin decorator as
    /// one string.
    pub(super) fn parse_accesses_clause(&mut self) -> Result<Option<AccessesClause>, ParseError> {
        if !self.at_accesses_clause()? {
            return Ok(None);
        }
        self.next_token()?;
        let start = self.last_span.0;
        self.expect(&Token::LParen, "expected '(' after '__accesses'")?;
        let entries = if let Some(Token::StringLiteral(spelling, _)) = self.peek_token()?.cloned() {
            self.next_token()?;
            self.expect(&Token::RParen, "expected ')' after access-set string")?;
            let promise = UncheckedAccess::of_spelling(&spelling).ok_or_else(|| {
                ParseError::Message(format!(
                    "unsupported experimental access set \"{spelling}\""
                ))
                .at(self.last_span)
            })?;
            vec![AccessEntry::Unchecked(promise)]
        } else {
            self.parse_access_specifiers()?
        };
        let span = (start, self.last_span.1);
        if self.at_accesses_clause()? {
            self.next_token()?;
            return Err(ParseError::Message(
                "'__accesses' clause was already specified".to_string(),
            )
            .at(self.last_span));
        }
        Ok(Some(AccessesClause { entries, span }))
    }

    /// The specifiers of an `__accesses(...)` clause, through its `)`.
    fn parse_access_specifiers(&mut self) -> Result<Vec<AccessEntry>, ParseError> {
        let mut entries = Vec::new();
        if matches!(self.peek_token()?, Some(Token::RParen)) {
            self.next_token()?;
            return Err(ParseError::Message(
                "'__accesses' requires at least one access specifier".to_string(),
            )
            .at(self.last_span));
        }
        loop {
            let word = self.next_token()?;
            let start = self.last_span.0;
            let access = match &word {
                Token::Identifier(word) if word == "none" => Some(AccessKind::None),
                Token::Identifier(word) if word == "imm" => Some(AccessKind::Imm),
                Token::Identifier(word) if word == "mut" => Some(AccessKind::Mut),
                Token::Identifier(word) if word == "nested_origins" => None,
                _ => {
                    return Err(ParseError::UnexpectedToken(
                        word,
                        "expected 'none', 'imm', 'mut', or 'nested_origins' access specifier"
                            .to_string(),
                    )
                    .at(self.last_span));
                }
            };
            entries.push(if let Some(access) = access {
                // One primary with its suffixes: `Self.origin`, `x.f[0]`.
                let origin = self.parse_expression(Precedence::Power)?;
                AccessEntry::Origin {
                    access,
                    origin,
                    span: (start, self.last_span.1),
                }
            } else {
                self.expect(&Token::Assign, "expected '=' after 'nested_origins'")?;
                let mode = self.parse_expression(Precedence::Lowest)?;
                let span = (start, self.last_span.1);
                if entries
                    .iter()
                    .any(|entry| matches!(entry, AccessEntry::NestedOrigins { .. }))
                {
                    return Err(ParseError::Message(
                        "nested-origin access mode was already specified".to_string(),
                    )
                    .at(span));
                }
                AccessEntry::NestedOrigins { mode, span }
            });
            if matches!(self.peek_token()?, Some(Token::Comma)) {
                self.next_token()?;
                if !matches!(self.peek_token()?, Some(Token::RParen)) {
                    continue;
                }
            }
            self.expect(&Token::RParen, "expected ',' or ')' after access specifier")?;
            return Ok(entries);
        }
    }

    /// Parse a closure capture list, spelled as a bare `{...}` after effects.
    pub(super) fn parse_capture_list(&mut self) -> Result<Option<CaptureList>, ParseError> {
        if matches!(self.peek_token()?, Some(Token::LBrace)) {
            self.next_token()?;
        } else {
            return Ok(None);
        }
        let mut entries = Vec::new();
        let mut default = None;
        while !matches!(self.peek_token()?, Some(Token::RBrace)) {
            let convention = match self.peek_token()? {
                Some(Token::Var) => {
                    self.next_token()?;
                    Some(CaptureKind::Copy)
                }
                Some(Token::Identifier(word)) if word == "imm" => {
                    self.next_token()?;
                    Some(CaptureKind::Imm)
                }
                Some(Token::Identifier(word)) if word == "read" => {
                    let word = word.clone();
                    return Err(removed_convention_error(&word).expect("read is removed"));
                }
                Some(Token::Identifier(word)) if word == "mut" => {
                    self.next_token()?;
                    Some(CaptureKind::Mut)
                }
                Some(Token::Identifier(word)) if word == "ref" => {
                    self.next_token()?;
                    Some(CaptureKind::Ref)
                }
                _ => None,
            };
            let has_name = matches!(self.peek_token()?, Some(Token::Identifier(_)));
            let name = if has_name {
                Some(self.expect_identifier("Expected a captured name")?)
            } else if convention.is_none() {
                return Err(ParseError::UnexpectedToken(
                    self.next_token()?,
                    "Expected a capture convention or captured name".to_string(),
                ));
            } else {
                None
            };
            let moved = matches!(self.peek_token()?, Some(Token::Caret));
            if moved {
                self.next_token()?;
            }
            if moved && !matches!(convention, None | Some(CaptureKind::Copy)) {
                return Err(ParseError::UnexpectedToken(
                    Token::Caret,
                    "'^' requires the 'var' capture convention".to_string(),
                ));
            }
            let kind = if moved {
                CaptureKind::Move
            } else {
                convention.unwrap_or(CaptureKind::Imm)
            };
            if let Some(name) = name {
                if entries.iter().any(|capture: &Capture| capture.name == name) {
                    return Err(ParseError::UnexpectedToken(
                        Token::Identifier(name.clone()),
                        format!("duplicate capture '{name}'"),
                    ));
                }
                entries.push(Capture { name, kind });
            } else if default.replace(kind).is_some() {
                return Err(ParseError::UnexpectedToken(
                    Token::Identifier("capture convention".to_string()),
                    "default capture convention was already specified".to_string(),
                ));
            }
            if matches!(self.peek_token()?, Some(Token::Comma)) {
                self.next_token()?;
            } else if !matches!(self.peek_token()?, Some(Token::RBrace)) {
                return Err(ParseError::UnexpectedToken(
                    self.next_token()?,
                    "Expected ',' or '}' in capture list".to_string(),
                ));
            }
        }
        self.next_token()?;
        Ok(Some(CaptureList { entries, default }))
    }

    /// Parses an optional `raises` effect after a function's parameter list. An
    /// error type may follow (`raises ValidationError`).
    pub(super) fn parse_raises_effect(&mut self) -> Result<(bool, Option<Expr>), ParseError> {
        if !matches!(self.peek_token()?, Some(Token::Raises)) {
            return Ok((false, None));
        }
        // An optional error type follows, unless the next token ends the header
        // (a contextual `where` or `__accesses` starts one of the declaration's
        // trailing clauses, never an error type).
        self.next_token()?; // consume 'raises'
        let next_is_effect = matches!(
            self.peek_token()?,
            Some(Token::Identifier(word))
                if matches!(word.as_str(), "capturing" | "thin" | "abi" | "where" | "__accesses")
        );
        let error = if !next_is_effect
            && !matches!(
                self.peek_token()?,
                Some(Token::Arrow | Token::Colon | Token::LBrace)
            ) {
            Some(self.parse_annotation()?)
        } else {
            None
        };
        Ok((true, error))
    }

    /// Parse declaration effects in their source order. Current Mojo permits
    /// `thin raises`, `raises thin`, and the other ABI-only effects in one
    /// sequence; only the raising contract survives in the checked AST. A
    /// removed `capturing` is reported where it is spelled.
    pub(super) fn parse_callable_effects(&mut self) -> Result<(bool, Option<Expr>), ParseError> {
        let mut raises = false;
        let mut raises_type = None;
        loop {
            match self.peek_token()? {
                Some(Token::Raises) if !raises => {
                    let (present, error) = self.parse_raises_effect()?;
                    raises = present;
                    raises_type = error;
                }
                Some(Token::Identifier(effect))
                    if matches!(effect.as_str(), "capturing" | "thin" | "abi") =>
                {
                    self.parse_erased_callable_effects()?;
                }
                _ => break,
            }
        }
        Ok((raises, raises_type))
    }

    /// `raise expr`
    pub(super) fn parse_raise(&mut self) -> Result<StmtKind, ParseError> {
        self.expect(&Token::Raise, "Expected 'raise'")?;
        let value = self.parse_expression(Precedence::Lowest)?;
        self.expect_stmt_end()?;
        Ok(StmtKind::Raise(value))
    }

    /// `assert cond[, message]`, after `comptime` for a compile-time
    /// assertion: the condition and the optional message, each one
    /// expression. Parentheses around the condition are an ordinary
    /// parenthesized expression, so `assert(c, "m")` asserts a tuple, as
    /// upstream reads it.
    pub(super) fn parse_assert_operands(&mut self) -> Result<(Expr, Option<Expr>), ParseError> {
        self.expect(&Token::Assert, "Expected 'assert'")?;
        let cond = self.parse_expression(Precedence::Lowest)?;
        let message = if matches!(self.peek_token()?, Some(Token::Comma)) {
            self.next_token()?;
            Some(self.parse_expression(Precedence::Lowest)?)
        } else {
            None
        };
        self.expect_stmt_end()?;
        Ok((cond, message))
    }

    /// `import a.b.c [as alias]`
    pub(super) fn parse_import(&mut self) -> Result<StmtKind, ParseError> {
        self.expect(&Token::Import, "Expected 'import'")?;
        let path = self.parse_dotted_name()?;
        let alias = self.parse_import_alias()?;
        self.expect_stmt_end()?;
        Ok(StmtKind::Import { path, alias })
    }

    /// `from [.]*module import <targets>`
    pub(super) fn parse_from_import(&mut self) -> Result<StmtKind, ParseError> {
        self.expect(&Token::From, "Expected 'from'")?;
        // Leading dots make the import relative. The lexer tokenizes `...` as one
        // ellipsis, which here counts as three dots.
        let mut level = 0usize;
        loop {
            match self.peek_token()? {
                Some(Token::Dot) => {
                    self.next_token()?;
                    level += 1;
                }
                Some(Token::Ellipsis) => {
                    self.next_token()?;
                    level += 3;
                }
                _ => break,
            }
        }
        // The module path is optional for a dots-only relative import (`from .`).
        let path = if matches!(self.peek_token()?, Some(Token::Identifier(_))) {
            self.parse_dotted_name()?
        } else {
            Vec::new()
        };
        if level == 0 && path.is_empty() {
            return Err(ParseError::UnexpectedToken(
                Token::From,
                "expected a module name after 'from'".into(),
            ));
        }
        self.expect(&Token::Import, "Expected 'import' after the module name")?;

        let parenthesized = matches!(self.peek_token()?, Some(Token::LParen));
        if parenthesized {
            self.next_token()?;
        }
        let names = if matches!(self.peek_token()?, Some(Token::Star)) {
            self.next_token()?; // consume '*'
            mojito_ast::ast::ImportNames::Wildcard
        } else {
            let mut targets = Vec::new();
            while !parenthesized || !matches!(self.peek_token()?, Some(Token::RParen)) {
                let name = self.expect_identifier("Expected an imported name")?;
                let alias = self.parse_import_alias()?;
                targets.push(mojito_ast::ast::ImportName { name, alias });
                if matches!(self.peek_token()?, Some(Token::Comma)) {
                    self.next_token()?; // consume ','
                } else {
                    break;
                }
            }
            mojito_ast::ast::ImportNames::Names(targets)
        };
        if parenthesized {
            self.expect(&Token::RParen, "Expected ')' after imported names")?;
        }
        self.expect_stmt_end()?;
        Ok(StmtKind::FromImport { level, path, names })
    }

    /// Parses a dotted module name `NAME ('.' NAME)*` into its segments.
    pub(super) fn parse_dotted_name(&mut self) -> Result<Vec<String>, ParseError> {
        let mut segments = vec![self.expect_identifier("Expected a module name")?];
        while matches!(self.peek_token()?, Some(Token::Dot)) {
            self.next_token()?; // consume '.'
            segments.push(self.expect_identifier("Expected a name after '.'")?);
        }
        Ok(segments)
    }

    /// Parses an optional `as NAME` alias.
    pub(super) fn parse_import_alias(&mut self) -> Result<Option<String>, ParseError> {
        if matches!(self.peek_token()?, Some(Token::As)) {
            self.next_token()?; // consume 'as'
            Ok(Some(
                self.expect_identifier("Expected an alias name after 'as'")?,
            ))
        } else {
            Ok(None)
        }
    }

    /// `try: <block> [except [NAME]: <block>] [else: <block>] [finally: <block>]`
    /// `with item (',' item)*: <block>`, where each `item` is
    /// `expression ['as' NAME]`. Multiple comma-separated managers are allowed;
    /// the `as` binding is optional. The parenthesized / tuple-target forms aren't
    /// in the Mojo docs, so they aren't parsed (strict-subset).
    pub(super) fn parse_with(&mut self) -> Result<StmtKind, ParseError> {
        self.expect(&Token::With, "Expected 'with'")?;
        let mut items = Vec::new();
        loop {
            let context = self.parse_expression(Precedence::Lowest)?;
            let var = if matches!(self.peek_token()?, Some(Token::As)) {
                self.next_token()?; // consume 'as'
                Some(self.expect_identifier("Expected a name after 'as' in a 'with' item")?)
            } else {
                None
            };
            items.push(WithItem { context, var });
            if matches!(self.peek_token()?, Some(Token::Comma)) {
                self.next_token()?; // consume ',' and parse the next manager
            } else {
                break;
            }
        }
        self.expect(&Token::Colon, "Expected ':' after the 'with' items")?;
        let body = self.parse_suite()?;
        Ok(StmtKind::With { items, body })
    }

    pub(super) fn parse_try(&mut self) -> Result<StmtKind, ParseError> {
        self.expect(&Token::Try, "Expected 'try'")?;
        self.expect(&Token::Colon, "Expected ':' after 'try'")?;
        let body = self.parse_suite()?;

        let mut handlers = Vec::new();
        while matches!(self.peek_token()?, Some(Token::Except)) {
            handlers.push(self.parse_except_clause()?);
        }

        let orelse = if matches!(self.peek_token()?, Some(Token::Else)) {
            self.next_token()?; // consume 'else'
            self.expect(&Token::Colon, "Expected ':' after 'else'")?;
            Some(self.parse_suite()?)
        } else {
            None
        };

        let finalbody = if matches!(self.peek_token()?, Some(Token::Finally)) {
            self.next_token()?; // consume 'finally'
            self.expect(&Token::Colon, "Expected ':' after 'finally'")?;
            Some(self.parse_suite()?)
        } else {
            None
        };

        if handlers.is_empty() && finalbody.is_none() {
            return Err(ParseError::UnexpectedToken(
                Token::Try,
                "a 'try' needs at least one of 'except' or 'finally'".into(),
            ));
        }
        Ok(StmtKind::Try {
            body,
            handlers,
            orelse,
            finalbody,
        })
    }

    /// Parses one `except [head]: block` clause, as upstream's
    /// `parseTryStmt` reads its header: `except:`, `except as NAME:`,
    /// `except TYPE as NAME:`, or `except NAME:`, whose `NAME` the checker
    /// reads as a type filter or a binding.
    fn parse_except_clause(&mut self) -> Result<ExceptClause, ParseError> {
        self.expect(&Token::Except, "Expected 'except'")?;
        let span = self.last_span;
        let binding = |this: &mut Self| {
            this.next_token()?; // consume 'as'
            this.expect_identifier("Expected a name after 'as' in an 'except' clause")
        };
        let head = match self.peek_token()? {
            Some(Token::Colon) => ExceptHead::CatchAll(None),
            Some(Token::As) => ExceptHead::CatchAll(Some(binding(self)?)),
            _ => {
                let start = self.peek_start();
                let ty = self.parse_annotation()?;
                if matches!(self.peek_token()?, Some(Token::As)) {
                    ExceptHead::Typed {
                        ty,
                        binding: Some(binding(self)?),
                    }
                } else if let ExprKind::Identifier(name) = ty.kind {
                    ExceptHead::Name(name)
                } else {
                    return Err(ParseError::Message(
                        "expected 'as' after an 'except' type".to_string(),
                    )
                    .at((start, self.last_span.1)));
                }
            }
        };
        self.expect(&Token::Colon, "Expected ':' after 'except'")?;
        Ok(ExceptClause {
            head,
            body: self.parse_suite()?,
            span,
        })
    }

    /// Parses a `cond ':' NEWLINE block` clause shared by `if`/`elif`/`while`.
    /// The leading keyword has already been consumed.
    pub(super) fn parse_condition_block(
        &mut self,
        ctx: &str,
    ) -> Result<(Condition, Vec<Stmt>), ParseError> {
        let cond = self.parse_condition()?;
        self.expect(&Token::Colon, ctx)?;
        let body = self.parse_suite()?;
        Ok((cond, body))
    }

    /// `if cond: <block> (elif cond: <block>)* (else: <block>)?`
    pub(super) fn parse_if(&mut self) -> Result<StmtKind, ParseError> {
        let (branches, orelse) = self.parse_if_rest()?;
        Ok(StmtKind::If { branches, orelse })
    }

    /// Parses an `if`/`elif`/`else` chain — the current token must be `if`. Shared
    /// by the runtime `if` and the compile-time `comptime if` (which differ only in
    /// the wrapping `Stmt` variant).
    pub(super) fn parse_if_rest(&mut self) -> Result<IfChain, ParseError> {
        self.expect(&Token::If, "Expected 'if'")?;
        let mut branches = vec![self.parse_condition_block("Expected ':' after the if condition")?];

        while matches!(self.peek_token()?, Some(Token::Elif)) {
            self.next_token()?; // consume 'elif'
            branches.push(self.parse_condition_block("Expected ':' after the elif condition")?);
        }

        let orelse = if matches!(self.peek_token()?, Some(Token::Else)) {
            self.next_token()?; // consume 'else'
            self.expect(&Token::Colon, "Expected ':' after 'else'")?;
            Some(self.parse_suite()?)
        } else {
            None
        };

        Ok((branches, orelse))
    }

    /// `guard cond else: <block>`, upstream's `parseGuardStmt`, the
    /// current token `guard` (after `comptime` for `comptime`). The `else`
    /// block ends in upstream's `hlcf.unreachable` marker, spanned at the
    /// keyword, since it must not fall through. Semicolon-separated clauses
    /// are deprecated at the pin and rejected here.
    pub(super) fn parse_guard(&mut self, comptime: bool) -> Result<StmtKind, ParseError> {
        let start = self.peek_start();
        self.expect(&Token::Guard, "Expected 'guard'")?;
        let keyword = (start, self.last_span.1);
        let cond = self.parse_condition()?;
        if matches!(self.peek_token()?, Some(Token::Semicolon)) {
            return Err(ParseError::Message(
                "semicolon-separated clauses in 'if' and 'guard' statements are deprecated".into(),
            ));
        }
        self.expect(&Token::Else, "expected 'else' after guard condition")?;
        self.expect(&Token::Colon, "expected ':' after guard else")?;
        let mut orelse = self.parse_suite()?;
        orelse.push(Stmt::new(
            StmtKind::Unreachable {
                fallthrough_error: "guard 'else' block must not fall through".to_string(),
            },
            keyword,
        ));
        Ok(StmtKind::Guard {
            comptime,
            cond,
            orelse,
        })
    }

    /// `while cond: <block>`
    pub(super) fn parse_while(&mut self) -> Result<StmtKind, ParseError> {
        self.expect(&Token::While, "Expected 'while'")?;
        let (cond, body) = self.parse_condition_block("Expected ':' after the while condition")?;
        let orelse = self.parse_loop_else()?;
        Ok(StmtKind::While { cond, body, orelse })
    }

    /// `for target in iter: <block>`
    pub(super) fn parse_for(&mut self) -> Result<StmtKind, ParseError> {
        let (target, iter) = self.parse_for_head()?;
        let body = self.parse_suite()?;
        let orelse = self.parse_loop_else()?;
        Ok(StmtKind::For {
            target,
            iter,
            body,
            orelse,
        })
    }

    pub(super) fn parse_loop_else(&mut self) -> Result<Option<Vec<Stmt>>, ParseError> {
        if !matches!(self.peek_token()?, Some(Token::Else)) {
            return Ok(None);
        }
        self.next_token()?;
        self.expect(&Token::Colon, "Expected ':' after loop 'else'")?;
        Ok(Some(self.parse_suite()?))
    }

    /// Parses a `for target in iter:` head — the current token must be
    /// `for`. Shared by runtime and compile-time loops, which then parse
    /// the body.
    pub(super) fn parse_for_head(&mut self) -> Result<(DestructureTarget, Expr), ParseError> {
        self.expect(&Token::For, "Expected 'for'")?;
        let target = self.parse_loop_target()?;
        self.expect(&Token::In, "Expected 'in' after the loop target")?;
        let iter = self.parse_expression(Precedence::Lowest)?;
        self.expect(&Token::Colon, "Expected ':' after the for-loop iterable")?;
        Ok((target, iter))
    }

    /// `return` or `return expr`
    pub(super) fn parse_return(&mut self) -> Result<StmtKind, ParseError> {
        self.expect(&Token::Return, "Expected 'return'")?;
        let value = match self.peek_token()? {
            Some(Token::Newline | Token::Eof) | None => None,
            _ => Some(self.parse_tuple_display()?),
        };
        self.expect_stmt_end()?;
        Ok(StmtKind::Return(value))
    }

    /// Parses an indented block: `INDENT statement+ DEDENT`.
    pub(super) fn parse_block(&mut self) -> Result<Vec<Stmt>, ParseError> {
        self.expect(&Token::Indent, "Expected an indented block")?;
        self.parse_block_body()
    }

    /// Parses a Mojo/Python suite after `:`: either a newline followed by an
    /// indented block, or one simple statement on the same physical line.
    pub(super) fn parse_suite(&mut self) -> Result<Vec<Stmt>, ParseError> {
        if matches!(self.peek_token()?, Some(Token::Newline)) {
            self.next_token()?; // consume the newline after ':'
            self.parse_block()
        } else {
            let mut body = Vec::new();
            loop {
                let statement = self.parse_statement()?;
                if matches!(statement.kind, StmtKind::Guard { .. }) {
                    return Err(ParseError::Message(
                        "'guard' statement must be on its own line".into(),
                    )
                    .at(statement.span));
                }
                body.push(statement);
                if !self.last_stmt_ended_with_semicolon {
                    break;
                }
                if matches!(self.peek_token()?, Some(Token::Newline)) {
                    self.next_token()?; // consume the logical line after trailing ';'
                    self.last_stmt_ended_with_semicolon = false;
                    break;
                }
                if matches!(self.peek_token()?, Some(Token::Eof) | None) {
                    self.last_stmt_ended_with_semicolon = false;
                    break;
                }
            }
            Ok(body)
        }
    }

    /// Parses a trait method body, preserving `...` as a pure requirement.
    pub(super) fn parse_trait_method_body(&mut self) -> Result<Option<Vec<Stmt>>, ParseError> {
        if matches!(self.peek_token()?, Some(Token::Ellipsis)) {
            self.next_token()?; // consume same-line '...'
            self.expect_stmt_end()?;
            return Ok(None);
        }

        if matches!(self.peek_token()?, Some(Token::Newline)) {
            self.next_token()?; // consume the newline after ':'
            self.expect(&Token::Indent, "Expected an indented trait-method body")?;
            // A docstring may precede the requirement's `...`; before a
            // default body it is that body's first statement, which checks
            // as `pass`.
            if matches!(self.peek_token()?, Some(Token::TripleStringLiteral(..))) {
                self.next_token()?;
                self.expect_stmt_end()?;
                while matches!(self.peek_token()?, Some(Token::Newline)) {
                    self.next_token()?;
                }
            }
            if matches!(self.peek_token()?, Some(Token::Ellipsis)) {
                self.next_token()?; // consume indented '...'
                self.expect_stmt_end()?;
                self.expect(
                    &Token::Dedent,
                    "Expected the trait-method body to end after '...'",
                )?;
                Ok(None)
            } else {
                Ok(Some(self.parse_block_body()?))
            }
        } else {
            Ok(Some(vec![self.parse_statement()?]))
        }
    }

    /// The statements of a block up to (and consuming) the closing `DEDENT`; the
    /// opening `INDENT` must already have been consumed. Split out so a trait
    /// method's default body can be parsed after peeking past the `INDENT` for `...`.
    pub(super) fn parse_block_body(&mut self) -> Result<Vec<Stmt>, ParseError> {
        let mut body = Vec::new();
        while let Some(token) = self.peek_token()? {
            match token {
                Token::Dedent => {
                    self.next_token()?; // consume the dedent to end the block
                    break;
                }
                Token::Newline => {
                    self.next_token()?; // skip blank lines inside the block
                }
                _ => body.push(self.parse_statement()?),
            }
        }
        fold_comptime_guards(&mut body);
        Ok(body)
    }
}

/// Nest the rest of `body` after each `comptime guard` into it, as
/// upstream's `parseSuite` closes the `openComptimeGuards` when the suite
/// ends: the guard is a `comptime if` (a `comptime match` for a `case`
/// condition) whose then-arm is the statements after it, a child scope,
/// and whose else-arm is the guard's `else` block.
fn fold_comptime_guards(body: &mut Vec<Stmt>) {
    while let Some(index) = body
        .iter()
        .rposition(|statement| matches!(statement.kind, StmtKind::Guard { comptime: true, .. }))
    {
        let rest = body.split_off(index + 1);
        let Some(guard) = body.pop() else {
            return;
        };
        let StmtKind::Guard { cond, orelse, .. } = guard.kind else {
            body.push(guard);
            return;
        };
        let end = rest
            .last()
            .map_or(guard.span.1, |statement| statement.span.1);
        body.push(Stmt::new(
            comptime_if_chain(vec![(cond, rest)], Some(orelse)),
            (guard.span.0, end),
        ));
    }
}

/// The statement a `comptime if` chain builds: a run of boolean branches
/// stays a `comptime if`, and a `case pattern = value` branch is the
/// `comptime match value` upstream checks it as — the pattern's case, then
/// the rest of the chain as its `case _` — so that a pattern branch is
/// tested in compile-time mode and its bindings are compile-time values.
fn comptime_if_chain(
    mut branches: Vec<(Condition, Vec<Stmt>)>,
    orelse: Option<Vec<Stmt>>,
) -> StmtKind {
    let Some(first_case) = branches
        .iter()
        .position(|(condition, _)| condition.pattern().is_some())
    else {
        return StmtKind::ComptimeIf { branches, orelse };
    };
    let mut rest = branches.split_off(first_case);
    let (condition, body) = rest.remove(0);
    let Condition::Case { pattern, value } = condition else {
        return StmtKind::ComptimeIf { branches, orelse };
    };
    let fallback = match rest.first() {
        Some((condition, _)) => {
            let span = condition.value().span;
            Some((vec![Stmt::new(comptime_if_chain(rest, orelse), span)], span))
        }
        None => orelse.map(|body| {
            let span = body
                .first()
                .map_or(pattern.span, |statement| statement.span);
            (body, span)
        }),
    };
    let span = (
        pattern.span.0,
        body.last()
            .map_or(pattern.span.1, |statement| statement.span.1),
    );
    let mut cases = vec![MatchCase {
        pattern: *pattern,
        guard: None,
        body,
        span,
    }];
    cases.extend(fallback.map(|(body, span)| MatchCase {
        pattern: MatchPattern::new(MatchPatternKind::Wildcard, span),
        guard: None,
        body,
        span,
    }));
    let pattern_match = StmtKind::ComptimeMatch {
        subject: value,
        cases,
        if_case: true,
    };
    if branches.is_empty() {
        return pattern_match;
    }
    StmtKind::ComptimeIf {
        branches,
        orelse: Some(vec![Stmt::new(pattern_match, span)]),
    }
}
