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
//! The `case` condition of an `if`, a `while`, or a `guard` runs its commands
//! alone ([`Emitter::condition_commands`]), in the case region
//! [`crate::control_flow`] builds.

use std::collections::HashMap;

use pliron::context::Context;

use mojito_checked::checked::{
    CaseCluster, CheckedCommand, CheckedCondition, CheckedMatchCase, CheckedNodeId,
    CheckedPathRead, CheckedStmt, CheckedStmtId, CheckedStmtOp, EmittedArm, MatchEmission,
    ResidualCase,
};
use mojito_common::slot::VarId;
use mojito_dialect::hlcf::ops::{MatchCompleteOp, MatchNextOp, UnreachableOp, YieldOp};

use crate::body_slots::StmtSlots;
use crate::control_flow::{Arm, MatchPart};
use crate::emitter::{EmitError, Emitter};

/// The declarations a statement's patterns make that are still to be built, in
/// the order their slots are numbered ([`StmtSlots::patterns`]).
pub type PatternDeclarations<'a> = std::slice::Iter<'a, StmtSlots>;

/// What a list's emission has read, upstream's `PatternEmitState::pathValues`:
/// per match-wide path, the slot holding its value. Each case region, cluster
/// arm, and `|` alternative starts from a copy, so that no sibling names a read
/// it did not run.
#[derive(Clone, Default)]
struct PatternState {
    paths: HashMap<u32, VarId>,
}

/// The cases of the `match` being built, and the declarations their patterns
/// are still to make.
struct Cases<'a> {
    cases: &'a [CheckedMatchCase],
    declarations: PatternDeclarations<'a>,
}

