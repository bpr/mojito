//! Operators and conditional expressions, the counterpart of upstream's
//! `emitBinOp`, `emitUnOp`, `emitAndOr`, `emitScalarBool`, and
//! `emitTernary` (`ParserExprs.cpp`).
//!
//! A built-in operator, one no dunder answers, is its `pop` op (or the
//! `index` op over `index` operands, or the `mojito.operator_call` gap a
//! bound's requirement answers), its operands evaluated left to right and
//! a place operand read at the operator's setup, after the others. `a and
//! b` and `a or b` are an `hlcf.if` on `a`'s truth, one arm yielding `a`
//! and the other evaluating and yielding `b`. When the result is `a`'s
//! value rather than its truth, `a` is tested at its own type: a scalar by
//! its `mojito.scalar_truth`, any other held in a slot its `__bool__`
//! reads, then moved out and converted to the result's type in its arm; a
//! result that is not register-passable is moved by each arm into a
//! result slot instead. A scalar's truthiness test is its
//! `mojito.scalar_truth`, any other's its `__bool__` call
//! ([`crate::methods`]). A conditional expression is an `hlcf.if` on its
//! condition, or an `hlcf.comptime.if` on the parameter value the check
//! recorded for it: a register-passable result is the op's value, and any
//! other is moved by each arm into a result slot, then forwarded out of
//! it. An operator a dunder answers is a method call
//! ([`crate::methods`]). A chained comparison is its links' method calls,
//! each after the first in the then arm of an `hlcf.if` on the one before, its
//! middle operands evaluated once and held for the next link (`ChainMiddle`).

use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::{DefiningEntity, Value};

use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_checked::checked::{
    CheckedCallContract, CheckedCompareLink, CheckedExpr, CheckedNodeId, CheckedOp,
    CheckedTruthinessCall, ImplicitConstruct, ImplicitOp, ResultConvention, VariantOp,
};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::call_bindings::{
    OperandBinding, chain_link_binding, chain_link_sides, chain_operand_binding,
};
use mojito_dialect::hlcf::ops::{ComptimeIfOp, ComptimeYieldOp, IfOp, YieldOp, new_op};
use mojito_dialect::import::{binary_op, unary_op};
use mojito_dialect::kgen::constant::import_const;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lifecycle_rules::use_constructor_member;
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefStoreOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::scalar::{NotOp, ScalarTruthOp};
use mojito_dialect::mojito::slot::{PayloadUseMode, VarStoreAttr, VarUseAttr};
use mojito_dialect::place::{Place, UseMode, place_holds_reference};
use mojito_dialect::types::import_type;
use mojito_dialect::value::Const;
use mojito_hir::hir::HirExpr;
use mojito_types::ct::ScalarConversion;
use mojito_types::origin::{Mutability, RefTy};
use mojito_types::param_expr::ParamExpr;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};

use crate::calls::{AwaitedStart, CallInvalidation, CallSetup, CallTail, child};
use crate::conversions::fresh_temporary;
use crate::emitter::{EmitError, Emitter};
use crate::exprs::Uses;
use crate::methods::lent;

