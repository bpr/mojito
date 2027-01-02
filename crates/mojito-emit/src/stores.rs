//! Stores through an accessor's reference or an in-place dunder, the
//! counterpart of upstream's `emitAugAssign`.

use mojito_checked::ast_type::AstType;
use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use crate::expr_tree::ExprTree;
use crate::operand_bindings::OperandBinding;
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallContract, CheckedExpr, CheckedOp, CheckedParamArg,
    CheckedSubscriptLValue, CheckedSubscriptStore, ImplicitOp,
};
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::param::order::same_type;
use mojito_dialect::lit::type_decl_info::is_trivially_register_passable_leaf;
use mojito_dialect::lit::types::{OriginMutSlot, RefType};
use mojito_dialect::lit::var::RefLoadOp;
use mojito_dialect::mojito::lifecycle::PointerDestroyOp;
use mojito_dialect::mojito::slot::referent;
use mojito_dialect::place::Place;
use mojito_dialect::types::isa;
use mojito_dialect::value::Const;

use crate::calls::{CallInvalidation, CallTail, binding, child, raise_conversion};
use crate::dlvalues::StoredElement;
use crate::emitter::{EmitError, Emitter};
use crate::subscripts::{AccessorCall, ResultRegister};
use crate::walruses::Stored;

/// The store plan of subscript `node` when it designates an element by a
/// compile-time index (`t[0]` of a `Tuple`) through its getter's
/// reference, a place a store writes and an in-place dunder updates where it
/// lies.
pub fn element_store(node: &CheckedExpr) -> Option<&CheckedSubscriptStore> {
    let CheckedOp::Index {
        index: CheckedParamArg::Attribute { .. },
        ..
    } = &node.op
    else {
        return None;
    };
    match node.op.subscript_lvalue() {
        Some(CheckedSubscriptLValue::Store(plan)) if plan.setter.is_none() => Some(plan),
        _ => None,
    }
}

