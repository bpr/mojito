//! Compile-time control flow, the counterpart of `parseComptimeIfStmt`,
//! `parseComptimeFor`, `emitComptimeCases`, and `parseComptimeAssertStmtBody`
//! of upstream's `ParserStmts.cpp`: each op and its regions built from the
//! checked statement, whose compile-time values are the op's attributes.
//!
//! A `comptime if` and a `comptime match` are each an `hlcf.comptime.if`, whose
//! arms the elaborator takes one of, after ownership has decided all of them. A
//! `comptime for` is an `hlcf.comptime.for` over the iterator protocol the check
//! recorded, which the elaborator unrolls, and a `comptime assert` a
//! `kgen.param.assert`, judged per reached instance.

use pliron::context::Context;
use pliron::op::Op;

use mojito_checked::ast_type::TableParam;
use mojito_checked::checked::{
    CheckedMatchCase, CheckedStmt, CheckedStmtId, CheckedStmtOp, CheckedTables, ComptimeIteration,
};
use mojito_checked::closure_uses::LoopIndex;
use mojito_common::owner::OwnerId;
use mojito_dialect::hlcf::ops::{
    ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeForSequence, ComptimeIfOp,
    ComptimeYieldOp, UnreachableOp,
};
use mojito_dialect::kgen::comptime::ParamAssertOp;
use mojito_dialect::kgen::constant::{Constant, condition};
use mojito_dialect::kgen::param::{ParamDeclAttr, ParamKey};
use mojito_dialect::kgen::types::StringType;
use mojito_dialect::value::Const;

use crate::control_flow::LoopTarget;
use crate::emitter::{EmitError, Emitter};

/// What an arm of an `hlcf.comptime.if` runs, or `None` for one no instance
/// takes.
type ComptimeArm<'a> = Option<Vec<&'a [CheckedStmtId]>>;

