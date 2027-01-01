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
//! An `if`'s arm, each `elif`'s test and arm, and its `else` are built in that
//! order, which numbers their values, and placed by the op's region order. A
//! loop's body is built before its `else`, whose block its test leaves for it.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_checked::checked::{
    CaseSubject, CheckedCondition, CheckedNodeId, CheckedStmt, CheckedStmtId, CheckedStmtOp,
    IterationMode, IterationProtocol,
};
use mojito_common::owner::OwnerId;
use mojito_dialect::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ContinueOp, IfElifCondYieldOp, IfOp,
    LoopOp, MatchCompleteOp, MatchNextOp, MatchOp, UnreachableOp, YieldOp, loop_label_name, new_op,
    set_label,
};
use mojito_dialect::place::LoopLabel;

use crate::emitter::{EmitError, Emitter, region_block};
use crate::expr_tree::ExprTree;
use crate::stmts::terminator_op;

/// The loop a `break` or a `continue` leaves: the `hlcf.loop` labeled so, or
/// the innermost `hlcf.comptime.for`.
#[derive(Clone, Copy)]
pub enum LoopTarget {
    Loop(LoopLabel),
    ComptimeFor,
}

/// A part of an `hlcf.if`.
#[derive(Clone, Copy)]
pub enum Arm {
    Then,
    /// The arm of the `elif` at this index.
    Elif(usize),
    Else,
}

/// A part of an `hlcf.match`.
#[derive(Clone, Copy)]
pub enum MatchPart {
    /// The case at this index.
    Case(usize),
    Else,
}

/// What a `for` loop binds and iterates: a `for` statement's, or a
/// comprehension's `for` clause's, and the target's name.
pub struct ForHeader<'a> {
    pub binding: OwnerId,
    pub iter: CheckedNodeId,
    pub protocol: &'a IterationProtocol,
    pub name: &'a str,
}

/// The branches of an `if`: each one's condition and body.
type Branches = [(CheckedCondition, Vec<CheckedStmtId>)];