impl Emitter<'_> {
    /// `match` statement `node`, whose slots are `held`: the declaration
    /// anchoring its subject in the enclosing scope, then its cases.
    pub fn match_statement(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
        held: &StmtSlots,
    ) -> Result<(), EmitError> {
        let CheckedStmtOp::Match {
            anchor: Some(anchor),
            cases,
            emission,
        } = &node.op
        else {
            return self.refuse(&format!("stmt.{}", node.op.kind_name()));
        };
        self.statement(ctx, *anchor)?;
        if self.block_ended(ctx) {
            return Ok(());
        }
        let mut cases = Cases {
            cases,
            declarations: held.patterns.iter(),
        };
        self.emit_cases(ctx, &mut cases, emission, &PatternState::default(), false)
    }

    /// The commands of condition `cond`, when it is a `case` one: a failed test
    /// leaves the case region being built, and what follows them runs on a match.
    pub fn condition_commands(
        &mut self,
        ctx: &mut Context,
        cond: &CheckedCondition,
        declarations: &mut PatternDeclarations<'_>,
    ) -> Result<(), EmitError> {
        let CheckedCondition::Case {
            commands, reads, ..
        } = cond
        else {
            return Ok(());
        };
        let commands: Vec<_> = commands.iter().collect();
        let state = &mut PatternState::default();
        self.pattern_commands(ctx, declarations, reads, &commands, state)
    }

    /// The case entries `emission` lists, upstream's `emitCases`. In a case region
    /// (`in_case`) the list ends the block being built: a match completes the
    /// enclosing case and a failure advances it. Elsewhere both fall through.
    fn emit_cases(
        &mut self,
        ctx: &mut Context,
        cases: &mut Cases<'_>,
        emission: &MatchEmission,
        state: &PatternState,
        in_case: bool,
    ) -> Result<(), EmitError> {
        if let [arm] = emission.arms.as_slice()
            && stands_alone(cases.cases, arm)
        {
            return self.emit_arm(ctx, cases, arm, state, in_case);
        }
        self.match_op(ctx, emission.arms.len(), |this, ctx, part| match part {
            MatchPart::Case(index) => this.emit_arm(ctx, cases, &emission.arms[index], state, true),
            MatchPart::Else => {
                match (emission.concluding, in_case) {
                    (true, _) => this.end_block::<UnreachableOp>(ctx),
                    (false, true) => this.end_block::<MatchNextOp>(ctx),
                    (false, false) => this.end_block::<YieldOp>(ctx),
                }
                Ok(())
            }
        })?;
        if in_case {
            self.end_block::<MatchCompleteOp>(ctx);
        }
        Ok(())
    }

    /// Arm `arm` of a list, from its own copy of `state`.
    fn emit_arm(
        &mut self,
        ctx: &mut Context,
        cases: &mut Cases<'_>,
        arm: &EmittedArm,
        state: &PatternState,
        in_case: bool,
    ) -> Result<(), EmitError> {
        let state = state.clone();
        match arm {
            EmittedArm::Case(entry) => self.emit_case(ctx, cases, entry, state, in_case),
            EmittedArm::Cluster(cluster) => {
                self.emit_case_cluster(ctx, cases, cluster, state, in_case)
            }
        }
    }

    /// One case entry: its commands, its guard, and its body. In a case region a
    /// failed guard advances and the body completes the case. Elsewhere the body
    /// is the guard's `then` arm, and both fall through. A case earlier ones cover
    /// builds nothing.
    fn emit_case(
        &mut self,
        ctx: &mut Context,
        cases: &mut Cases<'_>,
        entry: &ResidualCase,
        mut state: PatternState,
        in_case: bool,
    ) -> Result<(), EmitError> {
        let (case, commands) = entry.of(cases.cases);
        if case.unreachable {
            // A value the earlier cases miss still reaches the region of a
            // covered one in a match, and goes on to the next case.
            if in_case {
                self.end_block::<MatchNextOp>(ctx);
            } else {
                self.end_block::<UnreachableOp>(ctx);
            }
            return Ok(());
        }
        self.pattern_commands(
            ctx,
            &mut cases.declarations,
            &case.reads,
            &commands,
            &mut state,
        )?;
        match case.guard {
            Some(guard) if !in_case => {
                return self.if_op(ctx, guard, &[], |this, ctx, arm| match arm {
                    Arm::Then => this.suite(ctx, &case.body),
                    Arm::Elif(_) | Arm::Else => Ok(()),
                });
            }
            Some(guard) => self.case_test(ctx, guard)?,
            None => {}
        }
        self.suite(ctx, &case.body)?;
        if in_case {
            self.end_block::<MatchCompleteOp>(ctx);
        }
        Ok(())
    }

    /// The cases of `cluster`, which share a leading test, upstream's
    /// `emitCaseCluster`: the tested path's value, and an enum's discriminant,
    /// read once, then an `hlcf.if` comparing it with each group's key in order,
    /// each arm the group's residuals, and the `else` the complement. In a case
    /// region the `hlcf.if` is followed by what a failure of every arm does.
    fn emit_case_cluster(
        &mut self,
        ctx: &mut Context,
        cases: &mut Cases<'_>,
        cluster: &CaseCluster,
        mut state: PatternState,
        in_case: bool,
    ) -> Result<(), EmitError> {
        let (case, tested) = cluster.tested.of(cases.cases);
        let declarations = &mut cases.declarations;
        self.path_reads(ctx, declarations, &case.reads, tested.reads(), &mut state)?;
        let tag = match tested {
            CheckedCommand::EnumTag { tag, .. } => {
                self.pattern_declaration(ctx, declarations, *tag)?
            }
            _ => None,
        };
        // Each group's test is its first member's, naming the value and the
        // discriminant the cluster read.
        let mut tests = Vec::new();
        for group in &cluster.groups {
            let (case, command) = group.test.of(cases.cases);
            let declarations = &mut cases.declarations;
            self.path_reads(ctx, declarations, &case.reads, command.reads(), &mut state)?;
            if let (CheckedCommand::EnumTag { tag: own, .. }, Some(slot)) = (command, tag) {
                self.name_declaration(*own, slot);
            }
            tests.extend(command.test());
        }
        let Some((first, elifs)) = tests
            .split_first()
            .filter(|_| tests.len() == cluster.groups.len())
        else {
            return self.refuse("stmt.Match");
        };
        self.if_op(ctx, *first, elifs, |this, ctx, arm| {
            let residuals = match arm {
                Arm::Then => Some(&cluster.groups[0].residuals),
                Arm::Elif(index) => Some(&cluster.groups[1 + index].residuals),
                Arm::Else => cluster.complement.as_ref(),
            };
            if let Some(residuals) = residuals {
                return this.emit_cases(ctx, cases, residuals, &state, in_case);
            }
            if cluster.concluding {
                this.end_block::<UnreachableOp>(ctx);
            }
            Ok(())
        })?;
        match (in_case, cluster.concluding) {
            (true, true) => self.end_block::<UnreachableOp>(ctx),
            (true, false) => self.end_block::<MatchNextOp>(ctx),
            (false, _) => {}
        }
        Ok(())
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
        declarations: &mut PatternDeclarations<'_>,
        reads: &[CheckedPathRead],
        commands: &[&CheckedCommand],
        state: &mut PatternState,
    ) -> Result<(), EmitError> {
        let mut consumed = false;
        for command in commands {
            consumed |= matches!(command, CheckedCommand::Consume { .. });
            if !(consumed && command.is_bind()) {
                self.path_reads(ctx, declarations, reads, command.reads(), state)?;
            }
            match command {
                CheckedCommand::Equal { test, .. } | CheckedCommand::ListLength { test, .. } => {
                    self.case_test(ctx, *test)?;
                }
                CheckedCommand::EnumTag { tag, test, .. } => {
                    self.pattern_declaration(ctx, declarations, *tag)?;
                    self.case_test(ctx, *test)?;
                }
                CheckedCommand::Bind { .. } | CheckedCommand::Consume { .. } => {}
                CheckedCommand::Alternatives(alternatives) => {
                    self.match_op(ctx, alternatives.len(), |this, ctx, part| match part {
                        MatchPart::Case(index) => {
                            let commands: Vec<_> = alternatives[index].iter().collect();
                            let state = &mut state.clone();
                            this.pattern_commands(ctx, declarations, reads, &commands, state)?;
                            this.end_block::<MatchCompleteOp>(ctx);
                            Ok(())
                        }
                        MatchPart::Else => {
                            this.end_block::<MatchNextOp>(ctx);
                            Ok(())
                        }
                    })?;
                }
            }
        }
        for command in commands {
            if let CheckedCommand::Bind { declaration, .. }
            | CheckedCommand::Consume { declaration } = command
            {
                self.path_reads(ctx, declarations, reads, command.reads(), state)?;
                self.pattern_declaration(ctx, declarations, *declaration)?;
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
        declarations: &mut PatternDeclarations<'_>,
        reads: &[CheckedPathRead],
        chain: &[u32],
        state: &mut PatternState,
    ) -> Result<(), EmitError> {
        for read in chain.iter().filter_map(|index| reads.get(*index as usize)) {
            if let Some(slot) = state.paths.get(&read.path) {
                self.name_declaration(read.declaration, *slot);
            } else if let Some(slot) =
                self.pattern_declaration(ctx, declarations, read.declaration)?
            {
                state.paths.insert(read.path, slot);
            }
        }
        Ok(())
    }

    /// Build declaration `id` of a pattern, the next of `declarations`, and answer
    /// the slot it declares.
    fn pattern_declaration(
        &mut self,
        ctx: &mut Context,
        declarations: &mut PatternDeclarations<'_>,
        id: CheckedStmtId,
    ) -> Result<Option<VarId>, EmitError> {
        let Some(held) = declarations.next().filter(|held| held.node == id) else {
            return self.refuse("stmt.unlowered");
        };
        self.held_statement(ctx, held)?;
        Ok(held.slots.first().copied())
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

    /// Test `test` of a case, whose failure advances to the next one.
    fn case_test(&mut self, ctx: &mut Context, test: CheckedNodeId) -> Result<(), EmitError> {
        self.if_op(ctx, test, &[], |this, ctx, arm| {
            if matches!(arm, Arm::Else) {
                this.end_block::<MatchNextOp>(ctx);
            }
            Ok(())
        })
    }
}

/// Whether `arm`, the only one of its list, needs no `hlcf.match`: a cluster, or
/// a case of `cases` whose every command binds.
fn stands_alone(cases: &[CheckedMatchCase], arm: &EmittedArm) -> bool {
    match arm {
        EmittedArm::Cluster(_) => true,
        EmittedArm::Case(entry) => {
            let (_, commands) = entry.of(cases);
            commands.iter().all(|command| command.is_bind())
        }
    }
}
