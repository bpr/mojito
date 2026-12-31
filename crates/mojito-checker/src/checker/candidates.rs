//! Selecting one of a method's or an initializer's overload candidates, as
//! upstream's `OverloadSet` does: the arguments are typed once, each
//! candidate is ranked over them speculatively, and only the selected one
//! emits the call. A candidate is judged by typing the arguments at its
//! parameters, so each is judged inside a probe and the selected one is
//! judged again outside it, whose facts alone are kept.

use super::overload_support::OverloadSelect;
use super::{Checker, MethodSig};
use mojito_ast::ast::{Expr, ExprKind, KwArg};
use mojito_ast::call::{CallVariadics, match_call_slots};
use mojito_common::error::TypeError;

/// Why an overload candidate does not serve a call.
pub(super) enum Rejection {
    /// It does not take the call, for a reason the judge keeps for the
    /// call's own diagnostic.
    Unmatched,
    /// It does not take the call's arguments, for this reason: another
    /// candidate may, but when the selected candidate's own check gives it,
    /// it is the call's error.
    Arguments(TypeError),
    /// The call is wrong whichever candidate it selects.
    Call(TypeError),
}

impl From<TypeError> for Rejection {
    fn from(error: TypeError) -> Self {
        Self::Call(error)
    }
}

/// The candidate a call selects, by its position, with what its judge
/// answered, or why none is selected.
pub(super) type Selected<M> = Result<(usize, M), OverloadSelect>;

impl Checker<'_> {
    /// Select one of `candidates` for a call taking `args` and `kwargs`:
    /// `judge` types the call at a candidate, and `select` picks among those
    /// that take it. Only a candidate whose parameters the arguments fill is
    /// judged. A rejected candidate leaves no fact, a sole one's included,
    /// and ranking consumes no argument, so a copy or a move that fails is
    /// the selected candidate's error rather than its loss.
    pub(super) fn select_candidate<M>(
        &self,
        candidates: &[&MethodSig],
        (args, kwargs): (&[Expr], &[KwArg]),
        mut judge: impl FnMut(&MethodSig) -> Result<M, Rejection>,
        select: impl FnOnce(&[M]) -> Result<usize, OverloadSelect>,
    ) -> Result<Selected<M>, TypeError> {
        let shaped: Vec<usize> = match candidates {
            [_] => vec![0],
            _ => (0..candidates.len())
                .filter(|&position| fills_parameters(candidates[position], args, kwargs))
                .collect(),
        };
        if let &[sole] = shaped.as_slice() {
            return match self.attempt(|| judge(candidates[sole])) {
                Ok(found) => Ok(select(std::slice::from_ref(&found)).map(|_| (sole, found))),
                Err(Rejection::Call(error)) => Err(error),
                Err(Rejection::Unmatched | Rejection::Arguments(_)) => {
                    Ok(Err(OverloadSelect::NoMatch))
                }
            };
        }
        self.type_shared_arguments(args, kwargs);
        let mut positions = Vec::new();
        let mut matches = Vec::new();
        for position in shaped {
            match self.rank_candidate(|| judge(candidates[position])) {
                Ok(found) => {
                    positions.push(position);
                    matches.push(found);
                }
                Err(Rejection::Call(error)) => return Err(error),
                Err(Rejection::Unmatched | Rejection::Arguments(_)) => {}
            }
        }
        let position = match select(&matches) {
            Ok(selected) => positions[selected],
            Err(kind) => return Ok(Err(kind)),
        };
        match judge(candidates[position]) {
            Ok(found) => Ok(Ok((position, found))),
            Err(Rejection::Unmatched) => Ok(Err(OverloadSelect::NoMatch)),
            Err(Rejection::Arguments(error) | Rejection::Call(error)) => Err(error),
        }
    }

    /// Judge one candidate of an overload set inside a probe, consuming
    /// nothing.
    pub(super) fn rank_candidate<R>(&self, judge: impl FnOnce() -> R) -> R {
        let enclosing = self.ranking_overloads.replace(true);
        let outcome = self.probe(judge);
        self.ranking_overloads.set(enclosing);
        outcome
    }

    /// Type the arguments that type alike under every candidate, keeping
    /// their facts, before the candidates' probes open, as upstream emits
    /// each argument once and ranks the candidates over the typed values:
    /// the argument memo hands each candidate their types. The rest (a
    /// display, a literal, an overloaded function's name) take their type
    /// from the parameter, but a display's own such elements are typed here.
    pub(super) fn type_shared_arguments(&self, args: &[Expr], kwargs: &[KwArg]) {
        for argument in args.iter().chain(kwargs.iter().map(|kwarg| &kwarg.value)) {
            self.type_shared_operand(argument);
        }
    }

    fn type_shared_operand(&self, operand: &Expr) {
        match &operand.kind {
            ExprKind::Call { .. }
            | ExprKind::Invoke { .. }
            | ExprKind::MethodCall { .. }
            | ExprKind::Infix(..)
            | ExprKind::Prefix(..)
            | ExprKind::Compare { .. }
            | ExprKind::IfExpr { .. }
            | ExprKind::Transfer(_)
            | ExprKind::Named { .. }
            | ExprKind::Index { .. }
            | ExprKind::MultiIndex { .. }
            | ExprKind::Member { .. } => {
                let _ = self.infer(operand);
            }
            ExprKind::TupleLit(elements) | ExprKind::ListLit(elements) => {
                for element in elements {
                    self.type_shared_operand(element);
                }
            }
            ExprKind::BraceLit(entries) => {
                for (key, value) in entries {
                    self.type_shared_operand(key);
                    if let Some(value) = value {
                        self.type_shared_operand(value);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Whether a call of `args` and `kwargs` fills `candidate`'s parameters by
/// count and name, whatever the arguments' types.
fn fills_parameters(candidate: &MethodSig, args: &[Expr], kwargs: &[KwArg]) -> bool {
    let keywords: Vec<_> = kwargs
        .iter()
        .filter(|argument| !argument.is_forwarded())
        .map(|argument| argument.name.as_str())
        .collect();
    match_call_slots(
        &candidate.names,
        &candidate.required,
        candidate.positional_only,
        candidate.keyword_only,
        args.len(),
        &keywords,
        CallVariadics {
            positional: candidate.variadic.is_some(),
            keyword: candidate.kw_variadic.is_some(),
        },
    )
    .is_ok()
}
