//! Operators and conditional expressions, the counterpart of upstream's
//! `emitBinOp`, `emitUnOp`, `emitAndOr`, `emitScalarBool`, and
//! `emitTernary` (`ParserExprs.cpp`).
//!
//! A built-in operator, one no dunder answers, is its `pop` op (or the
//! `index` op over `index` operands, or the `mojito.operator_call` gap a
//! bound's requirement answers), its operands evaluated left to right and
//! a place operand read at the operator's setup, after the others. `a and
//! b` and `a or b` of a `Bool` result are an `hlcf.if` on `a`'s truth, one
//! arm yielding it and the other evaluating and yielding `b`. A scalar's
//! truthiness test is its `mojito.scalar_truth`. A conditional expression
//! is an `hlcf.if` on its condition, or an `hlcf.comptime.if` on the
//! parameter value the check recorded for it: a register-passable result
//! is the op's value, and any other is moved by each arm into a result
//! slot, then forwarded out of it. An operator a struct's dunder answers,
//! a chained comparison, and a `__bool__` test are calls, and refused.

use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_checked::checked::{CheckedExpr, CheckedOp, ImplicitOp, ResultConvention};
use mojito_dialect::hlcf::ops::{ComptimeIfOp, ComptimeYieldOp, IfOp, YieldOp, new_op};
use mojito_dialect::import::{binary_op, unary_op};
use mojito_dialect::kgen::constant::import_const;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefStoreOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::scalar::{NotOp, ScalarTruthOp};
use mojito_dialect::mojito::slot::{PayloadUseMode, VarStoreAttr, VarUseAttr};
use mojito_dialect::types::import_type;
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::UseMode;
use mojito_ir::lifecycle_rules::use_constructor_member;
use mojito_types::ct::ScalarConversion;
use mojito_types::param_expr::ParamExpr;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};

use crate::calls::CallSetup;
use crate::emitter::{EmitError, Emitter};

