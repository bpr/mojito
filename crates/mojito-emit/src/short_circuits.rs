//! `a and b` and `a or b`, the counterpart of upstream's `emitAndOr`
//! (`ExprNodes.cpp`): an `hlcf.if` on `a`'s truth, one arm yielding `a` and
//! the other evaluating and yielding `b` (`and` evaluates `b` when `a` holds).
//!
//! The left operand is written once. When the result is `Bool`, its value is
//! the test and what its arm yields. Otherwise it is tested at its own type,
//! where the class of its value leaves it ([`Held`]): a scalar in its
//! register, by its `mojito.scalar_truth`; a place, or what a reference a call
//! returned refers to, where it lies; and a temporary in a slot of its own.
//! Its `__bool__` borrows either of those. Its arm copies the place, or moves
//! the temporary out, and converts that to the result's type. A result that is
//! not register-passable is stored by each arm in a result slot instead.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::ast::InfixOp;
use mojito_checked::ast_type::AstType;
use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, CheckedTruthinessCall, ImplicitConstruct, ImplicitOp,
};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::declaration::ResultConvention;
use mojito_dialect::hlcf::ops::{IfOp, YieldOp, new_op};
use mojito_dialect::lit::application::known_count;
use mojito_dialect::place::Place;
use mojito_dialect::type_facts::casts_to_scalar;
use mojito_dialect::value::Const;

use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::operand_bindings::receiver_by_address;
use crate::pair_reads::{HeldRead, PairRead};
use crate::values::{AnyValue, MRValue, Uses};

