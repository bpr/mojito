//! The `with` statement: a type-aware desugar into ordinary statements
//! (`VarDecl`, `Try`, `If`, `Raise`, `Expr`) that is checked in place and
//! spliced into the final checked tree (`desugar.rs`), so the HIR, the ops,
//! and the backends never see a context manager. The manager type selects the
//! shape:
//!
//! - a consuming `__enter__` (`var self`, no `__exit__` allowed): the enter
//!   result stands in for the manager and lives to the end of the block;
//! - a plain `__exit__(self)`: `try: body finally: manager.__exit__()`;
//! - both `__exit__(self)` and `__exit__(self, err: Error) -> Bool`, in a
//!   raising context: the body's error goes to the error overload, whose
//!   `False` result re-raises it, and the plain overload runs otherwise;
//! - no `__exit__` at all: the manager lives to the end of the block.
//!
//! An `as NAME` binding is scoped to the block and destroyed at its last use
//! like any local (the pinned Mojo destroys it before the block ends); only
//! the manager — or its consuming-enter stand-in — is kept alive through the
//! block, via the compiler-private `_mojito_keep_alive(name)` statement HIR
//! lowers to a liveness anchor. The splice and the node factory live in
//! `desugar.rs`; see `docs/symbol-map.md`.

use super::desugar::{StatementDesugar, Synth};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{ExceptClause, ExceptHead, WithItem};
use mojito_dialect::kgen::types::NoneType;

/// The desugar a `with` statement takes.
///
/// The manager struct's declared `__enter__` and `__exit__` members and
/// whether the context may raise decide it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WithForm {
    /// A consuming `__enter__` and no `__exit__`: the enter result stands in
    /// for the manager to the end of the block. `returns_none` is whether
    /// `__enter__` returns nothing, so an unnamed result is not bound.
    ConsumingEnter { returns_none: bool },
    /// No `__exit__`: the manager itself lives to the end of the block.
    KeptManager,
    /// `try: body finally: manager.__exit__()`.
    PlainExit,
    /// In a raising context, beside the plain `__exit__`, an
    /// `__exit__(self, err: Error) -> Bool` takes the body's error and
    /// decides whether it is raised again.
    ErrorExit,
}

/// The compiler-private liveness anchor the desugar emits at the end of a
/// block: `_mojito_keep_alive(name)` keeps `name` alive to that point without
/// copying or moving it (HIR lowers it to `KeepAlive`).
pub const KEEP_ALIVE_BUILTIN: &str = "_mojito_keep_alive";

