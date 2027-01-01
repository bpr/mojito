//! The `with` statement: a type-aware desugar into ordinary statements
//! (`VarDecl`, `Try`, `If`, `Raise`, `Expr`) that is checked in place and
//! spliced into the final checked tree (`desugar.rs`), so the emitter, the ops,
//! and the backends never see a context manager. The manager type selects the
//! shape:
//!
//! - a consuming `__enter__` (`var self`, no `__exit__` allowed): the enter
//!   result stands in for the manager and lives to the end of the block;
//! - a plain `__exit__(self)`: `try: body finally: manager.__exit__()`;
//! - both `__exit__(self)` and `__exit__(self, err: E) -> Bool`, in a raising
//!   context: an inner `try` stashes the body's error, which converts to `E`,
//!   and the one `finally` hands it to the error overload, whose `False`
//!   result re-raises it, or else runs the plain overload, as upstream's
//!   `parseSingleWithStmt` does, so that either may consume the manager;
//! - no `__exit__` at all: the manager lives to the end of the block.
//!
//! An `as NAME` binding is scoped to the block and destroyed at its last use
//! like any local (the pinned Mojo destroys it before the block ends); only
//! the manager — or its consuming-enter stand-in — is kept alive through the
//! block, via the compiler-private `_mojito_keep_alive(name)` statement the
//! emitter lowers to a liveness anchor. The splice and the node factory live in
//! `desugar.rs`; see `docs/symbol-map.md`.

use super::desugar::{StatementDesugar, Synth};
use super::method_calls::mlir_op;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{Condition, ExceptClause, ExceptHead, WithItem};
use mojito_dialect::kgen::types::NoneType;

/// The desugar a `with` statement takes.
///
/// The manager struct's declared `__enter__` and `__exit__` members and
/// whether the context may raise decide it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum WithForm {
    /// A consuming `__enter__` and no `__exit__`: the enter result stands in
    /// for the manager to the end of the block. `returns_none` is whether
    /// `__enter__` returns nothing, so an unnamed result is not bound.
    ConsumingEnter { returns_none: bool },
    /// No `__exit__`: the manager itself lives to the end of the block.
    KeptManager,
    /// `try: body finally: manager.__exit__()`.
    PlainExit { exit: ExitSelf },
    /// In a raising context, beside the plain `__exit__`, an
    /// `__exit__(self, err: E) -> Bool` takes the body's error and decides
    /// whether it is raised again. `error` names `E`, a struct.
    ErrorExit {
        exit: ExitSelf,
        error_exit: ExitSelf,
        error: String,
    },
}

/// How an `__exit__` takes its manager, whose last use it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExitSelf {
    Borrowed,
    /// A `var self` or a `deinit self`, which the manager is moved into.
    Consumed,
}

/// The compiler-private liveness anchor the desugar emits at the end of a
/// block: `_mojito_keep_alive(name)` keeps `name` alive to that point without
/// copying or moving it (the emitter lowers it to `lit.ownership_use`).
pub const KEEP_ALIVE_BUILTIN: &str = "_mojito_keep_alive";

/// The prefix of a desugar's hidden names.
const HIDDEN_PREFIX: &str = "$with";

