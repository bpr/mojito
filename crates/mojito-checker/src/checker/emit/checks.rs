//! The rule that an expression is final when its own check ends, in a debug
//! build: a fact written to it after that stops the compiler, as upstream's
//! `emitExpr` returns a value no consumer writes back to.
//!
//! - An expression's check is the outermost recording one open on it
//!   ([`Checker::checking`]). A question about its type is no check of it.
//! - An operand that has no check of its own (a callee's name, a static
//!   receiver, a type operand) ends with the expression it is an operand of.
//! - A construction spelled again is a new construction, whose check opens
//!   again ([`Emitter::reopen`]).
//! - Only a write that is kept counts, and only one that changes a fact.
//!
//! The facts of [`WRITTEN_LATE`] are still written by the expression's
//! consumer, and are counted instead (`emit.late.…`, under `--timings`).
//!
//! What a consumer makes of a value, its conversion, its copy, or a borrow of
//! it, is no fact of it ([`ValueUse`]). Its consumer's statement records it, and
//! it is final when that statement ends.
//!
//! [`Checker::checking`]: crate::checker::Checker::checking

use super::Emitter;
use mojito_checked::ast_type::TableParam;
use mojito_checked::checked::NodeFacts;
use mojito_checked::emitted::{EmittedSlot, ValueUse};
use mojito_checked::fact_store::{FactMap, FactSet, ProbeMark};
use mojito_common::timing;
use mojito_common::token::SourceSpan;

/// The expressions under check, and those whose check has ended.
#[derive(Debug, Default)]
pub(super) struct Checks {
    /// Those under check, innermost last.
    open: Vec<SourceSpan>,
    ended: FactSet<SourceSpan>,
    /// The record each ended expression had before the first write to it since
    /// the last statement ended.
    late: FactMap<SourceSpan, Option<Box<NodeFacts>>>,
    /// The use each value had before the first write of it since the last
    /// statement ended, where its own statement had ended.
    late_uses: FactMap<SourceSpan, ValueUse>,
}

impl Checks {
    pub(super) const fn open_probe(&mut self) -> ChecksProbe {
        ChecksProbe {
            ended: self.ended.open_probe(),
            late: self.late.open_probe(),
            late_uses: self.late_uses.open_probe(),
        }
    }

    pub(super) fn roll_back(&mut self, mark: ChecksProbe) {
        self.ended.roll_back(mark.ended);
        self.late.roll_back(mark.late);
        self.late_uses.roll_back(mark.late_uses);
    }

    pub(super) fn keep_probed(&mut self) {
        self.ended.keep_probed();
        self.late.keep_probed();
        self.late_uses.keep_probed();
    }
}

/// The positions of [`Checks`] when a probe opened.
#[derive(Debug, Clone, Copy)]
pub(super) struct ChecksProbe {
    ended: ProbeMark,
    late: ProbeMark,
    late_uses: ProbeMark,
}

impl Emitter {
    /// Start a check of the expression at `at`, which [`Self::close_check`]
    /// ends. Checks nest.
    pub(in crate::checker) fn open_check(&mut self, at: SourceSpan) {
        self.checks.open.push(at);
    }

    /// End the innermost check. The expression is final, unless the check
    /// failed or is part of another check of the same expression.
    pub(in crate::checker) fn close_check(&mut self, succeeded: bool) {
        let at = (self.checks.open.pop()).expect("a check is closed where it was opened");
        if succeeded && !self.is_under_check(&at) {
            self.end_expression(at);
        }
    }

    /// Hold the construction at `at` as one not checked yet: it is spelled again.
    pub(in crate::checker) fn reopen(&mut self, at: &SourceSpan) {
        self.checks.ended.remove(at);
        self.checks.late.remove(at);
    }

    /// Read the value at `at` as the parameter value `constant`.
    pub(in crate::checker) fn read_as(&mut self, at: SourceSpan, constant: TableParam) {
        self.use_value(at).constant = Some(constant);
    }

    /// Load the value at `at` with no copy.
    pub(in crate::checker) fn load(&mut self, at: SourceSpan) {
        self.use_value(at).loaded = true;
    }

    /// The use of the value at `at`, created if absent: the write path.
    pub(in crate::checker) fn use_value(&mut self, at: SourceSpan) -> &mut ValueUse {
        self.note_used(&at);
        self.note_evaluated(&at);
        self.nodes.uses.entry(at).or_default()
    }

    /// The use of the value at `at` handed out for mutation; only an existing
    /// one counts as written.
    pub(in crate::checker) fn use_mut(&mut self, at: &SourceSpan) -> Option<&mut ValueUse> {
        if self.nodes.uses.contains_key(at) {
            self.note_used(at);
        }
        self.nodes.uses.get_mut(at)
    }

    /// Erase the use of the value at `at`, as its record is erased.
    pub(in crate::checker) fn forget_use(&mut self, at: &SourceSpan) {
        if self.nodes.uses.contains_key(at) {
            self.note_used(at);
            self.nodes.uses.remove(at);
        }
    }