impl<'a> Emitter<'a> {
    /// `a and b` or `a or b`, node `node`, its result numbered after both
    /// arms, or, when it is not register-passable, forwarded out of the slot
    /// each arm stores it in ([`Self::short_circuit_into_slot`]).
    pub fn short_circuit(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        op: InfixOp,
        (left, right): (&ExprTree, &ExprTree),
    ) -> Result<Value, EmitError> {
        let Some(checked_ty) = node.ty.as_ref() else {
            return self.refuse("expr.untyped");
        };
        let ty = checked_ty.0;
        if node.op.result() != Some(ResultConvention::Direct) {
            let slot = self.short_circuit_into_slot(ctx, node, op, (left, right))?;
            return self.forward_slot(ctx, slot, ty, (&node.location(), None));
        }
        let (yields_left, evaluates_right) = short_circuit_arms(op);
        let built = if let Some(read) = self.hold_pair_read(ctx, left)? {
            let cond = self.test_read(ctx, node, left, &read)?;
            let built = IfOp::new(ctx, cond, vec![ty], 0).get_operation();
            self.in_region(ctx, (built, yields_left), |this, ctx| {
                let (_, operand) = this.truthiness_of(left).unwrap_or((None, left));
                let taken = this.load_pair_read(ctx, PairRead::Held(read), |this, ctx| {
                    this.value(ctx, operand)
                })?;
                this.flush_anchors(ctx)?;
                this.yield_arm(ctx, vec![taken]);
                Ok::<_, EmitError>(())
            })?;
            built
        } else if checked_ty.is_bool(ctx) {
            let cond = self.value(ctx, left)?;
            let built = IfOp::new(ctx, cond, vec![ty], 0).get_operation();
            self.in_region(ctx, (built, yields_left), |this, ctx| {
                this.yield_arm(ctx, vec![cond]);
            });
            built
        } else {
            let tested = self.write_tested(ctx, node, left)?;
            let cond = self.test(ctx, &tested)?;
            let built = IfOp::new(ctx, cond, vec![ty], 0).get_operation();
            self.in_region(ctx, (built, yields_left), |this, ctx| {
                let taken = this.take_tested(ctx, &tested)?;
                this.yield_arm(ctx, vec![taken]);
                Ok::<_, EmitError>(())
            })?;
            built
        };
        self.in_region(ctx, (built, evaluates_right), |this, ctx| {
            let value = this.value(ctx, right)?;
            this.flush_anchors(ctx)?;
            this.yield_arm(ctx, vec![value]);
            Ok::<_, EmitError>(())
        })?;
        let result = self.fresh(&node.location(), None);
        self.define(ctx, built, &[result]);
        let value = built.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The result slot of `a and b` or `a or b`, node `node`, whose result is
    /// not register-passable: an `hlcf.if` with no results, whose arm
    /// evaluating `b` is built first, each arm storing its value there with
    /// the loans it carries ([`Self::move_into_slot`]).
    pub fn short_circuit_into_slot(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        op: InfixOp,
        (left, right): (&ExprTree, &ExprTree),
    ) -> Result<VarId, EmitError> {
        let Some(ty) = node.ty else {
            return self.refuse("expr.untyped");
        };
        let read = self.hold_pair_read(ctx, left)?;
        let (cond, yielded) = match read {
            Some(read) => {
                let cond = self.test_read(ctx, node, left, &read)?;
                (cond, Yielded::Read(read))
            }
            None => {
                let tested = self.write_tested(ctx, node, left)?;
                (self.test(ctx, &tested)?, Yielded::Tested(tested))
            }
        };
        let slot = self.synthetic_slot(ctx, ty.0)?;
        let built = IfOp::new(ctx, cond, Vec::new(), 0).get_operation();
        let (yields_left, evaluates_right) = short_circuit_arms(op);
        self.in_region(ctx, (built, evaluates_right), |this, ctx| {
            this.move_into_slot(ctx, right, slot)?;
            this.flush_anchors(ctx)?;
            this.yield_arm(ctx, Vec::new());
            Ok::<_, EmitError>(())
        })?;
        self.in_region(ctx, (built, yields_left), |this, ctx| {
            match yielded {
                Yielded::Read(read) => {
                    let (_, operand) = this.truthiness_of(left).unwrap_or((None, left));
                    this.load_pair_read(ctx, PairRead::Held(read), |this, ctx| {
                        this.move_into_slot(ctx, operand, slot)
                    })?;
                    this.flush_anchors(ctx)?;
                }
                Yielded::Tested(tested) => {
                    let taken = this.take_tested(ctx, &tested)?;
                    this.store_into_slot(ctx, taken, slot, (tested.operand, &tested.left))?;
                }
            }
            this.yield_arm(ctx, Vec::new());
            Ok::<_, EmitError>(())
        })?;
        self.define(ctx, built, &[]);
        Ok(slot)
    }

    /// The truthiness test `operand` is, under the uses over it: the
    /// `__bool__` call it records, none for a scalar's, and its operand.
    pub fn truthiness_of<'e>(
        &self,
        operand: &'e ExprTree,
    ) -> Option<(Option<&'e CheckedTruthinessCall>, &'e ExprTree)>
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

    /// The test of left operand `left` of `and`/`or` node `node`, the read `read`
    /// of an accessor pair: a load of its own, which the arm yielding the operand
    /// does not take.
    fn test_read(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        left: &ExprTree,
        read: &HeldRead<'_>,
    ) -> Result<Value, EmitError> {
        self.load_pair_read(ctx, PairRead::Held(read.clone()), |this, ctx| {
            let tested = this.write_tested(ctx, node, left)?;
            this.test(ctx, &tested)
        })
    }

