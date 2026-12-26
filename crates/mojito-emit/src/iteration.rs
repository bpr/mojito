//! A `for` loop's iteration protocol, as upstream's `emitForStmt` builds it:
//! the iterable's `__iter__` called once as a member call, the iterator's
//! raising `__next__` called each time round inside the loop's `try`, whose
//! handler leaves the loop, and the loop target bound to each element.
//!
//! The protocol is spelled as four HIR instructions: the borrow of the source,
//! the call of `__iter__`, the call of `__next__`, and the binding of its
//! result. Both calls go through the ordinary method-call target rule
//! ([`Emitter::method_call_target`]), over the contracts the check records for
//! them ([`IterationProtocol::prepare_contract`],
//! [`CheckedIteratorCall::contract`]). Every register but a borrowed source's
//! handle is unspanned.

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedIterationBinding, CheckedIteratorCall, CheckedOp, IterationBindingAction, IterationMode,
    IterationProtocol,
};
use mojito_common::slot::VarId;
use mojito_common::token::{DUMMY_SPAN, SourceSpan};
use mojito_dialect::hlcf::ops::{BreakOp, UnreachableOp, loop_label_name, set_label};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::ops::{
    ELSE_REGION, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp, TryYieldOp,
};
use mojito_dialect::lit::var::{Access, RefLoadOp, RefStoreOp};
use mojito_dialect::mojito::slot::VarStoreAttr;
use mojito_dialect::mojito::{PayloadErrorSlot, TryErrorSlotsAttr};
use mojito_dialect::place::{LoopLabel, Place, PlaceLoan, TryLabel, place_value_ty};
use mojito_dialect::types::import_type;
use mojito_hir::hir::HirExpr;
use mojito_types::origin::{Mutability, Origin, OriginSeg, OwnerId, RefTy};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use crate::emitter::{EmitError, Emitter, TryTarget};
use crate::methods::lent;
use crate::origin_loans::{interior_origin, view_type_interior_loans};
use crate::stmts::terminator_op;

