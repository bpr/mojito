//! `match` statements: the subject is anchored once, each case's pattern
//! compiles to the commands upstream's `PatternMatchBuilder` builds (tests
//! and bindings), and the plan is recorded for the checked program.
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
//! (`list_length_matches($match<id>, arity, True)`), then compiles each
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
//! `UnionLike` subject then compiles `p` over the payload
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
//! A `comptime match` compiles the same commands in compile-time mode, as
//! upstream emits its cases as one `hlcf.comptime.if`: the subject is a
//! compile-time name, or `comptime $match<id> = subject`, every path read
//! is the path's expression over it (no `$elem<id>`), each test is a
//! compile-time condition, and a bare or `as` binding is `comptime name =
//! path`, a compile-time value as upstream's `PValue` binding is. A case's
//! condition is the conjunction of its tests and its guard, in which a
//! binding reads as the value it denotes; a `|` is the disjunction of its
//! alternatives' conditions, and a name every alternative binds is the
//! value of the first alternative that matches (upstream's `POC::Cond`).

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
    CheckedCommand, CheckedNodeId, CheckedPathRead, CheckedStmtId, MatchEmission, MatchPlan,
};
use mojito_dialect::kgen::param::list;
use mojito_dialect::kgen::param::type_value::resolve;
use mojito_dialect::lit::origin::mut_cast;