impl<'a> Emitter<'a> {
    /// Prefix operator `op`, node `node`, over `operand`: `not` of a
    /// truthiness test, the test then `pop.not`; `+` over a literal, the
    /// literal; otherwise the operand, then the operator's op, typed as the
    /// node. A dunder's call is a method call ([`Self::operator_call`]).
    pub fn prefix(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        op: PrefixOp,
        operand: &HirExpr,
    ) -> Result<Value, EmitError> {
        if node.effects.raises.is_some() {
            return self.refuse("operator.raises");
        }
        if op == PrefixOp::Not && self.truthiness_of(operand).is_some() {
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
        (left, right): (&HirExpr, &HirExpr),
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

    /// The truth of `operand`, a scalar's truthiness test: the operand read by
    /// value, then its `mojito.scalar_truth`, typed `Bool` at the operand. A
    /// non-scalar operand records a `__bool__` call, which [`Self::bool_call`]
    /// builds; one that records none is refused.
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
        self.scalar_truth(ctx, value, &location)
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
        (cond, comptime): (&HirExpr, Option<&ParamExpr>),
        arms: [&HirExpr; 2],
        reference: &RefTy,
    ) -> Result<Value, EmitError> {
        let location = node.location();
        let ty = Ty::new(TyKind::Ref(reference.clone()));
        let test = self.arm_test(ctx, cond, comptime)?;
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let op = test.op(ctx, vec![handle]);
        for (index, arm) in arms.into_iter().enumerate() {
            self.in_region(ctx, (op, index), |this, ctx| {
                let mut place = this.lvalue(ctx, arm)?;
                if place_holds_reference(&place, this.ref_bindings.contains(&place.root)) {
                    place.through = place.through.or(Some(place.root));
                }
                let origin = place.root;
                let value = this.place_reference(ctx, &place, &ty, (&location, origin))?;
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
        (cond, comptime): (&HirExpr, Option<&ParamExpr>),
        (then, orelse): (&HirExpr, &HirExpr),
    ) -> Result<VarId, EmitError> {
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        let test = self.arm_test(ctx, cond, comptime)?;
        self.slot_arms(ctx, (test, &ty), (then, orelse))
    }

    /// The result slot of `a and b` or `a or b`, node `node`, whose result is
    /// not register-passable: `a` held in a slot its `__bool__` reads
    /// ([`Self::hold_tested_operand`]), then an `hlcf.if` with no results
    /// whose arm evaluating `b` is built first, moving `b` into the result
    /// slot ([`Self::move_into_slot`]), then the arm moving `a` out of its
    /// hold, converting it, and storing it there with the loans `a` carries.
    pub fn short_circuit_into_slot(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        op: InfixOp,
        (left, right): (&HirExpr, &HirExpr),
    ) -> Result<VarId, EmitError> {
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        let tested = self.tested_operand(left);
        let locations = self.test_locations(node, left, &tested);
        let (held, held_ty) = if let Some((place, ty)) = self.copied_place(ctx, tested.source)? {
            (HeldOperand::Lent(place), ty)
        } else {
            let (value, Some(ty)) = self.tested_value(ctx, &tested)? else {
                return self.refuse("expr.untyped");
            };
            (HeldOperand::Slot(self.hold(ctx, value, &ty)?), ty)
        };
        let cond = self.test_held_operand(ctx, &tested, (&held, &held_ty), &locations)?;
        let slot = self.synthetic_slot(ctx, &ty)?;
        let built = IfOp::new(ctx, cond, Vec::new(), 0).get_operation();
        let (yields_left, evaluates_right) = short_circuit_arms(op);
        self.in_region(ctx, (built, evaluates_right), |this, ctx| {
            this.move_into_slot(ctx, right, slot)?;
            this.flush_anchors(ctx)?;
            let yielded = new_op::<YieldOp>(ctx, Vec::new(), Vec::new(), 0).get_operation();
            this.terminate(ctx, yielded);
            Ok::<_, EmitError>(())
        })?;
        self.in_region(ctx, (built, yields_left), |this, ctx| {
            let taken = this.take_held_operand(ctx, &held, &held_ty, &locations.left)?;
            let converted = this.convert_tested(ctx, &tested, taken, &locations.source)?;
            this.store_into_slot(ctx, converted, slot, (tested.operand, &locations.left))?;
            let yielded = new_op::<YieldOp>(ctx, Vec::new(), Vec::new(), 0).get_operation();
            this.terminate(ctx, yielded);
            Ok::<_, EmitError>(())
        })?;
        self.define(ctx, built, &[]);
        Ok(slot)
    }

    /// The `pop` op of prefix operator `op` over `value`, typed `ty`, its
    /// result at node `node`.
    pub fn unary(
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

    /// Chained comparison `node`, `a < b < c`, which `expression` evaluates,
    /// as upstream's parser spells it, `a < b and b < c` with `b` evaluated
    /// once: each link the call of its dunder ([`Self::chain_link`]), a later
    /// link in the then arm of an `hlcf.if` on the one before it, whose else
    /// arm yields that one. A raising chain, a membership link, and a link no
    /// dunder answers are refused.
    pub fn compare_chain(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        let CheckedOp::Compare { first, rest, links } = &node.op else {
            return self.refuse("expr.Compare");
        };
        if node.effects.raises.is_some() {
            return self.refuse("operator.raises");
        }
        if rest
            .iter()
            .any(|(op, _)| matches!(op, InfixOp::In | InfixOp::NotIn))
        {
            return self.refuse("operator.compare_chain_contains");
        }
        if links.len() != rest.len()
            || links
                .iter()
                .any(|link| link.call.is_none() || link.target.is_none())
        {
            return self.refuse("operator.compare_chain_builtin");
        }
        let Some(first) = child(expression, *first) else {
            return self.refuse("expr.Compare");
        };
        let mut operands = Vec::with_capacity(rest.len());
        for (op, id) in rest {
            let Some(operand) = child(expression, *id) else {
                return self.refuse("expr.Compare");
            };
            operands.push((*op, operand));
        }
        let chain = Chain {
            node,
            links,
            first,
            rest: operands,
        };
        self.chain_link(ctx, &chain, 0, None)
    }

    /// The value of type `ty` forwarded out of result slot `slot` at
    /// `location`, its register spanned with `origin`, as a consumer
    /// receives a conditional result and an owned parameter takes a
    /// call-result slot's value.
    pub fn forward_slot(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        ty: Ty,
        (location, origin): (&SourceSpan, Option<VarId>),
    ) -> Result<Value, EmitError> {
        let result = self.fresh(location, origin);
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Forward),
            constructor: optional_name(None),
        });
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let op = LoadConsumeOp::new(ctx, self.slot(slot)?, access, handle).get_operation();
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// Whether `operand`, under the uses over it, is a named place, `x` or
    /// a field chain off one (`x.f.g`), which reading again evaluates nothing.
    pub fn field_chain(&self, operand: &HirExpr) -> bool {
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
    pub fn unread_place(&self, expression: &HirExpr) -> bool {
        self.names_place(expression) && self.field_chain(expression)
    }

    /// `a and b` or `a or b`, node `node`, as upstream's `emitAndOr` builds
    /// it: an `hlcf.if` on `a`'s truth, one arm yielding `a` and the other
    /// evaluating and yielding `b` (`and` evaluates `b` when `a` holds), its
    /// result numbered after both. When `a` is a truthiness test or converts
    /// to the result's type, and the result is not `Bool`, the arm yields
    /// `a`'s own value ([`Self::value_short_circuit`]); otherwise the test is
    /// `a`'s value, which its arm yields. A result that is not
    /// register-passable is moved into a result slot by each arm
    /// ([`Self::short_circuit_into_slot`]), then forwarded out of it.
    fn short_circuit(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        op: InfixOp,
        (left, right): (&HirExpr, &HirExpr),
    ) -> Result<Value, EmitError> {
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        if node.op.result() != Some(ResultConvention::Direct) {
            let slot = self.short_circuit_into_slot(ctx, node, op, (left, right))?;
            return self.forward_slot(ctx, slot, ty, (&node.location(), None));
        }
        let tested = self.tested_operand(left);
        if (tested.truthiness.is_some() || tested.conversion.is_some()) && !ty.kind().is_bool() {
            return self.value_short_circuit(ctx, (node, ty), op, (left, &tested), right);
        }
        let cond = self.value(ctx, left)?;
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let built = IfOp::new(ctx, cond, vec![handle], 0).get_operation();
        let (yields_left, evaluates_right) = short_circuit_arms(op);
        self.in_region(ctx, (built, yields_left), |this, ctx| {
            let yielded = new_op::<YieldOp>(ctx, Vec::new(), vec![cond], 0).get_operation();
            this.terminate(ctx, yielded);
        });
        self.yield_right(ctx, (built, evaluates_right), right)?;
        let result = self.fresh(&node.location(), None);
        self.define(ctx, built, &[result]);
        let value = built.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// `a and b` or `a or b`, node `node` of type `ty`, whose result is `a`'s
    /// value converted to it: `a` tested at its own type (`tested_operand`), a
    /// scalar's by its `mojito.scalar_truth`, or by the truth a constant one
    /// has, any other's by its `__bool__` where it is held
    /// ([`Self::test_held_operand`]); then the arm yielding `a`, taken from
    /// there ([`Self::take_held_operand`]) and converted
    /// ([`Self::convert_tested`]), and the arm evaluating `b`.
    fn value_short_circuit(
        &mut self,
        ctx: &mut Context,
        (node, ty): (&CheckedExpr, Ty),
        op: InfixOp,
        (left, tested): (&HirExpr, &TestedOperand<'_>),
        right: &HirExpr,
    ) -> Result<Value, EmitError> {
        let locations = self.test_locations(node, left, tested);
        let left_operand = match self.copied_place(ctx, tested.source)? {
            Some((place, ty)) if !ScalarConversion::Bool.casts_from(&ty) => {
                LeftOperand::Held(HeldOperand::Lent(place), ty)
            }
            _ => match self.tested_value(ctx, tested)? {
                (value, Some(ty)) if !ScalarConversion::Bool.casts_from(&ty) => {
                    LeftOperand::Held(HeldOperand::Slot(self.hold(ctx, value, &ty)?), ty)
                }
                (value, _) => LeftOperand::Scalar(value),
            },
        };
        let cond = match &left_operand {
            LeftOperand::Held(held, ty) => {
                self.test_held_operand(ctx, tested, (held, ty), &locations)?
            }
            LeftOperand::Scalar(value) => match self.constant_truth(tested.source) {
                Some(truth) => {
                    let bool_ty = Some(Ty::bool());
                    let constant = Const::Bool(truth);
                    self.constant_at(ctx, &locations.left, (bool_ty, None), &constant)?
                }
                None => self.scalar_truth(ctx, *value, &locations.left)?,
            },
        };
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let built = IfOp::new(ctx, cond, vec![handle], 0).get_operation();
        let (yields_left, evaluates_right) = short_circuit_arms(op);
        self.in_region(ctx, (built, yields_left), |this, ctx| {
            let taken = match &left_operand {
                LeftOperand::Held(held, held_ty) => {
                    this.take_held_operand(ctx, held, held_ty, &locations.left)?
                }
                LeftOperand::Scalar(value) => *value,
            };
            let converted = this.convert_tested(ctx, tested, taken, &locations.source)?;
            let yielded = new_op::<YieldOp>(ctx, Vec::new(), vec![converted], 0).get_operation();
            this.terminate(ctx, yielded);
            Ok::<_, EmitError>(())
        })?;
        self.yield_right(ctx, (built, evaluates_right), right)?;
        let result = self.fresh(&node.location(), None);
        self.define(ctx, built, &[result]);
        let value = built.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The locations the test of `left`, the left operand of `and`/`or`
    /// node `node`, is built at.
    fn test_locations(
        &self,
        node: &CheckedExpr,
        left: &HirExpr,
        tested: &TestedOperand<'_>,
    ) -> TestLocations {
        TestLocations {
            left: self.location_at(left.node, node),
            source: self.location_at(self.tables.held(tested.source.node), node),
        }
    }

    /// The place `source` copies its value out of, with the value's type:
    /// a name's, a field chain's, or a reference result's. `and` and `or`
    /// test it where it lies, and copy it only where they yield it.
    fn copied_place(
        &mut self,
        ctx: &mut Context,
        source: &HirExpr,
    ) -> Result<Option<(Place, Ty)>, EmitError> {
        let source = self.unread(source);
        let Some(node) = self.tables.expression(source.node) else {
            return self.refuse("expr.unchecked");
        };
        let copied = match &node.op {
            CheckedOp::Implicit {
                op: ImplicitOp::Copy,
                ..
            } => source.children.first(),
            CheckedOp::Implicit {
                op: ImplicitOp::ReadReference { .. },
                ..
            } => Some(source),
            _ => None,
        };
        let (Some(ty), Some(copied)) = (node.ty.clone(), copied) else {
            return Ok(None);
        };
        if self.place(copied).is_err() && self.read_reference(copied).is_none() {
            return Ok(None);
        }
        Ok(Some((self.lvalue(ctx, copied)?, ty)))
    }

    /// The truth of `source` when it is a numeric constant.
    fn constant_truth(&self, source: &HirExpr) -> Option<bool> {
        let node = self.tables.expression(self.held(source).node)?;
        match &node.op {
            CheckedOp::Int(value) => Some(!value.is_zero()),
            CheckedOp::Float(value) => Some(!value.is_zero()),
            CheckedOp::ParamConstant { value, .. } => value.as_i64().map(|value| value != 0),
            CheckedOp::Implicit {
                op: ImplicitOp::Materialize { .. },
                ..
            } => self.constant_truth(source.children.first()?),
            _ => None,
        }
    }

    /// Tested operand `tested` evaluated at its own type, with that type, a
    /// transferred one taken from its slot as an owned argument is.
    fn tested_value(
        &mut self,
        ctx: &mut Context,
        tested: &TestedOperand<'_>,
    ) -> Result<(Value, Option<Ty>), EmitError> {
        let source = self.unread(tested.source);
        let transfers = self
            .tables
            .expression(self.tables.held(source.node))
            .is_some_and(|source| matches!(source.op, CheckedOp::Transfer { .. }));
        let value = if transfers {
            let owned = Uses {
                owned: true,
                ..Uses::default()
            };
            self.operand(ctx, source, owned)?
        } else {
            self.value(ctx, source)?
        };
        let ty = self.value_tys.get(&value).cloned().or_else(|| {
            self.tables
                .expression(tested.source.node)
                .and_then(|source| source.ty.clone())
        });
        Ok((value, ty))
    }

    /// The `Bool` test of tested operand `tested`, of type `ty`, where `held`
    /// holds it, so that the test borrows a non-trivial left operand of
    /// `and`/`or` in memory: read by value when the operand reads by value,
    /// else as an immutable reference to it; then its `__bool__` call on the
    /// read ([`Self::bool_call_on`]), or a scalar's `mojito.scalar_truth`.
    fn test_held_operand(
        &mut self,
        ctx: &mut Context,
        tested: &TestedOperand<'_>,
        (held, ty): (&HeldOperand, &Ty),
        locations: &TestLocations,
    ) -> Result<Value, EmitError> {
        let place = match held {
            HeldOperand::Slot(slot) => Place::root(*slot, Some(ty.clone())),
            HeldOperand::Lent(place) => place.clone(),
        };
        let at = (&locations.left, place.root);
        let read = if self.reads_by_value(tested.operand) {
            self.load_place(ctx, &place, ty, at)?
        } else {
            let handle_ty = self.place_handle_ty(&place, Mutability::Immutable)?;
            self.place_reference(ctx, &place, &handle_ty, at)?
        };
        match tested.truthiness {
            Some(TruthTest::BoolCall(truthiness)) => {
                let callee = self.method_callee(&truthiness.call.target)?;
                self.bool_call_on(ctx, truthiness, (callee, read), &locations.source)
            }
            _ if !ScalarConversion::Bool.casts_from(ty) => self.refuse("truthy.non_scalar"),
            _ => self.scalar_truth(ctx, read, &locations.source),
        }
    }

    /// The owned value, of type `ty`, that `held` yields at `location`: moved
    /// out of the slot holding it, or copied from the place it was lent from.
    fn take_held_operand(
        &mut self,
        ctx: &mut Context,
        held: &HeldOperand,
        ty: &Ty,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        match held {
            HeldOperand::Slot(slot) => self.move_out_held(ctx, *slot, ty, location),
            HeldOperand::Lent(place) => {
                let read = self.load_place(ctx, place, ty, (location, place.root))?;
                self.value_tys.insert(read, ty.clone());
                self.copy_read(ctx, read, ty, (location, None))
            }
        }
    }

    /// `value`, tested operand `tested` at its own type, converted to the
    /// result's type at `location`: a literal by its materialization, any
    /// other by its `@implicit` conversion ([`Self::convert_value`]).
    fn convert_tested(
        &mut self,
        ctx: &mut Context,
        tested: &TestedOperand<'_>,
        value: Value,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        match tested.conversion {
            Some(TestedConversion::Literal(target)) => {
                self.materialize(ctx, value, target, location)
            }
            Some(TestedConversion::Construct(conversion)) => {
                self.convert_value(ctx, conversion, value, location)
            }
            None => Ok(value),
        }
    }

    /// The arm `index` of `built` evaluating and yielding `right`.
    fn yield_right(
        &mut self,
        ctx: &mut Context,
        (built, index): (Ptr<Operation>, usize),
        right: &HirExpr,
    ) -> Result<(), EmitError> {
        self.in_region(ctx, (built, index), |this, ctx| {
            let value = this.value(ctx, right)?;
            this.flush_anchors(ctx)?;
            let yielded = new_op::<YieldOp>(ctx, Vec::new(), vec![value], 0).get_operation();
            this.terminate(ctx, yielded);
            Ok(())
        })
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

    /// The value of `arm` moved into result slot `slot`: a transfer as it
    /// moves, any other value held in a temporary slot of its own and moved
    /// out of it, running its type's `__moveinit__`; then stored into the
    /// slot, which takes the loans the value carries.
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
        self.store_into_slot(ctx, value, slot, (arm, &location))
    }

    /// `value`, an owned temporary of type `ty`, held in a slot of its own and
    /// moved out of it at `location`.
    fn move_out_of_temporary(
        &mut self,
        ctx: &mut Context,
        (value, ty): (Value, Option<&Ty>),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let Some(ty) = self.value_tys.get(&value).or(ty).cloned() else {
            return self.refuse("expr.untyped");
        };
        let slot = self.hold(ctx, value, &ty)?;
        self.move_out_held(ctx, slot, &ty, location)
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

    /// The value of operator operand `operand`: its ops into the setup's reads
    /// when it is a place the operator reads at its setup, a name of a local
    /// slot no reference reaches; else its forward out of a call-result slot,
    /// when it ends in one, into the setup's forwards.
    fn setup_operand(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
        setup: &mut CallSetup,
    ) -> Result<Value, EmitError> {
        self.store_walrus_root(ctx, operand)?;
        let before = self.block().deref(ctx).iter(ctx).count();
        let (value, start) = match self.setup_reference(operand, None) {
            Some(call) => self.awaiting_setup(call, |this| this.operator_operand(ctx, operand))?,
            None => (self.operator_operand(ctx, operand)?, AwaitedStart::Unbuilt),
        };
        match start {
            AwaitedStart::Head => setup.defer_after(self, ctx, None),
            AwaitedStart::After(after) => setup.defer_after(self, ctx, Some(after)),
            AwaitedStart::Unbuilt => {
                let read = self.setup_read(operand);
                setup.defer(self, ctx, before, read);
            }
        }
        Ok(value)
    }

    /// Whether operator operand `operand` is a place read at the operator's
    /// setup: a literal's materialization by its literal, any other by the
    /// name of a local slot no reference reaches. A name that denotes a
    /// parameter expression names no slot.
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
                CheckedOp::Named { .. } => return self.yields_destination(expression, node),
                CheckedOp::Identifier(..) => {
                    if self.denoted_name(node).is_some() {
                        return false;
                    }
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

    /// The truthiness test `operand` is, under the uses over it: the
    /// `__bool__` call it records, none for a scalar's, and its operand.
    fn truthiness_of<'e>(
        &self,
        operand: &'e HirExpr,
    ) -> Option<(Option<&'e CheckedTruthinessCall>, &'e HirExpr)>
    where
        'a: 'e,
    {
        match self.tables.expression(operand.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Truthy(call),
                ..
            }) => Some((call.as_deref(), operand.children.first()?)),
            Some(CheckedOp::Implicit { op, .. }) if op.is_use() => {
                self.truthiness_of(operand.children.first()?)
            }
            _ => None,
        }
    }

    /// The location of node `id`, else of `node`.
    fn location_at(&self, id: CheckedNodeId, node: &CheckedExpr) -> SourceSpan {
        self.tables
            .expression(id)
            .map_or_else(|| node.location(), CheckedExpr::location)
    }

    /// `value`, an owned value of type `ty`, stored into a slot of its own,
    /// typed at its binding. Returns the slot.
    pub fn hold(&mut self, ctx: &mut Context, value: Value, ty: &Ty) -> Result<VarId, EmitError> {
        let slot = self.synthetic_slot(ctx, ty)?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(handle),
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
        ty: &Ty,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let moved = self.fresh(location, Some(held));
        let constructor = use_constructor_member(UseMode::Move)
            .and_then(|member| self.declarations.struct_member(ty, member));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Move),
            constructor: optional_name(constructor),
        });
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = LoadConsumeOp::new(ctx, self.slot(held)?, access, handle).get_operation();
        self.define(ctx, op, &[moved]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok(value)
    }

    /// `value` stored into result slot `slot`, which takes the loans
    /// `expression`, whose value it is, carries, put on it at `location`.
    fn store_into_slot(
        &mut self,
        ctx: &mut Context,
        value: Value,
        slot: VarId,
        (expression, location): (&HirExpr, &SourceSpan),
    ) -> Result<(), EmitError> {
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Absent,
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, value, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        let loans = self.aggregate_borrows(expression)?;
        if !loans.is_empty() {
            self.establish_loans(ctx, slot, &loans, location)?;
            self.aggregate_loans.insert(slot, loans);
        }
        Ok(())
    }

    /// The `Bool` of scalar `value` at `location`, its `mojito.scalar_truth`.
    fn scalar_truth(
        &mut self,
        ctx: &mut Context,
        value: Value,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let result = self.fresh(location, None);
        let handle = import_type(ctx, &Ty::bool()).map_err(|error| self.failed(&error))?;
        let op = ScalarTruthOp::new(ctx, value, handle).get_operation();
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, Ty::bool());
        Ok(value)
    }

    /// Left operand `left` of `a and b` or `a or b`: the truthiness test it
    /// is, if any, and the tested operand under it, its conversion to the
    /// result's type (a literal's materialization or an `@implicit`
    /// conversion), and the value it tests at its own type, the conversion's
    /// source.
    fn tested_operand<'e>(&self, left: &'e HirExpr) -> TestedOperand<'e>
    where
        'a: 'e,
    {
        let (truthiness, operand) = match self.truthiness_of(left) {
            Some((call, operand)) => (
                Some(call.map_or(TruthTest::Scalar, TruthTest::BoolCall)),
                operand,
            ),
            None => (None, left),
        };
        let handled = self.handled(operand);
        let literal = match self.tables.expression(handled.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Materialize { target },
                ..
            }) => handled
                .children
                .first()
                .map(|literal| (TestedConversion::Literal(target), literal)),
            _ => None,
        };
        let (conversion, source) = match literal.or_else(|| {
            self.converted(operand)
                .map(|(conversion, source)| (TestedConversion::Construct(conversion), source))
        }) {
            Some((conversion, source)) => (Some(conversion), source),
            None => (None, operand),
        };
        TestedOperand {
            truthiness,
            conversion,
            operand,
            source,
        }
    }

