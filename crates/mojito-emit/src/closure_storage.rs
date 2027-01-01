//! A capturing closure's storage in the body declaring it, the
//! counterpart of upstream's `ClosureEmitter::emitClosure`, which calls the
//! storage's `__init__` over the closure's captures and stores the closure
//! value it returns, and of its `resolveAnonymousClosure`, which does so
//! where a lambda stands: the storage's construction
//! ([`Emitter::closure_storage`]), a lambda's in a slot of its own
//! ([`Emitter::lambda_slot`]), and the receiver a call of the closure passes
//! its lifted body, a method of the storage
//! ([`Emitter::closure_receiver`]).
//!
//! That body is emitted knowing its captures alone, each a local holding a
//! reference to what it captures ([`BodyCapture`]): one the capture list names
//! is bound as the body opens ([`Emitter::bind_capture`]), as upstream's
//! `createCaptureValues` binds it, and any other before the first step that
//! names it ([`Emitter::bind_named_captures`]), as `addCaptureValue` does.
//! Once it is built it becomes the storage's method
//! ([`Emitter::lift_into_method`]): it takes the storage as its `self`
//! ([`StorageReceiver`]), and its head makes each reference to the field
//! keeping the capture, as upstream's `liftClosureIntoMethod` rewires a
//! capture's uses.
//!
//! A call records the accesses it makes to the owners the closures it calls
//! capture ([`CapturedAccesses`]), each root slot an operand of its op, so
//! they die after it with its other operands.

use mojito_checked::ast_type::AstType;
use mojito_dialect::lit::origin::place_parts;
use mojito_dialect::lit::signature::PayloadCapture;
use mojito_dialect::lit::types::OriginMutSlot;
use std::collections::HashSet;

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_ast::ast::CaptureKind;
use mojito_checked::checked::{
    CheckedExpr, CheckedOp, CheckedStmtId, CheckedStmtOp, WalkResult, Walked,
};
use mojito_checked::steps::{StmtPart, Suite};
use mojito_common::owner::OwnerId;
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::lit::var::RefLoadOp;
use mojito_dialect::mojito::call::PayloadCaptureAccess;
use mojito_dialect::mojito::slot::referent;
use mojito_dialect::place::{Place, PlaceLoan, Proj};

use crate::calls::CallTarget;
use crate::closure_analysis::{
    BodyCapture, ClosureStorage, NestedCapture, NestedInfo, analyze_captures, def_of,
    storage_parameter,
};
use crate::emitter::{EmitError, Emitter};
use crate::suites::BodyStep;

/// The storage a closure's lifted body becomes a method of, which it takes as
/// its leading `read` parameter, and the captures its fields hold.
pub struct StorageReceiver<'a> {
    pub storage: &'a ClosureStorage,
    pub captures: &'a [NestedCapture],
    /// The closure's declaration, where its captures are bound.
    pub location: SourceSpan,
}

impl StorageReceiver<'_> {
    /// The storage parameter's name, `self` unless a capture is, and type.
    pub fn parameter(&self) -> (String, AstType) {
        let (names, _, _) = storage_parameter(self.storage, self.captures);
        (names.concat(), self.storage.ty)
    }
}

/// The accesses a call makes to the owners the closures it reaches capture,
/// each root slot one of its trailing operands.
pub type CapturedAccesses = Vec<(VarId, PayloadCaptureAccess)>;