    /// Left operand `left` of `and`/`or` node `node`, written at its own type:
    /// under its truthiness test and under its conversion to the result's type,
    /// held where the class of its value leaves it.
    fn write_tested<'e>(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        left: &'e ExprTree,
    ) -> Result<Tested<'e>, EmitError>
    where
        'a: 'e,
    {
        let (truthiness, operand) = self.truthiness_of(left).unwrap_or((None, left));
        let handled = self.handled(operand);
        let (conversion, source) = if let Some(CheckedOp::Implicit {
            op: ImplicitOp::Materialize { target },
            ..
        }) = self.tables.expression(handled.node).map(|node| &node.op)
            && let Some(literal) = handled.children.first()
        {
            (Some(TestedConversion::Literal(*target)), literal)
        } else if let Some((conversion, source)) = self.converted(operand) {
            (Some(TestedConversion::Construct(conversion)), source)
        } else {
            (None, operand)
        };
        let (held, ty) = self.hold_written(ctx, source)?;
        Ok(Tested {
            truthiness,
            conversion,
            operand,
            source,
            held,
            ty,
            left: self.location_at(left.node, node),
            at: self.location_at(self.tables.held(source.node), node),
        })
    }

    /// `source` emitted, and where its value is held until an arm takes it: a
    /// scalar in its register; a place, or what a reference it reads refers
    /// to, where it lies; any other value in a slot of its own.
    fn hold_written(
        &mut self,
        ctx: &mut Context,
        source: &ExprTree,
    ) -> Result<(Held, TypeHandle), EmitError> {
        let typed = self.node_ty(source.node);
        let in_memory = typed.filter(|ty| !casts_to_scalar(ctx, *ty));
        if let Some(ty) = in_memory {
            if self.takes_ops(source) {
                return Ok((Held::Lent(self.lvalue(ctx, source)?), ty));
            }
            if let Some(slot) = self.own_result_slot(ctx, source)? {
                return Ok((Held::Slot(slot), ty));
            }
        }
        let operand = if in_memory.is_some() && self.read_reference(source).is_some() {
            self.uncopied_reference(ctx, source)?
        } else {
            self.write_value(ctx, source)?
        };
        if let (Some(ty), Some(place)) = (in_memory, operand.value.borrowed_place()) {
            return Ok((Held::Lent(place.clone()), ty));
        }
        let owned = Uses {
            owned: matches!(operand.value, AnyValue::Memory(MRValue::Slot { .. })),
            ..Uses::default()
        };
        let value = self.load_written(ctx, source, operand, owned)?;
        let Some(ty) = self.value_or_node_ty(value, source.node) else {
            return self.refuse("expr.untyped");
        };
        Ok(if casts_to_scalar(ctx, ty) {
            (Held::Scalar(value), ty)
        } else {
            (Held::Slot(self.hold(ctx, value, ty)?), ty)
        })
    }

    /// The `Bool` test of `tested`: the truth a constant scalar has, any other
    /// scalar's `mojito.scalar_truth`, or the operand's `__bool__` call on what
    /// holds it, read by value when the check proved the operand
    /// register-passable, else borrowed.
    fn test(&mut self, ctx: &mut Context, tested: &Tested<'_>) -> Result<Value, EmitError> {
        let place = match &tested.held {
            Held::Scalar(value) => {
                let Some(truth) = self.constant_truth(ctx, tested.source) else {
                    return Ok(self.scalar_truth(ctx, *value, &tested.left));
                };
                let ty = (Some(AstType::bool(ctx).0), None);
                return self.constant_at(ctx, &tested.left, ty, &Const::Bool(truth));
            }
            Held::Slot(slot) => Place::root(*slot, Some(tested.ty)),
            Held::Lent(place) => place.clone(),
        };
        let (Some(truthiness), Some(node)) = (
            tested.truthiness,
            self.tables.expression(tested.operand.node),
        ) else {
            return self.refuse("truthy.non_scalar");
        };
        let callee = self.method_callee(&truthiness.call.target)?;
        let wanted = receiver_by_address(&truthiness.call, self.passes_by_value(tested.operand));
        let receiver = self.receiver_of_place(ctx, &place, (&tested.left, node), wanted)?;
        self.bool_call_on(ctx, truthiness, (callee, receiver), &tested.at)
    }

    /// The value of `tested` its arm yields, at the result's type: a place's
    /// copy, or the temporary moved out of its slot, then a literal's
    /// materialization, or the `@implicit` conversion over it.
    fn take_tested(&mut self, ctx: &mut Context, tested: &Tested<'_>) -> Result<Value, EmitError> {
        let (ty, location) = (tested.ty, &tested.left);
        let value = match &tested.held {
            Held::Scalar(value) => *value,
            Held::Slot(slot) => self.move_out_held(ctx, *slot, ty, location)?,
            Held::Lent(place) => {
                let read = self.load_place(ctx, place, ty, (location, place.root))?;
                self.value_tys.insert(read, ty);
                self.copy_read(ctx, read, ty, (location, None))?
            }
        };
        match tested.conversion {
            Some(TestedConversion::Literal(target)) => {
                self.materialize(ctx, value, target.0, &tested.at)
            }
            Some(TestedConversion::Construct(conversion)) => {
                self.convert_value(ctx, conversion, value, &tested.at)
            }
            None => Ok(value),
        }
    }

    /// The truth of `source` when it is a numeric constant.
    fn constant_truth(&self, ctx: &Context, source: &ExprTree) -> Option<bool> {
        let node = self.tables.expression(self.held(source).node)?;
        match &node.op {
            CheckedOp::Int(value) => Some(!value.is_zero()),
            CheckedOp::Float(value) => Some(!value.is_zero()),
            CheckedOp::ParamConstant { value, .. } => {
                known_count(ctx, value.key()).map(|value| value != 0)
            }
            CheckedOp::Implicit {
                op: ImplicitOp::Materialize { .. },
                ..
            } => self.constant_truth(ctx, source.children.first()?),
            // An operator over literals folds into its type (`c - 3` of a
            // `comptime c = 3` is an `IntLiteral[0]`).
            _ => (node.ty?.int_literal_value(ctx)).map(|value| !value.is_zero()),
        }
    }

    /// The end of an arm yielding `values`.
    fn yield_arm(&self, ctx: &mut Context, values: Vec<Value>) {
        let yielded: Ptr<Operation> = new_op::<YieldOp>(ctx, Vec::new(), values, 0).get_operation();
        self.terminate(ctx, yielded);
    }

    /// The location of node `id`, else of `node`.
    fn location_at(&self, id: CheckedNodeId, node: &CheckedExpr) -> SourceSpan {
        self.tables
            .expression(id)
            .map_or_else(|| node.location(), CheckedExpr::location)
    }
}

