//! `match` statements. The subject is anchored once and every case's pattern
//! is read into the commands upstream's `buildCheckList` lists (tests and
//! bindings), which types the paths and nothing else. Coverage and the
//! emission are decided from those lists and recorded, and `emission.rs`
//! then checks the cases in that order, as upstream's `parseMatchStmt`
//! does: a case's tests, its bindings, its guard, and its body, before the
//! next case's tests.
//!
//! A `case` condition of an `if`, a `while`, or a `guard` is one list,
//! emitted before the body it governs. Its commands are a `CasePlan` of the
//! statement that holds the condition.
//!
//! The check synthesizes the syntax its commands run on (`desugar.rs`'s
//! `Synth`): `ref $match<id> = subject` anchors the subject with the
//! ordinary reference-binding rules (a place keeps its storage, a temporary
//! gets a hidden slot for the statement), a test is the comparison
//! `$match<id> == value` through the selected `__eq__`, a bare binding is
//! `ref name = $match<id>` made immutable, a `var` binding is
//! `var name = $match<id>` (the implicit-copy rule), a `ref` or `as` binding
//! is `ref name = $match<id>` with the subject's own capability, and a guard
//! is a `Bool` condition checked once the case's bindings exist.
//!
//! An unguarded case over an owned rvalue tuple subject whose pattern is a
//! tuple binding only `var` names, none inside a `|`, takes the subject
//! apart once it has matched, as upstream's consuming binding mode does:
//! its first binding command is the destructure `var ($own<id>_0, _, ...)
//! = $match<id>^`, which takes each element out into a hidden owner when a
//! binding is under it and destroys it otherwise, and each binding then
//! reads its element's owner — a whole element by transfer, anything under
//! it by the implicit-copy rule.
//!
//! A sequence pattern `[p0, p1, ...]` over a `Sized` subject first tests the
//! length through upstream's library function
//! (`list_length_matches($match<id>, arity, True)`), then reads each
//! element's pattern over `$match<id>[i]`, typed by that subscript's
//! result, as upstream types its path value. An element is read once per case
//! (and per `|` alternative), at the first command that needs it, into a
//! hidden `$elem<id>`: `ref` over a reference result, `var` over an owned
//! one, which a `var` binding then takes by transfer. `_` is neither typed
//! nor read.
//! A star `[p, *q, r]` makes the test a minimum
//! (`list_length_matches($match<id>, 2, False)`), reads an element after it
//! at `$match<id>[$match<id>.__len__() - k]`, and runs its pattern `q` over
//! the slice `$match<id>[1:$match<id>.__len__() - k]`, read like an element,
//! so `*_` slices nothing. A register-passable tuple a getter returns by
//! value is consumed by the first element projection upstream emits on it,
//! so a case reaching two of its parts is rejected.
//!
//! A case `.Case` or `Owner.Case` over a subject that declares the bundled
//! `SumType` tests the case's index, looked up by name in the subject's
//! `_sum_case_names`, against `_get_sum_discriminant()`. A `.Case(p)` over a
//! `UnionLike` subject then reads `p` over the payload
//! `_unsafe_get_union_payload[case]()`, read like an element (lazily, once
//! per case, immutably under a temporary subject). Which shapes a case
//! takes is keyed on the declaration, as upstream's `isUnionType` is: over a
//! `union` every case takes parentheses, and over any other conformer
//! (`Optional`) a payload-free case is bare (`.none`) and a payload case is
//! bare or takes exactly one subpattern (`.some`, `.some(x)`).
//! Over a subject that is no `SumType` a bare head is an equality test, as
//! upstream's.
//!
//! Each command's shape is recorded at its path for `coverage.rs`, whose
//! verdict concludes the match and seals the cases earlier ones cover.
//!
//! A `comptime match` reads the same commands in compile-time mode, as
//! upstream emits its cases as one `hlcf.comptime.if`. Every case's condition
//! is checked before the first body, and the case that concludes the match is
//! checked last, as upstream's `emitComptimeCases` orders them. The subject is a
//! compile-time name, or `comptime $match<id> = subject`, every path read
//! is the path's expression over it (no `$elem<id>`), each test is a
//! compile-time condition, and a bare or `as` binding is `comptime name =
//! path`, a compile-time value as upstream's `PValue` binding is. A case's
//! condition is the conjunction of its tests and its guard, in which a
//! binding reads as the value it denotes; a `|` is the disjunction of its
//! alternatives' conditions, and a name every alternative binds is the
//! value of the first alternative that matches (upstream's `POC::Cond`).

use self::emission::{CaseState, OpenMatch, unemitted_command};
use super::comptime_validation::ComptimeTest;
use super::coverage::{CoverCase, CoverCommand};
use super::desugar::Synth;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{
    BindingMode, Condition, DestructureTargetKind, MatchCase, MatchPattern, MatchPatternKind,
    SequencePattern,
};
use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::{
    CasePlan, CheckedCommand, CheckedNodeId, CheckedPathRead, CheckedStmtId, MatchEmission,
    MatchPlan, Warning,
};
use mojito_checked::steps::Suite;
use mojito_dialect::kgen::param::list;
use mojito_dialect::kgen::param::type_value::resolve;

mod emission;

