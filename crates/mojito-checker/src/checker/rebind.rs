//! The `rebind[DestType](value)` builtin: upstream's static assertion that a
//! parametric operand type resolves to `DestType` once instantiated, yielding the
//! operand itself at that type. Extracted from `checker.rs`; see
//! `docs/symbol-map.md`.
//!
//! The call is erased in place before checking (`erase_rebinds`): the operand
//! keeps its own node, so every place, origin, and transfer rule reads it as
//! the value it is, and lowering never sees a call. What remains is a
//! retyping recorded at the operand's span: where either side is still
//! symbolic — source validation, or a generator's executable check — `DestType`
//! is taken on faith (the operand's bounds prove nothing about `DestType`, as
//! upstream), and the recorded assertion reaches MIR as a rebind the
//! elaborator judges per instance; where both sides are closed, the check
//! demands that they agree. An assignment to a rebound variable
//! (`rebind[DestType](x) = value`) becomes the plain assignment `x = value`, its
//! retyping recorded at the statement's span and, reversed, at the value's.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::ParamArg;
use mojito_ast::visit::{MutVisitor, walk_block_mut};
use mojito_types::origin::RefTy;
use mojito_types::types::TyKind;
use mojito_types::types::{erase_origins, is_symbolic};

/// The retypings `erase_rebinds` recorded.
#[derive(Clone, Default)]
pub(super) struct RebindTargets {
    /// Each erased call's target, at its operand's span.
    operands: HashMap<SourceSpan, ParamArg>,
    /// Each rebound whole-variable assignment's target, at the span of the
    /// `Assign` statement it became.
    assignments: HashMap<SourceSpan, ParamArg>,
}

impl RebindTargets {}

/// Replace every well-formed `rebind[DestType](value)` call by its operand and
/// return the retypings the erasure leaves behind. A malformed call (arity, a
/// transferred operand) is left for the checker to reject.
pub(super) fn erase_rebinds(statements: &mut [Stmt]) -> RebindTargets {
    struct Eraser {
        targets: RebindTargets,
    }

    impl MutVisitor for Eraser {
        // A whole variable written through a rebind is an ordinary
        // reassignment of that variable: it replaces (and destroys) the old
        // value, and a `mut` parameter writes through its handle.
        fn visit_stmt_mut(&mut self, statement: &mut Stmt) {
            let StmtKind::SetPlace { place, .. } = &statement.kind else {
                return;
            };
            let Some((_, ExprKind::Identifier(_))) = erasable_rebind(place) else {
                return;
            };
            let StmtKind::SetPlace { place, value } =
                std::mem::replace(&mut statement.kind, StmtKind::Pass)
            else {
                unreachable!("matched a SetPlace above");
            };
            let ExprKind::Call {
                mut param_args,
                mut args,
                ..
            } = place.kind
            else {
                unreachable!("an erasable rebind is a call");
            };
            let ExprKind::Identifier(name) = args.pop().expect("one operand").kind else {
                unreachable!("matched an identifier operand above");
            };
            self.targets.assignments.insert(
                statement.source_span(),
                param_args.pop().expect("one target"),
            );
            statement.kind = StmtKind::Assign { name, value };
        }

        fn visit_expr_mut(&mut self, expr: &mut Expr) {
            if erasable_rebind(expr).is_none() {
                return;
            }
            let ExprKind::Call {
                param_args, args, ..
            } = &mut expr.kind
            else {
                unreachable!("an erasable rebind is a call");
            };
            let operand = args.pop().expect("one operand");
            let target = param_args.pop().expect("one target");
            self.targets.operands.insert(operand.source_span(), target);
            *expr = operand;
        }
    }

    let mut eraser = Eraser {
        targets: RebindTargets::default(),
    };
    walk_block_mut(&mut eraser, statements);
    eraser.targets
}

impl Checker {
    /// The type an erased `rebind` gives its operand, or the operand's own
    /// type when the span carries no retyping.
    pub(super) fn apply_rebind_target(&self, expr: &Expr, ty: Ty) -> Result<Ty, TypeError> {
        match self.rebind_targets.operands.get(&expr.source_span()) {
            Some(target) => self.rebound_ty(target, &ty, &ty, &expr.source_span()),
            None => Ok(ty),
        }
    }