impl Checker<'_> {
    /// Check `with items: body` by desugaring it (see the module docs),
    /// checking the desugar in a block scope, and recording it for the
    /// final splice.
    pub(super) fn check_with(
        &mut self,
        stmt: &Stmt,
        items: &[WithItem],
        body: &[Stmt],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let (item, synth, body) = first_item(stmt, items, body).ok_or_else(|| {
            TypeError::InvariantViolation("with statement without a context item".to_string())
        })?;
        self.push_scope();
        let result = self.check_with_item(item, body, &synth, ret, in_loop);
        self.pop_scope();
        let desugar = result?;
        self.statement_desugars
            .borrow_mut()
            .insert(stmt.source_span(), desugar);
        Ok(())
    }

    fn check_with_item(
        &mut self,
        item: &WithItem,
        body: Vec<Stmt>,
        synth: &Synth,
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<StatementDesugar, TypeError> {
        let manager = hidden_name(synth, "mgr");
        let mut statements = vec![manager_declaration(item, synth, &manager)];
        self.check_stmt(&statements[0], ret, in_loop)?;
        let manager_ty = self.lookup(&manager).ok_or_else(|| {
            TypeError::InvariantViolation("with manager binding was not declared".to_string())
        })?;
        let form = self.context_manager_form(manager_ty)?;
        statements.extend(desugar_tail(item, body, synth, &manager, form));
        // A cleanup `try` re-raises only what its body raises, as
        // upstream's `parseWithStmt` finalizes its error slot as optional.
        self.with_cleanup_tries.borrow_mut().extend(
            statements
                .iter()
                .filter(|statement| {
                    matches!(&statement.kind, StmtKind::Try { handlers, .. } if handlers.is_empty())
                })
                .map(|statement| statement.syntax_id),
        );
        for statement in &statements[1..] {
            self.check_stmt(statement, ret, in_loop)?;
        }
        Ok(StatementDesugar {
            statements,
            binder: None,
        })
    }

    /// The desugar form a manager's protocol selects, from its declared
    /// methods and whether the context may raise, reporting the pinned
    /// Mojo's diagnostics for the unsupported combinations.
    fn context_manager_form(&self, ty: AstType) -> Result<WithForm, TypeError> {
        let no_enter = || {
            TypeError::ContextManager(format!(
                "'{}' does not implement the '__enter__' method",
                ty.display(self.printer())
            ))
        };
        let applied = ty.non_pointer_struct(self.ctx).ok_or_else(no_enter)?;
        let info = self
            .structs
            .get(self.ctx, &applied.symbol)
            .ok_or_else(no_enter)?;
        let nullary =
            |sig: &&MethodSig| sig.has_self && sig.required.iter().all(|required| !required);
        let enter = info
            .methods
            .get("__enter__")
            .and_then(|sigs| sigs.iter().find(nullary))
            .ok_or_else(no_enter)?;
        let enter_consumes = enter.self_convention == Some(ArgConvention::Var);
        let exits = info.methods.get("__exit__").map_or_default(Vec::as_slice);
        let plain_exit = exits.iter().any(|sig| nullary(&sig));
        let error_exit = exits.iter().any(|sig| {
            sig.has_self
                && sig.arguments.len() == 1
                && sig.value_ty(self.ctx, 0).is_error(self.ctx)
                && sig.result_ty(self.ctx).is_bool(self.ctx)
        });
        if enter_consumes && (plain_exit || error_exit) {
            return Err(TypeError::ContextManager(format!(
                "context manager of type '{}' defines a consuming __enter__ method as well as an __exit__ method; either remove 'var' from its '__enter__' method or remove the '__exit__' method",
                ty.display(self.printer())
            )));
        }
        if error_exit && !plain_exit {
            return Err(TypeError::BadCall {
                func: "__exit__".to_string(),
                reason: "missing required argument: 'err'".to_string(),
            });
        }
        Ok(if enter_consumes {
            WithForm::ConsumingEnter {
                returns_none: enter.result_ty(self.ctx).isa::<NoneType>(self.ctx),
            }
        } else if !plain_exit {
            WithForm::KeptManager
        } else if error_exit && self.raising_allowed() {
            WithForm::ErrorExit
        } else {
            WithForm::PlainExit
        })
    }
}

/// The hidden name of the desugar's `role` binding, unique per statement.
fn hidden_name(synth: &Synth, role: &str) -> String {
    format!("$with{}_{role}", synth.parent().0)
}

/// The first context item of `with items: body`, the node factory for its
/// desugar, and the body it guards: `with a as x, b as y: body` is
/// `with a as x: with b as y: body`.
fn first_item<'a>(
    stmt: &Stmt,
    items: &'a [WithItem],
    body: &[Stmt],
) -> Option<(&'a WithItem, Synth, Vec<Stmt>)> {
    let [item, rest @ ..] = items else {
        return None;
    };
    let synth = Synth::for_statement(stmt, item.context.source.clone());
    let body = if rest.is_empty() {
        body.to_vec()
    } else {
        vec![synth.stmt(StmtKind::With {
            items: rest.to_vec(),
            body: body.to_vec(),
        })]
    };
    Some((item, synth, body))
}

/// `var manager = context`, the desugar's first statement.
fn manager_declaration(item: &WithItem, synth: &Synth, manager: &str) -> Stmt {
    synth.stmt(StmtKind::VarDecl {
        name: manager.to_string(),
        ty: None,
        value: item.context.clone(),
    })
}

