//! A capturing closure's storage in the body declaring it, the
//! counterpart of upstream's `ClosureEmitter::emitClosure`, which calls the
//! storage's `__init__` over the closure's captures and stores the closure
//! value it returns, and of its `resolveAnonymousClosure`, which does so
//! where a lambda stands: the storage's construction
//! ([`Emitter::closure_storage`]), a lambda's in a slot of its own
//! ([`Emitter::lambda_slot`]), and the receiver a call of the closure passes
//! its lifted body, a method of the storage
//! ([`Emitter::closure_receiver`]). That body takes the storage as its
//! `self` ([`StorageReceiver`]) and reaches each capture through a
//! reference to the field keeping it, as upstream's
//! `liftClosureIntoMethod` rewires a capture's uses
//! ([`Emitter::capture_storage_prologue`]).
//!
//! A call records the accesses it makes to the owners the closures it calls
//! capture, and keeps those owners alive past its op ([`CallCaptures`]): a
//! closure's captures are no loans of its own, so nothing else holds them
//! through the call.

use std::collections::HashSet;

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_ast::ast::CaptureKind;
use mojito_checked::checked::{CheckedExpr, CheckedNodeId, CheckedOp, CheckedStmtId};
use mojito_common::token::SourceSpan;
use mojito_dialect::lit::origin::PayloadSeg;
use mojito_dialect::lit::var::RefLoadOp;
use mojito_dialect::mojito::call::PayloadCaptureAccess;
use mojito_dialect::types::import_type;
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::closures::{
    CaptureSlots, CaptureStorage, ClosureStorage, NestedCapture, NestedInfo, storage_parameter,
};
use mojito_ir::slots::BINDING_SLOT_TAG;
use mojito_ir::{MirLoan, MirPlace, Proj};
use mojito_types::origin::{CaptureAccess, CaptureOrigin, Mutability, Origin, OwnerId};
use mojito_types::types::{Ty, TyKind};

use crate::calls::{CallTarget, child};
use crate::emitter::{EmitError, Emitter};

/// The storage a closure's lifted body is a method of, which it takes as
/// its leading `read` parameter, and the captures its fields hold.
pub struct StorageReceiver<'a> {
    pub storage: &'a ClosureStorage,
    pub captures: &'a [NestedCapture],
    /// The captures an assignment in the body shadows rather than writes.
    pub shadowed: HashSet<String>,
    /// The closure's declaration, where its captures are bound.
    pub location: SourceSpan,
}

impl StorageReceiver<'_> {
    /// The storage parameter's name, `self` unless a capture is, and type.
    pub fn parameter(&self) -> (String, Ty) {
        let (names, _, _) = storage_parameter(self.storage, self.captures);
        (names.concat(), self.storage.ty.clone())
    }

    /// The slots the captures bind, from slot `first` on.
    pub fn capture_slots(&self, first: usize) -> CaptureSlots {
        let location = self.location.clone();
        CaptureSlots::of(self.captures, Some(self.storage), first, location)
    }
}

/// What the closures a call reaches add to it: the accesses it makes to the
/// owners they capture, each root slot one of its trailing operands, and
/// the slots kept alive past its op, those its closure arguments capture,
/// then those the closure it calls does.
#[derive(Default)]
pub struct CallCaptures {
    pub accesses: Vec<(VarId, PayloadCaptureAccess)>,
    pub arguments: Vec<VarId>,
    pub callee: Vec<VarId>,
}

