//! Refinement rebinds: upstream's `maybeEmitRefinementRebind` and
//! `emitZeroCostConvert`, which retype a use of a conditional type to the
//! arm the scope's assumptions select. Each is recorded as a
//! `RebindAssertion` the elaborator judges per instance. A source
//! `rebind[DestType](value)` is no checker builtin: it is a call of one of
//! the library's two overloads (`std/builtin/rebind.mojo`). See
//! `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl Checker<'_> {
    /// The type a use of `expr`, of type `ty`, reads at: `ty` refined under
    /// the scope's assumptions ([`Self::refined_use`]).
    pub(super) fn use_ty(&self, expr: &Expr, ty: AstType) -> AstType {
        self.refined_use(expr, ty).unwrap_or(ty)
    }

    /// The refinement of a use of `expr`, of type `ty`, under the scope's
    /// assumptions, upstream's `maybeEmitRefinementRebind`: a conditional
    /// type (`A if c else B`) whose condition the assumptions decide is its
    /// selected arm ([`Self::select_conditional_arm`]), the use rebound from
    /// `ty` to the arm. `None` when nothing refines.
    pub(super) fn refined_use(&self, expr: &Expr, ty: AstType) -> Option<AstType> {
        let arm = self.select_conditional_arm(ty)?;
        self.record_rebind(expr, ty, arm).ok()?;
        Some(arm)
    }

    /// Record that the value of `expr` is rebound from `operand` to
    /// `dest`, replacing any assertion the node held.
    pub(super) fn record_rebind(
        &self,
        expr: &Expr,
        operand: AstType,
        dest: AstType,
    ) -> Result<(), TypeError> {
        let assertion = mojito_checked::checked::RebindAssertion {
            operand: self.held_type(operand)?,
            dest: self.held_type(dest)?,
            by_value: self.rebinds_by_value(operand),
        };
        self.record_at(expr.source_span()).rebind_assertion = Some(assertion);
        Ok(())
    }

    /// Record that the value of `expr`, converted to `refined` (the arm
    /// the scope's assumptions select of the conditional type `to`), is
    /// rebound to `to`, as upstream's `emitZeroCostConvert` emits the
    /// `kgen.rebind`. An assertion already on the node keeps its operand,
    /// the two composing into one; an identity records nothing.
    pub(super) fn record_conversion_rebind(
        &self,
        expr: &Expr,
        refined: AstType,
        to: AstType,
    ) -> Result<(), TypeError> {
        let (refined, to) = (self.held_type(refined)?, self.held_type(to)?);
        let mut facts = self.record_at(expr.source_span());
        let operand = facts
            .rebind_assertion
            .as_ref()
            .filter(|assertion| assertion.dest == refined)
            .map_or_else(|| refined, |assertion| assertion.operand.clone());
        facts.rebind_assertion =
            (operand != to).then(|| mojito_checked::checked::RebindAssertion {
                by_value: self.rebinds_by_value(self.asked(&operand)),
                operand,
                dest: to,
            });
        drop(facts);
        Ok(())
    }

    /// Whether a refinement rebind of a value of type `operand` is by
    /// value: a `TrivialRegisterPassable` value is rebound as the register
    /// it is, any other through its address.
    fn rebinds_by_value(&self, operand: AstType) -> bool {
        self.is_trivial_register_passable(operand)
    }
}