impl Checker<'_> {
    /// Check `match subject:` with its `cases`, in a scope that holds the
    /// subject's anchor.
    pub(super) fn check_match(
        &mut self,
        stmt: &Stmt,
        subject: &Expr,
        cases: &[MatchCase],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let synth = Synth::for_statement(stmt, subject.source.clone());
        let name = format!("$match{}", synth.parent().0);
        let read_only = !cases.iter().any(|case| binds_by_reference(&case.pattern));
        let paths = PathTable::new(!read_only);
        // The hidden subject lives in a scope of its own around the cases.
        self.push_scope();
        let checked = self
            .anchor_subject(&synth, &name, subject, read_only, ret, in_loop)
            .and_then(|(anchor, ty, temporary)| {
                let anchored =
                    Anchored::of(temporary, || self.infer_reference_value(subject).is_none());
                let root = MatchSubject::root(&synth, &paths, &name, ty, anchored);
                self.check_match_cases(stmt, &root, &anchor, cases, ret, in_loop)
            });
        self.pop_scope();
        checked
    }

    /// Check `comptime match subject:` with its `cases`: the subject is a
    /// compile-time value, and each case is a compile-time condition and the
    /// values its names denote. The plan is recorded at the statement for the
    /// conditional chain the elaborator decides.
    pub(super) fn check_comptime_match(
        &mut self,
        stmt: &Stmt,
        subject: &Expr,
        cases: &[MatchCase],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        if !self.reads_compile_time_alone(subject) {
            return Err(self.dynamic_value_error(
                subject,
                ComptimeTest::MatchSubject.dynamic_value_position(),
            ));
        }
        let synth = Synth::for_statement(stmt, subject.source.clone());
        let paths = PathTable::new(false);
        self.push_scope();
        let checked = self
            .anchor_comptime_subject(&synth, &paths, subject)
            .and_then(|(anchor, root)| {
                self.check_comptime_cases(stmt, &root, anchor, cases, ret, in_loop)
            });
        self.pop_scope();
        checked
    }

    /// `guard cond else: orelse`, upstream's `parseGuardStmt`: the
    /// condition is tested before the `else` is checked, in which none of a
    /// `case` condition's names exist. They then join the enclosing scope for
    /// the continuation, where a name the scope already declares is a
    /// redefinition. Since the `else` does not fall through (its
    /// `hlcf.unreachable` marker says so), the definite initialization after
    /// the guard is the state after the condition.
    pub(super) fn check_guard(
        &mut self,
        stmt: &Stmt,
        cond: &Condition,
        orelse: &[Stmt],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let bound = match cond {
            Condition::Expr(value) => {
                self.register_named_bindings(value)?;
                self.expect_bool(value, "guard condition")?;
                None
            }
            Condition::Case { pattern, value } => {
                let anchored = self.anchor_case(pattern, value, ret, in_loop)?;
                self.push_scope();
                let tested = self.check_anchored_case(stmt, pattern, value, &anchored);
                let bound = self.take_scope();
                tested?;
                Some(bound)
            }
        };
        let after = self.uninitialized.borrow().clone();
        self.check_scoped_block(Suite::Else, orelse, ret, in_loop)?;
        *self.uninitialized.borrow_mut() = after;
        bound.map_or(Ok(()), |bound| self.merge_scope(bound))
    }

    /// Test the `case pattern = value` condition of a branch of `stmt` in the
    /// current scope: anchor the value, and emit the pattern's commands in
    /// upstream's consuming mode (as an unguarded case's), which leaves its
    /// names in the scope. The plan is on `stmt` before the branch's body is
    /// checked.
    pub(super) fn check_case_test(
        &mut self,
        stmt: &Stmt,
        pattern: &MatchPattern,
        value: &Expr,
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let anchored = self.anchor_case(pattern, value, ret, in_loop)?;
        self.check_anchored_case(stmt, pattern, value, &anchored)
    }

    /// Declare the hidden `name` over `subject` in the current scope: a
    /// place or a reference result is borrowed where it lies, as upstream's
    /// subject keeps its `BValue` (`ref name = place`), to
    /// read when `read_only` — then the guards and bodies may read the
    /// place themselves — and with the place's capability otherwise; any
    /// other subject is a temporary materialized into one owner that lasts
    /// through the statement (`var name = value`), which no `ref` binding of
    /// a register-passable value may name. A member of a type (`K.X`,
    /// `DType.int64`) roots at no binding, so it is a value, not a place.
    /// The anchor statement, the subject's type (a reference stripped), and
    /// whether it is a temporary.
    pub(super) fn anchor_subject(
        &mut self,
        synth: &Synth,
        name: &str,
        subject: &Expr,
        read_only: bool,
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(Stmt, AstType, bool), TypeError> {
        let bound_place = super::places::is_place_expr(subject)
            && super::overload_support::place_root_name(subject)
                .is_some_and(|root| self.binds(root));
        let borrowed = bound_place
            || !matches!(subject.kind, ExprKind::Named { .. }) && {
                self.register_named_bindings(subject)?;
                self.infer(subject)?;
                self.reads_through_reference(subject)
            };
        let temporary = !borrowed;
        let anchor = synth.stmt(if temporary {
            StmtKind::VarDecl {
                name: name.to_string(),
                ty: None,
                value: subject.clone(),
            }
        } else {
            StmtKind::RefDecl {
                name: name.to_string(),
                value: subject.clone(),
            }
        });
        self.check_declaration(&anchor, read_only, ret, in_loop)?;
        let ty = self.lookup(name).ok_or_else(|| {
            TypeError::InvariantViolation("the match subject's anchor was not declared".into())
        })?;
        let ty = self.lookup_referent(name).unwrap_or(ty);
        Ok((anchor, ty, temporary))
    }

    /// What the check proved of how control leaves `stmt`: for a `match`,
    /// whether its cases cover every value of its subject, so that nothing
    /// falls through it, and which cases earlier ones already cover; for a
    /// `comptime assert`, whether its condition folded to `False`; for an
    /// expression statement, whether its value is `Never`.
    pub(super) fn stmt_reach(&self, stmt: &Stmt) -> StmtReach {
        let facts = self.emitter.borrow();
        if let StmtKind::Expr(expr) = &stmt.kind
            && expr.kgen_param_assert().is_none()
        {
            return StmtReach {
                diverges: facts
                    .get(&expr.source_span())
                    .and_then(|facts| facts.ty.as_ref())
                    .is_some_and(|ty| self.is_never(*ty)),
                ..StmtReach::default()
            };
        }
        if let StmtKind::ComptimeAssert { cond, .. } = &stmt.kind {
            return StmtReach {
                fails: facts
                    .get(&cond.source_span())
                    .is_some_and(|facts| facts.failing_assertion),
                ..StmtReach::default()
            };
        }
        facts
            .get(&stmt.source_span())
            .and_then(|facts| facts.match_plan.as_ref())
            .map_or_default(|plan| StmtReach {
                concluded: plan.concluded,
                unreachable: plan.unreachable.clone(),
                ..StmtReach::default()
            })
    }

    /// Require `ty` to declare `Sized`, the gate upstream's list patterns
    /// and list-pattern stores share, with its two diagnostics: an unknown
    /// conformance of a parameter cannot be proved, any other type does not
    /// conform.
    pub(super) fn require_sized(&self, ty: AstType) -> Result<(), TypeError> {
        if self.conforms_to(ty, LangItem::Sized.linked()) {
            return Ok(());
        }
        Err(TypeError::MatchPattern(if ty.is_type_parameter(self.ctx) {
            format!(
                "cannot prove that value of type '{}' conforms to 'Sized'",
                ty.display(self.printer())
            )
        } else {
            format!(
                "value of type '{}' does not conform to 'Sized'",
                ty.display(self.printer())
            )
        }))
    }

    /// The elements of the `SumType` value member `member` of `ty`, read
    /// at its application: `None` when `ty` is no struct or the list does
    /// not fold to known elements.
    pub(super) fn sum_type_list(
        &self,
        ty: AstType,
        member: &str,
    ) -> Result<Option<Vec<ParamKey>>, TypeError> {
        let Some(applied) = ty.dyn_cast::<StructType>(self.ctx) else {
            return Ok(None);
        };
        let Some(info) = self.structs.get(self.ctx, applied.symbol.as_str()) else {
            return Ok(None);
        };
        let Some(list) = self
            .struct_value_member(info, &applied.args, member)
            .transpose()?
        else {
            return Ok(None);
        };
        list::elements(self.ctx, list, None).map_err(super::param_error)
    }

    /// Anchor the `value` of a `case` condition over `pattern` in the current
    /// scope.
    fn anchor_case(
        &mut self,
        pattern: &MatchPattern,
        value: &Expr,
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<CaseAnchor, TypeError> {
        let synth = Synth::for_pattern(pattern, value.source.clone());
        let name = format!("$case{}", synth.parent().0);
        let read_only = !binds_by_reference(pattern);
        let (declaration, ty, temporary) =
            self.anchor_subject(&synth, &name, value, read_only, ret, in_loop)?;
        let anchored = Anchored::of(temporary, || self.infer_reference_value(value).is_none());
        Ok(CaseAnchor {
            synth,
            paths: PathTable::new(!read_only),
            name,
            declaration,
            ty,
            anchored,
        })
    }

    /// Emit the commands of `pattern` over the value `anchor` holds, and
    /// record the condition's plan on `stmt`.
    fn check_anchored_case(
        &mut self,
        stmt: &Stmt,
        pattern: &MatchPattern,
        value: &Expr,
        anchor: &CaseAnchor,
    ) -> Result<(), TypeError> {
        let CaseAnchor {
            synth, paths, name, ..
        } = anchor;
        let subject = MatchSubject::root(synth, paths, name, anchor.ty, anchor.anchored);
        let commands = self.case_check_list(pattern, &subject, false)?;
        let (commands, reads) = self.emit_command_list(&commands)?;
        let plan = CasePlan {
            value: self.emitted_expression(value)?,
            anchor: self.emitted_statement(&anchor.declaration)?,
            commands,
            reads,
        };
        let mut facts = self.record_at(stmt.source_span());
        let plans = facts.case_plans.get_or_insert_default();
        plans.retain(|recorded| recorded.value != plan.value);
        plans.push(plan);
        Ok(())
    }

    /// The cases of a `match`, upstream's `parseMatchStmt`: every pattern is
    /// read to its command list, coverage judges the lists, the plan is
    /// recorded, and then the cases are emitted in its order, each completing
    /// its part of the plan before its guard and its body are checked.
    fn check_match_cases(
        &mut self,
        stmt: &Stmt,
        subject: &MatchSubject,
        anchor: &Stmt,
        cases: &[MatchCase],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let (lists, covers) = self.case_check_lists(cases, subject)?;
        let verdict = self.match_coverage(subject.ty, &covers, &stmt.source_span())?;
        let emission = self.plan_match_emission(subject.ty, &covers, verdict.concluding)?;
        let plan = MatchPlan {
            anchor: Some(self.emitted_statement(anchor)?),
            cases: (lists.iter())
                .map(|commands| vec![unemitted_command(); commands.len()])
                .collect(),
            reads: vec![Vec::new(); cases.len()],
            emission: emission.clone(),
            conditions: Vec::new(),
            concluded: verdict.concluding.is_some(),
            unreachable: verdict.unreachable.clone(),
        };
        self.record_match_plan(stmt, plan, verdict.warnings);
        let mut open = OpenMatch {
            stmt,
            cases,
            states: (lists.iter().map(Vec::len)).map(CaseState::new).collect(),
            lists: &lists,
            before: self.uninitialized.borrow().clone(),
            exits: vec![HashSet::new(); cases.len()],
            ret,
            in_loop,
        };
        self.emit_match_cases(&mut open, &emission)?;
        let fall_through = verdict.concluding.is_none().then_some(open.before);
        self.join_case_exits(open.exits, &verdict.unreachable, fall_through);
        Ok(())
    }

    /// Record the `plan` of the `match` statement `stmt` and its `warnings`,
    /// before any of its cases is checked.
    fn record_match_plan(&self, stmt: &Stmt, plan: MatchPlan, warnings: Vec<Warning>) {
        let mut facts = self.record_at(stmt.source_span());
        facts.match_plan = Some(plan);
        facts.statement_warnings = (!warnings.is_empty()).then_some(warnings);
    }

    /// The definite initialization after a match: what any case it reaches
    /// leaves uninitialized, and what falls through it. Nothing falls through
    /// a concluded match, and no case earlier ones cover is reached.
    fn join_case_exits(
        &self,
        exits: Vec<HashSet<OwnerId>>,
        unreachable: &[bool],
        fall_through: Option<HashSet<OwnerId>>,
    ) {
        let reached = exits
            .into_iter()
            .zip(unreachable)
            .filter_map(|(exit, unreachable)| (!unreachable).then_some(exit));
        *self.uninitialized.borrow_mut() = reached.chain(fall_through).flatten().collect();
    }

    /// The root a `comptime match`'s patterns read, and the statement
    /// anchoring it: a type, or a compile-time name (a value parameter, a
    /// `comptime` binding, a `comptime for` variable, `Self.n`), is read
    /// where it is, as upstream's parameter value of a declaration is the
    /// reference itself; any other subject is bound once by `comptime
    /// $match<id> = subject`, so an application is demanded once.
    fn anchor_comptime_subject<'s>(
        &mut self,
        synth: &'s Synth,
        paths: &'s PathTable,
        subject: &Expr,
    ) -> Result<(Option<Stmt>, MatchSubject<'s>), TypeError> {
        let name = format!("$match{}", synth.parent().0);
        let named = self.comptime_type_operand(subject).ok().flatten().is_some()
            || matches!(
                subject.kind,
                ExprKind::Identifier(_) | ExprKind::Member { .. }
            ) && self.parameter_value_ty(subject).is_some();
        if named {
            // The name's declared type: reading it is no runtime
            // materialization.
            let ty = self
                .parameter_value_ty(subject)
                .or_else(|| self.infer(subject).ok())
                .unwrap_or_else(|| AstType::error(self.ctx));
            let mut root = MatchSubject::root(synth, paths, &name, ty, Anchored::Place);
            root.reading = Reading::Comptime(Some(subject.clone()));
            return Ok((None, root));
        }
        let anchor = synth.stmt(StmtKind::Comptime {
            name: name.clone(),
            type_params: Vec::new(),
            ty: None,
            where_clauses: Vec::new(),
            value: subject.clone(),
        });
        self.check_comptime_declaration(&anchor, &name)?;
        let ty = self.lookup(&name).ok_or_else(|| {
            TypeError::InvariantViolation("the comptime match subject was not declared".into())
        })?;
        let mut root = MatchSubject::root(synth, paths, &name, ty, Anchored::Place);
        root.reading = Reading::Comptime(None);
        Ok((Some(anchor), root))
    }

    /// Check the synthesized local `comptime name = value` `declaration` as
    /// a block's own is checked: the binding is a compile-time one.
    fn check_comptime_declaration(
        &mut self,
        declaration: &Stmt,
        name: &str,
    ) -> Result<(), TypeError> {
        self.check_stmt(declaration, None, false)?;
        if let Some(owner) = self.lookup_owner(name) {
            self.comptime_binding_owners.insert(owner);
        }
        Ok(())
    }

    /// [`Self::check_match_cases`] for a `comptime match`, upstream's
    /// `emitComptimeCases`: every case's condition and guard, then the plan,
    /// then the bodies, each in a scope of its own with its bindings declared
    /// and under what its condition and the failure of the earlier ones prove.
    /// The first case that always matches is the chain's else arm, checked
    /// after every tested one. The concluding case's condition is dropped from
    /// the plan, since its tests pass whenever it is reached.
    fn check_comptime_cases(
        &mut self,
        stmt: &Stmt,
        subject: &MatchSubject,
        anchor: Option<Stmt>,
        cases: &[MatchCase],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let before = self.uninitialized.borrow().clone();
        let (lists, covers) = self.case_check_lists(cases, subject)?;
        let verdict = self.match_coverage(subject.ty, &covers, &stmt.source_span())?;
        let mut arms = Vec::new();
        for (case, commands) in cases.iter().zip(&lists) {
            // A condition declares nothing its body sees.
            self.push_scope();
            let arm = self.comptime_case_condition(case, commands, subject.synth);
            self.pop_scope();
            arms.push(arm?);
        }
        let conditions = (arms.iter().enumerate())
            .map(|(index, arm)| {
                (arm.condition.as_ref())
                    .filter(|_| verdict.concluding != Some(index))
                    .map(|(condition, _)| self.emitted_expression(condition))
                    .transpose()
            })
            .collect::<Result<_, _>>()?;
        let plan = MatchPlan {
            anchor: anchor
                .map(|anchor| self.emitted_statement(&anchor))
                .transpose()?,
            cases: vec![Vec::new(); cases.len()],
            reads: vec![Vec::new(); cases.len()],
            emission: MatchEmission::default(),
            conditions,
            concluded: verdict.concluding.is_some(),
            unreachable: verdict.unreachable.clone(),
        };
        // A `comptime if case` branch reports no coverage warning, as
        // upstream's does not.
        let spelled_if = matches!(stmt.kind, StmtKind::ComptimeMatch { if_case: true, .. });
        let warnings = if spelled_if {
            Vec::new()
        } else {
            verdict.warnings
        };
        self.record_match_plan(stmt, plan, warnings);
        let otherwise = arms.iter().position(|arm| arm.condition.is_none());
        let order = (0..cases.len())
            .filter(|index| Some(*index) != otherwise)
            .chain(otherwise);
        let mut exits = vec![HashSet::new(); cases.len()];
        let mut failed = Vec::new();
        for index in order {
            // A covered case's condition decides nothing.
            let own = (arms[index].condition.as_ref()).filter(|_| !verdict.unreachable[index]);
            (*self.uninitialized.borrow_mut()).clone_from(&before);
            self.push_scope();
            self.assume_arm(own.map(|(cond, known)| (cond, known)), &failed)?;
            let bindings = &arms[index].bindings;
            let checked = self
                .bind_comptime_case(stmt, index, bindings, subject.synth)
                .and_then(|()| {
                    self.check_suite(Suite::Case(index), &cases[index].body, ret, in_loop)
                });
            self.pop_assumptions();
            self.pop_scope();
            checked?;
            failed.extend(own.cloned());
            exits[index].clone_from(&self.uninitialized.borrow());
        }
        // The plan holds no node of the concluding case's condition, which
        // was checked only for what it proves.
        if let Some((condition, _)) =
            (verdict.concluding).and_then(|index| arms[index].condition.as_ref())
        {
            self.emitter.borrow_mut().discard_unheld(condition);
        }
        let fall_through = verdict.concluding.is_none().then_some(before);
        self.join_case_exits(exits, &verdict.unreachable, fall_through);
        Ok(())
    }

    /// The condition of a `comptime match` case, checked and recorded as a
    /// `comptime if`'s: the conjunction of its pattern's tests and its guard,
    /// in which each name it binds reads as the value it denotes.
    fn comptime_case_condition(
        &mut self,
        case: &MatchCase,
        commands: &[PatternCommand],
        synth: &Synth,
    ) -> Result<ComptimeCase, TypeError> {
        let (mut conjuncts, mut bindings) = (Vec::new(), Vec::new());
        self.comptime_condition(commands, &mut conjuncts, &mut bindings)?;
        if let Some(guard) = &case.guard {
            let guard = synth.refresh(&substitute_bindings(guard, &bindings));
            self.register_named_bindings(&guard)?;
            self.check_comptime_condition(&guard, ComptimeTest::If)?;
            conjuncts.push(guard);
        }
        let condition = conjoin(synth, conjuncts, InfixOp::And)
            .map(|condition| {
                let known = self.check_comptime_condition(&condition, ComptimeTest::If)?;
                Ok((condition, known))
            })
            .transpose()?;
        Ok(ComptimeCase {
            bindings,
            condition,
        })
    }

    /// Declare `comptime name = value` for each of the `bindings` of case
    /// `index` of `stmt` in the current scope, and record them in its plan.
    fn bind_comptime_case(
        &mut self,
        stmt: &Stmt,
        index: usize,
        bindings: &[ComptimeBinding],
        synth: &Synth,
    ) -> Result<(), TypeError> {
        let mut declarations = Vec::new();
        for binding in bindings {
            let declaration = synth.stmt(StmtKind::Comptime {
                name: binding.name.clone(),
                type_params: Vec::new(),
                ty: None,
                where_clauses: Vec::new(),
                value: synth.refresh(&binding.value),
            });
            self.check_comptime_declaration(&declaration, &binding.name)?;
            declarations.push(CheckedCommand::Bind {
                declaration: self.emitted_statement(&declaration)?,
                reads: Vec::new(),
            });
        }
        if let Some(plan) = &mut self.record_at(stmt.source_span()).match_plan {
            plan.cases[index] = declarations;
        }
        Ok(())
    }

    /// Each case's command list over its whole `subject`, and the cases as
    /// coverage reads them.
    fn case_check_lists<'a>(
        &self,
        cases: &'a [MatchCase],
        subject: &MatchSubject<'a>,
    ) -> Result<(Vec<Vec<PatternCommand<'a>>>, Vec<CoverCase>), TypeError> {
        let mut lists = Vec::new();
        let mut covers = Vec::new();
        for case in cases {
            let guarded = case.guard.is_some();
            let commands = self.case_check_list(&case.pattern, subject, guarded)?;
            covers.push(CoverCase {
                commands: commands.iter().map(CoverCommand::from).collect(),
                guarded,
                span: case.pattern.source_span(),
            });
            lists.push(commands);
        }
        Ok((lists, covers))
    }

    /// The command list of a case's `pattern` over its whole `subject`. An
    /// unguarded case over an owned rvalue tuple whose pattern is a tuple
    /// binding only `var` names, none in a `|`, takes the subject apart once
    /// it has matched, as upstream's consuming binding mode does: its bindings
    /// run together where the first one stands, after the command that takes
    /// the subject apart. A binding of a whole element names it from then on,
    /// as upstream's binds the element's owner itself, so it is made before
    /// the copies out of an element.
    fn case_check_list<'a>(
        &self,
        pattern: &'a MatchPattern,
        subject: &MatchSubject<'a>,
        guarded: bool,
    ) -> Result<Vec<PatternCommand<'a>>, TypeError> {
        let mut commands = Vec::new();
        self.build_check_list(pattern, subject, &mut commands)?;
        let consuming = !guarded
            && !subject.comptime()
            && subject.anchored == Anchored::Owned
            && matches!(pattern.kind, MatchPatternKind::Tuple(_))
            && subject.ty.tuple_elements(self.ctx).is_some()
            && var_bindings_only(pattern) == Some(true);
        let binds =
            |command: &PatternCommand| matches!(command.kind, PatternCommandKind::Bind { .. });
        let Some(at) = commands.iter().position(binds).filter(|_| consuming) else {
            return Ok(commands);
        };
        let (mut bindings, mut program): (Vec<_>, Vec<_>) = commands.into_iter().partition(binds);
        bindings.sort_by_key(|binding| binding.subject.path.len() > 1);
        let bound = (bindings.iter())
            .filter_map(|binding| match binding.subject.path.first() {
                Some(Step::Element(index)) => Some(*index),
                _ => None,
            })
            .collect();
        let consume = PatternCommand {
            subject: subject.clone(),
            kind: PatternCommandKind::Consume { bound },
        };
        program.splice(at..at, std::iter::once(consume).chain(bindings));
        Ok(program)
    }

    /// Append the commands `pattern` reads to over `subject` to `out`,
    /// upstream's `buildCheckList`: a literal or `== value` compares, `_`
    /// tests nothing, a name binds the subject by its mode, `as` binds it
    /// once its pattern has matched, a tuple or struct pattern reads each
    /// element's or field's pattern over that projection of the subject, in
    /// order, a sequence pattern tests the length and then reads each
    /// element's pattern, and `|` holds a list per alternative. Only the
    /// pattern and the types of its paths are judged: no test is typed, no
    /// name declared, and no fact recorded.
    fn build_check_list<'a>(
        &self,
        pattern: &'a MatchPattern,
        subject: &MatchSubject<'a>,
        out: &mut Vec<PatternCommand<'a>>,
    ) -> Result<(), TypeError> {
        let command = |kind| PatternCommand {
            subject: subject.clone(),
            kind,
        };
        match &pattern.kind {
            MatchPatternKind::Wildcard => Ok(()),
            MatchPatternKind::Bind { name, mode } => {
                out.push(command(PatternCommandKind::Bind {
                    name,
                    binding: Binding::from(*mode),
                }));
                Ok(())
            }
            MatchPatternKind::As {
                pattern: inner,
                name,
            } => {
                self.build_check_list(inner, subject, out)?;
                out.push(command(PatternCommandKind::Bind {
                    name,
                    binding: Binding::As,
                }));
                Ok(())
            }
            // `None` parses as a literal but is no literal pattern, as
            // upstream's `SimpleLiteralNode` builds no command for it.
            MatchPatternKind::Literal {
                value:
                    Expr {
                        kind: ExprKind::None,
                        ..
                    },
                ..
            } => Err(TypeError::MatchPattern(
                "expression is not a valid match pattern; use '==' to compare against its value"
                    .into(),
            )),
            MatchPatternKind::Literal { value, spelling }
            | MatchPatternKind::Equal { value, spelling } => {
                out.push(command(PatternCommandKind::Equal {
                    value,
                    spelling: spelling.as_deref(),
                }));
                Ok(())
            }
            MatchPatternKind::Tuple(items) => self.tuple_check_list(items, subject, out),
            MatchPatternKind::Call { head, args, kwargs } if self.is_sum_type(subject) => {
                self.enum_check_list(head, args, kwargs, subject, out)
            }
            MatchPatternKind::Call { head, args, kwargs } => {
                self.struct_check_list(head, args, kwargs, subject, out)
            }
            MatchPatternKind::Fields(fields) => self.field_check_list(fields, subject, out),
            MatchPatternKind::Or(alternatives) => {
                let alternatives = alternatives
                    .iter()
                    .map(|alternative| {
                        let mut commands = Vec::new();
                        self.build_check_list(alternative, subject, &mut commands)?;
                        Ok(commands)
                    })
                    .collect::<Result<_, TypeError>>()?;
                out.push(command(PatternCommandKind::Or(alternatives)));
                Ok(())
            }
            MatchPatternKind::Head(head) if self.is_sum_type(subject) => {
                let (case, name) = self.enum_case(head, subject)?;
                if self.is_union_declaration(subject) {
                    return Err(self.union_case_without_parentheses(subject.ty, case, &name));
                }
                out.push(command(PatternCommandKind::EnumTag { case }));
                Ok(())
            }
            MatchPatternKind::Head(head) => {
                out.push(command(PatternCommandKind::Equal {
                    value: head,
                    spelling: None,
                }));
                Ok(())
            }
            MatchPatternKind::Sequence(items) => self.sequence_check_list(items, subject, out),
        }
    }

    /// The rejection of the bare head of case `case`, named `name`, of the
    /// `union` type `ty`, whose case patterns take parentheses.
    fn union_case_without_parentheses(&self, ty: AstType, case: usize, name: &str) -> TypeError {
        let empty = self.enum_case_payload(ty, case).is_ok_and(|payload| {
            payload
                .tuple_elements(self.ctx)
                .is_some_and(|elements| elements.is_empty())
        });
        TypeError::MatchPattern(if empty {
            format!(
                "union case '{name}' requires a payload pattern in parentheses; write '.{name}()'"
            )
        } else {
            format!(
                "union case '{name}' requires a payload pattern in parentheses; use '.{name}(_)' to ignore the payload"
            )
        })
    }

    /// `(p0, p1, ...)` over a tuple subject of the same arity: each
    /// element's pattern over `subject[i]`, in element order.
    fn tuple_check_list<'a>(
        &self,
        items: &'a [MatchPattern],
        subject: &MatchSubject<'a>,
        out: &mut Vec<PatternCommand<'a>>,
    ) -> Result<(), TypeError> {
        let Some(elements) = subject.ty.tuple_elements(self.ctx) else {
            return Err(TypeError::MatchPattern(format!(
                "expected a tuple type to match against, got '{}'",
                subject.ty.display(self.printer())
            )));
        };
        if elements.len() != items.len() {
            return Err(TypeError::MatchPattern(format!(
                "cannot match value of '{}' of {} elements against a pattern with {} elements",
                subject.ty.display(self.printer()),
                elements.len(),
                items.len()
            )));
        }
        for (index, (item, element)) in items.iter().zip(elements).enumerate() {
            let child = subject.project(Step::Element(index), element);
            self.build_check_list(item, &child, out)?;
        }
        Ok(())
    }

    /// `[p0, p1, ...]` over a `Sized` subject: one length test, upstream's
    /// `list_length_matches` against the pattern's arity (a minimum when a
    /// star is present), then each element's pattern over its path, in
    /// element order, each path read at the first command that needs it:
    /// `subject[i]` before the star, `subject[subject.__len__() - k]` after
    /// it, and the star's own pattern over the slice
    /// `subject[i:subject.__len__() - k]`. The subject's declared
    /// conformance decides, not its methods; the getters are the
    /// subscripts' own selections.
    fn sequence_check_list<'a>(
        &self,
        items: &'a [SequencePattern],
        subject: &MatchSubject<'a>,
        out: &mut Vec<PatternCommand<'a>>,
    ) -> Result<(), TypeError> {
        self.require_sized(subject.ty)?;
        let count = items.len();
        let star = items
            .iter()
            .position(|item| matches!(item, SequencePattern::Star(_)));
        if subject.comptime() && star.is_some() {
            return Err(TypeError::Unsupported(
                "a starred sequence pattern in 'comptime match'".into(),
            ));
        }
        out.push(PatternCommand {
            subject: subject.clone(),
            kind: PatternCommandKind::ListLength {
                minimum: count - usize::from(star.is_some()),
                exact: star.is_none(),
            },
        });
        for (index, item) in items.iter().enumerate() {
            let step = match star {
                Some(star) if index == star => Step::SequenceSlice {
                    start: index,
                    end_offset: count - index - 1,
                },
                Some(star) if index > star => Step::SequenceFromEnd(count - index),
                _ => Step::SequenceElement(index),
            };
            let pattern = item.pattern();
            if matches!(pattern.kind, MatchPatternKind::Wildcard) {
                continue;
            }
            let child = self.sequence_path(subject, step, pattern)?;
            self.build_check_list(pattern, &child, out)?;
        }
        Ok(())
    }

    /// The element, element from the end, or slice `step` of the sequence
    /// `subject`, which `pattern` matches: typed by its subscript's result,
    /// evaluated without being read (upstream's `EC_TypeOf` path value),
    /// and a subject value of its own. The read itself is made by the
    /// first command that needs it.
    fn sequence_path<'s>(
        &self,
        subject: &MatchSubject<'s>,
        step: Step,
        pattern: &MatchPattern,
    ) -> Result<MatchSubject<'s>, TypeError> {
        let mut child = subject.read(
            step,
            AstType::error(self.ctx),
            ElementRead {
                by_reference: subject.paths.mutable_reads,
                moves: root_bindings(pattern) <= 1,
            },
        );
        child.ty = self.evaluating(|| {
            let _position = child.comptime().then(|| self.comptime_position());
            self.infer(&child.value())
        })?;
        child.valued = true;
        Ok(child)
    }

    /// `Name(field=p, ...)` over a subject of the nominal type `Name`: no
    /// positional argument, then the field patterns. The head names the
    /// type; it runs no constructor. A member head names no type here: the
    /// subject is no enum to select its case.
    fn struct_check_list<'a>(
        &self,
        head: &Expr,
        args: &[MatchPattern],
        kwargs: &'a [(String, MatchPattern)],
        subject: &MatchSubject<'a>,
        out: &mut Vec<PatternCommand<'a>>,
    ) -> Result<(), TypeError> {
        let Some(name) = (match &head.kind {
            ExprKind::Identifier(name) => Some(name.as_str()),
            _ => head.bracket_application().map(|(name, _)| name),
        }) else {
            return Err(TypeError::MatchPattern(match &head.kind {
                ExprKind::Member { object, .. } if is_contextual(object) => {
                    "cannot resolve inferred member without a contextual type".to_string()
                }
                ExprKind::Member { object, field } => {
                    format!(
                        "'{}' value has no attribute '{field}'",
                        head_spelling(object)
                    )
                }
                _ => "a pattern head must name a struct type or an enum case".to_string(),
            }));
        };
        if !args.is_empty() {
            return Err(TypeError::MatchPattern(
                "struct patterns do not support positional or unpacked arguments".into(),
            ));
        }
        let matches_head = (subject.ty.non_pointer_struct(self.ctx)).is_some_and(|applied| {
            applied.symbol == *name || applied.symbol.rsplit('$').next() == Some(name)
        });
        if !matches_head {
            return Err(TypeError::MatchPattern(format!(
                "cannot match value of type '{}' against pattern type '{name}'",
                subject.ty.display(self.printer())
            )));
        }
        self.field_check_list(kwargs, subject, out)
    }

    /// `.Case(p)` or `Owner.Case(p)` over a `SumType` subject, checked in
    /// upstream's order: the head's shape and owner, the case, that the
    /// subject is `UnionLike`, its payload type, then the payload pattern.
    /// The tag test, then the pattern over the payload
    /// `subject._unsafe_get_union_payload[case]()`. Over a `union`
    /// declaration one subpattern matches the whole payload, and any other
    /// count forms one tuple pattern over it: `.eof()` matches the empty
    /// tuple, and `.span(a, b)` the elements of a `Tuple[Int, Int]`
    /// payload. Over any other conformer the case takes upstream's enum
    /// rule (`enum_case_subpattern`).
    fn enum_check_list<'a>(
        &self,
        head: &Expr,
        args: &'a [MatchPattern],
        kwargs: &'a [(String, MatchPattern)],
        subject: &MatchSubject<'a>,
        out: &mut Vec<PatternCommand<'a>>,
    ) -> Result<(), TypeError> {
        if !matches!(head.kind, ExprKind::Member { .. }) {
            return Err(TypeError::MatchPattern(
                "enum case pattern must be written as 'Type.Case(...)' or '.Case(...)'".into(),
            ));
        }
        let (case, name) = self.enum_case(head, subject)?;
        if !self.is_union_like(subject) {
            return Err(TypeError::MatchPattern(format!(
                "enum case '{name}' has no associated value"
            )));
        }
        let payload = self.enum_case_payload(subject.ty, case)?;
        // The one subpattern over the whole payload, or none when several (or
        // no) subpatterns form a tuple pattern over it.
        let pattern = if !self.is_union_declaration(subject) {
            Some(enum_case_subpattern(
                self.ctx, &name, payload, args, kwargs,
            )?)
        } else if !kwargs.is_empty() {
            return Err(TypeError::MatchPattern(
                "union case patterns do not support keyword arguments; match a struct payload by its fields".into(),
            ));
        } else if let [pattern] = args {
            Some(pattern)
        } else {
            None
        };
        out.push(PatternCommand {
            subject: subject.clone(),
            kind: PatternCommandKind::EnumTag { case },
        });
        let child = subject.read(
            Step::EnumPayload(case),
            payload,
            ElementRead {
                by_reference: subject.paths.mutable_reads && !subject.rvalue,
                moves: pattern.map_or(0, root_bindings) <= 1,
            },
        );
        match pattern {
            Some(pattern) => self.build_check_list(pattern, &child, out),
            None => self.tuple_check_list(args, &child, out),
        }
    }

    /// The case a head `.Case` or `Owner.Case` selects over the
    /// `SumType` subject, and its name. A qualified head names the
    /// subject's own type, its parameters aside, where a subject value is
    /// present (the whole subject or a sequence element), as upstream
    /// checks it; under a tuple element, field, or payload the owner goes
    /// unchecked, as upstream's.
    fn enum_case(&self, head: &Expr, subject: &MatchSubject) -> Result<(usize, String), TypeError> {
        let ExprKind::Member { object, field } = &head.kind else {
            return Err(TypeError::MatchPattern(
                "enum case pattern must be written as 'Type.Case(...)' or '.Case(...)'".into(),
            ));
        };
        if subject.valued && !is_contextual(object) {
            self.check_enum_owner(object, subject.ty)?;
        }
        Ok((self.enum_case_index(subject.ty, field)?, field.clone()))
    }

    /// Require the qualified owner `owner` of an enum case to name the
    /// subject type's nominal family, parameters ignored.
    fn check_enum_owner(&self, owner: &Expr, subject: AstType) -> Result<(), TypeError> {
        let family = |ty: AstType| {
            ty.non_pointer_struct(self.ctx)
                .map(|applied| applied.symbol.clone())
        };
        let owner_family = match &owner.kind {
            ExprKind::Identifier(name) => self
                .structs
                .get(self.ctx, name)
                .map(|_| name.clone())
                .or_else(|| {
                    self.comptime_type_operand(owner)
                        .ok()
                        .flatten()
                        .and_then(family)
                }),
            _ => self
                .comptime_type_operand(owner)
                .ok()
                .flatten()
                .or_else(|| self.member_type_operand(owner))
                .and_then(family),
        };
        if owner_family.is_some() && owner_family == family(subject) {
            return Ok(());
        }
        Err(TypeError::MatchPattern(format!(
            "cannot match value of type '{}' against enum case of type '{}'",
            subject.display(self.printer()),
            head_spelling(owner)
        )))
    }

    /// Whether `subject` is a typed value whose type declares the bundled
    /// `SumType`, which makes its patterns cases.
    fn is_sum_type(&self, subject: &MatchSubject) -> bool {
        self.conforms_to(subject.ty, LangItem::SumType.linked())
    }

    /// Whether `subject` is a typed value whose type declares the bundled
    /// `UnionLike`, whose cases carry payloads a pattern can match.
    fn is_union_like(&self, subject: &MatchSubject) -> bool {
        self.conforms_to(subject.ty, LangItem::UnionLike.linked())
    }

    /// Whether `subject` is a typed value of a `union` declaration, which
    /// declares `__Union` and whose case patterns always take parentheses:
    /// upstream's `isUnionType`, keyed on the declaration, not the trait.
    fn is_union_declaration(&self, subject: &MatchSubject) -> bool {
        self.conforms_to(subject.ty, LangItem::Union.linked())
    }

    /// The index of the case `name` in `ty`'s `_sum_case_names`, the first
    /// of a repeated name, as upstream reads it. An unknown name suggests
    /// the first case spelled the same up to ASCII case, as upstream's
    /// `lookupEnumCaseIndex` does.
    fn enum_case_index(&self, ty: AstType, name: &str) -> Result<usize, TypeError> {
        let Some(names) = self.sum_type_list(ty, "_sum_case_names")? else {
            return Err(TypeError::MatchPattern(
                "cannot match on a parametric enum type".into(),
            ));
        };
        let spelled = |case: &ParamKey| case.as_text(self.ctx).map(str::to_string);
        names
            .iter()
            .position(|case| spelled(case).is_some_and(|case| case == name))
            .ok_or_else(|| {
                let unknown = format!("'{name}' is not a case of '{}'", ty.display(self.printer()));
                TypeError::MatchPattern(
                    match names
                        .iter()
                        .filter_map(spelled)
                        .find(|case| case.eq_ignore_ascii_case(name))
                    {
                        Some(near) => format!("{unknown}; did you mean '{near}'?"),
                        None => unknown,
                    },
                )
            })
    }

    /// A payload type that names one of the subject's own parameters (`T` of
    /// `Result[T, E]`), as the subject's argument for it, which carries the
    /// bounds the declaration states. Folding the case types reads the
    /// parameter only by its declaration.
    fn subject_binder(&self, payload: AstType, subject: AstType) -> AstType {
        let ctx = &*self.ctx;
        let read = (payload.expression(ctx)).and_then(|key| key.decl_ref(ctx));
        let (Some(read), Some(subject)) = (read, subject.non_pointer_struct(ctx)) else {
            return payload;
        };
        (subject.args.iter())
            .find_map(|argument| match argument {
                PayloadTyArg::Ty(argument) => {
                    let binder = AstType(*argument).type_binder(ctx)?;
                    ((&binder.owner, binder.slot) == (&read.owner, read.slot))
                        .then_some(AstType(*argument))
                }
                PayloadTyArg::Val(_) | PayloadTyArg::Origin(_) => None,
            })
            .unwrap_or(payload)
    }

    /// The payload type of case `index` in `ty`'s `_union_case_types`, read
    /// lazily: only a payload pattern needs the list to reach its case.
    fn enum_case_payload(&self, ty: AstType, index: usize) -> Result<AstType, TypeError> {
        self.sum_type_list(ty, "_union_case_types")?
            .and_then(|types| types.into_iter().nth(index))
            .map(|payload| AstType(resolve(self.ctx, payload)))
            .map(|payload| self.subject_binder(payload, ty))
            .ok_or_else(|| {
                TypeError::MatchPattern(
                    "'_union_case_types' must be a parameter list covering every case".into(),
                )
            })
    }

    /// `{field=p, ...}` over a struct subject: each named field's pattern
    /// over `subject.field`, a field named once; a field the pattern omits
    /// matches anything.
    fn field_check_list<'a>(
        &self,
        fields: &'a [(String, MatchPattern)],
        subject: &MatchSubject<'a>,
        out: &mut Vec<PatternCommand<'a>>,
    ) -> Result<(), TypeError> {
        let mut seen = HashSet::new();
        for (field, pattern) in fields {
            if !seen.insert(field.as_str()) {
                return Err(TypeError::MatchPattern(format!(
                    "keyword argument '{field}' was already used; remove the duplicate"
                )));
            }
            let child = subject.project(Step::Field(field.clone()), AstType::error(self.ctx));
            // The field's checked type; an unknown field is the selection's
            // own rejection. The projection is typed only to read its type:
            // each command spells its own.
            let ty = self.evaluating(|| self.infer(&child.value()))?;
            let child = MatchSubject { ty, ..child };
            self.build_check_list(pattern, &child, out)?;
        }
        Ok(())
    }

    /// The node of a statement the check synthesized for a plan and
    /// entered when it checked it, which the plan names.
    fn emitted_statement(&self, statement: &Stmt) -> Result<CheckedStmtId, TypeError> {
        self.emitter
            .borrow_mut()
            .enter_statement(statement)
            .ok_or_else(|| TypeError::InvariantViolation("a planned statement has no node".into()))
    }

    /// The node of a test or condition the check synthesized for a plan,
    /// emitted here, which the plan names.
    fn emitted_expression(&self, expression: &Expr) -> Result<CheckedNodeId, TypeError> {
        self.emitter
            .borrow_mut()
            .enter_expression(expression)
            .ok_or_else(|| TypeError::InvariantViolation("a planned expression has no node".into()))
    }
}