/// Whether `name` is a binding the `with` desugar hides. The ownership markers
/// are spelled outside the bundled library over these alone, and an `except`
/// clause that binds one draws no warning.
pub(super) fn is_hidden_binding(name: &str) -> bool {
    name.starts_with(HIDDEN_PREFIX)
}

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
        self.in_suite(|this| this.check_stmt(&statements[0], ret, in_loop))?;
        let manager_ty = self.lookup(&manager).ok_or_else(|| {
            TypeError::InvariantViolation("with manager binding was not declared".to_string())
        })?;
        let form = self.context_manager_form(manager_ty)?;
        statements.extend(desugar_tail(item, body, synth, &manager, form));
        // A cleanup `try` passes its body's errors on at their unified type,
        // as upstream's `parseSingleWithStmt` finalizes its error slot.
        self.with_cleanup_tries.borrow_mut().extend(
            statements
                .iter()
                .filter(|statement| {
                    matches!(&statement.kind, StmtKind::Try { handlers, .. } if handlers.is_empty())
                })
                .map(|statement| statement.syntax_id),
        );
        for statement in &statements[1..] {
            self.in_suite(|this| this.check_stmt(statement, ret, in_loop))?;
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
        let exit_self = |sig: &MethodSig| match sig.self_convention {
            Some(ArgConvention::Var | ArgConvention::Deinit) => ExitSelf::Consumed,
            _ => ExitSelf::Borrowed,
        };
        let plain_exit = exits.iter().find(nullary).map(exit_self);
        let takes_error = |sig: &&MethodSig| {
            sig.has_self
                && !sig.required.is_empty()
                && sig.required[1..].iter().all(|required| !required)
        };
        // Upstream looks the overload up with an argument of any type, which
        // two that take an error both match, so neither is called.
        let mut taking_error = exits.iter().filter(takes_error);
        let error_exit = taking_error
            .next()
            .filter(|_| taking_error.next().is_none());
        if enter_consumes && !exits.is_empty() {
            return Err(TypeError::ContextManager(format!(
                "context manager of type '{}' defines a consuming __enter__ method as well as an __exit__ method; either remove 'var' from its '__enter__' method or remove the '__exit__' method",
                ty.display(self.printer())
            )));
        }
        if enter_consumes {
            return Ok(WithForm::ConsumingEnter {
                returns_none: enter.result_ty(self.ctx).isa::<NoneType>(self.ctx),
            });
        }
        match (plain_exit, error_exit) {
            (None, _) if exits.is_empty() => Ok(WithForm::KeptManager),
            (None, _) => Err(TypeError::BadCall {
                func: "__exit__".to_string(),
                reason: "missing required argument: 'err'".to_string(),
            }),
            (Some(exit), Some(sig)) if self.raising_allowed() => Ok(WithForm::ErrorExit {
                exit,
                error_exit: exit_self(sig),
                error: self.exit_error(sig)?,
            }),
            (Some(exit), _) => Ok(WithForm::PlainExit { exit }),
        }
    }

    /// The struct whose value `exit`, an `__exit__` that takes an error,
    /// takes, which the body's error converts to.
    fn exit_error(&self, exit: &MethodSig) -> Result<String, TypeError> {
        let ty = exit.value_ty(self.ctx, 0);
        ty.non_pointer_struct(self.ctx)
            .filter(|applied| applied.args.is_empty())
            .map(|applied| applied.symbol.clone())
            .ok_or_else(|| {
                TypeError::Unsupported(format!(
                    "a `with` whose `__exit__` takes an error of type '{}', which names a parameter or has an argument",
                    ty.display(self.printer())
                ))
            })
    }
}

