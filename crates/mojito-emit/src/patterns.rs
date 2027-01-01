//! A `match` and the commands of its `case`s, the counterpart of `emitCases`
//! and `emitCaseCluster` of upstream's `ParserStmts.cpp` and of
//! `PatternEmitState` of its `ExprPatterns.cpp`: the ops built from the
//! [`CheckedCommand`]s the check compiled each pattern to, as its
//! [`MatchEmission`] arranges them.
//!
//! A list of cases is an `hlcf.match` with one region per arm, whose failed test
//! is an `hlcf.match.next` and whose body ends in `hlcf.match.complete`. A run of
//! cases sharing a leading test is one `hlcf.if` over the value read once, and a
//! lone case that only binds is built where the list stands. A path is read when
//! the first command needing it runs, and every later one in the region names
//! that read ([`PatternState`]).
//!
//! The cases' bodies are suites, entered one at a time ([`crate::suites`]), so
//! the nested lists are taken as the flat steps they come to ([`CaseStep`]), and
//! entering a case takes those up to its body.
//!
//! The `case` condition of an `if`, a `while`, or a `guard` runs its commands
//! alone ([`Emitter::condition_commands`]), in the case region
//! [`crate::control_flow`] builds.

use std::collections::HashMap;

use pliron::context::Context;

use mojito_checked::checked::{
    CheckedCommand, CheckedCondition, CheckedMatchCase, CheckedPathRead, CheckedStmt,
    CheckedStmtId, CheckedStmtOp, CommandRef, EmittedArm, MatchEmission, ResidualCase,
};
use mojito_common::slot::VarId;
use mojito_dialect::hlcf::ops::{MatchCompleteOp, MatchNextOp, UnreachableOp, YieldOp};

use crate::control_flow::{OpenIf, OpenMatch};
use crate::emitter::{EmitError, Emitter};
use crate::suites::Suite;

/// An open `match`.
pub struct MatchCases {
    /// What is left to build of its cases.
    steps: std::vec::IntoIter<CaseStep>,
    /// What has been read where the next case is built, and around it,
    /// outermost first.
    states: Vec<PatternState>,
    /// The ops its cases stand in, outermost first.
    levels: Vec<CaseLevel>,
    /// The `hlcf.if` of a guard around the body being built.
    guarded: Option<OpenIf>,
}

/// The cases of `emission` in the order they are built: as the lists and the
/// clusters in them arrange them.
pub fn case_order(emission: &MatchEmission) -> Vec<usize> {
    let mut steps = Vec::new();
    list_steps(emission, false, &mut steps);
    let cases = steps.into_iter().filter_map(|step| match step {
        CaseStep::Case(entry, _) => Some(entry.case),
        _ => None,
    });
    cases.collect()
}