/// Whether `pattern` matches every value of its subject's type: a wildcard
/// or a binding, at every position of a tuple or `as`, in some `|`
/// alternative, or at every named field of a struct pattern.
///
/// An enum case (a member head) tests its tag, so it is refutable.
pub fn irrefutable(pattern: &MatchPattern) -> bool {
    match &pattern.kind {
        MatchPatternKind::Wildcard | MatchPatternKind::Bind { .. } => true,
        MatchPatternKind::Tuple(items) => items.iter().all(irrefutable),
        MatchPatternKind::As { pattern, .. } => irrefutable(pattern),
        MatchPatternKind::Or(items) => items.iter().any(irrefutable),
        MatchPatternKind::Call { head, args, kwargs } => {
            (matches!(head.kind, ExprKind::Identifier(_)) || head.bracket_application().is_some())
                && args.iter().all(irrefutable)
                && kwargs.iter().all(|(_, pattern)| irrefutable(pattern))
        }
        MatchPatternKind::Fields(fields) => fields.iter().all(|(_, pattern)| irrefutable(pattern)),
        MatchPatternKind::Literal { .. }
        | MatchPatternKind::Equal { .. }
        | MatchPatternKind::Sequence(_)
        | MatchPatternKind::Head(_) => false,
    }
}

/// A statement's reachability facts, as the return and initialization
/// analyses read them: for a `match`, whether nothing falls through it,
/// and, per case, whether earlier cases already cover every value it
/// matches (none when the check recorded no plan); for a `comptime
/// assert`, whether it fails in every instance, so that nothing completes
/// past it.
#[derive(Default)]
pub(super) struct StmtReach {
    pub(super) concluded: bool,
    pub(super) unreachable: Vec<bool>,
    pub(super) fails: bool,
    /// An expression statement whose checked value is `Never`: the callee
    /// never returns, as the pin's `!kgen.never` call ends its block.
    pub(super) diverges: bool,
}