    /// The type a use of `expr`, of type `ty`, reads at: `ty` refined under
    /// the scope's assumptions ([`Self::refined_use`]), then retyped by an
    /// erased `rebind` of the use. The two compose into one assertion from
    /// `ty`, since each is an equality the elaborator judges per instance.
    pub(super) fn use_ty(&self, expr: &Expr, ty: Ty) -> Result<Ty, TypeError> {
        let refined = self.refined_use(expr, &ty);
        match self.rebind_targets.operands.get(&expr.source_span()) {
            Some(target) => self.rebound_ty(
                target,
                &ty,
                refined.as_ref().unwrap_or(&ty),
                &expr.source_span(),
            ),
            None => Ok(refined.unwrap_or(ty)),
        }
    }

    /// The refinement of a use of `expr`, of type `ty`, under the scope's
    /// assumptions, upstream's `maybeEmitRefinementRebind`: a conditional
    /// type (`A if c else B`) whose condition the assumptions decide is its
    /// selected arm ([`Self::select_conditional_arm`]), the use rebound from
    /// `ty` to the arm. `None` when nothing refines.
    pub(super) fn refined_use(&self, expr: &Expr, ty: &Ty) -> Option<Ty> {
        let arm = self.select_conditional_arm(ty)?;
        self.record_rebind(expr, ty, &arm);
        Some(arm)
    }

    /// Record that the value of `expr` is rebound from `operand` to
    /// `dest`, replacing any assertion the node held.
    pub(super) fn record_rebind(&self, expr: &Expr, operand: &Ty, dest: &Ty) {
        self.record_at(expr.source_span()).rebind_assertion =
            Some(mojito_checked::checked::RebindAssertion {
                operand: operand.clone(),
                dest: dest.clone(),
                by_value: self.rebinds_by_value(operand),
            });
    }

    /// Record that the value of `expr`, converted to `refined` (the arm
    /// the scope's assumptions select of the conditional type `to`), is
    /// rebound to `to`, as upstream's `emitZeroCostConvert` emits the
    /// `kgen.rebind`. An assertion already on the node keeps its operand,
    /// the two composing into one; an identity records nothing.
    pub(super) fn record_conversion_rebind(&self, expr: &Expr, refined: &Ty, to: &Ty) {
        let mut facts = self.record_at(expr.source_span());
        let operand = facts
            .rebind_assertion
            .as_ref()
            .filter(|assertion| assertion.dest == *refined)
            .map_or_else(|| refined.clone(), |assertion| assertion.operand.clone());
        facts.rebind_assertion =
            (operand != *to).then(|| mojito_checked::checked::RebindAssertion {
                by_value: self.rebinds_by_value(&operand),
                operand,
                dest: to.clone(),
            });
    }

    /// The referent a `ref` binding of `value` views: the target of the
    /// erased `rebind` the operand's inference judged and recorded, else
    /// `referent`. The operand's place may already read at the target (a
    /// lent parameter's place takes the recorded type), so the rebind is
    /// not applied again, which would record the target as its own operand
    /// and lose the assertion the elaborator owes.
    pub(super) fn rebound_referent(&self, value: &Expr, referent: Ty) -> Ty {
        if !self
            .rebind_targets
            .operands
            .contains_key(&value.source_span())
        {
            return referent;
        }
        self.emitter
            .borrow()
            .get(&value.source_span())
            .and_then(|facts| facts.rebind_assertion.as_ref())
            .map_or(referent, |assertion| assertion.dest.clone())
    }

    /// Reject writing through an erased `rebind` that upstream rebinds by
    /// value (see `rebinds_by_value`).
    pub(super) fn check_rebind_place(&self, place: &Expr, operand: &Ty) -> Result<(), TypeError> {
        if self
            .rebind_targets
            .operands
            .contains_key(&place.source_span())
            && self.rebinds_by_value(operand)
        {
            return Err(TypeError::ImmutableBinding(
                place_root_name(place).unwrap_or("rebind").to_string(),
            ));
        }
        Ok(())
    }

