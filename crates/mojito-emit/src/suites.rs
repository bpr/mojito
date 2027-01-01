//! A body taken a step at a time: the walk over its statements, and the
//! compound statements open in it.
//!
//! Upstream's `StmtParser` creates a compound statement's op where it parses
//! the statement's head, moves its builder into the op's regions as it parses
//! their suites, and moves it back after. Here each of those moves is a step
//! ([`BodyStep`]), and what the parser keeps on its stack between two of them
//! is an open statement ([`OpenSuites`]). So a body's emission stands still
//! between any two steps ([`crate::emitter::OpenBody`]).
//!
//! Each op is attached when its statement opens it, and what a suite is
//! governed by, a condition, a loop's header, or a case's commands, is built on
//! entering that suite. What only a missing `else` or `finally` would show is
//! built as the statement closes. A step reads no part of its statement past
//! the suite it enters, but for two things: a `comptime if` and a `comptime
//! match` are opened with every condition they test, as upstream's are, and a
//! cluster of a `match` tests its value by the commands of its own cases
//! ([`crate::patterns`]).

use pliron::context::Context;

use mojito_checked::checked::{
    CheckedMatchCase, CheckedStmt, CheckedStmtId, CheckedStmtOp, CheckedTables,
};
use mojito_checked::steps::Reach;
use mojito_common::token::SourceSpan;

use crate::comptime_flow::{ComptimeArms, ComptimeCases, ComptimeLoop};
use crate::control_flow::{ForLoop, IfArms, OpenMatch, WhileLoop};
use crate::emitter::{EmitError, Emitter};
use crate::patterns::{MatchCases, case_order};
use crate::stmts::Located;
use crate::try_stmt::OpenTry;

/// One step of a body's emission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyStep {
    /// Build a statement that holds no suite.
    Statement(CheckedStmtId),
    /// Open a compound statement, none of whose suites is entered.
    Open(CheckedStmtId),
    /// Enter a suite of the innermost open statement, past the one before it.
    Enter(CheckedStmtId, Suite),
    /// Close the innermost open statement, past its last suite.
    Close(CheckedStmtId),
    /// Build the exit the body's end is.
    End,
}

/// A suite of a compound statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suite {
    /// The body of a loop, a `try`, or a scope.
    Body,
    /// The body of the branch at this index of an `if` or a `comptime if`.
    Arm(usize),
    /// An `else`, a `guard`'s included.
    Else,
    /// The body of the `except` at this index.
    Handler(usize),
    Finally,
    /// The body of the case at this index.
    Case(usize),
}

/// The steps that build the body `statements`, whose nodes `tables` holds.
pub fn body_steps(tables: &CheckedTables, statements: &[CheckedStmtId]) -> Vec<BodyStep> {
    let mut steps = Vec::new();
    push_steps(tables, statements, &mut steps);
    steps.push(BodyStep::End);
    steps
}

/// An open compound statement: the place it was reached at, which its close
/// returns to, and what its kind builds across its suites.
pub struct OpenSuites {
    statement: Option<SourceSpan>,
    /// Where the closures it declares begin ([`Emitter::closure_mark`]).
    mark: usize,
    located: Option<Located>,
    reach: Reach,
    construct: Construct,
}

impl<'a> Emitter<'a> {
    /// Take `step`.
    pub fn step(&mut self, ctx: &mut Context, step: BodyStep) -> Result<(), EmitError> {
        match step {
            BodyStep::Statement(id) => {
                let node = self.checked_statement(id)?;
                self.suite_statement(ctx, node)
            }
            BodyStep::Open(id) => {
                let node = self.checked_statement(id)?;
                self.open_statement(ctx, node)
            }
            BodyStep::Enter(id, suite) => {
                let node = self.checked_statement(id)?;
                self.enter_suite(ctx, node, suite)
            }
            BodyStep::Close(id) => {
                let node = self.checked_statement(id)?;
                self.close_statement(ctx, node)
            }
            BodyStep::End => self.end_body(ctx),
        }
    }

    /// Leave every open statement once a step is refused: the closures each
    /// declares that no step reached are emitted, in the binders it stands in,
    /// and nothing more is built.
    pub fn abandon(&mut self, ctx: &mut Context) {
        while let Some(open) = self.open.pop() {
            if let Construct::ComptimeFor(Some(open)) = open.construct {
                self.leave_comptime_loop(open.binders);
            }
            self.emit_unreached_closures(ctx, open.mark);
        }
    }

