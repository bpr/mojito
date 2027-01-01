//! `try` statements: the routing of a body's raise sites to its `except`
//! clauses, as upstream's `parseTryStmt` routes them through its
//! `RaiseContext`.
//!
//! The clauses are processed in source order. A typed clause (`except T as
//! e:`, or `except NAME:` naming exactly one struct) takes every pending
//! site whose error converts implicitly to `T`
//! (`finalizeErrorSlotsForHandler`); a catch-all takes the rest, unified
//! (`finalizeErrorSlots`). A clause no site reaches warns, and a site no
//! clause takes is an error at the `try`. Each clause lists the types of the
//! raises it takes with their conversions ([`CheckedRaise`]), so nothing of a
//! raise changes once its statement has ended.
//!
//! A `try` without `except` in a context that can raise passes each error of
//! its body on with its own type, one handler for each
//! (`emitErrorForwardingHandlers`). The cleanup `try` of a `with` unifies them
//! first, as `parseSingleWithStmt` does.

use super::with_stmt::is_hidden_binding;
use super::{AstType, Checker, RaiseSite, SourceSpan, Stmt, TypeError};
use mojito_ast::ast::{ExceptClause, ExceptHead, Expr, ExprKind};
use mojito_checked::checked::{CheckedForward, CheckedRaise, HandlerFacts, TryHandling, Warning};
use mojito_checked::steps::Suite;
use mojito_dialect::lit::origin::OwnerId;