impl StmtReach {
    /// The cases of `cases` a value reaches.
    pub(super) fn reachable<'c>(
        &self,
        cases: &'c [MatchCase],
    ) -> impl Iterator<Item = &'c MatchCase> + use<'c, '_> {
        cases
            .iter()
            .enumerate()
            .filter(|(index, _)| !self.unreachable.get(*index).copied().unwrap_or(false))
            .map(|(_, case)| case)
    }
}

/// One projection of a subject: a tuple element, a struct field, one of
/// upstream's sequence paths — an element by index, an element counted
/// from the end, or the slice between a fixed prefix and suffix — or an
/// enum case's payload. `Taken` is a tuple element a consuming case took
/// out of its subject, which its hidden owner names.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Step {
    Element(usize),
    Taken(usize),
    Field(String),
    SequenceElement(usize),
    SequenceFromEnd(usize),
    SequenceSlice { start: usize, end_offset: usize },
    EnumPayload(usize),
}

/// The subject a pattern applies to: the hidden `$match<id>` reference the
/// anchor declared (or the hidden `$elem<id>` a path was read into),
/// projected by `path` to the element, field, or payload the pattern's
/// position names, with the node factory that spells it.
#[derive(Clone)]
struct MatchSubject<'a> {
    synth: &'a Synth,
    /// The statement's path ids and read mode, shared by its cases.
    paths: &'a PathTable,
    name: String,
    /// The projection's type, any reference stripped; a sequence path's is
    /// its subscript's result type.
    ty: AstType,
    /// What the anchor holds the whole subject as; a projection is never
    /// a temporary.
    anchored: Anchored,
    /// Whether the whole subject is a temporary, which every projection
    /// inherits: an enum payload read from it is immutable, as a `ref
    /// self` getter's result over an rvalue is.
    rvalue: bool,
    /// Whether this path has a subject value, as upstream's subject
    /// `CValue`: the whole subject and a sequence element or slice have
    /// one, a tuple element, field, or enum payload has none. A qualified
    /// enum case's owner is checked, and an `as` over an owned read binds
    /// it immutably, only where one is present.
    valued: bool,
    /// For an owned path read, an rvalue: whether a `var` binding takes it
    /// by transfer, being the only binding of it.
    owned: Option<bool>,
    /// Whether the subject is a `comptime match`'s, read in compile-time
    /// mode.
    reading: Reading,
    /// The path's reads (sequence elements and enum payloads), each the
    /// length of the path prefix it reads and how it is read.
    reads: Vec<(usize, ElementRead)>,
    path: Vec<Step>,
}