impl Emitter<'_> {
    /// Bind each capture slot of a body taking its closure's `storage`, at
    /// the body's head, to a reference to the field keeping it, as the
    /// lowering's `capture_storage_prologue` binds it: the handle a
    /// reference field stores, loaded out of a borrow of the field, else a
    /// reference to the owned field. Every use of the capture goes through
    /// it.
    pub fn capture_storage_prologue(
        &mut self,
        ctx: &mut Context,
        storage: &CaptureStorage,
    ) -> Result<(), EmitError> {
        let origin = (&storage.location, storage.slot);
        for capture in &storage.fields {
            let handle_ty = capture.handle_ty();
            let mut place = MirPlace::root(storage.slot, Some(storage.ty.clone()));
            place.project(Proj::Field(capture.field.clone()), capture.ty.clone());
            let handle = if capture.stores_handle() {
                let borrow_ty = self.place_handle_ty(&place, Mutability::Immutable)?;
                let borrow = self.place_reference(ctx, &place, &borrow_ty, origin)?;
                let read = self.fresh(&storage.location, Some(storage.slot));
                let ty = import_type(ctx, &handle_ty).map_err(|error| self.failed(&error))?;
                let op = RefLoadOp::new(ctx, borrow, None, ty).get_operation();
                self.define(ctx, op, &[read]);
                op.deref(ctx).get_result(0)
            } else {
                self.place_reference(ctx, &place, &handle_ty, origin)?
            };
            self.slot_tys.insert(capture.slot, handle_ty.clone());
            self.bind_reference(ctx, capture.slot)?;
            self.store_handle(ctx, handle, capture.slot, &handle_ty)?;
        }
        Ok(())
    }

    /// The closure node `node` names or, a lambda, declares.
    pub fn named_closure(&self, node: &CheckedExpr) -> Option<&NestedInfo> {
        match &node.op {
            CheckedOp::Identifier(..) => self.closure(node.binding),
            CheckedOp::Lambda { def } => self.closure(self.tables.statement(*def)?.binding),
            _ => None,
        }
    }

    /// The closure value of `info`, whose storage is `storage`, at `at`, as
    /// the lowering's `build_closure_storage` builds it: a call of the
    /// storage's `__init__` with one argument per capture, in capture order:
    /// a reference capture's place lent, as mutable as its field; a moved
    /// one's storage forwarded, or read when a reference reaches it; and a `var` capture's place read, or lent
    /// where the parameter copying it takes it by address.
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
                    let handle_ty = self.place_handle_ty(&place, reference.mutability.clone())?;
                    self.place_reference(ctx, &place, &handle_ty, origin)?
                }
                _ if moved && place.through.is_none() => self.slot_forward(ctx, place.root, at)?,
                _ if declared.by_address => self.addressed_place(ctx, &place, at)?,
                _ => {
                    let value = self.load_place(ctx, &place, field, origin)?;
                    self.value_tys.insert(value, field.clone());
                    value
                }
            });
        }
        let ty = storage.instance_ty.clone();
        let Some((structure, parameters)) = ty.kind().as_non_simd_struct() else {
            return self.refuse("expr.untyped");
        };
        let callee = self.callee_symbol(ctx, &format!("{structure}.__init__"), parameters)?;
        let dest = self.fresh(at, None);
        self.call_op(
            ctx,
            CallTarget::function(callee),
            operands,
            (dest, ty.clone()),
            (None, None),
        )
    }

    /// The slot holding the storage of lambda `node`, whose hidden `def` is
    /// statement `def`, built where it stands, as the lowering's
    /// `lambda_storage_slot` builds it: its body emitted there, then its
    /// closure value stored in a slot of its own, which a reading consumer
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
        self.hold(ctx, value, &storage.instance_ty).map(Some)
    }

    /// The receiver a call at `location` of the closure `info` by name
    /// passes its lifted body, as the lowering's `lower_direct_nested_call`
    /// reads it: the storage this frame holds, by value when it is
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
        let place = self.capture_place(ctx, &closure_capture(info, storage.ty.clone()))?;
        let origin = (location, place.root);
        if storage.declared.register_passable() {
            let value = self.load_place(ctx, &place, &storage.ty, origin)?;
            self.value_tys.insert(value, storage.ty.clone());
            return Ok(Some(value));
        }
        let handle_ty = self.place_handle_ty(&place, Mutability::Immutable)?;
        self.place_reference(ctx, &place, &handle_ty, origin)
            .map(Some)
    }

    /// What the closures call `node`, which `expression` evaluates, reaches
    /// add to it, its arguments `args`: the accesses its contract records,
    /// else its callee's, and the slots its closure arguments capture.
    pub fn call_captures(
        &self,
        ctx: &Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        args: &[CheckedNodeId],
    ) -> Result<CallCaptures, EmitError> {
        let captures = node
            .op
            .selected_call()
            .map(|contract| &contract.captures)
            .or_else(|| node.op.callee()?.capture_accesses.as_ref());
        Ok(CallCaptures {
            accesses: match captures {
                Some(captures) => self.captured_accesses(ctx, captures)?,
                None => Vec::new(),
            },
            arguments: self.argument_keepalives(
                args.iter()
                    .filter_map(|argument| child(expression, *argument)),
            ),
            callee: Vec::new(),
        })
    }

    /// The accesses `captures` records of the owners this frame holds, as
    /// the lowering's `call_capture_accesses` maps them to their slots.
    pub fn captured_accesses(
        &self,
        ctx: &Context,
        captures: &[CaptureOrigin],
    ) -> Result<Vec<(VarId, PayloadCaptureAccess)>, EmitError> {
        captures
            .iter()
            .filter_map(|capture| {
                let Origin::Place(place) = &capture.origin else {
                    return None;
                };
                let root = self.owner_slots.get(&place.root).copied()?;
                Some((root, &place.path, capture.access))
            })
            .map(|(root, path, access)| {
                let path = path
                    .iter()
                    .map(|segment| PayloadSeg::import(ctx, segment))
                    .collect::<Result<_, _>>()
                    .map_err(|error| self.failed(&error))?;
                let write = access == CaptureAccess::Write;
                Ok((root, PayloadCaptureAccess { path, write }))
            })
            .collect()
    }

    /// The slots a call keeps alive for its closure arguments among `args`,
    /// a name or a lambda, as the lowering's
    /// `emit_nested_closure_argument_keepalives` finds them: a closure's own
    /// slot, but one holding its storage, which the argument copies or
    /// takes, and the owners its reference captures reach.
    pub fn argument_keepalives<'e>(&self, args: impl Iterator<Item = &'e HirExpr>) -> Vec<VarId> {
        let mut owners = Vec::new();
        for argument in args {
            let mut argument = self.handled(argument);
            if let Some(CheckedOp::Named { value, .. }) =
                self.tables.expression(argument.node).map(|node| &node.op)
                && let Some(value) = child(argument, *value)
            {
                argument = self.handled(value);
            }
            let Some(info) = self
                .tables
                .expression(argument.node)
                .and_then(|node| self.named_closure(node))
            else {
                continue;
            };
            let mut seen = HashSet::new();
            if info.storage.is_some() {
                seen.insert(info.binding);
            } else {
                let own = closure_capture(info, Ty::error());
                self.reach_capture(&own, &mut seen, &mut |slot, _| keep(&mut owners, slot));
            }
            for capture in &info.captures {
                self.reach_capture(capture, &mut seen, &mut |slot, _| keep(&mut owners, slot));
            }
        }
        owners
    }

    /// The slots a call of the closure `info` keeps alive, as the
    /// lowering's `emit_capture_keepalives` finds them: the one holding its
    /// storage, then the owners its reference captures reach.
    pub fn callee_keepalives(&self, info: &NestedInfo) -> Vec<VarId> {
        let mut owners: Vec<VarId> = info
            .storage
            .as_ref()
            .and_then(|_| self.owner_slots.get(&info.binding).copied())
            .into_iter()
            .collect();
        let mut seen = HashSet::new();
        for capture in &info.captures {
            self.reach_capture(capture, &mut seen, &mut |slot, _| keep(&mut owners, slot));
        }
        owners
    }

    /// The loans the value of the closure `info` carries into its storage,
    /// as the lowering's `collect_capture_loans` makes them: one of each
    /// owner its reference captures reach, mutable as the capture is.
    pub fn capture_loans(&self, info: &NestedInfo) -> Vec<MirLoan> {
        let mut loans: Vec<MirLoan> = Vec::new();
        let mut seen = HashSet::new();
        for capture in &info.captures {
            self.reach_capture(capture, &mut seen, &mut |slot, kind| {
                if !loans.iter().any(|loan| loan.place.root == slot) {
                    loans.push(MirLoan {
                        place: MirPlace::root(slot, self.slot_tys.get(&slot).cloned()),
                        mutable: matches!(kind, CaptureKind::Mut | CaptureKind::Ref),
                        interior: None,
                        shared: false,
                        setup: false,
                    });
                }
            });
        }
        loans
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

    /// The place `capture` captures, as the lowering's `capture_place`
    /// finds it: the place the `ref` binding it names aliases, reached
    /// through the binding, else its slot's, typed as the capture where
    /// nothing in the body typed it; and one holding a run-time reference
    /// is its referent, reached through it.
    fn capture_place(
        &mut self,
        ctx: &mut Context,
        capture: &NestedCapture,
    ) -> Result<MirPlace, EmitError> {
        let slot = self.captured_slot(ctx, capture)?;
        if let Some(loan) = self.aliases.get(&slot) {
            let mut place = loan.place.clone();
            place.through = Some(slot);
            return Ok(place);
        }
        let ty = self
            .slot_tys
            .entry(slot)
            .or_insert_with(|| capture.ty.clone())
            .clone();
        let mut place = MirPlace::root(slot, Some(ty.clone()));
        if self.runtime_aliases.contains(&slot)
            && let TyKind::Ref(reference) = ty.kind()
        {
            place.ty = Some(reference.referent.clone());
            place.through = Some(slot);
        }
        Ok(place)
    }

    /// The slot of the binding `capture` captures, as the lowering's
    /// `binding_var` interns it: the one the body bound it to, else the one
    /// of its spelling no other binding claims, a parameter nothing read
    /// yet, else one tagged with the binding.
    fn captured_slot(
        &mut self,
        ctx: &mut Context,
        capture: &NestedCapture,
    ) -> Result<VarId, EmitError> {
        if let Some(slot) = self.owner_slots.get(&capture.binding) {
            return Ok(*slot);
        }
        let candidate = self.intern_slot(ctx, &capture.name)?;
        let slot = if self.owner_slots.values().any(|slot| *slot == candidate) {
            let name = format!("{}{BINDING_SLOT_TAG}{}", capture.name, capture.binding.0);
            self.intern_slot(ctx, &name)?
        } else {
            candidate
        };
        self.owner_slots.insert(capture.binding, slot);
        Ok(slot)
    }
}

/// The closure `info` itself as an immutable reference capture of type
/// `ty`.
fn closure_capture(info: &NestedInfo, ty: Ty) -> NestedCapture {
    NestedCapture {
        name: info.source_name.clone(),
        binding: info.binding,
        ty,
        kind: CaptureKind::Imm,
        binds_reference: false,
    }
}

/// Add `slot` to `owners` unless it is among them.
fn keep(owners: &mut Vec<VarId>, slot: VarId) {
    if !owners.contains(&slot) {
        owners.push(slot);
    }
}
