//! A call's reference result, the counterpart of upstream's `ref`-convention
//! call emission: the `!lit.ref` a call returning a reference yields, which
//! a value use loads and copies, an lvalue use takes as its place, and an
//! assignment stores through, as `IREmitter` emits such a call as an
//! `LValue`.
//!
//! The call is built once, its result typed as the reference
//! ([`Emitter::reference_handle`]). A use that reads, projects, stores
//! through, or borrows the referent holds the handle in a hidden
//! `$call_ref_r<N>` slot ([`mojito_dialect::slots::CALL_REF_SLOT`]), a `ref`
//! binding holding the loans the reference's origin names, and reaches the
//! referent through it ([`Emitter::reference_result_place`]); a `ref`
//! binding of the bare result stores the handle in its own slot
//! ([`Emitter::reference_binding`]); a discard, and a `return` from a body
//! returning a reference, take the handle alone. A value read of an
//! accessor's or a method's reference reads the handle bare unless its
//! origin borrows an argument or its consumer's setup reads it
//! ([`Emitter::reference_value`]): which read a reference takes is chosen by
//! its producer, a divergence on `docs/roadmap.md`'s `mojo-shape` track. A
//! reference an address builtin or a `field_ref` returns, and a `rebind` of
//! one, are refused by label.

use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, ImplicitOp, ReflectedFieldStep, VariantOp,
};
use mojito_common::owner::OwnerId;
use mojito_common::slot::VarId;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::origin::place_owner;
use mojito_dialect::lit::types::RefType;
use mojito_dialect::lit::var::{Access, RefLoadOp, RefStoreOp};
use mojito_dialect::mojito::slot::{VarStoreAttr, referent};
use mojito_dialect::place::{Place, PlaceLoan, Proj};
use mojito_dialect::slots::CALL_REF_SLOT;
use mojito_dialect::types::{dyn_cast, isa};

use crate::calls::child;
use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::exprs::op_label;
use crate::loans::positional_then_keyword;
use crate::origin_loans::{
    interior_path, named_places, origin_place_roots, reference_binding_loans,
    reference_loan_mutable,
};

