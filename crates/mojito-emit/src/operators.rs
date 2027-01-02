//! Operators and conditional expressions, the counterpart of upstream's
//! `emitBinOp`, `emitUnOp`, `emitScalarBool`, and `emitTernary`
//! (`ParserExprs.cpp`).
//!
//! A built-in operator, one no dunder answers, is its `pop` op (or the
//! `index` op over `index` operands, or the `mojito.operator_call` gap a
//! bound's requirement answers): its operands are written left to right, then
//! loaded in that order. An operator a dunder answers is a method call
//! ([`crate::methods`]); `and` and `or` are [`crate::short_circuits`]'s, and a
//! chained comparison [`crate::comparison_chains`]'s. A scalar's truthiness
//! test is its `mojito.scalar_truth`, any other's its `__bool__` call.
//!
//! A conditional expression is an `hlcf.if` on its condition, or an
//! `hlcf.comptime.if` on the parameter value the check recorded for it. One over
//! two places is a reference to the place taken
//! ([`Emitter::conditional_reference`]), which its consumer reads, copies, or
//! lends. A register-passable result of any other is the op's value, and a
//! memory-only one is moved by each arm into a result slot.

use mojito_checked::ast_type::{AstType, TableParam};
use mojito_dialect::lit::types::RefType;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use crate::expr_tree::ExprTree;
use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_checked::checked::{CheckedExpr, CheckedOp};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::declaration::ResultConvention;
use mojito_dialect::hlcf::ops::{ComptimeIfOp, ComptimeYieldOp, IfOp, YieldOp, new_op};
use mojito_dialect::import::{binary_op, unary_op};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lifecycle_rules::use_constructor_member;
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefStoreOp};
use mojito_dialect::mojito::IndexType;
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::scalar::{NotOp, ScalarTruthOp};
use mojito_dialect::mojito::slot::{PayloadUseMode, VarStoreAttr, VarUseAttr};
use mojito_dialect::place::UseMode;
use mojito_dialect::pop::memory::pointer_struct;
use mojito_dialect::type_facts::casts_to_scalar;
use mojito_dialect::types::isa;
use mojito_symbol::symbol_ref::SymbolRef;

use crate::emitter::{EmitError, Emitter};
use crate::values::{AnyValue, Uses};