impl Emitter<'_> {
    /// Loop, conditional, or jump `node`.
    pub fn control_flow(&mut self, ctx: &mut Context, node: &CheckedStmt) -> Result<(), EmitError> {
        match &node.op {
            CheckedStmtOp::If { branches, orelse } => {
                let orelse = orelse.as_deref().unwrap_or_default();
                if branches.iter().any(|(cond, _)| cond.boolean().is_none()) {
                    self.conditional_chain(ctx, (branches, orelse))
                } else {
                    self.if_statement(ctx, branches, orelse)
                }
            }
            CheckedStmtOp::While { cond, body, orelse } => {
                let orelse = orelse.as_deref().unwrap_or_default();
                self.while_loop(ctx, cond, body, orelse)
            }
            CheckedStmtOp::For {
                var,
                binding,
                iter,
                body,
                orelse,
                protocol,
                ..
            } => {
                let (Some(owner), Some(protocol)) = (node.binding, protocol.as_deref()) else {
                    return self.refuse("stmt.For");
                };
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
                let orelse = orelse.as_deref().unwrap_or_default();
                self.for_loop(ctx, &header, orelse, |this, ctx| this.suite(ctx, body))
            }
            CheckedStmtOp::Guard { cond, orelse } => self.guard(ctx, cond, orelse),
            CheckedStmtOp::Break | CheckedStmtOp::Continue => self.leave(ctx, node),
            other => self.refuse(&format!("stmt.{}", other.kind_name())),
        }
    }

    /// The ops of the live statements of `body` into the block being built: up
    /// to the first that ends its block ([`CheckedTables::ends_block`]).
    pub fn suite(&mut self, ctx: &mut Context, body: &[CheckedStmtId]) -> Result<(), EmitError> {
        for id in body {
            if self.block_ended(ctx) {
                break;
            }
            self.statement(ctx, *id)?;
            if self.tables.ends_block(ctx, *id) {
                break;
            }
        }
        Ok(())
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

    /// The `hlcf.if` testing `cond`, then each condition of `elifs` in a region
    /// of its own, at the location of `cond`: `arm` builds each part.
    pub fn if_op(
        &mut self,
        ctx: &mut Context,
        cond: CheckedNodeId,
        elifs: &[CheckedNodeId],
        mut arm: impl FnMut(&mut Self, &mut Context, Arm) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        let location = self.location_of(cond);
        self.located(ctx, Some(location), |this, ctx| {
            let cond = this.tested(ctx, cond)?;
            let op = IfOp::new(ctx, cond, Vec::new(), elifs.len()).get_operation();
            let mut part = |this: &mut Self, ctx: &mut Context, index, part| {
                this.in_region(ctx, (op, index), |this, ctx| {
                    arm(this, ctx, part)?;
                    this.end_block::<YieldOp>(ctx);
                    Ok(())
                })
            };
            part(this, ctx, 0, Arm::Then)?;
            for (index, elif) in elifs.iter().enumerate() {
                this.in_region(ctx, (op, 2 + 2 * index), |this, ctx| {
                    let cond = this.tested(ctx, *elif)?;
                    let end = new_op::<IfElifCondYieldOp>(ctx, Vec::new(), vec![cond], 0);
                    this.terminate(ctx, end.get_operation());
                    Ok(())
                })?;
                part(this, ctx, 3 + 2 * index, Arm::Elif(index))?;
            }
            part(this, ctx, 1, Arm::Else)?;
            this.define(ctx, op, &[]);
            Ok(())
        })
    }

    /// The `hlcf.match` of `cases` cases, at the statement's location: `part`
    /// builds each part, the cases first.
    pub fn match_op(
        &mut self,
        ctx: &mut Context,
        cases: usize,
        mut part: impl FnMut(&mut Self, &mut Context, MatchPart) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        let location = self.statement.clone();
        self.located(ctx, location, |this, ctx| {
            let op = MatchOp::new(ctx, Vec::new(), cases).get_operation();
            for index in 0..cases {
                this.in_region(ctx, (op, 1 + index), |this, ctx| {
                    part(this, ctx, MatchPart::Case(index))
                })?;
            }
            this.in_region(ctx, (op, 0), |this, ctx| part(this, ctx, MatchPart::Else))?;
            this.define(ctx, op, &[]);
            Ok(())
        })
    }

    /// The `for` loop `header` describes, at the statement's location, as
    /// upstream's `emitForStmt` builds it:
    /// the iterable evaluated once and its `__iter__` called; then a loop that
    /// calls the iterator's raising `__next__` in a `try`, whose handler runs
    /// `orelse` and breaks, binds the loop target, and runs what `body` builds:
    /// a `for` statement's suite, or the clauses a comprehension's `for` clause
    /// is followed by. The handler is built after `body`, as upstream parses
    /// the loop's `else` after its body.
    ///
    /// The iterable and the iterator each have a slot of their own, since a
    /// borrowing `__iter__` must not clobber the source the iterator still
    /// refers to. Each is made once what comes before it is built, and the
    /// target's and the yielded value's in the loop, as upstream declares
    /// `$ITER` and the target. A held temporary the iterator may refer to is kept alive past
    /// the loop, which drops it once; any other source dies after `__iter__`, or
    /// is owned by the enclosing scope.
    pub fn for_loop(
        &mut self,
        ctx: &mut Context,
        header: &ForHeader<'_>,
        orelse: &[CheckedStmtId],
        body: impl FnOnce(&mut Self, &mut Context) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        let location = self.statement.clone();
        self.located(ctx, location, |this, ctx| {
            this.iterate(ctx, header, orelse, body)
        })
    }

    /// Run `body` inside the loop `target`, which a `break` in it leaves.
    pub fn within_loop<T>(&mut self, target: LoopTarget, body: impl FnOnce(&mut Self) -> T) -> T {
        self.loops.push(target);
        let value = body(self);
        self.loops.pop();
        value
    }

    /// The steps of [`Self::for_loop`].
    fn iterate(
        &mut self,
        ctx: &mut Context,
        header: &ForHeader<'_>,
        orelse: &[CheckedStmtId],
        body: impl FnOnce(&mut Self, &mut Context) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        let protocol = header.protocol;
        let Some(plan) = protocol.binding.as_deref() else {
            return self.refuse("iter.unplanned");
        };
        let iterable = self.iteration_source(ctx, header.iter, protocol, plan)?;
        let iterator = self.synthesized_slot(ctx, "$iterobj")?;
        self.located(ctx, None, |this, ctx| {
            this.get_iter(ctx, (iterable, iterator), protocol)
        })?;
        let held = protocol.borrowed_origin.is_none()
            && protocol.source_retained
            && protocol.mode == IterationMode::Borrowed;
        self.loop_op(ctx, |this, ctx, label| {
            let target = this.declare_local(ctx, header.name)?;
            let yielded = this.synthesized_slot(ctx, "$yield")?;
            let exit = this.next_element(ctx, (header, iterator, yielded), plan)?;
            let kept = [target, iterator].into_iter();
            this.loop_cleanups
                .push(kept.chain(held.then_some(iterable)).collect());
            this.located(ctx, None, |this, ctx| {
                this.bind_iteration(ctx, plan, (yielded, target, iterator), header.binding)
            })?;
            this.within_loop(LoopTarget::Loop(label), |this| body(this, ctx))?;
            this.loop_cleanups.pop();
            this.try_part_in(ctx, exit, |this, ctx| this.loop_exit(ctx, label, orelse))
        })?;
        if held {
            self.keep_alive(ctx, iterable)?;
        }
        Ok(())
    }

    /// An `if` whose conditions are all boolean.
    fn if_statement(
        &mut self,
        ctx: &mut Context,
        branches: &Branches,
        orelse: &[CheckedStmtId],
    ) -> Result<(), EmitError> {
        let conditions: Vec<_> = (branches.iter())
            .filter_map(|(cond, _)| cond.boolean())
            .collect();
        let Some((first, elifs)) = conditions.split_first() else {
            return Ok(());
        };
        self.if_op(ctx, *first, elifs, |this, ctx, arm| {
            this.suite(
                ctx,
                match arm {
                    Arm::Then => &branches[0].1,
                    Arm::Elif(index) => &branches[1 + index].1,
                    Arm::Else => orelse,
                },
            )
        })
    }

    /// An `if`/`elif`/`else` chain with a `case` condition, one branch at a
    /// time: a boolean branch is an `hlcf.if` whose `else` holds the rest of
    /// the chain, and a `case pattern = value` branch anchors the value, only
    /// when the branch is reached, and matches it as a one-case `hlcf.match`
    /// whose body is the branch's and whose `else` holds the rest, so the
    /// bindings exist in the body alone.
    fn conditional_chain(
        &mut self,
        ctx: &mut Context,
        (branches, orelse): (&Branches, &[CheckedStmtId]),
    ) -> Result<(), EmitError> {
        let Some(((cond, body), rest)) = branches.split_first() else {
            return self.suite(ctx, orelse);
        };
        let rest = (rest, orelse);
        match cond {
            CheckedCondition::Expr(test) => {
                self.if_op(ctx, *test, &[], |this, ctx, arm| match arm {
                    Arm::Else => this.conditional_chain(ctx, rest),
                    Arm::Then | Arm::Elif(_) => this.suite(ctx, body),
                })
            }
            CheckedCondition::Case { .. } => {
                self.condition_anchor(ctx, cond)?;
                self.match_op(ctx, 1, |this, ctx, part| match part {
                    MatchPart::Case(_) => {
                        this.condition_commands(ctx, cond)?;
                        this.suite(ctx, body)?;
                        this.end_block::<MatchCompleteOp>(ctx);
                        Ok(())
                    }
                    MatchPart::Else => {
                        this.conditional_chain(ctx, rest)?;
                        this.end_block::<YieldOp>(ctx);
                        Ok(())
                    }
                })
            }
        }
    }

    /// `while cond: body else: orelse`, as a loop whose body tests `cond`
    /// first. `orelse` is built after `body`, as upstream's `parseWhileStmt`
    /// parses them, in the block the test left for it. A `while case` anchors
    /// the value at each visit and matches it: a failed match runs `orelse` and
    /// leaves, as a false condition does, and the bindings exist in the body
    /// alone.
    fn while_loop(
        &mut self,
        ctx: &mut Context,
        cond: &CheckedCondition,
        body: &[CheckedStmtId],
        orelse: &[CheckedStmtId],
    ) -> Result<(), EmitError> {
        self.loop_op(ctx, |this, ctx, label| {
            let target = LoopTarget::Loop(label);
            match cond {
                CheckedCondition::Expr(test) => {
                    let exit = this.loop_test(ctx, *test)?;
                    this.within_loop(target, |this| this.suite(ctx, body))?;
                    this.in_block(ctx, exit, |this, ctx| this.loop_exit(ctx, label, orelse))
                }
                CheckedCondition::Case { .. } => {
                    this.condition_anchor(ctx, cond)?;
                    this.match_op(ctx, 1, |this, ctx, part| match part {
                        MatchPart::Case(_) => {
                            this.condition_commands(ctx, cond)?;
                            this.within_loop(target, |this| this.suite(ctx, body))?;
                            this.end_block::<MatchCompleteOp>(ctx);
                            Ok(())
                        }
                        MatchPart::Else => this.loop_exit(ctx, label, orelse),
                    })
                }
            }
        })
    }

    /// `guard`, as upstream's `parseGuardStmt` emits it: the anchor of a `case`
    /// condition in the enclosing scope, then one `hlcf.match` whose case tests
    /// the condition, the pattern's commands or the boolean's `hlcf.if { yield }
    /// else { match.next }`, and completes, and whose `else` is the `else`
    /// block, ending unreachable since it does not fall through. The bindings
    /// the case declares serve the rest of the block, as upstream's
    /// `installBindings` puts them.
    fn guard(
        &mut self,
        ctx: &mut Context,
        cond: &CheckedCondition,
        orelse: &[CheckedStmtId],
    ) -> Result<(), EmitError> {
        self.condition_anchor(ctx, cond)?;
        self.match_op(ctx, 1, |this, ctx, part| match part {
            MatchPart::Case(_) => {
                match cond {
                    CheckedCondition::Expr(test) => {
                        this.if_op(ctx, *test, &[], |this, ctx, arm| {
                            if matches!(arm, Arm::Else) {
                                this.end_block::<MatchNextOp>(ctx);
                            }
                            Ok(())
                        })?;
                    }
                    CheckedCondition::Case { .. } => {
                        this.condition_commands(ctx, cond)?;
                    }
                }
                this.end_block::<MatchCompleteOp>(ctx);
                Ok(())
            }
            MatchPart::Else => {
                this.suite(ctx, orelse)?;
                this.end_block::<UnreachableOp>(ctx);
                Ok(())
            }
        })
    }

    /// `break` or `continue` `node`: a terminator naming the innermost
    /// enclosing loop.
    fn leave(&self, ctx: &mut Context, node: &CheckedStmt) -> Result<(), EmitError> {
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

    /// An `hlcf.loop` at the statement's location, labeled with the next label of
    /// the function as `LowerSemanticCF` numbers loops, whose body `body`
    /// builds.
    fn loop_op(
        &mut self,
        ctx: &mut Context,
        body: impl FnOnce(&mut Self, &mut Context, LoopLabel) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        let label = LoopLabel(self.next_loop);
        self.next_loop += 1;
        let name = loop_label_name(label);
        let op = LoopOp::new(ctx, Vec::new(), Vec::new(), Some(name)).get_operation();
        let enclosing = self.loop_cleanups.len();
        self.in_region(ctx, (op, 0), |this, ctx| {
            body(this, ctx, label)?;
            if !this.block_ended(ctx) {
                let next = jump::<ContinueOp>(ctx, label);
                this.terminate(ctx, next);
            }
            Ok(())
        })?;
        self.loop_cleanups.truncate(enclosing);
        self.define(ctx, op, &[]);
        Ok(())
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

    /// Leave loop `label` through its `else` body: run `orelse`, outside the
    /// loop, then break.
    fn loop_exit(
        &mut self,
        ctx: &mut Context,
        label: LoopLabel,
        orelse: &[CheckedStmtId],
    ) -> Result<(), EmitError> {
        self.suite(ctx, orelse)?;
        if !self.block_ended(ctx) {
            let leave = jump::<BreakOp>(ctx, label);
            self.terminate(ctx, leave);
        }
        Ok(())
    }

    /// The declaration anchoring the value of a `case` condition; none for a
    /// boolean.
    fn condition_anchor(
        &mut self,
        ctx: &mut Context,
        cond: &CheckedCondition,
    ) -> Result<(), EmitError> {
        match cond {
            CheckedCondition::Case {
                subject: CaseSubject::Anchor(anchor),
                ..
            } => self.statement(ctx, *anchor),
            _ => Ok(()),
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

/// The terminator `T` naming loop `label`.
fn jump<T: Op>(ctx: &mut Context, label: LoopLabel) -> Ptr<Operation> {
    let op = terminator_op::<T>(ctx);
    set_label(ctx, op, Some(loop_label_name(label)));
    op
}
