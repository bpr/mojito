//! `try` statements: the routing of a body's raise sites to its `except`
//! clauses, as upstream's `parseTryStmt` routes them through its
//! `RaiseContext`.
//!
//! The clauses are processed in source order. A typed clause (`except T as
//! e:`, or `except NAME:` naming exactly one struct) takes every pending
//! site whose error converts implicitly to `T`
//! (`finalizeErrorSlotsForHandler`); a catch-all takes the rest, unified
//! (`finalizeErrorSlots`). A clause no site reaches warns, and a site no
//! clause takes is an error at the `try`. A `try` without `except` in a
//! raising context re-raises its body's errors, unified, as one site of
//! that context.

use super::with_stmt::is_hidden_binding;
use super::{AstType, Checker, RaiseSite, RaiseSiteKind, SourceSpan, Stmt, TypeError};
use mojito_ast::ast::{ExceptClause, ExceptHead, Expr, ExprKind};
use mojito_checked::checked::{CheckedRaiseRoute, HandlerFacts, TryHandling, Warning};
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
        // body's errors, or when it re-raises them into an enclosing raise
        // context: a handling `try` body's, or a raising function's.
        let reraises = handlers.is_empty() && self.raising_allowed();
        let collects = !handlers.is_empty() || reraises;
        if collects {
            self.open_try_raise_sites();
        }
        let body_result = self.check_scoped_block(body, ret, in_loop);
        let sites = if collects {
            self.take_try_raise_sites()
        } else {
            Vec::new()
        };
        body_result?;
        if reraises {
            self.reraise_try_errors(stmt, &sites)?;
        } else if !handlers.is_empty() {
            self.check_except_clauses(stmt, handlers, sites, ret, in_loop)?;
        }
        if let Some(body) = orelse {
            self.check_scoped_block(body, ret, in_loop)?;
        }
        if let Some(body) = finalbody {
            self.check_scoped_block(body, ret, in_loop)?;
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
        let mut handling = TryHandling::default();
        let mut warnings = Vec::new();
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
                warnings.push(Warning {
                    message: "unreachable 'except' clause".to_string(),
                    span: SourceSpan::new(stmt.module.clone(), clause.span),
                });
            }
            let handler = u32::try_from(index).map_err(|_| {
                TypeError::Unsupported("a 'try' with more 'except' clauses than fit".into())
            })?;
            for site in &matched {
                if !(handling.routes.iter())
                    .any(|route| route.raised.is_equal_canon(self.ctx, site.ty))
                {
                    handling.routes.push(CheckedRaiseRoute {
                        raised: site.ty,
                        handler,
                    });
                }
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
            self.push_scope();
            let result = self.check_handler(
                (name.as_deref(), error_ty, unreached),
                &clause.body,
                ret,
                in_loop,
            );
            self.pop_scope();
            let binding = result?;
            handling.handlers.push(HandlerFacts {
                name,
                binding,
                error_ty,
            });
        }
        if !several {
            handling.routes.clear();
        }
        let mut record = self.record_at(stmt.source_span());
        record.try_handling = Some(handling);
        record.statement_warnings = (!warnings.is_empty()).then_some(warnings);
        drop(record);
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

    /// Check one handler's body with the caught error bound to `name`, of
    /// the handler's type, returning the binding's owner. The binding of an
    /// `unreached` handler starts uninitialized.
    fn check_handler(
        &mut self,
        (name, error_ty, unreached): (Option<&str>, AstType, bool),
        body: &[Stmt],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<Option<OwnerId>, TypeError> {
        let binding = match name {
            Some(name) => {
                self.declare(name, error_ty)?;
                self.lookup_owner(name)
            }
            None => None,
        };
        if let Some(owner) = binding.filter(|_| unreached) {
            self.uninitialized.borrow_mut().insert(owner);
        }
        self.check_suite(body, ret, in_loop)?;
        Ok(binding)
    }

    /// Re-raise the errors `sites` of the body of `stmt`, a `try` without
    /// `except` in a raising context, as one site of that context: their
    /// unified type (`Error` when nothing raises), as upstream's
    /// `parseTryStmt` records its synthesized handler's raise. A `with`
    /// desugar's cleanup `try` re-raises only when its body raises.
    fn reraise_try_errors(&self, stmt: &Stmt, sites: &[RaiseSite]) -> Result<(), TypeError> {
        if sites.is_empty() && self.with_cleanup_tries.borrow().contains(&stmt.syntax_id) {
            return Ok(());
        }
        let unified = self.unify_try_errors(sites)?;
        self.record_at(stmt.source_span()).binding_ty = Some(unified);
        self.require_error_at(RaiseSiteKind::Reraise(stmt.source_span()), "'try'", unified)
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

    /// Split `pending` into the sites a typed handler of `ty` takes, each
    /// converted to `ty`, and the rest, as upstream's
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
                self.amending(|| self.convert_raise_site(&site, ty))?;
                matched.push(site);
            } else {
                rest.push(site);
            }
        }
        Ok((matched, rest))
    }
}