    /// Note the record at `at` before a write, when the expression's check has
    /// ended.
    pub(super) fn note_written(&mut self, at: &SourceSpan) {
        if cfg!(debug_assertions)
            && self.checks.ended.contains(at)
            && !self.checks.late.contains_key(at)
        {
            let previous = self.get(at).cloned().map(Box::new);
            self.checks.late.insert(at.clone(), previous);
        }
    }

    /// Assert that the kept writes since the last statement ended left each
    /// expression whose check had ended the facts it had, but for those of
    /// [`WRITTEN_LATE`], and each ended statement its values' uses.
    pub(super) fn assert_final(&mut self) {
        if !cfg!(debug_assertions) || self.probes > 0 {
            return;
        }
        for (at, previous) in std::mem::take(&mut self.checks.late).into_inner() {
            // An evaluation erased the record of syntax no node holds.
            if self.get(&at).is_none() && !self.holds(&at) {
                continue;
            }
            let previous = previous.unwrap_or_default();
            let now = self.get(&at).unwrap_or(&NodeFacts::EMPTY);
            let changed = previous.changed(now, |fact| !is_written_late(fact));
            assert!(
                changed.is_empty(),
                "{} changed after its expression's check ended: {at:?}",
                changed.join(", "),
            );
            if timing::enabled() {
                for fact in previous.changed(now, is_written_late) {
                    timing::count_named(|| format!("emit.late.{fact}"), 1);
                }
            }
        }
        for (at, previous) in std::mem::take(&mut self.checks.late_uses).into_inner() {
            let changed = previous.changed(self.nodes.value_use(&at), |_| true);
            assert!(
                changed.is_empty(),
                "the use of a value changed after its statement's check ended: {}: {at:?}",
                changed.join(", "),
            );
        }
    }

    /// Hold the expression at `at` as final, and each of its operands that has
    /// no check of its own.
    fn end_expression(&mut self, at: SourceSpan) {
        let mut pending = vec![at];
        while let Some(at) = pending.pop() {
            if self.checks.ended.contains(&at) || self.is_under_check(&at) {
                continue;
            }
            if let Some(op) = self.nodes.expression(&at).and_then(|node| node.op.as_ref()) {
                pending.extend(
                    op.operands()
                        .iter()
                        .filter_map(|operand| self.nodes.expressions.get(operand.0 as usize))
                        .map(|operand| operand.at.clone()),
                );
            }
            self.checks.ended.insert(at);
        }
    }

    fn is_under_check(&self, at: &SourceSpan) -> bool {
        self.checks.open.contains(at)
    }

    /// Note the use of the value at `at` before a write, when its statement's
    /// check has ended.
    fn note_used(&mut self, at: &SourceSpan) {
        let ended = |slot: &EmittedSlot| self.is_late(*slot) || self.sealed.contains(slot);
        if cfg!(debug_assertions)
            && self.nodes.index.get(at).is_some_and(ended)
            && !self.checks.late_uses.contains_key(at)
        {
            let previous = self.nodes.value_use(at).clone();
            self.checks.late_uses.insert(at.clone(), previous);
        }
    }
}

/// Whether an expression's consumer still writes `fact` to it.
fn is_written_late(fact: &str) -> bool {
    WRITTEN_LATE.iter().any(|facts| facts.contains(&fact))
}

/// The facts an expression's consumer still writes to it, a row per entry of
/// the roadmap's `waist-w9b` track that ends them.
const WRITTEN_LATE: [&[&str]; 5] = [
    // R3606: a place learns from its consumer how it is read.
    &[
        "binding_ty",
        "interior_invalidations",
        "interior_reference",
        "place_ty",
        "reference_result",
    ],
    // R3607: a call's operands take facts from the call.
    &[
        "borrowed_read_call_place",
        "call_place_use",
        "consumed_receiver",
        "declared_result",
        "effects",
        "generic_instantiation",
        "indirect_result",
        "overload_target",
        "pack_borrowed_temporary",
        "read_place_receiver",
        "read_temporary_argument",
        "register_passable_consume",
        "register_passable_read",
        "selected_call",
    ],
    // R3608: a method call's receiver takes facts from the call.
    &[
        "call_capture_accesses",
        "implicitly_copied_consuming_receiver",
        "method_instantiation",
    ],
    // R3609: an operator, a subscript, or a condition is completed after its check.
    &[
        "augmented_in_place",
        "comptime_condition",
        "instance_assertions",
        "iteration_protocol",
        "operation",
        "setter_value_keyword",
        "subscript_store",
        "subscript_write_back",
        "truthiness_call",
        "truthiness_condition",
    ],
    // R3610: a construction or a display is completed by its consumer.
    &[
        "display_construction",
        "spelled_construction",
        "tuple_unpack_plan",
    ],
];
