//! A case's commands as they are emitted, the counterpart of
//! `PatternEmitState` of upstream's `ExprPatterns.cpp` and of `emitCases`
//! and `emitCaseCluster` of its `ParserStmts.cpp`.
//!
//! The cases of a `match` are checked in the order its [`MatchEmission`]
//! emits them: a case alone, or a cluster, whose shared value is read once
//! and whose groups each run their first member's leading test and then
//! their members. A case runs its tests in order, each after the path reads
//! it needs and with the path reads of its bindings, then declares its
//! bindings, then checks its guard and its body, so that a test sees none
//! of the names its pattern binds and an error is found where upstream
//! finds it.
//!
//! A `|` runs the tests of each of its alternatives, compares the names and
//! types they bind, and declares those names with the case's other bindings.
//!
//! In compile-time mode a list of commands is a condition and the values its
//! names denote ([`Checker::comptime_condition`]).

use super::{
    AstType, Binding, BindingMode, CheckedCommand, CheckedPathRead, CheckedStmtId, Checker,
    ComptimeBinding, ComptimeTest, DestructureTargetKind, ElementRead, Expr, ExprKind, InfixOp,
    LangItem, MatchCase, MatchEmission, MatchSubject, OwnerId, PatternCommand, PatternCommandKind,
    Reading, Step, Stmt, StmtKind, Synth, TypeError, conjoin, spell,
};
use mojito_checked::checked::{CaseCluster, CheckedNodeId, CommandRef, EmittedArm, ResidualCase};
use mojito_checked::steps::Suite;
use std::collections::{HashMap, HashSet};

/// A runtime `match` whose cases are being emitted: each case's command list
/// and what it has emitted of it, and the definite initialization each case
/// starts from (`before`) and leaves (`exits`).
pub(super) struct OpenMatch<'m, 's> {
    pub(super) stmt: &'m Stmt,
    pub(super) cases: &'m [MatchCase],
    pub(super) lists: &'m [Vec<PatternCommand<'s>>],
    pub(super) states: Vec<CaseState>,
    pub(super) before: HashSet<OwnerId>,
    pub(super) exits: Vec<HashSet<OwnerId>>,
    pub(super) ret: Option<AstType>,
    pub(super) in_loop: bool,
}

/// What a case, or a `|` alternative, has emitted of its command list.
pub(super) struct CaseState {
    /// By the command's index in the list.
    program: Vec<Option<CheckedCommand>>,
    /// The case's path reads, its alternatives' included.
    reads: Vec<CheckedPathRead>,
    values: PathValues,
    /// The value a cluster read for the command at an index, which its test
    /// compares.
    testable: Option<(usize, Testable)>,
    /// The name stem of the owners a consuming case took its subject's
    /// elements into.
    owners: Option<String>,
    /// By the index of a `|` whose tests are emitted, its alternatives, whose
    /// bindings wait for the case's.
    alternatives: HashMap<usize, Vec<Self>>,
}

impl CaseState {
    /// The state of a list of `commands` commands, none emitted.
    pub(super) fn new(commands: usize) -> Self {
        Self {
            program: vec![None; commands],
            reads: Vec::new(),
            values: PathValues::default(),
            testable: None,
            owners: None,
            alternatives: HashMap::new(),
        }
    }

    /// The command list the case runs and its path reads.
    fn into_parts(self) -> Result<(Vec<CheckedCommand>, Vec<CheckedPathRead>), TypeError> {
        let program = self.program.into_iter().collect::<Option<_>>();
        program.map(|program| (program, self.reads)).ok_or_else(|| {
            TypeError::InvariantViolation("a pattern command was not emitted".into())
        })
    }

    /// The state of an alternative of `commands` commands: it names the path
    /// reads made so far, and reads afresh any other.
    fn alternative(&self, commands: usize) -> Self {
        Self {
            values: self.values.clone(),
            ..Self::new(commands)
        }
    }
}

/// A command of a case whose turn has not come.
pub(super) const fn unemitted_command() -> CheckedCommand {
    CheckedCommand::Equal {
        test: CheckedNodeId::MISSING,
        reads: Vec::new(),
    }
}