    /// The type a reassignment of `name` writes when the statement was
    /// `rebind[DestType](name) = value`: the variable's own type retyped to
    /// `DestType`, behind the handle when `name` is a `ref` binding of
    /// `reference`. A by-value rebind is not a place and is rejected as the
    /// target.
    pub(super) fn rebind_assignment_target(
        &self,
        statement: &Stmt,
        name: &str,
        target: Option<Ty>,
        reference: Option<RefTy>,
    ) -> Result<(Option<Ty>, Option<RefTy>), TypeError> {
        let Some(rebind) = self
            .rebind_targets
            .assignments
            .get(&statement.source_span())
        else {
            return Ok((target, reference));
        };
        let Some(target) = target else {
            return Ok((None, None));
        };
        let rebound = |operand: &Ty| {
            if self.rebinds_by_value(operand) {
                return Err(TypeError::ImmutableBinding(name.to_string()));
            }
            self.rebound_ty(rebind, operand, operand, &statement.source_span())
        };
        match reference {
            Some(mut reference) => {
                reference.referent = rebound(&reference.referent)?;
                Ok((Some(TyKind::Ref(reference.clone()).into()), Some(reference)))
            }
            None => Ok((Some(rebound(&target)?), None)),
        }
    }

    /// A rebound whole-variable assignment (`rebind[DestType](x) = value`)
    /// stores `value`, typed `DestType`, into `x`'s own storage: the value is
    /// rebound back to the variable's type where the store reads it, so a
    /// generator's MIR carries the equality for the elaborator to judge.
    pub(super) fn record_assignment_rebind(&self, statement: &Stmt, value: &Expr) {
        let assertion = self
            .emitter
            .borrow()
            .get(&statement.source_span())
            .and_then(|facts| facts.rebind_assertion.as_ref())
            .filter(|_| {
                self.rebind_targets
                    .assignments
                    .contains_key(&statement.source_span())
            })
            .cloned();
        if let Some(assertion) = assertion {
            self.record_at(value.source_span()).rebind_assertion =
                Some(mojito_checked::checked::RebindAssertion {
                    operand: assertion.dest,
                    dest: assertion.operand,
                    by_value: false,
                });
        }
    }

    /// The rejection for a `rebind` call the eraser left in place.
    pub(super) fn rebind_shape_error(param_args: &[ParamArg], args: &[Expr]) -> TypeError {
        if param_args.len() != 1 {
            return TypeError::WrongTypeArgCount {
                name: "rebind".to_string(),
                expected: 1,
                got: param_args.len(),
            };
        }
        if args.len() != 1 {
            return TypeError::ArityMismatch {
                name: "rebind".to_string(),
                expected: 1,
                got: args.len(),
            };
        }
        TypeError::Unsupported(
            "rebind takes its operand by reference; transfer the rebound value rather than the \
             operand"
                .to_string(),
        )
    }

    /// Whether upstream rebinds this operand by value. `rebind` is
    /// overloaded on its operand: a `TrivialRegisterPassable` operand is
    /// rebound by value, any other through `ref[src]`, and only the reference
    /// is a place. The overload is selected once, on the declaration, so a
    /// clone of a validated template keeps the selection source validation
    /// made with the operand's type still symbolic instead of re-selecting
    /// on the concrete type it was cloned with.
    fn rebinds_by_value(&self, operand: &Ty) -> bool {
        self.is_trivial_register_passable(operand)
    }

    /// The type LLVM translation sees for the closed `ty`, which a rebind
    /// between two closed types compares, as upstream's `processRebindOp`
    /// compares them once lowered: a register-passable struct of one field
    /// is that field's type, unwrapped again while the field is such a
    /// struct (`NoneType` is its `!kgen.none`). No origin's `mut=` value
    /// changes a layout, so each is deferred.
    fn rebind_translated_ty(&self, ty: &Ty) -> Ty {
        let mut translated = mojito_types::types::map_struct_arguments(ty, &|name, arguments| {
            self.structs.get(name).map_or_else(
                || arguments.clone(),
                |info| {
                    mojito_types::types::defer_mutability_arguments(&info.params, arguments.clone())
                },
            )
        });
        while let Some((name, args)) = translated.kind().as_non_pointer_struct()
            && let Some(info) = self.structs.get(name)
            && let [(_, field)] = info.fields.as_slice()
            && self.is_trivial_register_passable(&translated)
        {
            translated = substitute(field, &struct_subst(&info.params, args));
        }
        translated
    }

