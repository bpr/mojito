//! Statements and structured control flow, the counterpart of upstream's
//! `ParserStmts.cpp`: each HIR instruction its op, each region its block,
//! and each terminator its op.
//!
//! An instruction's ops take the location of the expression it tests or
//! evaluates, else its statement's, as the MIR lowering locates them. A
//! region op's regions are built in the lowering's order (an `if`'s arm,
//! each `elif`'s test and arm, then its `else`), which numbers their
//! values, and placed by the op's region order.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedExpr, CheckedOp, CheckedStmt, CheckedStmtId, CheckedStmtOp, ComptimeIteration,
    ComptimeSequence,
};
use mojito_checked::closure_uses::LoopIndex;
use mojito_common::token::SourceSpan;
use mojito_dialect::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeForSequence,
    ComptimeIfOp, ComptimeYieldOp, ContinueOp, IfElifCondYieldOp, IfOp, LoopOp, MatchCompleteOp,
    MatchNextOp, MatchOp, ReturnOp, UnreachableOp, YieldOp, loop_label_name, new_op, set_label,
};
use mojito_dialect::kgen::comptime::{ParamAssertOp, import_assertion};
use mojito_dialect::kgen::constant::import_const;
use mojito_dialect::kgen::param::{ParamDeclAttr, import_param};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::ops::TryYieldOp;
use mojito_dialect::lit::ownership::OwnershipUseOp;
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefStoreOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::slot::{PayloadUseMode, VarDeclareOp, VarStoreAttr, VarUseAttr};
use mojito_dialect::types::import_type;
use mojito_hir::hir::{HirExpr, HirInstr, HirRegion, Terminator, VarId};
use mojito_ir::{Const, LoopLabel, UseMode};
use mojito_types::origin::OwnerId;
use mojito_types::param_expr::ParamExpr;
use mojito_types::types::Ty;

use crate::emitter::{EmitError, Emitter};

