//! Destructuring assignments, `a, b = t`: upstream's tuple unpacking.
//!
//! Each destination is formed first, then the tuple; then each element is
//! read through `Tuple.__getitem_param__`, called on the tuple's address,
//! and stored into its destination. The elements of a temporary are taken
//! out of it, as upstream's `TupleNode::getConsumedElements` takes them,
//! and the temporary is marked destroyed; the elements of a tuple some
//! place holds are copied, or bound by reference.
//!
//! A target the check desugars (a `Sequence`) and an element without an
//! accessor are refused by label.

use std::collections::VecDeque;

use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::ast::{ArgConvention, BindingMode};
use mojito_ast::call::CompileTimeParam;
use mojito_checked::checked::{
    CheckedExpr, CheckedOp, CheckedSubscriptLValue, CheckedTarget, CheckedTargetKind,
    CheckedTupleUnpackElement,
};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::call_bindings::lends_receiver_immutably;
use mojito_dialect::import::pointer_conversion;
use mojito_dialect::lit::ownership::MarkDestroyedOp;
use mojito_dialect::lit::var::RefLoadOp;
use mojito_dialect::mojito::call::import_param_args;
use mojito_dialect::mojito::lifecycle::PointerTakeOp;
use mojito_dialect::place::{Place, PlaceLoan};
use mojito_dialect::value::{CallParamArg, Const};
use mojito_hir::hir::HirExpr;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{Ty, TyKind};

use crate::calls::CallTarget;
use crate::emitter::{EmitError, Emitter};
use crate::methods::{lends_mutably, lent};
use crate::origin_loans::reference_binding_loans;
use crate::stores::{OpenSetter, element_store};