impl Emitter<'_> {
    /// Prefix operator `op`, node `node`, over `operand`, as the
    /// lowering's `prefix_op` builds it: `not` of a truthiness test, the
    /// test then `pop.not`; `+` over a literal, the literal; otherwise the
    /// operand, then the operator's op, typed as the node. A dunder's call
    /// is refused.
    pub fn prefix(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        op: PrefixOp,
        operand: &HirExpr,
    ) -> Result<Value, EmitError> {
        if op != PrefixOp::Not && contracted(node) {
            return self.refuse("operator.dunder");
        }
        if node.effects.raises.is_some() {
            return self.refuse("operator.raises");
        }
        if op == PrefixOp::Not && self.truthiness_operand(operand).is_some() {
            let truth = self.value(ctx, operand)?;
            return self.unary(ctx, node, (op, truth), &Ty::bool());
        }
        let value = self.operator_operand(ctx, operand)?;
        if op == PrefixOp::Pos {
            return Ok(value);
        }
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        self.unary(ctx, node, (op, value), &ty)
    }

    /// Infix operator `op`, node `node`, over `(left, right)`, as the
    /// lowering's `infix_op` and `emit_comparison` build a built-in one:
    /// both operands, a place operand read at the operator's setup after
    /// the others; a pointer's offset materialized at `Int`; then the
    /// operator's op, typed as the node. `and` and `or` short-circuit
    /// ([`Self::short_circuit`]). A dunder's call, a membership test, and
    /// a raising operator are refused.
    pub fn infix(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        op: InfixOp,
        (left, right): (&HirExpr, &HirExpr),
    ) -> Result<Value, EmitError> {
        if matches!(op, InfixOp::And | InfixOp::Or) {
            return self.short_circuit(ctx, node, op, (left, right));
        }
        if matches!(op, InfixOp::In | InfixOp::NotIn) {
            return self.refuse("operator.contains");
        }
        if contracted(node) {
            return self.refuse("operator.dunder");
        }
        if node.effects.raises.is_some() {
            return self.refuse("operator.raises");
        }
        let mut setup = CallSetup::default();
        let lhs = self.setup_operand(ctx, left, &mut setup)?;
        let mut rhs = self.setup_operand(ctx, right, &mut setup)?;
        setup.close(self, ctx);
        if self.value_tys.get(&lhs).is_some_and(Ty::is_pointer) {
            let location = self
                .tables
                .expression(self.tables.held(right.node))
                .map_or_else(|| node.location(), CheckedExpr::location);
            rhs = self.materialize_at(ctx, rhs, &Ty::int(), &location)?;
        }
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        let result = self.fresh(&node.location(), None);
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let over_index = self
            .value_tys
            .get(&lhs)
            .is_some_and(|ty| matches!(ty.kind(), TyKind::Index));
        let resolved = node
            .op
            .callee()
            .and_then(|callee| callee.function())
            .map(SymbolRef::new);
        let built = binary_op(
            ctx,
            (op, self.name),
            (lhs, rhs),
            handle,
            (resolved.as_ref(), None),
            (over_index, None),
        )
        .map_err(|error| self.failed(&error))?;
        self.define(ctx, built, &[result]);
        let value = built.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The truth of `operand`, a scalar's truthiness test, as the
    /// lowering's `truthiness_test` builds it: the operand read by value,
    /// then its `mojito.scalar_truth`, typed `Bool` at the operand. A
    /// non-scalar operand, which records a `__bool__` call, is refused.
    pub fn truth(&mut self, ctx: &mut Context, operand: &HirExpr) -> Result<Value, EmitError> {
        let Some(tested) = self.tables.expression(self.tables.held(operand.node)) else {
            return self.refuse("expr.unchecked");
        };
        if tested
            .ty
            .as_ref()
            .is_some_and(|ty| !ScalarConversion::Bool.casts_from(ty))
        {
            return self.refuse("truthy.non_scalar");
        }
        let location = tested.location();
        let value = self.read_value(ctx, operand)?;
        let result = self.fresh(&location, None);
        let handle = import_type(ctx, &Ty::bool()).map_err(|error| self.failed(&error))?;
        let op = ScalarTruthOp::new(ctx, value, handle).get_operation();
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, Ty::bool());
        Ok(value)
    }

    /// The conditional expression `then if cond else orelse`, node `node`,
    /// as the lowering's `ternary` builds it: tested by the run-time
    /// condition, or by the parameter value `comptime` the check recorded;
    /// a register-passable result yielded by the arms as the op's value,
    /// numbered after them; any other moved by each arm into a result
    /// slot ([`Self::conditional_into_slot`]), then forwarded out of it.
    pub fn conditional(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (cond, comptime): (&HirExpr, Option<&ParamExpr>),
        (then, orelse): (&HirExpr, &HirExpr),
    ) -> Result<Value, EmitError> {
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        let test = self.arm_test(ctx, cond, comptime)?;
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        if node.op.result() == Some(ResultConvention::Direct) {
            let op = test.op(ctx, vec![handle]);
            for (index, arm) in [then, orelse].into_iter().enumerate() {
                self.in_region(ctx, (op, index), |this, ctx| {
                    let value = this.value(ctx, arm)?;
                    this.flush_anchors(ctx)?;
                    test.yield_values(this, ctx, vec![value]);
                    Ok::<_, EmitError>(())
                })?;
            }
            let result = self.fresh(&node.location(), None);
            self.define(ctx, op, &[result]);
            let value = op.deref(ctx).get_result(0);
            self.value_tys.insert(value, ty);
            return Ok(value);
        }
        let slot = self.slot_arms(ctx, (test, &ty), (then, orelse))?;
        let result = self.fresh(&node.location(), None);
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Forward),
            constructor: optional_name(None),
        });
        let reference = self.slot(slot)?;
        let op = LoadConsumeOp::new(ctx, reference, access, handle).get_operation();
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The result slot of conditional expression `then if cond else
    /// orelse`, node `node`, whose result is not register-passable, as the
    /// lowering's `conditional_into_slot` builds it and upstream moves an
    /// arm into its destination buffer: tested as [`Self::conditional`]
    /// tests it, each arm moving its value into a fresh result slot, which
    /// a consumer projecting the result reads in place.
    pub fn conditional_into_slot(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (cond, comptime): (&HirExpr, Option<&ParamExpr>),
        (then, orelse): (&HirExpr, &HirExpr),
    ) -> Result<VarId, EmitError> {
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        let test = self.arm_test(ctx, cond, comptime)?;
        self.slot_arms(ctx, (test, &ty), (then, orelse))
    }

    /// `a and b` or `a or b`, node `node`, of a `Bool` result, as the
    /// lowering's `short_circuit` builds it and upstream's `emitAndOr`:
    /// `a`'s truth, then an `hlcf.if` on it, one arm yielding it and the
    /// other evaluating and yielding `b`'s (`and` evaluates `b` when `a`
    /// holds), its result numbered after both. A result of another type,
    /// `a`'s own value, is refused.
    fn short_circuit(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        op: InfixOp,
        (left, right): (&HirExpr, &HirExpr),
    ) -> Result<Value, EmitError> {
        if !node.ty.as_ref().is_some_and(|ty| ty.kind().is_bool()) {
            return self.refuse("andor.value_result");
        }
        let cond = self.value(ctx, left)?;
        let handle = import_type(ctx, &Ty::bool()).map_err(|error| self.failed(&error))?;
        let built = IfOp::new(ctx, cond, vec![handle], 0).get_operation();
        let (yields_left, evaluates_right) = match op {
            InfixOp::And => (1, 0),
            _ => (0, 1),
        };
        self.in_region(ctx, (built, yields_left), |this, ctx| {
            let yielded = new_op::<YieldOp>(ctx, Vec::new(), vec![cond], 0).get_operation();
            this.terminate(ctx, yielded);
        });
        self.in_region(ctx, (built, evaluates_right), |this, ctx| {
            let value = this.value(ctx, right)?;
            this.flush_anchors(ctx)?;
            let yielded = new_op::<YieldOp>(ctx, Vec::new(), vec![value], 0).get_operation();
            this.terminate(ctx, yielded);
            Ok::<_, EmitError>(())
        })?;
        let result = self.fresh(&node.location(), None);
        self.define(ctx, built, &[result]);
        let value = built.deref(ctx).get_result(0);
        self.value_tys.insert(value, Ty::bool());
        Ok(value)
    }

    /// The `pop` op of prefix operator `op` over `value`, typed `ty`, its
    /// result at node `node`.
    fn unary(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (op, value): (PrefixOp, Value),
        ty: &Ty,
    ) -> Result<Value, EmitError> {
        let result = self.fresh(&node.location(), None);
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let over_index = self
            .value_tys
            .get(&value)
            .is_some_and(|ty| matches!(ty.kind(), TyKind::Index));
        let built = if op == PrefixOp::Not {
            NotOp::new(ctx, value, handle).get_operation()
        } else {
            unary_op(ctx, (op, self.name), value, handle, over_index)
                .map_err(|error| self.failed(&error))?
        };
        self.define(ctx, built, &[result]);
        let value = built.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok(value)
    }

    /// How conditional expression `cond` is tested: by the parameter
    /// value `comptime` the check recorded for it, else by its run-time
    /// value.
    fn arm_test(
        &mut self,
        ctx: &mut Context,
        cond: &HirExpr,
        comptime: Option<&ParamExpr>,
    ) -> Result<ArmTest, EmitError> {
        match comptime {
            Some(value) => {
                let Some(value) = self.binders.comptime_test_value(value) else {
                    return self.refuse("comptime.unrecorded");
                };
                Ok(ArmTest::Comptime(
                    import_const(ctx, &value).map_err(|error| self.failed(&error))?,
                ))
            }
            None => Ok(ArmTest::Run(self.condition(ctx, cond)?)),
        }
    }

    /// The result slot, typed `ty`, that each of `then` and `orelse`
    /// moves its value into under the op `test` selects an arm with.
    fn slot_arms(
        &mut self,
        ctx: &mut Context,
        (test, ty): (ArmTest, &Ty),
        (then, orelse): (&HirExpr, &HirExpr),
    ) -> Result<VarId, EmitError> {
        let slot = self.synthetic_slot(ctx, ty)?;
        let op = test.op(ctx, Vec::new());
        for (index, arm) in [(0, then), (1, orelse)] {
            self.in_region(ctx, (op, index), |this, ctx| {
                this.move_into_slot(ctx, arm, slot)?;
                this.flush_anchors(ctx)?;
                test.yield_values(this, ctx, Vec::new());
                Ok::<_, EmitError>(())
            })?;
        }
        self.define(ctx, op, &[]);
        Ok(slot)
    }

    /// The value of `arm` moved into result slot `slot`, as the
    /// lowering's `conditional_into_slot` moves it: a transfer as it
    /// moves, any other value held in a temporary slot of its own and
    /// moved out of it, running its type's `__moveinit__`; then stored
    /// into the slot, which takes the loans the value carries.
    fn move_into_slot(
        &mut self,
        ctx: &mut Context,
        arm: &HirExpr,
        slot: VarId,
    ) -> Result<(), EmitError> {
        let Some(node) = self.tables.expression(self.tables.held(arm.node)) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        let transfers = matches!(node.op, CheckedOp::Transfer { .. });
        let value = self.value(ctx, arm)?;
        let value = if transfers {
            value
        } else {
            self.move_out_of_temporary(ctx, (value, node.ty.as_ref()), &location)?
        };
        let reference = self.slot(slot)?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Absent,
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, value, reference, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        let loans = self.aggregate_borrows(arm)?;
        if !loans.is_empty() {
            self.establish_loans(ctx, slot, &loans, &location)?;
            self.aggregate_loans.insert(slot, loans);
        }
        Ok(())
    }

    /// `value`, an owned temporary of type `ty`, held in a slot of its
    /// own and moved out of it at `location`, as the lowering's
    /// `move_out_of_temporary` moves it.
    fn move_out_of_temporary(
        &mut self,
        ctx: &mut Context,
        (value, ty): (Value, Option<&Ty>),
        location: &mojito_common::token::SourceSpan,
    ) -> Result<Value, EmitError> {
        let Some(ty) = self.value_tys.get(&value).or(ty).cloned() else {
            return self.refuse("expr.untyped");
        };
        let slot = self.synthetic_slot(ctx, &ty)?;
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let reference = self.slot(slot)?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(handle),
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, value, reference, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        let moved = self.fresh(location, Some(slot));
        let constructor = use_constructor_member(UseMode::Move)
            .and_then(|member| self.declarations.struct_member(&ty, member));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Move),
            constructor: optional_name(constructor),
        });
        let op = LoadConsumeOp::new(ctx, reference, access, handle).get_operation();
        self.define(ctx, op, &[moved]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The value of operator operand `operand`, read by value and taken
    /// by the operator ([`Self::call_result_operand`]).
    fn operator_operand(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
    ) -> Result<Value, EmitError> {
        let value = self.read_value(ctx, operand)?;
        self.call_result_operand(ctx, operand, value)
    }

    /// The value of operator operand `operand`, as the lowering's
    /// `defer_to_setup` moves it to the operator's setup: its ops into the
    /// setup's reads when it is a place the operator reads at its setup, a
    /// name of a local slot no reference reaches; else its forward out of a
    /// call-result slot, when it ends in one, into the setup's forwards.
    fn setup_operand(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
        setup: &mut CallSetup,
    ) -> Result<Value, EmitError> {
        let before = self.block().deref(ctx).iter(ctx).count();
        let value = self.operator_operand(ctx, operand)?;
        let read = self.setup_read(operand);
        setup.defer(self, ctx, before, read);
        Ok(value)
    }

    /// Whether operator operand `operand` is a place read at the
    /// operator's setup, as the lowering's `setup_read` decides: a
    /// literal's materialization by its literal, any other by the name
    /// of a local slot no reference reaches.
    fn setup_read(&mut self, operand: &HirExpr) -> bool {
        let mut expression = operand;
        loop {
            let Some(node) = self.tables.expression(expression.node) else {
                return false;
            };
            match &node.op {
                CheckedOp::Implicit { op, .. } if op.is_use() || is_materialize(op) => {
                    let Some(inner) = expression.children.first() else {
                        return false;
                    };
                    expression = inner;
                }
                CheckedOp::Identifier(..) => {
                    let Ok(slot) = self.local_slot(node) else {
                        return false;
                    };
                    return !self.aliases.contains_key(&slot)
                        && !self.runtime_aliases.contains(&slot);
                }
                _ => return false,
            }
        }
    }

    /// The value of `operand` read by value: under a register-passable
    /// `read` of it, its value; a read in place or by address is a call's
    /// setup, and refused.
    fn read_value(&mut self, ctx: &mut Context, operand: &HirExpr) -> Result<Value, EmitError> {
        match self.tables.expression(operand.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op:
                    ImplicitOp::Read {
                        in_place,
                        by_address,
                    },
                ..
            }) => {
                if *in_place || *by_address {
                    return self.refuse("operator.setup_operand");
                }
                match operand.children.first() {
                    Some(read) => self.read_value(ctx, read),
                    None => self.refuse("expr.implicit.Read"),
                }
            }
            Some(CheckedOp::Transfer { .. }) => self.refuse("operator.setup_operand"),
            _ => self.value(ctx, operand),
        }
    }

    /// The operand of the truthiness test `operand` is, under the uses
    /// over it.
    fn truthiness_operand<'e>(&self, operand: &'e HirExpr) -> Option<&'e HirExpr> {
        match self.tables.expression(operand.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Truthy(_),
                ..
            }) => operand.children.first(),
            Some(CheckedOp::Implicit { op, .. }) if op.is_use() => operand
                .children
                .first()
                .and_then(|inner| self.truthiness_operand(inner)),
            _ => None,
        }
    }
}