impl<'a> MatchSubject<'a> {
    /// The whole subject, the hidden `name` the anchor declared.
    fn root(
        synth: &'a Synth,
        paths: &'a PathTable,
        name: &str,
        ty: AstType,
        anchored: Anchored,
    ) -> Self {
        MatchSubject {
            synth,
            paths,
            name: name.to_string(),
            ty,
            anchored,
            rvalue: anchored != Anchored::Place,
            valued: true,
            owned: None,
            reading: Reading::Runtime,
            reads: Vec::new(),
            path: Vec::new(),
        }
    }

    /// The expression reading this subject: `$match<id>` under the path's
    /// subscripts, field selections, and payload reads.
    fn value(&self) -> Expr {
        let base = match &self.reading {
            Reading::Comptime(base) => base.as_ref(),
            Reading::Runtime => None,
        };
        spell(self.synth, &self.name, base, &self.path)
    }

    /// Whether this is a `comptime match` subject, read in compile-time
    /// mode.
    const fn comptime(&self) -> bool {
        matches!(self.reading, Reading::Comptime(_))
    }

    /// The value a `var` binding or a later `|` alternative's assignment
    /// takes: the subject read, transferred out of an owned element read
    /// it alone binds.
    fn bound_value(&self) -> Expr {
        let value = self.value();
        if self.owned == Some(true) {
            self.synth.expr(ExprKind::Transfer(Box::new(value)))
        } else {
            value
        }
    }

