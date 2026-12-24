//! Stores through an accessor or an in-place dunder, the counterpart of
//! upstream's `emitAugAssign` and `SubscriptDLValue::emitStore`.

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_ast::ast::ArgConvention;
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallContract, CheckedCallValueAdjustment, CheckedExpr,
    CheckedNodeId, CheckedOp, CheckedParamArg, CheckedSubscriptLValue, CheckedSubscriptStore,
    ImplicitOp,
};
use mojito_common::token::SourceSpan;
use mojito_dialect::lit::var::{RefLoadOp, RefStoreOp};
use mojito_dialect::mojito::lifecycle::PointerDestroyOp;
use mojito_dialect::types::import_type;
use mojito_hir::hir::HirExpr;
use mojito_ir::call_bindings::{OperandBinding, addressed_operand, reads_receiver_by_value};
use mojito_ir::move_lattice::owns_droppable_storage;
use mojito_ir::{Const, MirPlace, place_holds_reference, place_value_ty};
use mojito_types::origin::Mutability;
use mojito_types::types::{Ty, TyKind, literal_materializes_to, trivially_register_passable_leaf};

use crate::calls::{CallSetup, CallTail, binding, child, raise_conversion};
use crate::closure_storage::CallCaptures;
use crate::emitter::{EmitError, Emitter};
use crate::places::read_origin;
use crate::subscripts::{AccessorCall, AccessorEdge, AccessorShape, ResultRegister};
use crate::walruses::Stored;

/// The store plan of subscript `node` when it designates an element by a
/// compile-time index (`t[0]` of a `Tuple`) through its getter's
/// reference, a place a store writes and an in-place dunder updates where
/// it lies, as the lowering's `place` and `lower_augmented_subscript`
/// take it.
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
    target: &'e HirExpr,
    node: &'n CheckedExpr,
    object: &'e HirExpr,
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
    place: Option<MirPlace>,
    indexes: Vec<(CheckedNodeId, CheckedCallArgumentSource, Value, Held)>,
}