/// How a conditional expression selects its arm: by a run-time `Bool`, or
/// by a parameter value the elaborator decides.
enum ArmTest {
    Run(Value),
    Comptime(mojito_dialect::kgen::param::ParamAttr),
}

impl ArmTest {
    /// The two-armed op selecting an arm, defining `results`, its regions
    /// empty.
    fn op(&self, ctx: &mut Context, results: Vec<pliron::r#type::TypeHandle>) -> Ptr<Operation> {
        match self {
            Self::Run(cond) => IfOp::new(ctx, *cond, results, 0).get_operation(),
            Self::Comptime(value) => {
                ComptimeIfOp::new(ctx, results, vec![value.clone()]).get_operation()
            }
        }
    }

    /// End the arm being built by yielding `values`.
    fn yield_values(&self, emitter: &Emitter<'_>, ctx: &mut Context, values: Vec<Value>) {
        let op = match self {
            Self::Run(_) => new_op::<YieldOp>(ctx, Vec::new(), values, 0).get_operation(),
            Self::Comptime(_) => {
                new_op::<ComptimeYieldOp>(ctx, Vec::new(), values, 0).get_operation()
            }
        };
        emitter.terminate(ctx, op);
    }
}

/// Whether operator node `node` is its dunder's call, as the check
/// contracted it.
fn contracted(node: &CheckedExpr) -> bool {
    node.op
        .callee()
        .is_some_and(|callee| callee.contract.is_some())
}

/// Whether `op` is a literal's materialization.
const fn is_materialize(op: &ImplicitOp) -> bool {
    matches!(op, ImplicitOp::Materialize { .. })
}