impl Emitter<'_> {
    /// Bind each capture that `step` names and no step before it did, in
    /// capture order: one a name reads or writes, and one a closure it declares
    /// captures through this body.
    pub fn bind_named_captures(
        &mut self,
        ctx: &mut Context,
        step: BodyStep,
    ) -> Result<(), EmitError> {
        self.read_captures(ctx);
        if self.captures.iter().all(|capture| capture.slot.is_some()) {
            return Ok(());
        }
        let named = self.named_bindings(step);
        for index in 0..self.captures.len() {
            let capture = &self.captures[index];
            if capture.slot.is_none() && named.contains(&capture.binding) {
                self.bind_capture(ctx, index)?;
            }
        }
        Ok(())
    }

    /// Bind the capture at `index` of the body's to its slot, declared here
    /// unless the body opened with it: a `ref` binding holding the reference to
    /// what is captured, which every use of the capture goes through.
    pub fn bind_capture(&mut self, ctx: &mut Context, index: usize) -> Result<(), EmitError> {
        let BodyCapture {
            binding,
            handle_ty,
            slot,
            ..
        } = self.captures[index];
        let slot = if let Some(slot) = slot {
            slot
        } else {
            let name = self.captures[index].name.clone();
            self.declare_local(ctx, &name)?
        };
        self.captures[index].slot = Some(slot);
        self.owner_slots.insert(binding, slot);
        self.type_slot(ctx, slot, handle_ty.0);
        self.bind_reference(ctx, slot)
    }

    /// Make the body, whose every step is taken, the method of `storage`, which
    /// its leading argument is from here on. At its head each capture's slot,
    /// one no step named included, takes the reference to the field keeping it:
    /// the handle a reference field stores, loaded out of a borrow of the
    /// field, else a reference to the owned field.
    ///
    /// What the body built still names the enclosing binders and each captured
    /// origin's provisional parameter
    /// ([`crate::storage_binders::StorageReplacement::lifting`]).
    pub fn lift_into_method(
        &mut self,
        ctx: &mut Context,
        storage: &StorageReceiver<'_>,
    ) -> Result<(), EmitError> {
        for index in 0..self.captures.len() {
            if self.captures[index].slot.is_none() {
                self.bind_capture(ctx, index)?;
            }
        }
        let (name, ty) = storage.parameter();
        self.receive(ctx, name, ty);
        self.at_head(ctx, |emitter, ctx| {
            let fields = storage.captures.iter().zip(&storage.storage.fields);
            for (index, (capture, (field, field_ty))) in fields.enumerate() {
                let Some(slot) = emitter.captures[index].slot else {
                    continue;
                };
                let origin = (&storage.location, RECEIVER);
                let handle_ty = capture.handle_ty(ctx, *field_ty).0;
                let mut place = Place::root(RECEIVER, Some(ty.0));
                place.project(Proj::Field(field.clone()), field_ty.0);
                let handle = if capture.stores_handle(ctx, *field_ty) {
                    let borrow_ty =
                        emitter.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
                    let borrow = emitter.place_reference(ctx, &place, borrow_ty, origin)?;
                    let read = emitter.fresh(&storage.location, Some(RECEIVER));
                    let op = RefLoadOp::new(ctx, borrow, None, handle_ty).get_operation();
                    emitter.define(ctx, op, &[read]);
                    op.deref(ctx).get_result(0)
                } else {
                    emitter.place_reference(ctx, &place, handle_ty, origin)?
                };
                emitter.store_handle(ctx, handle, slot, handle_ty)?;
            }
            Ok(())
        })
    }

    /// The closure node `node` names or, a lambda, declares.
    pub fn named_closure(&self, node: &CheckedExpr) -> Option<&NestedInfo> {
        match &node.op {
            CheckedOp::Identifier(..) => self.closure(node.binding),
            CheckedOp::Lambda { def } => self.closure(self.tables.statement(*def)?.binding),
            _ => None,
        }
    }

    /// The closure value of `info`, whose storage is `storage`, at `at`: a
    /// call of the storage's `__init__` with one argument per capture, in
    /// capture order: a reference capture's place lent, as mutable as its
    /// field; a moved one's storage forwarded, or read when a reference
    /// reaches it; and a `var` capture's place read, or lent where the
    /// parameter copying it takes it by address.
    pub fn closure_storage(
        &mut self,
        ctx: &mut Context,
        info: &NestedInfo,
        storage: &ClosureStorage,
        at: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let mut operands = Vec::with_capacity(info.captures.len());
        for ((capture, (_, field)), declared) in info
            .captures
            .iter()
            .zip(&storage.fields)
            .zip(&storage.declared.fields)
        {
            let place = self.capture_place(ctx, capture)?;
            let origin = (at, place.root);
            let moved = capture.kind == CaptureKind::Move;
            operands.push(match &declared.reference {
                Some(reference) if !moved => {
                    let handle_ty =
                        self.place_handle_ty(ctx, &place, reference.mutability.clone())?;
                    self.place_reference(ctx, &place, handle_ty, origin)?
                }
                _ if moved && place.through.is_none() => self.slot_forward(ctx, place.root, at)?,
                _ if declared.by_address => self.addressed_place(ctx, &place, at)?,
                _ => {
                    let value = self.load_place(ctx, &place, field.0, origin)?;
                    self.value_tys.insert(value, field.0);
                    value
                }
            });
        }
        let ty = storage.instance_ty;
        let Some((initializer, parameters)) = ty.non_simd_struct(ctx).map(|structure| {
            let initializer = format!("{}.__init__", structure.symbol);
            (initializer, structure.args.clone())
        }) else {
            return self.refuse("expr.untyped");
        };
        let callee = self.applied_symbol(ctx, &initializer, parameters)?;
        let dest = self.fresh(at, None);
        self.call_op(
            ctx,
            CallTarget::function(callee),
            operands,
            (dest, ty.0),
            None,
        )
    }

    /// The slot holding the storage of lambda `node`, whose hidden `def` is
    /// statement `def`, built where it stands: its body emitted there, then
    /// its closure value stored in a slot of its own, which a reading consumer
    /// lends and an owning one takes. `None` for a lambda without storage.
    pub fn lambda_slot(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        def: CheckedStmtId,
    ) -> Result<Option<VarId>, EmitError> {
        let Some(info) = self.named_closure(node).cloned() else {
            return Ok(None);
        };
        let Some(storage) = &info.storage else {
            return Ok(None);
        };
        self.emit_closure(ctx, def);
        let value = self.closure_storage(ctx, &info, storage, &node.location())?;
        self.hold(ctx, value, storage.instance_ty.0).map(Some)
    }

    /// The receiver a call at `location` of the closure `info` by name passes
    /// its lifted body: the storage this frame holds, by value when it is
    /// register-passable, else its immutable reference. `None` for a closure
    /// without storage; one no frame holds is refused as
    /// `closure.storage_unheld`.
    pub fn closure_receiver(
        &mut self,
        ctx: &mut Context,
        info: &NestedInfo,
        location: &SourceSpan,
    ) -> Result<Option<Value>, EmitError> {
        let Some(storage) = &info.storage else {
            return Ok(None);
        };
        if !self.owner_slots.contains_key(&info.binding) {
            return self.refuse("closure.storage_unheld");
        }
        let place = self.capture_place(ctx, &closure_capture(info, storage.instance_ty))?;
        let origin = (location, place.root);
        if storage.declared.register_passable() {
            let value = self.load_place(ctx, &place, storage.instance_ty.0, origin)?;
            self.value_tys.insert(value, storage.instance_ty.0);
            return Ok(Some(value));
        }
        let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
        self.place_reference(ctx, &place, handle_ty, origin)
            .map(Some)
    }

    /// The accesses call `node` makes to the owners the closures it reaches
    /// capture: those its contract records, else its callee's.
    pub fn call_captures(&self, ctx: &Context, node: &CheckedExpr) -> CapturedAccesses {
        let captures = node
            .op
            .selected_call()
            .map(|contract| &contract.captures)
            .or_else(|| node.op.callee()?.capture_accesses.as_ref());
        captures.map_or_default(|captures| self.captured_accesses(ctx, captures))
    }

    /// The accesses `captures` records of the owners this frame holds, each on
    /// its owner's slot.
    pub fn captured_accesses(
        &self,
        ctx: &Context,
        captures: &[PayloadCapture],
    ) -> CapturedAccesses {
        captures
            .iter()
            .filter_map(|capture| {
                let (owner, path) = place_parts(ctx, capture.origin)?;
                let root = self.owner_slots.get(&owner).copied()?;
                let write = capture.write;
                Some((root, PayloadCaptureAccess { path, write }))
            })
            .collect()
    }

    /// The loans the value of the closure `info` carries into its storage: one
    /// of each owner its reference captures reach, mutable as the capture is.
    pub fn capture_loans(&self, info: &NestedInfo) -> Vec<PlaceLoan> {
        let mut reached: Vec<(VarId, CaptureKind)> = Vec::new();
        let mut seen = HashSet::new();
        for capture in &info.captures {
            self.reach_capture(capture, &mut seen, &mut |slot, kind| {
                if !reached.iter().any(|(owner, _)| *owner == slot) {
                    reached.push((slot, kind));
                }
            });
        }
        reached
            .into_iter()
            .map(|(slot, kind)| PlaceLoan {
                place: self.slot_root(slot),
                mutable: matches!(kind, CaptureKind::Mut | CaptureKind::Ref),
                interior: None,
                shared: false,
                setup: false,
            })
            .collect()
    }

    /// Visit the slot of the owner `capture` refers to, then, when that
    /// owner is a closure, those its own reference captures reach, each
    /// binding once. A copied or moved capture lives in its closure's
    /// storage, and reaches none.
    fn reach_capture(
        &self,
        capture: &NestedCapture,
        seen: &mut HashSet<OwnerId>,
        visit: &mut impl FnMut(VarId, CaptureKind),
    ) {
        if matches!(capture.kind, CaptureKind::Copy | CaptureKind::Move)
            || !seen.insert(capture.binding)
        {
            return;
        }
        if let Some(slot) = self.owner_slots.get(&capture.binding).copied() {
            visit(slot, capture.kind);
        }
        if let Some(captured) = self.closure(Some(capture.binding)) {
            for nested in &captured.captures {
                self.reach_capture(nested, seen, visit);
            }
        }
    }

    /// The place `capture` captures: the place the `ref` binding it names
    /// aliases, reached through the binding, else its slot's, typed as the
    /// capture where nothing in the body typed it; and one holding a run-time
    /// reference is its referent, reached through it.
    fn capture_place(
        &mut self,
        ctx: &Context,
        capture: &NestedCapture,
    ) -> Result<Place, EmitError> {
        let slot = self.captured_slot(capture)?;
        if let Some(loan) = self.aliases.get(&slot) {
            let mut place = loan.place.clone();
            place.through = Some(slot);
            return Ok(place);
        }
        let ty = self.slot_tys.get(&slot).copied().unwrap_or(capture.ty.0);
        self.type_slot(ctx, slot, ty);
        let mut place = Place::root(slot, Some(ty));
        if self.runtime_aliases.contains(&slot)
            && let Some(held) = referent(ctx, ty)
        {
            place.ty = Some(held);
            place.through = Some(slot);
        }
        Ok(place)
    }

    /// List the captures a statement of the closure's body added to its
    /// declaration since the step before. One is only ever added at the end.
    fn read_captures(&mut self, ctx: &Context) {
        let Some((declaration, storage)) = &self.body.closure else {
            return;
        };
        let (def, held) = (def_of(self.checked, *declaration), self.captures.len());
        if def.captures.len() > held {
            let registry = &self.scope.registry;
            let listed = BodyCapture::list(ctx, &analyze_captures(def), storage, registry);
            self.body.captures.extend(listed.into_iter().skip(held));
        }
    }

    /// Whether statement `id` is a nested `def`.
    fn nests(&self, id: CheckedStmtId) -> bool {
        (self.tables.statement(id)).is_some_and(|node| matches!(node.op, CheckedStmtOp::Def(_)))
    }

    /// The bindings the nodes `step` builds name: each expression's, each
    /// statement's, and those a closure declared there captures.
    fn named_bindings(&self, step: BodyStep) -> HashSet<OwnerId> {
        let parts = match step {
            BodyStep::Statement(id) => vec![StmtPart::Statement { id, suite: None }],
            // The body a nested `def` stands in names all it does at its close.
            BodyStep::Close(id) if self.nests(id) => {
                vec![StmtPart::Statement { id, suite: None }]
            }
            BodyStep::Open(id) | BodyStep::Enter(id, _) if self.nests(id) => Vec::new(),
            BodyStep::Open(id) => self.header(id, None),
            BodyStep::Enter(id, suite) => self.header(id, Some(suite)),
            BodyStep::Close(_) | BodyStep::End => Vec::new(),
        };
        let mut named = HashSet::new();
        let mut visit = |walked: Walked<'_>| {
            match walked {
                Walked::Expression(node) => named.extend(node.binding),
                Walked::Statement(node) => {
                    named.extend(node.binding);
                    if let CheckedStmtOp::Def(def) = &node.op {
                        named.extend(def.captures.iter().map(|capture| capture.binding));
                    }
                }
            }
            WalkResult::Advance
        };
        for part in parts.into_iter().filter(|part| part.is_emitted()) {
            match part {
                StmtPart::Expression(id) => self.tables.walk_expression(id, &mut visit),
                StmtPart::Statement { id, .. } => self.tables.walk(&[id], &mut visit),
            }
        }
        named
    }

    /// What compound statement `id` reads before it enters `suite`, or before
    /// it enters any.
    fn header(&self, id: CheckedStmtId, suite: Option<Suite>) -> Vec<StmtPart> {
        (self.tables.statement(id)).map_or_default(|node| node.op.header(suite))
    }

    /// The slot of the binding `capture` captures: the one the body bound it
    /// to, else the parameter's of its spelling nothing read yet.
    fn captured_slot(&mut self, capture: &NestedCapture) -> Result<VarId, EmitError> {
        match self.bound_slot(Some(capture.binding), &capture.name) {
            Some(slot) => Ok(slot),
            None => self.refuse("closure.capture_undeclared"),
        }
    }
}

/// The slot of a closure body's leading argument, its storage.
const RECEIVER: VarId = 0;

/// The closure `info` itself as an immutable reference capture of type
/// `ty`.
fn closure_capture(info: &NestedInfo, ty: AstType) -> NestedCapture {
    NestedCapture {
        name: info.source_name.clone(),
        binding: info.binding,
        ty,
        kind: CaptureKind::Imm,
        binds_reference: false,
        listed: false,
    }
}
