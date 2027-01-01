//! Compile-time control flow, the counterpart of `parseComptimeIfStmt`,
//! `parseComptimeFor`, `emitComptimeCases`, and `parseComptimeAssertStmtBody`
//! of upstream's `ParserStmts.cpp`: each op and its regions built from the
//! checked statement, whose compile-time values are the op's attributes.
//!
//! A `comptime if` and a `comptime match` are each an `hlcf.comptime.if`, whose
//! arms the elaborator takes one of, after ownership has decided all of them. A
//! `comptime for` is an `hlcf.comptime.for` over the iterator protocol the check
//! recorded, which the elaborator unrolls, and a `comptime assert` a
//! `kgen.param.assert`, judged per reached instance. An arm and a loop's body are
//! suites, entered and left by the steps of [`crate::suites`].

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_checked::ast_type::TableParam;
use mojito_checked::checked::{CheckedMatchCase, CheckedStmt, CheckedStmtOp, CheckedTables};
use mojito_checked::closure_uses::LoopIndex;
use mojito_checked::steps::Suite;
use mojito_dialect::hlcf::ops::{
    ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeForSequence, ComptimeIfOp,
    ComptimeYieldOp, UnreachableOp,
};
use mojito_dialect::kgen::comptime::ParamAssertOp;
use mojito_dialect::kgen::constant::{Constant, condition};
use mojito_dialect::kgen::param::{ParamDeclAttr, ParamKey};
use mojito_dialect::kgen::types::StringType;
use mojito_dialect::value::Const;

use crate::binders::EnclosingBinders;
use crate::control_flow::LoopTarget;
use crate::emitter::{EmitError, Emitter, LeftBlock};
use crate::stmts::Located;

/// An open `hlcf.comptime.if`.
pub struct ComptimeArms {
    op: Ptr<Operation>,
    located: Located,
    /// Whether some instance takes each arm, the `else` last.
    taken: Vec<bool>,
    /// The block the arm being built was entered from.
    left: Option<LeftBlock>,
    /// Whether the `else` is built.
    orelse: bool,
}

/// An open `comptime match`.
pub struct ComptimeCases {
    /// The cases tested, by index, whose order is their arms'.
    tested: Vec<usize>,
    /// The case that always matches, whose arm is the `else`.
    concluding: Option<usize>,
    /// The op, when a case is tested.
    pub chain: Option<ComptimeArms>,
}

/// An open `comptime for`.
pub struct ComptimeLoop {
    op: Ptr<Operation>,
    /// The `hlcf.comptime.if` its body is.
    test: Ptr<Operation>,
    located: Located,
    /// The binders in scope outside it.
    pub binders: EnclosingBinders,
    /// The blocks its body, and the arm of that one's test, were entered from.
    body: LeftBlock,
    arm: LeftBlock,
}