impl Emitter<'_> {
    /// Open `match` statement `node`: the declaration anchoring its subject in
    /// the enclosing scope. Its cases are built as their bodies are entered, in
    /// the order [`case_order`] tells.
    pub fn open_cases(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
    ) -> Result<MatchCases, EmitError> {
        let CheckedStmtOp::Match {
            anchor: Some(anchor),
            emission,
            ..
        } = &node.op
        else {
            return self.refuse(&format!("stmt.{}", node.op.kind_name()));
        };
        self.statement(ctx, *anchor)?;
        let mut steps = Vec::new();
        if !self.block_ended(ctx) {
            list_steps(emission, false, &mut steps);
        }
        Ok(MatchCases {
            steps: steps.into_iter(),
            states: vec![PatternState::default()],
            levels: Vec::new(),
            guarded: None,
        })
    }

    /// Enter the body of case `suite` of `match` statement `node`, past what
    /// stands before it. No case is built once the subject ends the block.
    pub fn enter_case(
        &mut self,
        ctx: &mut Context,
        open: &mut MatchCases,
        node: &CheckedStmt,
        suite: Suite,
    ) -> Result<(), EmitError> {
        let CheckedStmtOp::Match { cases, .. } = &node.op else {
            return self.refuse("stmt.Match");
        };
        if open.steps.len() == 0 {
            self.reach.live = false;
            return Ok(());
        }
        while let Some(step) = open.steps.next() {
            let entered =
                matches!(&step, CaseStep::Case(entry, _) if suite == Suite::Case(entry.case));
            self.case_step(ctx, open, cases, step)?;
            if entered {
                return Ok(());
            }
        }
        self.refuse("stmt.Match")
    }

    /// Close `match` statement `node`, past the body of its last case.
    pub fn close_cases(
        &mut self,
        ctx: &mut Context,
        mut open: MatchCases,
        node: &CheckedStmt,
    ) -> Result<(), EmitError> {
        let CheckedStmtOp::Match { cases, .. } = &node.op else {
            return self.refuse("stmt.Match");
        };
        while let Some(step) = open.steps.next() {
            self.case_step(ctx, &mut open, cases, step)?;
        }
        Ok(())
    }

    /// The commands of condition `cond`, when it is a `case` one: a failed test
    /// leaves the case region being built, and what follows them runs on a match.
    pub fn condition_commands(
        &mut self,
        ctx: &mut Context,
        cond: &CheckedCondition,
    ) -> Result<(), EmitError> {
        let CheckedCondition::Case {
            commands, reads, ..
        } = cond
        else {
            return Ok(());
        };
        let commands: Vec<_> = commands.iter().collect();
        let state = &mut PatternState::default();
        self.pattern_commands(ctx, reads, &commands, state)
    }

    /// Command list `commands`, upstream's `emitCommands` then
    /// `materializePatternBindings`: each test, after the path reads it needs, a
    /// branch whose failure advances, each binding's path read, and each `|` an
    /// inner `hlcf.match` whose alternatives each run from a copy of `state`,
    /// complete to the commands after it, and advance the enclosing case when none
    /// matches. Every binding is declared once every test has passed. A case that
    /// takes its subject apart does so before its bindings, which then read the
    /// elements it took.
    fn pattern_commands(
        &mut self,
        ctx: &mut Context,
        reads: &[CheckedPathRead],
        commands: &[&CheckedCommand],
        state: &mut PatternState,
    ) -> Result<(), EmitError> {
        let mut consumed = false;
        for command in commands {
            consumed |= matches!(command, CheckedCommand::Consume { .. });
            if !(consumed && command.is_bind()) {
                self.path_reads(ctx, reads, command.reads(), state)?;
            }
            match command {
                CheckedCommand::Equal { test, .. } | CheckedCommand::ListLength { test, .. } => {
                    self.case_test(ctx, *test)?;
                }
                CheckedCommand::EnumTag { tag, test, .. } => {
                    self.pattern_declaration(ctx, *tag)?;
                    self.case_test(ctx, *test)?;
                }
                CheckedCommand::Bind { .. } | CheckedCommand::Consume { .. } => {}
                CheckedCommand::Alternatives(alternatives) => {
                    let mut open = self.open_match(ctx, alternatives.len());
                    for (index, commands) in alternatives.iter().enumerate() {
                        self.enter_match_case(ctx, &mut open, index);
                        let commands: Vec<_> = commands.iter().collect();
                        self.pattern_commands(ctx, reads, &commands, &mut state.clone())?;
                        self.end_block::<MatchCompleteOp>(ctx);
                    }
                    self.enter_match_else(ctx, &mut open);
                    self.end_block::<MatchNextOp>(ctx);
                    self.close_match(ctx, open)?;
                }
            }
        }
        for command in commands {
            if let CheckedCommand::Bind { declaration, .. }
            | CheckedCommand::Consume { declaration } = command
            {
                self.path_reads(ctx, reads, command.reads(), state)?;
                self.pattern_declaration(ctx, *declaration)?;
            }
        }
        Ok(())
    }

    /// The path reads `chain` (indices into `reads`) of a command, outermost
    /// first, upstream's `getPathValue`: one `state` holds is named by the read's
    /// declaration, and any other is built and noted.
    fn path_reads(
        &mut self,
        ctx: &mut Context,
        reads: &[CheckedPathRead],
        chain: &[u32],
        state: &mut PatternState,
    ) -> Result<(), EmitError> {
        for read in chain.iter().filter_map(|index| reads.get(*index as usize)) {
            if let Some(slot) = state.paths.get(&read.path) {
                self.name_declaration(read.declaration, *slot);
            } else if let Some(slot) = self.pattern_declaration(ctx, read.declaration)? {
                state.paths.insert(read.path, slot);
            }
        }
        Ok(())
    }

    /// Build declaration `id` of a pattern, and answer the slot it declares.
    fn pattern_declaration(
        &mut self,
        ctx: &mut Context,
        id: CheckedStmtId,
    ) -> Result<Option<VarId>, EmitError> {
        self.statement(ctx, id)?;
        let binding = self.tables.statement(id).and_then(|node| node.binding);
        Ok(binding.and_then(|binding| self.owner_slots.get(&binding).copied()))
    }

    /// Make the binding of declaration `id`, which is not built, name `slot`,
    /// which holds its value: another command's read of the path, or a cluster's
    /// discriminant.
    fn name_declaration(&mut self, id: CheckedStmtId, slot: VarId) {
        let node = self.tables.statement(id);
        if let Some(binding) = node.and_then(|node| node.binding) {
            self.owner_slots.insert(binding, slot);
        }
    }

    /// Build `step` of a `match` over `cases`.
    fn case_step(
        &mut self,
        ctx: &mut Context,
        open: &mut MatchCases,
        cases: &[CheckedMatchCase],
        step: CaseStep,
    ) -> Result<(), EmitError> {
        match step {
            CaseStep::OpenList(arms) => {
                let list = self.open_match(ctx, arms);
                open.levels.push(CaseLevel::List(list));
            }
            CaseStep::Arm(index) => {
                let Some(CaseLevel::List(list)) = open.levels.last_mut() else {
                    return self.refuse("stmt.Match");
                };
                self.enter_match_case(ctx, list, index);
            }
            CaseStep::CloseList {
                concluding,
                in_case,
            } => {
                let Some(CaseLevel::List(mut list)) = open.levels.pop() else {
                    return self.refuse("stmt.Match");
                };
                self.enter_match_else(ctx, &mut list);
                match (concluding, in_case) {
                    (true, _) => self.end_block::<UnreachableOp>(ctx),
                    (false, true) => self.end_block::<MatchNextOp>(ctx),
                    (false, false) => self.end_block::<YieldOp>(ctx),
                }
                self.close_match(ctx, list)?;
                if in_case {
                    self.end_block::<MatchCompleteOp>(ctx);
                }
            }
            CaseStep::OpenCluster(tested) => {
                let (case, tested) = tested.of(cases);
                let mut state = open.state();
                self.path_reads(ctx, &case.reads, tested.reads(), &mut state)?;
                let tag = match tested {
                    CheckedCommand::EnumTag { tag, .. } => self.pattern_declaration(ctx, *tag)?,
                    _ => None,
                };
                open.states.push(state);
                open.levels.push(CaseLevel::Cluster { tag, chain: None });
            }
            CaseStep::Group {
                index,
                groups,
                test,
            } => self.enter_group(ctx, open, test.of(cases), (index, groups))?,
            CaseStep::Complement { concluding } => {
                let Some(CaseLevel::Cluster {
                    chain: Some(chain), ..
                }) = open.levels.last_mut()
                else {
                    return self.refuse("stmt.Match");
                };
                self.else_arm(ctx, chain);
                if concluding {
                    self.end_block::<UnreachableOp>(ctx);
                }
            }
            CaseStep::CloseCluster {
                concluding,
                in_case,
            } => {
                open.states.pop();
                let Some(CaseLevel::Cluster {
                    chain: Some(chain), ..
                }) = open.levels.pop()
                else {
                    return self.refuse("stmt.Match");
                };
                self.close_if(ctx, chain)?;
                match (in_case, concluding) {
                    (true, true) => self.end_block::<UnreachableOp>(ctx),
                    (true, false) => self.end_block::<MatchNextOp>(ctx),
                    (false, _) => {}
                }
            }
            CaseStep::Case(entry, in_case) => {
                open.guarded = self.open_case(ctx, entry.of(cases), open.state(), in_case)?;
            }
            CaseStep::EndCase { in_case } => {
                if let Some(guard) = open.guarded.take() {
                    self.close_then(ctx, guard)?;
                }
                if in_case {
                    self.end_block::<MatchCompleteOp>(ctx);
                }
            }
        }
        Ok(())
    }

    /// Enter group `index` of the `groups` of the cluster being built, whose
    /// test is `command` of `case`, the group's first member. It names the value
    /// and the discriminant the cluster read, so it reads nothing itself.
    fn enter_group(
        &mut self,
        ctx: &mut Context,
        open: &mut MatchCases,
        (case, command): (&CheckedMatchCase, &CheckedCommand),
        (index, groups): (usize, usize),
    ) -> Result<(), EmitError> {
        let (Some(state), Some(CaseLevel::Cluster { tag, chain }), Some(test)) = (
            open.states.last_mut(),
            open.levels.last_mut(),
            command.test(),
        ) else {
            return self.refuse("stmt.Match");
        };
        self.path_reads(ctx, &case.reads, command.reads(), state)?;
        if let (CheckedCommand::EnumTag { tag: own, .. }, Some(slot)) = (command, *tag) {
            self.name_declaration(*own, slot);
        }
        match chain {
            Some(chain) => self.next_arm(ctx, chain, (index - 1, test))?,
            None => *chain = Some(self.open_if(ctx, test, groups - 1)?),
        }
        Ok(())
    }

    /// Enter the body of `case`, past `commands`, those it still runs, and its
    /// guard. In a case region (`in_case`) a failed guard advances; elsewhere the
    /// body is the `then` arm of the guard's `hlcf.if`, which is answered. A
    /// case earlier ones cover builds nothing: a value they miss still reaches
    /// its region in a match, and goes on to the next case.
    fn open_case(
        &mut self,
        ctx: &mut Context,
        (case, commands): (&CheckedMatchCase, Vec<&CheckedCommand>),
        mut state: PatternState,
        in_case: bool,
    ) -> Result<Option<OpenIf>, EmitError> {
        if case.unreachable {
            for node in case.expressions() {
                self.take_expression(ctx, node)?;
            }
            if in_case {
                self.end_block::<MatchNextOp>(ctx);
            } else {
                self.end_block::<UnreachableOp>(ctx);
            }
            self.reach.lowered = false;
            return Ok(None);
        }
        self.pattern_commands(ctx, &case.reads, &commands, &mut state)?;
        match case.guard {
            Some(guard) if !in_case => return self.open_if(ctx, guard, 0).map(Some),
            Some(guard) => self.case_test(ctx, guard)?,
            None => {}
        }
        Ok(None)
    }
}