impl Checker<'_> {
    /// Emit the cases `emission` lists, upstream's `emitCases`.
    pub(super) fn emit_match_cases(
        &mut self,
        open: &mut OpenMatch,
        emission: &MatchEmission,
    ) -> Result<(), TypeError> {
        emission.arms.iter().try_for_each(|arm| match arm {
            EmittedArm::Case(entry) => self.emit_case(open, entry),
            EmittedArm::Cluster(cluster) => self.emit_match_cluster(open, cluster),
        })
    }

    /// Emit the command list `commands` in the order `order` lists it, first
    /// its tests and then its bindings. A command `order` leaves out, which
    /// its cluster tested for every member of its group, is emitted first
    /// unless the cluster did so.
    pub(super) fn emit_commands(
        &mut self,
        commands: &[PatternCommand],
        order: &[usize],
        state: &mut CaseState,
    ) -> Result<(), TypeError> {
        let shared = (0..commands.len()).filter(|index| !order.contains(index));
        let order: Vec<usize> = shared.chain(order.iter().copied()).collect();
        self.emit_tests(commands, &order, state)?;
        self.materialize_bindings(commands, &order, Join::None, state)
    }

    /// [`Self::emit_commands`] of a whole list, in its own order: the
    /// commands and path reads of a case that stands in no cluster.
    pub(super) fn emit_command_list(
        &mut self,
        commands: &[PatternCommand],
    ) -> Result<(Vec<CheckedCommand>, Vec<CheckedPathRead>), TypeError> {
        let mut state = CaseState::new(commands.len());
        let order: Vec<usize> = (0..commands.len()).collect();
        self.emit_commands(commands, &order, &mut state)?;
        state.into_parts()
    }

    /// The condition of `commands` in compile-time mode, upstream's
    /// `emitComptimeCondition`: each test checked and appended to
    /// `conditions`, whose conjunction it is, and the value each name denotes
    /// appended to `bindings`. A name binds to read: `var` and `ref` are the
    /// pin's rejections.
    pub(super) fn comptime_condition(
        &mut self,
        commands: &[PatternCommand],
        conditions: &mut Vec<Expr>,
        bindings: &mut Vec<ComptimeBinding>,
    ) -> Result<(), TypeError> {
        for command in commands {
            let subject = &command.subject;
            match &command.kind {
                PatternCommandKind::Bind { name, binding } => {
                    let refused = match binding {
                        Binding::Var => "var",
                        Binding::Ref => "ref",
                        Binding::Bare | Binding::As => {
                            bindings.push(ComptimeBinding {
                                name: (*name).to_string(),
                                value: subject.value(),
                            });
                            continue;
                        }
                    };
                    return Err(TypeError::MatchPattern(format!(
                        "'{refused}' bindings are not supported in 'comptime match'"
                    )));
                }
                PatternCommandKind::Or(alternatives) => {
                    self.comptime_or_condition(subject.synth, alternatives, conditions, bindings)?;
                }
                PatternCommandKind::Consume { .. } => {}
                PatternCommandKind::EnumTag { .. } => {
                    let value = discriminant(subject.synth, subject.value());
                    conditions.push(self.comptime_test(command, value)?);
                }
                PatternCommandKind::Equal { .. } | PatternCommandKind::ListLength { .. } => {
                    conditions.push(self.comptime_test(command, subject.value())?);
                }
            }
        }
        Ok(())
    }

    /// One case entry of `open`, upstream's `emitCaseBody` after its
    /// commands: in a scope of its own, the commands it still runs, which
    /// complete the case's part of the plan, then its guard and its body. A
    /// case earlier ones cover is checked as any other.
    fn emit_case(&mut self, open: &mut OpenMatch, entry: &ResidualCase) -> Result<(), TypeError> {
        let index = entry.case;
        (*self.uninitialized.borrow_mut()).clone_from(&open.before);
        self.push_scope();
        let checked = self.emit_case_body(open, entry);
        self.pop_scope();
        checked?;
        open.exits[index].clone_from(&self.uninitialized.borrow());
        Ok(())
    }

    /// [`Self::emit_case`] in the case's scope.
    fn emit_case_body(
        &mut self,
        open: &mut OpenMatch,
        entry: &ResidualCase,
    ) -> Result<(), TypeError> {
        let index = entry.case;
        let case = &open.cases[index];
        let mut state = std::mem::replace(&mut open.states[index], CaseState::new(0));
        self.emit_commands(&open.lists[index], &entry.commands, &mut state)?;
        let (program, reads) = state.into_parts()?;
        if let Some(plan) = &mut self.record_at(open.stmt.source_span()).match_plan {
            plan.cases[index] = program;
            plan.reads[index] = reads;
        }
        if let Some(guard) = &case.guard {
            self.register_named_bindings(guard)?;
            self.expect_bool(guard, "case guard")?;
        }
        self.check_suite(Suite::Case(index), &case.body, open.ret, open.in_loop)
    }

    /// The cases of `cluster`, which share a leading test, upstream's
    /// `emitCaseCluster`: the value the first tested member reads, then each
    /// group's test and its members, then the complement. What the cluster
    /// reads is declared around its cases.
    fn emit_match_cluster(
        &mut self,
        open: &mut OpenMatch,
        cluster: &CaseCluster,
    ) -> Result<(), TypeError> {
        let CommandRef { case, command } = cluster.tested;
        (*self.uninitialized.borrow_mut()).clone_from(&open.before);
        let tested = &open.lists[case][command];
        let value = self.testable_value(tested, &mut open.states[case])?;
        let read = value.untested(&tested.kind);
        open.states[case].testable = Some((command, value));
        self.plan_command(open, cluster.tested, read);
        for group in &cluster.groups {
            let CommandRef { case, command } = group.test;
            (*self.uninitialized.borrow_mut()).clone_from(&open.before);
            self.emit_test(&open.lists[case][command], command, &mut open.states[case])?;
            if let Some(tested) = open.states[case].program[command].clone() {
                self.plan_command(open, group.test, tested);
            }
            self.emit_match_cases(open, &group.residuals)?;
        }
        (cluster.complement.iter())
            .try_for_each(|complement| self.emit_match_cases(open, complement))
    }

    /// Record in the plan of `open` the command `at` as it is emitted so far,
    /// and the path reads its case has made: a cluster's first case is built from
    /// the commands of the others.
    fn plan_command(&self, open: &OpenMatch, at: CommandRef, emitted: CheckedCommand) {
        if let Some(plan) = &mut self.record_at(open.stmt.source_span()).match_plan {
            plan.cases[at.case][at.command] = emitted;
            plan.reads[at.case].clone_from(&open.states[at.case].reads);
        }
    }

    /// The tests of `commands` in the order `order`, upstream's
    /// `emitCommands`: each test not emitted yet, the path read of each
    /// binding, and the tests of each `|`. A consuming case reads the path of
    /// a binding once its subject is taken apart.
    fn emit_tests(
        &mut self,
        commands: &[PatternCommand],
        order: &[usize],
        state: &mut CaseState,
    ) -> Result<(), TypeError> {
        let consuming = (commands.iter())
            .any(|command| matches!(command.kind, PatternCommandKind::Consume { .. }));
        for &index in order {
            let command = &commands[index];
            match &command.kind {
                _ if state.program[index].is_some() => {}
                PatternCommandKind::Consume { .. } => {}
                PatternCommandKind::Bind { .. } => {
                    if !consuming {
                        self.path_value(&command.subject, state)?;
                    }
                }
                PatternCommandKind::Or(alternatives) => {
                    let mut states = Vec::new();
                    for alternative in alternatives {
                        let order: Vec<usize> = (0..alternative.len()).collect();
                        states.push(self.emit_alternative(
                            state,
                            alternative.len(),
                            |this, own| this.emit_tests(alternative, &order, own),
                        )?);
                    }
                    self.agree_on_bindings(alternatives)?;
                    state.alternatives.insert(index, states);
                }
                PatternCommandKind::Equal { .. }
                | PatternCommandKind::EnumTag { .. }
                | PatternCommandKind::ListLength { .. } => {
                    self.emit_test(command, index, state)?;
                }
            }
        }
        Ok(())
    }

    /// Run `emit` over the state of a new alternative of `state`, of
    /// `commands` commands, whose path reads are the case's.
    fn emit_alternative(
        &mut self,
        state: &mut CaseState,
        commands: usize,
        emit: impl FnOnce(&mut Self, &mut CaseState) -> Result<(), TypeError>,
    ) -> Result<CaseState, TypeError> {
        let mut own = state.alternative(commands);
        own.reads = std::mem::take(&mut state.reads);
        let emitted = emit(self, &mut own);
        state.reads = std::mem::take(&mut own.reads);
        emitted.map(|()| own)
    }

    /// The test `command`, at `index` of its list, over the value its cluster
    /// read or its own: a `Bool` the case's program branches on.
    fn emit_test(
        &mut self,
        command: &PatternCommand,
        index: usize,
        state: &mut CaseState,
    ) -> Result<(), TypeError> {
        let testable = match state.testable.take() {
            Some((read, testable)) if read == index => testable,
            _ => self.testable_value(command, state)?,
        };
        let mut tested = testable.untested(&command.kind);
        let test = self.test_for_value(command, testable.value)?;
        self.expect_bool(&test, "case pattern")?;
        let emitted = self.emitted_expression(&test)?;
        if let CheckedCommand::Equal { test, .. }
        | CheckedCommand::ListLength { test, .. }
        | CheckedCommand::EnumTag { test, .. } = &mut tested
        {
            *test = emitted;
        }
        state.program[index] = Some(tested);
        Ok(())
    }

    /// The value the test `command` compares, upstream's `emitTestableValue`:
    /// its path's, or for an enum case the discriminant read from it,
    /// `var $tag<id> = subject._get_sum_discriminant()`, so that a cluster
    /// reads it once.
    fn testable_value(
        &mut self,
        command: &PatternCommand,
        state: &mut CaseState,
    ) -> Result<Testable, TypeError> {
        let (subject, reads) = self.path_value(&command.subject, state)?;
        let (synth, value) = (subject.synth, subject.value());
        if !matches!(command.kind, PatternCommandKind::EnumTag { .. }) {
            return Ok(Testable {
                value,
                tag: None,
                reads,
            });
        }
        let value = discriminant(synth, value);
        let name = format!("$tag{}", value.syntax_id.0);
        let tag = synth.stmt(StmtKind::VarDecl {
            name: name.clone(),
            ty: None,
            value,
        });
        self.check_stmt(&tag, None, false)?;
        Ok(Testable {
            value: synth.identifier(&name),
            tag: Some(self.emitted_statement(&tag)?),
            reads,
        })
    }

    /// The comparison the test `command` makes of `value`, upstream's
    /// `emitTestForValue` and `emitListLengthTest`: `value == expected`
    /// through the selected `__eq__`, a discriminant's comparison with the
    /// case's index, or the library's `list_length_matches`.
    fn test_for_value(&mut self, command: &PatternCommand, value: Expr) -> Result<Expr, TypeError> {
        let synth = command.subject.synth;
        let equal =
            |right: Expr| ExprKind::Infix(InfixOp::Eq, Box::new(value.clone()), Box::new(right));
        match &command.kind {
            PatternCommandKind::Equal { value, .. } => {
                let test = synth.expr(equal((*value).clone()));
                self.register_named_bindings(&test)?;
                Ok(test)
            }
            PatternCommandKind::EnumTag { case } => Ok(synth.expr(equal(synth.int(*case)))),
            PatternCommandKind::ListLength { minimum, exact } => {
                let length_matches = LangItem::ListLengthMatches.linked();
                if !self.binds(length_matches) {
                    return Err(TypeError::Unsupported(format!(
                        "a sequence pattern needs the bundled '{}' module",
                        LangItem::ListLengthMatches.module()
                    )));
                }
                Ok(synth.expr(ExprKind::Call {
                    name: length_matches.to_string(),
                    param_args: Vec::new(),
                    args: vec![
                        value,
                        synth.int(*minimum),
                        synth.expr(ExprKind::Bool(*exact)),
                    ],
                    kwargs: Vec::new(),
                }))
            }
            PatternCommandKind::Bind { .. }
            | PatternCommandKind::Consume { .. }
            | PatternCommandKind::Or(_) => Err(TypeError::InvariantViolation(
                "a pattern command tests nothing".into(),
            )),
        }
    }

    /// The test `command` over `value` in compile-time mode: a compile-time
    /// `Bool`, whose dynamic operand is the pin's `match subject` rejection.
    fn comptime_test(&mut self, command: &PatternCommand, value: Expr) -> Result<Expr, TypeError> {
        let test = self.test_for_value(command, value)?;
        self.check_comptime_condition(&test, ComptimeTest::MatchSubject)?;
        Ok(test)
    }

    /// [`Self::comptime_condition`] of a `|`, upstream's
    /// `emitComptimeOrCondition`: the disjunction of the alternatives'
    /// conditions, none when one always matches, and each name every
    /// alternative binds as the value of the first alternative that matches,
    /// `v0 if c0 else v1 if c1 else ...`, as upstream merges it into a
    /// `POC::Cond`.
    fn comptime_or_condition(
        &mut self,
        synth: &Synth,
        alternatives: &[Vec<PatternCommand>],
        conditions: &mut Vec<Expr>,
        bindings: &mut Vec<ComptimeBinding>,
    ) -> Result<(), TypeError> {
        let mut compiled: Vec<(Option<Expr>, Vec<ComptimeBinding>)> = Vec::new();
        for alternative in alternatives {
            let (mut tests, mut bound) = (Vec::new(), Vec::new());
            self.comptime_condition(alternative, &mut tests, &mut bound)?;
            compiled.push((conjoin(synth, tests, InfixOp::And), bound));
        }
        self.agree_on_bindings(alternatives)?;
        // The case's condition and bindings hold refreshed copies: each
        // alternative's own condition was checked only to evaluate it.
        let tests = (compiled.iter())
            .map(|(condition, _)| condition.as_ref().map(|condition| synth.refresh(condition)))
            .collect::<Option<Vec<_>>>();
        for binding in compiled.first().map_or(&[][..], |(_, first)| first) {
            let mut values = (compiled.iter().rev()).filter_map(|(condition, bound)| {
                let bound = bound.iter().find(|bound| bound.name == binding.name)?;
                Some((condition.as_ref(), synth.refresh(&bound.value)))
            });
            let Some((_, last)) = values.next() else {
                continue;
            };
            let value = values.fold(last, |otherwise, (condition, value)| match condition {
                Some(condition) => synth.expr(ExprKind::IfExpr {
                    cond: Box::new(synth.refresh(condition)),
                    then_branch: Box::new(value),
                    else_branch: Box::new(otherwise),
                }),
                None => value,
            });
            bindings.push(ComptimeBinding {
                name: binding.name.clone(),
                value,
            });
        }
        conditions.extend(tests.and_then(|tests| conjoin(synth, tests, InfixOp::Or)));
        for condition in compiled
            .iter()
            .filter_map(|(condition, _)| condition.as_ref())
        {
            self.emitter.borrow_mut().discard_unheld(condition);
        }
        Ok(())
    }

    /// Require the `alternatives` of a `|` to bind the same names, each at
    /// one type, upstream's `validateOrBindings`.
    fn agree_on_bindings(&self, alternatives: &[Vec<PatternCommand>]) -> Result<(), TypeError> {
        let mut bound = alternatives.iter().map(|commands| bound_names(commands));
        let first = bound.next().unwrap_or_default();
        for other in bound {
            for (name, declared) in &first {
                let Some((_, found)) = other.iter().find(|(other, _)| other == name) else {
                    return Err(unbound_in_one(name));
                };
                if !found.is_equal_canon(self.ctx, *declared) {
                    return Err(TypeError::MatchPattern(format!(
                        "or-pattern binding '{name}' has incompatible types across alternatives: \
                         first alternative has type '{}', this alternative has type '{}'",
                        declared.display(self.printer()),
                        found.display(self.printer())
                    )));
                }
            }
            if let Some((name, _)) =
                (other.iter()).find(|(name, _)| !first.iter().any(|(declared, _)| declared == name))
            {
                return Err(unbound_in_one(name));
            }
        }
        Ok(())
    }

    /// The bindings of `commands` in the order `order`, once every test has
    /// passed, upstream's `materializePatternBindings`, a consuming case's
    /// destructure first. The names a `|` binds are its first alternative's
    /// declarations, which each later one assigns.
    fn materialize_bindings(
        &mut self,
        commands: &[PatternCommand],
        order: &[usize],
        join: Join,
        state: &mut CaseState,
    ) -> Result<(), TypeError> {
        for &index in order {
            let PatternCommand { subject, kind } = &commands[index];
            let emitted = match kind {
                PatternCommandKind::Consume { bound } => {
                    self.consume_subject(subject, bound, state)?
                }
                PatternCommandKind::Bind { name, binding } => match &state.owners {
                    Some(owners) => {
                        let owned = taken_element(subject, owners)?;
                        self.bind_declaration(name, *binding, &owned, join, state)?
                    }
                    None => self.bind_declaration(name, *binding, subject, join, state)?,
                },
                PatternCommandKind::Or(alternatives) => {
                    let Some(states) = state.alternatives.remove(&index) else {
                        continue;
                    };
                    let mut programs = Vec::new();
                    for (commands, mut own) in alternatives.iter().zip(states) {
                        let order: Vec<usize> = (0..commands.len()).collect();
                        let join = match join {
                            Join::None | Join::Declare if programs.is_empty() => Join::Declare,
                            _ => Join::Assign,
                        };
                        own.reads = std::mem::take(&mut state.reads);
                        self.materialize_bindings(commands, &order, join, &mut own)?;
                        let (program, reads) = own.into_parts()?;
                        state.reads = reads;
                        programs.push(program);
                    }
                    CheckedCommand::Alternatives(programs)
                }
                PatternCommandKind::Equal { .. }
                | PatternCommandKind::EnumTag { .. }
                | PatternCommandKind::ListLength { .. } => continue,
            };
            state.program[index] = Some(emitted);
        }
        Ok(())
    }

    /// Take a consuming case's tuple `subject` apart, as upstream's
    /// `getConsumedBindingValues`: one destructure,
    /// `var ($own<id>_0, _, ...) = $match<id>^`, takes every element out of
    /// the subject, those in `bound`, which a binding is under, into a hidden
    /// owner each, and destroys the others. Each binding then reads its
    /// element's owner: a whole element moves out of it, and anything under
    /// one is copied, as upstream re-reads a nested binding's path from the
    /// element's own storage.
    fn consume_subject(
        &mut self,
        subject: &MatchSubject,
        bound: &HashSet<usize>,
        state: &mut CaseState,
    ) -> Result<CheckedCommand, TypeError> {
        let synth = subject.synth;
        let arity = (subject.ty.tuple_elements(self.ctx)).map_or(0, |elements| elements.len());
        let value = synth.expr(ExprKind::Transfer(Box::new(
            synth.identifier(&subject.name),
        )));
        let owners = format!("$own{}", value.syntax_id.0);
        let items = (0..arity)
            .map(|index| {
                synth.target(if bound.contains(&index) {
                    DestructureTargetKind::Declare {
                        name: element_owner(&owners, index),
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
        state.owners = Some(owners);
        Ok(CheckedCommand::Consume {
            declaration: self.emitted_statement(&declaration)?,
        })
    }

    /// The command binding `name` to `subject`, after the path reads it
    /// needs: a bare name is an immutable reference whatever the subject's
    /// capability, `ref` (and `as`) a reference with the subject's own, `var`
    /// a copy by the implicit-copy rule, or the transfer of an owned element
    /// read only it binds. Inside a `|` alternative only `var` binds: the
    /// first alternative declares, and a later one assigns the same binding.
    fn bind_declaration(
        &mut self,
        name: &str,
        binding: Binding,
        subject: &MatchSubject,
        join: Join,
        state: &mut CaseState,
    ) -> Result<CheckedCommand, TypeError> {
        let (subject, reads) = self.path_value(subject, state)?;
        if !matches!(join, Join::None) && binding != Binding::Var {
            return Err(TypeError::Unsupported(format!(
                "a bare or 'ref' binding in a '|' alternative ('{name}')"
            )));
        }
        if matches!(join, Join::Assign) {
            let assignment = subject.synth.stmt(StmtKind::Assign {
                name: name.to_string(),
                value: subject.bound_value(),
            });
            self.check_stmt(&assignment, None, false)?;
            return Ok(CheckedCommand::Bind {
                declaration: self.emitted_statement(&assignment)?,
                reads,
            });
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
            Binding::Ref => subject.anchored != super::Anchored::Place || subject.owned.is_some(),
            Binding::As => subject.owned.is_some(),
            Binding::Bare | Binding::Var => false,
        };
        if rvalue && self.is_trivial_register_passable(subject.ty) {
            return Err(TypeError::NoMemoryOrigin {
                ty: subject.ty.display(self.printer()).to_string(),
                context: "'ref' binding".into(),
            });
        }
        let declaration = subject.synth.stmt(match binding {
            Binding::Var => StmtKind::VarDecl {
                name: name.to_string(),
                ty: None,
                value: subject.bound_value(),
            },
            Binding::Bare | Binding::Ref | Binding::As => StmtKind::RefDecl {
                name: name.to_string(),
                value: subject.value(),
            },
        });
        self.check_declaration(&declaration, binding == Binding::Bare, None, false)?;
        Ok(CheckedCommand::Bind {
            declaration: self.emitted_statement(&declaration)?,
            reads,
        })
    }

    /// The subject a test or binding reads, upstream's `getPathValue`:
    /// `subject` itself, or, below a sequence element or an enum payload, the
    /// hidden `$elem<id>` holding its read under the path's remaining steps,
    /// and the chain of the case's reads the path needs, outermost first.
    /// Each read along the path is declared by this case's (or `|`
    /// alternative's) first command that needs it, as `ref $elem<id> =
    /// parent[i]` over a reference result (to read unless the match binds by
    /// reference) and `var $elem<id> = parent[i]` over an owned one, and named
    /// by every later command; the emission makes it when the first command it
    /// emits needs it.
    fn path_value<'s>(
        &mut self,
        subject: &MatchSubject<'s>,
        state: &mut CaseState,
    ) -> Result<(MatchSubject<'s>, Vec<u32>), TypeError> {
        let mut base = (subject.name.clone(), 0);
        let mut last = None;
        let mut chain = Vec::new();
        for &(depth, element) in &subject.reads {
            let key = subject.path[..depth].to_vec();
            let (index, read) = if let Some(cached) = state.values.cached.get(&key) {
                cached.clone()
            } else {
                let value = spell(subject.synth, &base.0, None, &subject.path[base.1..depth]);
                let (read, declaration) = self.read_path(subject.synth, value, element)?;
                let index = u32::try_from(state.reads.len()).map_err(|_| {
                    TypeError::InvariantViolation("too many pattern path reads".into())
                })?;
                state.reads.push(CheckedPathRead {
                    path: subject.paths.id(&key),
                    declaration: self.emitted_statement(&declaration)?,
                });
                let cached = (index, read.clone());
                state.values.cached.insert(key.clone(), cached);
                (index, read)
            };
            self.reach_read(&key, &read, subject.path.get(depth), state)?;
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
            anchored: super::Anchored::Place,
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
        state: &mut CaseState,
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
            && self.register_passability(read.ty)
                == super::super::traits::RegisterPassability::Proven;
        if !consumed {
            return Ok(());
        }
        match state.values.reached.get(key) {
            Some(first) if first.as_ref() != step => Err(TypeError::Unsupported(
                "a pattern reaching two parts of a register-passable tuple that a sequence \
                 element's getter returns by value"
                    .into(),
            )),
            Some(_) => Ok(()),
            None => {
                state.values.reached.insert(key.to_vec(), step.cloned());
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
        self.check_declaration(&declaration, !element.by_reference, None, false)?;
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
}

/// The path reads visible to a command by path, upstream's `pathValues`, each
/// with its index among the case's, and the step each was first reached by
/// below it (`None` for the whole read).
#[derive(Clone, Default)]
struct PathValues {
    cached: HashMap<Vec<Step>, (u32, Read)>,
    reached: HashMap<Vec<Step>, Option<Step>>,
}

/// The value a test compares, the declaration of the discriminant it is, and
/// the chain of path reads it needs.
struct Testable {
    value: Expr,
    tag: Option<CheckedStmtId>,
    reads: Vec<u32>,
}

impl Testable {
    /// The command `kind` once its value is read, whose test is still to come.
    fn untested(&self, kind: &PatternCommandKind) -> CheckedCommand {
        let (test, reads) = (CheckedNodeId::MISSING, self.reads.clone());
        match (kind, self.tag) {
            (PatternCommandKind::EnumTag { case }, Some(tag)) => CheckedCommand::EnumTag {
                tag,
                test,
                case: *case,
                reads,
            },
            (PatternCommandKind::ListLength { .. }, _) => {
                CheckedCommand::ListLength { test, reads }
            }
            _ => CheckedCommand::Equal { test, reads },
        }
    }
}

/// One path read a case made: the hidden name holding it, its type,
/// and whether it is an owned value rather than a reference.
#[derive(Clone)]
struct Read {
    name: String,
    ty: AstType,
    owned: bool,
}

/// How a binding joins a `|` pattern's alternatives: outside one, and in the
/// first alternative, it declares; in a later alternative it assigns the
/// first's binding.
#[derive(Clone, Copy)]
enum Join {
    None,
    Declare,
    Assign,
}

/// The names `commands` bind and the type of each, a `|`'s being its first
/// alternative's.
fn bound_names<'c>(commands: &'c [PatternCommand]) -> Vec<(&'c str, AstType)> {
    let mut names = Vec::new();
    for command in commands {
        match &command.kind {
            PatternCommandKind::Bind { name, .. } => names.push((*name, command.subject.ty)),
            PatternCommandKind::Or(alternatives) => {
                names.extend(
                    alternatives
                        .first()
                        .into_iter()
                        .flat_map(|first| bound_names(first)),
                );
            }
            _ => {}
        }
    }
    names
}

fn unbound_in_one(name: &str) -> TypeError {
    TypeError::MatchPattern(format!(
        "or-pattern alternatives must bind the same names; '{name}' is bound in one alternative \
         but not the other"
    ))
}

/// The discriminant of the sum type `value`.
fn discriminant(synth: &Synth, value: Expr) -> Expr {
    synth.expr(ExprKind::MethodCall {
        object: Box::new(value),
        method: "_get_sum_discriminant".to_string(),
        args: Vec::new(),
        kwargs: Vec::new(),
    })
}

/// The hidden owner of element `index` under the name stem `owners`.
fn element_owner(owners: &str, index: usize) -> String {
    format!("{owners}_{index}")
}

/// `subject`, below an element of a tuple a consuming case took apart, read
/// from that element's owner.
fn taken_element<'s>(
    subject: &MatchSubject<'s>,
    owners: &str,
) -> Result<MatchSubject<'s>, TypeError> {
    let Some(Step::Element(element)) = subject.path.first() else {
        return Err(TypeError::InvariantViolation(
            "a consuming case binds an element of its tuple subject".into(),
        ));
    };
    let mut path = subject.path.clone();
    path[0] = Step::Taken(*element);
    Ok(MatchSubject {
        name: element_owner(owners, *element),
        rvalue: false,
        valued: false,
        owned: (path.len() == 1).then_some(true),
        path,
        ..subject.clone()
    })
}
