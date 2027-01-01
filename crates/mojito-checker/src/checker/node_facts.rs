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
use mojito_ast::ast::InfixOp;
use mojito_checked::checked::{
    AddressOp, CheckedConstruction, DecidedOp, MlirOpKind, NodeFacts, VariantOp,
};
use mojito_common::token::SourceSpan;
use std::cell::RefMut;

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

    /// Run `amend`, whose records may belong to a statement whose check has
    /// ended ([`super::emit::Emitter::end_statement`]): a raise converted to
    /// its handler's type once the clauses are known (R3879 ends that), and the
    /// plan of a `case` condition, which the value its anchor declares holds
    /// (R3880).
    pub(super) fn amending<R>(&self, amend: impl FnOnce() -> R) -> R {
        self.emitter.borrow_mut().open_amendment();
        let result = amend();
        self.emitter.borrow_mut().close_amendment();
        result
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
    pub(super) fn reads_parameter_member(&self, expr: &mojito_ast::ast::Expr) -> bool {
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
}
