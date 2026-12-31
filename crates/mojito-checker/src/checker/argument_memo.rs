//! Typing a call's arguments once while its overloads are ranked, as
//! upstream's parser emits each argument once and ranks the candidates
//! over the typed values: without it, every candidate of a construction
//! re-types the whole argument subtree, and a nest of numeric
//! constructions (`Int(Int(Int(1)))`) costs the candidates' count raised
//! to its depth. An overload set probes each candidate, which forgets the
//! entries typed under it, so its nested calls are typed before the probes
//! open ([`Checker::type_shared_arguments`]).
//! A field projection, a call, and a tuple or list display open the memo
//! too ([`Checker::infer`]), so the operand each of their consumers asks
//! for is typed once.
//!
//! The construction the checker spells for a display or initializer list
//! takes an identity derived from the sugar's whatever type it constructs,
//! and each candidate spells it at its own parameter, as upstream converts
//! a literal at each candidate's parameter type: its entry is keyed by the
//! callee it names as well, so one candidate's construction (`Int(5, 6,
//! __list_literal__=None)` under `*ts: Int`) is never another's (`Count(…)`
//! under `elements: Count`), and a respelling forgets the entries the
//! previous spelling left ([`Checker::forget_memoized`]).

use super::Checker;
use mojito_ast::ast::{Expr, ExprKind};
use mojito_checked::ast_type::AstType;
use mojito_common::error::TypeError;
use mojito_common::token::SourceSpan;
use pliron::r#type::TypeHandle;
use std::collections::HashMap;

/// The context-free types of the expressions typed while an overload set
/// is ranked, by expression and by the positions the check stood in.
#[derive(Default)]
pub(super) struct ArgumentMemo {
    /// How many rankings are open; the memo is empty at zero.
    depth: usize,
    entries: HashMap<MemoKey, Result<AstType, TypeError>>,
    /// The keys in the order they were typed, so a probe forgets the
    /// entries typed under it along with the facts it undoes. A key
    /// forgotten before then leaves its place, which a probe's mark counts.
    log: Vec<Option<MemoKey>>,
}

impl Checker<'_> {
    /// Run `rank` with the memo open: an expression typed twice within it,
    /// in the same positions, is typed once.
    pub(super) fn with_argument_memo<R>(&self, rank: impl FnOnce() -> R) -> R {
        self.argument_memo.borrow_mut().depth += 1;
        let result = rank();
        let mut memo = self.argument_memo.borrow_mut();
        memo.depth -= 1;
        if memo.depth == 0 {
            memo.entries.clear();
            memo.log.clear();
        }
        result
    }

    /// `expr`'s memoized type, or `infer` run and memoized while a ranking
    /// is open.
    pub(super) fn memoized_infer(
        &self,
        expr: &Expr,
        infer: impl FnOnce() -> Result<AstType, TypeError>,
    ) -> Result<AstType, TypeError> {
        if self.argument_memo.borrow().depth == 0 {
            return infer();
        }
        let key = self.memo_key(expr);
        if let Some(typed) = self.argument_memo.borrow().entries.get(&key) {
            return typed.clone();
        }
        let typed = infer();
        let mut memo = self.argument_memo.borrow_mut();
        if memo.depth > 0 && memo.entries.insert(key.clone(), typed.clone()).is_none() {
            memo.log.push(Some(key));
        }
        typed
    }

    /// Forget every entry typed at `span`, whose record a respelling of the
    /// construction there clears.
    pub(super) fn forget_memoized(&self, span: &SourceSpan) {
        let mut memo = self.argument_memo.borrow_mut();
        memo.entries.retain(|key, _| key.span != *span);
        for logged in &mut memo.log {
            if logged.as_ref().is_some_and(|key| key.span == *span) {
                *logged = None;
            }
        }
    }

    /// The memo's position when a probe opens.
    pub(super) fn argument_memo_mark(&self) -> usize {
        self.argument_memo.borrow().log.len()
    }

    /// Forget every entry typed since `mark`, whose facts the probe undid.
    pub(super) fn roll_back_argument_memo(&self, mark: usize) {
        let mut memo = self.argument_memo.borrow_mut();
        if mark < memo.log.len() {
            for key in memo.log.split_off(mark).into_iter().flatten() {
                memo.entries.remove(&key);
            }
        }
    }

    fn memo_key(&self, expr: &Expr) -> MemoKey {
        let span = expr.source_span();
        let spelled = match &expr.kind {
            ExprKind::Call { name, .. } if expr.syntax_id.derivation().is_some() => Some((
                name.clone(),
                self.spelled_instances
                    .borrow()
                    .get(&span)
                    .map(|instance| instance.0),
            )),
            _ => None,
        };
        MemoKey {
            span,
            spelled,
            comptime_positions: self.comptime_positions.get(),
            lifting_positions: self.lifting_positions.get(),
            probing_literal: self.probing_literal.get(),
            instance_inferences: self.instance_inferences.borrow().len(),
        }
    }
}

/// An expression and the positions that change how it types.
#[derive(Clone, PartialEq, Eq, Hash)]
struct MemoKey {
    span: SourceSpan,
    /// The callee a construction spelled for a sugar names, and the
    /// instance it is bound to.
    spelled: Option<(String, Option<TypeHandle>)>,
    comptime_positions: usize,
    lifting_positions: usize,
    probing_literal: bool,
    instance_inferences: usize,
}