    /// The subject one `step` below this one, of type `ty`.
    fn project(&self, step: Step, ty: AstType) -> Self {
        let mut path = self.path.clone();
        path.push(step);
        MatchSubject {
            synth: self.synth,
            paths: self.paths,
            name: self.name.clone(),
            ty,
            anchored: Anchored::Place,
            rvalue: self.rvalue,
            valued: false,
            owned: None,
            reading: self.reading.clone(),
            reads: self.reads.clone(),
            path,
        }
    }

    /// The unread element, slice, or payload `step` of this subject, of
    /// type `ty`, read as `element` says.
    fn read(&self, step: Step, ty: AstType, element: ElementRead) -> Self {
        let mut child = self.project(step, ty);
        child.reads.push((child.path.len(), element));
        child
    }
}

/// What a `match` anchor holds its subject as: a place it borrows, a
/// temporary it materializes, or an owned rvalue it materializes (a
/// temporary no reference lends), which a case's `var` bindings may take
/// apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Anchored {
    Place,
    Temporary,
    Owned,
}

impl Anchored {
    /// A `temporary` anchor's subject is `Owned` when `owned` says no
    /// reference lends it.
    fn of(temporary: bool, owned: impl FnOnce() -> bool) -> Self {
        if !temporary {
            Self::Place
        } else if owned() {
            Self::Owned
        } else {
            Self::Temporary
        }
    }
}