impl Checker<'_> {
    /// Check `match subject:` with its `cases`: anchor the subject, compile
    /// each case's pattern to commands in a scope of its own, check its
    /// body there, and record the plan at the statement.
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
    /// compile-time value, each case compiles in compile-time mode to its
    /// condition and bindings in a scope of its own, and its body is checked
    /// there under what the condition proves, as a `comptime if` arm is. The
    /// plan is recorded at the statement for the conditional chain the
    /// elaborator decides.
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

    /// Check the `case pattern = value` condition of an `if`, `elif`, or
    /// `while` branch whose body is `body`: anchor the value, compile the
    /// pattern's commands, and check the body in the scope that holds the
    /// bindings — a sibling branch or the statement after sees none of
    /// them. The plan is recorded on the condition's value, the operand
    /// the condition's op names.
    pub(super) fn check_case_condition(
        &mut self,
        pattern: &MatchPattern,
        value: &Expr,
        body: &[Stmt],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        self.push_scope();
        let checked = self.check_case_test(
            pattern,
            value,
            (ret, in_loop),
            |_| Ok(()),
            |this| this.check_block(body, ret, in_loop),
        );
        self.pop_scope();
        checked
    }

    /// `guard cond else: orelse`, upstream's `parseGuardStmt`: the
    /// condition is tested in the current scope, so a `case` condition's
    /// bindings land there for the continuation, and a name the scope
    /// already declares is a redefinition. The `else` block is checked in
    /// a child scope before the bindings exist, and since it does not fall
    /// through (its `hlcf.unreachable` marker says so), the definite
    /// initialization after the guard is the state after the condition.
    pub(super) fn check_guard(
        &mut self,
        cond: &Condition,
        orelse: &[Stmt],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let check_else = |this: &mut Self| {
            let after = this.uninitialized.borrow().clone();
            let checked = this.check_scoped_block(orelse, ret, in_loop);
            *this.uninitialized.borrow_mut() = after;
            checked
        };
        match cond {
            Condition::Expr(value) => {
                self.register_named_bindings(value)?;
                self.expect_bool(value, "guard condition")?;
                check_else(self)
            }
            Condition::Case { pattern, value } => {
                self.check_case_test(pattern, value, (ret, in_loop), check_else, |_| Ok(()))
            }
        }
    }

    /// One `case pattern = value` test in the current scope: anchor the
    /// value, run `unbound` before the pattern binds anything, compile the
    /// pattern in upstream's consuming mode (as an unguarded case), run
    /// `bound` with its bindings in scope, and record the one-case plan at
    /// the value.
    fn check_case_test(
        &mut self,
        pattern: &MatchPattern,
        value: &Expr,
        (ret, in_loop): (Option<AstType>, bool),
        unbound: impl FnOnce(&mut Self) -> Result<(), TypeError>,
        bound: impl FnOnce(&mut Self) -> Result<(), TypeError>,
    ) -> Result<(), TypeError> {
        let synth = Synth::for_pattern(pattern, value.source.clone());
        let name = format!("$case{}", synth.parent().0);
        let read_only = !binds_by_reference(pattern);
        let paths = PathTable::new(!read_only);
        let (anchor, ty, temporary) =
            self.anchor_subject(&synth, &name, value, read_only, ret, in_loop)?;
        let anchored = Anchored::of(temporary, || self.infer_reference_value(value).is_none());
        unbound(self)?;
        let subject = MatchSubject::root(&synth, &paths, &name, ty, anchored);
        let commands = self.compile_case_pattern(pattern, &subject, false)?;
        bound(self)?;
        let (program, reads, _) = commands.into_parts();
        let plan = MatchPlan {
            anchor: Some(self.emitted_statement(&anchor)?),
            cases: vec![program],
            reads: vec![reads],
            emission: MatchEmission::default(),
            conditions: Vec::new(),
            concluded: false,
            unreachable: Vec::new(),
        };
        self.record_at(value.source_span()).match_plan = Some(plan);
        Ok(())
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
        self.check_stmt(&anchor, ret, in_loop)?;
        if !temporary && read_only {
            self.make_reference_immutable(name, &anchor, subject.source_span());
        }
        let ty = self.lookup(name).ok_or_else(|| {
            TypeError::InvariantViolation("the match subject's anchor was not declared".into())
        })?;
        let ty = self.lookup_referent(name).unwrap_or(ty);
        Ok((anchor, ty, temporary))
    }

    /// Make the reference binding `name`, declared by `declaration` over
    /// the value at `value_span`, read its referent whatever the place's
    /// capability: the binding, its type, and its borrow are immutable.
    pub(super) fn make_reference_immutable(
        &mut self,
        name: &str,
        declaration: &Stmt,
        value_span: SourceSpan,
    ) {
        self.set_binding_mutable(name, false);
        self.record_at(value_span).reference_value_use = Some(false);
        if let Some(mut reference) = self.ref_binding(name) {
            reference.origin = mut_cast(self.ctx, reference.origin, OriginMutSlot::Known(false));
            let ty = AstType(reference.handle(self.ctx));
            self.set_binding_type(name, ty);
            self.record_at(declaration.source_span()).binding_ty = Some(ty);
        }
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
        let Some(info) = self.structs.get(applied.symbol.as_str()) else {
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

    fn check_match_cases(
        &mut self,
        stmt: &Stmt,
        subject: &MatchSubject,
        anchor: &Stmt,
        cases: &[MatchCase],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let before = self.uninitialized.borrow().clone();
        let mut exits = Vec::new();
        let mut programs = Vec::new();
        let mut reads = Vec::new();
        let mut covers = Vec::new();
        for case in cases {
            (*self.uninitialized.borrow_mut()).clone_from(&before);
            self.push_scope();
            let checked = self.check_case(case, subject, ret, in_loop);
            self.pop_scope();
            let (program, case_reads, commands) = checked?.into_parts();
            programs.push(program);
            reads.push(case_reads);
            covers.push(CoverCase {
                commands,
                guarded: case.guard.is_some(),
                span: case.pattern.source_span(),
            });
            exits.push(self.uninitialized.borrow().clone());
        }
        let verdict = self.match_coverage(subject.ty, &covers, &stmt.source_span())?;
        let emission = self.plan_match_emission(subject.ty, &covers, verdict.concluding)?;
        // Nothing falls through a concluded match, as its emission seals
        // the fall-through, and no case earlier ones cover is reached.
        let reached = exits
            .into_iter()
            .zip(&verdict.unreachable)
            .filter_map(|(exit, unreachable)| (!unreachable).then_some(exit));
        let fall_through = verdict.concluding.is_none().then_some(before);
        *self.uninitialized.borrow_mut() = reached
            .chain(fall_through)
            .flatten()
            .collect::<HashSet<_>>();
        let plan = MatchPlan {
            anchor: Some(self.emitted_statement(anchor)?),
            cases: programs,
            reads,
            emission,
            conditions: Vec::new(),
            concluded: verdict.concluding.is_some(),
            unreachable: verdict.unreachable,
        };
        let mut facts = self.record_at(stmt.source_span());
        facts.match_plan = Some(plan);
        facts.statement_warnings = (!verdict.warnings.is_empty()).then_some(verdict.warnings);
        Ok(())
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

    /// [`Self::check_match_cases`] for a `comptime match`: each case's
    /// condition and bindings, and its body under the condition, then the
    /// coverage verdict, which drops the concluding case's condition, so
    /// that it is the chain's else arm, and seals the cases earlier ones
    /// cover.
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
        let mut exits = Vec::new();
        let mut programs = Vec::new();
        let mut conditions = Vec::new();
        let mut covers = Vec::new();
        let mut failed = Vec::new();
        for case in cases {
            (*self.uninitialized.borrow_mut()).clone_from(&before);
            self.push_scope();
            let checked = self.check_comptime_case(case, subject, &failed, ret, in_loop);
            self.pop_scope();
            let ComptimeCase {
                declarations,
                condition,
                constraint,
                cover,
            } = checked?;
            failed.extend(condition.clone().zip(constraint));
            programs.push(declarations);
            conditions.push(condition);
            covers.push(CoverCase {
                commands: cover,
                guarded: case.guard.is_some(),
                span: case.pattern.source_span(),
            });
            exits.push(self.uninitialized.borrow().clone());
        }
        let verdict = self.match_coverage(subject.ty, &covers, &stmt.source_span())?;
        // The concluding case's tests pass whenever it is reached, so it is
        // the else arm.
        // Its condition was checked only to evaluate the verdict.
        if let Some(condition) = verdict
            .concluding
            .and_then(|index| conditions[index].take())
        {
            self.emitter.borrow_mut().discard_unheld(&condition);
        }
        let reached = exits
            .into_iter()
            .zip(&verdict.unreachable)
            .filter_map(|(exit, unreachable)| (!unreachable).then_some(exit));
        let fall_through = verdict.concluding.is_none().then_some(before);
        *self.uninitialized.borrow_mut() = reached
            .chain(fall_through)
            .flatten()
            .collect::<HashSet<_>>();
        // The concluding case's condition, dropped above, is no node.
        let conditions = conditions
            .iter()
            .map(|condition| {
                condition
                    .as_ref()
                    .map(|condition| self.emitted_expression(condition))
                    .transpose()
            })
            .collect::<Result<_, _>>()?;
        let plan = MatchPlan {
            anchor: anchor
                .map(|anchor| self.emitted_statement(&anchor))
                .transpose()?,
            reads: vec![Vec::new(); programs.len()],
            cases: programs,
            emission: MatchEmission::default(),
            conditions,
            concluded: verdict.concluding.is_some(),
            unreachable: verdict.unreachable,
        };
        let mut facts = self.record_at(stmt.source_span());
        facts.match_plan = Some(plan);
        // A `comptime if case` branch reports no coverage warning, as
        // upstream's does not.
        let spelled_if = matches!(stmt.kind, StmtKind::ComptimeMatch { if_case: true, .. });
        facts.statement_warnings =
            (!spelled_if && !verdict.warnings.is_empty()).then_some(verdict.warnings);
        Ok(())
    }

    /// One `comptime match` case in its own scope: its pattern's tests and
    /// bindings, each binding declared as `comptime name = path`, then its
    /// guard over what the bindings denote, the conjunction of the tests
    /// and the guard checked and recorded as a `comptime if` condition,
    /// and its body under what that condition proves. The bindings, the
    /// condition (none when the case always matches), and the shapes
    /// coverage reads.
    fn check_comptime_case(
        &mut self,
        case: &MatchCase,
        subject: &MatchSubject,
        failed: &[(Expr, CompiledCondition)],
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<ComptimeCase, TypeError> {
        let synth = subject.synth;
        let mut commands = Commands::default();
        self.compile_pattern(&case.pattern, subject, Join::None, &mut commands)?;
        let mut declarations = Vec::new();
        for binding in &commands.bindings {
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
        let mut conjuncts = std::mem::take(&mut commands.conditions);
        if let Some(guard) = &case.guard {
            let guard = synth.refresh(&substitute_bindings(guard, &commands.bindings));
            self.register_named_bindings(&guard)?;
            self.check_comptime_condition(&guard, ComptimeTest::If)?;
            conjuncts.push(guard);
        }
        let condition = conjoin(synth, conjuncts, InfixOp::And);
        let constraint = condition
            .as_ref()
            .map(|condition| self.check_comptime_condition(condition, ComptimeTest::If))
            .transpose()?;
        // What the condition proves holds in this case alone, beside the
        // failure of every earlier case's condition.
        self.assume_arm(condition.as_ref().zip(constraint.as_ref()), failed)?;
        let checked = self.check_block(&case.body, ret, in_loop);
        self.pop_assumptions();
        checked?;
        Ok(ComptimeCase {
            declarations,
            condition,
            constraint,
            cover: commands.cover,
        })
    }

    /// One case in its own scope: its pattern's commands, then its body.
    fn check_case(
        &mut self,
        case: &MatchCase,
        subject: &MatchSubject,
        ret: Option<AstType>,
        in_loop: bool,
    ) -> Result<Commands, TypeError> {
        let commands = self.compile_case_pattern(&case.pattern, subject, case.guard.is_some())?;
        if let Some(guard) = &case.guard {
            self.register_named_bindings(guard)?;
            self.expect_bool(guard, "case guard")?;
        }
        self.check_block(&case.body, ret, in_loop)?;
        Ok(commands)
    }

    /// The commands a case's `pattern` compiles to over its whole
    /// `subject`. An unguarded case over an owned rvalue tuple whose
    /// pattern is a tuple binding only `var` names, none in a `|`, takes
    /// the subject apart once it has matched, as upstream's consuming
    /// binding mode does: its bindings wait until its tests are compiled
    /// (see [`Self::consume_subject`]).
    fn compile_case_pattern(
        &mut self,
        pattern: &MatchPattern,
        subject: &MatchSubject,
        guarded: bool,
    ) -> Result<Commands, TypeError> {
        let consuming = !guarded
            && subject.anchored == Anchored::Owned
            && matches!(pattern.kind, MatchPatternKind::Tuple(_))
            && subject.ty.tuple_elements(self.ctx).is_some()
            && var_bindings_only(pattern) == Some(true);
        let mut commands = Commands {
            deferred: consuming.then(Vec::new),
            ..Commands::default()
        };
        self.compile_pattern(pattern, subject, Join::None, &mut commands)?;
        if consuming {
            self.consume_subject(subject, &mut commands)?;
        }
        Ok(commands)
    }

    /// Take a consuming case's tuple `subject` apart and make its deferred
    /// bindings, as upstream's `getConsumedBindingValues`: one destructure,
    /// `var ($own<id>_0, _, ...) = $match<id>^`, takes every element out of
    /// the subject, into a hidden owner when a binding is under it and
    /// destroyed otherwise, and each binding then reads its element's
    /// owner — a whole element moves out of it, and anything under one is
    /// copied, as upstream re-reads a nested binding's path from the
    /// element's own storage. The destructure is the first of the case's
    /// bindings, in the command list and in its coverage alike.
    fn consume_subject(
        &mut self,
        subject: &MatchSubject,
        commands: &mut Commands,
    ) -> Result<(), TypeError> {
        let deferred = commands.deferred.take().unwrap_or_default();
        let Some(first) = deferred.first() else {
            return Ok(());
        };
        let arity = subject
            .ty
            .tuple_elements(self.ctx)
            .map_or(0, |elements| elements.len());
        let element = |bind: &DeferredBind| match bind.path.first() {
            Some(Step::Element(index)) => Ok(*index),
            _ => Err(TypeError::InvariantViolation(
                "a consuming case binds an element of its tuple subject".into(),
            )),
        };
        let bound = deferred
            .iter()
            .map(element)
            .collect::<Result<HashSet<_>, _>>()?;
        let synth = subject.synth;
        let value = synth.expr(ExprKind::Transfer(Box::new(
            synth.identifier(&subject.name),
        )));
        let id = value.syntax_id.0;
        let owner = |index: usize| format!("$own{id}_{index}");
        let items = (0..arity)
            .map(|index| {
                synth.target(if bound.contains(&index) {
                    DestructureTargetKind::Declare {
                        name: owner(index),
                        mode: BindingMode::Var,
                    }
                } else {
                    DestructureTargetKind::Discard
                })
            })
            .collect();
        let declaration = synth.stmt(StmtKind::Destructure {
            target: synth.target(DestructureTargetKind::Tuple(items)),
            value,
        });
        self.check_stmt(&declaration, None, false)?;
        let consume = CheckedCommand::Consume {
            declaration: self.emitted_statement(&declaration)?,
        };
        // A binding of a whole element names it from the destructure on,
        // as upstream's binds the element's owner itself, so it is made
        // before the copies out of an element.
        let mut order: Vec<usize> = (0..deferred.len()).collect();
        order.sort_by_key(|&index| deferred[index].path.len() > 1);
        let earlier = std::mem::take(&mut commands.program);
        for &index in &order {
            let bind = &deferred[index];
            let element = element(bind)?;
            let mut path = bind.path.clone();
            path[0] = Step::Taken(element);
            let whole = path.len() == 1;
            let owned = MatchSubject {
                name: owner(element),
                ty: bind.ty,
                anchored: Anchored::Place,
                rvalue: false,
                valued: false,
                owned: whole.then_some(true),
                reads: bind.reads.clone(),
                path,
                ..subject.clone()
            };
            self.bind_declaration(&bind.name, Binding::Var, &owned, Join::None, commands)?;
        }
        let binds = std::mem::replace(&mut commands.program, earlier);
        // The bindings run together where the pattern's first one was, the
        // destructure first, and their coverage moves with them: the
        // destructure's is a binding of the first one's path.
        let at = first.at;
        let mut covers = std::mem::take(&mut commands.cover);
        for (offset, bind) in deferred.iter().enumerate().rev() {
            covers.remove(bind.at + offset);
        }
        let cover = |index: usize| CoverCommand::Bind {
            path: deferred[index].path.clone(),
        };
        covers.splice(
            at..at,
            std::iter::once(cover(order[0])).chain(order.iter().map(|&index| cover(index))),
        );
        commands.cover = covers;
        commands
            .program
            .splice(at..at, std::iter::once(consume).chain(binds));
        Ok(())
    }

    /// The commands `pattern` compiles to over `subject`: a literal or
    /// `== value` compares, `_` tests nothing, a name binds the subject by
    /// its mode (through `join` inside a `|` alternative), `as` binds it
    /// once its pattern has matched, a tuple or struct pattern compiles
    /// each element's or field's pattern over that projection of the
    /// subject, in order, a sequence pattern tests the length and then
    /// compiles each element's pattern, and `|` compiles its alternatives.
    fn compile_pattern(
        &mut self,
        pattern: &MatchPattern,
        subject: &MatchSubject,
        mut join: Join<'_>,
        commands: &mut Commands,
    ) -> Result<(), TypeError> {
        match &pattern.kind {
            MatchPatternKind::Wildcard => Ok(()),
            MatchPatternKind::Bind { name, mode } => {
                self.bind_subject(name, Binding::from(*mode), subject, join, commands)
            }
            MatchPatternKind::As {
                pattern: inner,
                name,
            } => {
                self.compile_pattern(inner, subject, join.reborrow(), commands)?;
                self.bind_subject(name, Binding::As, subject, join, commands)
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
                self.equality_test(value, spelling.as_deref(), subject, commands)
            }
            MatchPatternKind::Tuple(items) => {
                self.compile_tuple_pattern(items, subject, join, commands)
            }
            MatchPatternKind::Call { head, args, kwargs } if self.is_sum_type(subject) => {
                self.compile_enum_case(head, args, kwargs, subject, join, commands)
            }
            MatchPatternKind::Call { head, args, kwargs } => {
                self.compile_struct_pattern(head, args, kwargs, subject, join, commands)
            }
            MatchPatternKind::Fields(fields) => {
                self.compile_field_patterns(fields, subject, join, commands)
            }
            MatchPatternKind::Or(alternatives) => {
                self.compile_or_pattern(alternatives, subject, join, commands)
            }
            MatchPatternKind::Head(head) if self.is_sum_type(subject) => {
                let (case, name) = self.enum_case(head, subject)?;
                if self.is_union_declaration(subject) {
                    let empty = self
                        .enum_case_payload(subject.ty, case)
                        .is_ok_and(|payload| {
                            payload
                                .tuple_elements(self.ctx)
                                .is_some_and(|elements| elements.is_empty())
                        });
                    return Err(TypeError::MatchPattern(if empty {
                        format!(
                            "union case '{name}' requires a payload pattern in parentheses; write '.{name}()'"
                        )
                    } else {
                        format!(
                            "union case '{name}' requires a payload pattern in parentheses; use '.{name}(_)' to ignore the payload"
                        )
                    }));
                }
                let (tested, reads) = self.materialize(subject, commands)?;
                self.enum_tag_test(case, &tested, reads, commands)?;
                commands.cover.push(CoverCommand::EnumTag {
                    path: subject.path.clone(),
                    case,
                });
                Ok(())
            }
            MatchPatternKind::Head(head) => self.equality_test(head, None, subject, commands),
            MatchPatternKind::Sequence(items) => {
                self.compile_sequence_pattern(items, subject, join, commands)
            }
        }
    }

    /// `p0 | p1 | ...`: each alternative's commands as a list of its own,
    /// the first that matches selecting. Every alternative binds the same
    /// names, the first's declarations being the bindings the later ones
    /// assign, each with the first's type. An alternative names a path read
    /// the commands before the `|` made, and reads afresh any other.
    fn compile_or_pattern(
        &mut self,
        alternatives: &[MatchPattern],
        subject: &MatchSubject,
        mut join: Join<'_>,
        commands: &mut Commands,
    ) -> Result<(), TypeError> {
        if subject.comptime() {
            return self.compile_comptime_or_pattern(alternatives, subject, join, commands);
        }
        let mut first: Option<Vec<String>> = None;
        let mut programs = Vec::new();
        let mut covers = Vec::new();
        for alternative in alternatives {
            let mut program = Commands {
                cached: commands.cached.clone(),
                reached: commands.reached.clone(),
                reads: std::mem::take(&mut commands.reads),
                ..Commands::default()
            };
            let mut bound = Vec::new();
            let inner = if matches!(join, Join::Assign(_)) || first.is_some() {
                Join::Assign(&mut bound)
            } else {
                Join::Declare(&mut bound)
            };
            let compiled = self.compile_pattern(alternative, subject, inner, &mut program);
            commands.reads = std::mem::take(&mut program.reads);
            compiled?;
            if let Some(first) = &first {
                if let Some(missing) = first
                    .iter()
                    .find(|name| !bound.contains(name))
                    .or_else(|| bound.iter().find(|name| !first.contains(name)))
                {
                    return Err(TypeError::MatchPattern(format!(
                        "or-pattern alternatives must bind the same names; '{missing}' is \
                         bound in one alternative but not the other"
                    )));
                }
            } else {
                first = Some(bound);
            }
            programs.push(program.program);
            covers.push(program.cover);
        }
        if let Some(names) = first {
            join.record(names);
        }
        commands
            .program
            .push(CheckedCommand::Alternatives(programs));
        commands.cover.push(CoverCommand::Or(covers));
        Ok(())
    }

    /// [`Self::compile_or_pattern`] in compile-time mode: the condition is
    /// the disjunction of the alternatives' conditions, and each name every
    /// alternative binds is the value of the first alternative that
    /// matches, `v0 if c0 else v1 if c1 else ...`, as upstream merges it
    /// into a `POC::Cond`; every alternative binds the same names at one
    /// type.
    fn compile_comptime_or_pattern(
        &mut self,
        alternatives: &[MatchPattern],
        subject: &MatchSubject,
        mut join: Join<'_>,
        commands: &mut Commands,
    ) -> Result<(), TypeError> {
        let synth = subject.synth;
        let mut compiled: Vec<(Option<Expr>, Vec<ComptimeBinding>)> = Vec::new();
        let mut covers = Vec::new();
        for alternative in alternatives {
            let mut program = Commands::default();
            let mut bound = Vec::new();
            self.compile_pattern(
                alternative,
                subject,
                Join::Declare(&mut bound),
                &mut program,
            )?;
            if let Some((_, first)) = compiled.first() {
                let first: Vec<&str> = first.iter().map(|binding| binding.name.as_str()).collect();
                if let Some(missing) = first
                    .iter()
                    .find(|name| !bound.iter().any(|bound| bound == *name))
                    .map(|name| (*name).to_string())
                    .or_else(|| {
                        bound
                            .iter()
                            .find(|name| !first.contains(&name.as_str()))
                            .cloned()
                    })
                {
                    return Err(TypeError::MatchPattern(format!(
                        "or-pattern alternatives must bind the same names; '{missing}' is \
                         bound in one alternative but not the other"
                    )));
                }
            }
            let condition = conjoin(synth, std::mem::take(&mut program.conditions), InfixOp::And);
            compiled.push((condition, program.bindings));
            covers.push(program.cover);
        }
        let conditions = compiled
            .iter()
            .map(|(condition, _)| condition.as_ref().map(|condition| synth.refresh(condition)))
            .collect::<Option<Vec<_>>>();
        let first = compiled.first().map_or_default(|(_, first)| first.clone());
        let mut names = Vec::new();
        // Each alternative's value is typed only to compare its type: the
        // merged binding holds refreshed copies.
        for binding in &first {
            let declared = self.evaluating(|| self.infer(&binding.value))?;
            let mut values = Vec::new();
            for (condition, bindings) in &compiled {
                let Some(value) = bindings.iter().find(|bound| bound.name == binding.name) else {
                    continue;
                };
                let found = self.evaluating(|| self.infer(&value.value))?;
                if !found.is_equal_canon(self.ctx, declared) {
                    return Err(TypeError::MatchPattern(format!(
                        "or-pattern binding '{}' has incompatible types across alternatives: \
                         first alternative has type '{}', this alternative has type '{}'",
                        binding.name,
                        declared.display(self.printer()),
                        found.display(self.printer())
                    )));
                }
                values.push((condition, &value.value));
            }
            let mut merged = values.pop().map(|(_, value)| synth.refresh(value));
            while let Some((condition, value)) = values.pop() {
                let value = synth.refresh(value);
                merged = Some(match (condition, merged) {
                    (Some(condition), Some(otherwise)) => synth.expr(ExprKind::IfExpr {
                        cond: Box::new(synth.refresh(condition)),
                        then_branch: Box::new(value),
                        else_branch: Box::new(otherwise),
                    }),
                    _ => value,
                });
            }
            if let Some(value) = merged {
                names.push(binding.name.clone());
                commands.bindings.push(ComptimeBinding {
                    name: binding.name.clone(),
                    value,
                });
            }
        }
        join.record(names);
        if let Some(condition) =
            conditions.and_then(|conditions| conjoin(synth, conditions, InfixOp::Or))
        {
            commands.conditions.push(condition);
        }
        // The case's condition holds the refreshed copies: each
        // alternative's own was checked only to evaluate it.
        for condition in compiled
            .iter()
            .filter_map(|(condition, _)| condition.as_ref())
        {
            self.emitter.borrow_mut().discard_unheld(condition);
        }
        commands.cover.push(CoverCommand::Or(covers));
        Ok(())
    }

    /// `(p0, p1, ...)` over a tuple subject of the same arity: each
    /// element's pattern over `subject[i]`, in element order.
    fn compile_tuple_pattern(
        &mut self,
        items: &[MatchPattern],
        subject: &MatchSubject,
        mut join: Join<'_>,
        commands: &mut Commands,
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
            self.compile_pattern(item, &child, join.reborrow(), commands)?;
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
    fn compile_sequence_pattern(
        &mut self,
        items: &[SequencePattern],
        subject: &MatchSubject,
        mut join: Join<'_>,
        commands: &mut Commands,
    ) -> Result<(), TypeError> {
        self.require_sized(subject.ty)?;
        let length_matches = LangItem::ListLengthMatches.linked();
        if !self.binds(length_matches) {
            return Err(TypeError::Unsupported(format!(
                "a sequence pattern needs the bundled '{}' module",
                LangItem::ListLengthMatches.module()
            )));
        }
        let synth = subject.synth;
        let count = items.len();
        let star = items
            .iter()
            .position(|item| matches!(item, SequencePattern::Star(_)));
        if subject.comptime() && star.is_some() {
            return Err(TypeError::Unsupported(
                "a starred sequence pattern in 'comptime match'".into(),
            ));
        }
        let (tested, reads) = self.materialize(subject, commands)?;
        let test = synth.expr(ExprKind::Call {
            name: length_matches.to_string(),
            param_args: Vec::new(),
            args: vec![
                tested.value(),
                synth.int(count - usize::from(star.is_some())),
                synth.expr(ExprKind::Bool(star.is_none())),
            ],
            kwargs: Vec::new(),
        });
        self.push_test(test, subject, commands, |test| CheckedCommand::ListLength {
            test,
            reads,
        })?;
        commands.cover.push(CoverCommand::ListLength {
            path: subject.path.clone(),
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
            self.compile_pattern(pattern, &child, join.reborrow(), commands)?;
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

    /// The subject a test or binding reads: `subject` itself, or, below a
    /// sequence element or an enum payload, the hidden `$elem<id>` holding
    /// its read under the path's remaining steps, and the chain of the
    /// case's reads the path needs, outermost first. Each read along the
    /// path is declared by this case's (or `|` alternative's) first command
    /// that needs it, as `ref $elem<id> = parent[i]` over a reference result
    /// (to read unless the match binds by reference) and `var $elem<id> =
    /// parent[i]` over an owned one, and named by every later command; the
    /// emission makes it when the first command it emits needs it.
    fn materialize<'s>(
        &mut self,
        subject: &MatchSubject<'s>,
        commands: &mut Commands,
    ) -> Result<(MatchSubject<'s>, Vec<u32>), TypeError> {
        // A compile-time path is its expression, as upstream's parameter
        // path value is.
        if subject.comptime() {
            return Ok((
                MatchSubject {
                    reads: Vec::new(),
                    ..subject.clone()
                },
                Vec::new(),
            ));
        }
        let mut base = (subject.name.clone(), 0);
        let mut last = None;
        let mut chain = Vec::new();
        for &(depth, element) in &subject.reads {
            let key = subject.path[..depth].to_vec();
            let (index, read) = if let Some(cached) = commands.cached.get(&key) {
                cached.clone()
            } else {
                let value = spell(subject.synth, &base.0, None, &subject.path[base.1..depth]);
                let (read, declaration) = self.read_path(subject.synth, value, element)?;
                let index = u32::try_from(commands.reads.len()).map_err(|_| {
                    TypeError::InvariantViolation("too many pattern path reads".into())
                })?;
                commands.reads.push(CheckedPathRead {
                    path: subject.paths.id(&key),
                    declaration: self.emitted_statement(&declaration)?,
                });
                commands.cached.insert(key.clone(), (index, read.clone()));
                (index, read)
            };
            self.reach_read(&key, &read, subject.path.get(depth), commands)?;
            chain.push(index);
            base = (read.name.clone(), depth);
            last = Some((read, element));
        }
        let Some((read, element)) = last else {
            return Ok((subject.clone(), chain));
        };
        let path = subject.path[base.1..].to_vec();
        let whole = path.is_empty();
        let subject = MatchSubject {
            synth: subject.synth,
            paths: subject.paths,
            name: read.name,
            ty: if whole { read.ty } else { subject.ty },
            anchored: Anchored::Place,
            rvalue: subject.rvalue,
            valued: whole && subject.valued,
            owned: (whole && read.owned).then_some(element.moves),
            reading: Reading::Runtime,
            reads: Vec::new(),
            path,
        };
        Ok((subject, chain))
    }

    /// Record that a command reaches the path read `read`, made at `key`,
    /// by `step` below it (or whole). An owned register-passable tuple a
    /// sequence getter returns is consumed by the first element
    /// projection upstream emits on it (`EC_TupleElement`), so a case (or
    /// `|` alternative) reaching it a second way is rejected, as upstream's
    /// "use of uninitialized value" is; an enum payload read is exempt, as
    /// upstream's `emitEnumPayloadElement` is.
    fn reach_read(
        &self,
        key: &[Step],
        read: &Read,
        step: Option<&Step>,
        commands: &mut Commands,
    ) -> Result<(), TypeError> {
        let consumed = read.owned
            && matches!(
                key.last(),
                Some(
                    Step::SequenceElement(_)
                        | Step::SequenceFromEnd(_)
                        | Step::SequenceSlice { .. }
                )
            )
            && read.ty.tuple_elements(self.ctx).is_some()
            && self.register_passability(read.ty) == super::traits::RegisterPassability::Proven;
        if !consumed {
            return Ok(());
        }
        match commands.reached.get(key) {
            Some(first) if first.as_ref() != step => Err(TypeError::Unsupported(
                "a pattern reaching two parts of a register-passable tuple that a sequence \
                 element's getter returns by value"
                    .into(),
            )),
            Some(_) => Ok(()),
            None => {
                commands.reached.insert(key.to_vec(), step.cloned());
                Ok(())
            }
        }
    }

    /// Declare the hidden `$elem<id>` over the path read `value`: a
    /// reference over a reference result, to read unless `element` binds
    /// by reference, and an owned value otherwise. The read and its
    /// declaration.
    fn read_path(
        &mut self,
        synth: &Synth,
        value: Expr,
        element: ElementRead,
    ) -> Result<(Read, Stmt), TypeError> {
        let value_span = value.source_span();
        let name = format!("$elem{}", value.syntax_id.0);
        self.infer(&value)?;
        let reference = self.infer_reference_value(&value).is_some();
        let declaration = synth.stmt(if reference {
            StmtKind::RefDecl {
                name: name.clone(),
                value,
            }
        } else {
            StmtKind::VarDecl {
                name: name.clone(),
                ty: None,
                value,
            }
        });
        self.check_stmt(&declaration, None, false)?;
        if reference && !element.by_reference {
            self.make_reference_immutable(&name, &declaration, value_span);
        }
        let ty = self
            .lookup_referent(&name)
            .or_else(|| self.lookup(&name))
            .ok_or_else(|| {
                TypeError::InvariantViolation("a pattern path read was not declared".into())
            })?;
        let read = Read {
            name,
            ty,
            owned: !reference,
        };
        Ok((read, declaration))
    }

    /// `Name(field=p, ...)` over a subject of the nominal type `Name`: no
    /// positional argument, then the field patterns. The head names the
    /// type; it runs no constructor. A member head names no type here: the
    /// subject is no enum to select its case.
    fn compile_struct_pattern(
        &mut self,
        head: &Expr,
        args: &[MatchPattern],
        kwargs: &[(String, MatchPattern)],
        subject: &MatchSubject,
        join: Join<'_>,
        commands: &mut Commands,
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
        self.compile_field_patterns(kwargs, subject, join, commands)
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
    fn compile_enum_case(
        &mut self,
        head: &Expr,
        args: &[MatchPattern],
        kwargs: &[(String, MatchPattern)],
        subject: &MatchSubject,
        join: Join<'_>,
        commands: &mut Commands,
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
        let formed;
        let pattern = if !self.is_union_declaration(subject) {
            enum_case_subpattern(self.ctx, &name, payload, args, kwargs)?
        } else if !kwargs.is_empty() {
            return Err(TypeError::MatchPattern(
                "union case patterns do not support keyword arguments; match a struct payload by its fields".into(),
            ));
        } else if let [pattern] = args {
            pattern
        } else {
            formed = MatchPattern::new(MatchPatternKind::Tuple(args.to_vec()), head.span);
            &formed
        };
        let (tested, reads) = self.materialize(subject, commands)?;
        self.enum_tag_test(case, &tested, reads, commands)?;
        commands.cover.push(CoverCommand::EnumTag {
            path: subject.path.clone(),
            case,
        });
        let child = subject.read(
            Step::EnumPayload(case),
            payload,
            ElementRead {
                by_reference: subject.paths.mutable_reads && !subject.rvalue,
                moves: root_bindings(pattern) <= 1,
            },
        );
        self.compile_pattern(pattern, &child, join, commands)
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
            ExprKind::Identifier(name) => {
                self.structs.get(name).map(|_| name.clone()).or_else(|| {
                    self.comptime_type_operand(owner)
                        .ok()
                        .flatten()
                        .and_then(family)
                })
            }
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
        let spelled = |case: &ParamKey| match case.value(self.ctx) {
            Some(PayloadValue::KgenString(case) | PayloadValue::Str(case)) => Some(case.clone()),
            _ => None,
        };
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
        let ctx = self.ctx;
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

    /// Push the tag test of `case` over `subject`, whose path needs the
    /// case's `reads`: the discriminant `var $tag<id> =
    /// subject._get_sum_discriminant()`, then `$tag<id> == case`, so that a
    /// cluster reads it once, as upstream's `emitTestableValue`; in
    /// compile-time mode the conjunct `subject._get_sum_discriminant() ==
    /// case`.
    fn enum_tag_test(
        &mut self,
        case: usize,
        subject: &MatchSubject,
        reads: Vec<u32>,
        commands: &mut Commands,
    ) -> Result<(), TypeError> {
        let synth = subject.synth;
        let discriminant = synth.expr(ExprKind::MethodCall {
            object: Box::new(subject.value()),
            method: "_get_sum_discriminant".to_string(),
            args: Vec::new(),
            kwargs: Vec::new(),
        });
        if subject.comptime() {
            let test = synth.expr(ExprKind::Infix(
                InfixOp::Eq,
                Box::new(discriminant),
                Box::new(synth.int(case)),
            ));
            self.check_comptime_condition(&test, ComptimeTest::MatchSubject)?;
            commands.conditions.push(test);
            return Ok(());
        }
        let name = format!("$tag{}", discriminant.syntax_id.0);
        let tag = synth.stmt(StmtKind::VarDecl {
            name: name.clone(),
            ty: None,
            value: discriminant,
        });
        self.check_stmt(&tag, None, false)?;
        let tag = self.emitted_statement(&tag)?;
        let test = synth.expr(ExprKind::Infix(
            InfixOp::Eq,
            Box::new(synth.identifier(&name)),
            Box::new(synth.int(case)),
        ));
        self.push_test(test, subject, commands, |test| CheckedCommand::EnumTag {
            tag,
            test,
            case,
            reads,
        })
    }

    /// Push the test `subject == value` through the selected `__eq__`,
    /// the literal operand's `spelling` keying its coverage.
    fn equality_test(
        &mut self,
        value: &Expr,
        spelling: Option<&str>,
        subject: &MatchSubject,
        commands: &mut Commands,
    ) -> Result<(), TypeError> {
        commands.cover.push(CoverCommand::Equal {
            path: subject.path.clone(),
            spelling: spelling.map(str::to_string),
        });
        let (subject, reads) = self.materialize(subject, commands)?;
        let test = subject.synth.expr(ExprKind::Infix(
            InfixOp::Eq,
            Box::new(subject.value()),
            Box::new(value.clone()),
        ));
        self.register_named_bindings(&test)?;
        self.push_test(test, &subject, commands, |test| CheckedCommand::Equal {
            test,
            reads,
        })
    }

    /// Push the test `test` over `subject`: a `Bool` the case's program
    /// branches on, or in compile-time mode a conjunct of the case's
    /// condition, a compile-time `Bool` whose dynamic operand is the pin's
    /// `match subject` rejection. A runtime test is emitted once typed, and
    /// its command names its node.
    fn push_test(
        &self,
        test: Expr,
        subject: &MatchSubject,
        commands: &mut Commands,
        planned: impl FnOnce(CheckedNodeId) -> CheckedCommand,
    ) -> Result<(), TypeError> {
        if subject.comptime() {
            self.check_comptime_condition(&test, ComptimeTest::MatchSubject)?;
            commands.conditions.push(test);
        } else {
            self.expect_bool(&test, "case pattern")?;
            commands
                .program
                .push(planned(self.emitted_expression(&test)?));
        }
        Ok(())
    }

    /// `{field=p, ...}` over a struct subject: each named field's pattern
    /// over `subject.field`, a field named once; a field the pattern omits
    /// matches anything.
    fn compile_field_patterns(
        &mut self,
        fields: &[(String, MatchPattern)],
        subject: &MatchSubject,
        mut join: Join<'_>,
        commands: &mut Commands,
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
            self.compile_pattern(pattern, &child, join.reborrow(), commands)?;
        }
        Ok(())
    }

    /// Bind `name` to the subject: a bare name is an immutable reference
    /// whatever the subject's capability, `ref` (and `as`) a reference with
    /// the subject's own, `var` a copy by the implicit-copy rule, or the
    /// transfer of an owned element read only it binds. Inside a `|`
    /// alternative only `var` binds: the first alternative declares, a
    /// later one assigns the same binding a value of the same type.
    fn bind_subject(
        &mut self,
        name: &str,
        binding: Binding,
        subject: &MatchSubject,
        join: Join<'_>,
        commands: &mut Commands,
    ) -> Result<(), TypeError> {
        commands.cover.push(CoverCommand::Bind {
            path: subject.path.clone(),
        });
        if subject.comptime() {
            return comptime_binding(name, binding, subject, join, commands);
        }
        if let Some(deferred) = &mut commands.deferred {
            deferred.push(DeferredBind {
                name: name.to_string(),
                at: commands.program.len(),
                path: subject.path.clone(),
                ty: subject.ty,
                reads: subject.reads.clone(),
            });
            return Ok(());
        }
        self.bind_declaration(name, binding, subject, join, commands)
    }

    /// The command binding `name` to `subject`, after the path reads it
    /// needs: [`Self::bind_subject`]'s declaration, or a later `|`
    /// alternative's assignment.
    fn bind_declaration(
        &mut self,
        name: &str,
        binding: Binding,
        subject: &MatchSubject,
        join: Join<'_>,
        commands: &mut Commands,
    ) -> Result<(), TypeError> {
        let (subject, reads) = self.materialize(subject, commands)?;
        let subject = &subject;
        match join {
            Join::None => {}
            Join::Declare(_) | Join::Assign(_) if binding != Binding::Var => {
                return Err(TypeError::Unsupported(format!(
                    "a bare or 'ref' binding in a '|' alternative ('{name}')"
                )));
            }
            Join::Declare(bound) => bound.push(name.to_string()),
            Join::Assign(bound) => {
                bound.push(name.to_string());
                let Some(declared) = self.lookup(name) else {
                    return Err(TypeError::MatchPattern(format!(
                        "or-pattern alternatives must bind the same names; '{name}' is bound \
                         in one alternative but not the other"
                    )));
                };
                let value = subject.bound_value();
                let found = self.infer(&value)?;
                if !found.is_equal_canon(self.ctx, declared) {
                    return Err(TypeError::MatchPattern(format!(
                        "or-pattern binding '{name}' has incompatible types across \
                         alternatives: first alternative has type '{declared}', this \
                         alternative has type '{found}'",
                        declared = declared.display(self.printer()),
                        found = found.display(self.printer())
                    )));
                }
                let assignment = subject.synth.stmt(StmtKind::Assign {
                    name: name.to_string(),
                    value,
                });
                self.check_stmt(&assignment, None, false)?;
                commands.program.push(CheckedCommand::Bind {
                    declaration: self.emitted_statement(&assignment)?,
                    reads,
                });
                return Ok(());
            }
        }
        // An `as` over an owned read with a subject value (a sequence
        // element or slice) binds the rvalue immutably, as upstream's `kBind`;
        // over a reference read it names the storage, as `kRef`. Any other
        // owned read is an rvalue, which neither `ref` nor `as` may name when
        // it is register-passable; a root temporary has its anchor's slot,
        // which `as` may name.
        let binding = if binding == Binding::As && subject.valued && subject.owned.is_some() {
            Binding::Bare
        } else {
            binding
        };
        let rvalue = match binding {
            Binding::Ref => subject.anchored != Anchored::Place || subject.owned.is_some(),
            Binding::As => subject.owned.is_some(),
            Binding::Bare | Binding::Var => false,
        };
        if rvalue && self.is_trivial_register_passable(subject.ty) {
            return Err(TypeError::NoMemoryOrigin {
                ty: subject.ty.display(self.printer()).to_string(),
                context: "'ref' binding".into(),
            });
        }
        let value = subject.value();
        let value_span = value.source_span();
        let declaration = subject.synth.stmt(match binding {
            Binding::Var => StmtKind::VarDecl {
                name: name.to_string(),
                ty: None,
                value: subject.bound_value(),
            },
            Binding::Bare | Binding::Ref | Binding::As => StmtKind::RefDecl {
                name: name.to_string(),
                value,
            },
        });
        self.check_stmt(&declaration, None, false)?;
        if binding == Binding::Bare {
            self.make_reference_immutable(name, &declaration, value_span);
        }
        commands.program.push(CheckedCommand::Bind {
            declaration: self.emitted_statement(&declaration)?,
            reads,
        });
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

/// A case's commands as they are collected: its command list in pattern
/// order, each command's shape at its path aligned with it (as coverage
/// reads upstream's command list), the case's path reads, and the reads
/// visible here by path, as upstream's per-path values — inside a `|`
/// alternative, those made before it too — with the step each read was
/// first reached by below it (`None` for the whole read).
/// In compile-time mode the tests are `conditions` and the bindings
/// `bindings` instead.
/// In a consuming case the bindings are `deferred` until its tests are
/// compiled and its subject taken apart.
#[derive(Default)]
struct Commands {
    program: Vec<CheckedCommand>,
    cover: Vec<CoverCommand>,
    reads: Vec<CheckedPathRead>,
    cached: HashMap<Vec<Step>, (u32, Read)>,
    reached: HashMap<Vec<Step>, Option<Step>>,
    conditions: Vec<Expr>,
    bindings: Vec<ComptimeBinding>,
    deferred: Option<Vec<DeferredBind>>,
}

impl Commands {
    /// The command list the case runs, its path reads, and the shapes
    /// coverage reads.
    fn into_parts(self) -> (Vec<CheckedCommand>, Vec<CheckedPathRead>, Vec<CoverCommand>) {
        (self.program, self.reads, self.cover)
    }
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

/// One checked `comptime match` case: its binding declarations, its
/// condition (none when it always matches), and the shapes coverage reads.
struct ComptimeCase {
    declarations: Vec<CheckedCommand>,
    condition: Option<Expr>,
    constraint: Option<CompiledCondition>,
    cover: Vec<CoverCommand>,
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

/// How a binding joins a `|` pattern's alternatives: outside one it
/// declares; in the first alternative it declares and is noted; in a later
/// alternative it assigns the first's binding and is noted, so the
/// alternatives' names can be compared.
enum Join<'a> {
    None,
    Declare(&'a mut Vec<String>),
    Assign(&'a mut Vec<String>),
}

impl Join<'_> {
    /// The same join for a nested pattern's bindings.
    const fn reborrow(&mut self) -> Join<'_> {
        match self {
            Join::None => Join::None,
            Join::Declare(bound) => Join::Declare(bound),
            Join::Assign(bound) => Join::Assign(bound),
        }
    }

    /// Note `names`, a nested `|`'s joined bindings, as this join's.
    fn record(&mut self, names: Vec<String>) {
        match self {
            Join::None => {}
            Join::Declare(bound) | Join::Assign(bound) => bound.extend(names),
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

/// A `var` binding of a consuming case, made once the subject is taken
/// apart: its name, the subject it binds before that, and the position in
/// the case's command list it takes.
struct DeferredBind {
    name: String,
    at: usize,
    path: Vec<Step>,
    ty: AstType,
    reads: Vec<(usize, ElementRead)>,
}

/// One path read a case made: the hidden name holding it, its type,
/// and whether it is an owned value rather than a reference.
#[derive(Clone)]
struct Read {
    name: String,
    ty: AstType,
    owned: bool,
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

/// Bind `name` to the compile-time `subject` of a `comptime match`: a bare
/// or `as` binding is the path's value, noted for a `|` alternative's
/// merge; `var` and `ref` bindings are the pin's rejections.
fn comptime_binding(
    name: &str,
    binding: Binding,
    subject: &MatchSubject,
    join: Join<'_>,
    commands: &mut Commands,
) -> Result<(), TypeError> {
    match binding {
        Binding::Var => Err(TypeError::MatchPattern(
            "'var' bindings are not supported in 'comptime match'".into(),
        )),
        Binding::Ref => Err(TypeError::MatchPattern(
            "'ref' bindings are not supported in 'comptime match'".into(),
        )),
        Binding::Bare | Binding::As => {
            if let Join::Declare(bound) | Join::Assign(bound) = join {
                bound.push(name.to_string());
            }
            commands.bindings.push(ComptimeBinding {
                name: name.to_string(),
                value: subject.value(),
            });
            Ok(())
        }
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