impl Emitter<'_> {
    /// `BorrowIter`: bind the borrowed iteration source `expression` into its
    /// retained-source slot `dest`. The slot holds an immutable reference to
    /// the whole source, its origin `origin` up to its first `Interior`
    /// segment, and is a `ref` binding no read goes through; the source is
    /// never copied. The slot's loan on the source is mutable as `mutable` and
    /// carries the canonical interior when `origin` names one.
    ///
    /// A source the check materialized (a value pack's `for v in values`)
    /// is first stored in its owner's slot, which is then the place. A
    /// reference a call returns or a conditional selects is held as it is
    /// ([`Self::reference_binding`]), loaning every place `origin` names, and
    /// so is a subscript's at an origin that is no single place. A field
    /// below such a subscript loans each place `origin` names, and none for
    /// an untracked origin.
    pub fn borrow_iteration_source(
        &mut self,
        ctx: &mut Context,
        (dest, expression): (VarId, &HirExpr),
        origin: &Origin,
        mutable: bool,
    ) -> Result<(), EmitError> {
        if let Some(temporary) = self.tables.materialized_temporary(expression.node) {
            self.stored_temporary(ctx, expression, temporary)?;
        }
        let returned = self
            .read_reference(expression)
            .and_then(|(_, call)| self.tables.expression(call.node))
            .filter(|node| {
                !matches!(origin, Origin::Place(_))
                    || !matches!(
                        node.op,
                        CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                    )
            });
        if let Some(node) = returned {
            let binding = (expression, dest);
            self.reference_binding(ctx, binding, (mutable, Some(origin)), &node.location())?;
            let place = Place::root(dest, self.slot_tys.get(&dest).cloned());
            self.iteration_sources.insert(dest, place);
            return Ok(());
        }
        let place = self.lvalue(ctx, expression)?;
        let Some(node) = self.tables.expression(self.tables.held(expression.node)) else {
            return self.refuse("expr.unchecked");
        };
        let span = node.location();
        let Some(value_ty) = node.ty.clone().or_else(|| place.ty.clone()) else {
            return self.refuse("expr.untyped");
        };
        // A single place is the one lowered here; each of a union's is its
        // owner's slot.
        let whole = matches!(origin, Origin::Place(_));
        let mut loans = Vec::new();
        for named in origin.places() {
            let Some(canonical) =
                interior_origin(&mut self.owner_slots, named, whole.then_some(place.root))
            else {
                continue;
            };
            let mut loan_place = if whole || canonical.root == place.root {
                place.clone()
            } else {
                Place::root(canonical.root, self.slot_tys.get(&canonical.root).cloned())
            };
            if canonical.root != loan_place.root && loan_place.through.is_none() {
                loan_place.through = Some(loan_place.root);
            }
            let interior = canonical
                .path
                .iter()
                .any(|segment| matches!(segment, OriginSeg::Interior(_)))
                .then_some(canonical);
            loans.push(PlaceLoan {
                place: loan_place,
                mutable,
                interior,
                shared: false,
                setup: false,
            });
        }
        let ref_ty = Ty::new(TyKind::Ref(RefTy {
            referent: value_ty,
            origin: outside_interiors(origin),
            mutability: Mutability::Immutable,
            address_space: AddressSpaceSlot::GENERIC,
        }));
        self.slot_tys.insert(dest, ref_ty.clone());
        self.mark_ref_binding(ctx, dest)?;
        self.iteration_sources.insert(dest, place.clone());
        let handle = self.place_reference(ctx, &place, &ref_ty, (&span, place.root))?;
        self.store_binding(ctx, dest, handle, &ref_ty)?;
        self.establish_loans(ctx, dest, &loans, &span)?;
        self.aggregate_loans.insert(dest, loans);
        Ok(())
    }

    /// `GetIter`: call the iterable in slot `source`'s `__iter__` once and
    /// store the iterator in slot `dest`.
    ///
    /// A borrowed source is received through its retained-source slot, as
    /// a reference to the place it borrows when `__iter__` takes its
    /// receiver by address, else as a read of it; a source the loop owns is
    /// moved out of its slot. When the iterator may refer to a borrowed
    /// source, the source slot's loans are copied onto `dest`, so the source
    /// stays loaned through the whole loop.
    pub fn get_iter(
        &mut self,
        ctx: &mut Context,
        (source, dest): (VarId, VarId),
        protocol: &IterationProtocol,
    ) -> Result<(), EmitError> {
        self.slot_tys.insert(dest, protocol.iterator_ty.clone());
        let borrowed_place = self.iteration_sources.remove(&source);
        let span = SourceSpan::new(None, DUMMY_SPAN);
        let contract = protocol.prepare_contract();
        let callee = self.method_callee(&protocol.prepare)?;
        let lends = self.method_lends(&callee, &contract, (0, false))?;
        let receiver_ty = self.slot_tys.get(&source).cloned();
        let receiver_place = (protocol.mode != IterationMode::Owned).then(|| {
            borrowed_place.map_or_else(
                || Place::root(source, receiver_ty.clone()),
                |mut place| {
                    place.through = Some(source);
                    place
                },
            )
        });
        let receiver = match (&receiver_place, protocol.prepare_receiver.clone()) {
            (Some(place), Some(wanted)) => {
                let handle = lent(self.place_handle_ty(place, wanted)?, lends);
                self.place_reference(ctx, place, &handle, (&span, place.root))?
            }
            (Some(place), None) => {
                let binds = self.ref_bindings.contains(&place.root);
                let Some(ty) = place_value_ty(place, binds).cloned() else {
                    return self.refuse("iter.untyped");
                };
                let value = self.load_place(ctx, place, &ty, (&span, source))?;
                self.value_tys.insert(value, ty);
                value
            }
            (None, _) => {
                let Some(ty) = receiver_ty else {
                    return self.refuse("iter.untyped");
                };
                self.move_out_of(ctx, (source, &ty), Some((&span, Some(source))))?
            }
        };
        let target = self.method_call_target(
            ctx,
            (&contract, &protocol.prepare_instantiated_args),
            callee,
            (receiver, 0, None),
            &protocol.iterator_ty,
        )?;
        let iterator = self.fresh(&span, Some(dest));
        let edge = self.raise_edge(ctx, (protocol.prepare_raises.as_ref(), None), &span)?;
        let value = self.call_op(
            ctx,
            target,
            vec![receiver],
            (iterator, protocol.iterator_ty.clone()),
            (edge.as_ref(), None),
        )?;
        self.store_binding(ctx, dest, value, &protocol.iterator_ty)?;
        if protocol.borrowed_origin.is_some() && protocol.source_retained {
            let loans = self
                .aggregate_loans
                .get(&source)
                .cloned()
                .unwrap_or_default();
            self.establish_copied_loans(ctx, dest, loans)?;
        }
        Ok(())
    }

    /// `CallNext`: call the iterator in slot `iter`'s `__next__`, the
    /// iterator received as a mutable reference, raising `error` to the
    /// enclosing `try` when the iterator is spent, and store its result in
    /// slot `raw`, typed `raw_ty`. A reference result is stored as its handle.
    pub fn call_next(
        &mut self,
        ctx: &mut Context,
        (iter, raw, raw_ty): (VarId, VarId, &Ty),
        call: &CheckedIteratorCall,
        error: &Ty,
    ) -> Result<(), EmitError> {
        let span = SourceSpan::new(None, DUMMY_SPAN);
        let contract = call.contract();
        let callee = self.method_callee(call.target.as_str())?;
        let lends = self.method_lends(&callee, &contract, (0, false))?;
        let place = Place::root(iter, self.slot_tys.get(&iter).cloned());
        let handle = lent(self.place_handle_ty(&place, Mutability::Mutable)?, lends);
        let receiver = self.place_reference(ctx, &place, &handle, (&span, iter))?;
        let target = self.method_call_target(
            ctx,
            (&contract, &call.instantiated_args),
            callee,
            (receiver, 0, None),
            &call.result_ty,
        )?;
        let element = self.fresh(&span, Some(iter));
        let edge = self.raise_edge(ctx, (Some(error), None), &span)?;
        let value = self.call_op(
            ctx,
            target,
            vec![receiver],
            (element, call.result_ty.clone()),
            (edge.as_ref(), None),
        )?;
        self.slot_tys.insert(raw, raw_ty.clone());
        self.store_binding(ctx, raw, value, raw_ty)
    }

    /// A loop's step over a raising iterator, in the block of loop `label`:
    /// [`Self::call_next`] of `call` on `(iter, raw, raw_ty)` in a `try`
    /// whose handler, entered when the iterator raises `error`, spent, breaks
    /// out of the loop. HIR spells a `for` statement's as its own `Try`.
    pub fn next_or_break(
        &mut self,
        ctx: &mut Context,
        next: (VarId, VarId, &Ty),
        (call, error): (&CheckedIteratorCall, &Ty),
        label: LoopLabel,
    ) -> Result<(), EmitError> {
        let try_label = TryLabel(self.next_try);
        self.next_try += 1;
        let slot = self.try_error_slot(ctx, try_label, None, 0)?;
        let slots = TryErrorSlotsAttr(vec![PayloadErrorSlot::Var(slot)]);
        let op = TryOp::new(ctx, try_label, Vec::new(), slots).get_operation();
        let enclosing = self.raise_target.replace(TryTarget {
            label: try_label,
            slots: vec![slot],
            routes: Vec::new(),
        });
        let called = self.in_region(ctx, (op, TRY_REGION), |this, ctx| {
            this.call_next(ctx, next, call, error)?;
            let done = terminator_op::<TryYieldOp>(ctx);
            this.terminate(ctx, done);
            Ok(())
        });
        self.raise_target = enclosing;
        called?;
        self.slot_tys.entry(slot).or_insert_with(|| error.clone());
        self.in_region(ctx, (op, FIRST_HANDLER_REGION), |this, ctx| {
            let leave = terminator_op::<BreakOp>(ctx);
            set_label(ctx, leave, Some(loop_label_name(label)));
            this.terminate(ctx, leave);
        });
        self.terminated_region::<TryYieldOp>(ctx, (op, ELSE_REGION));
        self.terminated_region::<UnreachableOp>(ctx, (op, FINALLY_REGION));
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// `BindIteration`: bind the loop target `binding`'s slot `dest` to the
    /// `__next__` result in slot `raw` by `plan`'s action.
    ///
    /// A value result is moved into `dest`, which takes the interior loans
    /// its type names. A `var` target over a reference result reads through
    /// the handle and copies the referent. A `ref` or immutable target over
    /// one keeps the handle as a `ref` binding, which takes the iterator
    /// slot `iter`'s interior loans.
    pub fn bind_iteration(
        &mut self,
        ctx: &mut Context,
        plan: &CheckedIterationBinding,
        (raw, dest, iter): (VarId, VarId, VarId),
        binding: OwnerId,
    ) -> Result<(), EmitError> {
        let span = SourceSpan::new(None, DUMMY_SPAN);
        self.owner_slots.insert(binding, dest);
        if plan.yields_reference() {
            self.mark_ref_binding(ctx, raw)?;
        }
        match plan.action {
            IterationBindingAction::MoveValue | IterationBindingAction::BorrowValue => {
                let value =
                    self.move_out_of(ctx, (raw, &plan.binding_ty), Some((&span, Some(raw))))?;
                self.slot_tys.insert(dest, plan.binding_ty.clone());
                self.store_binding(ctx, dest, value, &plan.binding_ty)?;
                let loans = view_type_interior_loans(
                    (&mut self.owner_slots, &self.slot_tys),
                    &plan.binding_ty,
                    None,
                );
                self.establish_copied_loans(ctx, dest, loans)
            }
            IterationBindingAction::CopyReference => {
                let place = Place::root(raw, Some(plan.yielded_ty.clone()));
                let handle = self.place_reference(ctx, &place, &plan.yielded_ty, (&span, raw))?;
                let read = self.fresh(&span, None);
                let ty = import_type(ctx, &plan.binding_ty).map_err(|error| self.failed(&error))?;
                let op = RefLoadOp::new(ctx, handle, None, ty).get_operation();
                self.define(ctx, op, &[read]);
                let value = op.deref(ctx).get_result(0);
                self.value_tys.insert(value, plan.binding_ty.clone());
                let owned = self.copy_read(ctx, value, &plan.binding_ty, (&span, None))?;
                self.slot_tys.insert(dest, plan.binding_ty.clone());
                self.store_binding(ctx, dest, owned, &plan.binding_ty)
            }
            IterationBindingAction::BorrowReference => {
                let place = Place::root(raw, Some(plan.yielded_ty.clone()));
                let handle = self.place_reference(ctx, &place, &plan.binding_ty, (&span, raw))?;
                self.bind_reference(ctx, dest)?;
                self.slot_tys.insert(dest, plan.binding_ty.clone());
                self.store_binding(ctx, dest, handle, &plan.binding_ty)?;
                let loans = self
                    .aggregate_loans
                    .get(&iter)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|loan| loan.interior.is_some())
                    .collect();
                self.establish_copied_loans(ctx, dest, loans)
            }
        }
    }

    /// The `lit.ref.store` of `value` into slot `dest`, binding it typed `ty`
    /// and not in place: a loop's slot's or a destructured leaf's.
    pub fn store_binding(
        &mut self,
        ctx: &mut Context,
        dest: VarId,
        value: Value,
        ty: &Ty,
    ) -> Result<(), EmitError> {
        let binding_ty = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(binding_ty),
            in_place: false,
        });
        let slot = self.slot(dest)?;
        let op = RefStoreOp::new(ctx, value, slot, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(())
    }
}

/// `origin` with each place it names cut before its first `Interior`
/// segment.
fn outside_interiors(origin: &Origin) -> Origin {
    match origin {
        Origin::Place(place) => {
            let mut place = place.clone();
            let outside = place
                .path
                .iter()
                .position(|segment| matches!(segment, OriginSeg::Interior(_)))
                .unwrap_or(place.path.len());
            place.path.truncate(outside);
            Origin::Place(place)
        }
        Origin::Union(members) => Origin::union(members.iter().map(outside_interiors)),
        other => other.clone(),
    }
}