/// Everything the desugar holds after the manager's declaration: the
/// `__enter__` call and the guarded body in `form`.
fn desugar_tail(
    item: &WithItem,
    body: Vec<Stmt>,
    synth: &Synth,
    manager: &str,
    form: WithForm,
) -> Vec<Stmt> {
    let consumes = matches!(form, WithForm::ConsumingEnter { .. });
    // Enter: `[var NAME =] manager[^].__enter__()`.
    let receiver = if consumes {
        synth.expr(ExprKind::Transfer(Box::new(synth.identifier(manager))))
    } else {
        synth.identifier(manager)
    };
    let enter = synth.expr(ExprKind::MethodCall {
        object: Box::new(receiver),
        method: "__enter__".to_string(),
        args: Vec::new(),
        kwargs: Vec::new(),
    });
    // A consuming `__enter__`'s result stands in for the manager (the
    // pinned Mojo destroys it at the block end even when unbound).
    let bound = match (&item.var, form) {
        (Some(name), _) => Some(name.clone()),
        (
            None,
            WithForm::ConsumingEnter {
                returns_none: false,
            },
        ) => Some(hidden_name(synth, "enter")),
        (None, _) => None,
    };
    let mut desugar = vec![match &bound {
        Some(name) => synth.stmt(StmtKind::VarDecl {
            name: name.clone(),
            ty: None,
            value: enter,
        }),
        None => synth.stmt(StmtKind::Expr(enter)),
    }];

    let keep_alive = |name: &str| {
        synth.stmt(StmtKind::Expr(synth.expr(ExprKind::Call {
            name: KEEP_ALIVE_BUILTIN.to_string(),
            param_args: Vec::new(),
            args: vec![synth.identifier(name)],
            kwargs: Vec::new(),
        })))
    };
    let plain_exit = || {
        synth.stmt(StmtKind::Expr(synth.expr(ExprKind::MethodCall {
            object: Box::new(synth.identifier(manager)),
            method: "__exit__".to_string(),
            args: Vec::new(),
            kwargs: Vec::new(),
        })))
    };
    let protect = |body: Vec<Stmt>, handlers: Vec<ExceptClause>, finalbody: Vec<Stmt>| {
        synth.stmt(StmtKind::Try {
            body,
            handlers,
            orelse: None,
            finalbody: Some(finalbody),
        })
    };

    match form {
        // No `__exit__`; the stand-in lives to the block end.
        WithForm::ConsumingEnter { .. } => match &bound {
            Some(name) => desugar.push(protect(body, Vec::new(), vec![keep_alive(name)])),
            None => desugar.extend(body),
        },
        // No `__exit__`: the manager itself lives to the block end.
        WithForm::KeptManager => {
            desugar.push(protect(body, Vec::new(), vec![keep_alive(manager)]));
        }
        // `var handled = False` / `try: body except err: handled = True; if
        // not manager.__exit__(err): raise err finally: if not handled:
        // manager.__exit__()`.
        WithForm::ErrorExit => {
            let handled = hidden_name(synth, "handled");
            let error = hidden_name(synth, "err");
            desugar.push(synth.stmt(StmtKind::VarDecl {
                name: handled.clone(),
                ty: None,
                value: synth.expr(ExprKind::Bool(false)),
            }));
            let error_exit = synth.expr(ExprKind::MethodCall {
                object: Box::new(synth.identifier(manager)),
                method: "__exit__".to_string(),
                args: vec![synth.identifier(&error)],
                kwargs: Vec::new(),
            });
            let handler = vec![
                synth.stmt(StmtKind::Assign {
                    name: handled.clone(),
                    value: synth.expr(ExprKind::Bool(true)),
                }),
                synth.stmt(StmtKind::If {
                    branches: vec![(
                        mojito_ast::ast::Condition::Expr(
                            synth.expr(ExprKind::Prefix(PrefixOp::Not, Box::new(error_exit))),
                        ),
                        vec![synth.stmt(StmtKind::Raise(synth.identifier(&error)))],
                    )],
                    orelse: None,
                }),
            ];
            let cleanup = vec![synth.stmt(StmtKind::If {
                branches: vec![(
                    mojito_ast::ast::Condition::Expr(synth.expr(ExprKind::Prefix(
                        PrefixOp::Not,
                        Box::new(synth.identifier(&handled)),
                    ))),
                    vec![plain_exit()],
                )],
                orelse: None,
            })];
            let clause = ExceptClause {
                head: ExceptHead::CatchAll(Some(error)),
                body: handler,
                span: synth.span(),
            };
            desugar.push(protect(body, vec![clause], cleanup));
        }
        // `try: body finally: manager.__exit__()`.
        WithForm::PlainExit => desugar.push(protect(body, Vec::new(), vec![plain_exit()])),
    }
    desugar
}
