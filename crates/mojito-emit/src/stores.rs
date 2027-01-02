//! Stores through an accessor or an in-place dunder, the counterpart of
//! upstream's `emitAugAssign` and `SubscriptDLValue::emitStore`.

use mojito_checked::ast_type::AstType;
use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use crate::expr_tree::ExprTree;
use crate::operand_bindings::OperandBinding;
use mojito_ast::ast::ArgConvention;
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallContract, CheckedCallValueAdjustment, CheckedExpr,
    CheckedNodeId, CheckedOp, CheckedParamArg, CheckedSubscriptLValue, CheckedSubscriptStore,
    ImplicitOp,
};
use mojito_common::token::SourceSpan;
use mojito_dialect::call_bindings::addressed_operand;
use mojito_dialect::kgen::param::order::same_type;
use mojito_dialect::lit::type_decl_info::is_trivially_register_passable_leaf;
use mojito_dialect::lit::types::{OriginMutSlot, RefType};
use mojito_dialect::lit::var::{RefLoadOp, RefStoreOp};
use mojito_dialect::mojito::lifecycle::PointerDestroyOp;
use mojito_dialect::mojito::slot::referent;
use mojito_dialect::place::Place;
use mojito_dialect::type_facts::{literal_materializes_to, owns_droppable_storage};
use mojito_dialect::types::isa;
use mojito_dialect::value::Const;

use crate::calls::{CallInvalidation, CallTail, binding, child, raise_conversion};
use crate::collectors::Element;
use crate::emitter::{EmitError, Emitter};
use crate::places::read_origin;
use crate::subscripts::{AccessorCall, AccessorEdge, AccessorShape, ResultRegister, Written};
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

/// A subscript store's setter, opened ([`Emitter::open_setter`]) and not
/// yet called: the subscript `target`, whose core is `node`, its receiver
/// and index nodes, the source the setter takes its value as, and the call
/// over the receiver and the indexes.
pub struct OpenSetter<'e, 'n> {
    target: &'e ExprTree,
    node: &'n CheckedExpr,
    object: &'e ExprTree,
    indexes: Vec<CheckedNodeId>,
    value_source: CheckedCallArgumentSource,
    call: AccessorCall<'n>,
}

/// A subscript a value getter loads and a setter stores, as upstream's
/// `SubscriptDLValue` holds it ([`Emitter::subscript_dlvalue`]): the
/// receiver and each index, by its node and the source it serves, evaluated
/// once for both accessors, and the place the receiver was read from.
pub struct SubscriptDLValue {
    receiver: Value,
    place: Option<Place>,
    indexes: Vec<(CheckedNodeId, CheckedCallArgumentSource, Held)>,
}

impl SubscriptDLValue {
    /// The sources its indexes serve.
    fn sources(&self) -> Vec<CheckedCallArgumentSource> {
        self.indexes.iter().map(|(_, source, _)| *source).collect()
    }
}