impl Checker<'_> {
    /// Check `try: body` with its `except` clauses `handlers`, its `else`,
    /// and its `finally`.
    pub(super) fn check_try(
        &mut self,
        stmt: &Stmt,
        body: &[Stmt],
        handlers: &[ExceptClause],
        (orelse, finalbody): (Option<&[Stmt]>, Option<&[Stmt]>),
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        // Upstream gives a `try` its own raise context when it handles its
        // body's errors, or when it passes them on into an enclosing raise
        // context: a handling `try` body's, or a raising function's.
        let forwards = handlers.is_empty() && self.raising_allowed();
        let collects = !handlers.is_empty() || forwards;
        if collects {
            self.open_try_raise_sites();
        }
        let body_result = self.check_scoped_block(Suite::Body, body, ret, in_loop);
        let sites = if collects {
            self.take_try_raise_sites()
        } else {
            Vec::new()
        };
        body_result?;
        if forwards {
            self.forward_try_errors(stmt, &sites)?;
        } else if !handlers.is_empty() {
            self.check_except_clauses(stmt, handlers, sites, ret, in_loop)?;
        }
        if let Some(body) = orelse {
            self.check_scoped_block(Suite::Else, body, ret, in_loop)?;
        }
        if let Some(body) = finalbody {
            self.check_scoped_block(Suite::Finally, body, ret, in_loop)?;
        }
        Ok(())
    }

    /// Route `sites` to `handlers` in source order, then check each
    /// handler's body with its binding declared.
    fn check_except_clauses(
        &mut self,
        stmt: &Stmt,
        handlers: &[ExceptClause],
        sites: Vec<RaiseSite>,
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let several = handlers.len() > 1;
        let body_raises = !sites.is_empty();
        let mut pending = sites;
        {
            let mut facts = self.record_at(stmt.source_span());
            facts.try_handling = Some(TryHandling::default());
            facts.statement_warnings = None;
        }
        for (index, clause) in handlers.iter().enumerate() {
            let filter = self.except_filter(&clause.head)?;
            let (matched, error_ty) = if let Some(ty) = &filter {
                let (matched, rest) = self.route_typed_handler(pending, *ty)?;
                pending = rest;
                (matched, *ty)
            } else {
                let matched = std::mem::take(&mut pending);
                let unified = self.unify_try_errors(&matched)?;
                (matched, unified)
            };
            // The clause a `with` desugar stashes its body's error in takes
            // every site, as upstream's `RaiseContext` over a declared slot.
            let hidden = matches!(
                &clause.head,
                ExceptHead::Typed { binding: Some(name), .. } if is_hidden_binding(name)
            );
            if let Some(site) = pending.first().filter(|_| hidden) {
                return Err(TypeError::TypeMismatch {
                    context: "the error '__exit__' takes".to_string(),
                    expected: error_ty.display(self.printer()).to_string(),
                    found: site.ty.display(self.printer()).to_string(),
                });
            }
            if matched.is_empty() && (filter.is_some() || several) && !hidden {
                self.record_at(stmt.source_span())
                    .statement_warnings
                    .get_or_insert_default()
                    .push(Warning {
                        message: "unreachable 'except' clause".to_string(),
                        span: SourceSpan::new(stmt.module.clone(), clause.span),
                    });
            }
            let name = match &clause.head {
                ExceptHead::CatchAll(name) | ExceptHead::Typed { binding: name, .. } => {
                    name.clone()
                }
                ExceptHead::Name(name) => filter.is_none().then(|| name.clone()),
            };
            // A handler no raise reaches, beside one that one does, binds
            // an error never stored: reading it is a read of an
            // uninitialized value, as upstream's `CheckLifetimes` finds.
            let unreached = matched.is_empty() && body_raises;
            let raises = self.caught_raises(&matched, error_ty)?;
            self.push_scope();
            let result = self
                .declare_caught(name.as_deref(), error_ty, unreached)
                .and_then(|binding| {
                    self.record_at(stmt.source_span())
                        .try_handling
                        .get_or_insert_default()
                        .handlers
                        .push(HandlerFacts {
                            name,
                            binding,
                            error_ty,
                            raises,
                        });
                    self.check_suite(Suite::Handler(index), &clause.body, ret, in_loop)
                });
            self.pop_scope();
            result?;
        }
        if !pending.is_empty() {
            let mut types: Vec<String> = Vec::new();
            for site in &pending {
                let ty = site.ty.display(self.printer()).to_string();
                if !types.contains(&ty) {
                    types.push(ty);
                }
            }
            return Err(TypeError::UnhandledTryErrors { types });
        }
        Ok(())
    }

    /// Declare the caught error of a handler's scope as `name`, of the
    /// handler's type, returning the binding's owner. The binding of an
    /// `unreached` handler starts uninitialized.
    fn declare_caught(
        &mut self,
        name: Option<&str>,
        error_ty: AstType,
        unreached: bool,
    ) -> Result<Option<OwnerId>, TypeError> {
        let Some(name) = name else {
            return Ok(None);
        };
        self.declare(name, error_ty)?;
        let binding = self.lookup_owner(name);
        if let Some(owner) = binding.filter(|_| unreached) {
            self.uninitialized.borrow_mut().insert(owner);
        }
        Ok(binding)
    }

    /// Pass the errors `sites` of the body of `stmt`, a `try` without
    /// `except`, on to the context it stands in, each type through a handler
    /// of its own. A `with`'s cleanup `try` passes them on unified.
    fn forward_try_errors(&self, stmt: &Stmt, sites: &[RaiseSite]) -> Result<(), TypeError> {
        let unifies = self.with_cleanup_tries.borrow().contains(&stmt.syntax_id);
        let types = if unifies && !sites.is_empty() {
            vec![self.unify_try_errors(sites)?]
        } else {
            self.raised_types(sites)
        };
        let forwards = types
            .into_iter()
            .map(|error_ty| {
                let raises = if unifies {
                    self.caught_raises(sites, error_ty)?
                } else {
                    vec![CheckedRaise {
                        raised: error_ty,
                        conversion: None,
                    }]
                };
                let conversion = self.raise_into_context(None, "'try'", error_ty)?;
                Ok(CheckedForward {
                    error_ty,
                    raises,
                    conversion: conversion.map(Box::new),
                })
            })
            .collect::<Result<_, TypeError>>()?;
        self.record_at(stmt.source_span()).try_handling = Some(TryHandling {
            handlers: Vec::new(),
            forwards,
        });
        Ok(())
    }

    /// The type an `except` clause's head filters by, or `None` for a
    /// catch-all: a typed clause's spelled type, or the struct a bare
    /// `except NAME:` names when `NAME` names exactly one struct
    /// declaration (not a local, a `comptime` alias, or a trait), as
    /// upstream's `lookupAndResolveDecl` finds one `StructASTDecl`.
    fn except_filter(&self, head: &ExceptHead) -> Result<Option<AstType>, TypeError> {
        match head {
            ExceptHead::CatchAll(_) => Ok(None),
            ExceptHead::Typed { ty, .. } => self.annotation_type(ty).map(Some),
            ExceptHead::Name(name) => {
                let names_struct = !self.binds(name)
                    && self.local_comptime_value(name).is_none()
                    && !self.comptime_aliases.contains_key(name)
                    && self.structs.contains_key(name);
                if !names_struct {
                    return Ok(None);
                }
                let reference = Expr::new(ExprKind::Identifier(name.clone()), (0, 0));
                self.annotation_type(&reference).map(Some)
            }
        }
    }

    /// Split `pending` into the sites a typed handler of `ty` takes and the
    /// rest, as upstream's
    /// `finalizeErrorSlotsForHandler` splits them by
    /// `canImplicitlyConvertToType`.
    fn route_typed_handler(
        &self,
        pending: Vec<RaiseSite>,
        ty: AstType,
    ) -> Result<(Vec<RaiseSite>, Vec<RaiseSite>), TypeError> {
        let mut matched = Vec::new();
        let mut rest = Vec::new();
        for site in pending {
            if site.ty.is_equal_canon(self.ctx, ty) || self.converts_implicitly(site.ty, ty)? {
                matched.push(site);
            } else {
                rest.push(site);
            }
        }
        Ok((matched, rest))
    }
}