impl Emitter<'_> {
    /// The augmented assignment `place OP= value`, its in-place dunder
    /// `inplace` when the check selected one.
    pub fn augmented_assignment(
        &mut self,
        ctx: &mut Context,
        place: &ExprTree,
        inplace: Option<&CheckedCallContract>,
        value: &ExprTree,
    ) -> Result<(), EmitError> {
        let (core, borrow) = self.used(place, "aug")?;
        let Some(core_node) = self.tables.expression(core.node) else {
            return self.refuse("expr.unchecked");
        };
        let Some(contract) = inplace else {
            return self.refuse("aug.native");
        };
        if self.is_dynamic(core) {
            return self.augmented_dlvalue(ctx, (core, core_node), contract, value);
        }
        match core_node.op.subscript_lvalue() {
            Some(CheckedSubscriptLValue::Store(plan)) if element_store(core_node).is_some() => {
                let held =
                    self.element_place(ctx, (core, core_node), plan, borrow == Some(true))?;
                let wanted = contract
                    .receiver_requires_place
                    .then_some(OriginMutSlot::Known(true));
                let location = core_node.location();
                let receiver =
                    self.receiver_of_place(ctx, &held, (&location, core_node), wanted)?;
                let operand = self.in_place_operand(ctx, contract, value)?;
                let stored = self.core_invalidation(place);
                self.in_place_dunder(ctx, core_node, (receiver, contract), operand, stored)
            }
            None => {
                let receiver = self.in_place_receiver(ctx, contract, self.unborrowed(place))?;
                let operand = self.in_place_operand(ctx, contract, value)?;
                let stored = self.core_invalidation(place);
                self.in_place_dunder(ctx, core_node, (receiver, contract), operand, stored)
            }
            Some(CheckedSubscriptLValue::Store(plan)) => {
                self.augmented_reference(ctx, (core, core_node), (plan, contract), value)
            }
            Some(CheckedSubscriptLValue::WriteBack(_) | CheckedSubscriptLValue::Set { .. }) => {
                self.refuse("aug.subscript")
            }
        }
    }

    /// The store of `value` into subscript `target`, whose core is `node`,
    /// through its getter's mutable reference.
    pub fn subscript_store(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        value: &ExprTree,
    ) -> Result<Stored, EmitError> {
        let Some(CheckedSubscriptLValue::Store(plan)) = node.op.subscript_lvalue() else {
            return self.refuse("store.setter");
        };
        let place = self.getter_place(ctx, (target, node), plan)?;
        let src = self.value(ctx, value)?;
        self.store_into(ctx, &place, src)?;
        self.interior_invalidations(ctx, target)?;
        Ok(Stored::Place(place))
    }

    /// Destroy the `element` the reference `handle` addresses before a store
    /// at `location` writes through it: nothing for a trivially
    /// register-passable element, else the `mojito.pointer_destroy` at index
    /// 0, naming the element's destructor.
    pub fn destroy_pointee(
        &mut self,
        ctx: &mut Context,
        handle: Value,
        element: TypeHandle,
        location: &SourceSpan,
    ) -> Result<(), EmitError> {
        if is_trivially_register_passable_leaf(ctx, element) {
            return Ok(());
        }
        let zero = Const::Int(0);
        let zero_ty = AstType::int(ctx).0;
        let index = self.constant_at(ctx, location, (Some(zero_ty), None), &zero)?;
        let member = self
            .struct_member(ctx, element, "__deinit__")
            .map(|destructor| self.applied_symbol(ctx, destructor, Vec::new()))
            .transpose()?;
        let none = AstType::none(ctx).0;
        let dest = self.fresh(location, None);
        let op = PointerDestroyOp::new(ctx, handle, index, element, none, member).get_operation();
        self.define(ctx, op, &[dest]);
        Ok(())
    }

    /// The place of the element compile-time-indexed subscript `target`, whose
    /// core is `node`, designates: the handle its getter in `plan` returns,
    /// held in its hidden `$call_ref_r<N>` slot with the loans of a place
    /// `written` through when the store writes it.
    pub fn element_place(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        plan: &CheckedSubscriptStore,
        written: bool,
    ) -> Result<Place, EmitError> {
        let Some(reference) = node
            .op
            .selected_call()
            .and_then(|contract| contract.reference_result.clone())
            .or_else(|| plan.getter.reference_result.clone())
        else {
            return self.refuse("aug.subscript_reference");
        };
        let handle = self.reference_handle(ctx, target, &reference)?;
        let reference = match self.held_reference_ty(ctx, handle) {
            Some(held) => held,
            None => reference.handle(ctx),
        };
        self.held_reference_place(ctx, (target, node), (reference, handle), written)
    }

    /// The value `value` a store through setter `contract` of subscript `node`
    /// passes as the argument `source`, built outside the setter's setup: the
    /// call operand its binding takes, an `@implicit` conversion's result
    /// passed by address where the setter reads it so, else the conversion's
    /// result as an argument no binding reads, materialized at the element's
    /// type. A converted value the setter adapts further, or one no implicit
    /// construction converts, is refused (`store.converted_value`).
    pub fn setter_value(
        &mut self,
        ctx: &mut Context,
        (node, contract): (&CheckedExpr, &CheckedCallContract),
        source: CheckedCallArgumentSource,
        value: &ExprTree,
    ) -> Result<Value, EmitError> {
        let bound = binding(node, source);
        let by_address = bound == Some(OperandBinding::Read { by_address: true });
        let stored = if self.converts(value) {
            let adapted = contract
                .boundary
                .arguments
                .iter()
                .any(|argument| argument.source == source && !argument.adjustments.is_empty());
            let constructs = self.tables.expression(value.node).is_some_and(|node| {
                matches!(
                    node.op,
                    CheckedOp::Implicit {
                        op: ImplicitOp::Construct(_),
                        ..
                    }
                )
            });
            if adapted || !constructs {
                return self.refuse("store.converted_value");
            }
            if by_address {
                self.addressed_temporary(ctx, value, bound)
            } else {
                self.passed_operand(ctx, value, None)
            }
        } else {
            self.passed_operand(ctx, value, bound)
        };
        let stored = stored?;
        if let Some(ty) = &node.ty {
            let at = self
                .tables
                .expression(value.node)
                .map_or_else(|| node.location(), CheckedExpr::location);
            return self.materialize_at(ctx, stored, ty.0, &at);
        }
        Ok(stored)
    }

    /// The receiver `receiver` the in-place dunder `contract` updates.
    fn in_place_receiver(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        receiver: &ExprTree,
    ) -> Result<Value, EmitError> {
        let target = self.method_callee(&contract.target)?;
        let lends = self.method_lends(&target, contract, (1, false))?;
        self.receiver(ctx, contract, receiver, lends)
    }

    /// The right-hand side `value` of an augmented assignment as the argument
    /// of its in-place dunder `contract`: a view temporary anchors its
    /// borrowed source through the call.
    fn in_place_operand(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        value: &ExprTree,
    ) -> Result<Value, EmitError> {
        let binding =
            OperandBinding::of_argument(contract, CheckedCallArgumentSource::Positional(0));
        let anchors = std::mem::replace(&mut self.anchors_allowed, true);
        let operand = self.passed_operand(ctx, value, binding);
        self.anchors_allowed = anchors;
        operand
    }

    /// The call of in-place dunder `contract` at `site` on `receiver` with
    /// `operand`, its built right-hand side, its error converted as the
    /// site's: it makes the interior invalidations of the place it stores to,
    /// `stored`, and its boundary's.
    fn in_place_dunder(
        &mut self,
        ctx: &mut Context,
        site: &CheckedExpr,
        (receiver, contract): (Value, &CheckedCallContract),
        operand: Value,
        stored: Option<CallInvalidation>,
    ) -> Result<(), EmitError> {
        let location = site.location();
        let conversion = contract.raise_conversion.as_deref().cloned();
        let target = self.method_callee(&contract.target)?;
        let ty = contract.result_ty;
        let call_target = self.method_call_target(
            ctx,
            (contract, &contract.instantiated_args),
            target,
            (receiver, 1, None),
            ty.0,
        )?;
        let dest = self.fresh(&location, None);
        let edge = self.raise_edge(
            ctx,
            (contract.raises.map(TypeHandle::from), conversion.as_ref()),
            &location,
        )?;
        self.call_op(
            ctx,
            call_target,
            vec![receiver, operand],
            (dest, ty.0),
            CallTail {
                invalidations: stored
                    .into_iter()
                    .chain(Self::call_boundary(contract, &location))
                    .collect(),
                edge: edge.as_ref(),
                ..CallTail::default()
            },
        )?;
        Ok(())
    }

    /// The augmented store into subscript `target`, whose core is `node`,
    /// through its getter's mutable reference: the getter's handle, read down
    /// to the element's reference and held in its hidden `$call_ref_r<N>`
    /// slot, then the dunder `inplace` on the referent through that slot, its
    /// right-hand side built after the lvalue.
    fn augmented_reference(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        (plan, inplace): (&CheckedSubscriptStore, &CheckedCallContract),
        value: &ExprTree,
    ) -> Result<(), EmitError> {
        let location = node.location();
        let place = self.getter_place(ctx, (target, node), plan)?;
        let wanted = inplace
            .receiver_requires_place
            .then_some(OriginMutSlot::Known(true));
        let receiver = self.receiver_of_place(ctx, &place, (&location, node), wanted)?;
        let operand = self.in_place_operand(ctx, inplace, value)?;
        let stored = self.core_invalidation(target);
        self.in_place_dunder(ctx, node, (receiver, inplace), operand, stored)
    }

    /// The augmented store into `target`, whose core is `node`, an lvalue its
    /// setter stores: the target formed, its right-hand side, the target loaded,
    /// the dunder `inplace` on what it was loaded into, and the store back.
    fn augmented_dlvalue(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        inplace: &CheckedCallContract,
        value: &ExprTree,
    ) -> Result<(), EmitError> {
        let mut lvalue = self.dlvalue(ctx, target)?;
        let operand = self.in_place_operand(ctx, inplace, value)?;
        let loaded = self.load_dlvalue(ctx, &mut lvalue)?;
        let wanted = inplace
            .receiver_requires_place
            .then_some(OriginMutSlot::Known(true));
        let receiver = self.receiver_of_place(ctx, &loaded, (&node.location(), node), wanted)?;
        self.in_place_dunder(ctx, node, (receiver, inplace), operand, None)?;
        self.store_dlvalue(ctx, &mut lvalue, StoredElement::Loaded(&loaded))
    }

    /// `expression` under the borrows over it.
    fn unborrowed<'e>(&self, expression: &'e ExprTree) -> &'e ExprTree {
        let mut expression = expression;
        while let Some(operand) = expression.children.first().filter(|_| {
            self.tables.expression(expression.node).is_some_and(|node| {
                matches!(
                    node.op,
                    CheckedOp::Implicit {
                        op: ImplicitOp::Borrow { .. },
                        ..
                    }
                )
            })
        }) {
            expression = operand;
        }
        expression
    }

    /// The type of `handle`, when it is recorded and a reference.
    fn held_reference_ty(&self, ctx: &Context, handle: Value) -> Option<TypeHandle> {
        self.value_tys
            .get(&handle)
            .copied()
            .filter(|ty| isa::<RefType>(ctx, *ty))
    }

    /// The place subscript `target`, whose core is `node`, stores through: the
    /// reference its getter returns, read down to the element's and held in its
    /// hidden `$call_ref_r<N>` slot.
    fn getter_place(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        plan: &CheckedSubscriptStore,
    ) -> Result<Place, EmitError> {
        let handle = self.store_getter(ctx, (target, node), &plan.getter)?;
        let handle = self.peel_handle(ctx, handle, plan.operand_ty.0, &node.location());
        let held = self.held_reference_ty(ctx, handle);
        let declared = plan.getter.reference_result.as_ref();
        let declared = declared.map(|reference| reference.handle(ctx));
        let Some(reference) = held.or(declared) else {
            return self.refuse("store.reference");
        };
        self.held_reference_place(ctx, (target, node), (reference, handle), true)
    }

    /// `handle` read through each reference it holds until it is a reference
    /// to `target`, each read at `location`.
    fn peel_handle(
        &mut self,
        ctx: &mut Context,
        mut handle: Value,
        target: TypeHandle,
        location: &SourceSpan,
    ) -> Value {
        while let Some(inner) = self
            .value_tys
            .get(&handle)
            .and_then(|outer| referent(ctx, *outer))
        {
            if same_type(ctx, inner, target) || !isa::<RefType>(ctx, inner) {
                break;
            }
            let read = self.fresh(location, None);
            let op = RefLoadOp::new(ctx, handle, None, inner).get_operation();
            self.define(ctx, op, &[read]);
            handle = op.deref(ctx).get_result(0);
            self.value_tys.insert(handle, inner);
        }
        handle
    }

    /// The call of `getter`, the accessor a store into subscript `target`,
    /// whose core is `node`, reads its place through: the receiver and
    /// the indexes, taken as a method call's operands are; the getter's boundary
    /// invalidations; then its call, its result typed as the getter returns
    /// it.
    fn store_getter(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        getter: &CheckedCallContract,
    ) -> Result<Value, EmitError> {
        let (object, indexes, sources) = self.subscript_operands(node)?;
        let Some(receiver) = child(target, object) else {
            return self.refuse("call.operand");
        };
        let shape = self.accessor_shape(ctx, target, (node, getter), &sources)?;
        let lends = self.accessor_lends(&shape, getter)?;
        let mut arguments = vec![self.write_receiver(ctx, getter, receiver, lends)?];
        for (index, source) in indexes.iter().zip(&sources) {
            let Some(operand) = child(target, *index) else {
                return self.refuse("call.operand");
            };
            let binding = OperandBinding::of_argument(getter, *source);
            arguments.push(self.write_argument(ctx, operand, binding)?);
        }
        let (receiver, written, write_backs) = self.accessor_operands(ctx, arguments, &shape)?;
        let call = AccessorCall {
            contract: getter,
            shape,
            receiver,
            written,
            conversion: raise_conversion(node),
            write_backs,
        };
        let location = node.location();
        self.accessor(
            ctx,
            node,
            call,
            (ResultRegister::Fresh, getter.result_ty.0),
            Self::call_boundary(getter, &location),
        )
    }

    /// The operand at `place` read again at `location` once an accessor may
    /// have written it: a `ref` binding's referent through the reference its
    /// slot holds ([`Self::referent`]), any other place's load.
    pub fn reload(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let (Some(slot_ty), Some(ty)) = (place.ty, self.place_value_ty(ctx, place)) else {
            return self.refuse("expr.untyped");
        };
        let value = if self.holds_reference(ctx, place) {
            self.referent(ctx, place.root, (slot_ty, ty), location)?
        } else {
            self.load_place(ctx, place, ty, (location, place.root))?
        };
        self.value_tys.insert(value, ty);
        Ok(value)
    }
}
