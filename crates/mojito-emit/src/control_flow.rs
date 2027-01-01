//! Loops and conditionals, the counterpart of `parseIfStmt`, `parseWhileStmt`,
//! `emitForStmt`, `parseGuardStmt`, and `emitBreakStmt` of upstream's
//! `ParserStmts.cpp`: each op and its regions built from the checked statement.
//!
//! An `if` is an `hlcf.if`, each `elif`'s test in a condition region, and a
//! chain with a `case` condition is one branch at a time, the rest of it in the
//! branch's `else`. A `while` and a `for` are each a labeled `hlcf.loop`, whose
//! body opens with the test, or the call of `__next__`
//! ([`crate::iteration`]), that leaves it, as `LowerSemanticCF` leaves them. The
//! loop's `else` runs there, outside the loop, so a `break` of its own leaves
//! the enclosing one. A `break` or a `continue` ends its block naming the
//! innermost loop. A `guard` is an `hlcf.match` whose bindings stay in the
//! enclosing scope. The commands of a `case` condition are built by
//! [`crate::patterns`].
//!
//! Each op is built by an open step, one that enters each of its regions, and a
//! close step, and a statement's suites are built between them
//! ([`crate::suites`]). A comprehension's clauses take the same steps over the
//! clauses after them ([`crate::comprehensions`]).
//!
//! An `if`'s arm, each `elif`'s test and arm, and its `else` are built in that
//! order, which numbers their values, and placed by the op's region order. A
//! loop's body is built before its `else`, whose block its test leaves for it.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_checked::checked::{
    CaseSubject, CheckedCondition, CheckedNodeId, CheckedStmt, CheckedStmtOp, IterationMode,
    IterationProtocol,
};
use mojito_checked::steps::Suite;
use mojito_common::owner::OwnerId;
use mojito_common::slot::VarId;
use mojito_dialect::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ContinueOp, IfElifCondYieldOp, IfOp,
    LoopOp, MatchCompleteOp, MatchNextOp, MatchOp, UnreachableOp, YieldOp, loop_label_name, new_op,
    set_label,
};
use mojito_dialect::place::LoopLabel;

use crate::emitter::{EmitError, Emitter, LeftBlock, region_block};
use crate::expr_tree::ExprTree;
use crate::stmts::{Located, terminator_op};
use crate::try_stmt::LeftPart;

/// The loop a `break` or a `continue` leaves: the `hlcf.loop` labeled so, or
/// the innermost `hlcf.comptime.for`.
#[derive(Clone, Copy)]
pub enum LoopTarget {
    Loop(LoopLabel),
    ComptimeFor,
}

/// What a `for` loop binds and iterates: a `for` statement's, or a
/// comprehension's `for` clause's, and the target's name.
pub struct ForHeader<'a> {
    pub binding: OwnerId,
    pub iter: CheckedNodeId,
    pub protocol: &'a IterationProtocol,
    pub name: &'a str,
}

/// An open `hlcf.if`.
pub struct OpenIf {
    op: Ptr<Operation>,
    located: Located,
    /// The block the arm being built was entered from.
    left: Option<LeftBlock>,
}

/// An open `hlcf.match`.
pub struct OpenMatch {
    op: Ptr<Operation>,
    located: Located,
    /// The block the region being built was entered from.
    left: Option<LeftBlock>,
}

/// An open `if` statement: each op of its chain, the next one in the `else` of
/// the one before.
#[derive(Default)]
pub struct IfArms {
    links: Vec<ArmLink>,
    /// Whether the last link's `else` is being built.
    orelse: bool,
}

/// An open `while` statement.
pub struct WhileLoop {
    open: OpenLoop,
    test: WhileTest,
    /// Whether what leaves the loop is being built.
    exiting: bool,
}

/// An open `for` loop.
pub struct ForLoop {
    located: Located,
    open: OpenLoop,
    /// The handler of the `try` around the call of `__next__`, which leaves the
    /// loop.
    exit: Ptr<BasicBlock>,
    /// The iterable's slot, when the iterator may refer to it past its
    /// `__iter__`.
    held: Option<VarId>,
    /// What the loop's body left, once what leaves the loop is being built.
    exiting: Option<LeftPart>,
}