/// The left operand of an `and` or `or` whose value the operator yields.
struct Tested<'e> {
    /// The `__bool__` call that tests it, none for a scalar's test.
    truthiness: Option<&'e CheckedTruthinessCall>,
    /// How it converts to the result's type.
    conversion: Option<TestedConversion<'e>>,
    /// The operand under its truthiness test.
    operand: &'e ExprTree,
    /// The value tested, at its own type `ty`, which the conversion takes.
    source: &'e ExprTree,
    held: Held,
    ty: TypeHandle,
    /// The left operand's location, at which it is read and moved out.
    left: SourceSpan,
    /// The source's location, at which it is tested and converted.
    at: SourceSpan,
}

/// What the arm yielding the left operand takes it from.
enum Yielded<'e> {
    /// Another load of an accessor pair.
    Read(HeldRead<'e>),
    Tested(Tested<'e>),
}

/// Where a left operand is held until its arm takes it.
enum Held {
    Scalar(Value),
    /// The slot of its own holding an owned value.
    Slot(VarId),
    /// The place its arm copies.
    Lent(Place),
}

/// How a tested left operand converts to its operator's result type.
enum TestedConversion<'e> {
    /// A literal's materialization at its target.
    Literal(AstType),
    /// An `@implicit` conversion.
    Construct(&'e ImplicitConstruct),
}

/// The arms of short-circuit `op` yielding its left operand and evaluating its
/// right one.
const fn short_circuit_arms(op: InfixOp) -> (usize, usize) {
    match op {
        InfixOp::And => (1, 0),
        _ => (0, 1),
    }
}
