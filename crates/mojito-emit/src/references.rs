//! A call's reference result, the counterpart of upstream's `ref`-convention
//! call emission: the `!lit.ref` a call returning a reference yields, which
//! a value use loads and copies, an lvalue use takes as its place, and an
//! assignment stores through, as `IREmitter` emits such a call as an
//! `LValue`.
//!
//! The call is built once, its result typed as the reference
//! ([`Emitter::reference_handle`]). A use that reads, projects, stores
//! through, or borrows the referent holds the handle in a hidden
//! `$call_ref_r<N>` slot ([`mojito_ir::slots::CALL_REF_SLOT`]), a `ref`
//! binding holding the loans the reference's origin names, and reaches the
//! referent through it ([`Emitter::reference_result_place`]); a `ref`
//! binding of the bare result stores the handle in its own slot
//! ([`Emitter::reference_binding`]); a discard, and a `return` from a body
//! returning a reference, take the handle alone. A reference an accessor, a
//! method, an address builtin, or a `field_ref` returns, and a `rebind` of
//! one, are refused by label.

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_checked::checked::{CheckedExpr, CheckedOp, ImplicitOp};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::var::{Access, RefStoreOp};
use mojito_dialect::mojito::slot::VarStoreAttr;
use mojito_dialect::types::import_type;
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::origin_loans::{
    interior_origin, interior_path, origin_places, reference_binding_loans, reference_loan_mutable,
    reference_origin_places,
};
use mojito_ir::slots::CALL_REF_SLOT;
use mojito_ir::{MirLoan, MirPlace};
use mojito_types::origin::{OriginPlace, RefTy};
use mojito_types::types::{Ty, TyKind};

use crate::emitter::{EmitError, Emitter};
use crate::exprs::op_label;