impl Emitter<'_> {
    /// The ops of `region`'s block into the block being built: each
    /// instruction, then its terminator, a region without one ending in
    /// `lit.try.yield`, as the lowering ends it.
    pub fn region(&mut self, ctx: &mut Context, region: &HirRegion) -> Result<(), EmitError> {
        let block = &self.cfg.g[region.block];
        for (instruction, statement) in block.instrs.iter().zip(&block.statements) {
            self.instruction(ctx, instruction, *statement)?;
        }
        let terminator = match &block.term {
            Some(terminator) => self.terminator(ctx, terminator)?,
            None => self.try_yield(ctx)?,
        };
        self.terminate(ctx, terminator);
        Ok(())
    }

    /// The exit returning `value`, as the lowering's
    /// `initialize_receiver_returns` and `materialize_named_result_return`
    /// rewrite a frame's exits: an initializer's `return value` stores
    /// the value into its `out self` and returns nothing else, and an exit
    /// returning nothing else returns the named result's value, forwarded
    /// out of its slot. Neither op has a location.
    fn exit(
        &mut self,
        ctx: &mut Context,
        value: Option<Value>,
    ) -> Result<Ptr<Operation>, EmitError> {
        let mut value = value;
        if let (Some(stored), Some(receiver)) = (value, self.receiver_result) {
            let slot = self.slot(receiver)?;
            let access = Access::Store(VarStoreAttr {
                binding_ty: OptionalType::Absent,
                in_place: false,
            });
            let op = RefStoreOp::new(ctx, stored, slot, Some(access)).get_operation();
            self.define_unlocated(ctx, op);
            value = None;
        }
        if value.is_none()
            && let Some((result, ty)) = self.returned_result.clone()
        {
            value = Some(self.forward(ctx, result, &ty)?);
        }
        Ok(ReturnOp::new(ctx, value).get_operation())
    }

    /// A block's `lit.try.yield`, or, in a frame returning its named
    /// result, an exit, as the lowering's
    /// `materialize_named_result_return` makes one of it.
    fn try_yield(&mut self, ctx: &mut Context) -> Result<Ptr<Operation>, EmitError> {
        if self.returned_result.is_some() {
            return self.exit(ctx, None);
        }
        Ok(terminator_op::<TryYieldOp>(ctx))
    }

    /// The value of slot `var`, typed `ty`, forwarded out of it: a
    /// `lit.load.consume` running no move initializer, its value numbered
    /// after the body's.
    fn forward(&mut self, ctx: &mut Context, var: VarId, ty: &Ty) -> Result<Value, EmitError> {
        let slot = self.slot(var)?;
        let ty = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Forward),
            constructor: optional_name(None),
        });
        let op = LoadConsumeOp::new(ctx, slot, access, ty).get_operation();
        self.define_unlocated(ctx, op);
        Ok(op.deref(ctx).get_result(0))
    }

    /// The ops of `instruction`, of checked statement `statement`, at its
    /// location.
    fn instruction(
        &mut self,
        ctx: &mut Context,
        instruction: &HirInstr,
        statement: Option<CheckedStmtId>,
    ) -> Result<(), EmitError> {
        let location = self.instruction_location(instruction).or_else(|| {
            statement
                .and_then(|statement| self.tables.statement(statement))
                .map(CheckedStmt::location)
        });
        self.at(location, |this| this.dispatch(ctx, instruction))
    }

    /// The location of the expression `instruction` evaluates or tests,
    /// which its ops take before its statement's.
    fn instruction_location(&self, instruction: &HirInstr) -> Option<SourceSpan> {
        let (HirInstr::Bind { expr, .. }
        | HirInstr::BorrowIter { expr, .. }
        | HirInstr::Eval(expr)
        | HirInstr::If { cond: expr, .. }
        | HirInstr::ComptimeFor { iter: expr, .. }) = instruction
        else {
            return None;
        };
        self.tables
            .expression(self.tables.held(expr.node))
            .map(CheckedExpr::location)
    }

    fn dispatch(&mut self, ctx: &mut Context, instruction: &HirInstr) -> Result<(), EmitError> {
        match instruction {
            HirInstr::Declare { dest, binding, .. } => {
                if let Some(binding) = binding {
                    self.declared.insert(*binding, *dest);
                }
                let slot = self.slot(*dest)?;
                let op = VarDeclareOp::new(ctx, slot).get_operation();
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::KeepAlive(var) => self.keep_alive(ctx, *var),
            HirInstr::Stmt(statement) => {
                let Some(node) = self.tables.statement(statement.node) else {
                    return self.refuse("stmt.unchecked");
                };
                match &node.op {
                    CheckedStmtOp::Pass
                    | CheckedStmtOp::Import { .. }
                    | CheckedStmtOp::FromImport { .. } => Ok(()),
                    other => self.refuse(&format!("stmt.{}", other.kind_name())),
                }
            }
            HirInstr::If {
                cond,
                then,
                elifs,
                orelse,
            } => {
                let cond = self.condition(ctx, cond)?;
                let op = IfOp::new(ctx, cond, Vec::new(), elifs.len()).get_operation();
                self.in_region(ctx, (op, 0), |this, ctx| this.region(ctx, then))?;
                for (index, elif) in elifs.iter().enumerate() {
                    self.in_region(ctx, (op, 2 + 2 * index), |this, ctx| {
                        this.region(ctx, &elif.cond)
                    })?;
                    self.in_region(ctx, (op, 3 + 2 * index), |this, ctx| {
                        this.region(ctx, &elif.then)
                    })?;
                }
                self.in_region(ctx, (op, 1), |this, ctx| this.region(ctx, orelse))?;
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::ComptimeIf {
                values,
                arms,
                orelse,
            } => {
                let conds = values
                    .iter()
                    .map(|value| {
                        let value = self.comptime_test(value.as_ref())?;
                        import_const(ctx, &value).map_err(|error| self.failed(&error))
                    })
                    .collect::<Result<_, _>>()?;
                let op = ComptimeIfOp::new(ctx, Vec::new(), conds).get_operation();
                for (index, arm) in arms.iter().enumerate() {
                    self.in_region(ctx, (op, index), |this, ctx| this.region(ctx, arm))?;
                }
                self.in_region(ctx, (op, arms.len()), |this, ctx| this.region(ctx, orelse))?;
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::ComptimeAssert { value, message } => {
                let value = self.comptime_test(value.as_ref())?;
                let message = message.as_ref().map(assertion_message);
                let (cond, message) = import_assertion(ctx, &value, message.as_ref())
                    .map_err(|error| self.failed(&error))?;
                let op = ParamAssertOp::new(ctx, cond, message, false).get_operation();
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::Loop { label, body } => {
                let label = loop_label_name(LoopLabel(*label));
                let op = LoopOp::new(ctx, Vec::new(), Vec::new(), Some(label)).get_operation();
                self.in_region(ctx, (op, 0), |this, ctx| this.region(ctx, body))?;
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::Match { cases, orelse } => {
                let op = MatchOp::new(ctx, Vec::new(), cases.len()).get_operation();
                for (index, case) in cases.iter().enumerate() {
                    self.in_region(ctx, (op, 1 + index), |this, ctx| this.region(ctx, case))?;
                }
                self.in_region(ctx, (op, 0), |this, ctx| this.region(ctx, orelse))?;
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::ComptimeFor {
                iteration: Some(iteration),
                binding,
                body,
                orelse,
                ..
            } => self.comptime_for(ctx, iteration, *binding, (body, orelse)),
            HirInstr::ComptimeFor {
                iteration: None, ..
            } => self.refuse("hir.comptime_for_unsequenced"),
            HirInstr::Eval(expression) if self.keeps_alive(expression) => {
                self.refuse("hir.keep_alive_call")
            }
            HirInstr::Eval(_) => self.refuse("hir.eval"),
            HirInstr::Bind { .. } => self.refuse("hir.bind"),
            HirInstr::BorrowIter { .. } => self.refuse("hir.borrow_iter"),
            HirInstr::Try { .. } => self.refuse("hir.try"),
            HirInstr::GetIter { .. } => self.refuse("hir.get_iter"),
            HirInstr::CallNext { .. } => self.refuse("hir.call_next"),
            HirInstr::BindIteration { .. } => self.refuse("hir.bind_iteration"),
        }
    }

    /// The op standing for `terminator`, its operands' ops emitted first.
    fn terminator(
        &mut self,
        ctx: &mut Context,
        terminator: &Terminator,
    ) -> Result<Ptr<Operation>, EmitError> {
        Ok(match terminator {
            Terminator::Return(value) => {
                let value = value
                    .as_ref()
                    .map(|value| self.value(ctx, value))
                    .transpose()?;
                self.exit(ctx, value)?
            }
            // The value is read before the loops' iterators are kept live
            // into the return, so a move of the current element out of
            // one still sees it.
            Terminator::ReturnWithCleanup { value, cleanup } => {
                let value = value
                    .as_ref()
                    .map(|value| self.value(ctx, value))
                    .transpose()?;
                for var in cleanup {
                    self.keep_alive(ctx, *var)?;
                }
                self.exit(ctx, value)?
            }
            Terminator::ElifCond(cond) => {
                let cond = self.condition(ctx, cond)?;
                new_op::<IfElifCondYieldOp>(ctx, Vec::new(), vec![cond], 0).get_operation()
            }
            Terminator::Break(label) | Terminator::Continue(label) => {
                let op = if matches!(terminator, Terminator::Break(_)) {
                    terminator_op::<BreakOp>(ctx)
                } else {
                    terminator_op::<ContinueOp>(ctx)
                };
                set_label(ctx, op, Some(loop_label_name(LoopLabel(*label))));
                op
            }
            Terminator::TryYield => self.try_yield(ctx)?,
            Terminator::Yield => terminator_op::<YieldOp>(ctx),
            Terminator::ComptimeYield => terminator_op::<ComptimeYieldOp>(ctx),
            Terminator::ComptimeBreak => terminator_op::<ComptimeForBreakOp>(ctx),
            Terminator::ComptimeContinue => terminator_op::<ComptimeForContinueOp>(ctx),
            Terminator::MatchNext => terminator_op::<MatchNextOp>(ctx),
            Terminator::MatchComplete => terminator_op::<MatchCompleteOp>(ctx),
            Terminator::Unreachable => terminator_op::<UnreachableOp>(ctx),
            Terminator::Raise(..) => return self.refuse("term.raise"),
        })
    }

    /// A `comptime for` over the sequence the check recorded as
    /// `hlcf.comptime.for`, as `LowerSemanticCF` leaves it: its body one
    /// `hlcf.comptime.if` on `has_next`, whose arm is the suite and whose
    /// `else` the stop region, both under the loop's index, and an empty
    /// `else`. The test takes the loop's location.
    fn comptime_for(
        &mut self,
        ctx: &mut Context,
        iteration: &ComptimeIteration,
        binding: Option<OwnerId>,
        (body, orelse): (&HirRegion, &HirRegion),
    ) -> Result<(), EmitError> {
        let source = ComptimeSequence {
            initial: iteration.initial.clone(),
            has_next: iteration.has_next.clone(),
            next_iter: iteration.next_iter.clone(),
            next_value: iteration.next_value.clone(),
        };
        let sequence = (|| {
            Ok(ComptimeForSequence {
                initial: import_param(ctx, &source.initial)?,
                has_next: import_param(ctx, &source.has_next)?,
                get_next_iter: import_param(ctx, &source.next_iter)?,
                param_decl: ParamDeclAttr::new(ctx, &iteration.binder, &source.binder_meta())?,
                next_value: import_param(ctx, &source.next_value)?,
            })
        })()
        .map_err(|error| self.failed(&error))?;
        let test = import_const(ctx, &Const::Param(source.has_next))
            .map_err(|error| self.failed(&error))?;
        let op = ComptimeForOp::new(ctx, Vec::new(), Vec::new(), sequence).get_operation();
        let index = LoopIndex::of(iteration, binding);
        self.in_region(ctx, (op, 0), |this, ctx| {
            let test = ComptimeIfOp::new(ctx, Vec::new(), vec![test]).get_operation();
            let outer = this.binders.clone();
            this.binders = outer.with_loops(std::slice::from_ref(&index));
            let arms = this
                .in_region(ctx, (test, 0), |this, ctx| this.region(ctx, body))
                .and_then(|()| {
                    this.in_region(ctx, (test, 1), |this, ctx| this.region(ctx, orelse))
                });
            this.binders = outer;
            arms?;
            this.define(ctx, test, &[]);
            let unreachable = terminator_op::<UnreachableOp>(ctx);
            this.terminate(ctx, unreachable);
            Ok(())
        })?;
        self.in_region(ctx, (op, 1), |this, ctx| {
            let unreachable = terminator_op::<UnreachableOp>(ctx);
            this.terminate(ctx, unreachable);
        });
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// A compile-time test's value, as its op's `i1` attribute takes it
    /// ([`mojito_ir::binders::EnclosingBinders::comptime_test_value`]).
    fn comptime_test(&self, value: Option<&ParamExpr>) -> Result<Const, EmitError> {
        match value.and_then(|value| self.binders.comptime_test_value(value)) {
            Some(value) => Ok(value),
            None => self.refuse("comptime.unrecorded"),
        }
    }

    /// `lit.ownership.use` of slot `var`, keeping it live here.
    fn keep_alive(&self, ctx: &mut Context, var: VarId) -> Result<(), EmitError> {
        let slot = self.slot(var)?;
        let op = OwnershipUseOp::new(ctx, slot).get_operation();
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// Whether `expression` is the `_mojito_keep_alive(name)` call the
    /// check's `with` desugar anchors a manager's liveness with.
    fn keeps_alive(&self, expression: &HirExpr) -> bool {
        let Some(node) = self.tables.expression(self.tables.held(expression.node)) else {
            return false;
        };
        let CheckedOp::Call { name, args, .. } = &node.op else {
            return false;
        };
        name == "_mojito_keep_alive"
            && matches!(args.as_slice(), [argument] if matches!(
                self.tables.expression(*argument).map(|argument| &argument.op),
                Some(CheckedOp::Identifier(..))
            ))
    }
}

/// A terminator of `T` with no operands.
fn terminator_op<T: Op>(ctx: &mut Context) -> Ptr<Operation> {
    new_op::<T>(ctx, Vec::new(), Vec::new(), 0).get_operation()
}

/// A compile-time assertion's message, a string when the check closed it.
fn assertion_message(message: &ParamExpr) -> Const {
    match message.as_constant() {
        Some(mojito_types::ct::CtValue::Str(text)) => Const::Str(text.clone()),
        _ => Const::Param(message.clone()),
    }
}