/// How a subject's patterns read it: at run time, or at compile time in a
/// `comptime match`, through the hidden name or the compile-time name read
/// in its place (`T`, `Self.n`).
#[derive(Clone)]
enum Reading {
    Runtime,
    Comptime(Option<Expr>),
}

/// One step of a pattern over its path, upstream's `PatternCommand`: a test
/// of the value `subject` is, a name bound to it, or a `|` over it.
struct PatternCommand<'a> {
    subject: MatchSubject<'a>,
    kind: PatternCommandKind<'a>,
}

enum PatternCommandKind<'a> {
    /// Compare with `value`, whose literal `spelling` keys its coverage.
    Equal {
        value: &'a Expr,
        spelling: Option<&'a str>,
    },
    /// Test for a sum type's case, by its index.
    EnumTag {
        case: usize,
    },
    /// Test a sequence's length, `minimum` or, when `exact`, just that.
    ListLength {
        minimum: usize,
        exact: bool,
    },
    Bind {
        name: &'a str,
        binding: Binding,
    },
    /// Take a consuming case's tuple subject apart, a binding being under
    /// each element in `bound`.
    Consume {
        bound: HashSet<usize>,
    },
    Or(Vec<Vec<PatternCommand<'a>>>),
}

impl From<&PatternCommand<'_>> for CoverCommand {
    /// The command as coverage reads it. A consuming case's destructure binds
    /// the whole subject.
    fn from(command: &PatternCommand) -> Self {
        let path = command.subject.path.clone();
        match &command.kind {
            PatternCommandKind::Equal { spelling, .. } => Self::Equal {
                path,
                spelling: spelling.map(str::to_string),
            },
            PatternCommandKind::EnumTag { case } => Self::EnumTag { path, case: *case },
            PatternCommandKind::ListLength { .. } => Self::ListLength { path },
            PatternCommandKind::Bind { .. } | PatternCommandKind::Consume { .. } => {
                Self::Bind { path }
            }
            PatternCommandKind::Or(alternatives) => Self::Or(
                (alternatives.iter())
                    .map(|commands| commands.iter().map(Self::from).collect())
                    .collect(),
            ),
        }
    }
}

/// The value of a `case` condition, as [`Checker::anchor_case`] holds it.
struct CaseAnchor {
    synth: Synth,
    paths: PathTable,
    name: String,
    declaration: Stmt,
    ty: AstType,
    anchored: Anchored,
}

/// A statement's pattern paths from its subject, each numbered once, as
/// upstream uniques its `PatternPath`s per `match`, and how its path reads
/// are made: keeping the subject's capability when some case binds by
/// reference (`mutable_reads`), so that the reads of one path have one type
/// across the cases, which a cluster shares.
struct PathTable {
    ids: RefCell<Vec<Vec<Step>>>,
    mutable_reads: bool,
}

impl PathTable {
    const fn new(mutable_reads: bool) -> Self {
        Self {
            ids: RefCell::new(Vec::new()),
            mutable_reads,
        }
    }

    /// The id of `path`, numbered on its first use.
    fn id(&self, path: &[Step]) -> u32 {
        let mut paths = self.ids.borrow_mut();
        let index = paths
            .iter()
            .position(|known| known == path)
            .unwrap_or_else(|| {
                paths.push(path.to_vec());
                paths.len() - 1
            });
        u32::try_from(index).unwrap_or(u32::MAX)
    }
}

/// A `comptime match` case before its body is checked: the names it binds
/// and its condition with what it proves, none when it always matches.
struct ComptimeCase {
    bindings: Vec<ComptimeBinding>,
    condition: Option<(Expr, CompiledCondition)>,
}

/// A name a `comptime match` pattern binds and the compile-time value it
/// denotes.
#[derive(Clone)]
struct ComptimeBinding {
    name: String,
    value: Expr,
}

/// How a pattern binds a name: the source modes, and `as`, which keeps the
/// subject's capability as `ref` does but may name a temporary of any type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Binding {
    Bare,
    Var,
    Ref,
    As,
}

impl From<BindingMode> for Binding {
    fn from(mode: BindingMode) -> Self {
        match mode {
            BindingMode::Immutable => Self::Bare,
            BindingMode::Var => Self::Var,
            BindingMode::Ref => Self::Ref,
        }
    }
}

/// How an unread sequence element or enum payload is read: by a reference
/// with the subject's capability when its pattern binds by reference, and,
/// when owned, moved into a `var` binding when its pattern binds it once.
#[derive(Clone, Copy)]
struct ElementRead {
    by_reference: bool,
    moves: bool,
}