impl MatchCases {
    /// A copy of what has been read where the next case is built.
    fn state(&self) -> PatternState {
        self.states.last().cloned().unwrap_or_default()
    }
}

/// What a list's emission has read, upstream's `PatternEmitState::pathValues`:
/// per match-wide path, the slot holding its value. Each case region, cluster
/// arm, and `|` alternative starts from a copy, so that no sibling names a read
/// it did not run.
#[derive(Clone, Default)]
struct PatternState {
    paths: HashMap<u32, VarId>,
}

/// An op the cases of an open `match` stand in.
enum CaseLevel {
    /// A list of cases, one region each.
    List(OpenMatch),
    /// A cluster: the slot of its discriminant, when its cases test an enum's,
    /// and the `hlcf.if` comparing the value with each group's key, once the
    /// first group is entered.
    Cluster {
        tag: Option<VarId>,
        chain: Option<OpenIf>,
    },
}

/// A step of the cases of a `match`, as upstream's `emitCases` and
/// `emitCaseCluster` nest them. `in_case` tells whether it is taken in a case
/// region, where a match completes the enclosing case and a failure advances
/// it; elsewhere both fall through.
enum CaseStep {
    /// Open a list with this many arms.
    OpenList(usize),
    /// Enter the arm at this index of a list.
    Arm(usize),
    /// Close a list, which ends the block it stands in when that is a case
    /// region. `concluding` tells whether one of its cases always matches.
    CloseList { concluding: bool, in_case: bool },
    /// Open a cluster, whose cases share a leading test: the tested path's
    /// value, and an enum's discriminant, read once.
    OpenCluster(CommandRef),
    /// Enter the arm of a cluster's group at `index`, which its first member's
    /// test guards.
    Group {
        index: usize,
        groups: usize,
        test: CommandRef,
    },
    /// Enter the `else` of a cluster, which holds its complement.
    /// `concluding` tells whether it has none and is never reached.
    Complement { concluding: bool },
    /// Close a cluster. In a case region its `hlcf.if` is followed by what a
    /// failure of every arm does.
    CloseCluster { concluding: bool, in_case: bool },
    /// Build a case up to its body.
    Case(ResidualCase, bool),
    /// End a case, past its body.
    EndCase { in_case: bool },
}