    /// Whether `operand` reads by value under the uses over it: a `read` among
    /// them passes a register-passable value.
    fn reads_by_value(&self, operand: &HirExpr) -> bool {
        match self.tables.expression(operand.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit { op, .. }) => {
                matches!(
                    op,
                    ImplicitOp::Read {
                        by_address: false,
                        ..
                    }
                ) || operand
                    .children
                    .first()
                    .is_some_and(|inner| self.reads_by_value(inner))
            }
            _ => false,
        }
    }

    /// `expression` under the `read`s over it, which a value's
    /// evaluation does not take.
    fn unread<'e>(&self, expression: &'e HirExpr) -> &'e HirExpr {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Read { .. },
                ..
            }) => expression
                .children
                .first()
                .map_or(expression, |inner| self.unread(inner)),
            _ => expression,
        }
    }

    /// Link `index` of chain `chain` and every link after it, the left operand
    /// the previous link's middle `prev` (the first operand for the first
    /// link): each operand built as its dunder binds it, in source order, a
    /// place read at the link's setup; each adapted as the link's check froze;
    /// each the dunder takes by address passed as its place's reference, or a
    /// temporary's in a hidden slot; the link's interior invalidations, and a
    /// lent argument's; then the call of the dunder, a reflected link's on its
    /// right operand. A link before the last holds its right operand for the
    /// next ([`Self::chain_middle`]) and builds the `hlcf.if` the rest of the
    /// chain runs in, its result numbered after both arms.
    fn chain_link(
        &mut self,
        ctx: &mut Context,
        chain: &Chain<'_>,
        index: usize,
        prev: Option<ChainMiddle<'_>>,
    ) -> Result<Value, EmitError> {
        let location = chain.node.location();
        let (op, operand) = chain.rest[index];
        let link = &chain.links[index];
        let (Some(contract), Some(target)) = (link.call.as_deref(), link.target.as_deref()) else {
            return self.refuse("operator.compare_chain_builtin");
        };
        let reflected = link.reflected;
        let left_operand = index
            .checked_sub(1)
            .map_or(chain.first, |previous| chain.rest[previous].1);
        let sides = chain_link_sides(link, contract);
        let callee = self.method_callee(target)?;
        let lends_immutably = self.method_lends(&callee, contract, (1, false))?;
        let argument_ty = contract
            .arguments
            .first()
            .map(|argument| argument.parameter_ty.clone());
        let (left_parameter_ty, right_parameter_ty) = if reflected {
            (argument_ty, None)
        } else {
            (None, argument_ty)
        };
        // How each side is passed by address where nothing adapts it
        // first: an adapted side is addressed after its adaptation.
        let left_address = sides
            .left_by_address
            .as_ref()
            .filter(|_| link.left_adjustments.is_empty());
        let right_address = sides
            .right_by_address
            .as_ref()
            .filter(|_| link.right_adjustments.is_empty() || sides.right_lends);
        let role = |left: bool| ChainRole {
            contract,
            receiver: left != reflected,
            lends_immutably,
        };
        let mut setup = CallSetup::default();
        let left_lent = prev.is_none() && sides.left_lends;
        let left = match prev {
            None => {
                let binding = chain_link_binding(chain.links, 0, false);
                let address = if left_lent {
                    Some(&Mutability::Mutable)
                } else {
                    left_address
                };
                self.chain_side(ctx, &mut setup, (chain.first, binding), role(true), address)?
            }
            Some(ChainMiddle::Place(middle)) => {
                let binding = chain_operand_binding(chain.links, index - 1, false);
                let address = left_address;
                self.chain_side(ctx, &mut setup, (middle, binding), role(true), address)?
            }
            Some(ChainMiddle::Read(_, Some(place))) if left_address.is_some() => {
                let address = left_address.map(|wanted| (wanted.clone(), role(true)));
                self.chain_place(ctx, &place, address, &location)?
            }
            Some(ChainMiddle::Read(value, _)) => value,
            Some(ChainMiddle::Slot(slot, ty)) => {
                let address = left_address.map(|wanted| (wanted.clone(), role(true)));
                self.chain_place(ctx, &Place::root(slot, Some(ty)), address, &location)?
            }
            Some(ChainMiddle::Lent(place)) => {
                let address = left_address.map(|wanted| (wanted.clone(), role(true)));
                self.chain_place(ctx, &place, address, &location)?
            }
        };
        let binding = chain_operand_binding(chain.links, index, index + 1 == chain.rest.len());
        let right = self.chain_side(
            ctx,
            &mut setup,
            (operand, binding),
            role(false),
            right_address,
        )?;
        setup.close(self, ctx);
        let left = self.value_adjustments(
            ctx,
            &link.left_adjustments,
            left_parameter_ty.as_ref(),
            (left, &location),
        )?;
        let left = match sides.left_by_address.as_ref().filter(|_| !left_lent) {
            Some(mutability) => self.chain_address(ctx, left_operand, left, mutability)?.0,
            None => left,
        };
        let argument = if sides.right_lends {
            right
        } else {
            self.value_adjustments(
                ctx,
                &link.right_adjustments,
                right_parameter_ty.as_ref(),
                (right, &location),
            )?
        };
        let (right_value, held) = match sides
            .right_by_address
            .as_ref()
            .filter(|_| !sides.right_lends)
        {
            Some(mutability) => {
                let (address, slot) = self.chain_address(ctx, operand, argument, mutability)?;
                (address, slot.filter(|_| argument == right))
            }
            None => (argument, None),
        };
        // The place a middle its link lent or took by address lies at,
        // which the next link reads again.
        let lent = (sides.right_lends
            || (link.right_adjustments.is_empty()
                && sides.right_by_address.is_some()
                && held.is_none()))
        .then(|| self.value_places.get(&right_value).cloned())
        .flatten()
        .filter(|place| !place_holds_reference(place, self.ref_bindings.contains(&place.root)));
        let argument_lent = if reflected {
            sides.left_lends
        } else {
            sides.right_lends
        };
        let argument = if reflected { left_operand } else { operand };
        let invalidations = std::iter::once(CallInvalidation {
            facts: link.interior_invalidations.clone(),
            site: location.clone(),
        })
        .chain(
            argument_lent
                .then(|| self.evaluation_invalidation(argument))
                .flatten(),
        )
        .collect();
        let (receiver_value, argument_value) = if reflected && op.mirrored_comparison().is_some() {
            (right_value, left)
        } else {
            (left, right_value)
        };
        let result_ty = contract.result_ty.clone();
        let target = self.method_call_target(
            ctx,
            (contract, &link.instantiated_args),
            callee,
            (receiver_value, 1, None),
            &result_ty,
        )?;
        let dest = self.fresh(&location, None);
        let compared = self.call_op(
            ctx,
            target,
            vec![receiver_value, argument_value],
            (dest, result_ty.clone()),
            CallTail {
                invalidations,
                ..CallTail::default()
            },
        )?;
        if index + 1 == chain.rest.len() {
            return Ok(compared);
        }
        let middle = match held {
            Some((slot, ty)) => ChainMiddle::Slot(slot, ty),
            None => self.chain_middle(ctx, operand, right, (index == 0, lent))?,
        };
        let handle = import_type(ctx, &result_ty).map_err(|error| self.failed(&error))?;
        let built = IfOp::new(ctx, compared, vec![handle], 0).get_operation();
        self.in_region(ctx, (built, 0), |this, ctx| {
            let value = this.chain_link(ctx, chain, index + 1, Some(middle))?;
            this.flush_anchors(ctx)?;
            let yielded = new_op::<YieldOp>(ctx, Vec::new(), vec![value], 0).get_operation();
            this.terminate(ctx, yielded);
            Ok::<_, EmitError>(())
        })?;
        self.in_region(ctx, (built, 1), |this, ctx| {
            let yielded = new_op::<YieldOp>(ctx, Vec::new(), vec![compared], 0).get_operation();
            this.terminate(ctx, yielded);
        });
        let result = self.fresh(&location, None);
        self.define(ctx, built, &[result]);
        let value = built.deref(ctx).get_result(0);
        self.value_tys.insert(value, result_ty);
        Ok(value)
    }

    /// Chain operand `operand`, binding `binding`, as link `role` takes it
    /// into `setup`, its read at the link's setup, in source order, when it is
    /// a place read as a value: a receiver taken by address, unless a
    /// temporary middle, its place's reference or a temporary's, as a method's
    /// receiver is ([`Self::receiver`]), mutable when lent, after the handle
    /// of a reference result it reads; a lent argument its place's mutable
    /// reference where written; a place read in place, wanted by `address`,
    /// its reference; any other a call's operand ([`Self::call_operand`]), a
    /// temporary taken by address materialized after
    /// ([`Self::chain_address`]).
    fn chain_side(
        &mut self,
        ctx: &mut Context,
        setup: &mut CallSetup,
        (operand, binding): (&HirExpr, Option<OperandBinding>),
        role: ChainRole<'_>,
        address: Option<&Mutability>,
    ) -> Result<Value, EmitError> {
        let read = matches!(binding, Some(OperandBinding::Read { .. }));
        let temporary = self
            .tables
            .expression(self.tables.held(operand.node))
            .is_some_and(fresh_operand);
        let lent = address == Some(&Mutability::Mutable);
        if !lent
            && !read
            && let Some(transfer) = self.transfer_under_read(operand)
        {
            // A `^` middle moves out of its place, as an operator's operand
            // is taken, rather than lending the place a read argument's
            // `^` lends.
            return self.value(ctx, transfer);
        }
        if role.receiver && address.is_some() && (lent || read || !temporary) {
            self.store_walrus_root(ctx, operand)?;
            let tail = self.block().deref(ctx).get_tail();
            let before = self.block().deref(ctx).iter(ctx).count();
            let (value, start) = match self.setup_reference(operand, None) {
                Some(call) => self.awaiting_setup(call, |this| {
                    this.receiver(ctx, role.contract, operand, role.lends_immutably)
                })?,
                None => (
                    self.receiver(ctx, role.contract, operand, role.lends_immutably)?,
                    AwaitedStart::Unbuilt,
                ),
            };
            match start {
                AwaitedStart::Head => setup.defer_after(self, ctx, None),
                AwaitedStart::After(after) => setup.defer_after(self, ctx, Some(after)),
                AwaitedStart::Unbuilt if self.call_setup_read(operand) => {
                    setup.defer_after(self, ctx, tail);
                }
                AwaitedStart::Unbuilt => setup.defer(self, ctx, before, false),
            }
            return Ok(value);
        }
        if lent {
            // A middle the next link reads is lent under that read: the
            // argument is the place the check retains.
            let operand = self.retained_under_read(operand);
            return self.call_operand(ctx, setup, operand, binding);
        }
        let binding = match binding {
            Some(OperandBinding::Read { .. }) if address.is_some() => {
                Some(OperandBinding::Read { by_address: true })
            }
            None if address.is_some() && self.read_in_place(operand) => {
                Some(OperandBinding::Read { by_address: true })
            }
            binding => binding,
        };
        self.store_walrus_root(ctx, operand)?;
        let before = self.block().deref(ctx).iter(ctx).count();
        let value = self.call_operand(ctx, setup, operand, binding)?;
        if address.is_none() && (self.setup_read(operand) || self.call_setup_read(operand)) {
            setup.defer(self, ctx, before, true);
        }
        Ok(value)
    }

    /// `value`, chain operand `operand` a link takes by address as mutable as
    /// `mutability`: as it is when it is a reference already; a temporary held
    /// in a hidden `$mat_r<N>` slot and passed as the slot's reference
    /// ([`Self::materialize_in_slot`]), returned with the slot and its type,
    /// which a middle's next link reads; any other as it is.
    fn chain_address(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
        value: Value,
        mutability: &Mutability,
    ) -> Result<(Value, Option<(VarId, Ty)>), EmitError> {
        // A value defined outside the block being built is owned only as the
        // operand's node is.
        let local = matches!(
            value.defining_entity(),
            DefiningEntity::Op(op) if op.deref(ctx).get_parent_block() == Some(self.block())
        );
        let fresh = self
            .tables
            .expression(self.handled(operand).node)
            .is_some_and(|node| {
                fresh_operand(node) || matches!(node.op, CheckedOp::Transfer { .. })
            });
        let materializable = fresh || (local && self.materializable(ctx, operand, value));
        if *mutability == Mutability::Mutable
            || self
                .value_tys
                .get(&value)
                .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)))
            || !materializable
        {
            return Ok((value, None));
        }
        let Some(ty) = self.value_tys.get(&value).cloned().or_else(|| {
            self.tables
                .expression(self.tables.held(operand.node))
                .and_then(|node| node.ty.clone())
        }) else {
            return self.refuse("expr.untyped");
        };
        let reference = self.materialize_in_slot(ctx, operand, value, &ty)?;
        let slot = self.value_places.get(&reference).map(|place| place.root);
        Ok((reference, slot.map(|slot| (slot, ty))))
    }

    /// The read of chain middle `place` at the next link's setup, at
    /// `location`, or its reference as mutable as `address` wants when the
    /// link's dunder, in that role, takes it by address.
    fn chain_place(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        address: Option<(Mutability, ChainRole<'_>)>,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let Some(ty) = place.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        if let Some((mutability, role)) = address {
            if place_holds_reference(place, self.ref_bindings.contains(&place.root)) {
                return self.refuse("operator.compare_chain_reference");
            }
            let handle_ty = lent(
                self.place_handle_ty(place, mutability)?,
                role.receiver && role.lends_immutably,
            );
            return self.place_reference(ctx, place, &handle_ty, (location, place.root));
        }
        let value = self.load_place(ctx, place, &ty, (location, place.root))?;
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// What the next link reads of middle operand `operand`, which its link
    /// read as `value`: the place a link lent or addressed it at (`lent`),
    /// read again there ([`Self::lent_chain_middle`]); a later middle place
    /// where it lies, re-evaluated when a field chain; the first middle, when
    /// it owns droppable storage, an owned temporary in a hidden
    /// `$chain_middle_r<N>` slot, a place's copy read again from its place, or
    /// the temporary itself; any other middle its value.
    fn chain_middle<'e>(
        &mut self,
        ctx: &mut Context,
        operand: &'e HirExpr,
        value: Value,
        (first, lent): (bool, Option<Place>),
    ) -> Result<ChainMiddle<'e>, EmitError> {
        if let Some(place) = lent {
            return self.lent_chain_middle(ctx, operand, place, first);
        }
        let Some(node) = self.tables.expression(self.tables.held(operand.node)) else {
            return self.refuse("expr.unchecked");
        };
        let place = matches!(
            node.op,
            CheckedOp::Identifier(..)
                | CheckedOp::Member { .. }
                | CheckedOp::Index { .. }
                | CheckedOp::Variant {
                    op: VariantOp::Project { .. },
                    ..
                }
        ) && !fresh_operand(node);
        let read_place = self.value_places.get(&value).cloned();
        if place && !first {
            return Ok(if self.field_chain(operand) {
                ChainMiddle::Place(operand)
            } else {
                ChainMiddle::Read(value, read_place)
            });
        }
        let ty = self
            .value_tys
            .get(&value)
            .cloned()
            .or_else(|| node.ty.clone());
        let Some(ty) = ty.filter(mojito_dialect::move_lattice::owns_droppable_storage) else {
            return Ok(ChainMiddle::Read(value, read_place));
        };
        let location = node.location();
        let owned = if place {
            let copied_from = match &read_place {
                Some(source) => {
                    let reread = self.load_place(ctx, source, &ty, (&location, source.root))?;
                    self.value_tys.insert(reread, ty.clone());
                    reread
                }
                None => value,
            };
            self.copy_read(ctx, copied_from, &ty, (&location, None))?
        } else {
            value
        };
        Ok(ChainMiddle::Slot(
            self.chain_middle_slot(ctx, owned, &ty)?,
            ty,
        ))
    }

    /// What the next link reads of middle operand `operand`, which its link
    /// lent or addressed at `place`: a later middle stays where it lies,
    /// re-evaluated when a field chain; the first is read from `place` after
    /// the link and, when it owns droppable storage, copied into a hidden
    /// `$chain_middle_r<N>` slot.
    fn lent_chain_middle<'e>(
        &mut self,
        ctx: &mut Context,
        operand: &'e HirExpr,
        place: Place,
        first: bool,
    ) -> Result<ChainMiddle<'e>, EmitError> {
        if !first {
            return Ok(if self.field_chain(operand) {
                ChainMiddle::Place(operand)
            } else {
                ChainMiddle::Lent(place)
            });
        }
        let Some(ty) = place.ty.clone() else {
            return Ok(ChainMiddle::Lent(place));
        };
        let Some(location) = self
            .tables
            .expression(self.tables.held(operand.node))
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let reread = self.load_place(ctx, &place, &ty, (&location, place.root))?;
        self.value_tys.insert(reread, ty.clone());
        if !mojito_dialect::move_lattice::owns_droppable_storage(&ty) {
            return Ok(ChainMiddle::Read(reread, Some(place)));
        }
        let copied = self.copy_read(ctx, reread, &ty, (&location, None))?;
        Ok(ChainMiddle::Slot(
            self.chain_middle_slot(ctx, copied, &ty)?,
            ty,
        ))
    }

    /// The hidden `$chain_middle_r<N>` slot holding `owned`, register `N`,
    /// of type `ty`, a middle the next link reads.
    fn chain_middle_slot(
        &mut self,
        ctx: &mut Context,
        owned: Value,
        ty: &Ty,
    ) -> Result<VarId, EmitError> {
        let Some(reg) = self.value_regs.get(&owned).copied() else {
            return self.refuse("expr.unnumbered");
        };
        self.hidden_slot(ctx, owned, (&format!("$chain_middle_r{reg}"), ty))
    }

    /// The `^` transfer `operand` is under a `read` over it, if it is one.
    fn transfer_under_read<'e>(&self, operand: &'e HirExpr) -> Option<&'e HirExpr> {
        let inner = match self.tables.expression(operand.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Read { .. },
                ..
            }) => operand.children.first()?,
            _ => operand,
        };
        matches!(
            self.tables.expression(inner.node).map(|node| &node.op),
            Some(CheckedOp::Transfer { .. })
        )
        .then_some(inner)
    }

    /// The place `operand` retains under a `read` over it, else `operand`.
    fn retained_under_read<'e>(&self, operand: &'e HirExpr) -> &'e HirExpr {
        match (
            self.tables.expression(operand.node).map(|node| &node.op),
            operand.children.first(),
        ) {
            (
                Some(CheckedOp::Implicit {
                    op: ImplicitOp::Read { .. },
                    ..
                }),
                Some(inner),
            ) if matches!(
                self.tables.expression(inner.node).map(|node| &node.op),
                Some(CheckedOp::Implicit {
                    op: ImplicitOp::Retain,
                    ..
                })
            ) =>
            {
                inner
            }
            _ => operand,
        }
    }

    /// Whether `operand` is read in place, a place its consumer borrows.
    fn read_in_place(&self, operand: &HirExpr) -> bool {
        matches!(
            self.tables.expression(operand.node).map(|node| &node.op),
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Read { in_place: true, .. },
                ..
            })
        )
    }
}