impl<'a> Emitter<'a> {
    /// The destructuring of `value` into `target` by the extraction plan
    /// `plan`: the destination of each of `places`, the target's place leaves;
    /// the tuple; then its elements. `declared` holds the slot of each leaf
    /// the target declares. A tuple whose elements were taken out of it is
    /// marked destroyed, so its own destructor does not run.
    pub fn destructure<'e>(
        &mut self,
        ctx: &mut Context,
        (target, plan): (&CheckedTarget, &[CheckedTupleUnpackElement]),
        (places, value): (&'e [HirExpr], &'e HirExpr),
        declared: &[VarId],
    ) -> Result<(), EmitError>
    where
        'a: 'e,
    {
        let CheckedTargetKind::Tuple(items) = &target.kind else {
            return self.refuse("destructure.sequence");
        };
        let destinations = places
            .iter()
            .map(|place| self.leaf_destination(ctx, place))
            .collect::<Result<_, _>>()?;
        let Some(location) = self
            .tables
            .expression(value.node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let source = self.destructured_source(ctx, value, plan)?;
        let mut unpacking = Unpacking {
            destinations,
            declared: declared.iter().copied().collect(),
            loans: self.aggregate_borrows(ctx, value)?,
            location,
        };
        self.destructure_elements(ctx, (items, plan), (&source, &source), &mut unpacking)?;
        if plan.iter().any(|element| element.consumed) {
            let (reference, attr, steps) = self.place_operand(ctx, &source)?;
            let op = MarkDestroyedOp::new(ctx, reference, Some(attr)).get_operation();
            self.define_after_steps(ctx, steps, op, &[]);
        }
        Ok(())
    }

    /// The destination place leaf `place` names, its receiver and indexes
    /// evaluated now: a name's slot, a subscript's setter, or the place a
    /// field or a getter's reference designates.
    fn leaf_destination<'e>(
        &mut self,
        ctx: &mut Context,
        place: &'e HirExpr,
    ) -> Result<Destination<'e, 'a>, EmitError>
    where
        'a: 'e,
    {
        let (used, borrow) = self.used(place, "destructure")?;
        let Some(node) = self.tables.expression(used.node) else {
            return self.refuse("expr.unchecked");
        };
        if matches!(node.op, CheckedOp::Identifier(..)) {
            let Some(ty) = node.place_ty.clone().or_else(|| node.ty.clone()) else {
                return self.refuse("expr.untyped");
            };
            return Ok(Destination::Name(place, self.local_slot(node)?, ty));
        }
        if let Some(CheckedSubscriptLValue::Set { .. }) = node.op.subscript_lvalue() {
            let (setter, ()) = self.open_setter(ctx, (used, node), |_, _, _, _| Ok(()))?;
            return Ok(Destination::Setter(Box::new(setter)));
        }
        let designated = match element_store(node) {
            Some(plan) => self.element_place(ctx, (used, node), plan, borrow == Some(true))?,
            None => self.lvalue(ctx, place)?,
        };
        Ok(Destination::Place(place, designated))
    }

    /// The place the elements of tuple `value` are read from: the slot a
    /// temporary is held in, under the owner the check minted for it, else
    /// the place `value` designates, one a reference reaches included.
    fn destructured_source(
        &mut self,
        ctx: &mut Context,
        value: &HirExpr,
        plan: &[CheckedTupleUnpackElement],
    ) -> Result<Place, EmitError> {
        let Some(owner) = plan.first().and_then(|element| element.temporary) else {
            return self.lvalue(ctx, value);
        };
        let tuple = self.value(ctx, value)?;
        let ty = self.value_or_node_ty(ctx, tuple, value.node)?;
        let (Some(ty), Some(reg)) = (ty, self.value_regs.get(&tuple).copied()) else {
            return self.refuse("expr.untyped");
        };
        let place = if self.indirect_result(value) {
            let slot = self.call_result_slot(ctx, tuple, (reg, ty))?;
            Place::root(slot, Some(ty))
        } else {
            self.materialized_place(ctx, tuple, ty)?
        };
        self.owner_slots.insert(owner, place.root);
        Ok(place)
    }

    /// Bind each of `items` from its element of the tuple at `source`, by
    /// `plan`. `root` is the place a reference to an element borrows: the
    /// whole destructured tuple's, or that of the nested one taken out of it.
    fn destructure_elements(
        &mut self,
        ctx: &mut Context,
        (items, plan): (&[CheckedTarget], &[CheckedTupleUnpackElement]),
        (source, root): (&Place, &Place),
        unpacking: &mut Unpacking<'_, 'a>,
    ) -> Result<(), EmitError> {
        for (item, element) in items.iter().zip(plan) {
            // `_` reads no element, unless it takes one, which destroys it.
            if matches!(item.kind, CheckedTargetKind::Discard) && !element.consumed {
                continue;
            }
            let Some(reference) = &element.reference else {
                return self.refuse("destructure.accessor");
            };
            let location = unpacking.location.clone();
            let handle = self.element_reference(ctx, source, (element, reference), &location)?;
            match &item.kind {
                CheckedTargetKind::Tuple(inner) => {
                    let nested = (inner.as_slice(), element.elements.as_slice());
                    let owner = element.elements.first().and_then(|inner| inner.temporary);
                    if let Some(owner) = owner.filter(|_| element.consumed) {
                        let taken =
                            self.take_element(ctx, handle, (element, reference), &location)?;
                        let place =
                            self.materialized_place(ctx, taken, self.imported(ctx, &element.ty)?)?;
                        self.owner_slots.insert(owner, place.root);
                        self.destructure_elements(ctx, nested, (&place, &place), unpacking)?;
                    } else {
                        let place =
                            self.nested_source(ctx, handle, reference, (root, &location))?;
                        self.destructure_elements(ctx, nested, (&place, root), unpacking)?;
                    }
                }
                CheckedTargetKind::Declare {
                    mode: BindingMode::Ref | BindingMode::Immutable,
                    binding_ty,
                    ..
                } => {
                    let leaf = self.declared_leaf(
                        unpacking,
                        self.imported_option(ctx, binding_ty.as_ref())?,
                    )?;
                    self.bind_element_reference(ctx, leaf, handle, (root, &location))?;
                }
                CheckedTargetKind::Declare { binding_ty, .. } => {
                    let leaf = self.declared_leaf(
                        unpacking,
                        self.imported_option(ctx, binding_ty.as_ref())?,
                    )?;
                    let value = self.element_value(
                        ctx,
                        handle,
                        (element, reference),
                        (source.root, &location),
                    )?;
                    self.store_element(ctx, leaf, value, (element, unpacking))?;
                }
                CheckedTargetKind::Place(_) => {
                    let value = self.element_value(
                        ctx,
                        handle,
                        (element, reference),
                        (source.root, &location),
                    )?;
                    self.store_into_destination(ctx, value, (element, unpacking))?;
                }
                CheckedTargetKind::Discard => {
                    self.take_element(ctx, handle, (element, reference), &location)?;
                }
                CheckedTargetKind::Sequence(_) => return self.refuse("destructure.sequence"),
            }
        }
        Ok(())
    }

    /// The reference to `element` of the tuple at `source`: the call of its
    /// accessor on the tuple's address, which the accessor's `ref self`
    /// takes as mutable as the reference it returns. The element's index is
    /// bound to the accessor's parameter and passed by no operand, so its
    /// constant is numbered but not built.
    fn element_reference(
        &mut self,
        ctx: &mut Context,
        source: &Place,
        (element, reference): (&CheckedTupleUnpackElement, &RefTy),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let Some(accessor) = &element.accessor else {
            return self.refuse("destructure.accessor");
        };
        let Some(declaration) = self.declarations.function(accessor) else {
            return self.refuse("call.undeclared");
        };
        debug_assert_eq!(declaration.receiver_convention, Some(ArgConvention::Ref));
        let writes = reference.mutability == Mutability::Mutable;
        let lends = lends_receiver_immutably(declaration, writes);
        self.fresh(location, None);
        let dest = self.fresh(location, None);
        let handle_ty = self.place_handle_ty(ctx, source, reference.mutability.clone())?;
        let receiver = self.place_reference(
            ctx,
            source,
            lent(ctx, handle_ty, lends),
            (location, source.root),
        )?;
        let callee = self.callee_symbol(ctx, accessor, &element.instantiated_args)?;
        let arguments: Vec<CallParamArg> = element
            .param_decls
            .iter()
            .filter(|decl| decl.is_argument_binder(&element.param_decls))
            .map(|decl| CallParamArg {
                name: Some(CompileTimeParam::keyword(decl).to_string()),
                value: None,
                expr: None,
            })
            .collect();
        let (param_args, _) =
            import_param_args(ctx, &arguments).map_err(|error| self.failed(&error))?;
        let target = CallTarget::Function {
            callee,
            param_args,
            receiver: None,
        };
        let ty = Ty::new(TyKind::Ref(reference.clone()));
        self.call_op(
            ctx,
            target,
            vec![receiver],
            (dest, self.imported(ctx, &ty)?),
            (None, None),
        )
    }

    /// The value of `element` its leaf owns: taken out of the tuple rooted
    /// at slot `root` when the plan consumes it, else read through `handle`
    /// and copied.
    fn element_value(
        &mut self,
        ctx: &mut Context,
        handle: Value,
        (element, reference): (&CheckedTupleUnpackElement, &RefTy),
        (root, location): (VarId, &SourceSpan),
    ) -> Result<Value, EmitError> {
        if element.consumed {
            return self.take_element(ctx, handle, (element, reference), location);
        }
        let read = self.fresh(location, Some(root));
        let ty = self.imported(ctx, &element.ty)?;
        let op = RefLoadOp::new(ctx, handle, None, ty).get_operation();
        self.define(ctx, op, &[read]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys
            .insert(value, self.imported(ctx, &element.ty)?);
        self.copy_read(
            ctx,
            value,
            self.imported(ctx, &element.ty)?,
            (location, None),
        )
    }

    /// `element` taken out of its tuple's storage through `handle`, as
    /// upstream's `getConsumedElements` round-trips the reference through a
    /// pointer into an owning one.
    fn take_element(
        &mut self,
        ctx: &mut Context,
        handle: Value,
        (element, reference): (&CheckedTupleUnpackElement, &RefTy),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let pointer_ty = Ty::pointer(
            element.ty.clone(),
            Origin::Untracked { mutable: true },
            &Mutability::Mutable,
            reference.address_space.clone(),
        );
        let ty = self.imported(ctx, &pointer_ty)?;
        let dest = self.fresh(location, None);
        let op = pointer_conversion(ctx, handle, ty);
        self.define(ctx, op, &[dest]);
        let pointer = op.deref(ctx).get_result(0);
        self.value_tys.insert(pointer, ty);
        let zero = Const::Int(0);
        let zero_ty = self.imported(ctx, &Ty::int())?;
        let index = self.constant_at(ctx, location, (Some(zero_ty), None), &zero)?;
        let ty = self.imported(ctx, &element.ty)?;
        let dest = self.fresh(location, None);
        let op = PointerTakeOp::new(ctx, pointer, index, ty, ty).get_operation();
        self.define(ctx, op, &[dest]);
        let taken = op.deref(ctx).get_result(0);
        self.value_tys.insert(taken, ty);
        Ok(taken)
    }

    /// The place of the nested tuple `handle` refers to, whose elements are
    /// read through that reference: held in a hidden `$destr_ref_r<N>`
    /// slot, a `ref` binding borrowing `root`.
    fn nested_source(
        &mut self,
        ctx: &mut Context,
        handle: Value,
        reference: &RefTy,
        (root, location): (&Place, &SourceSpan),
    ) -> Result<Place, EmitError> {
        let Some(reg) = self.value_regs.get(&handle).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let storage = self.imported(ctx, &Ty::new(TyKind::Ref(reference.clone())))?;
        let slot = self.hidden_slot(ctx, handle, (&format!("$destr_ref_r{reg}"), storage))?;
        self.bind_reference(ctx, slot)?;
        let loan = element_loan(root, reference.mutability == Mutability::Mutable);
        let loans = vec![loan];
        self.establish_loans(ctx, slot, &reference_binding_loans(&loans), location)?;
        self.aggregate_loans.insert(slot, loans);
        let mut place = Place::root(slot, Some(storage));
        place.ty = Some(self.imported(ctx, &reference.referent)?);
        place.through = Some(slot);
        Ok(place)
    }

    /// The slot and the type of the next leaf the target declares.
    fn declared_leaf(
        &self,
        unpacking: &mut Unpacking<'_, 'a>,
        ty: Option<TypeHandle>,
    ) -> Result<(VarId, TypeHandle), EmitError> {
        match (unpacking.declared.pop_front(), ty) {
            (Some(slot), Some(ty)) => Ok((slot, ty)),
            _ => self.refuse("destructure.leaf"),
        }
    }

    /// Bind slot `slot`, a `ref` or bare loop leaf typed `ty`, to the
    /// element `handle` refers to, borrowing `root` for as long as the
    /// binding lives.
    fn bind_element_reference(
        &mut self,
        ctx: &mut Context,
        (slot, ty): (VarId, TypeHandle),
        handle: Value,
        (root, location): (&Place, &SourceSpan),
    ) -> Result<(), EmitError> {
        let mutable = lends_mutably(ctx, ty);
        self.bind_reference(ctx, slot)?;
        self.store_binding(ctx, slot, handle, ty)?;
        self.slot_tys.insert(slot, ty);
        let loans = reference_binding_loans(&[element_loan(root, mutable)]);
        self.establish_loans(ctx, slot, &loans, location)
    }

    /// Store `value`, the value of `element`, into slot `slot` typed `ty`,
    /// which takes the destructured value's loans when the element carries
    /// them.
    fn store_element(
        &mut self,
        ctx: &mut Context,
        (slot, ty): (VarId, TypeHandle),
        value: Value,
        (element, unpacking): (&CheckedTupleUnpackElement, &Unpacking<'_, 'a>),
    ) -> Result<(), EmitError> {
        self.store_binding(ctx, slot, value, ty)?;
        self.slot_tys.insert(slot, ty);
        if element.carries_loans && !unpacking.loans.is_empty() {
            let loans = unpacking.loans.clone();
            self.establish_loans(ctx, slot, &loans, &unpacking.location)?;
            self.aggregate_loans.insert(slot, loans);
        }
        Ok(())
    }

    /// Store `value`, the value of `element`, into the next place leaf's
    /// destination.
    fn store_into_destination(
        &mut self,
        ctx: &mut Context,
        value: Value,
        (element, unpacking): (&CheckedTupleUnpackElement, &mut Unpacking<'_, 'a>),
    ) -> Result<(), EmitError> {
        match unpacking.destinations.pop_front() {
            Some(Destination::Name(leaf, slot, ty)) => {
                let location = self.invalidate_leaf(ctx, leaf, slot)?;
                if self.write_through_binding(ctx, slot, value, &location)? {
                    return Ok(());
                }
                self.store_element(
                    ctx,
                    (slot, self.imported(ctx, &ty)?),
                    value,
                    (element, unpacking),
                )
            }
            Some(Destination::Place(leaf, place)) => {
                self.invalidate_leaf(ctx, leaf, place.root)?;
                self.store_into(ctx, &place, value)
            }
            Some(Destination::Setter(setter)) => self.set_element(ctx, *setter, value),
            None => self.refuse("destructure.leaf"),
        }
    }

    /// Make stale what a store into place leaf `leaf`, rooted at slot
    /// `root`, invalidates, returning the leaf's location.
    fn invalidate_leaf(
        &mut self,
        ctx: &mut Context,
        leaf: &HirExpr,
        root: VarId,
    ) -> Result<SourceSpan, EmitError> {
        let invalidations = self
            .tables
            .expression(self.core(leaf).node)
            .map_or_else(Vec::new, |core| core.effects.invalidations.clone());
        let Some(location) = self.tables.expression(leaf.node).map(CheckedExpr::location) else {
            return self.refuse("expr.unchecked");
        };
        self.invalidate(ctx, &invalidations, &location, Some(root))?;
        Ok(location)
    }
}

/// Where a place leaf's element goes, formed before the tuple is evaluated:
/// a name's slot, typed as the name's binding, the place a leaf designates,
/// or an open setter.
enum Destination<'e, 'a> {
    Name(&'e HirExpr, VarId, Ty),
    Place(&'e HirExpr, Place),
    Setter(Box<OpenSetter<'e, 'a>>),
}

/// What one destructuring's leaves share: the destinations of its place
/// leaves and the slots of its declared ones, each in source order, taken
/// as the walk reaches them; the tuple's loans; and its location.
struct Unpacking<'e, 'a> {
    destinations: VecDeque<Destination<'e, 'a>>,
    declared: VecDeque<VarId>,
    loans: Vec<PlaceLoan>,
    location: SourceSpan,
}

/// The loan a reference to an element takes on the tuple at `root`.
fn element_loan(root: &Place, mutable: bool) -> PlaceLoan {
    PlaceLoan {
        place: root.clone(),
        mutable,
        interior: None,
        shared: false,
        setup: false,
    }
}