impl Emitter<'_> {
    /// Enter arm `suite` of `if` statement `node`.
    ///
    /// An `if` whose conditions are all boolean is one `hlcf.if`, each `elif`'s
    /// test in a condition region. A chain with a `case` condition is built one
    /// branch at a time: a boolean branch is an `hlcf.if` whose `else` holds
    /// the rest of the chain, and a `case pattern = value` branch anchors the
    /// value, only when the branch is reached, and matches it as a one-case
    /// `hlcf.match` whose body is the branch's and whose `else` holds the rest,
    /// so the bindings exist in the body alone.
    pub fn enter_arm(
        &mut self,
        ctx: &mut Context,
        arms: &mut IfArms,
        node: &CheckedStmt,
        suite: Suite,
    ) -> Result<(), EmitError> {
        let CheckedStmtOp::If { branches, .. } = &node.op else {
            return self.refuse("stmt.If");
        };
        let Suite::Arm(index) = suite else {
            self.enter_otherwise(ctx, arms);
            return Ok(());
        };
        let boolean = branches.iter().all(|(cond, _)| cond.boolean().is_some());
        let cond = &branches[index].0;
        match (cond, arms.links.last_mut()) {
            (CheckedCondition::Expr(test), Some(ArmLink::If(open))) if boolean => {
                return self.next_arm(ctx, open, (index - 1, *test));
            }
            (_, Some(_)) => self.enter_otherwise(ctx, arms),
            (_, None) => {}
        }
        arms.orelse = false;
        arms.links.push(match cond {
            CheckedCondition::Expr(test) => {
                let elifs = if boolean { branches.len() - 1 } else { 0 };
                ArmLink::If(self.open_if(ctx, *test, elifs)?)
            }
            CheckedCondition::Case { .. } => ArmLink::Match(self.open_condition(ctx, cond)?),
        });
        Ok(())
    }

    /// Close an `if` statement, its `else` empty when it has none.
    pub fn close_arms(&mut self, ctx: &mut Context, mut arms: IfArms) -> Result<(), EmitError> {
        if !arms.orelse {
            self.enter_otherwise(ctx, &mut arms);
        }
        while let Some(link) = arms.links.pop() {
            match link {
                ArmLink::If(open) => self.close_if(ctx, open)?,
                ArmLink::Match(open) => {
                    self.end_block::<YieldOp>(ctx);
                    self.close_match(ctx, open)?;
                }
            }
        }
        Ok(())
    }

    /// Enter suite `suite` of `while` statement `node`: a loop whose body tests
    /// the condition first, and whose `else` is built after that body, as
    /// upstream's `parseWhileStmt` parses them, in the block the test left for
    /// it. A `while case` anchors the value at each visit and matches it: a
    /// failed match runs the `else` and leaves, as a false condition does, and
    /// the bindings exist in the body alone.
    pub fn enter_while(
        &mut self,
        ctx: &mut Context,
        open: &mut Option<WhileLoop>,
        node: &CheckedStmt,
        suite: Suite,
    ) -> Result<(), EmitError> {
        let CheckedStmtOp::While { cond, .. } = &node.op else {
            return self.refuse("stmt.While");
        };
        if suite == Suite::Else {
            return match open {
                Some(open) => {
                    self.exit_while(ctx, open);
                    Ok(())
                }
                None => self.refuse("stmt.While"),
            };
        }
        let entered = self.open_loop(ctx);
        let test = match cond {
            CheckedCondition::Expr(test) => WhileTest::If {
                exit: self.loop_test(ctx, *test)?,
                left: None,
            },
            CheckedCondition::Case { .. } => WhileTest::Match(self.open_condition(ctx, cond)?),
        };
        self.loops.push(LoopTarget::Loop(entered.label));
        *open = Some(WhileLoop {
            open: entered,
            test,
            exiting: false,
        });
        Ok(())
    }

    pub fn close_while(
        &mut self,
        ctx: &mut Context,
        open: Option<WhileLoop>,
    ) -> Result<(), EmitError> {
        let Some(mut open) = open else {
            return self.refuse("stmt.While");
        };
        if !open.exiting {
            self.exit_while(ctx, &mut open);
        }
        self.end_loop_exit(ctx, &open.open);
        match open.test {
            WhileTest::If { left, .. } => {
                if let Some(left) = left {
                    self.leave_block(left);
                }
            }
            WhileTest::Match(case) => self.close_match(ctx, case)?,
        }
        self.close_loop(ctx, open.open);
        Ok(())
    }

    /// Enter suite `suite` of `for` statement `node` ([`Self::open_for`]).
    pub fn enter_for(
        &mut self,
        ctx: &mut Context,
        open: &mut Option<ForLoop>,
        node: &CheckedStmt,
        suite: Suite,
    ) -> Result<(), EmitError> {
        match (&node.op, node.binding, open) {
            (CheckedStmtOp::For { .. }, _, Some(open)) if suite == Suite::Else => {
                self.exit_for(open);
                Ok(())
            }
            (
                CheckedStmtOp::For {
                    var,
                    binding,
                    iter,
                    protocol: Some(protocol),
                    ..
                },
                Some(owner),
                open @ None,
            ) => {
                debug_assert!((protocol.binding.as_deref()).is_some_and(|plan| {
                    plan.mode == *binding
                        && node
                            .binding_ty
                            .is_some_and(|ty| ty.is_equal_canon(ctx, plan.binding_ty))
                }));
                let header = ForHeader {
                    binding: owner,
                    iter: *iter,
                    protocol,
                    name: var,
                };
                *open = Some(self.open_for(ctx, &header)?);
                Ok(())
            }
            _ => self.refuse("stmt.For"),
        }
    }

    /// Open the `for` loop `header` describes, at the statement's location, as
    /// upstream's `emitForStmt` builds it, and enter its body:
    /// the iterable evaluated once and its `__iter__` called; then a loop that
    /// calls the iterator's raising `__next__` in a `try`, whose handler leaves
    /// the loop ([`Self::close_for`]), and binds the loop target. The body is a
    /// `for` statement's suite, or the clauses a comprehension's `for` clause
    /// is followed by.
    ///
    /// The iterable and the iterator each have a slot of their own, since a
    /// borrowing `__iter__` must not clobber the source the iterator still
    /// refers to. Each is made once what comes before it is built, and the
    /// target's and the yielded value's in the loop, as upstream declares
    /// `$ITER` and the target. A held temporary the iterator may refer to is kept alive past
    /// the loop, which drops it once; any other source dies after `__iter__`, or
    /// is owned by the enclosing scope.
    pub fn open_for(
        &mut self,
        ctx: &mut Context,
        header: &ForHeader<'_>,
    ) -> Result<ForLoop, EmitError> {
        let location = self.statement.clone();
        let located = self.open_located(location);
        let protocol = header.protocol;
        let Some(plan) = protocol.binding.as_deref() else {
            return self.refuse("iter.unplanned");
        };
        let iterable = self.iteration_source(ctx, header.iter, protocol, plan)?;
        let iterator = self.synthesized_slot(ctx, "$iterobj")?;
        self.located(ctx, None, |this, ctx| {
            this.get_iter(ctx, (iterable, iterator), protocol)
        })?;
        let held = (protocol.borrowed_origin.is_none()
            && protocol.source_retained
            && protocol.mode == IterationMode::Borrowed)
            .then_some(iterable);
        let open = self.open_loop(ctx);
        let target = self.declare_local(ctx, header.name)?;
        let yielded = self.synthesized_slot(ctx, "$yield")?;
        let exit = self.next_element(ctx, (header, iterator, yielded), plan)?;
        self.loop_cleanups
            .push([target, iterator].into_iter().chain(held).collect());
        self.located(ctx, None, |this, ctx| {
            this.bind_iteration(ctx, plan, (yielded, target, iterator), header.binding)
        })?;
        self.loops.push(LoopTarget::Loop(open.label));
        Ok(ForLoop {
            located,
            open,
            exit,
            held,
            exiting: None,
        })
    }

    /// Close a `for` loop. What leaves it, its `else` and then a break, is
    /// built in the handler of its `try` after its body, as upstream parses the
    /// loop's `else` after its body.
    pub fn close_for(&mut self, ctx: &mut Context, mut open: ForLoop) -> Result<(), EmitError> {
        if open.exiting.is_none() {
            self.exit_for(&mut open);
        }
        self.end_loop_exit(ctx, &open.open);
        if let Some(body) = open.exiting {
            self.leave_part(body);
        }
        self.close_loop(ctx, open.open);
        if let Some(iterable) = open.held {
            self.keep_alive(ctx, iterable)?;
        }
        self.close_located(ctx, open.located)
    }

    /// Enter the `else` of `guard` statement `node`, its condition met first, as
    /// upstream's `parseGuardStmt` emits it: the anchor of a `case`
    /// condition in the enclosing scope, then one `hlcf.match` whose case tests
    /// the condition, the pattern's commands or the boolean's `hlcf.if { yield }
    /// else { match.next }`, and completes, and whose `else` is the `else`
    /// block. The bindings the case declares serve the rest of the block, as
    /// upstream's `installBindings` puts them.
    pub fn enter_guard(
        &mut self,
        ctx: &mut Context,
        open: &mut Option<OpenMatch>,
        node: &CheckedStmt,
    ) -> Result<(), EmitError> {
        let CheckedStmtOp::Guard { cond, .. } = &node.op else {
            return self.refuse("stmt.Guard");
        };
        let mut case = self.open_condition(ctx, cond)?;
        if let CheckedCondition::Expr(test) = cond {
            self.case_test(ctx, *test)?;
        }
        self.end_block::<MatchCompleteOp>(ctx);
        self.enter_match_else(ctx, &mut case);
        *open = Some(case);
        Ok(())
    }

    /// Close a `guard`, whose `else` ends unreachable since it does not fall
    /// through.
    pub fn close_guard(
        &mut self,
        ctx: &mut Context,
        open: Option<OpenMatch>,
    ) -> Result<(), EmitError> {
        let Some(open) = open else {
            return self.refuse("stmt.Guard");
        };
        self.end_block::<UnreachableOp>(ctx);
        self.close_match(ctx, open)
    }

    /// `break` or `continue` `node`: a terminator naming the innermost
    /// enclosing loop.
    pub fn leave(&self, ctx: &mut Context, node: &CheckedStmt) -> Result<(), EmitError> {
        let exits = matches!(node.op, CheckedStmtOp::Break);
        let op = match (self.loops.last(), exits) {
            (Some(LoopTarget::Loop(label)), true) => jump::<BreakOp>(ctx, *label),
            (Some(LoopTarget::Loop(label)), false) => jump::<ContinueOp>(ctx, *label),
            (Some(LoopTarget::ComptimeFor), true) => terminator_op::<ComptimeForBreakOp>(ctx),
            (Some(LoopTarget::ComptimeFor), false) => terminator_op::<ComptimeForContinueOp>(ctx),
            (None, _) => return self.refuse(&format!("stmt.{}", node.op.kind_name())),
        };
        self.terminate(ctx, op);
        Ok(())
    }

    /// Open the `hlcf.if` testing `cond`, with `elifs` condition regions, at the
    /// location of `cond`, and enter its first arm.
    pub fn open_if(
        &mut self,
        ctx: &mut Context,
        cond: CheckedNodeId,
        elifs: usize,
    ) -> Result<OpenIf, EmitError> {
        let location = self.location_of(cond);
        let located = self.open_located(Some(location));
        let cond = self.tested(ctx, cond)?;
        let op = IfOp::new(ctx, cond, Vec::new(), elifs).get_operation();
        self.define(ctx, op, &[]);
        let left = Some(self.enter_region(ctx, (op, 0)));
        Ok(OpenIf { op, located, left })
    }

    /// End the arm of `open` being built, test `cond` in the condition region
    /// of the `elif` at `index`, and enter that one's arm.
    pub fn next_arm(
        &mut self,
        ctx: &mut Context,
        open: &mut OpenIf,
        (index, cond): (usize, CheckedNodeId),
    ) -> Result<(), EmitError> {
        self.end_arm(ctx, open);
        let left = self.enter_region(ctx, (open.op, 2 + 2 * index));
        let cond = self.tested(ctx, cond)?;
        let end = new_op::<IfElifCondYieldOp>(ctx, Vec::new(), vec![cond], 0);
        self.terminate(ctx, end.get_operation());
        self.leave_block(left);
        open.left = Some(self.enter_region(ctx, (open.op, 3 + 2 * index)));
        Ok(())
    }

    /// End the arm of `open` being built, and enter its `else`.
    pub fn else_arm(&mut self, ctx: &mut Context, open: &mut OpenIf) {
        self.end_arm(ctx, open);
        open.left = Some(self.enter_region(ctx, (open.op, 1)));
    }

    /// Close `open`, whose `else` is being built.
    pub fn close_if(&mut self, ctx: &mut Context, mut open: OpenIf) -> Result<(), EmitError> {
        self.end_arm(ctx, &mut open);
        self.close_located(ctx, open.located)
    }

    /// Close `open`, whose one arm is being built, with an empty `else`.
    pub fn close_then(&mut self, ctx: &mut Context, mut open: OpenIf) -> Result<(), EmitError> {
        self.else_arm(ctx, &mut open);
        self.close_if(ctx, open)
    }

    /// Open the `hlcf.match` of `cases` cases, at the statement's location.
    pub fn open_match(&mut self, ctx: &mut Context, cases: usize) -> OpenMatch {
        let location = self.statement.clone();
        let located = self.open_located(location);
        let op = MatchOp::new(ctx, Vec::new(), cases).get_operation();
        self.define(ctx, op, &[]);
        OpenMatch {
            op,
            located,
            left: None,
        }
    }

    /// Enter case `index` of `open`, past the region being built.
    pub fn enter_match_case(&mut self, ctx: &mut Context, open: &mut OpenMatch, index: usize) {
        self.enter_match_region(ctx, open, 1 + index);
    }

    /// Enter the `else` of `open`, past the region being built.
    pub fn enter_match_else(&mut self, ctx: &mut Context, open: &mut OpenMatch) {
        self.enter_match_region(ctx, open, 0);
    }

    pub fn close_match(&mut self, ctx: &mut Context, open: OpenMatch) -> Result<(), EmitError> {
        if let Some(left) = open.left {
            self.leave_block(left);
        }
        self.close_located(ctx, open.located)
    }

    /// Test `test` of a case, whose failure advances to the next one.
    pub fn case_test(&mut self, ctx: &mut Context, test: CheckedNodeId) -> Result<(), EmitError> {
        let mut open = self.open_if(ctx, test, 0)?;
        self.else_arm(ctx, &mut open);
        self.end_block::<MatchNextOp>(ctx);
        self.close_if(ctx, open)
    }

    /// Whether a statement ended the block being built.
    pub fn block_ended(&self, ctx: &Context) -> bool {
        self.block().deref(ctx).get_terminator(ctx).is_some()
    }

    /// End the block being built with the terminator `T`, unless a statement
    /// ended it.
    pub fn end_block<T: Op>(&self, ctx: &mut Context) {
        if !self.block_ended(ctx) {
            let terminator = terminator_op::<T>(ctx);
            self.terminate(ctx, terminator);
        }
    }

    /// End the last link's arm, and enter its `else`.
    fn enter_otherwise(&mut self, ctx: &mut Context, arms: &mut IfArms) {
        arms.orelse = true;
        match arms.links.last_mut() {
            Some(ArmLink::If(open)) => self.else_arm(ctx, open),
            Some(ArmLink::Match(open)) => {
                self.end_block::<MatchCompleteOp>(ctx);
                self.enter_match_else(ctx, open);
            }
            None => {}
        }
    }

    /// Enter what leaves a `while`, past its body: its `else`, outside the loop.
    fn exit_while(&mut self, ctx: &mut Context, open: &mut WhileLoop) {
        open.exiting = true;
        self.loops.pop();
        match &mut open.test {
            WhileTest::If { exit, left } => *left = Some(self.enter_block(*exit)),
            WhileTest::Match(case) => {
                self.end_block::<MatchCompleteOp>(ctx);
                self.enter_match_else(ctx, case);
            }
        }
    }

    /// Enter what leaves a `for`, past its body: its `else`, outside the loop.
    fn exit_for(&mut self, open: &mut ForLoop) {
        self.loops.pop();
        self.loop_cleanups.pop();
        open.exiting = Some(self.enter_part(open.exit));
    }

    /// End what leaves loop `open` with a break.
    fn end_loop_exit(&self, ctx: &mut Context, open: &OpenLoop) {
        if !self.block_ended(ctx) {
            let leave = jump::<BreakOp>(ctx, open.label);
            self.terminate(ctx, leave);
        }
    }

    /// Open an `hlcf.loop` at the statement's location, labeled with the next
    /// label of the function as `LowerSemanticCF` numbers loops, and enter its
    /// body.
    fn open_loop(&mut self, ctx: &mut Context) -> OpenLoop {
        let label = LoopLabel(self.next_loop);
        self.next_loop += 1;
        let name = loop_label_name(label);
        let op = LoopOp::new(ctx, Vec::new(), Vec::new(), Some(name)).get_operation();
        self.define(ctx, op, &[]);
        OpenLoop {
            label,
            cleanups: self.loop_cleanups.len(),
            left: self.enter_region(ctx, (op, 0)),
        }
    }

    fn close_loop(&mut self, ctx: &mut Context, open: OpenLoop) {
        if !self.block_ended(ctx) {
            let next = jump::<ContinueOp>(ctx, open.label);
            self.terminate(ctx, next);
        }
        self.leave_block(open.left);
        self.loop_cleanups.truncate(open.cleanups);
    }

    /// The `hlcf.if` that opens a round of a `while`, testing `cond`. The block
    /// a false condition enters is answered empty: what leaves the loop is built
    /// there once the loop's body is.
    fn loop_test(
        &mut self,
        ctx: &mut Context,
        cond: CheckedNodeId,
    ) -> Result<Ptr<BasicBlock>, EmitError> {
        let location = self.location_of(cond);
        self.located(ctx, Some(location), |this, ctx| {
            let cond = this.tested(ctx, cond)?;
            let op = IfOp::new(ctx, cond, Vec::new(), 0).get_operation();
            this.terminated_region::<YieldOp>(ctx, (op, 0));
            let exit = region_block(ctx, (op, 1));
            this.define(ctx, op, &[]);
            Ok(exit)
        })
    }

    /// Open the one-case `hlcf.match` of condition `cond`, and enter its case,
    /// past the commands of a `case` condition, whose value is anchored before
    /// the op.
    fn open_condition(
        &mut self,
        ctx: &mut Context,
        cond: &CheckedCondition,
    ) -> Result<OpenMatch, EmitError> {
        if let CheckedCondition::Case {
            subject: CaseSubject::Anchor(anchor),
            ..
        } = cond
        {
            self.statement(ctx, *anchor)?;
        }
        let mut open = self.open_match(ctx, 1);
        self.enter_match_case(ctx, &mut open, 0);
        self.condition_commands(ctx, cond)?;
        Ok(open)
    }

    fn enter_match_region(&mut self, ctx: &mut Context, open: &mut OpenMatch, region: usize) {
        if let Some(left) = open.left.take() {
            self.leave_block(left);
        }
        open.left = Some(self.enter_region(ctx, (open.op, region)));
    }

    fn end_arm(&mut self, ctx: &mut Context, open: &mut OpenIf) {
        if let Some(left) = open.left.take() {
            self.end_block::<YieldOp>(ctx);
            self.leave_block(left);
        }
    }

    /// The `i1` checked condition `cond` tests, its anchors kept alive up to it.
    fn tested(
        &mut self,
        ctx: &mut Context,
        cond: CheckedNodeId,
    ) -> Result<pliron::value::Value, EmitError> {
        self.take_expression(ctx, cond)?;
        let tested = self.condition(ctx, &ExprTree::of(self.tables, cond))?;
        self.flush_anchors(ctx)?;
        Ok(tested)
    }
}

/// An op of an open `if` statement's chain.
enum ArmLink {
    If(OpenIf),
    Match(OpenMatch),
}

/// An open `hlcf.loop`.
struct OpenLoop {
    label: LoopLabel,
    /// How many loops' slots [`crate::emitter::OpenBody::loop_cleanups`] held
    /// outside it.
    cleanups: usize,
    left: LeftBlock,
}

/// What a round of an open `while` tests first.
enum WhileTest {
    /// A boolean, whose failure enters `exit`. `left` is the block that one was
    /// entered from.
    If {
        exit: Ptr<BasicBlock>,
        left: Option<LeftBlock>,
    },
    /// A `case` condition.
    Match(OpenMatch),
}

/// The terminator `T` naming loop `label`.
fn jump<T: Op>(ctx: &mut Context, label: LoopLabel) -> Ptr<Operation> {
    let op = terminator_op::<T>(ctx);
    set_label(ctx, op, Some(loop_label_name(label)));
    op
}