/// Push the steps of the cases `emission` lists.
fn list_steps(emission: &MatchEmission, in_case: bool, steps: &mut Vec<CaseStep>) {
    if let ([arm], true) = (emission.arms.as_slice(), emission.inline) {
        return arm_steps(arm, in_case, steps);
    }
    steps.push(CaseStep::OpenList(emission.arms.len()));
    for (index, arm) in emission.arms.iter().enumerate() {
        steps.push(CaseStep::Arm(index));
        arm_steps(arm, true, steps);
    }
    steps.push(CaseStep::CloseList {
        concluding: emission.concluding,
        in_case,
    });
}

/// Push the steps of arm `arm` of a list.
fn arm_steps(arm: &EmittedArm, in_case: bool, steps: &mut Vec<CaseStep>) {
    let cluster = match arm {
        EmittedArm::Case(entry) => {
            steps.push(CaseStep::Case(entry.clone(), in_case));
            steps.push(CaseStep::EndCase { in_case });
            return;
        }
        EmittedArm::Cluster(cluster) => cluster,
    };
    steps.push(CaseStep::OpenCluster(cluster.tested));
    for (index, group) in cluster.groups.iter().enumerate() {
        steps.push(CaseStep::Group {
            index,
            groups: cluster.groups.len(),
            test: group.test,
        });
        list_steps(&group.residuals, in_case, steps);
    }
    steps.push(CaseStep::Complement {
        concluding: cluster.complement.is_none() && cluster.concluding,
    });
    if let Some(complement) = &cluster.complement {
        list_steps(complement, in_case, steps);
    }
    steps.push(CaseStep::CloseCluster {
        concluding: cluster.concluding,
        in_case,
    });
}