impl<'a> Emitter<'a> {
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
            Some(CheckedSubscriptLValue::Store(plan)) => match plan.setter.as_ref() {
                None => self.augmented_reference(ctx, (core, core_node), (plan, contract), value),
                Some(setter) => {
                    self.augmented_setter(ctx, (core, core_node), (plan, setter, contract), value)
                }
            },
            Some(CheckedSubscriptLValue::WriteBack(_)) => self.refuse("aug.write_back"),
            Some(CheckedSubscriptLValue::Set { .. }) => self.refuse("aug.subscript"),
        }
    }

    /// The store of `value` into subscript `target`, whose core is `node`.
    pub fn subscript_store(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        value: &ExprTree,
    ) -> Result<Stored, EmitError> {
        match node.op.subscript_lvalue() {
            Some(CheckedSubscriptLValue::Store(plan)) if plan.setter.is_none() => {
                let handle = self.store_getter(ctx, (target, node), &plan.getter, false)?;
                let handle = self.peel_handle(ctx, handle, plan.operand_ty.0, &node.location());
                self.write_through(ctx, (target, node), handle, (value, plan.operand_ty.0))?;
                Ok(Stored::Reference(handle))
            }
            Some(CheckedSubscriptLValue::Set { .. }) => {
                self.setter_store(ctx, (target, node), value)?;
                Ok(Stored::NoPlace)
            }
            _ => self.refuse("store.setter"),
        }
    }

    /// Open the setter subscript `target`, whose core is `node`, stores
    /// through: the receiver and the indexes at the setter's setup, then what
    /// `between` evaluates over the setter's contract and the source its value
    /// is passed as (a plain store's value; nothing for a destructured leaf,
    /// whose value comes after every destination), then the setter's raise
    /// flag.
    pub fn open_setter<'e, 'n, R>(
        &mut self,
        ctx: &mut Context,
        (target, node): (&'e ExprTree, &'n CheckedExpr),
        between: impl FnOnce(
            &mut Self,
            &mut Context,
            &'n CheckedCallContract,
            CheckedCallArgumentSource,
        ) -> Result<R, EmitError>,
    ) -> Result<(OpenSetter<'e, 'n>, R), EmitError>
    where
        'a: 'n,
    {
        let Some(contract) = node.op.selected_call() else {
            return self.refuse("store.setter_unselected");
        };
        let (object, indexes, sources) = self.subscript_operands(node)?;
        let Some(object) = child(target, object) else {
            return self.refuse("call.operand");
        };
        self.refuse_call_shapes(node, None)?;
        let (sources, value_source) = with_stored_value(sources);
        let shape = self.accessor_shape(ctx, target, (node, contract), &sources)?;
        let lends = self.accessor_lends(&shape, contract)?;
        let mut arguments = vec![self.write_receiver(ctx, contract, object, lends)?];
        for (index, source) in indexes.iter().zip(&sources) {
            let Some(operand) = child(target, *index) else {
                return self.refuse("call.operand");
            };
            arguments.push(self.write_argument(ctx, operand, binding(node, *source))?);
        }
        let evaluated = between(self, ctx, contract, value_source)?;
        let (receiver, written) = self.accessor_operands(ctx, arguments, &shape)?;
        let edge = self.raise_edge(
            ctx,
            (
                contract.raises.map(TypeHandle::from),
                raise_conversion(node),
            ),
            &node.location(),
        )?;
        let setter = OpenSetter {
            target,
            node,
            object,
            indexes,
            value_source,
            call: AccessorCall {
                contract,
                shape,
                receiver,
                written,
                edge: AccessorEdge::Opened(edge.map(Box::new)),
            },
        };
        Ok((setter, evaluated))
    }

    /// Store the destructured `value` through the open `setter`: its
    /// receiver read again or addressed afresh, since an earlier leaf's
    /// setter may have rebound it, the value as the setter takes it
    /// ([`Self::augmented_setter_value`]), and the setter's call.
    pub fn set_element(
        &mut self,
        ctx: &mut Context,
        mut setter: OpenSetter<'_, '_>,
        value: Value,
    ) -> Result<(), EmitError> {
        let contract = setter.call.contract;
        let opened = setter.call.receiver;
        let place = self.value_places.get(&opened).cloned();
        setter.call.receiver =
            self.setter_receiver(ctx, contract, setter.object, (opened, place.as_ref()), true)?;
        let stored = self.augmented_setter_value(
            ctx,
            setter.node,
            (contract, setter.value_source),
            StoredElement::Value(value),
        )?;
        self.close_setter(ctx, setter, (stored, None))
    }

    /// The lvalue subscript `target`, whose core is `node`, forms over its
    /// value `getter` and `setter`, as upstream forms a `SubscriptDLValue`:
    /// the receiver as the getter takes it, then each raw index, each
    /// evaluated once for both accessors. An index either accessor's
    /// collector gathers is held where both can read it
    /// ([`Self::raw_indexes`]), since a collector takes an element's address.
    pub fn subscript_dlvalue(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        (getter, setter): (&CheckedCallContract, &CheckedCallContract),
    ) -> Result<SubscriptDLValue, EmitError> {
        let (object, indexes, sources) = self.subscript_operands(node)?;
        let Some(object) = child(target, object) else {
            return self.refuse("call.operand");
        };
        let shape = self.accessor_shape(ctx, target, (node, getter), &sources)?;
        let (stored, _) = with_stored_value(sources.clone());
        let stored = self.accessor_shape(ctx, target, (node, setter), &stored)?;
        let lends = self.accessor_lends(&shape, getter)?;
        let receiver = self.receiver(ctx, getter, object, lends)?;
        let place = self.value_places.get(&receiver).cloned();
        let raw = self.raw_indexes(
            ctx,
            target,
            (&indexes, &sources),
            [Some(getter), Some(setter)],
            (&[&shape, &stored], true),
        )?;
        Ok(SubscriptDLValue {
            receiver,
            place,
            indexes: raw
                .into_iter()
                .zip(sources)
                .map(|((operand, held), source)| (operand.node, source, held))
                .collect(),
        })
    }

    /// The element of `lvalue`, subscript `target`'s, whose core is `node`,
    /// loaded, as upstream's `SubscriptDLValue::emitLoad` loads it: the
    /// indexes as `getter` takes them, its call, and its result, typed
    /// `element`, in a `$call_result_tmp_r<N>` slot, whose place it is.
    pub fn load_subscript(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        lvalue: &SubscriptDLValue,
        (getter, element): (&CheckedCallContract, TypeHandle),
    ) -> Result<Place, EmitError> {
        let shape = self.accessor_shape(ctx, target, (node, getter), &lvalue.sources())?;
        let written = self.adapted_indexes(ctx, target, lvalue, (getter, None), &shape)?;
        let call = AccessorCall {
            contract: getter,
            shape,
            receiver: lvalue.receiver,
            written,
            edge: AccessorEdge::AtCall(raise_conversion(node)),
        };
        let location = node.location();
        let current = self.accessor(
            ctx,
            node,
            call,
            (ResultRegister::Fresh, getter.result_ty.0),
            Self::call_boundary(getter, &location),
        )?;
        let Some(reg) = self.value_regs.get(&current).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let slot = self.call_result_slot(ctx, current, (reg, element))?;
        Ok(Place::root(slot, Some(element)))
    }

    /// Store `element` back into `lvalue`, subscript `target`'s, whose core
    /// is `node`, as upstream's `SubscriptDLValue::emitStore` stores it: the
    /// receiver as `getter` left it, the indexes as `setter` takes them,
    /// the element as it takes its value
    /// ([`Self::augmented_setter_value`]), and its call, its result
    /// numbered after the body's values.
    pub fn store_subscript(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        lvalue: &SubscriptDLValue,
        (getter, setter): (&CheckedCallContract, &CheckedCallContract),
        element: &Place,
    ) -> Result<(), EmitError> {
        let (object, ..) = self.subscript_operands(node)?;
        let Some(object) = child(target, object) else {
            return self.refuse("call.operand");
        };
        let getter_mutates = matches!(
            getter.receiver_convention,
            Some(ArgConvention::Mut | ArgConvention::Ref)
        );
        let receiver = self.setter_receiver(
            ctx,
            setter,
            object,
            (lvalue.receiver, lvalue.place.as_ref()),
            getter_mutates,
        )?;
        let (sources, value_source) = with_stored_value(lvalue.sources());
        let shape = self.accessor_shape(ctx, target, (node, setter), &sources)?;
        let mut written =
            self.adapted_indexes(ctx, target, lvalue, (setter, Some(getter)), &shape)?;
        written.push(Written::Value(self.augmented_setter_value(
            ctx,
            node,
            (setter, value_source),
            StoredElement::Slot(element),
        )?));
        let location = node.location();
        let span = self
            .value_spans
            .get(&receiver)
            .map_or_else(|| location.clone(), |(span, _)| span.clone());
        let call = AccessorCall {
            contract: setter,
            shape,
            receiver,
            written,
            edge: AccessorEdge::AtCall(setter.raise_conversion.as_deref()),
        };
        self.accessor(
            ctx,
            node,
            call,
            (ResultRegister::Late(span), AstType::none(ctx).0),
            Self::call_boundary(setter, &location),
        )?;
        Ok(())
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
        self.held_reference_place(
            ctx,
            (target, node),
            (reference, handle),
            (false, written, false),
        )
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
        let held = matches!(node.op, CheckedOp::Index { .. });
        let location = node.location();
        let handle = self.store_getter(ctx, (target, node), &plan.getter, held)?;
        let handle = self.peel_handle(ctx, handle, plan.operand_ty.0, &location);
        let declared = plan.getter.reference_result.as_ref();
        let declared = declared.map(|reference| reference.handle(ctx));
        let held = self.held_reference_ty(ctx, handle);
        let Some(reference) = held.or(declared) else {
            return self.refuse("aug.subscript_reference");
        };
        let place = self.held_reference_place(
            ctx,
            (target, node),
            (reference, handle),
            (false, true, false),
        )?;
        let wanted = inplace
            .receiver_requires_place
            .then_some(OriginMutSlot::Known(true));
        let receiver = self.receiver_of_place(ctx, &place, (&location, node), wanted)?;
        let operand = self.in_place_operand(ctx, inplace, value)?;
        let stored = self.core_invalidation(target);
        self.in_place_dunder(ctx, node, (receiver, inplace), operand, stored)
    }

    /// The augmented store into subscript `target`, whose core is `node`,
    /// through its value getter and `setter`: the receiver and each raw index,
    /// evaluated once; the right-hand side; the getter's adaptations of the
    /// indexes and its call; its result held in its `$call_result_tmp_r<N>`
    /// slot, which the dunder `inplace` updates; then the setter's receiver,
    /// its adaptations of the indexes, the slot's value as the setter takes it
    /// ([`Self::augmented_setter_value`]), and the setter's call, its result
    /// numbered after the body's values.
    fn augmented_setter(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        (plan, setter, inplace): (
            &CheckedSubscriptStore,
            &CheckedCallContract,
            &CheckedCallContract,
        ),
        value: &ExprTree,
    ) -> Result<(), EmitError> {
        let location = node.location();
        let lvalue = self.subscript_dlvalue(ctx, (target, node), (&plan.getter, setter))?;
        let operand = self.in_place_operand(ctx, inplace, value)?;
        let element = self.load_subscript(
            ctx,
            (target, node),
            &lvalue,
            (&plan.getter, plan.operand_ty.0),
        )?;
        let wanted = inplace
            .receiver_requires_place
            .then_some(OriginMutSlot::Known(true));
        let updated = self.receiver_of_place(ctx, &element, (&location, node), wanted)?;
        self.in_place_dunder(ctx, node, (updated, inplace), operand, None)?;
        self.store_subscript(
            ctx,
            (target, node),
            &lvalue,
            (&plan.getter, setter),
            &element,
        )
    }

    /// The stored `element` as `setter` takes it as its argument `source`: one
    /// the setter neither owns nor adapts read, by its slot's immutable
    /// reference where the setter reads it by address, a destructured value
    /// first held in a `$mat_r<N>` slot; else the value taken, or its slot's
    /// reference where the conversion reads its source by address, through the
    /// setter's adjustments, the result held in a call-result slot of its own
    /// and passed as that slot's reference where a `read` setter reads it by
    /// address.
    fn augmented_setter_value(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (setter, source): (&CheckedCallContract, CheckedCallArgumentSource),
        element: StoredElement<'_>,
    ) -> Result<Value, EmitError> {
        let adjustments = setter
            .boundary
            .arguments
            .iter()
            .find(|argument| argument.source == source)
            .map_or(&[][..], |argument| argument.adjustments.as_slice());
        let argument = setter
            .arguments
            .iter()
            .find(|argument| argument.source == source);
        let owned = argument.is_some_and(|argument| {
            matches!(
                argument.convention,
                Some(ArgConvention::Var | ArgConvention::Deinit)
            )
        });
        let by_address = OperandBinding::of_argument(setter, source)
            == Some(OperandBinding::Read { by_address: true });
        let location = node.location();
        if adjustments.is_empty() && !owned {
            let held;
            let place = match element {
                StoredElement::Slot(slot) => slot,
                StoredElement::Value(value) => match self.value_tys.get(&value).copied() {
                    Some(ty) if by_address && !isa::<RefType>(ctx, ty) => {
                        held = self.materialized_place(ctx, value, ty)?;
                        &held
                    }
                    _ => return Ok(value),
                },
            };
            return self.receiver_of_place(
                ctx,
                place,
                (&location, node),
                by_address.then_some(OriginMutSlot::Known(false)),
            );
        }
        let converts_by_address = matches!(
            adjustments.first(),
            Some(CheckedCallValueAdjustment::ImplicitConversion {
                source_by_address: true,
                ..
            })
        );
        let value = match element {
            StoredElement::Value(value) => value,
            StoredElement::Slot(slot) if converts_by_address => self.receiver_of_place(
                ctx,
                slot,
                (&location, node),
                Some(OriginMutSlot::Known(false)),
            )?,
            StoredElement::Slot(slot) => {
                let Some(ty) = slot.ty else {
                    return self.refuse("expr.untyped");
                };
                self.forward_slot(ctx, slot.root, ty, (&location, Some(slot.root)))?
            }
        };
        let parameter_ty = argument.map(|argument| &argument.parameter_ty);
        let value = self.value_adjustments(
            ctx,
            adjustments,
            parameter_ty.copied().map(TypeHandle::from),
            (value, &location),
        )?;
        if owned || !by_address {
            return Ok(value);
        }
        let Some(ty) = self.value_tys.get(&value).copied() else {
            return Ok(value);
        };
        let Some(reg) = self.value_regs.get(&value).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let held = self.call_result_slot(ctx, value, (reg, ty))?;
        let place = Place::root(held, Some(ty));
        self.receiver_of_place(
            ctx,
            &place,
            (&location, node),
            Some(OriginMutSlot::Known(false)),
        )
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

    /// Store `value` through `handle`, the reference subscript `target`'s
    /// getter returned: the value after the getter, the target's interior
    /// invalidations, the old `element` destroyed, then the write.
    fn write_through(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        handle: Value,
        (value, element): (&ExprTree, TypeHandle),
    ) -> Result<(), EmitError> {
        let src = self.value(ctx, value)?;
        self.interior_invalidations(ctx, target)?;
        self.destroy_pointee(ctx, handle, element, &node.location())?;
        let op = RefStoreOp::new(ctx, src, handle, None).get_operation();
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// The type of `handle`, when it is recorded and a reference.
    fn held_reference_ty(&self, ctx: &Context, handle: Value) -> Option<TypeHandle> {
        self.value_tys
            .get(&handle)
            .copied()
            .filter(|ty| isa::<RefType>(ctx, *ty))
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

    /// The store of `value` into subscript `target`, whose core is `node`,
    /// through the `__setitem__` the check selected: the setter opened with
    /// the value ([`Self::setter_value`]) evaluated after its indexes, then
    /// called ([`Self::close_setter`]).
    fn setter_store(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        value: &ExprTree,
    ) -> Result<(), EmitError> {
        let (setter, stored) =
            self.open_setter(ctx, (target, node), |this, ctx, contract, source| {
                this.setter_value(ctx, (node, contract), source, value)
            })?;
        self.close_setter(ctx, setter, (stored, Some(value)))
    }

    /// Call the open `setter` over `stored`, the last keyword argument it
    /// takes: the indexes', the `value`'s when the store evaluated one, and
    /// the target's interior invalidations; then the call, its result numbered
    /// after the body's values.
    fn close_setter(
        &mut self,
        ctx: &mut Context,
        setter: OpenSetter<'_, '_>,
        (stored, value): (Value, Option<&ExprTree>),
    ) -> Result<(), EmitError> {
        let OpenSetter {
            target,
            node,
            indexes,
            mut call,
            ..
        } = setter;
        call.written.push(Written::Value(stored));
        let span = self
            .value_spans
            .get(&call.receiver)
            .map_or_else(|| node.location(), |(span, _)| span.clone());
        let invalidations = indexes
            .iter()
            .filter_map(|index| child(target, *index))
            .chain(value)
            .filter_map(|operand| self.evaluation_invalidation(operand))
            .chain(self.core_invalidation(target))
            .collect();
        self.accessor(
            ctx,
            node,
            call,
            (ResultRegister::Late(span), AstType::none(ctx).0),
            invalidations,
        )?;
        Ok(())
    }

    /// The value `value` a store through setter `contract` of subscript `node`
    /// passes as the argument `source`, built outside the setter's setup: the
    /// call operand its binding takes, an `@implicit` conversion's result
    /// passed by address where the setter reads it so, else the conversion's
    /// result as an argument no binding reads, materialized at the element's
    /// type. A converted value the setter adapts further, or one no implicit
    /// construction converts, is refused (`store.converted_value`).
    fn setter_value(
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
        let mut stored = stored?;
        if let Some(ty) = &node.ty {
            let at = self
                .tables
                .expression(value.node)
                .map_or_else(|| node.location(), CheckedExpr::location);
            stored = self.materialize_at(ctx, stored, ty.0, &at)?;
        }
        self.yield_stored(ctx, value, stored)?;
        Ok(stored)
    }

    /// The call of `getter`, the accessor a store into subscript `target`,
    /// whose core is `node`, reads its place through: the receiver where
    /// written, addressed as the getter takes it; each index's raw value, then
    /// each adapted for the getter ([`Self::adapted_index`]); the getter's
    /// boundary invalidations; then its call, its result typed as the getter
    /// returns it.
    fn store_getter(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        getter: &CheckedCallContract,
        held: bool,
    ) -> Result<Value, EmitError> {
        let (object, indexes, sources) = self.subscript_operands(node)?;
        let Some(receiver) = child(target, object) else {
            return self.refuse("call.operand");
        };
        let shape = self.accessor_shape(ctx, target, (node, getter), &sources)?;
        let lends = self.accessor_lends(&shape, getter)?;
        let receiver = self.receiver(ctx, getter, receiver, lends)?;
        let raw = self.raw_indexes(
            ctx,
            target,
            (&indexes, &sources),
            [Some(getter), None],
            (&[&shape], held),
        )?;
        let mut written = Vec::new();
        for (at, ((operand, held), source)) in raw.into_iter().zip(&sources).enumerate() {
            let accessors = (getter, None);
            let index = (at, operand, &held);
            written.push(self.adapted_index(ctx, accessors, *source, index, &shape)?);
        }
        let call = AccessorCall {
            contract: getter,
            shape,
            receiver,
            written,
            edge: AccessorEdge::AtCall(raise_conversion(node)),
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

    /// The raw values of subscript `target`'s index nodes `indexes`, each
    /// serving its source among `sources`, evaluated once for the accessors
    /// `accessors` with none of either's adjustments: a call's reference
    /// result read through its handle and copied, any other the value of its
    /// core. An index the collector of any accessor among `shapes` gathers is
    /// held by its place ([`Self::collected_index`]), a temporary's being a
    /// hidden `$mat_r<N>` slot of its own, and one either accessor takes as a
    /// place by its place too ([`Self::retained_index`]). When `held`, so is a temporary either reads
    /// by address ([`Self::hold_index`]).
    fn raw_indexes<'e>(
        &mut self,
        ctx: &mut Context,
        target: &'e ExprTree,
        (indexes, sources): (&[CheckedNodeId], &[CheckedCallArgumentSource]),
        accessors: [Option<&CheckedCallContract>; 2],
        (shapes, held): (&[&AccessorShape], bool),
    ) -> Result<Vec<(&'e ExprTree, Held)>, EmitError> {
        let mut raw = Vec::new();
        for (written, (index, source)) in indexes.iter().zip(sources).enumerate() {
            let collected = shapes.iter().any(|shape| shape.filled.gathers(written));
            // Whether each accessor's collector takes the index as it is.
            let taken = [0, 1].map(|at| {
                let (shape, accessor) = (shapes.get(at), accessors[at]);
                shape.is_some_and(|shape| shape.takes(written))
                    && accessor.is_some_and(|it| adjustments(it, *source).is_empty())
            });
            let Some(operand) = child(target, *index) else {
                return self.refuse("call.operand");
            };
            let retained = accessors
                .iter()
                .flatten()
                .any(|accessor| requires_place(accessor, *source));
            let read = self
                .converted(operand)
                .map_or(operand, |(_, source)| source);
            if (retained || collected)
                && (self.lends_place(read) || self.reaches_reference_result(read))
            {
                let held = if collected {
                    self.collected_index(ctx, operand, read, taken[0])?
                } else {
                    self.retained_index(ctx, read, (accessors[0], *source))?
                };
                raw.push((operand, held));
                continue;
            }
            let value = if let Some((reference, call)) = self.read_reference(operand) {
                let Some(location) = self
                    .tables
                    .expression(operand.node)
                    .map(CheckedExpr::location)
                else {
                    return self.refuse("expr.unchecked");
                };
                let ty = reference.referent;
                let handle = self.reference_handle(ctx, call, reference)?;
                let read = self.fresh(&location, None);
                let op = RefLoadOp::new(ctx, handle, None, ty).get_operation();
                self.define(ctx, op, &[read]);
                let read = op.deref(ctx).get_result(0);
                self.value_tys.insert(read, ty);
                self.copy_read(ctx, read, ty, (&location, None))?
            } else {
                let core = self.core(operand);
                self.value(ctx, core)?
            };
            if collected
                && let Some(ty) = self.value_tys.get(&value).copied()
                && (owns_droppable_storage(ctx, ty) || taken.contains(&true))
            {
                let place = self.materialized_place(ctx, value, ty)?;
                raw.push((operand, Held::Temporary(place)));
                continue;
            }
            if held
                && self.held_by_address(ctx, value, *source, accessors)
                && let Some(ty) = self.value_tys.get(&value).copied()
            {
                let held = self.hold_index(ctx, operand, (value, ty), (accessors[0], *source))?;
                raw.push((operand, held));
                continue;
            }
            raw.push((operand, Held::No(value)));
        }
        Ok(raw)
    }

    /// The raw index `operand`, which `read` designates, held for an accessor's
    /// collector: by its place, or, when the first accessor's collector owns it
    /// (`taken`), as a temporary copied from there, which that accessor leaves
    /// nothing of for the next, as upstream's `SubscriptDLValue` keeps the
    /// operand its getter was passed.
    fn collected_index(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        read: &ExprTree,
        taken: bool,
    ) -> Result<Held, EmitError> {
        let place = self.lvalue(ctx, read)?;
        if !taken {
            return Ok(Held::Collected(place));
        }
        let Some(location) = self
            .tables
            .expression(operand.node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let ty = self.operand_ty(ctx, &place);
        let value = self.copied_index(ctx, &place, &location)?;
        (self.materialized_place(ctx, value, ty)).map(Held::Temporary)
    }

    /// A copy of the index at `place`, read at `location`.
    fn copied_index(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let ty = self.operand_ty(ctx, place);
        let value = self.reload(ctx, place, location)?;
        self.copy_read(ctx, value, ty, (location, None))
    }

    /// The raw index `operand`, serving `source`, which an accessor takes as a
    /// place, held by that place: the place's reference when the `first`
    /// accessor takes one, else its read. The next accessor reads the place again
    /// ([`Self::adapted_index`]).
    fn retained_index(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        (first, source): (Option<&CheckedCallContract>, CheckedCallArgumentSource),
    ) -> Result<Held, EmitError> {
        let Some(node) = self.tables.expression(operand.node) else {
            return self.refuse("expr.unchecked");
        };
        let place = self.lvalue(ctx, operand)?;
        let ty = self.operand_ty(ctx, &place);
        let wanted = match first {
            Some(first) => index_address(ctx, first, source, ty),
            None => None,
        };
        let location = node.location();
        if self.reaches_reference_result(operand) || self.takes_ops(operand) {
            let value = self.receiver_of_place(ctx, &place, (&location, node), wanted)?;
            return Ok(Held::Place(place, value));
        }
        let holds = self.holds_reference(ctx, &place);
        let value = match wanted {
            Some(wanted) if holds => {
                self.stored_handle_operand(ctx, (&place, wanted), &location)?
            }
            Some(wanted) => {
                let handle_ty = self.place_handle_ty(ctx, &place, wanted)?;
                self.place_reference(ctx, &place, handle_ty, (&location, read_origin(&place)))?
            }
            None => self.value(ctx, self.core(operand))?,
        };
        Ok(Held::Place(place, value))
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

    /// The indexes of `lvalue`, subscript `target`'s, each as accessor
    /// `contract`, of shape `shape`, called after `earlier`, takes it
    /// ([`Self::adapted_index`]).
    fn adapted_indexes(
        &mut self,
        ctx: &mut Context,
        target: &ExprTree,
        lvalue: &SubscriptDLValue,
        accessors: (&CheckedCallContract, Option<&CheckedCallContract>),
        shape: &AccessorShape,
    ) -> Result<Vec<Written>, EmitError> {
        let mut written = Vec::new();
        for (at, (index, source, held)) in lvalue.indexes.iter().enumerate() {
            let Some(operand) = child(target, *index) else {
                return self.refuse("call.operand");
            };
            let index = (at, operand, held);
            written.push(self.adapted_index(ctx, accessors, *source, index, shape)?);
        }
        Ok(written)
    }

    /// The raw index `at`, of `operand`, serving `source`, held as `held`, as
    /// accessor `contract`, of shape `shape`, called after `earlier`, takes it:
    /// the element at the place it is held by when the accessor's collector
    /// gathers it with no adjustment; else a value ([`Self::adapted_value`]). A
    /// collector that owns its elements takes a temporary from its slot, and a
    /// copy of any other.
    fn adapted_index(
        &mut self,
        ctx: &mut Context,
        accessors: (&CheckedCallContract, Option<&CheckedCallContract>),
        source: CheckedCallArgumentSource,
        (at, operand, held): (usize, &ExprTree, &Held),
        shape: &AccessorShape,
    ) -> Result<Written, EmitError> {
        if let Held::Collected(place) | Held::Temporary(place) = held
            && shape.filled.gathers(at)
            && adjustments(accessors.0, source).is_empty()
        {
            let Some(location) = self
                .tables
                .expression(operand.node)
                .map(CheckedExpr::location)
            else {
                return self.refuse("expr.unchecked");
            };
            let taken = shape.takes(at);
            let element = if taken && matches!(held, Held::Collected(_)) {
                Element::value(self.copied_index(ctx, place, &location)?)
            } else {
                self.element_at(ctx, place.clone(), (location, taken))
            };
            return Ok(Written::Element(element));
        }
        self.adapted_value(ctx, accessors, source, (operand, held))
            .map(Written::Value)
    }

    /// The raw index of `operand`, serving `source`, held as `held`, as
    /// accessor `contract` takes it by value or by address: through the
    /// adjustments the check froze for it, or materialized at its parameter's
    /// type when there are none; then, when the accessor reads it by address,
    /// held in a hidden `$mat_r<N>` slot and passed as that slot's reference. A
    /// raw index held for both accessors ([`Self::hold_index`]) is passed as the
    /// slot's reference when it is one, else adapted from the slot's load; an
    /// accessor that would adapt the reference, or take the load's own
    /// reference, is refused (`aug.held_index`). An index held by its place
    /// ([`Self::retained_index`]) is addressed or read there afresh by an
    /// accessor that takes the place, or once `earlier`, the accessor called
    /// before this one, may have written it; else an accessor takes what the
    /// index was read as. One held for an accessor's collector is always
    /// addressed or read at its place: an accessor that owns it takes a
    /// temporary out of its slot, and a copy of any other.
    fn adapted_value(
        &mut self,
        ctx: &mut Context,
        (contract, earlier): (&CheckedCallContract, Option<&CheckedCallContract>),
        source: CheckedCallArgumentSource,
        (operand, held): (&ExprTree, &Held),
    ) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(operand.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        let parameter_ty = contract
            .arguments
            .iter()
            .find(|argument| argument.source == source)
            .map(|argument| TypeHandle::from(argument.parameter_ty));
        let adjustments = adjustments(contract, source);
        let binding = OperandBinding::of_argument(contract, source);
        let by_address = binding == Some(OperandBinding::Read { by_address: true });
        let owned = binding == Some(OperandBinding::Owned) && adjustments.is_empty();
        let raw = match held {
            Held::No(value) | Held::Loaded(value) => *value,
            Held::Reference(reference) => {
                if !adjustments.is_empty() || !by_address {
                    return self.refuse("aug.held_index");
                }
                return Ok(*reference);
            }
            Held::Temporary(place) if owned => self.slot_forward(ctx, place.root, &location)?,
            Held::Collected(place) if owned => self.copied_index(ctx, place, &location)?,
            Held::Place(place, _) | Held::Collected(place) | Held::Temporary(place) => {
                let reread = earlier.is_some_and(|earlier| {
                    requires_place(contract, source) || writes_index(earlier, source)
                });
                let read = match held {
                    Held::Place(_, value) if !reread => Some(*value),
                    _ => None,
                };
                if let Some(value) = read.filter(|value| self.is_reference(ctx, *value)) {
                    return Ok(value);
                }
                let ty = self.operand_ty(ctx, place);
                if let Some(wanted) = index_address(ctx, contract, source, ty) {
                    if self.holds_reference(ctx, place) {
                        return self.stored_handle_operand(ctx, (place, wanted), &location);
                    }
                    return self.receiver_of_place(ctx, place, (&location, node), Some(wanted));
                }
                match read {
                    Some(value) => value,
                    None => self.reload(ctx, place, &location)?,
                }
            }
        };
        let mut value = self.value_adjustments(ctx, adjustments, parameter_ty, (raw, &location))?;
        if adjustments.is_empty()
            && let Some(ty) = parameter_ty
        {
            value = self.materialize_at(ctx, value, ty, &location)?;
        }
        if !by_address {
            return Ok(value);
        }
        if matches!(held, Held::Loaded(_)) && value == raw {
            return self.refuse("aug.held_index");
        }
        let Some(ty) = self.value_tys.get(&value).copied() else {
            return Ok(value);
        };
        if parameter_ty.is_some_and(|parameter| addressed_operand(ctx, ty, parameter).is_some()) {
            return Ok(value);
        }
        self.materialize_in_slot(ctx, operand, value, ty)
    }

    /// The raw index `value`, typed `ty`, of `operand` held in a hidden
    /// `$mat_r<N>` slot of its own for both accessors: the slot's reference
    /// when the first accessor, `first`, passes the slot as it is at `source`;
    /// else the slot's load, which each accessor adapts.
    fn hold_index(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        (value, ty): (Value, TypeHandle),
        (first, source): (Option<&CheckedCallContract>, CheckedCallArgumentSource),
    ) -> Result<Held, EmitError> {
        let Some(location) = self
            .tables
            .expression(operand.node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let place = self.materialized_place(ctx, value, ty)?;
        let slot = place.root;
        let passed_as_is = match first {
            Some(contract) => passes_as_is(ctx, contract, source, ty),
            None => false,
        };
        if passed_as_is {
            let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
            let reference = self.place_reference(ctx, &place, handle_ty, (&location, slot))?;
            return Ok(Held::Reference(reference));
        }
        let loaded = self.load_place(ctx, &place, ty, (&location, slot))?;
        self.value_tys.insert(loaded, ty);
        Ok(Held::Loaded(loaded))
    }

    /// Whether either of `accessors` reads the raw index `value`, serving
    /// `source`, by the address of a temporary, which a slot of its own then
    /// holds for both.
    fn held_by_address(
        &self,
        ctx: &Context,
        value: Value,
        source: CheckedCallArgumentSource,
        accessors: [Option<&CheckedCallContract>; 2],
    ) -> bool {
        let Some(ty) = self.value_tys.get(&value).copied() else {
            return false;
        };
        for contract in accessors.into_iter().flatten() {
            let by_address = OperandBinding::of_argument(contract, source)
                == Some(OperandBinding::Read { by_address: true });
            let argument = contract
                .arguments
                .iter()
                .find(|argument| argument.source == source);
            if let Some(argument) = argument.filter(|_| by_address) {
                let parameter = argument.parameter_ty.0;
                if addressed_operand(ctx, ty, parameter).is_none() {
                    return true;
                }
            }
        }
        false
    }

    /// The type of the value an operand at `place` passes, an untyped one's
    /// an error.
    fn operand_ty(&self, ctx: &Context, place: &Place) -> TypeHandle {
        self.place_value_ty(ctx, place)
            .unwrap_or_else(|| AstType::error(ctx).0)
    }
}

/// An element a setter stores: an augmented store's updated one, in its
/// call-result slot, or a destructured one, which no slot holds.
#[derive(Clone, Copy)]
enum StoredElement<'p> {
    Slot(&'p Place),
    Value(Value),
}

/// How a raw subscript index is held for the getter and the setter it is
/// evaluated once for.
enum Held {
    /// Its value, in no storage of its own.
    No(Value),
    /// The reference to a slot of its own ([`Emitter::hold_index`]).
    Reference(Value),
    /// The load of a slot of its own.
    Loaded(Value),
    /// The place an accessor takes it as, and what the first accessor was
    /// passed of it ([`Emitter::retained_index`]).
    Place(Place, Value),
    /// The place an accessor's collector addresses it at, which each accessor
    /// reads or addresses for itself.
    Collected(Place),
    /// The slot of its own an accessor's collector addresses it at, a
    /// temporary's.
    Temporary(Place),
}

/// The sources `sources` a subscript's indexes serve and, last, the one its
/// setter takes the stored value as, its last keyword argument.
fn with_stored_value(
    mut sources: Vec<CheckedCallArgumentSource>,
) -> (Vec<CheckedCallArgumentSource>, CheckedCallArgumentSource) {
    let keywords = sources
        .iter()
        .filter(|source| matches!(source, CheckedCallArgumentSource::Keyword(_)))
        .count();
    let value = CheckedCallArgumentSource::Keyword(keywords);
    sources.push(value);
    (sources, value)
}

/// The adjustments the check froze for the index `contract` takes at
/// `source`.
fn adjustments(
    contract: &CheckedCallContract,
    source: CheckedCallArgumentSource,
) -> &[CheckedCallValueAdjustment] {
    contract
        .boundary
        .arguments
        .iter()
        .find(|argument| argument.source == source)
        .map_or(&[], |argument| argument.adjustments.as_slice())
}

/// Whether `contract` takes the index at `source` as a place.
fn requires_place(contract: &CheckedCallContract, source: CheckedCallArgumentSource) -> bool {
    contract
        .arguments
        .iter()
        .any(|argument| argument.source == source && argument.requires_place)
}

/// Whether `contract` may write the index at `source`.
fn writes_index(contract: &CheckedCallContract, source: CheckedCallArgumentSource) -> bool {
    contract.arguments.iter().any(|argument| {
        argument.source == source
            && matches!(
                argument.convention,
                Some(ArgConvention::Mut | ArgConvention::Ref | ArgConvention::Out)
            )
    })
}

/// How mutable a reference to the place of an index typed `ty` `contract`
/// takes at `source`: a mutable one as a place, an immutable one read by
/// address as it is, none by value.
fn index_address(
    ctx: &Context,
    contract: &CheckedCallContract,
    source: CheckedCallArgumentSource,
    ty: TypeHandle,
) -> Option<OriginMutSlot> {
    if requires_place(contract, source) {
        return Some(OriginMutSlot::Known(true));
    }
    passes_as_is(ctx, contract, source, ty).then_some(OriginMutSlot::Known(false))
}

/// Whether `contract` passes an index typed `ty` at `source` as it is, by
/// address: read by address, with no adjustment and no literal to
/// materialize.
fn passes_as_is(
    ctx: &Context,
    contract: &CheckedCallContract,
    source: CheckedCallArgumentSource,
    ty: TypeHandle,
) -> bool {
    let adjusted = contract
        .boundary
        .arguments
        .iter()
        .any(|argument| argument.source == source && !argument.adjustments.is_empty());
    let argument = contract
        .arguments
        .iter()
        .find(|argument| argument.source == source);
    let parameter = argument
        .map(|argument| argument.parameter_ty)
        .map(TypeHandle::from);
    let materialized =
        parameter.is_some_and(|parameter| literal_materializes_to(ctx, ty, parameter));
    let by_address = OperandBinding::of_argument(contract, source)
        == Some(OperandBinding::Read { by_address: true });
    by_address && !adjusted && !materialized
}
