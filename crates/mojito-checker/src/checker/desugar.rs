//! Statements the checker desugars into ordinary statements: a `with`
//! statement (`with_stmt.rs`), a sequence destructuring assignment
//! (`destructure.rs`), and a destructuring loop target (`destructure.rs`).
//! Each desugar is checked in place, recorded by its statement (a loop
//! target's by the target), and the seal splices its statements' nodes in the
//! desugared statement's place, so the emitter, the ops, and the backends see only
//! the ordinary statements. A loop target's desugar names the hidden binder
//! the loop binds instead: a `for` statement starts its body with the
//! target's statements, and a comprehension clause holds them as its
//! `target`, which the emitter builds at the start of the clause's loop. [`Synth`]
//! builds the synthesized nodes, for these desugars and for `match`'s
//! commands.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{DestructureTarget, DestructureTargetKind};
use mojito_ast::visit::MutVisitor;
use mojito_common::literal::IntLiteral;
use mojito_common::token::SyntaxId;

/// A checked statement's desugar: the statements that replace it.
#[derive(Debug, Clone)]
pub(super) struct StatementDesugar {
    pub(super) statements: Vec<Stmt>,
    /// A loop or comprehension target's desugar: the loop binds `binder`,
    /// and `statements` run first in each iteration.
    pub(super) binder: Option<String>,
}

/// A node factory for syntax the check synthesizes on behalf of statement
/// `parent`: every node carries the statement's span and module and the
/// next identity derived from the statement's own ([`SyntaxId::derived`]),
/// so building the desugar again yields the same occurrences and its facts
/// are its own.
pub(super) struct Synth {
    span: mojito_common::token::Span,
    module: Option<String>,
    source: Option<String>,
    parent: SyntaxId,
    next: std::cell::Cell<u32>,
}

impl Synth {
    /// The factory for the nodes the check synthesizes for `stmt`, their
    /// expressions sourced as `source`.
    pub(super) fn for_statement(stmt: &Stmt, source: Option<String>) -> Self {
        Self {
            span: stmt.span,
            module: stmt.module.clone(),
            source,
            parent: stmt.syntax_id,
            next: std::cell::Cell::new(0),
        }
    }

    /// The factory for the nodes the check synthesizes for the `case`
    /// condition whose pattern is `pattern`, their expressions sourced as
    /// `source`.
    pub(super) fn for_pattern(
        pattern: &mojito_ast::ast::MatchPattern,
        source: Option<String>,
    ) -> Self {
        Self {
            span: pattern.span,
            module: pattern.source.clone(),
            source,
            parent: pattern.syntax_id,
            next: std::cell::Cell::new(0),
        }
    }

    /// The factory for the nodes the check synthesizes for the loop target
    /// `target`, their expressions sourced as `source`.
    pub(super) fn for_target(target: &DestructureTarget, source: Option<String>) -> Self {
        Self {
            span: target.span,
            module: target.source.clone(),
            source,
            parent: target.syntax_id,
            next: std::cell::Cell::new(0),
        }
    }

    /// The statement's own identity, which hidden names derive from.
    pub(super) const fn parent(&self) -> SyntaxId {
        self.parent
    }

    /// The span every node it builds carries.
    pub(super) const fn span(&self) -> mojito_common::token::Span {
        self.span
    }

    pub(super) fn stmt(&self, kind: StmtKind) -> Stmt {
        let mut statement = Stmt::new(kind, self.span);
        statement.module.clone_from(&self.module);
        statement.syntax_id = self.identity();
        statement
    }

    pub(super) fn expr(&self, kind: ExprKind) -> Expr {
        let mut expression = Expr::new(kind, self.span);
        expression.source.clone_from(&self.source);
        expression.syntax_id = self.identity();
        expression
    }

    pub(super) fn target(&self, kind: DestructureTargetKind) -> DestructureTarget {
        let mut target = DestructureTarget::new(kind, self.span);
        target.source.clone_from(&self.module);
        target.syntax_id = self.identity();
        target
    }

    pub(super) fn identifier(&self, name: &str) -> Expr {
        self.expr(ExprKind::Identifier(name.to_string()))
    }

    pub(super) fn int(&self, value: usize) -> Expr {
        self.expr(ExprKind::Int(IntLiteral::from(
            u64::try_from(value).unwrap_or(u64::MAX),
        )))
    }

    /// A copy of `expr` each of whose nodes is a fresh occurrence of this
    /// factory, at its own source location, so that the copy's facts are
    /// its own.
    pub(super) fn refresh(&self, expr: &Expr) -> Expr {
        struct Refresh<'s>(&'s Synth);

        impl MutVisitor for Refresh<'_> {
            fn visit_expr_mut(&mut self, expr: &mut Expr) {
                expr.syntax_id = self.0.identity();
            }
        }

        let mut copy = expr.clone();
        mojito_ast::visit::walk_expr_mut(&mut Refresh(self), &mut copy);
        copy
    }

    fn identity(&self) -> SyntaxId {
        let ordinal = self.next.get();
        self.next.set(ordinal + 1);
        SyntaxId::derived(self.parent, ordinal)
    }
}