impl<'a> Emitter<'a> {
    /// The reference `expression` reads the referent of, under the uses over
    /// it, and the node returning it: the reference a call's `ref` result
    /// convention returns, which the check reads through
    /// ([`ImplicitOp::ReadReference`]); `None` for any other expression.
    pub fn read_reference<'e>(
        &self,
        expression: &'e ExprTree,
    ) -> Option<(&'e RefType, &'e ExprTree)>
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
    /// `reference`: the direct call's `kgen.call`, an accessor's
    /// ([`Self::subscript_call_returning`]), a method's
    /// ([`Self::method_call_returning`]), or an invoked value's
    /// ([`Self::invocation`]), its result typed as the reference; an address
    /// builtin's conversion ([`Self::address_op`]); the one a conditional over
    /// two places selects ([`Self::conditional_reference`]); or the reference
    /// to the field a reflected `field_ref` names ([`Self::reflected_place`]). A
    /// `rebind` of one (`reference.rebind`) and a reference to a reference are
    /// refused.
    pub fn reference_handle(
        &mut self,
        ctx: &mut Context,
        call: &ExprTree,
        reference: &RefType,
    ) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(call.node) else {
            return self.refuse("expr.unchecked");
        };
        let referent = reference.referent;
        if node.ty.is_some_and(|ty| ty.0 != referent) && isa::<RefType>(ctx, referent) {
            return self.refuse("reference.nested");
        }
        let handle_ty = reference.handle(ctx);
        if let CheckedOp::FieldRef { step, .. } = &node.op {
            let place = self.reflected_place(ctx, (call, node), step)?;
            let origin = place.root;
            return self.at(Some(node.location()), |this| {
                this.place_reference(ctx, &place, handle_ty, (&node.location(), origin))
            });
        }
        let handle_ty = Some(handle_ty);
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
                CheckedOp::IfExpr { comptime, .. }
                    if let [cond, then, orelse] = call.children.as_slice() =>
                {
                    let condition = (cond, *comptime);
                    this.conditional_reference(ctx, node, condition, [then, orelse], reference)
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
        (call, node): (&ExprTree, &CheckedExpr),
        step: &ReflectedFieldStep,
    ) -> Result<Place, EmitError> {
        let Some(argument) = call.children.first() else {
            return self.refuse("reference.address");
        };
        let mut place = match self.unstored_temporary(argument) {
            Some(temporary) => self.unstored_place(ctx, argument, temporary)?,
            None => self.lvalue(ctx, argument)?,
        };
        let step = match step {
            ReflectedFieldStep::Named(name) => Proj::Field(name.clone()),
            ReflectedFieldStep::At(index) => Proj::FieldAt(index.key()),
        };
        let Some(ty) = node.ty.map(TypeHandle::from) else {
            return self.refuse("expr.untyped");
        };
        place.project(step, ty);
        Ok(place)
    }

    /// Whether the read of the reference the accessor chain `call` returns may
    /// be its consumer's setup's: no object it reads through is a temporary
    /// the check materialized, and its root, when it has one, is a place.
    pub fn chain_root_reads_place(&mut self, ctx: &Context, call: &ExprTree) -> bool {
        if self
            .chain_objects(ctx, call)
            .any(|object| self.uses_materialized(object))
        {
            return false;
        }
        let root = self.place_chain(ctx, call).last().copied();
        root.is_none_or(|root| self.place(ctx, root).is_ok())
    }

    /// The place of the referent of the reference `expression` reads
    /// ([`Self::read_reference`]): the call's handle, stored in a hidden
    /// `$call_ref_r<N>` slot named after its register, a `ref` binding typed
    /// as the reference; the loans the reference's origin and the call's
    /// interior references name, each rooted at its owner's slot, mutable as
    /// the reference is, or, for a parametric mutability, as the caller writes
    /// through it (`written`), and setup loans when the read of it is the
    /// call's setup's (`setup`); then the slot's root place, typed as the
    /// referent and reached through the slot. A reference its consumer's setup
    /// awaits, unless a direct call returns it, lends through setup loans, its
    /// read beginning after them; a pointer's pointee is a shared alias of the
    /// storage; and a referent a view receiver reaches takes the view's own
    /// loans' place, setup. A receiver the reference's origin does not name is
    /// not lent: a pointer field's owner may die once the pointer is loaded.
    pub fn reference_result_place(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        (setup, written): (bool, bool),
    ) -> Result<Place, EmitError> {
        let Some((reference, call)) = self.read_reference(expression) else {
            return self.refuse("place.reference_result");
        };
        let Some(node) = self.tables.expression(call.node) else {
            return self.refuse("expr.unchecked");
        };
        let awaited = !self.calls_function(ctx, node) && self.awaits_setup_read(node.id);
        let handle = self.reference_handle(ctx, call, reference)?;
        let reference = reference.handle(ctx);
        self.held_reference_place(
            ctx,
            (call, node),
            (reference, handle),
            (setup, written, awaited),
        )
    }

    /// The place of the referent the reference `handle`, typed `reference`,
    /// that `call`, node `node`, returned designates: the handle stored in a
    /// hidden `$call_ref_r<N>` slot, bound as a reference, with the loans
    /// [`Self::reference_result_place`] names, setup ones when the read is the
    /// call's setup's or its consumer's setup `awaited` it, then the slot's
    /// root place, typed as the referent and reached through the slot.
    pub fn held_reference_place(
        &mut self,
        ctx: &mut Context,
        (call, node): (&ExprTree, &CheckedExpr),
        (storage_ty, handle): (TypeHandle, Value),
        (setup, written, awaited): (bool, bool, bool),
    ) -> Result<Place, EmitError> {
        let setup = setup || awaited;
        let Some(reg) = self.value_regs.get(&handle).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let Some(reference) = dyn_cast::<RefType>(ctx, storage_ty).map(|held| held.origin) else {
            return self.refuse("expr.reference_result");
        };
        let Some(mutability) = reference.mutability(ctx) else {
            return self.refuse("expr.reference_result");
        };
        let slot = self.typed_slot(ctx, &format!("{CALL_REF_SLOT}{reg}"), storage_ty)?;
        self.bind_reference(ctx, slot)?;
        self.store_handle(ctx, handle, slot, storage_ty)?;
        let origins = checked_places(ctx, node, reference.uncast(ctx), None);
        let object = match &node.op {
            CheckedOp::Member { object, .. }
            | CheckedOp::Index { object, .. }
            | CheckedOp::MultiIndex { object, .. } => Some(*object),
            op => self.tables.method_receiver(op),
        };
        let shared = object
            .and_then(|object| self.tables.expression(object))
            .and_then(|object| object.ty.as_ref())
            .is_some_and(|ty| ty.is_pointer(ctx));
        let mut loans = Vec::new();
        for origin in origins {
            let named = self.loaned(ctx, |slots| slots.interior_origin(origin, None));
            let Some(canonical) = named else {
                continue;
            };
            loans.push(PlaceLoan {
                place: self.slot_root(canonical.root),
                mutable: reference_loan_mutable(&mutability, written),
                interior: interior_path(&canonical),
                shared,
                setup,
            });
        }
        let receiver = self.place_chain(ctx, call).into_iter().find_map(|object| {
            (!self.rooted_at_held(object))
                .then(|| self.place(ctx, object).ok())
                .flatten()
        });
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
        if !loans.is_empty() {
            self.establish_loans(ctx, slot, &loans, &node.location())?;
            self.aggregate_loans.insert(slot, loans);
        }
        if awaited {
            self.begin_awaited_setup_read(ctx, node.id);
        }
        let mut place = Place::root(slot, Some(storage_ty));
        place.ty = referent(ctx, storage_ty);
        place.through = Some(slot);
        Ok(place)
    }

    /// The value of the referent the reference `expression` reads
    /// ([`Self::read_reference`]): a direct call's, a conditional's, a method's whose origin
    /// borrows an argument, and one its consumer's setup reads, the
    /// `lit.ref.load` of its place ([`Self::reference_result_place`]); any
    /// other, the `lit.ref.load` of its bare handle; then its copy, which
    /// names its type's `__copyinit__`, unless the check loads it with no
    /// copy.
    pub fn reference_value(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        setup: bool,
    ) -> Result<Value, EmitError> {
        let Some((_, call)) = self.read_reference(expression) else {
            return self.refuse("expr.reference_result");
        };
        let Some(node) = self.tables.expression(call.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        let placed = matches!(
            node.op,
            CheckedOp::Call { .. } | CheckedOp::Address { .. } | CheckedOp::IfExpr { .. }
        ) || self.reference_borrows_argument(ctx, node)
            || setup
            || self.awaits_setup_read(node.id);
        let (read, ty) = if placed {
            let read = self.placed_reference_read(ctx, expression, setup)?;
            let Some(ty) = self.value_tys.get(&read).copied() else {
                return self.refuse("expr.untyped");
            };
            (read, ty)
        } else {
            let Some((reference, _)) = self.read_reference(expression) else {
                return self.refuse("expr.reference_result");
            };
            let ty = reference.referent;
            let handle = self.reference_handle(ctx, call, reference)?;
            let read = self.fresh(&location, None);
            let op = RefLoadOp::new(ctx, handle, None, ty).get_operation();
            self.define(ctx, op, &[read]);
            (op.deref(ctx).get_result(0), ty)
        };
        self.value_tys.insert(read, ty);
        if self.loads_without_copy(expression) {
            return Ok(read);
        }
        self.copy_read(ctx, read, ty, (&location, None))
    }

    /// The referent the reference `expression` reads, read where it lies with
    /// no copy.
    pub fn uncopied_reference_value(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
    ) -> Result<Value, EmitError> {
        self.placed_reference_read(ctx, expression, false)
    }

    /// The `lit.ref.load` of the place of the referent the reference
    /// `expression` reads ([`Self::reference_result_place`]), typed as the
    /// place, else as the call.
    pub fn placed_reference_read(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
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
        let Some(ty) = place.ty.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        let read = self.load_place(ctx, &place, ty, (&location, place.root))?;
        self.value_tys.insert(read, ty);
        Ok(read)
    }

    /// The `ref` binding of slot `reference` to the bare reference result
    /// `value` reads: the call's handle itself stored in the slot, typed as
    /// the reference, which every read and write of the binding goes through;
    /// then the setup loans the reference's origin and the interior the
    /// binding's type names (`declared`), else the call's, name, each on the
    /// place of the argument rooted at its owner, else on its owner's slot,
    /// mutable as the binding borrows (`mutable`). An accessor's arguments are
    /// no candidates: its loans name the owners' slots.
    pub fn reference_binding(
        &mut self,
        ctx: &mut Context,
        (value, reference): (&ExprTree, VarId),
        (mutable, declared): (bool, Option<ParamKey>),
        site: &mojito_common::token::SourceSpan,
    ) -> Result<(), EmitError> {
        let handle = self.bound_handle(ctx, value)?;
        let Some((result, call)) = self.read_reference(value) else {
            return self.refuse("ref.reference_result");
        };
        let Some(node) = self.tables.expression(call.node) else {
            return self.refuse("expr.unchecked");
        };
        let named = checked_places(ctx, node, result.origin.uncast(ctx), declared);
        self.bind_handle(ctx, (value, reference, handle), (mutable, named), site)
    }

    /// The handle the bare reference result `value` reads gives a binding of
    /// it.
    pub fn bound_handle(
        &mut self,
        ctx: &mut Context,
        value: &ExprTree,
    ) -> Result<Value, EmitError> {
        match self.read_reference(value) {
            Some((result, call)) => self.reference_handle(ctx, call, result),
            None => self.refuse("ref.reference_result"),
        }
    }

    /// Bind slot `reference` to `handle`, what the bare reference result
    /// `value` reads ([`Self::bound_handle`]), as [`Self::reference_binding`]
    /// binds it, with a setup loan on each of the places `named`.
    pub fn bind_handle(
        &mut self,
        ctx: &mut Context,
        (value, reference, handle): (&ExprTree, VarId, Value),
        (mutable, named): (bool, Vec<ParamKey>),
        site: &mojito_common::token::SourceSpan,
    ) -> Result<(), EmitError> {
        let Some((result, call)) = self.read_reference(value) else {
            return self.refuse("ref.reference_result");
        };
        let Some(node) = self.tables.expression(call.node) else {
            return self.refuse("expr.unchecked");
        };
        self.bind_reference(ctx, reference)?;
        let binding_ty = result.handle(ctx);
        self.type_slot(ctx, reference, binding_ty);
        self.store_handle(ctx, handle, reference, binding_ty)?;
        let mut candidates = Vec::new();
        let arguments: Vec<&ExprTree> = match &node.op {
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
            if let Ok(place) = self.place(ctx, argument) {
                candidates.push((owner, place));
            }
        }
        let mut loans = Vec::new();
        for origin in named {
            let named_owner = place_owner(ctx, origin);
            let fallback = candidates
                .iter()
                .find(|(owner, _)| named_owner.is_some() && *owner == named_owner)
                .map(|(_, place)| place.root);
            let named = self.loaned(ctx, |slots| slots.interior_origin(origin, fallback));
            let Some(canonical) = named else {
                continue;
            };
            let place = match candidates
                .iter()
                .find(|(_, place)| place.root == canonical.root)
            {
                Some((_, place)) => place.clone(),
                None => self.slot_root(canonical.root),
            };
            loans.push(PlaceLoan {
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
        ty: TypeHandle,
    ) -> Result<(), EmitError> {
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(ty),
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, handle, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// Whether the check loads `expression`'s value with no copy
    /// ([`ImplicitOp::LoadNoCopy`]), under the uses over it.
    fn loads_without_copy(&self, expression: &ExprTree) -> bool {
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
    /// the uses over it: its name's, or the binding its [`ExprPlace`] roots at.
    fn place_owner(&self, argument: &ExprTree) -> Option<mojito_common::owner::OwnerId> {
        let (used, _) = self.used(argument, "arg").ok()?;
        let node = self.tables.expression(used.node)?;
        node.binding
            .or_else(|| used.place.as_ref().map(|place| place.owner))
    }

    /// The objects the accessor chain `call` reads through, innermost last,
    /// each under its uses.
    fn place_chain<'e>(&self, ctx: &Context, call: &'e ExprTree) -> Vec<&'e ExprTree> {
        self.chain_objects(ctx, call)
            .map(|object| self.handled(object))
            .collect()
    }

    /// The objects the accessor chain `call` reads through, innermost last,
    /// each with the uses over it.
    fn chain_objects<'e>(
        &self,
        ctx: &Context,
        call: &'e ExprTree,
    ) -> impl Iterator<Item = &'e ExprTree> {
        std::iter::successors(self.chain_object(ctx, call), |object| {
            self.chain_object(ctx, self.handled(object))
        })
    }

    /// The object `call` reads through; `None` for a call that ends its
    /// chain, a free one or a static one, whose receiver is a type.
    fn chain_object<'e>(&self, ctx: &Context, call: &'e ExprTree) -> Option<&'e ExprTree> {
        let node = self.tables.expression(call.node)?;
        if node.op.is_method_call() {
            return self
                .method_receiver(call, node)
                .filter(|receiver| self.type_receiver(ctx, receiver).is_none());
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
    fn uses_materialized(&self, expression: &ExprTree) -> bool {
        let handled = self.handled(expression).node;
        std::iter::successors(Some(expression), |used| {
            (used.node != handled)
                .then(|| used.children.first())
                .flatten()
        })
        .any(|used| self.tables.materialized_temporary(used.node).is_some())
    }

    /// Whether method call `node`'s reference result has an origin rooted at
    /// storage other than its receiver's: an argument's place or the slot a
    /// temporary argument is held in, or storage an argument's type names
    /// through a binder the call bound.
    fn reference_borrows_argument(&self, ctx: &Context, node: &CheckedExpr) -> bool {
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
        let roots = origin_place_roots(ctx, reference.origin.uncast(ctx));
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

    /// The binding the place node `place` is rooted at, through every field,
    /// subscript, and variant projection.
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

/// The places call `node`'s reference result may point into: the interior the
/// type of the binding that takes it names (`declared`), else the call's
/// interior reference, and the places the result's origin, `origin`, names.
fn checked_places(
    ctx: &Context,
    node: &CheckedExpr,
    origin: ParamKey,
    declared: Option<ParamKey>,
) -> Vec<ParamKey> {
    let interior = node
        .op
        .callee()
        .and_then(|callee| callee.interior_reference);
    named_places(ctx, declared.or(interior), Some(origin))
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