impl<'a> Emitter<'a> {
    /// The augmented assignment `place OP= value`, its in-place dunder
    /// `inplace` when the check selected one.
    pub fn augmented_assignment(
        &mut self,
        ctx: &mut Context,
        place: &HirExpr,
        inplace: Option<&CheckedCallContract>,
        value: &HirExpr,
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
                    .then_some(Mutability::Mutable);
                let location = core_node.location();
                let receiver =
                    self.receiver_of_place(ctx, &held, (&location, core_node), wanted)?;
                let operand = self.in_place_operand(ctx, contract, value)?;
                self.interior_invalidations(ctx, place)?;
                self.in_place_dunder(ctx, core_node, (receiver, contract), (value, operand))
            }
            None => {
                let receiver = self.in_place_receiver(ctx, contract, self.unborrowed(place))?;
                let operand = self.in_place_operand(ctx, contract, value)?;
                self.interior_invalidations(ctx, place)?;
                self.in_place_dunder(ctx, core_node, (receiver, contract), (value, operand))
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

    /// The store of `value` into subscript `target`, whose core is
    /// `node`, as the lowering's `lower_subscript_reference_set` and
    /// `lower_subscript_set` store it.
    pub fn subscript_store(
        &mut self,
        ctx: &mut Context,
        (target, node): (&HirExpr, &CheckedExpr),
        value: &HirExpr,
    ) -> Result<Stored, EmitError> {
        match node.op.subscript_lvalue() {
            Some(CheckedSubscriptLValue::Store(plan)) if plan.setter.is_none() => {
                let handle = self.store_getter(ctx, (target, node), &plan.getter, false)?;
                let handle = self.peel_handle(ctx, handle, &plan.operand_ty, &node.location())?;
                self.write_through(ctx, (target, node), handle, (value, &plan.operand_ty))?;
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
    /// through, as the lowering's `lower_subscript_setter` does: the
    /// receiver and the indexes at the setter's setup, then what `between`
    /// evaluates over the setter's contract and the source its value is
    /// passed as (a plain store's value; nothing for a destructured leaf,
    /// whose value comes after every destination), then the setter's raise
    /// flag.
    pub fn open_setter<'e, 'n, R>(
        &mut self,
        ctx: &mut Context,
        (target, node): (&'e HirExpr, &'n CheckedExpr),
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
        let (object, indexes, mut sources) = self.subscript_operands(node)?;
        let Some(object) = child(target, object) else {
            return self.refuse("call.operand");
        };
        self.refuse_call_shapes(node, None)?;
        let keywords = sources
            .iter()
            .filter(|source| matches!(source, CheckedCallArgumentSource::Keyword(_)))
            .count();
        let value_source = CheckedCallArgumentSource::Keyword(keywords);
        sources.push(value_source);
        let shape = self.accessor_shape(target, (node, contract), &sources)?;
        let lends = self.accessor_lends(&shape, contract)?;
        let by_value = reads_receiver_by_value(Some(contract));
        let mut setup = CallSetup::default();
        let receiver = self.setup_receiver(ctx, contract, object, (&mut setup, by_value, lends))?;
        let mut written = Vec::new();
        for (index, source) in indexes.iter().zip(&sources) {
            let Some(operand) = child(target, *index) else {
                return self.refuse("call.operand");
            };
            written.push(self.bound_operand(ctx, &mut setup, operand, binding(node, *source))?);
        }
        let evaluated = between(self, ctx, contract, value_source)?;
        self.close_setup(ctx, node, setup);
        let edge = self.raise_edge(
            ctx,
            (contract.raises.as_ref(), raise_conversion(node)),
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
    /// evaluated once for both accessors. An index a variadic getter
    /// collects is held where both can read it ([`Self::raw_indexes`]),
    /// since a collector takes over the value it is given.
    pub fn subscript_dlvalue(
        &mut self,
        ctx: &mut Context,
        (target, node): (&HirExpr, &CheckedExpr),
        (getter, setter): (&CheckedCallContract, &CheckedCallContract),
    ) -> Result<SubscriptDLValue, EmitError> {
        let (object, indexes, sources) = self.subscript_operands(node)?;
        let Some(object) = child(target, object) else {
            return self.refuse("call.operand");
        };
        let shape = self.accessor_shape(target, (node, getter), &sources)?;
        let lends = self.accessor_lends(&shape, getter)?;
        let receiver = self.receiver(ctx, getter, object, lends)?;
        let place = self.value_places.get(&receiver).cloned();
        let raw = self.raw_indexes(
            ctx,
            target,
            (&indexes, &sources),
            [Some(getter), Some(setter)],
            Some(&shape),
        )?;
        Ok(SubscriptDLValue {
            receiver,
            place,
            indexes: raw
                .into_iter()
                .zip(sources)
                .map(|((operand, value, held), source)| (operand.node, source, value, held))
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
        (target, node): (&HirExpr, &CheckedExpr),
        lvalue: &SubscriptDLValue,
        (getter, element): (&CheckedCallContract, &Ty),
    ) -> Result<MirPlace, EmitError> {
        let (written, sources) = self.adapted_indexes(ctx, target, lvalue, (getter, None))?;
        let shape = self.accessor_shape(target, (node, getter), &sources)?;
        let call = AccessorCall {
            contract: getter,
            shape,
            receiver: lvalue.receiver,
            written,
            edge: AccessorEdge::AtCall,
        };
        let location = node.location();
        let current = self.accessor(
            ctx,
            node,
            call,
            (ResultRegister::Bounded, getter.result_ty.clone()),
            |this, ctx| this.call_boundary(ctx, getter, &location),
        )?;
        let Some(reg) = self.value_regs.get(&current).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let slot = self.call_result_slot(ctx, current, (reg, element))?;
        Ok(MirPlace::root(slot, Some(element.clone())))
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
        (target, node): (&HirExpr, &CheckedExpr),
        lvalue: &SubscriptDLValue,
        (getter, setter): (&CheckedCallContract, &CheckedCallContract),
        element: &MirPlace,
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
        let (mut written, mut sources) =
            self.adapted_indexes(ctx, target, lvalue, (setter, Some(getter)))?;
        let keywords = sources
            .iter()
            .filter(|source| matches!(source, CheckedCallArgumentSource::Keyword(_)))
            .count();
        let value_source = CheckedCallArgumentSource::Keyword(keywords);
        sources.push(value_source);
        written.push(self.augmented_setter_value(
            ctx,
            node,
            (setter, value_source),
            StoredElement::Slot(element),
        )?);
        let shape = self.accessor_shape(target, (node, setter), &sources)?;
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
            edge: AccessorEdge::AtCall,
        };
        self.accessor(
            ctx,
            node,
            call,
            (ResultRegister::Late(span), Ty::none()),
            |this, ctx| this.call_boundary(ctx, setter, &location),
        )?;
        Ok(())
    }

    /// Destroy the `element` the reference `handle` addresses before a
    /// store at `location` writes through it, as the lowering's
    /// `destroy_pointee` does: nothing for a trivially register-passable
    /// element, else the `mojito.pointer_destroy` at index 0, naming the
    /// element's destructor as `name_teardown_destructors` names it.
    pub fn destroy_pointee(
        &mut self,
        ctx: &mut Context,
        handle: Value,
        element: &Ty,
        location: &SourceSpan,
    ) -> Result<(), EmitError> {
        if trivially_register_passable_leaf(element.kind()) {
            return Ok(());
        }
        let zero = Const::Int(0);
        let index = self.constant_at(ctx, location, (zero.value_ty(None), None), &zero)?;
        let member = self
            .declarations
            .destructor(element)
            .map(|destructor| self.callee_symbol(ctx, destructor, &[]))
            .transpose()?;
        let element = import_type(ctx, element).map_err(|error| self.failed(&error))?;
        let none = import_type(ctx, &Ty::none()).map_err(|error| self.failed(&error))?;
        let dest = self.fresh(location, None);
        let op = PointerDestroyOp::new(ctx, handle, index, element, none, member).get_operation();
        self.define(ctx, op, &[dest]);
        Ok(())
    }

    /// The place of the element compile-time-indexed subscript `target`,
    /// whose core is `node`, designates, as the lowering's
    /// `materialize_reference_result_place` builds it: the handle its
    /// getter in `plan` returns, held in its hidden `$call_ref_r<N>` slot
    /// with the loans of a place `written` through when the store writes
    /// it.
    pub fn element_place(
        &mut self,
        ctx: &mut Context,
        (target, node): (&HirExpr, &CheckedExpr),
        plan: &CheckedSubscriptStore,
        written: bool,
    ) -> Result<MirPlace, EmitError> {
        let Some(reference) = node
            .op
            .selected_call()
            .and_then(|contract| contract.reference_result.clone())
            .or_else(|| plan.getter.reference_result.clone())
        else {
            return self.refuse("aug.subscript_reference");
        };
        let handle = self.reference_handle(ctx, target, &reference)?;
        let reference = match self.value_tys.get(&handle).map(Ty::kind) {
            Some(TyKind::Ref(held)) => held.clone(),
            _ => reference,
        };
        self.held_reference_place(
            ctx,
            (target, node),
            (&reference, handle),
            (false, written, false),
        )
    }

    /// The receiver `receiver` the in-place dunder `contract` updates,
    /// as the lowering's `lower_call_receiver` builds it.
    fn in_place_receiver(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        receiver: &HirExpr,
    ) -> Result<Value, EmitError> {
        let target = self.method_callee(&contract.target)?;
        let lends = self.method_lends(&target, contract, (1, false))?;
        self.receiver(ctx, contract, receiver, lends)
    }

    /// The right-hand side `value` of an augmented assignment as the
    /// argument of its in-place dunder `contract`, as the lowering's
    /// `lower_in_place_operand` lowers it: a view temporary anchors its
    /// borrowed source through the call.
    fn in_place_operand(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        value: &HirExpr,
    ) -> Result<Value, EmitError> {
        let mut setup = CallSetup::default();
        let binding =
            OperandBinding::of_argument(contract, CheckedCallArgumentSource::Positional(0));
        let anchors = std::mem::replace(&mut self.anchors_allowed, true);
        let operand = self.call_operand_at(ctx, &mut setup, value, binding);
        self.anchors_allowed = anchors;
        let operand = operand?;
        setup.close(self, ctx);
        Ok(operand)
    }

    /// The call of in-place dunder `contract` at `site` on `receiver` with
    /// `operand`, its right-hand side `value` built, as the lowering's
    /// `emit_in_place_dunder` builds it: its boundary invalidations, then
    /// the call, its error converted as the site's.
    fn in_place_dunder(
        &mut self,
        ctx: &mut Context,
        site: &CheckedExpr,
        (receiver, contract): (Value, &CheckedCallContract),
        (value, operand): (&HirExpr, Value),
    ) -> Result<(), EmitError> {
        let location = site.location();
        let conversion = raise_conversion(site).cloned();
        let target = self.method_callee(&contract.target)?;
        let ty = contract.result_ty.clone();
        let call_target = self.method_call_target(
            ctx,
            (contract, &contract.instantiated_args),
            target,
            (receiver, 1, None),
            &ty,
        )?;
        let dest = self.fresh(&location, None);
        self.call_boundary(ctx, contract, &location)?;
        let edge = self.raise_edge(
            ctx,
            (contract.raises.as_ref(), conversion.as_ref()),
            &location,
        )?;
        self.call_op(
            ctx,
            call_target,
            vec![receiver, operand],
            (dest, ty),
            CallTail {
                edge: edge.as_ref(),
                transfers: None,
                captures: CallCaptures {
                    arguments: self.argument_keepalives(std::iter::once(value)),
                    ..CallCaptures::default()
                },
            },
        )?;
        Ok(())
    }

    /// The augmented store into subscript `target`, whose core is `node`,
    /// through its getter's mutable reference, as the lowering's
    /// `finish_reference_augmented_store` builds it: the getter's handle,
    /// read down to the element's reference and held in its hidden
    /// `$call_ref_r<N>` slot, then the dunder `inplace` on the referent
    /// through that slot, its right-hand side built after the lvalue.
    fn augmented_reference(
        &mut self,
        ctx: &mut Context,
        (target, node): (&HirExpr, &CheckedExpr),
        (plan, inplace): (&CheckedSubscriptStore, &CheckedCallContract),
        value: &HirExpr,
    ) -> Result<(), EmitError> {
        let held = matches!(node.op, CheckedOp::Index { .. });
        let location = node.location();
        let handle = self.store_getter(ctx, (target, node), &plan.getter, held)?;
        let handle = self.peel_handle(ctx, handle, &plan.operand_ty, &location)?;
        let reference = match self.value_tys.get(&handle).map(Ty::kind) {
            Some(TyKind::Ref(reference)) => Some(reference.clone()),
            _ => plan.getter.reference_result.clone(),
        };
        let Some(reference) = reference else {
            return self.refuse("aug.subscript_reference");
        };
        let place = self.held_reference_place(
            ctx,
            (target, node),
            (&reference, handle),
            (false, true, false),
        )?;
        let wanted = inplace
            .receiver_requires_place
            .then_some(Mutability::Mutable);
        let receiver = self.receiver_of_place(ctx, &place, (&location, node), wanted)?;
        let operand = self.in_place_operand(ctx, inplace, value)?;
        self.interior_invalidations(ctx, target)?;
        self.in_place_dunder(ctx, node, (receiver, inplace), (value, operand))
    }

    /// The augmented store into subscript `target`, whose core is `node`,
    /// through its value getter and `setter`, as the lowering's
    /// `lower_augmented_index` and `lower_augmented_multi_index` order it:
    /// the receiver and each raw index, evaluated once; the right-hand
    /// side; the getter's adaptations of the indexes and its call; its
    /// result held in its `$call_result_tmp_r<N>` slot, which the dunder
    /// `inplace` updates; then the setter's receiver, its adaptations of
    /// the indexes, the slot's value as the setter takes it
    /// ([`Self::augmented_setter_value`]), and the setter's call, its
    /// result numbered after the body's values.
    fn augmented_setter(
        &mut self,
        ctx: &mut Context,
        (target, node): (&HirExpr, &CheckedExpr),
        (plan, setter, inplace): (
            &CheckedSubscriptStore,
            &CheckedCallContract,
            &CheckedCallContract,
        ),
        value: &HirExpr,
    ) -> Result<(), EmitError> {
        let location = node.location();
        let lvalue = self.subscript_dlvalue(ctx, (target, node), (&plan.getter, setter))?;
        let operand = self.in_place_operand(ctx, inplace, value)?;
        let element = self.load_subscript(
            ctx,
            (target, node),
            &lvalue,
            (&plan.getter, &plan.operand_ty),
        )?;
        let wanted = inplace
            .receiver_requires_place
            .then_some(Mutability::Mutable);
        let updated = self.receiver_of_place(ctx, &element, (&location, node), wanted)?;
        self.in_place_dunder(ctx, node, (updated, inplace), (value, operand))?;
        self.store_subscript(
            ctx,
            (target, node),
            &lvalue,
            (&plan.getter, setter),
            &element,
        )
    }

    /// The stored `element` as `setter` takes it as its argument `source`,
    /// as the lowering's `augmented_setter_value` passes it: one the setter
    /// neither owns nor adapts read, by its slot's immutable reference where
    /// the setter reads it by address, a destructured value first held in a
    /// `$mat_r<N>` slot; else the value taken, or its slot's reference
    /// where the conversion reads its source by address, through the
    /// setter's adjustments, the result held in a call-result slot of its
    /// own and passed as that slot's reference where a `read` setter reads
    /// it by address.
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
                StoredElement::Value(value) => match self.value_tys.get(&value).cloned() {
                    Some(ty) if by_address && !matches!(ty.kind(), TyKind::Ref(_)) => {
                        held = self.materialized_place(ctx, value, &ty)?;
                        &held
                    }
                    _ => return Ok(value),
                },
            };
            return self.receiver_of_place(
                ctx,
                place,
                (&location, node),
                by_address.then_some(Mutability::Immutable),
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
            StoredElement::Slot(slot) if converts_by_address => {
                self.receiver_of_place(ctx, slot, (&location, node), Some(Mutability::Immutable))?
            }
            StoredElement::Slot(slot) => {
                let Some(ty) = slot.ty.clone() else {
                    return self.refuse("expr.untyped");
                };
                self.forward_slot(ctx, slot.root, ty, (&location, Some(slot.root)))?
            }
        };
        let parameter_ty = argument.map(|argument| &argument.parameter_ty);
        let value = self.value_adjustments(ctx, adjustments, parameter_ty, (value, &location))?;
        if owned || !by_address {
            return Ok(value);
        }
        let Some(ty) = self.value_tys.get(&value).cloned() else {
            return Ok(value);
        };
        let Some(reg) = self.value_regs.get(&value).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let held = self.call_result_slot(ctx, value, (reg, &ty))?;
        let place = MirPlace::root(held, Some(ty));
        self.receiver_of_place(ctx, &place, (&location, node), Some(Mutability::Immutable))
    }

    /// `expression` under the borrows over it, as the lowering's node
    /// handle looks through them.
    fn unborrowed<'e>(&self, expression: &'e HirExpr) -> &'e HirExpr {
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
    /// getter returned, as the lowering's `write_subscript_reference`
    /// stores it: the value after the getter, the target's interior
    /// invalidations, the old `element` destroyed, then the write.
    fn write_through(
        &mut self,
        ctx: &mut Context,
        (target, node): (&HirExpr, &CheckedExpr),
        handle: Value,
        (value, element): (&HirExpr, &Ty),
    ) -> Result<(), EmitError> {
        let src = self.value(ctx, value)?;
        self.interior_invalidations(ctx, target)?;
        self.destroy_pointee(ctx, handle, element, &node.location())?;
        let op = RefStoreOp::new(ctx, src, handle, None).get_operation();
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// `handle` read through each reference it holds until it is a
    /// reference to `target`, as the lowering's `peel_reference_handle_to`
    /// peels it at `location`.
    fn peel_handle(
        &mut self,
        ctx: &mut Context,
        mut handle: Value,
        target: &Ty,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        while let Some(TyKind::Ref(outer)) = self.value_tys.get(&handle).map(Ty::kind) {
            if outer.referent == *target {
                break;
            }
            let TyKind::Ref(inner) = outer.referent.kind() else {
                break;
            };
            let ty = Ty::new(TyKind::Ref(inner.clone()));
            let read_ty = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
            let read = self.fresh(location, None);
            let op = RefLoadOp::new(ctx, handle, None, read_ty).get_operation();
            self.define(ctx, op, &[read]);
            handle = op.deref(ctx).get_result(0);
            self.value_tys.insert(handle, ty);
        }
        Ok(handle)
    }

    /// The store of `value` into subscript `target`, whose core is
    /// `node`, through the `__setitem__` the check selected, as the
    /// lowering's `lower_subscript_set` builds it: the setter opened with
    /// the value ([`Self::setter_value`]) evaluated after its indexes, then
    /// called ([`Self::close_setter`]).
    fn setter_store(
        &mut self,
        ctx: &mut Context,
        (target, node): (&HirExpr, &CheckedExpr),
        value: &HirExpr,
    ) -> Result<(), EmitError> {
        let (setter, stored) =
            self.open_setter(ctx, (target, node), |this, ctx, contract, source| {
                this.setter_value(ctx, (node, contract), source, value)
            })?;
        self.close_setter(ctx, setter, (stored, Some(value)))
    }

    /// Call the open `setter` over `stored`, the last keyword argument it
    /// takes, as the lowering's `emit_subscript_set` builds the store and
    /// `call_subscript_accessors` makes it a call: the indexes', the
    /// `value`'s when the store evaluated one, and the target's interior
    /// invalidations; then the call, its result numbered after the body's
    /// values.
    fn close_setter(
        &mut self,
        ctx: &mut Context,
        setter: OpenSetter<'_, '_>,
        (stored, value): (Value, Option<&HirExpr>),
    ) -> Result<(), EmitError> {
        let OpenSetter {
            target,
            node,
            indexes,
            mut call,
            ..
        } = setter;
        call.written.push(stored);
        let span = self
            .value_spans
            .get(&call.receiver)
            .map_or_else(|| node.location(), |(span, _)| span.clone());
        self.accessor(
            ctx,
            node,
            call,
            (ResultRegister::Late(span), Ty::none()),
            |this, ctx| {
                let indexes = indexes.iter().filter_map(|index| child(target, *index));
                for operand in indexes.chain(value) {
                    this.interior_invalidations(ctx, operand)?;
                }
                this.interior_invalidations(ctx, target)
            },
        )?;
        Ok(())
    }

    /// The value `value` a store through setter `contract` of subscript
    /// `node` passes as the argument `source`, as the lowering's
    /// `lower_subscript_set` lowers it outside the setter's setup: the
    /// call operand its binding takes, an `@implicit` conversion's result
    /// passed by address where the setter reads it so, else the
    /// conversion's result as an argument no binding reads, materialized
    /// at the element's type. A converted value the setter adapts further,
    /// or one no implicit construction converts, is refused
    /// (`store.converted_value`).
    fn setter_value(
        &mut self,
        ctx: &mut Context,
        (node, contract): (&CheckedExpr, &CheckedCallContract),
        source: CheckedCallArgumentSource,
        value: &HirExpr,
    ) -> Result<Value, EmitError> {
        let bound = binding(node, source);
        let by_address = bound == Some(OperandBinding::Read { by_address: true });
        let mut outside = CallSetup::default();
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
                self.temporary_operand(ctx, &mut outside, (value, value), bound, true)
            } else {
                self.call_operand_at(ctx, &mut outside, value, None)
            }
        } else {
            self.call_operand_at(ctx, &mut outside, value, bound)
        };
        outside.close(self, ctx);
        let mut stored = stored?;
        if let Some(ty) = &node.ty {
            let at = self
                .tables
                .expression(value.node)
                .map_or_else(|| node.location(), CheckedExpr::location);
            stored = self.materialize_at(ctx, stored, ty, &at)?;
        }
        self.yield_stored(ctx, value, stored)?;
        Ok(stored)
    }

    /// The call of `getter`, the accessor a store into subscript `target`,
    /// whose core is `node`, reads its place through, as the lowering's
    /// `lower_subscript_reference_set` and `multi_index_reference_handle`
    /// build it: the receiver where written, addressed as the getter takes
    /// it; each index's raw value, then each adapted for the getter
    /// ([`Self::adapted_index`]); the getter's boundary invalidations; then
    /// its call, its result typed as the getter returns it.
    fn store_getter(
        &mut self,
        ctx: &mut Context,
        (target, node): (&HirExpr, &CheckedExpr),
        getter: &CheckedCallContract,
        held: bool,
    ) -> Result<Value, EmitError> {
        let (object, indexes, sources) = self.subscript_operands(node)?;
        let Some(receiver) = child(target, object) else {
            return self.refuse("call.operand");
        };
        let shape = self.accessor_shape(target, (node, getter), &sources)?;
        let lends = self.accessor_lends(&shape, getter)?;
        let receiver = self.receiver(ctx, getter, receiver, lends)?;
        let raw = self.raw_indexes(
            ctx,
            target,
            (&indexes, &sources),
            [Some(getter), None],
            held.then_some(&shape),
        )?;
        let mut written = Vec::new();
        for ((operand, value, held), source) in raw.into_iter().zip(&sources) {
            written.push(self.adapted_index(
                ctx,
                (getter, None),
                *source,
                (operand, value),
                &held,
            )?);
        }
        let call = AccessorCall {
            contract: getter,
            shape,
            receiver,
            written,
            edge: AccessorEdge::AtCall,
        };
        let location = node.location();
        self.accessor(
            ctx,
            node,
            call,
            (ResultRegister::Bounded, getter.result_ty.clone()),
            |this, ctx| this.call_boundary(ctx, getter, &location),
        )
    }

    /// The raw values of subscript `target`'s index nodes `indexes`, each
    /// serving its source among `sources`, as the lowering's
    /// `lower_augmented_argument_source` evaluates each once for the
    /// accessors `accessors` with none of either's adjustments: a call's
    /// reference result read through its handle and copied, any other the
    /// value of its core. When `held`, by the shape of the getter's call, a
    /// temporary either accessor reads by address is held in a hidden
    /// `$mat_r<N>` slot of its own ([`Self::hold_index`]), and an index the
    /// getter collects is held by its place, a temporary's being such a
    /// slot. An index either accessor takes as a place is held by its place
    /// ([`Self::retained_index`]).
    fn raw_indexes<'e>(
        &mut self,
        ctx: &mut Context,
        target: &'e HirExpr,
        (indexes, sources): (&[CheckedNodeId], &[CheckedCallArgumentSource]),
        accessors: [Option<&CheckedCallContract>; 2],
        held: Option<&AccessorShape<'_>>,
    ) -> Result<Vec<(&'e HirExpr, Value, Held)>, EmitError> {
        let mut raw = Vec::new();
        for (written, (index, source)) in indexes.iter().zip(sources).enumerate() {
            let collected = held.is_some_and(|shape| shape.filled.gathers(written));
            let Some(operand) = child(target, *index) else {
                return self.refuse("call.operand");
            };
            let retained = accessors
                .iter()
                .flatten()
                .any(|accessor| requires_place(accessor, *source));
            let retained = retained || collected;
            let read = self
                .converted(operand)
                .map_or(operand, |(_, source)| source);
            if retained && (self.lends_place(read) || self.reaches_reference_result(read)) {
                let (value, place) = self.retained_index(ctx, read, (accessors[0], *source))?;
                let held = if collected {
                    Held::Collected(place)
                } else {
                    Held::Place(place)
                };
                raw.push((operand, value, held));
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
                let ty = reference.referent.clone();
                let handle = self.reference_handle(ctx, call, reference)?;
                let read_ty = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
                let read = self.fresh(&location, None);
                let op = RefLoadOp::new(ctx, handle, None, read_ty).get_operation();
                self.define(ctx, op, &[read]);
                let read = op.deref(ctx).get_result(0);
                self.value_tys.insert(read, ty.clone());
                self.copy_read(ctx, read, &ty, (&location, None))?
            } else {
                let core = self.core(operand);
                self.value(ctx, core)?
            };
            if collected
                && let Some(ty) = self.value_tys.get(&value).cloned()
                && owns_droppable_storage(&ty)
            {
                let place = self.materialized_place(ctx, value, &ty)?;
                let Some(location) = self
                    .tables
                    .expression(operand.node)
                    .map(CheckedExpr::location)
                else {
                    return self.refuse("expr.unchecked");
                };
                let value = self.reload(ctx, &place, &location)?;
                raw.push((operand, value, Held::Collected(place)));
                continue;
            }
            if held.is_some()
                && self.held_by_address(value, *source, accessors)
                && let Some(ty) = self.value_tys.get(&value).cloned()
            {
                let (value, held) =
                    self.hold_index(ctx, operand, (value, &ty), (accessors[0], *source))?;
                raw.push((operand, value, held));
                continue;
            }
            raw.push((operand, value, Held::No));
        }
        Ok(raw)
    }

    /// The raw index `operand`, serving `source`, which an accessor takes as
    /// a place, and that place, as the lowering's
    /// `lower_augmented_argument_source` retains it: the place's reference
    /// where its read would lie when the `first` accessor takes one, since
    /// `address_definition` turns the read into it; else its read. The next
    /// accessor reads the place again ([`Self::adapted_index`]).
    fn retained_index(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
        (first, source): (Option<&CheckedCallContract>, CheckedCallArgumentSource),
    ) -> Result<(Value, MirPlace), EmitError> {
        let Some(node) = self.tables.expression(operand.node) else {
            return self.refuse("expr.unchecked");
        };
        let place = self.lvalue(ctx, operand)?;
        let binds_root = self.ref_bindings.contains(&place.root);
        let ty = place_value_ty(&place, binds_root).cloned();
        let ty = ty.unwrap_or_else(Ty::error);
        let wanted = first.and_then(|first| index_address(first, source, &ty));
        let location = node.location();
        if self.reaches_reference_result(operand) || self.takes_ops(operand) {
            let value = self.receiver_of_place(ctx, &place, (&location, node), wanted)?;
            return Ok((value, place));
        }
        let holds = place_holds_reference(&place, binds_root);
        let value = match wanted {
            Some(wanted) if holds => {
                self.stored_handle_operand(ctx, (&place, wanted), &location)?
            }
            Some(wanted) if !self.whole_reference_parameter(&place) => {
                let handle_ty = self.place_handle_ty(&place, wanted)?;
                self.place_reference(ctx, &place, &handle_ty, (&location, read_origin(&place)))?
            }
            _ => self.value(ctx, self.core(operand))?,
        };
        Ok((value, place))
    }

    /// The operand at `place` read again at `location` once an accessor may
    /// have written it, as the lowering's `reload_augmented_source` reads
    /// it: a `ref` binding's referent through the reference its slot holds
    /// ([`Self::referent`]), any other place's load.
    pub fn reload(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let binds_root = self.ref_bindings.contains(&place.root);
        let (Some(slot_ty), Some(ty)) = (&place.ty, place_value_ty(place, binds_root).cloned())
        else {
            return self.refuse("expr.untyped");
        };
        let value = if place_holds_reference(place, binds_root) {
            self.referent(ctx, place.root, (slot_ty, &ty), location)?
        } else {
            self.load_place(ctx, place, &ty, (location, place.root))?
        };
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The indexes of `lvalue`, subscript `target`'s, each as accessor
    /// `contract`, called after `earlier`, takes it
    /// ([`Self::adapted_index`]), and the source each serves.
    fn adapted_indexes(
        &mut self,
        ctx: &mut Context,
        target: &HirExpr,
        lvalue: &SubscriptDLValue,
        (contract, earlier): (&CheckedCallContract, Option<&CheckedCallContract>),
    ) -> Result<(Vec<Value>, Vec<CheckedCallArgumentSource>), EmitError> {
        let (mut written, mut sources) = (Vec::new(), Vec::new());
        for (index, source, value, held) in &lvalue.indexes {
            let (source, operand) = (*source, child(target, *index));
            let Some(operand) = operand else {
                return self.refuse("call.operand");
            };
            written.push(self.adapted_index(
                ctx,
                (contract, earlier),
                source,
                (operand, *value),
                held,
            )?);
            sources.push(source);
        }
        Ok((written, sources))
    }

    /// The raw index `value` of `operand`, serving `source`, as accessor
    /// `contract` takes it, as the lowering's
    /// `apply_checked_call_value_adjustments` and `address_index_operand`
    /// adapt it: through the adjustments the check froze for it, or
    /// materialized at its parameter's type when there are none; then, when
    /// the accessor reads it by address, held in a hidden `$mat_r<N>` slot
    /// and passed as that slot's reference. A raw index `held` for both
    /// accessors ([`Self::hold_index`]) is passed as the slot's reference
    /// when it is one, else adapted from the slot's load; an accessor that
    /// would adapt the reference, or take the load's own reference, is
    /// refused (`aug.held_index`). An index held by its place
    /// ([`Self::retained_index`]) is addressed or read there afresh by an
    /// accessor that takes the place, or once `earlier`, the accessor
    /// called before this one, may have written it, as the lowering's
    /// `setter_rereads_index` decides; else an accessor takes what the
    /// index was read as. One `earlier` collected is read again, since the
    /// collector took over the value it read.
    fn adapted_index(
        &mut self,
        ctx: &mut Context,
        (contract, earlier): (&CheckedCallContract, Option<&CheckedCallContract>),
        source: CheckedCallArgumentSource,
        (operand, mut value): (&HirExpr, Value),
        held: &Held,
    ) -> Result<Value, EmitError> {
        let Some(location) = self
            .tables
            .expression(operand.node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let argument = contract
            .arguments
            .iter()
            .find(|argument| argument.source == source);
        let parameter_ty = argument.map(|argument| argument.parameter_ty.clone());
        let adjustments = contract
            .boundary
            .arguments
            .iter()
            .find(|argument| argument.source == source)
            .map_or(&[][..], |argument| argument.adjustments.as_slice());
        let by_address = OperandBinding::of_argument(contract, source)
            == Some(OperandBinding::Read { by_address: true });
        if let Held::Place(place) | Held::Collected(place) = held {
            let retains = requires_place(contract, source) || matches!(held, Held::Collected(_));
            let reread = earlier.is_some_and(|earlier| retains || writes_index(earlier, source));
            let addressed = self
                .value_tys
                .get(&value)
                .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)));
            if addressed && !reread {
                return Ok(value);
            }
            let binds_root = self.ref_bindings.contains(&place.root);
            let holds = place_holds_reference(place, binds_root);
            let ty = place_value_ty(place, binds_root).cloned();
            let ty = ty.unwrap_or_else(Ty::error);
            if let Some(wanted) = index_address(contract, source, &ty) {
                if holds {
                    return self.stored_handle_operand(ctx, (place, wanted), &location);
                }
                let Some(node) = self.tables.expression(operand.node) else {
                    return self.refuse("expr.unchecked");
                };
                return self.receiver_of_place(ctx, place, (&location, node), Some(wanted));
            }
            if reread {
                value = self.reload(ctx, place, &location)?;
            }
        }
        if matches!(held, Held::Reference) {
            if !adjustments.is_empty() || !by_address {
                return self.refuse("aug.held_index");
            }
            return Ok(value);
        }
        let raw = value;
        let mut value =
            self.value_adjustments(ctx, adjustments, parameter_ty.as_ref(), (value, &location))?;
        if adjustments.is_empty()
            && let Some(ty) = &parameter_ty
        {
            value = self.materialize_at(ctx, value, ty, &location)?;
        }
        if !by_address {
            return Ok(value);
        }
        if matches!(held, Held::Loaded) && value == raw {
            return self.refuse("aug.held_index");
        }
        let Some(ty) = self.value_tys.get(&value).cloned() else {
            return Ok(value);
        };
        if argument.is_some_and(|argument| addressed_operand(&ty, &argument.parameter_ty).is_some())
        {
            return Ok(value);
        }
        self.materialize_in_slot(ctx, operand, value, &ty)
    }

    /// The raw index `value`, typed `ty`, of `operand` held in a hidden
    /// `$mat_r<N>` slot of its own for both accessors, as the lowering's
    /// `hold_shared_temporary` holds it: the slot's reference when the
    /// first accessor, `first`, passes the slot as it is at `source`, as
    /// the lowering's `address_definition` makes the slot's load one; else
    /// the slot's load, which each accessor adapts.
    fn hold_index(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
        (value, ty): (Value, &Ty),
        (first, source): (Option<&CheckedCallContract>, CheckedCallArgumentSource),
    ) -> Result<(Value, Held), EmitError> {
        let Some(location) = self
            .tables
            .expression(operand.node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let place = self.materialized_place(ctx, value, ty)?;
        let slot = place.root;
        if first.is_some_and(|contract| passes_as_is(contract, source, ty)) {
            let handle_ty = self.place_handle_ty(&place, Mutability::Immutable)?;
            let reference = self.place_reference(ctx, &place, &handle_ty, (&location, slot))?;
            return Ok((reference, Held::Reference));
        }
        let loaded = self.load_place(ctx, &place, ty, (&location, slot))?;
        self.value_tys.insert(loaded, ty.clone());
        Ok((loaded, Held::Loaded))
    }

    /// Whether either of `accessors` reads the raw index `value`, serving
    /// `source`, by the address of a temporary, as the lowering's
    /// `hold_shared_temporary` holds one for both in a slot of its own.
    fn held_by_address(
        &self,
        value: Value,
        source: CheckedCallArgumentSource,
        accessors: [Option<&CheckedCallContract>; 2],
    ) -> bool {
        let Some(ty) = self.value_tys.get(&value) else {
            return false;
        };
        accessors.into_iter().flatten().any(|contract| {
            OperandBinding::of_argument(contract, source)
                == Some(OperandBinding::Read { by_address: true })
                && contract
                    .arguments
                    .iter()
                    .find(|argument| argument.source == source)
                    .is_some_and(|argument| addressed_operand(ty, &argument.parameter_ty).is_none())
        })
    }
}

/// An element a setter stores: an augmented store's updated one, in its
/// call-result slot, or a destructured one, which no slot holds.
#[derive(Clone, Copy)]
enum StoredElement<'p> {
    Slot(&'p MirPlace),
    Value(Value),
}

/// How a raw subscript index is held for the getter and the setter it is
/// evaluated once for: in a slot of its own ([`Emitter::hold_index`]), or
/// by the place an accessor takes it as ([`Emitter::retained_index`]) or a
/// getter collects it from.
#[derive(Clone)]
enum Held {
    No,
    Reference,
    Loaded,
    Place(MirPlace),
    Collected(MirPlace),
}

/// How mutable a reference to the place of an index typed `ty` `contract`
/// takes at `source`: a mutable one as a place, an immutable one read by
/// address as it is, none by value.
fn index_address(
    contract: &CheckedCallContract,
    source: CheckedCallArgumentSource,
    ty: &Ty,
) -> Option<Mutability> {
    if requires_place(contract, source) {
        Some(Mutability::Mutable)
    } else {
        passes_as_is(contract, source, ty).then_some(Mutability::Immutable)
    }
}

/// Whether `contract` takes the index at `source` as a place.
fn requires_place(contract: &CheckedCallContract, source: CheckedCallArgumentSource) -> bool {
    contract
        .arguments
        .iter()
        .any(|argument| argument.source == source && argument.requires_place)
}

/// Whether `contract` may write the index at `source`, as the lowering's
/// `checked_call_source_mutates` decides.
fn writes_index(contract: &CheckedCallContract, source: CheckedCallArgumentSource) -> bool {
    contract.arguments.iter().any(|argument| {
        argument.source == source
            && matches!(
                argument.convention,
                Some(ArgConvention::Mut | ArgConvention::Ref | ArgConvention::Out)
            )
    })
}

/// Whether `contract` passes an index typed `ty` at `source` as it is, by
/// address: read by address, with no adjustment and no literal to
/// materialize.
fn passes_as_is(
    contract: &CheckedCallContract,
    source: CheckedCallArgumentSource,
    ty: &Ty,
) -> bool {
    let adjusted = contract
        .boundary
        .arguments
        .iter()
        .any(|argument| argument.source == source && !argument.adjustments.is_empty());
    let materialized = contract
        .arguments
        .iter()
        .find(|argument| argument.source == source)
        .is_some_and(|argument| literal_materializes_to(ty, &argument.parameter_ty));
    OperandBinding::of_argument(contract, source) == Some(OperandBinding::Read { by_address: true })
        && !adjusted
        && !materialized
}
