//! The check's facts at an occurrence, held in the occurrence's one
//! [`NodeFacts`] record on the node the emitter allocated for it (or its
//! pending record until a node holds it), as upstream sets each decided
//! fact as an attribute on the occurrence's op.
//!
//! Every write goes through the emitter, which journals it, so a probe's
//! records are undone as any other fact store's entries are. Syntax typed only to evaluate it is typed
//! inside [`Checker::evaluating`], which erases its records afterwards.

use super::Checker;
use super::emit::EvaluationMark;
use mojito_ast::ast::{Expr, InfixOp};
use mojito_checked::ast_type::AstType;
use mojito_checked::checked::{
    AddressOp, CheckedConstruction, DecidedOp, MlirOpKind, NodeFacts, VariantOp,
};
use mojito_checked::emitted::ValueUse;
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::param::ParamKey;
use std::cell::{Ref, RefMut};

/// An open evaluation: where the emitter's evaluated records and the
/// typing memos stood when it opened.
#[derive(Debug, Clone, Copy)]
#[must_use = "an open evaluation is closed by `Checker::close_evaluation`"]
pub(super) struct Evaluation {
    emitted: EvaluationMark,
    memo: usize,
    objects: usize,
}

impl Checker<'_> {
    /// Run `check`, a check of `expression` that records what it decides. The
    /// expression is final once it succeeds, unless it is part of another check
    /// of the same expression, as upstream's `emitExpr` returns a value its
    /// consumer does not write back to: a debug build stops on a later write
    /// (`emit/checks.rs`).
    pub(super) fn checking<T, E>(
        &self,
        expression: &Expr,
        check: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        self.open_check(expression);
        let result = check();
        self.close_check(result.is_ok());
        result
    }

    /// [`Self::checking`] for a check that needs the checker mutably.
    pub(super) fn checking_mut<T, E>(
        &mut self,
        expression: &Expr,
        check: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        self.open_check(expression);
        let result = check(self);
        self.close_check(result.is_ok());
        result
    }

    /// Run `evaluate`, typing syntax only to evaluate it, then erase every
    /// record it created on syntax no node holds, as upstream's parameter
    /// evaluator emits speculatively and erases the ops it folded into an
    /// attribute. The typing memos are rolled back too, so no later typing
    /// of the same syntax reads a memo whose records are gone.
    pub(super) fn evaluating<R>(&self, evaluate: impl FnOnce() -> R) -> R {
        let evaluation = self.open_evaluation();
        let result = evaluate();
        self.close_evaluation(evaluation);
        result
    }

    /// Start an evaluation [`Self::evaluating`] would run, for a site that
    /// types its syntax with the checker borrowed mutably; every typing
    /// until [`Self::close_evaluation`] closes it is erased as
    /// [`Self::evaluating`]'s is.
    pub(super) fn open_evaluation(&self) -> Evaluation {
        Evaluation {
            emitted: self.emitter.borrow_mut().open_evaluation(),
            memo: self.argument_memo_mark(),
            objects: self.member_object_mark(),
        }
    }

    /// End the evaluation `evaluation` opened, erasing its records and
    /// rolling back its typing memos.
    pub(super) fn close_evaluation(&self, evaluation: Evaluation) {
        self.roll_back_argument_memo(evaluation.memo);
        self.roll_back_member_objects(evaluation.objects);
        self.emitter
            .borrow_mut()
            .close_evaluation(evaluation.emitted);
    }

    /// The record at `span`, created if absent: the write path.
    pub(super) fn record_at(&self, span: SourceSpan) -> RefMut<'_, NodeFacts> {
        RefMut::map(self.emitter.borrow_mut(), |emitter| emitter.record(span))
    }

    /// Record that the occurrence at `span` is the builtin MLIR op `op`,
    /// which the seal installs in place of its syntax op
    /// ([`DecidedOp::Mlir`]). It is the occurrence's one operation record.
    pub(super) fn record_mlir_op(&self, span: SourceSpan, op: MlirOpKind) {
        self.record_decided_op(span, DecidedOp::Mlir(op));
    }

    /// Whether the check decided `expr` is a parameter read through a value
    /// or a type, its object kept as the op's operand
    /// ([`MlirOpKind::ParamMember`], [`MlirOpKind::DtypeConstant`]).
    pub(super) fn reads_parameter_member(&self, expr: &Expr) -> bool {
        self.has_fact(&expr.source_span(), |facts| {
            matches!(
                facts.operation.as_deref(),
                Some(DecidedOp::Mlir(
                    MlirOpKind::ParamMember { .. } | MlirOpKind::DtypeConstant { .. }
                ))
            )
        })
    }

    /// Record that the occurrence at `span` is the address or storage
    /// builtin `op`, which the seal installs in place of its syntax op
    /// ([`DecidedOp::Address`]). It is the occurrence's one operation
    /// record.
    pub(super) fn record_address_op(&self, span: SourceSpan, op: AddressOp) {
        self.record_decided_op(span, DecidedOp::Address(op));
    }

    /// Record that the occurrence at `span` is the variant storage op
    /// `op`, which the seal installs in place of its syntax op
    /// ([`DecidedOp::Variant`]). It is the occurrence's one operation
    /// record.
    pub(super) fn record_variant_op(&self, span: SourceSpan, op: VariantOp) {
        self.record_decided_op(span, DecidedOp::Variant(op));
    }

    /// Record that the operator at `span` is answered by its right
    /// operand's reflected dunder of `op`, which the seal installs in place
    /// of the operator ([`DecidedOp::Reflected`]). The operator's other
    /// records stand: a parameter read over it still replaces it, and one
    /// recorded first stands ([`DecidedOp::ParamConstant`]).
    pub(super) fn record_reflected_operator(&self, span: SourceSpan, op: InfixOp) {
        let mut record = self.record_at(span);
        if record.param_constant().is_none() {
            record.operation = Some(Box::new(DecidedOp::Reflected(op)));
        }
    }

    /// Whether the check decided the operator at `span` is answered by its
    /// right operand's reflected dunder ([`DecidedOp::Reflected`]).
    pub(super) fn is_reflected_operator(&self, span: &SourceSpan) -> bool {
        self.has_fact(span, |facts| {
            matches!(facts.operation.as_deref(), Some(DecidedOp::Reflected(_)))
        })
    }

    /// Whether the check decided the occurrence at `span` is a variant
    /// payload's place (`v[Int]`, `storage.unsafe_get[T]()`).
    pub(super) fn is_variant_payload(&self, span: &SourceSpan) -> bool {
        self.has_fact(span, |facts| {
            matches!(
                facts.operation.as_deref(),
                Some(DecidedOp::Variant(
                    VariantOp::Project { .. } | VariantOp::Get { .. }
                ))
            )
        })
    }

    /// The address builtin the check decided the occurrence at `span` is.
    pub(super) fn address_op(&self, span: &SourceSpan) -> Option<AddressOp> {
        self.fact(span, |facts| match facts.operation.as_deref() {
            Some(DecidedOp::Address(op)) => Some(op),
            _ => None,
        })
    }

    /// Read the value at `span` as the parameter value `constant`, which the
    /// seal makes the outermost constant over the expression
    /// ([`ValueUse::constant`](mojito_checked::emitted::ValueUse::constant)).
    pub(super) fn record_read_as(&self, span: SourceSpan, constant: ParamKey) {
        self.emitter.borrow_mut().read_as(span, constant.into());
    }

    /// The type of the value at `span`, a spelled sugar's its construction's.
    pub(super) fn type_at(&self, span: &SourceSpan) -> Option<AstType> {
        self.emitter.borrow().type_at(span)
    }

    /// What the consumer of the value at `span` makes of it. The emitter stays
    /// borrowed while the answer lives: nothing may record meanwhile.
    pub(super) fn value_use(&self, span: &SourceSpan) -> Ref<'_, ValueUse> {
        Ref::map(self.emitter.borrow(), |emitter| {
            emitter.nodes().value_use(span)
        })
    }

    /// What the consumer of the value at `span` makes of it, created if absent:
    /// the write path of a conversion, a copy, or a borrow.
    pub(super) fn use_at(&self, span: SourceSpan) -> RefMut<'_, ValueUse> {
        RefMut::map(self.emitter.borrow_mut(), |emitter| emitter.use_value(span))
    }

    /// [`Self::use_at`] where a consumer recorded one, to clear or settle what
    /// it holds.
    pub(super) fn use_mut(&self, span: &SourceSpan) -> Option<RefMut<'_, ValueUse>> {
        RefMut::filter_map(self.emitter.borrow_mut(), |emitter| emitter.use_mut(span)).ok()
    }

    /// One fact recorded at `span`, copied out.
    pub(super) fn fact<T: Clone>(
        &self,
        span: &SourceSpan,
        field: impl FnOnce(&NodeFacts) -> Option<&T>,
    ) -> Option<T> {
        self.emitter.borrow().get(span).and_then(field).cloned()
    }

    /// Whether the record at `span` satisfies `holds`; no record holds
    /// nothing.
    pub(super) fn has_fact(
        &self,
        span: &SourceSpan,
        holds: impl FnOnce(&NodeFacts) -> bool,
    ) -> bool {
        self.emitter.borrow().get(span).is_some_and(holds)
    }

    /// Take one fact out of the record at `span`, as upstream removes an
    /// attribute; a span with no record is left without one.
    pub(super) fn clear_fact<T>(
        &self,
        span: &SourceSpan,
        take: impl FnOnce(&mut NodeFacts) -> Option<T>,
    ) -> Option<T> {
        self.emitter.borrow_mut().get_mut(span).and_then(take)
    }

    /// Clear one flag of the record at `span`, returning whether it was set.
    pub(super) fn clear_flag(
        &self,
        span: &SourceSpan,
        flag: impl FnOnce(&mut NodeFacts) -> &mut bool,
    ) -> bool {
        self.emitter
            .borrow_mut()
            .get_mut(span)
            .is_some_and(|facts| std::mem::take(flag(facts)))
    }

    /// Record `construction` as what the construction at `span` builds
    /// and the initializer it builds it through, its one operation record,
    /// replacing any recorded before.
    pub(super) fn record_construction(&self, span: SourceSpan, construction: CheckedConstruction) {
        let mut record = self.record_at(span);
        record.clear_operation_record();
        record.spelled_construction = None;
        record.construction = Some(Box::new(construction));
    }

    /// Record `op` as the op the occurrence at `span` is, its one
    /// operation record, replacing any recorded before.
    fn record_decided_op(&self, span: SourceSpan, op: DecidedOp) {
        let mut record = self.record_at(span);
        record.construction = None;
        record.spelled_construction = None;
        record.operation = Some(Box::new(op));
    }

    fn open_check(&self, expression: &Expr) {
        if cfg!(debug_assertions) {
            let at = expression.source_span();
            self.emitter.borrow_mut().open_check(at);
        }
    }

    fn close_check(&self, succeeded: bool) {
        if cfg!(debug_assertions) {
            self.emitter.borrow_mut().close_check(succeeded);
        }
    }
}