impl Emitter<'_> {
    /// Prefix operator `op`, node `node`, over `operand`: `not` of a
    /// truthiness test, the test then `pop.not`; `+` over a literal, the
    /// literal; otherwise the operand, then the operator's op, typed as the
    /// node. A dunder's call is a method call ([`Self::operator_call`]).
    pub fn prefix(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        op: PrefixOp,
        operand: &ExprTree,
    ) -> Result<Value, EmitError> {
        if node.effects.raises.is_some() {
            return self.refuse("operator.raises");
        }
        if op == PrefixOp::Not && self.truthiness_of(operand).is_some() {
            let truth = self.value(ctx, operand)?;
            return self.unary(ctx, node, (op, truth), AstType::bool(ctx).0);
        }
        let value = self.passed_operand(ctx, operand, None)?;
        if op == PrefixOp::Pos {
            return Ok(value);
        }
        let Some(ty) = node.ty else {
            return self.refuse("expr.untyped");
        };
        self.unary(ctx, node, (op, value), ty.0)
    }

    /// Infix operator `op`, node `node`, over `(left, right)`, a built-in one:
    /// both operands, a place operand read at the operator's setup after the
    /// others; a pointer's offset materialized at `Int`; then the operator's
    /// op, typed as the node. `and` and `or` short-circuit
    /// ([`Self::short_circuit`]). A dunder's call is a method call
    /// ([`Self::operator_call`]); a membership test and a raising operator are
    /// refused.
    pub fn infix(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        op: InfixOp,
        (left, right): (&ExprTree, &ExprTree),
    ) -> Result<Value, EmitError> {
        if matches!(op, InfixOp::And | InfixOp::Or) {
            return self.short_circuit(ctx, node, op, (left, right));
        }
        if matches!(op, InfixOp::In | InfixOp::NotIn) {
            return self.refuse("operator.contains");
        }
        if node.effects.raises.is_some() {
            return self.refuse("operator.raises");
        }
        let written = vec![
            self.write_argument(ctx, left, None)?,
            self.write_argument(ctx, right, None)?,
        ];
        let (operands, write_backs) = self.arguments_as_written(ctx, written)?;
        self.refuse_write_backs(&write_backs)?;
        let [lhs, mut rhs] = operands[..] else {
            return self.refuse("expr.Infix");
        };
        if self
            .value_tys
            .get(&lhs)
            .is_some_and(|ty| pointer_struct(ctx, *ty).is_some())
        {
            let location = self
                .tables
                .expression(self.tables.held(right.node))
                .map_or_else(|| node.location(), CheckedExpr::location);
            let int = AstType::int(ctx).0;
            rhs = self.materialize_at(ctx, rhs, int, &location)?;
        }
        let Some(ty) = node.ty.map(TypeHandle::from) else {
            return self.refuse("expr.untyped");
        };
        let result = self.fresh(&node.location(), None);
        let over_index = self.over_index(ctx, lhs);
        let resolved = node
            .op
            .callee()
            .and_then(|callee| callee.function())
            .map(SymbolRef::new);
        let built = binary_op(
            ctx,
            (op, &self.name),
            (lhs, rhs),
            ty,
            (resolved.as_ref(), None),
            (over_index, None),
        )
        .map_err(|error| self.failed(&error))?;
        self.define(ctx, built, &[result]);
        let value = built.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The truth of `operand`, a scalar's truthiness test: the operand read by
    /// value, then its `mojito.scalar_truth`, typed `Bool` at the operand. A
    /// non-scalar operand records a `__bool__` call, which [`Self::bool_call`]
    /// builds; one that records none is refused.
    pub fn truth(&mut self, ctx: &mut Context, operand: &ExprTree) -> Result<Value, EmitError> {
        let Some(tested) = self.tables.expression(self.tables.held(operand.node)) else {
            return self.refuse("expr.unchecked");
        };
        if tested
            .ty
            .map(TypeHandle::from)
            .is_some_and(|ty| !casts_to_scalar(ctx, ty))
        {
            return self.refuse("truthy.non_scalar");
        }
        let location = tested.location();
        let value = self.value(ctx, operand)?;
        Ok(self.scalar_truth(ctx, value, &location))
    }

    /// The conditional expression `then if cond else orelse`, node `node`:
    /// tested by the run-time condition, or by the parameter value `comptime`
    /// the check recorded; a register-passable result yielded by the arms as
    /// the op's value, numbered after them; any other moved by each arm into a
    /// result slot ([`Self::conditional_into_slot`]), then forwarded out of
    /// it.
    pub fn conditional(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (cond, comptime): (&ExprTree, Option<TableParam>),
        (then, orelse): (&ExprTree, &ExprTree),
    ) -> Result<Value, EmitError> {
        let Some(ty) = node.ty.map(TypeHandle::from) else {
            return self.refuse("expr.untyped");
        };
        let test = self.arm_test(ctx, cond, comptime)?;
        if node.op.result() == Some(ResultConvention::Direct) {
            let op = test.op(ctx, vec![ty]);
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
        let slot = self.slot_arms(ctx, (test, ty), (then, orelse))?;
        self.forward_slot(ctx, slot, ty, (&node.location(), None))
    }

    /// The reference, typed `reference`, conditional expression `node` over
    /// the places `arms`, the then arm first, yields: tested as
    /// [`Self::conditional`] tests it, each arm yielding the
    /// `mojito.ref_make` of its place, or, for a name bound to a reference,
    /// of the place that reference is.
    pub fn conditional_reference(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (cond, comptime): (&ExprTree, Option<TableParam>),
        arms: [&ExprTree; 2],
        reference: &RefType,
    ) -> Result<Value, EmitError> {
        let location = node.location();
        let ty = reference.handle(ctx);
        let test = self.arm_test(ctx, cond, comptime)?;
        let op = test.op(ctx, vec![ty]);
        for (index, arm) in arms.into_iter().enumerate() {
            self.in_region(ctx, (op, index), |this, ctx| {
                let mut place = this.lvalue(ctx, arm)?;
                if this.holds_reference(ctx, &place) {
                    place.through = place.through.or(Some(place.root));
                }
                let origin = place.root;
                let value = this.place_reference(ctx, &place, ty, (&location, origin))?;
                this.flush_anchors(ctx)?;
                test.yield_values(this, ctx, vec![value]);
                Ok::<_, EmitError>(())
            })?;
        }
        let result = self.fresh(&location, None);
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The result slot of conditional expression `then if cond else orelse`,
    /// node `node`, whose result is not register-passable, as upstream moves
    /// an arm into its destination buffer: tested as [`Self::conditional`]
    /// tests it, each arm moving its value into a fresh result slot, which a
    /// consumer projecting the result reads in place.
    pub fn conditional_into_slot(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (cond, comptime): (&ExprTree, Option<TableParam>),
        (then, orelse): (&ExprTree, &ExprTree),
    ) -> Result<VarId, EmitError> {
        let Some(ty) = node.ty else {
            return self.refuse("expr.untyped");
        };
        let test = self.arm_test(ctx, cond, comptime)?;
        self.slot_arms(ctx, (test, ty.0), (then, orelse))
    }

    /// The `pop` op of prefix operator `op` over `value`, typed `ty`, its
    /// result at node `node`.
    pub fn unary(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (op, value): (PrefixOp, Value),
        ty: TypeHandle,
    ) -> Result<Value, EmitError> {
        let result = self.fresh(&node.location(), None);
        let over_index = self.over_index(ctx, value);
        let built = if op == PrefixOp::Not {
            NotOp::new(ctx, value, ty).get_operation()
        } else {
            unary_op(ctx, (op, &self.name), value, ty, over_index)
                .map_err(|error| self.failed(&error))?
        };
        self.define(ctx, built, &[result]);
        let value = built.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The value of type `ty` forwarded out of result slot `slot` at
    /// `location`, its register spanned with `origin`, as a consumer
    /// receives a conditional result and an owned parameter takes a
    /// call-result slot's value.
    pub fn forward_slot(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        ty: TypeHandle,
        (location, origin): (&SourceSpan, Option<VarId>),
    ) -> Result<Value, EmitError> {
        let result = self.fresh(location, origin);
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Forward),
            constructor: optional_name(None),
        });
        let op = LoadConsumeOp::new(ctx, self.slot(slot)?, access, ty).get_operation();
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// Whether `operand`, under the uses over it, is a named place, `x` or
    /// a field chain off one (`x.f.g`), which reading again evaluates nothing.
    pub fn field_chain(&self, operand: &ExprTree) -> bool {
        let operand = self.handled(operand);
        match self.tables.expression(operand.node).map(|node| &node.op) {
            Some(CheckedOp::Identifier(..)) => true,
            Some(CheckedOp::Member { .. }) => operand
                .children
                .first()
                .is_some_and(|object| self.field_chain(object)),
            _ => false,
        }
    }

    /// Whether `expression`, whose value nothing takes, is a named place
    /// ([`Self::field_chain`]), which evaluates to nothing.
    pub fn unread_place(&self, ctx: &Context, expression: &ExprTree) -> bool {
        self.names_place(ctx, expression) && self.field_chain(expression)
    }

    /// How conditional expression `cond` is tested: by the parameter
    /// value `comptime` the check recorded for it, else by its run-time
    /// value.
    fn arm_test(
        &mut self,
        ctx: &mut Context,
        cond: &ExprTree,
        comptime: Option<TableParam>,
    ) -> Result<ArmTest, EmitError> {
        match comptime {
            Some(_) => self.comptime_test(ctx, comptime).map(ArmTest::Comptime),
            None => Ok(ArmTest::Run(self.condition(ctx, cond)?)),
        }
    }

    /// The result slot, typed `ty`, that each of `then` and `orelse`
    /// moves its value into under the op `test` selects an arm with.
    fn slot_arms(
        &mut self,
        ctx: &mut Context,
        (test, ty): (ArmTest, TypeHandle),
        (then, orelse): (&ExprTree, &ExprTree),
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

    /// The value of `arm` stored into result slot `slot`, as upstream puts an
    /// arm into its destination buffer: a place's copy, and a `^`'s move,
    /// straight into it; a value no memory holds, held in a temporary slot of
    /// its own and moved out of it, running its type's `__moveinit__`. The slot
    /// takes the loans the value carries.
    pub fn move_into_slot(
        &mut self,
        ctx: &mut Context,
        arm: &ExprTree,
        slot: VarId,
    ) -> Result<(), EmitError> {
        let Some(node) = self.tables.expression(self.tables.held(arm.node)) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        // A getter's result is built into the slot.
        let read = self.reads_pair(arm);
        let operand = self.write_value(ctx, arm)?;
        let temporary =
            matches!(operand.value, AnyValue::Register(_) | AnyValue::Param(_)) && !read;
        let value = self.load_written(ctx, arm, operand, Uses::default())?;
        let value = if temporary {
            self.move_out_of_temporary(ctx, (value, node.ty.map(TypeHandle::from)), &location)?
        } else {
            value
        };
        self.store_into_slot(ctx, value, slot, (arm, &location))
    }

    /// `value`, an owned temporary of type `ty`, held in a slot of its own and
    /// moved out of it at `location`.
    fn move_out_of_temporary(
        &mut self,
        ctx: &mut Context,
        (value, ty): (Value, Option<TypeHandle>),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let Some(ty) = self.value_tys.get(&value).copied().or(ty) else {
            return self.refuse("expr.untyped");
        };
        let slot = self.hold(ctx, value, ty)?;
        self.move_out_held(ctx, slot, ty, location)
    }

    /// Whether `value` is an `index`, which `index` ops compute over.
    fn over_index(&self, ctx: &Context, value: Value) -> bool {
        self.value_tys
            .get(&value)
            .is_some_and(|ty| isa::<IndexType>(ctx, *ty))
    }

    /// `value`, an owned value of type `ty`, stored into a slot of its own,
    /// typed at its binding. Returns the slot.
    pub fn hold(
        &mut self,
        ctx: &mut Context,
        value: Value,
        ty: TypeHandle,
    ) -> Result<VarId, EmitError> {
        let slot = self.synthetic_slot(ctx, ty)?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(ty),
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, value, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(slot)
    }

    /// The value of type `ty` moved out of `held`, the slot holding it, at
    /// `location`, which runs its type's `__moveinit__`.
    pub fn move_out_held(
        &mut self,
        ctx: &mut Context,
        held: VarId,
        ty: TypeHandle,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let moved = self.fresh(location, Some(held));
        let constructor = use_constructor_member(UseMode::Move)
            .and_then(|member| self.struct_member(ctx, ty, member));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Move),
            constructor: optional_name(constructor),
        });
        let op = LoadConsumeOp::new(ctx, self.slot(held)?, access, ty).get_operation();
        self.define(ctx, op, &[moved]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// `value` stored into result slot `slot`, which takes the loans
    /// `expression`, whose value it is, carries, put on it at `location`.
    pub fn store_into_slot(
        &mut self,
        ctx: &mut Context,
        value: Value,
        slot: VarId,
        (expression, location): (&ExprTree, &SourceSpan),
    ) -> Result<(), EmitError> {
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Absent,
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, value, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        let loans = self.aggregate_borrows(ctx, expression)?;
        if !loans.is_empty() {
            self.establish_loans(ctx, slot, &loans, location)?;
            self.aggregate_loans.insert(slot, loans);
        }
        Ok(())
    }

    /// The `Bool` of scalar `value` at `location`, its `mojito.scalar_truth`.
    pub fn scalar_truth(
        &mut self,
        ctx: &mut Context,
        value: Value,
        location: &SourceSpan,
    ) -> Value {
        let result = self.fresh(location, None);
        let bool_ty = AstType::bool(ctx).0;
        let op = ScalarTruthOp::new(ctx, value, bool_ty).get_operation();
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, bool_ty);
        value
    }
}

/// How a conditional expression selects its arm: by a run-time `Bool`, or
/// by a parameter value the elaborator decides.
enum ArmTest {
    Run(Value),
    Comptime(mojito_dialect::kgen::param::ParamKey),
}

impl ArmTest {
    /// The two-armed op selecting an arm, defining `results`, its regions
    /// empty.
    fn op(&self, ctx: &mut Context, results: Vec<pliron::r#type::TypeHandle>) -> Ptr<Operation> {
        match self {
            Self::Run(cond) => IfOp::new(ctx, *cond, results, 0).get_operation(),
            Self::Comptime(value) => ComptimeIfOp::new(ctx, results, &[*value]).get_operation(),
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
pub fn contracted(node: &CheckedExpr) -> bool {
    node.op
        .callee()
        .is_some_and(|callee| callee.contract.is_some())
}
