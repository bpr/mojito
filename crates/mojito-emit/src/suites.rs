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
//! ([`crate::patterns`]), which the check has emitted by then
//! ([`CheckedStmtOp::header`]).
//!
//! A nested `def` is an open statement whose one suite is the body of another
//! function. Each step within it goes to that body, the innermost one open
//! ([`OpenSuites::step_of`]), and its close stores the closure in the body around
//! it, as upstream's `constructClosure` does past the nested body. The
//! statements of a suite nothing builds are taken too, for the closures they
//! declare alone.
//!
//! The check takes the steps of a body as it checks it, a statement at a time.
//! A body whose nodes are all there, a lambda's or a package's, takes
//! [`body_steps`].

use pliron::context::Context;

use mojito_checked::checked::{CheckedStmt, CheckedStmtId, CheckedStmtOp, CheckedTables};
use mojito_checked::closure_uses::LoopIndex;
use mojito_checked::steps::{Reach, StmtPart, Suite};
use mojito_common::token::SourceSpan;

use crate::binders::EnclosingBinders;
use crate::closures::OpenClosure;
use crate::comptime_flow::{ComptimeArms, ComptimeCases, ComptimeLoop};
use crate::control_flow::{ForLoop, IfArms, OpenMatch, WhileLoop};
use crate::emitter::{EmitError, Emitter, OpenUnit};
use crate::patterns::MatchCases;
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
    id: CheckedStmtId,
    statement: Option<SourceSpan>,
    /// Where the closures it declares begin ([`Emitter::closure_mark`]).
    mark: usize,
    located: Option<Located>,
    reach: Reach,
    construct: Construct,
}

/// Whose step one of an open body is.
pub enum StepOf<'o> {
    Own,
    /// A dead nested `def`'s: it builds nothing.
    Dead,
    /// The open nested `def`'s.
    Closure(&'o mut OpenUnit),
}

impl OpenSuites {
    /// Whose `step` is, this the innermost open statement of its body.
    pub fn step_of(&mut self, step: BodyStep) -> StepOf<'_> {
        if step == BodyStep::Close(self.id) {
            return StepOf::Own;
        }
        match &mut self.construct {
            Construct::Def(None) => StepOf::Dead,
            Construct::Def(Some(closure)) => {
                closure.unit.as_mut().map_or(StepOf::Own, StepOf::Closure)
            }
            _ => StepOf::Own,
        }
    }

    /// The functions of the nested `def` it is, while one is open.
    pub const fn closure(&mut self) -> Option<&mut OpenUnit> {
        match &mut self.construct {
            Construct::Def(Some(closure)) => closure.unit.as_mut(),
            _ => None,
        }
    }

    /// Erase what is built of the nested `def` it is.
    pub fn erase(self, ctx: &mut Context) {
        if let Construct::Def(Some(closure)) = self.construct {
            closure.erase(ctx);
        }
    }
}

impl<'a> Emitter<'a> {
    /// Take `step`.
    pub fn step(&mut self, ctx: &mut Context, step: BodyStep) -> Result<(), EmitError> {
        self.bind_named_captures(ctx, step)?;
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
    /// declares that no step reached are emitted, in the binders it stands in, an
    /// open `def` is erased, and nothing more is built.
    pub fn abandon(&mut self, ctx: &mut Context) {
        while let Some(open) = self.open.pop() {
            match open.construct {
                Construct::ComptimeFor(Some(open)) => self.leave_comptime_loop(open.binders),
                Construct::Dead(Some(around)) => self.binders = around,
                Construct::Def(Some(closure)) => closure.erase(ctx),
                _ => {}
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
        } else if self.reach.live {
            let (id, suite) = (node.id, None);
            self.take_dead_parts(ctx, vec![StmtPart::Statement { id, suite }])?;
        }
        self.pass(ctx, node);
        Ok(())
    }

    /// Whether the next statement of the suite being built is one to build:
    /// none is once the block has its terminator.
    fn reached(&mut self, ctx: &Context) -> bool {
        if self.reach.is_built() && self.block_ended(ctx) {
            self.reach.live = false;
        }
        self.reach.is_built()
    }

    /// Go past statement `node` of the suite being taken, whose closures are
    /// emitted: one that ends its block leaves the rest of the suite dead
    /// ([`CheckedTables::ends_block`]).
    fn pass(&mut self, ctx: &Context, node: &CheckedStmt) {
        self.reach.live = self.reach.live && !self.tables.ends_block(ctx, node.id);
    }

    fn open_statement(&mut self, ctx: &mut Context, node: &CheckedStmt) -> Result<(), EmitError> {
        let built = self.reached(ctx);
        let mut open = OpenSuites {
            id: node.id,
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
                    | CheckedStmtOp::Def(_)
            ) {
                open.located = Some(self.open_located(Some(node.location())));
            }
            open.construct = self.open_construct(ctx, node)?;
        } else if let CheckedStmtOp::Def(_) = &node.op {
            let closure = (self.reach.live).then(|| OpenClosure::new(node.id, false));
            open.construct = Construct::Def(closure);
        } else if self.reach.live {
            self.take_dead_parts(ctx, node.op.header(None))?;
            open.construct = Construct::Dead(None);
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
            CheckedStmtOp::Def(_) => Construct::Def(Some(OpenClosure::new(node.id, true))),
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
        self.reach = match &open.construct {
            Construct::Closed | Construct::Def(_) => self.reach,
            Construct::Dead(_) => Reach {
                live: true,
                lowered: false,
            },
            _ => Reach::BODY,
        };
        let entered = match &mut open.construct {
            Construct::Closed | Construct::Scope => Ok(()),
            Construct::Def(closure) => {
                if let Some(closure) = closure {
                    self.enter_closure(ctx, closure);
                }
                Ok(())
            }
            Construct::Dead(around) => {
                if let Some(index) = LoopIndex::of_loop(ctx, node) {
                    let inner = self.binders.with_loops(ctx, &[index]);
                    *around = Some(std::mem::replace(&mut self.binders, inner));
                }
                self.take_dead_parts(ctx, node.op.header(Some(suite)))
            }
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
        self.pass(ctx, node);
        Ok(())
    }

    fn close_construct(
        &mut self,
        ctx: &mut Context,
        construct: Construct,
        node: &CheckedStmt,
    ) -> Result<(), EmitError> {
        match construct {
            Construct::Closed | Construct::Scope => Ok(()),
            Construct::Dead(around) => {
                if let Some(around) = around {
                    self.binders = around;
                }
                Ok(())
            }
            Construct::Def(closure) => match closure {
                Some(closure) => self.close_def(ctx, closure, node),
                None => Ok(()),
            },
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
    /// A statement after the block's end. Its steps build nothing.
    Closed,
    /// One of a suite that is not lowered ([`Reach`]): its steps emit its
    /// closures alone. An entered `comptime for` holds the binders around it.
    Dead(Option<EnclosingBinders>),
    /// A nested `def`, whose body the steps within it build. `None` for one
    /// after the block's end.
    Def(Option<OpenClosure>),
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
        let compound = tables.statement(*id).filter(|node| node.op.is_compound());
        let Some(node) = compound else {
            steps.push(BodyStep::Statement(*id));
            continue;
        };
        steps.push(BodyStep::Open(*id));
        for (suite, body) in node.op.suites() {
            steps.push(BodyStep::Enter(*id, suite));
            push_steps(tables, body, steps);
        }
        steps.push(BodyStep::Close(*id));
    }
}