impl Emitter<'_> {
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

    /// Open `comptime if` statement `node`.
    pub fn open_comptime_if(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
    ) -> Result<ComptimeArms, EmitError> {
        match &node.op {
            CheckedStmtOp::ComptimeIf {
                branches, values, ..
            } if branches.iter().all(|(cond, _)| cond.boolean().is_some()) => {
                let (mut taken, orelse) = CheckedTables::comptime_arms_taken(ctx, values);
                taken.push(orelse);
                self.open_comptime_arms(ctx, values, taken)
            }
            other => self.refuse(&format!("stmt.{}", other.kind_name())),
        }
    }

    /// Enter the arm `suite` is, past the one being built. One no instance takes
    /// is a bare `unreachable`, as `markRegionDeadDueToConstantCond` leaves it,
    /// so the ownership checks never see its body.
    pub fn enter_comptime_arm(&mut self, ctx: &mut Context, open: &mut ComptimeArms, suite: Suite) {
        self.end_comptime_arm(ctx, open);
        let orelse = open.taken.len() - 1;
        let index = match suite {
            Suite::Arm(index) => index,
            _ => orelse,
        };
        open.orelse = index == orelse;
        open.left = Some(self.enter_region(ctx, (open.op, index)));
        if !open.taken[index] {
            self.end_block::<UnreachableOp>(ctx);
            self.reach.lowered = false;
        }
    }

    /// Close `open`, whose `else` passes on when it has none.
    pub fn close_comptime_arms(
        &mut self,
        ctx: &mut Context,
        mut open: ComptimeArms,
    ) -> Result<(), EmitError> {
        if !open.orelse {
            self.enter_comptime_arm(ctx, &mut open, Suite::Else);
        }
        self.end_comptime_arm(ctx, &mut open);
        self.close_located(ctx, open.located)
    }

    /// Open `comptime match` statement `node`: the declaration anchoring its
    /// subject in the enclosing scope, then an `hlcf.comptime.if` with an arm
    /// per tested case and the concluding case its `else`
    /// ([`CheckedMatchCase::comptime_arms`]). With no tested case the
    /// concluding one is built where the statement stands.
    pub fn open_comptime_cases(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
    ) -> Result<ComptimeCases, EmitError> {
        let CheckedStmtOp::ComptimeMatch { anchor, cases } = &node.op else {
            return self.refuse(&format!("stmt.{}", node.op.kind_name()));
        };
        if let Some(anchor) = anchor {
            self.statement(ctx, *anchor)?;
        }
        let (tested, concluding) = CheckedMatchCase::comptime_arms(cases);
        let values: Vec<_> = (tested.iter())
            .map(|case| cases[*case].condition_value)
            .collect();
        let chain = if tested.is_empty() {
            None
        } else {
            Some(self.open_comptime_arms(ctx, &values, vec![true; tested.len() + 1])?)
        };
        Ok(ComptimeCases {
            tested,
            concluding,
            chain,
        })
    }

    /// Enter the body of case `suite` of `comptime match` statement `node`, past
    /// the case's bindings. A case earlier ones cover is no arm.
    pub fn enter_comptime_case(
        &mut self,
        ctx: &mut Context,
        open: &mut ComptimeCases,
        node: &CheckedStmt,
        suite: Suite,
    ) -> Result<(), EmitError> {
        let (CheckedStmtOp::ComptimeMatch { cases, .. }, Suite::Case(index)) = (&node.op, suite)
        else {
            return self.refuse("stmt.ComptimeMatch");
        };
        let arm = open.tested.iter().position(|case| *case == index);
        if arm.is_none() && open.concluding != Some(index) {
            self.reach.lowered = false;
            return Ok(());
        }
        if let Some(chain) = &mut open.chain {
            self.enter_comptime_arm(ctx, chain, arm.map_or(Suite::Else, Suite::Arm));
        }
        for binding in cases[index].statements().into_iter().flatten() {
            self.statement(ctx, *binding)?;
        }
        Ok(())
    }

    /// Enter the body of `comptime for` statement `node`: an
    /// `hlcf.comptime.for` over the sequence the check recorded, as
    /// `LowerSemanticCF` leaves it: its body one
    /// `hlcf.comptime.if` on `has_next`, whose arm is the suite and whose
    /// `else` leaves the loop, both under the loop's index, and an empty
    /// `else`. The suite is built once, with the trip count unknown, and a
    /// `break` or a `continue` in it is the loop's. The target is an alias of the
    /// element over the loop's iterator, with no slot.
    pub fn enter_comptime_for(
        &mut self,
        ctx: &mut Context,
        open: &mut Option<ComptimeLoop>,
        node: &CheckedStmt,
    ) -> Result<(), EmitError> {
        let CheckedStmtOp::ComptimeFor {
            iter,
            iteration: Some(iteration),
            ..
        } = &node.op
        else {
            return self.refuse(&format!("stmt.{}", node.op.kind_name()));
        };
        let location = self.location_of(*iter);
        let located = self.open_located(Some(location));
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
        let op = ComptimeForOp::new(ctx, Vec::new(), Vec::new(), sequence).get_operation();
        self.define(ctx, op, &[]);
        let body = self.enter_region(ctx, (op, 0));
        let test = condition(ctx, has_next);
        let test = ComptimeIfOp::new(ctx, Vec::new(), &[test]).get_operation();
        self.define(ctx, test, &[]);
        let index = LoopIndex::of(ctx, iteration, node.binding);
        let inner = (self.binders).with_loops(ctx, std::slice::from_ref(&index));
        self.thunks.enter_loop((node.binding, iteration), &inner);
        let binders = std::mem::replace(&mut self.binders, inner);
        let arm = self.enter_region(ctx, (test, 0));
        self.loops.push(LoopTarget::ComptimeFor);
        *open = Some(ComptimeLoop {
            op,
            test,
            located,
            binders,
            body,
            arm,
        });
        Ok(())
    }

    pub fn close_comptime_for(
        &mut self,
        ctx: &mut Context,
        open: Option<ComptimeLoop>,
    ) -> Result<(), EmitError> {
        let Some(open) = open else {
            return self.refuse("stmt.ComptimeFor");
        };
        self.loops.pop();
        self.end_block::<ComptimeForContinueOp>(ctx);
        self.leave_block(open.arm);
        self.leave_comptime_loop(open.binders);
        self.terminated_region::<ComptimeForBreakOp>(ctx, (open.test, 1));
        self.end_block::<UnreachableOp>(ctx);
        self.leave_block(open.body);
        self.terminated_region::<UnreachableOp>(ctx, (open.op, 1));
        self.close_located(ctx, open.located)
    }

    /// Take the index of the innermost open `comptime for` out of scope, where
    /// `binders` are in scope.
    pub fn leave_comptime_loop(&mut self, binders: EnclosingBinders) {
        self.binders = binders;
        self.thunks.leave_loop();
    }

    /// The `kgen.param.assert` of condition `value`, at the statement's
    /// location, failing with the message `message` denotes.
    pub fn comptime_assert(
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

    /// Open the `hlcf.comptime.if` testing `values`, at the statement's location:
    /// every condition first, as the op's attributes, which its regions follow,
    /// one for each and one for the `else`. `taken` tells whether some instance
    /// takes each.
    fn open_comptime_arms(
        &mut self,
        ctx: &mut Context,
        values: &[Option<TableParam>],
        taken: Vec<bool>,
    ) -> Result<ComptimeArms, EmitError> {
        let location = self.statement.clone();
        let located = self.open_located(location);
        let conds = values
            .iter()
            .map(|value| self.comptime_test(ctx, *value))
            .collect::<Result<Vec<_>, _>>()?;
        let op = ComptimeIfOp::new(ctx, Vec::new(), &conds).get_operation();
        self.define(ctx, op, &[]);
        Ok(ComptimeArms {
            op,
            located,
            taken,
            left: None,
            orelse: false,
        })
    }

    /// End the arm of `open` being built. One that completes ends in
    /// `hlcf.comptime.yield`.
    fn end_comptime_arm(&mut self, ctx: &mut Context, open: &mut ComptimeArms) {
        if let Some(left) = open.left.take() {
            self.end_block::<ComptimeYieldOp>(ctx);
            self.leave_block(left);
        }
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