    fn checked_statement(&self, id: CheckedStmtId) -> Result<&'a CheckedStmt, EmitError> {
        match self.tables.statement(id) {
            Some(node) => Ok(node),
            None => self.refuse("stmt.unchecked"),
        }
    }

    /// Statement `node` of the suite being built, which holds no suite.
    fn suite_statement(&mut self, ctx: &mut Context, node: &CheckedStmt) -> Result<(), EmitError> {
        if self.reached(ctx) {
            self.statement(ctx, node.id)?;
        }
        self.pass(ctx, node)
    }

    /// Whether the next statement of the suite being built is one to build:
    /// none is once the block has its terminator.
    fn reached(&mut self, ctx: &Context) -> bool {
        if self.reach.is_built() && self.block_ended(ctx) {
            self.reach.live = false;
        }
        self.reach.is_built()
    }

    /// Go past statement `node` of the suite being taken. One of a suite nothing
    /// builds still has its closures emitted ([`Self::take_dead_suite`]), and
    /// one that ends its block leaves the rest of the suite dead
    /// ([`CheckedTables::ends_block`]).
    fn pass(&mut self, ctx: &mut Context, node: &CheckedStmt) -> Result<(), EmitError> {
        if self.reach.live && !self.reach.lowered {
            self.take_dead_suite(ctx, &[node.id])?;
        }
        self.reach.live = self.reach.live && !self.tables.ends_block(ctx, node.id);
        Ok(())
    }

    fn open_statement(&mut self, ctx: &mut Context, node: &CheckedStmt) -> Result<(), EmitError> {
        let built = self.reached(ctx);
        let mut open = OpenSuites {
            statement: self.statement.clone(),
            mark: self.closure_mark(),
            located: None,
            reach: self.reach,
            construct: Construct::Closed,
        };
        if built {
            self.statement = Some(node.location());
            self.take_statement(ctx, node)?;
            if matches!(
                node.op,
                CheckedStmtOp::If { .. }
                    | CheckedStmtOp::While { .. }
                    | CheckedStmtOp::For { .. }
                    | CheckedStmtOp::Guard { .. }
                    | CheckedStmtOp::Try { .. }
            ) {
                open.located = Some(self.open_located(Some(node.location())));
            }
            open.construct = self.open_construct(ctx, node)?;
        } else {
            self.reach.live = false;
        }
        self.open.push(open);
        Ok(())
    }

    fn open_construct(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
    ) -> Result<Construct, EmitError> {
        Ok(match &node.op {
            CheckedStmtOp::Scope(_) => Construct::Scope,
            CheckedStmtOp::If { .. } => Construct::If(IfArms::default()),
            CheckedStmtOp::While { .. } => Construct::While(None),
            CheckedStmtOp::For { .. } => Construct::For(None),
            CheckedStmtOp::Guard { .. } => Construct::Guard(None),
            CheckedStmtOp::Try { .. } => Construct::Try(None),
            CheckedStmtOp::Match { .. } => Construct::Match(self.open_cases(ctx, node)?),
            CheckedStmtOp::ComptimeIf { .. } => {
                Construct::ComptimeIf(self.open_comptime_if(ctx, node)?)
            }
            CheckedStmtOp::ComptimeFor { .. } => Construct::ComptimeFor(None),
            CheckedStmtOp::ComptimeMatch { .. } => {
                Construct::ComptimeMatch(self.open_comptime_cases(ctx, node)?)
            }
            other => return self.refuse(&format!("stmt.{}", other.kind_name())),
        })
    }

    fn enter_suite(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
        suite: Suite,
    ) -> Result<(), EmitError> {
        let Some(mut open) = self.open.pop() else {
            return self.refuse("stmt.unopened");
        };
        if !matches!(open.construct, Construct::Closed) {
            self.reach = Reach::BODY;
        }
        let entered = match &mut open.construct {
            Construct::Closed | Construct::Scope => Ok(()),
            Construct::If(arms) => self.enter_arm(ctx, arms, node, suite),
            Construct::While(open) => self.enter_while(ctx, open, node, suite),
            Construct::For(open) => self.enter_for(ctx, open, node, suite),
            Construct::Guard(open) => self.enter_guard(ctx, open, node),
            Construct::Try(open) => self.enter_try(ctx, open, node, suite),
            Construct::Match(cases) => self.enter_case(ctx, cases, node, suite),
            Construct::ComptimeIf(arms) => {
                self.enter_comptime_arm(ctx, arms, suite);
                Ok(())
            }
            Construct::ComptimeFor(open) => self.enter_comptime_for(ctx, open, node),
            Construct::ComptimeMatch(cases) => self.enter_comptime_case(ctx, cases, node, suite),
        };
        self.open.push(open);
        entered
    }

    fn close_statement(&mut self, ctx: &mut Context, node: &CheckedStmt) -> Result<(), EmitError> {
        let Some(open) = self.open.pop() else {
            return self.refuse("stmt.unopened");
        };
        if !matches!(open.construct, Construct::Closed) {
            let closed = self.close_construct(ctx, open.construct, node);
            if let Some(located) = open.located {
                closed.and_then(|()| self.close_located(ctx, located))?;
            } else {
                closed?;
            }
            self.emit_unreached_closures(ctx, open.mark);
            self.statement = open.statement;
        }
        self.reach = open.reach;
        self.pass(ctx, node)
    }

    fn close_construct(
        &mut self,
        ctx: &mut Context,
        construct: Construct,
        node: &CheckedStmt,
    ) -> Result<(), EmitError> {
        match construct {
            Construct::Closed | Construct::Scope => Ok(()),
            Construct::If(arms) => self.close_arms(ctx, arms),
            Construct::While(open) => self.close_while(ctx, open),
            Construct::For(open) => match open {
                Some(open) => self.close_for(ctx, open),
                None => self.refuse("stmt.For"),
            },
            Construct::Guard(open) => self.close_guard(ctx, open),
            Construct::Try(open) => self.close_try(ctx, open, node),
            Construct::Match(cases) => self.close_cases(ctx, cases, node),
            Construct::ComptimeIf(arms) => self.close_comptime_arms(ctx, arms),
            Construct::ComptimeFor(open) => self.close_comptime_for(ctx, open),
            Construct::ComptimeMatch(cases) => {
                (cases.chain).map_or(Ok(()), |chain| self.close_comptime_arms(ctx, chain))
            }
        }
    }
}