/// The hidden name of the desugar's `role` binding, unique per statement.
fn hidden_name(synth: &Synth, role: &str) -> String {
    format!("{HIDDEN_PREFIX}{}_{role}", synth.parent().0)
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
    let bound = match (&item.var, &form) {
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
    let exit_call = |exit: ExitSelf, args: Vec<Expr>| {
        let receiver = synth.identifier(manager);
        synth.expr(ExprKind::MethodCall {
            object: Box::new(match exit {
                ExitSelf::Borrowed => receiver,
                ExitSelf::Consumed => synth.expr(ExprKind::Transfer(Box::new(receiver))),
            }),
            method: "__exit__".to_string(),
            args,
            kwargs: Vec::new(),
        })
    };
    let plain_exit = |exit| synth.stmt(StmtKind::Expr(exit_call(exit, Vec::new())));
    let protect = |body: Vec<Stmt>, finalbody: Vec<Stmt>| {
        synth.stmt(StmtKind::Try {
            body,
            handlers: Vec::new(),
            orelse: None,
            finalbody: Some(finalbody),
        })
    };

    match form {
        // No `__exit__`; the stand-in lives to the block end.
        WithForm::ConsumingEnter { .. } => match &bound {
            Some(name) => desugar.push(protect(body, vec![keep_alive(name)])),
            None => desugar.extend(body),
        },
        // No `__exit__`: the manager itself lives to the block end.
        WithForm::KeptManager => {
            desugar.push(protect(body, vec![keep_alive(manager)]));
        }
        WithForm::ErrorExit {
            exit,
            error_exit,
            error,
        } => {
            let stashed = StashedError::new(synth, error);
            desugar.extend(stashed.declarations(synth));
            let caught = stashed.caught(synth, body);
            let consulted = exit_call(error_exit, vec![synth.identifier(&stashed.value)]);
            let cleanup = synth.stmt(StmtKind::If {
                branches: vec![(
                    Condition::Expr(synth.identifier(&stashed.raised)),
                    vec![stashed.raise_unless(synth, consulted)],
                )],
                orelse: Some(vec![
                    stashed.mark(synth, OwnershipMark::Destroyed),
                    plain_exit(exit),
                ]),
            });
            desugar.push(protect(vec![caught], vec![cleanup]));
        }
        // `try: body finally: manager.__exit__()`.
        WithForm::PlainExit { exit } => desugar.push(protect(body, vec![plain_exit(exit)])),
    }
    desugar
}

/// The error a `with` body raised, kept for the `finally` that hands it to the
/// error-taking `__exit__`: whether there is one (upstream's `__with_exc__`),
/// and the error (`__with_exc_value__`).
///
/// The error's storage counts as initialized from its declaration, so that
/// every path into the `finally` agrees on it, and the mark of its end takes
/// that back where no error was stored.
struct StashedError {
    raised: String,
    value: String,
    /// The struct that is the error's type.
    ty: String,
}

/// An ownership marker over the stashed error's storage.
#[derive(Clone, Copy)]
enum OwnershipMark {
    Initialized,
    Destroyed,
}

impl StashedError {
    fn new(synth: &Synth, ty: String) -> Self {
        Self {
            raised: hidden_name(synth, "exc"),
            value: hidden_name(synth, "exc_value"),
            ty,
        }
    }

    /// `var raised = False`, then `var value: E`, marked initialized.
    fn declarations(&self, synth: &Synth) -> [Stmt; 3] {
        [
            synth.stmt(StmtKind::VarDecl {
                name: self.raised.clone(),
                ty: None,
                value: synth.expr(ExprKind::Bool(false)),
            }),
            synth.stmt(StmtKind::VarDecl {
                name: self.value.clone(),
                ty: Some(synth.identifier(&self.ty)),
                value: synth.expr(ExprKind::Uninitialized),
            }),
            self.mark(synth, OwnershipMark::Initialized),
        ]
    }

    /// `try: body except E as error: raised = True; value = error^`. An
    /// error of the body that does not convert to `E` is refused at the
    /// `try`.
    fn caught(&self, synth: &Synth, body: Vec<Stmt>) -> Stmt {
        let error = hidden_name(synth, "err");
        let moved = synth.expr(ExprKind::Transfer(Box::new(synth.identifier(&error))));
        let stash = vec![
            synth.stmt(StmtKind::Assign {
                name: self.raised.clone(),
                value: synth.expr(ExprKind::Bool(true)),
            }),
            self.mark(synth, OwnershipMark::Destroyed),
            synth.stmt(StmtKind::Assign {
                name: self.value.clone(),
                value: moved,
            }),
        ];
        synth.stmt(StmtKind::Try {
            body,
            handlers: vec![ExceptClause {
                head: ExceptHead::Typed {
                    ty: synth.identifier(&self.ty),
                    binding: Some(error),
                },
                body: stash,
                span: synth.span(),
            }],
            orelse: None,
            finalbody: None,
        })
    }

    /// `if swallowed: pass else: raise value^`.
    fn raise_unless(&self, synth: &Synth, swallowed: Expr) -> Stmt {
        let error = synth.expr(ExprKind::Transfer(Box::new(synth.identifier(&self.value))));
        synth.stmt(StmtKind::If {
            branches: vec![(Condition::Expr(swallowed), vec![synth.stmt(StmtKind::Pass)])],
            orelse: Some(vec![synth.stmt(StmtKind::Raise(error))]),
        })
    }

    /// The ownership marker `mark` over the error's storage.
    fn mark(&self, synth: &Synth, mark: OwnershipMark) -> Stmt {
        let place = synth.expr(ExprKind::Call {
            name: "__get_mvalue_as_litref".to_string(),
            param_args: Vec::new(),
            args: vec![synth.identifier(&self.value)],
            kwargs: Vec::new(),
        });
        let method = match mark {
            OwnershipMark::Initialized => mlir_op::MARK_INITIALIZED,
            OwnershipMark::Destroyed => mlir_op::MARK_DESTROYED,
        };
        synth.stmt(StmtKind::Expr(synth.expr(ExprKind::MethodCall {
            object: Box::new(synth.identifier("__mlir_op")),
            method: method.to_string(),
            args: vec![place],
            kwargs: Vec::new(),
        })))
    }
}