/// The expression reading `name`, or the compile-time name `base` in its
/// place, under `steps`, each sequence step spelled as upstream's path
/// values are: an element from the end and a slice's end read the parent's
/// `__len__` afresh, and a payload is the getter
/// `parent._unsafe_get_union_payload[case]()`.
fn spell(synth: &Synth, name: &str, base: Option<&Expr>, steps: &[Step]) -> Expr {
    // `parent.__len__() - offset`, the parent being `steps[..depth]`, read
    // afresh.
    let length_minus = |depth: usize, offset: usize| {
        let length = synth.expr(ExprKind::MethodCall {
            object: Box::new(spell(synth, name, base, &steps[..depth])),
            method: "__len__".to_string(),
            args: Vec::new(),
            kwargs: Vec::new(),
        });
        synth.expr(ExprKind::Infix(
            InfixOp::Sub,
            Box::new(length),
            Box::new(synth.int(offset)),
        ))
    };
    let mut value = base.map_or_else(|| synth.identifier(name), |base| synth.refresh(base));
    for (at, step) in steps.iter().enumerate() {
        let object = Box::new(value);
        value = match step {
            Step::Taken(_) => *object,
            Step::Element(index) | Step::SequenceElement(index) => synth.expr(ExprKind::Index {
                object,
                index: Box::new(synth.int(*index)),
            }),
            Step::SequenceFromEnd(offset) => synth.expr(ExprKind::Index {
                object,
                index: Box::new(length_minus(at, *offset)),
            }),
            Step::SequenceSlice { start, end_offset } => synth.expr(ExprKind::Index {
                object,
                index: Box::new(synth.expr(ExprKind::SliceLiteral {
                    lower: Some(Box::new(synth.int(*start))),
                    upper: (*end_offset != 0).then(|| Box::new(length_minus(at, *end_offset))),
                    step: None,
                })),
            }),
            Step::Field(field) => synth.expr(ExprKind::Member {
                object,
                field: field.clone(),
            }),
            Step::EnumPayload(case) => synth.expr(ExprKind::Invoke {
                callee: Box::new(synth.expr(ExprKind::Member {
                    object,
                    field: "_unsafe_get_union_payload".to_string(),
                })),
                param_args: vec![mojito_ast::ast::ParamArg::Value(synth.int(*case))],
                args: Vec::new(),
                kwargs: Vec::new(),
            }),
        };
    }
    value
}

/// Whether `object` is the leading-dot head's contextual sentinel.
fn is_contextual(object: &Expr) -> bool {
    matches!(&object.kind, ExprKind::Identifier(name) if name == mojito_ast::ast::CONTEXTUAL_SENTINEL)
}

/// A pattern head's owner as a diagnostic spells it: its names joined by
/// dots, an application by its name.
fn head_spelling(owner: &Expr) -> String {
    match &owner.kind {
        ExprKind::Identifier(name) => name.clone(),
        ExprKind::Member { object, field } => format!("{}.{field}", head_spelling(object)),
        _ if let Some((name, _)) = owner.bracket_application() => name.to_string(),
        _ => "pattern head".to_string(),
    }
}

/// Whether `pattern` binds a name by `ref` or `as`, which keep the subject's
/// own capability and so need the subject borrowed as the place allows.
fn binds_by_reference(pattern: &MatchPattern) -> bool {
    match &pattern.kind {
        MatchPatternKind::Bind { mode, .. } => *mode == BindingMode::Ref,
        MatchPatternKind::As { .. } => true,
        MatchPatternKind::Tuple(items) | MatchPatternKind::Or(items) => {
            items.iter().any(binds_by_reference)
        }
        MatchPatternKind::Call { args, kwargs, .. } => {
            args.iter().any(binds_by_reference)
                || kwargs
                    .iter()
                    .any(|(_, pattern)| binds_by_reference(pattern))
        }
        MatchPatternKind::Fields(fields) => fields
            .iter()
            .any(|(_, pattern)| binds_by_reference(pattern)),
        MatchPatternKind::Sequence(items) => {
            items.iter().any(|item| binds_by_reference(item.pattern()))
        }
        MatchPatternKind::Wildcard
        | MatchPatternKind::Literal { .. }
        | MatchPatternKind::Equal { .. }
        | MatchPatternKind::Head(_) => false,
    }
}

/// Whether every name `pattern` binds is a `var` binding outside any `|`:
/// `Some(true)` when it binds one, `Some(false)` when it binds none, and
/// `None` when it binds some other way, as upstream keeps the subject of
/// such a case whole.
fn var_bindings_only(pattern: &MatchPattern) -> Option<bool> {
    match &pattern.kind {
        MatchPatternKind::Bind { mode, .. } => (*mode == BindingMode::Var).then_some(true),
        MatchPatternKind::As { .. } => None,
        MatchPatternKind::Or(alternatives) => {
            all_var_bindings_only(alternatives).filter(|binds| !binds)
        }
        MatchPatternKind::Tuple(items) => all_var_bindings_only(items),
        MatchPatternKind::Call { args, kwargs, .. } => {
            all_var_bindings_only(args.iter().chain(kwargs.iter().map(|(_, pattern)| pattern)))
        }
        MatchPatternKind::Fields(fields) => {
            all_var_bindings_only(fields.iter().map(|(_, pattern)| pattern))
        }
        MatchPatternKind::Sequence(items) => {
            all_var_bindings_only(items.iter().map(SequencePattern::pattern))
        }
        MatchPatternKind::Wildcard
        | MatchPatternKind::Literal { .. }
        | MatchPatternKind::Equal { .. }
        | MatchPatternKind::Head(_) => Some(false),
    }
}

/// [`var_bindings_only`] of `patterns` together.
fn all_var_bindings_only<'p>(patterns: impl IntoIterator<Item = &'p MatchPattern>) -> Option<bool> {
    patterns.into_iter().try_fold(false, |any, pattern| {
        var_bindings_only(pattern).map(|binds| any || binds)
    })
}

/// How many names `pattern` binds to its subject itself in any one
/// alternative: a name, an `as` and its pattern's, the most of a `|`'s
/// alternatives.
fn root_bindings(pattern: &MatchPattern) -> usize {
    match &pattern.kind {
        MatchPatternKind::Bind { .. } => 1,
        MatchPatternKind::As { pattern, .. } => 1 + root_bindings(pattern),
        MatchPatternKind::Or(alternatives) => {
            alternatives.iter().map(root_bindings).max().unwrap_or(0)
        }
        _ => 0,
    }
}

/// `conjuncts` joined left to right by `op` (`and` or `or`); none when
/// there are none.
fn conjoin(synth: &Synth, conjuncts: Vec<Expr>, op: InfixOp) -> Option<Expr> {
    conjuncts
        .into_iter()
        .reduce(|left, right| synth.expr(ExprKind::Infix(op, Box::new(left), Box::new(right))))
}

/// `guard` with each name a case binds read as the value it denotes, as a
/// guard reads upstream's `PValue` binding.
fn substitute_bindings(guard: &Expr, bindings: &[ComptimeBinding]) -> Expr {
    struct Substitute<'b>(&'b [ComptimeBinding]);

    impl mojito_ast::visit::MutVisitor for Substitute<'_> {
        fn visit_expr_mut(&mut self, expr: &mut Expr) {
            if let ExprKind::Identifier(name) = &expr.kind
                && let Some(binding) = self.0.iter().find(|binding| binding.name == *name)
            {
                *expr = binding.value.clone();
            }
        }
    }

    let mut guard = guard.clone();
    mojito_ast::visit::walk_expr_mut(&mut Substitute(bindings), &mut guard);
    guard
}

/// The one subpattern of the case `name`'s pattern over a sum type that is
/// not a `union` declaration, under upstream's enum rule
/// (`CallNode::buildEnumCheckList`): a payload-free case (an empty-tuple
/// payload) takes no parentheses, and a payload case takes exactly one
/// positional subpattern, matched over the whole payload.
fn enum_case_subpattern<'p>(
    ctx: &Context,
    name: &str,
    payload: AstType,
    args: &'p [MatchPattern],
    kwargs: &[(String, MatchPattern)],
) -> Result<&'p MatchPattern, TypeError> {
    if (payload.tuple_elements(ctx)).is_some_and(|elements| elements.is_empty()) {
        return Err(TypeError::MatchPattern(format!(
            "enum case '{name}' has no associated value"
        )));
    }
    match (args, kwargs) {
        ([pattern], []) => Ok(pattern),
        ([], []) => Err(TypeError::MatchPattern(format!(
            "enum case '{name}' requires a payload pattern inside the parentheses"
        ))),
        (_, [_, ..]) => Err(TypeError::MatchPattern(
            "enum case patterns do not support keyword arguments".into(),
        )),
        _ => Err(TypeError::MatchPattern(format!(
            "expected 1 subpattern for enum case '{name}', found {}",
            args.len()
        ))),
    }
}