impl<'a> Emitter<'a> {
    /// The reference `expression` reads the referent of, under the uses over
    /// it, and the node returning it: the reference a call's `ref` result
    /// convention returns, which the check reads through
    /// ([`ImplicitOp::ReadReference`]); `None` for any other expression.
    pub fn read_reference<'e>(&self, expression: &'e HirExpr) -> Option<(&'e RefTy, &'e HirExpr)>
    where
        'a: 'e,
    {
        let node = self.tables.expression(expression.node)?;
        match &node.op {
            CheckedOp::Implicit {
                op: ImplicitOp::ReadReference { reference },
                ..
            } => Some((reference, expression.children.first()?)),
            CheckedOp::Implicit {
                op:
                    ImplicitOp::Borrow { .. }
                    | ImplicitOp::Copy
                    | ImplicitOp::LoadNoCopy
                    | ImplicitOp::Retain
                    | ImplicitOp::Read { .. }
                    | ImplicitOp::Consume { .. },
                ..
            } => self.read_reference(expression.children.first()?),
            _ => None,
        }
    }

    /// The `!lit.ref` call `call` returns by its `ref` result convention,
    /// `reference`, as the lowering's `reference_handle` builds it: the
    /// direct call's `kgen.call`, its result typed as the reference. A
    /// reference an accessor (`reference.accessor`), a method
    /// (`reference.method`), or an address builtin or `field_ref`
    /// (`reference.address`) returns, a `rebind` of one
    /// (`reference.rebind`), and a reference to a reference, are refused.
    pub fn reference_handle(
        &mut self,
        ctx: &mut Context,
        call: &HirExpr,
        reference: &RefTy,
    ) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(call.node) else {
            return self.refuse("expr.unchecked");
        };
        let CheckedOp::Call { name, .. } = &node.op else {
            return self.refuse(&producer_label(node));
        };
        if node.ty.as_ref().is_some_and(|ty| *ty != reference.referent)
            && matches!(reference.referent.kind(), TyKind::Ref(_))
        {
            return self.refuse("reference.nested");
        }
        let handle_ty = Ty::new(TyKind::Ref(reference.clone()));
        self.at(Some(node.location()), |this| {
            this.call_returning(ctx, call, node, (name, Some(handle_ty)))
        })
    }

    /// The place of the referent of the reference `expression` reads
    /// ([`Self::read_reference`]), as the lowering's
    /// `materialize_reference_result_place` and
    /// `materialize_call_reference_place` build it: the call's handle,
    /// stored in a hidden `$call_ref_r<N>` slot named after its register, a
    /// `ref` binding typed as the reference; the loans the reference's
    /// origin and the call's interior references name, each rooted at its
    /// owner's slot, mutable as the reference is, or, for a parametric
    /// mutability, as the caller writes through it (`written`), and setup
    /// loans when the read of it is the call's setup's (`setup`); then the
    /// slot's root place, typed as the referent and reached through the
    /// slot.
    pub fn reference_result_place(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        (setup, written): (bool, bool),
    ) -> Result<MirPlace, EmitError> {
        let Some((reference, call)) = self.read_reference(expression) else {
            return self.refuse("place.reference_result");
        };
        let Some(node) = self.tables.expression(call.node) else {
            return self.refuse("expr.unchecked");
        };
        let handle = self.reference_handle(ctx, call, reference)?;
        let Some(reg) = self.value_regs.get(&handle).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let storage_ty = Ty::new(TyKind::Ref(reference.clone()));
        let slot = self.typed_slot(ctx, &format!("{CALL_REF_SLOT}{reg}"), &storage_ty)?;
        self.bind_reference(ctx, slot)?;
        self.store_handle(ctx, handle, slot, &storage_ty)?;
        let origins = reference_origin_places(reference, checked_places(node, reference));
        let mut loans = Vec::new();
        for origin in origins {
            let Some(canonical) = interior_origin(&mut self.owner_slots, &origin, None) else {
                continue;
            };
            loans.push(MirLoan {
                place: MirPlace::root(canonical.root, self.slot_tys.get(&canonical.root).cloned()),
                mutable: reference_loan_mutable(&reference.mutability, written),
                interior: interior_path(&canonical),
                shared: false,
                setup,
            });
        }
        if !loans.is_empty() {
            self.establish_loans(ctx, slot, &loans, &node.location())?;
            self.aggregate_loans.insert(slot, loans);
        }
        let mut place = MirPlace::root(slot, Some(storage_ty));
        place.ty = Some(reference.referent.clone());
        place.through = Some(slot);
        Ok(place)
    }

    /// The value of the referent the reference `expression` reads
    /// ([`Self::read_reference`]), as the lowering's
    /// `reference_result_value` reads it: the `lit.ref.load` of its place
    /// ([`Self::reference_result_place`]), then its copy, which names its
    /// type's `__copyinit__`, unless the check loads it with no copy.
    pub fn reference_value(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        setup: bool,
    ) -> Result<Value, EmitError> {
        let Some((_, call)) = self.read_reference(expression) else {
            return self.refuse("expr.reference_result");
        };
        let Some(node) = self.tables.expression(call.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        let written = self.used(expression, "expr")?.1 == Some(true);
        let place = self.reference_result_place(ctx, expression, (setup, written))?;
        let Some(ty) = place.ty.clone().or_else(|| node.ty.clone()) else {
            return self.refuse("expr.untyped");
        };
        let read = self.load_place(ctx, &place, &ty, (&location, place.root))?;
        self.value_tys.insert(read, ty.clone());
        if self.loads_without_copy(expression) {
            return Ok(read);
        }
        self.copy_read(ctx, read, &ty, (&location, None))
    }

    /// The `ref` binding of slot `reference` to the bare reference result
    /// `value` reads, as the lowering's reference-result branch of a `ref`
    /// declaration binds it: the call's handle itself stored in the slot,
    /// typed as the reference, which every read and write of the binding
    /// goes through; then the setup loans the reference's origin and the
    /// call's interior references name, each on the place of the argument
    /// rooted at its owner, else on its owner's slot, mutable as the
    /// binding borrows (`mutable`).
    pub fn reference_binding(
        &mut self,
        ctx: &mut Context,
        (value, reference): (&HirExpr, VarId),
        mutable: bool,
        site: &mojito_common::token::SourceSpan,
    ) -> Result<(), EmitError> {
        let Some((result, call)) = self.read_reference(value) else {
            return self.refuse("ref.reference_result");
        };
        let Some(node) = self.tables.expression(call.node) else {
            return self.refuse("expr.unchecked");
        };
        let handle = self.reference_handle(ctx, call, result)?;
        self.bind_reference(ctx, reference)?;
        let binding_ty = Ty::new(TyKind::Ref(result.clone()));
        self.slot_tys.insert(reference, binding_ty.clone());
        self.store_handle(ctx, handle, reference, &binding_ty)?;
        let mut candidates = Vec::new();
        for argument in &call.children {
            let owner = self.place_owner(argument);
            if let Ok(place) = self.place(argument) {
                candidates.push((owner, place));
            }
        }
        let mut loans = Vec::new();
        for origin in checked_places(node, result) {
            let fallback = candidates
                .iter()
                .find(|(owner, _)| *owner == Some(origin.root))
                .map(|(_, place)| place.root);
            let Some(canonical) = interior_origin(&mut self.owner_slots, &origin, fallback) else {
                continue;
            };
            let place = candidates
                .iter()
                .find(|(_, place)| place.root == canonical.root)
                .map_or_else(
                    || MirPlace::root(canonical.root, self.slot_tys.get(&canonical.root).cloned()),
                    |(_, place)| place.clone(),
                );
            loans.push(MirLoan {
                place,
                mutable,
                interior: interior_path(&canonical),
                shared: false,
                setup: false,
            });
        }
        if !loans.is_empty() {
            self.establish_loans(ctx, reference, &reference_binding_loans(&loans), site)?;
            self.aggregate_loans.insert(reference, loans);
        }
        Ok(())
    }

    /// Store `handle`, a reference typed `ty`, into slot `slot`, a binding
    /// of it.
    fn store_handle(
        &mut self,
        ctx: &mut Context,
        handle: Value,
        slot: VarId,
        ty: &Ty,
    ) -> Result<(), EmitError> {
        let binding_ty = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(binding_ty),
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, handle, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// Whether the check loads `expression`'s value with no copy
    /// ([`ImplicitOp::LoadNoCopy`]), under the uses over it.
    fn loads_without_copy(&self, expression: &HirExpr) -> bool {
        let mut expression = expression;
        loop {
            match self.tables.expression(expression.node).map(|node| &node.op) {
                Some(CheckedOp::Implicit {
                    op: ImplicitOp::LoadNoCopy,
                    ..
                }) => return true,
                Some(CheckedOp::Implicit { .. }) => match expression.children.first() {
                    Some(operand) => expression = operand,
                    None => return false,
                },
                _ => return false,
            }
        }
    }

    /// The checked binding a call argument `argument` is a place of, under
    /// the uses over it: its name's, or the binding its HIR place roots at.
    fn place_owner(&self, argument: &HirExpr) -> Option<mojito_types::origin::OwnerId> {
        let (used, _) = self.used(argument, "arg").ok()?;
        let node = self.tables.expression(used.node)?;
        node.binding
            .or_else(|| used.place.as_ref().map(|place| place.owner))
    }
}

/// The places call `node`'s reference result `reference` may point into,
/// as the lowering's `reference_places` finds them: the call's interior
/// references, and the places the reference's origin names.
fn checked_places(node: &CheckedExpr, reference: &RefTy) -> Vec<OriginPlace> {
    let mut places: Vec<OriginPlace> = node
        .op
        .callee()
        .and_then(|callee| callee.interior_reference.clone())
        .into_iter()
        .collect();
    origin_places(&reference.origin, &mut places);
    places.sort();
    places.dedup();
    places
}

/// The label a reference no direct call returns is refused by.
fn producer_label(node: &CheckedExpr) -> String {
    match &node.op {
        CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. } => "reference.accessor".to_string(),
        CheckedOp::MethodCall { .. } | CheckedOp::Invoke { .. } => "reference.method".to_string(),
        CheckedOp::Address { .. } | CheckedOp::FieldRef { .. } => "reference.address".to_string(),
        CheckedOp::Implicit {
            op: ImplicitOp::Rebind { .. },
            ..
        } => "reference.rebind".to_string(),
        op => format!("reference.{}", op_label(op)),
    }
}