impl Emitter<'_> {
    /// Compile-time statement `node`: a `comptime if`, `for`, `match`, or
    /// `assert`.
    pub fn comptime_statement(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
    ) -> Result<(), EmitError> {
        match &node.op {
            CheckedStmtOp::ComptimeIf {
                branches,
                values,
                orelse,
            } if branches.iter().all(|(cond, _)| cond.boolean().is_some()) => {
                // An arm a closed condition rules out is a bare `unreachable`,
                // as `markRegionDeadDueToConstantCond` leaves it, so the
                // ownership checks never see its body.
                let (taken, orelse_taken) = CheckedTables::comptime_arms_taken(ctx, values);
                let bodies = branches.iter().map(|(_, body)| body.as_slice());
                let arms: Vec<ComptimeArm<'_>> = bodies
                    .zip(taken)
                    .map(|(body, taken)| taken.then(|| vec![body]))
                    .collect();
                for (body, _) in (branches.iter().map(|(_, body)| body.as_slice()))
                    .zip(&arms)
                    .filter(|(_, arm)| arm.is_none())
                {
                    self.take_dead_suite(ctx, body)?;
                }
                if !orelse_taken {
                    self.take_dead_suite(ctx, orelse.as_deref().unwrap_or_default())?;
                }
                let orelse = orelse_taken.then(|| orelse.as_deref().into_iter().collect());
                self.comptime_if(ctx, values, (&arms, &orelse))
            }
            CheckedStmtOp::ComptimeFor {
                iter,
                body,
                iteration: Some(iteration),
                ..
            } => {
                let location = self.location_of(*iter);
                self.located(ctx, Some(location), |this, ctx| {
                    this.comptime_for(ctx, iteration, node.binding, body)
                })
            }
            CheckedStmtOp::ComptimeMatch { anchor, cases } => {
                self.comptime_match(ctx, *anchor, cases)
            }
            CheckedStmtOp::ComptimeAssert {
                value,
                denotes,
                fails,
                ..
            } => {
                self.comptime_assert(ctx, *value, *denotes)?;
                if *fails {
                    self.end_block::<UnreachableOp>(ctx);
                }
                Ok(())
            }
            other => self.refuse(&format!("stmt.{}", other.kind_name())),
        }
    }

    /// A compile-time test's value, as its op's `i1` attribute takes it
    /// ([`crate::binders::EnclosingBinders::comptime_test_value`]).
    pub fn comptime_test(
        &self,
        ctx: &Context,
        value: Option<TableParam>,
    ) -> Result<ParamKey, EmitError> {
        match value.and_then(|value| self.binders.comptime_test_value(ctx, value.key())) {
            Some(value) => Ok(value),
            None => self.refuse("comptime.unrecorded"),
        }
    }

    /// The `hlcf.comptime.if` testing `values`, at the statement's location:
    /// every condition first, as the op's attributes, then a region for each of
    /// `arms` and one for `orelse`. An arm that completes ends in
    /// `hlcf.comptime.yield`.
    fn comptime_if(
        &mut self,
        ctx: &mut Context,
        values: &[Option<TableParam>],
        (arms, orelse): (&[ComptimeArm<'_>], &ComptimeArm<'_>),
    ) -> Result<(), EmitError> {
        let location = self.statement.clone();
        self.located(ctx, location, |this, ctx| {
            let conds = values
                .iter()
                .map(|value| this.comptime_test(ctx, *value))
                .collect::<Result<Vec<_>, _>>()?;
            let op = ComptimeIfOp::new(ctx, Vec::new(), &conds).get_operation();
            for (index, arm) in arms.iter().chain([orelse]).enumerate() {
                this.in_region(ctx, (op, index), |this, ctx| {
                    let Some(suites) = arm else {
                        this.end_block::<UnreachableOp>(ctx);
                        return Ok(());
                    };
                    this.suites(ctx, suites)?;
                    this.end_block::<ComptimeYieldOp>(ctx);
                    Ok(())
                })?;
            }
            this.define(ctx, op, &[]);
            Ok(())
        })
    }

    /// `comptime match` over `cases`: the declaration anchoring its subject in
    /// the enclosing scope, then an `hlcf.comptime.if` with an arm per tested
    /// case and the concluding case its `else`
    /// ([`CheckedMatchCase::comptime_arms`]), each running its case's bindings,
    /// then its body. With no tested case the concluding one is built where the
    /// statement stands.
    fn comptime_match(
        &mut self,
        ctx: &mut Context,
        anchor: Option<CheckedStmtId>,
        cases: &[CheckedMatchCase],
    ) -> Result<(), EmitError> {
        if let Some(anchor) = anchor {
            self.statement(ctx, anchor)?;
        }
        let (tested, orelse) = CheckedMatchCase::comptime_arms(cases);
        for case in cases {
            let built = (tested.iter().copied().chain(orelse)).any(|arm| std::ptr::eq(arm, case));
            if !built {
                self.take_dead_suite(ctx, &case.body)?;
            }
        }
        let orelse = orelse.map_or_default(CheckedMatchCase::suites);
        if tested.is_empty() {
            return self.suites(ctx, &orelse);
        }
        let values: Vec<_> = tested.iter().map(|case| case.condition_value).collect();
        let arms: Vec<_> = tested.iter().map(|case| Some(case.suites())).collect();
        self.comptime_if(ctx, &values, (&arms, &Some(orelse)))
    }

    /// A `comptime for` of `binding` over the sequence the check recorded as
    /// `hlcf.comptime.for`, as `LowerSemanticCF` leaves it: its body one
    /// `hlcf.comptime.if` on `has_next`, whose arm is the suite and whose
    /// `else` leaves the loop, both under the loop's index, and an empty
    /// `else`. The suite is built once, with the trip count unknown, and a
    /// `break` or a `continue` in it is the loop's. The target is an alias of the
    /// element over the loop's iterator, with no slot.
    fn comptime_for(
        &mut self,
        ctx: &mut Context,
        iteration: &ComptimeIteration,
        binding: Option<OwnerId>,
        body: &[CheckedStmtId],
    ) -> Result<(), EmitError> {
        let [initial, has_next, get_next_iter, next_value] = [
            iteration.initial,
            iteration.has_next,
            iteration.next_iter,
            iteration.next_value,
        ]
        .map(TableParam::key);
        let sequence = ComptimeForSequence {
            param_decl: ParamDeclAttr::new(&iteration.binder, initial.ty(ctx)),
            initial,
            has_next,
            get_next_iter,
            next_value,
        };
        let test = condition(ctx, iteration.has_next.key());
        let op = ComptimeForOp::new(ctx, Vec::new(), Vec::new(), sequence).get_operation();
        let index = LoopIndex::of(ctx, iteration, binding);
        self.in_region(ctx, (op, 0), |this, ctx| {
            let test = ComptimeIfOp::new(ctx, Vec::new(), &[test]).get_operation();
            let outer = this.binders.clone();
            this.binders = outer.with_loops(ctx, std::slice::from_ref(&index));
            let inner = this.binders.clone();
            this.thunks.enter_loop((binding, iteration), &inner);
            let suite = this.in_region(ctx, (test, 0), |this, ctx| {
                this.within_loop(LoopTarget::ComptimeFor, |this| this.suite(ctx, body))?;
                this.end_block::<ComptimeForContinueOp>(ctx);
                Ok(())
            });
            this.binders = outer;
            this.thunks.leave_loop();
            suite?;
            this.terminated_region::<ComptimeForBreakOp>(ctx, (test, 1));
            this.define(ctx, test, &[]);
            this.end_block::<UnreachableOp>(ctx);
            Ok(())
        })?;
        self.terminated_region::<UnreachableOp>(ctx, (op, 1));
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// The `kgen.param.assert` of condition `value`, at the statement's
    /// location, failing with the message `message` denotes.
    fn comptime_assert(
        &mut self,
        ctx: &mut Context,
        value: Option<TableParam>,
        message: Option<TableParam>,
    ) -> Result<(), EmitError> {
        let location = self.statement.clone();
        self.located(ctx, location, |this, ctx| {
            let cond = this.comptime_test(ctx, value)?;
            let message = message.map(|message| assertion_message(ctx, message));
            let op = ParamAssertOp::new(ctx, cond, message, false).get_operation();
            this.define(ctx, op, &[]);
            Ok(())
        })
    }

    /// The ops of each of `suites` into the block being built, in order.
    fn suites(&mut self, ctx: &mut Context, suites: &[&[CheckedStmtId]]) -> Result<(), EmitError> {
        suites.iter().try_for_each(|suite| self.suite(ctx, suite))
    }
}

/// A compile-time assertion's message, a string when the check closed it.
fn assertion_message(ctx: &Context, message: TableParam) -> Constant {
    let ty = StringType::get(ctx).into();
    match message.key().as_string(ctx) {
        Some(text) => Constant::of(ctx, &Const::Str(text.to_string()), ty),
        _ => Constant::of(ctx, &Const::Param(message.key()), ty),
    }
}