/// The left operand of `a and b` or `a or b` as it is tested.
struct TestedOperand<'e> {
    /// The truthiness test the operand is, if any.
    truthiness: Option<TruthTest<'e>>,
    /// How the tested value converts to the result's type.
    conversion: Option<TestedConversion<'e>>,
    /// The operand under its truthiness test.
    operand: &'e HirExpr,
    /// The value tested, at its own type.
    source: &'e HirExpr,
}

/// Where a left operand of `and`/`or` read in memory lies while it is
/// tested.
enum HeldOperand {
    /// The slot of its own holding its owned value.
    Slot(VarId),
    /// The place it is copied from where the operator yields it.
    Lent(Place),
}

/// A left operand of `and`/`or` whose value the operator yields.
enum LeftOperand {
    Scalar(Value),
    /// A value of the type beside it, tested in memory.
    Held(HeldOperand, Ty),
}

/// How a truthiness test decides its operand's truth.
#[derive(Clone, Copy)]
enum TruthTest<'e> {
    /// A scalar's `mojito.scalar_truth`.
    Scalar,
    /// The operand's `__bool__` call.
    BoolCall(&'e CheckedTruthinessCall),
}

/// How a tested left operand converts to its `and`/`or`'s result type.
enum TestedConversion<'e> {
    /// A literal's materialization at its target.
    Literal(&'e Ty),
    /// An `@implicit` conversion.
    Construct(&'e ImplicitConstruct),
}

/// Where a value-result `and`/`or` tests its left operand: the left
/// operand's location, at which the held value is read and moved out, and
/// the tested source's, at which it is tested and converted.
struct TestLocations {
    left: SourceSpan,
    source: SourceSpan,
}

/// A chained comparison being built: its node, the dunders its links
/// call, its first operand, and each later operand with the operator
/// comparing it to the one before.
struct Chain<'e> {
    node: &'e CheckedExpr,
    links: &'e [CheckedCompareLink],
    first: &'e HirExpr,
    rest: Vec<(InfixOp, &'e HirExpr)>,
}

/// What a chained comparison's next link reads as its left operand.
enum ChainMiddle<'e> {
    /// The value the previous link read, with the place it read it from.
    Read(Value, Option<Place>),
    /// A named place (`x`, `x.f`) the next link reads where it lies.
    Place(&'e HirExpr),
    /// The hidden slot holding the first middle's owned temporary, of its
    /// type.
    Slot(VarId, Ty),
    /// The place a later middle lies at, which its link lent or addressed.
    Lent(Place),
}

/// How a chain link's dunder takes one of its operands: the dunder's
/// call, whether the operand is its receiver, and whether a reference
/// receiver is lent immutably ([`crate::methods::lent`]).
#[derive(Clone, Copy)]
struct ChainRole<'e> {
    contract: &'e CheckedCallContract,
    receiver: bool,
    lends_immutably: bool,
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
pub fn contracted(node: &CheckedExpr) -> bool {
    node.op
        .callee()
        .is_some_and(|callee| callee.contract.is_some())
}

/// Whether `node` evaluates to a fresh owned temporary, as a chained
/// comparison's operand: a call's result, an operator's, or a conditional
/// expression's ([`fresh_temporary`]), a display's, or a subscript's whose
/// getter returns by value.
fn fresh_operand(node: &CheckedExpr) -> bool {
    fresh_temporary(node)
        || matches!(
            node.op,
            CheckedOp::Address { .. }
                | CheckedOp::Variant {
                    result: Some(_),
                    ..
                }
                | CheckedOp::ListLit(..)
                | CheckedOp::BraceLit(..)
                | CheckedOp::TupleLit(..)
        )
        || (matches!(
            node.op,
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
        ) && node
            .op
            .selected_call()
            .is_some_and(|contract| contract.reference_result.is_none()))
}

/// The arms of `a and b` or `a or b`'s `hlcf.if` yielding `a` and
/// evaluating `b`: `and` evaluates `b` when `a` holds, in the then arm,
/// and `or` when it does not.
const fn short_circuit_arms(op: InfixOp) -> (usize, usize) {
    match op {
        InfixOp::And => (1, 0),
        _ => (0, 1),
    }
}

/// Whether `op` is a literal's materialization.
const fn is_materialize(op: &ImplicitOp) -> bool {
    matches!(op, ImplicitOp::Materialize { .. })
}