    /// `DestType` for an operand of type `ty`. Under source validation, or where
    /// either side is still symbolic, the target stands in for the operand
    /// type and the elaborator asserts the equality per instance; between
    /// two closed types the check requires the two to be the same type as
    /// LLVM translation sees them ([`Self::rebind_translated_ty`]), where
    /// origins erase.
    /// The assertion recorded is from `operand`, the type the use had
    /// before a refinement retyped it to `ty` ([`Self::use_ty`]).
    fn rebound_ty(
        &self,
        target: &ParamArg,
        operand: &Ty,
        ty: &Ty,
        site: &SourceSpan,
    ) -> Result<Ty, TypeError> {
        let dest = self.rebind_target_ty(target)?;
        self.record_at(site.clone()).rebind_assertion =
            Some(mojito_checked::checked::RebindAssertion {
                operand: operand.clone(),
                dest: dest.clone(),
                by_value: self.rebinds_by_value(operand),
            });
        // A body over compile-time parameters is judged per instance, as
        // upstream reports a rebind mismatch only when it instantiates the
        // function: a dependent target (`TypeList[...]()[id]`) may fold
        // closed here in a body no call ever instantiates.
        let closed = !is_symbolic(ty) && !is_symbolic(&dest);
        if closed
            && *ty != dest
            && erase_origins(&self.rebind_translated_ty(ty))
                != erase_origins(&self.rebind_translated_ty(&dest))
            && !self.checking_parametric_body()
        {
            return Err(TypeError::TypeMismatch {
                expected: dest.to_string(),
                found: ty.to_string(),
                context: "rebind: the input type does not match the result type".to_string(),
            });
        }
        Ok(dest)
    }

    /// Whether the body being checked has compile-time parameters of its
    /// own or of its struct in scope.
    fn checking_parametric_body(&self) -> bool {
        !self.self_decls.is_empty()
            || self
                .param_scopes
                .borrow()
                .types
                .iter()
                .any(|scope| !scope.is_empty())
            || self
                .param_scopes
                .borrow()
                .values
                .iter()
                .any(|scope| !scope.is_empty())
            || self
                .param_scopes
                .borrow()
                .packs
                .iter()
                .any(|scope| !scope.is_empty())
    }

    fn rebind_target_ty(&self, target: &ParamArg) -> Result<Ty, TypeError> {
        match target {
            // `DestType` is a type parameter, so a value argument (`List[T]`,
            // `type_of(x)`) is the type its expression denotes, folded into
            // the call's attribute: what its denotation spells is typed only
            // to evaluate it. It may be passed by its keyword.
            ParamArg::Value(expr) => {
                self.evaluating(|| self.denoted_type(expr, "rebind's type parameter 'DestType'"))
            }
            ParamArg::Named { name, value } if name == "DestType" => self.rebind_target_ty(value),
            ParamArg::Named { name, .. } => Err(TypeError::BadCall {
                func: "rebind".to_string(),
                reason: format!("unexpected keyword parameter '{name}'"),
            }),
        }
    }
}

/// The target and operand of a `rebind[DestType](value)` call the eraser removes:
/// one type argument, one borrowed operand, no keywords.
fn erasable_rebind(expr: &Expr) -> Option<(&ParamArg, &ExprKind)> {
    let ExprKind::Call {
        name,
        param_args,
        args,
        kwargs,
    } = &expr.kind
    else {
        return None;
    };
    match (param_args.as_slice(), args.as_slice()) {
        ([target], [operand])
            if name == "rebind"
                && kwargs.is_empty()
                && !matches!(operand.kind, ExprKind::Transfer(_)) =>
        {
            Some((target, &operand.kind))
        }
        _ => None,
    }
}
