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
//! returning a reference, take the handle alone. A value read of an
//! accessor's or a method's reference reads the handle bare unless its
//! origin borrows an argument or its consumer's setup reads it
//! ([`Emitter::reference_value`]): which read a reference takes follows
//! the lowering's choice by producer, a divergence on `docs/roadmap.md`'s
//! `mojo-shape` track. A reference an address builtin or a `field_ref`
//! returns, and a `rebind` of one, are refused by label.

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, ImplicitOp, ReflectedFieldStep, VariantOp,
};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::var::{Access, RefLoadOp, RefStoreOp};
use mojito_dialect::mojito::slot::VarStoreAttr;
use mojito_dialect::types::import_type;
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::origin_loans::{
    interior_origin, interior_path, origin_place_roots, origin_places, reference_binding_loans,
    reference_loan_mutable, reference_origin_places,
};
use mojito_ir::slots::CALL_REF_SLOT;
use mojito_ir::{MirLoan, MirPlace, Proj};
use mojito_types::origin::{OriginPlace, OwnerId, RefTy};
use mojito_types::types::{Ty, TyKind};

use crate::calls::child;
use crate::emitter::{EmitError, Emitter};
use crate::exprs::op_label;
use crate::loans::positional_then_keyword;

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
    /// direct call's `kgen.call`, an accessor's
    /// ([`Self::subscript_call_returning`]), a method's
    /// ([`Self::method_call_returning`]), or an invoked value's
    /// ([`Self::invocation`]), its result typed as the reference; an
    /// address builtin's conversion ([`Self::address_op`]); or the
    /// reference to the field a reflected `field_ref` names
    /// ([`Self::reflected_place`]). A `rebind` of one (`reference.rebind`)
    /// and a reference to a reference are refused.
    pub fn reference_handle(
        &mut self,
        ctx: &mut Context,
        call: &HirExpr,
        reference: &RefTy,
    ) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(call.node) else {
            return self.refuse("expr.unchecked");
        };
        if node.ty.as_ref().is_some_and(|ty| *ty != reference.referent)
            && matches!(reference.referent.kind(), TyKind::Ref(_))
        {
            return self.refuse("reference.nested");
        }
        let handle_ty = Some(Ty::new(TyKind::Ref(reference.clone())));
        if let CheckedOp::FieldRef { step, .. } = &node.op {
            let place = self.reflected_place(ctx, (call, node), step)?;
            let handle_ty = Ty::new(TyKind::Ref(reference.clone()));
            let origin = place.root;
            return self.at(Some(node.location()), |this| {
                this.place_reference(ctx, &place, &handle_ty, (&node.location(), origin))
            });
        }
        self.at(Some(node.location()), |this| {
            this.with_write_backs(ctx, |this, ctx| match &node.op {
                CheckedOp::Call { name, .. } => {
                    this.call_returning(ctx, call, node, (name, handle_ty))
                }
                CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. } => {
                    this.subscript_call_returning(ctx, call, node, handle_ty)
                }
                op if op.is_method_call() => this.method_call_returning(ctx, call, node, handle_ty),
                CheckedOp::Invoke { .. } => this.invocation(ctx, (call, node), handle_ty),
                CheckedOp::Address { op, .. } => {
                    this.address_op(ctx, (call, node), op, (false, handle_ty))
                }
                _ => this.refuse(&producer_label(node)),
            })
        })
    }

    /// The place of the field `step` of the argument of the reflected
    /// `field_ref` call `node`, which `call` evaluates.
    pub fn reflected_place(
        &mut self,
        ctx: &mut Context,
        (call, node): (&HirExpr, &CheckedExpr),
        step: &ReflectedFieldStep,
    ) -> Result<MirPlace, EmitError> {
        let Some(argument) = call.children.first() else {
            return self.refuse("reference.address");
        };
        let held = self
            .tables
            .materialized_temporary(argument.node)
            .filter(|temporary| !self.owner_slots.contains_key(&temporary.owner));
        let mut place = match held {
            Some(temporary) => {
                self.materialized_operand(ctx, argument, temporary, None)?;
                let Some(slot) = self.owner_slots.get(&temporary.owner).copied() else {
                    return self.refuse("place.materialized");
                };
                self.hidden_place(slot)?
            }
            None => self.lvalue(ctx, argument)?,
        };
        let step = match step {
            ReflectedFieldStep::Named(name) => Proj::Field(name.clone()),
            ReflectedFieldStep::At(index) => Proj::FieldAt(index.clone()),
        };
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        place.project(step, ty);
        Ok(place)
    }

    /// Whether the read of the reference the accessor chain `call` returns
    /// may be its consumer's setup's, as the lowering's `setup_reference`
    /// judges the chain: no object it reads through is a temporary the
    /// check materialized, and its root, when it has one, is a place.
    pub fn chain_root_reads_place(&mut self, call: &HirExpr) -> bool {
        if self
            .chain_objects(call)
            .any(|object| self.uses_materialized(object))
        {
            return false;
        }
        let root = self.place_chain(call).last().copied();
        root.is_none_or(|root| self.place(root).is_ok())
    }

    /// Whether the accessor chain `call` is rooted at a temporary rather
    /// than a place or a folded constant, and its reference borrows no
    /// argument: a root the lowering's `setup_reference` still reads at
    /// its consumer's setup.
    pub fn chain_reads_temporary(&mut self, call: &HirExpr) -> bool {
        let Some(root) = self.place_chain(call).last().copied() else {
            return false;
        };
        let constant = self
            .tables
            .expression(self.handled(root).node)
            .is_some_and(|node| matches!(node.op, CheckedOp::ParamConstant { .. }));
        let borrows = self
            .tables
            .expression(call.node)
            .is_some_and(|node| self.reference_borrows_argument(node));
        !constant && !borrows && self.place(root).is_err()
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
    /// slot. A reference its consumer's setup awaits, unless a direct call
    /// returns it, lends through setup loans, its read beginning after them;
    /// a pointer's pointee is a shared alias of the storage; a referent a
    /// view receiver reaches takes the view's own loans' place, setup; and
    /// a setup read also lends the chain's root receiver.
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
        let awaited = !self.calls_function(node) && self.awaits_setup_read(node.id);
        let handle = self.reference_handle(ctx, call, reference)?;
        self.held_reference_place(
            ctx,
            (call, node),
            (reference, handle),
            (setup, written, awaited),
        )
    }

    /// The place of the referent the reference `handle`, typed `reference`,
    /// that `call`, node `node`, returned designates, as the lowering's
    /// `materialize_call_reference_place` holds it: the handle stored in
    /// a hidden `$call_ref_r<N>` slot, bound as a reference, with the loans
    /// [`Self::reference_result_place`] names, setup ones when the read is
    /// the call's setup's or its consumer's setup `awaited` it, then the
    /// slot's root place, typed as the referent and reached through the
    /// slot.
    pub fn held_reference_place(
        &mut self,
        ctx: &mut Context,
        (call, node): (&HirExpr, &CheckedExpr),
        (reference, handle): (&RefTy, Value),
        (setup, written, awaited): (bool, bool, bool),
    ) -> Result<MirPlace, EmitError> {
        let setup = setup || awaited;
        let Some(reg) = self.value_regs.get(&handle).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let storage_ty = Ty::new(TyKind::Ref(reference.clone()));
        let slot = self.typed_slot(ctx, &format!("{CALL_REF_SLOT}{reg}"), &storage_ty)?;
        self.bind_reference(ctx, slot)?;
        self.store_handle(ctx, handle, slot, &storage_ty)?;
        let origins = reference_origin_places(reference, checked_places(node, reference));
        let object = match &node.op {
            CheckedOp::Member { object, .. }
            | CheckedOp::Index { object, .. }
            | CheckedOp::MultiIndex { object, .. } => Some(*object),
            op => self.tables.method_receiver(op),
        };
        let shared = object
            .and_then(|object| self.tables.expression(object))
            .and_then(|object| object.ty.as_ref())
            .is_some_and(Ty::is_pointer);
        let mut loans = Vec::new();
        for origin in origins {
            let Some(canonical) = interior_origin(&mut self.owner_slots, &origin, None) else {
                continue;
            };
            loans.push(MirLoan {
                place: MirPlace::root(canonical.root, self.slot_tys.get(&canonical.root).cloned()),
                mutable: reference_loan_mutable(&reference.mutability, written),
                interior: interior_path(&canonical),
                shared,
                setup,
            });
        }
        let receiver = self
            .place_chain(call)
            .into_iter()
            .find_map(|object| self.place(object).ok());
        if let Some(receiver) = &receiver
            && let Some(view_loans) = self.aggregate_loans.get(&receiver.root)
        {
            for loan in &mut loans {
                let mut same_root = view_loans
                    .iter()
                    .filter(|view_loan| view_loan.place.root == loan.place.root);
                if let Some(view_loan) = same_root.next() {
                    loan.setup = true;
                    if same_root.next().is_none()
                        && view_loan.place.through.is_none()
                        && !view_loan.place.proj.is_empty()
                    {
                        loan.place = view_loan.place.clone();
                    }
                }
            }
        }
        if setup
            && let Some(receiver) = receiver
            && !loans.iter().any(|loan| loan.place.root == receiver.root)
        {
            loans.push(MirLoan {
                place: MirPlace::root(receiver.root, self.slot_tys.get(&receiver.root).cloned()),
                mutable: false,
                interior: None,
                shared: false,
                setup,
            });
        }
        if !loans.is_empty() {
            self.establish_loans(ctx, slot, &loans, &node.location())?;
            self.aggregate_loans.insert(slot, loans);
        }
        if awaited {
            self.begin_awaited_setup_read(ctx, node.id);
        }
        let mut place = MirPlace::root(slot, Some(storage_ty));
        place.ty = Some(reference.referent.clone());
        place.through = Some(slot);
        Ok(place)
    }

    /// The value of the referent the reference `expression` reads
    /// ([`Self::read_reference`]), as the lowering's
    /// `reference_result_value` reads it: a direct call's, a method's
    /// whose origin borrows an argument, and one its consumer's setup
    /// reads, the `lit.ref.load` of its place
    /// ([`Self::reference_result_place`]); any other, the `lit.ref.load` of
    /// its bare handle; then its copy, which names its type's
    /// `__copyinit__`, unless the check loads it with no copy.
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
        let placed = matches!(node.op, CheckedOp::Call { .. } | CheckedOp::Address { .. })
            || self.reference_borrows_argument(node)
            || setup
            || self.awaits_setup_read(node.id);
        let (read, ty) = if placed {
            let read = self.placed_reference_read(ctx, expression, setup)?;
            let Some(ty) = self.value_tys.get(&read).cloned() else {
                return self.refuse("expr.untyped");
            };
            (read, ty)
        } else {
            let Some((reference, _)) = self.read_reference(expression) else {
                return self.refuse("expr.reference_result");
            };
            let ty = reference.referent.clone();
            let handle = self.reference_handle(ctx, call, reference)?;
            let read = self.fresh(&location, None);
            let read_ty = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
            let op = RefLoadOp::new(ctx, handle, None, read_ty).get_operation();
            self.define(ctx, op, &[read]);
            (op.deref(ctx).get_result(0), ty)
        };
        self.value_tys.insert(read, ty.clone());
        if self.loads_without_copy(expression) {
            return Ok(read);
        }
        self.copy_read(ctx, read, &ty, (&location, None))
    }

    /// The referent the reference `expression` reads, read where it lies
    /// with no copy, as the lowering's `lower_borrowed_reference_result`
    /// reads a borrowed reference result through `lower_call_receiver`.
    pub fn uncopied_reference_value(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
    ) -> Result<Value, EmitError> {
        self.placed_reference_read(ctx, expression, false)
    }

    /// The `lit.ref.load` of the place of the referent the reference
    /// `expression` reads ([`Self::reference_result_place`]), typed as the
    /// place, else as the call.
    pub fn placed_reference_read(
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
        self.value_tys.insert(read, ty);
        Ok(read)
    }

    /// The `ref` binding of slot `reference` to the bare reference result
    /// `value` reads, as the lowering's reference-result branch of a `ref`
    /// declaration binds it: the call's handle itself stored in the slot,
    /// typed as the reference, which every read and write of the binding
    /// goes through; then the setup loans the reference's origin and the
    /// call's interior references name, each on the place of the argument
    /// rooted at its owner, else on its owner's slot, mutable as the
    /// binding borrows (`mutable`). An accessor's arguments are no
    /// candidates: its loans name the owners' slots.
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
        let arguments: Vec<&HirExpr> = match &node.op {
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. } => Vec::new(),
            CheckedOp::Invoke { .. } => self
                .method_receiver(call, node)
                .into_iter()
                .chain(positional_then_keyword(call, node))
                .collect(),
            _ => call.children.iter().collect(),
        };
        for argument in arguments {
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
    pub fn store_handle(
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

    /// The objects the accessor chain `call` reads through, innermost last,
    /// each under its uses, as the lowering's `place_chain` walks them.
    fn place_chain<'e>(&self, call: &'e HirExpr) -> Vec<&'e HirExpr> {
        self.chain_objects(call)
            .map(|object| self.handled(object))
            .collect()
    }

    /// The objects the accessor chain `call` reads through, innermost last,
    /// each with the uses over it.
    fn chain_objects<'e>(&self, call: &'e HirExpr) -> impl Iterator<Item = &'e HirExpr> {
        std::iter::successors(self.chain_object(call), |object| {
            self.chain_object(self.handled(object))
        })
    }

    /// The object `call` reads through; `None` for a call that ends its
    /// chain, a free one or a static one, whose receiver is a type.
    fn chain_object<'e>(&self, call: &'e HirExpr) -> Option<&'e HirExpr> {
        let node = self.tables.expression(call.node)?;
        if node.op.is_method_call() {
            return self
                .method_receiver(call, node)
                .filter(|receiver| self.type_receiver(receiver).is_none());
        }
        let object = match &node.op {
            CheckedOp::Member { object, .. }
            | CheckedOp::Index { object, .. }
            | CheckedOp::MultiIndex { object, .. } => *object,
            CheckedOp::Variant {
                op: VariantOp::Project { .. },
                operands,
                ..
            } => *operands.first()?,
            _ => return None,
        };
        child(call, object)
    }

    /// Whether the check materialized `expression`, or its value under one
    /// of the uses over it, into a temporary.
    fn uses_materialized(&self, expression: &HirExpr) -> bool {
        let handled = self.handled(expression).node;
        std::iter::successors(Some(expression), |used| {
            (used.node != handled)
                .then(|| used.children.first())
                .flatten()
        })
        .any(|used| self.tables.materialized_temporary(used.node).is_some())
    }

    /// Whether method call `node`'s reference result has an origin rooted
    /// at storage other than its receiver's, as the lowering's
    /// `reference_result_borrows_argument` judges it: an argument's place
    /// or the slot a temporary argument is held in, or storage an
    /// argument's type names through a binder the call bound.
    fn reference_borrows_argument(&self, node: &CheckedExpr) -> bool {
        let (Some(object), Some((args, kwargs))) = (
            self.tables.method_receiver(&node.op),
            node.op.call_arguments(),
        ) else {
            return false;
        };
        let Some(reference) = node
            .op
            .selected_call()
            .and_then(|contract| contract.reference_result.as_ref())
        else {
            return false;
        };
        let roots = origin_place_roots(&reference.origin);
        let owner = |id: CheckedNodeId| {
            self.place_root_binding(id).or_else(|| {
                self.tables
                    .materialized_temporary(id)
                    .map(|temporary| temporary.owner)
            })
        };
        let receiver = owner(object);
        args.iter()
            .chain(kwargs.iter().map(|keyword| &keyword.value))
            .filter_map(|argument| owner(*argument))
            .any(|owner| roots.contains(&owner))
            || roots.iter().any(|root| Some(*root) != receiver)
    }

    /// The binding the place node `place` is rooted at, through every
    /// field, subscript, and variant projection, as the lowering's
    /// `place_root_binding` finds it.
    fn place_root_binding(&self, place: CheckedNodeId) -> Option<OwnerId> {
        let node = self.tables.expression(self.tables.held(place))?;
        match &node.op {
            CheckedOp::Member { object, .. } | CheckedOp::Index { object, .. } => {
                self.place_root_binding(*object)
            }
            CheckedOp::Variant {
                op: VariantOp::Project { .. },
                operands,
                ..
            } => self.place_root_binding(*operands.first()?),
            _ => node.binding,
        }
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

/// The label a reference no call, accessor, or method call returns is
/// refused by.
fn producer_label(node: &CheckedExpr) -> String {
    match &node.op {
        CheckedOp::Address { .. } | CheckedOp::FieldRef { .. } => "reference.address".to_string(),
        CheckedOp::Implicit {
            op: ImplicitOp::Rebind { .. },
            ..
        } => "reference.rebind".to_string(),
        op => format!("reference.{}", op_label(op)),
    }
}