/// What an open compound statement of each kind builds across its suites. One
/// with nothing to build until its first suite holds `None` until then.
enum Construct {
    /// A statement nothing builds: one after the block's end, or of a suite
    /// that is not lowered ([`Reach`]). Its steps build nothing.
    Closed,
    Scope,
    If(IfArms),
    While(Option<WhileLoop>),
    For(Option<ForLoop>),
    Guard(Option<OpenMatch>),
    Try(Option<OpenTry>),
    Match(MatchCases),
    ComptimeIf(ComptimeArms),
    ComptimeFor(Option<ComptimeLoop>),
    ComptimeMatch(ComptimeCases),
}

fn push_steps(tables: &CheckedTables, statements: &[CheckedStmtId], steps: &mut Vec<BodyStep>) {
    for id in statements {
        let compound = (tables.statement(*id)).filter(|node| node.op.is_compound());
        let Some(node) = compound else {
            steps.push(BodyStep::Statement(*id));
            continue;
        };
        steps.push(BodyStep::Open(*id));
        for (suite, body) in suites(&node.op) {
            steps.push(BodyStep::Enter(*id, suite));
            push_steps(tables, body, steps);
        }
        steps.push(BodyStep::Close(*id));
    }
}

/// The suite the `else` body `body` is.
const fn otherwise(body: &[CheckedStmtId]) -> (Suite, &[CheckedStmtId]) {
    (Suite::Else, body)
}

/// The suites of `op`, in the order they are built: source order, but for a
/// `match`'s cases ([`case_order`]) and a `comptime match`'s, whose concluding
/// case is its `else`.
fn suites(op: &CheckedStmtOp) -> Vec<(Suite, &[CheckedStmtId])> {
    match op {
        CheckedStmtOp::If { branches, orelse }
        | CheckedStmtOp::ComptimeIf {
            branches, orelse, ..
        } => (branches.iter().enumerate())
            .map(|(index, (_, body))| (Suite::Arm(index), body.as_slice()))
            .chain(orelse.as_deref().map(otherwise))
            .collect(),
        CheckedStmtOp::While { body, orelse, .. } | CheckedStmtOp::For { body, orelse, .. } => {
            std::iter::once((Suite::Body, body.as_slice()))
                .chain(orelse.as_deref().map(otherwise))
                .collect()
        }
        CheckedStmtOp::Guard { orelse, .. } => vec![(Suite::Else, orelse)],
        CheckedStmtOp::ComptimeFor { body, .. }
        | CheckedStmtOp::Scope(body)
        | CheckedStmtOp::With { body, .. } => vec![(Suite::Body, body)],
        CheckedStmtOp::Try {
            body,
            handlers,
            orelse,
            finalbody,
            ..
        } => std::iter::once((Suite::Body, body.as_slice()))
            .chain(
                (handlers.iter().enumerate())
                    .map(|(index, handler)| (Suite::Handler(index), handler.body.as_slice())),
            )
            .chain(orelse.as_deref().map(otherwise))
            .chain(finalbody.as_deref().map(|body| (Suite::Finally, body)))
            .collect(),
        CheckedStmtOp::Match {
            cases, emission, ..
        } => (case_order(emission).into_iter())
            .map(|case| (Suite::Case(case), cases[case].body.as_slice()))
            .collect(),
        CheckedStmtOp::ComptimeMatch { cases, .. } => {
            let (_, concluding) = CheckedMatchCase::comptime_arms(cases);
            ((0..cases.len()).filter(|case| concluding != Some(*case)))
                .chain(concluding)
                .map(|case| (Suite::Case(case), cases[case].body.as_slice()))
                .collect()
        }
        _ => Vec::new(),
    }
}
