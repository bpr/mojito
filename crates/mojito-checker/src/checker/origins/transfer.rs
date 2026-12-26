//! Transfer effects: applying/baking/recording value-transfer and
//! call-through effects and replaying them at call sites.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::TyKind;

impl Checker {
    /// The transfer effects of `callee`: this pass's, else the imported
    /// package's, which the first read records in this pass's map, so the
    /// transfer fixpoint compares what every read saw against them.
    pub(in crate::checker) fn callee_transfer_effects(
        &self,
        callee: &str,
    ) -> Option<Vec<mojito_checked::checked::TransferEffect>> {
        if let Some(effects) = self.transfer_effects.borrow().get(callee) {
            return Some(effects.clone());
        }
        let effects = self.installed.as_ref()?.0.transfer_effects(callee)?.clone();
        self.transfer_effects
            .borrow_mut()
            .insert(callee.to_string(), effects.clone());
        Some(effects)
    }

    /// The call-through effects of `callee`, as
    /// [`Self::callee_transfer_effects`] reads its transfer effects.
    pub(in crate::checker) fn callee_call_through_effects(
        &self,
        callee: &str,
    ) -> Option<Vec<mojito_checked::checked::CallThroughEffect>> {
        if let Some(effects) = self.call_through_effects.borrow().get(callee) {
            return Some(effects.clone());
        }
        let effects = self
            .installed
            .as_ref()?
            .0
            .call_through_effects(callee)?
            .clone();
        self.call_through_effects
            .borrow_mut()
            .insert(callee.to_string(), effects.clone());
        Some(effects)
    }

    /// Replay a callee's transfer effects against a call's actuals: enforce
    /// the store-outward rule across the boundary, merge the transferred
    /// origins into the destination binding's bookkeeping, derive the
    /// enclosing callable's transitive effect, and record the substituted
    /// transfer for the emitter's loans.
    pub(in crate::checker) fn apply_transfer_effects(
        &self,
        callee: &str,
        receiver: Option<&Expr>,
        args: &[Expr],
        span: &SourceSpan,
        bindings: &TySubst,
    ) -> Result<(), TypeError> {
        let effects = self.callee_transfer_effects(callee);
        // First-seen observation (including "none"): the two-phase pass
        // reruns the check when this callee's final effects differ from what
        // the stalest query here saw.
        self.note_body_effect_read(
            callee,
            super::super::body_carry::ObservedEffects::Transfers(
                effects.clone().unwrap_or_default(),
            ),
        );
        self.effect_observations
            .borrow_mut()
            .entry(callee.to_string())
            .or_insert_with(|| effects.clone().unwrap_or_default());
        let Some(effects) = effects else {
            return Ok(());
        };
        self.replay_transfer_effects(&effects, receiver, args, span, bindings)
    }

    /// A def name in value position carries the callable's committed
    /// transfer effects on the produced function type, so a later call
    /// through the VALUE replays them without name resolution. The
    /// first-seen observation keeps fixpoint staleness exact: when the
    /// name-keyed entry grows after this reference, the program re-checks
    /// and the rebake sees the full set. A shadowing local that happens to
    /// collide with an effectful declaration name over-approximates, the
    /// same union the name-keyed call path already applies.
    pub(in crate::checker) fn bake_value_transfer_effects(&self, name: &str, ty: Ty) -> Ty {
        let bakeable = match ty.kind() {
            TyKind::Func(_) | TyKind::GenericFunc(_) => true,
            TyKind::Overload(members) => members
                .iter()
                .any(|member| matches!(member.kind(), TyKind::Func(_) | TyKind::GenericFunc(_))),
            _ => false,
        };
        if !bakeable {
            return ty;
        }
        let effects = self.callee_transfer_effects(name);
        self.note_body_effect_read(
            name,
            super::super::body_carry::ObservedEffects::Transfers(
                effects.clone().unwrap_or_default(),
            ),
        );
        self.effect_observations
            .borrow_mut()
            .entry(name.to_string())
            .or_insert_with(|| effects.clone().unwrap_or_default());
        let Some(effects) = effects else {
            return ty;
        };
        match ty.kind() {
            // Overloads share the bare-name effect entry; the union applies
            // to whichever member a later call selects.
            TyKind::Overload(members) => TyKind::Overload(
                members
                    .iter()
                    .map(|member| with_transfer_effects(member.clone(), &effects))
                    .collect(),
            )
            .into(),
            _ => with_transfer_effects(ty, &effects),
        }
    }

    /// Record a higher-order residue when a body calls through its own
    /// callable parameter (runtime `def(...)` param or compile-time callable
    /// value param): the callable's effects are unknowable here, so store
    /// the signature abstraction of every actual and let each caller —
    /// which knows the concrete callable — resolve it.
    pub(in crate::checker) fn record_call_through(
        &self,
        callee_name: &str,
        callee_ty: &Ty,
        args: &[Expr],
    ) {
        use mojito_checked::checked::{CallThroughCallee, CallThroughEffect};
        if callable_contract_ty(callee_ty).is_none() {
            return;
        }
        let Some((callee, param_owners, self_owner)) = ({
            let frames = self.transfer_frames.borrow();
            frames.last().and_then(|frame| {
                let identity = if frame
                    .value_callables
                    .iter()
                    .any(|candidate| candidate == callee_name)
                {
                    Some(CallThroughCallee::ValueParam(callee_name.to_string()))
                } else {
                    self.lookup_owner(callee_name)
                        .and_then(|owner| {
                            frame
                                .param_owners
                                .iter()
                                .position(|candidate| *candidate == owner)
                        })
                        .map(CallThroughCallee::RuntimeParam)
                };
                identity.map(|callee| (callee, frame.param_owners.clone(), frame.self_owner))
            })
        }) else {
            return;
        };
        let args = args
            .iter()
            .map(|arg| self.call_through_arg(arg, &param_owners, self_owner))
            .collect();
        let effect = CallThroughEffect { callee, args };
        let mut frames = self.transfer_frames.borrow_mut();
        if let Some(frame) = frames.last_mut()
            && !frame.call_throughs.contains(&effect)
        {
            frame.call_throughs.push(effect);
        }
    }

    /// Abstract one inner-call actual to the enclosing signature: its own
    /// place, the origins it carries, and whether anything roots at
    /// frame-local storage.
    pub(super) fn call_through_arg(
        &self,
        arg: &Expr,
        param_owners: &[mojito_types::origin::OwnerId],
        self_owner: Option<mojito_types::origin::OwnerId>,
    ) -> mojito_checked::checked::CallThroughArg {
        use mojito_types::origin::Origin;
        let mut out = mojito_checked::checked::CallThroughArg::default();
        if let Ok(origin) = self.place_origin(arg)
            && !matches!(origin, Origin::Static)
            && !origin.is_untracked()
        {
            match self.abstract_body_origin(&origin, param_owners, self_owner) {
                Some(sig) => out.place = Some(sig),
                None => out.local = true,
            }
        }
        let mut carried = self.carried_argument_origins(arg);
        if let Some(reference) = self.infer_reference_value(arg)
            && !carried.contains(&reference.origin)
        {
            carried.push(reference.origin);
        }
        for origin in carried {
            if matches!(origin, Origin::Static) || origin.is_untracked() {
                continue;
            }
            match self.abstract_body_origin(&origin, param_owners, self_owner) {
                Some(sig) => {
                    if !out.carried.contains(&sig) {
                        out.carried.push(sig);
                    }
                }
                None => out.local = true,
            }
        }
        out
    }

    /// Resolve a callee's recorded call-through residues against THIS call's
    /// concrete callable actuals: translate the concrete callable's effects
    /// into effects of the callee and replay them, or — when the callable is
    /// itself a callable parameter of the current frame — derive a composed
    /// residue on the current frame.
    pub(in crate::checker) fn apply_call_through_effects(
        &self,
        callee: &str,
        callee_decls: &[mojito_types::types::ParamDecl],
        receiver: Option<&Expr>,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        span: &SourceSpan,
    ) -> Result<(), TypeError> {
        use mojito_checked::checked::CallThroughCallee;
        let throughs = self.callee_call_through_effects(callee);
        self.note_body_effect_read(
            callee,
            super::super::body_carry::ObservedEffects::CallThroughs(
                throughs.clone().unwrap_or_default(),
            ),
        );
        self.call_through_observations
            .borrow_mut()
            .entry(callee.to_string())
            .or_insert_with(|| throughs.clone().unwrap_or_default());
        let Some(throughs) = throughs else {
            return Ok(());
        };
        for through in &throughs {
            let concrete = match &through.callee {
                CallThroughCallee::RuntimeParam(index) => {
                    args.get(*index).and_then(|arg| match &arg.kind {
                        ExprKind::Identifier(name) => Some(name.clone()),
                        _ => None,
                    })
                }
                CallThroughCallee::ValueParam(decl_name) => {
                    callable_value_argument(callee_decls, decl_name, param_args)
                }
            };
            let Some(concrete) = concrete else {
                // An unnamed or defaulted callable actual stays permissive;
                // the observation above keeps convergence exact.
                continue;
            };
            // The supplied callable is itself a callable parameter of the
            // CURRENT frame: derive a composed residue instead of replaying.
            if let Some(identity) = self.frame_callable_identity(&concrete) {
                let composed = mojito_checked::checked::CallThroughEffect {
                    callee: identity,
                    args: through
                        .args
                        .iter()
                        .map(|arg| self.compose_call_through_arg(arg, receiver, args))
                        .collect(),
                };
                let mut frames = self.transfer_frames.borrow_mut();
                if let Some(frame) = frames.last_mut()
                    && !frame.call_throughs.contains(&composed)
                {
                    frame.call_throughs.push(composed);
                }
                continue;
            }
            let effects = self.named_callable_effects(&concrete);
            if effects.is_empty() {
                continue;
            }
            let translated = translate_call_through(&effects, through)?;
            if !translated.is_empty() {
                self.replay_transfer_effects(&translated, receiver, args, span, &TySubst::new())?;
            }
        }
        Ok(())
    }

    /// The current frame's callable-parameter identity of a name, when the
    /// name denotes one (the composition trigger).
    pub(super) fn frame_callable_identity(
        &self,
        name: &str,
    ) -> Option<mojito_checked::checked::CallThroughCallee> {
        use mojito_checked::checked::CallThroughCallee;
        let frames = self.transfer_frames.borrow();
        let frame = frames.last()?;
        if frame
            .value_callables
            .iter()
            .any(|candidate| candidate == name)
        {
            return Some(CallThroughCallee::ValueParam(name.to_string()));
        }
        self.lookup_owner(name)
            .and_then(|owner| {
                frame
                    .param_owners
                    .iter()
                    .position(|candidate| *candidate == owner)
            })
            .map(CallThroughCallee::RuntimeParam)
    }

    /// Committed transfer effects of a named concrete callable: the
    /// name-keyed entry for a `def`, or the `Struct.__call__` entry for a
    /// callable-struct binding (whose `Self_` terms the translation maps to
    /// the callable slot itself). Records the fixpoint observation.
    pub(super) fn named_callable_effects(
        &self,
        name: &str,
    ) -> Vec<mojito_checked::checked::TransferEffect> {
        let key = match self.lookup(name).map(Ty::kind) {
            Some(struct_ty) if let Some((struct_name, _)) = struct_ty.as_non_pointer_struct() => {
                format!("{struct_name}.__call__")
            }
            _ => name.to_string(),
        };
        let effects = self.callee_transfer_effects(&key);
        self.note_body_effect_read(
            &key,
            super::super::body_carry::ObservedEffects::Transfers(
                effects.clone().unwrap_or_default(),
            ),
        );
        self.effect_observations
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| effects.clone().unwrap_or_default());
        effects.unwrap_or_default()
    }

    /// Map a recorded call-through argument (in the CALLEE's signature
    /// terms) through this call's actuals into the CURRENT frame's signature
    /// terms, for a composed residue. Union-conservative: a mapped actual's
    /// own place joins the carried set.
    pub(super) fn compose_call_through_arg(
        &self,
        arg: &mojito_checked::checked::CallThroughArg,
        receiver: Option<&Expr>,
        args: &[Expr],
    ) -> mojito_checked::checked::CallThroughArg {
        use mojito_types::origin::SigOrigin;
        let (param_owners, self_owner) = {
            let frames = self.transfer_frames.borrow();
            match frames.last() {
                Some(frame) => (frame.param_owners.clone(), frame.self_owner),
                None => (Vec::new(), None),
            }
        };
        let actual_for = |sig: &SigOrigin| -> Option<&Expr> {
            match sig {
                SigOrigin::Self_ => receiver,
                SigOrigin::Param(index) => args.get(*index),
                _ => None,
            }
        };
        let mut out = mojito_checked::checked::CallThroughArg {
            place: None,
            carried: Vec::new(),
            local: arg.local,
        };
        if let Some(sig) = &arg.place {
            match actual_for(sig) {
                Some(actual) => {
                    let mapped = self.call_through_arg(actual, &param_owners, self_owner);
                    out.place = mapped.place;
                    out.local |= mapped.local;
                    for sig in mapped.carried {
                        if !out.carried.contains(&sig) {
                            out.carried.push(sig);
                        }
                    }
                }
                None => out.local = true,
            }
        }
        for sig in &arg.carried {
            match actual_for(sig) {
                Some(actual) => {
                    let mapped = self.call_through_arg(actual, &param_owners, self_owner);
                    out.local |= mapped.local;
                    for sig in mapped.place.into_iter().chain(mapped.carried) {
                        if !out.carried.contains(&sig) {
                            out.carried.push(sig);
                        }
                    }
                }
                None => out.local = true,
            }
        }
        out
    }

    /// Replay already-resolved callee effects against the call's actuals.
    /// Effects arriving here came from the name-keyed map (with its
    /// observation recorded by the caller) or from a function-typed value
    /// (observed when the def name was baked into the type). `bindings` are
    /// the types the call solved for the callee's own binders.
    pub(in crate::checker) fn replay_transfer_effects(
        &self,
        effects: &[mojito_checked::checked::TransferEffect],
        receiver: Option<&Expr>,
        args: &[Expr],
        span: &SourceSpan,
        bindings: &TySubst,
    ) -> Result<(), TypeError> {
        use mojito_checked::checked::{CheckedCallTransfer, CheckedTransferDest};
        use mojito_types::origin::SigOrigin;
        let mut call_transfers = Vec::new();
        for effect in effects {
            let actual = |origin: &SigOrigin| match origin {
                SigOrigin::Self_ => receiver,
                SigOrigin::Param(index) => args.get(*index),
                _ => None,
            };
            // A `Bound` destination is a concrete captured owner: it needs
            // no actual expression, and it always outlives the callee frame
            // (it lives in an ancestor of the closure's declaration).
            let (dest_root_owner, dest_path) = match &effect.dest {
                SigOrigin::Bound(mojito_types::origin::Origin::Place(place)) => {
                    (Some(place.root), place.path.clone())
                }
                dest => {
                    let (base, effect_path) = match dest {
                        SigOrigin::Projected(base, path) => (base.as_ref(), path.as_slice()),
                        other => (other, [].as_slice()),
                    };
                    let Some(expr) = actual(base) else {
                        continue;
                    };
                    // Compose the actual's own interior path with the
                    // effect's: `feed(t.a, ...)` storing into its param's
                    // `.items` lands at `t.a.items`.
                    let (root, mut path) = self.stored_into(expr);
                    path.extend(effect_path.iter().cloned());
                    (root, path)
                }
            };
            // A `Bound` source is already a concrete caller-side origin.
            // Only a borrowed parameter's own place, or a mutable reference
            // value, lends exclusively: a forwarded value (`bag.push(Span(xs))`)
            // carries the shared loans its construction took, and the
            // destination keeps them shared.
            let mut exclusive = effect.mutable;
            // The type of a source handed over by value while its loans are
            // still unknown: a parameter type, or a type built over one.
            let mut symbolic_value = None;
            let mut sources = match &effect.src {
                SigOrigin::Bound(origin) => vec![origin.clone()],
                // The stored type is spelled over the callee's binders: the
                // receiver's arguments and the call's own bindings close it,
                // and the places it then names are what the destination
                // borrows.
                SigOrigin::Carried(stored) => {
                    let Some(stored) = self.call_closed(stored, receiver, bindings) else {
                        continue;
                    };
                    let origins = named_place_origins(&stored);
                    if mojito_types::types::is_symbolic(&stored)
                        && self.type_may_carry_loans(&stored)
                    {
                        symbolic_value = Some(stored);
                    }
                    origins
                }
                src => {
                    let Some(src_expr) = actual(src) else {
                        continue;
                    };
                    let reference = self.infer_reference_value(src_expr);
                    if !effect.src_is_place {
                        symbolic_value = reference
                            .as_ref()
                            .map(|reference| reference.referent.clone())
                            .or_else(|| self.infer(src_expr).ok())
                            .filter(|ty| {
                                mojito_types::types::is_symbolic(ty)
                                    && !self.type_carries_loans(ty)
                                    && self.type_may_carry_loans(ty)
                            });
                    }
                    exclusive &= effect.src_is_place
                        || reference.as_ref().is_some_and(|reference| {
                            reference.mutability == mojito_types::origin::Mutability::Mutable
                        });
                    // The caller-side origins the source ACTUAL's value
                    // carries — this covers moved temporaries
                    // (`RefBox(alias)`), whose loans root at the places
                    // their construction borrowed, while a value whose type
                    // holds no loan (`String(span)`) carries none.
                    let mut sources = self.carried_argument_origins(src_expr);
                    // A reference-valued source contributes its referent's
                    // origin; a plain moved value transfers ownership and
                    // adds no loan of its own storage.
                    if let Some(reference) = reference
                        && !sources.contains(&reference.origin)
                    {
                        sources.push(reference.origin);
                    }
                    // A borrowed-parameter source loans the actual's own
                    // storage.
                    if effect.src_is_place
                        && let Ok(origin) = self.place_origin(src_expr)
                        && !sources.contains(&origin)
                    {
                        sources.push(origin);
                    }
                    sources
                }
            };
            sources.retain(|origin| {
                !matches!(origin, mojito_types::origin::Origin::Static) && !origin.is_untracked()
            });
            if sources.is_empty() && symbolic_value.is_none() {
                continue;
            }
            // The store-outward rule, across the call: a destination rooted
            // at an outliving owner must not receive an escaping loan. A
            // `Bound` destination participates through its concrete owner —
            // outliving when the invocation frame's context says so, an
            // ordinary local store when invoked in the owning frame itself.
            let dest_outlives = matches!(
                (self.aggregate_escape_contexts.last(), dest_root_owner),
                (Some((_, allowed)), Some(owner)) if allowed.contains(&owner)
            );
            if dest_outlives
                && sources
                    .iter()
                    .any(|origin| self.aggregate_origin_escapes(origin))
            {
                return Err(TypeError::StoredReferenceEscapesOrigin);
            }
            // Merge into the destination binding's origin bookkeeping so the
            // checker's own return-escape rule sees callee-installed loans.
            if let Some(owner) = dest_root_owner {
                let mut overlay = self.transferred_origins.borrow_mut();
                let merged = overlay.entry(owner).or_default();
                for origin in &sources {
                    if !merged.contains(origin) {
                        merged.push(origin.clone());
                    }
                }
            }
            // Transitive derivation: a destination rooted at the enclosing
            // callable's parameter or `self` re-abstracts, so wrappers carry
            // their callees' effects outward.
            if let Some(owner) = dest_root_owner {
                let (dest_sig, param_owners, self_owner) = {
                    let frames = self.transfer_frames.borrow();
                    match frames.last() {
                        Some(frame) => {
                            let dest_sig = if Some(owner) == frame.self_owner {
                                Some(SigOrigin::Self_)
                            } else {
                                frame
                                    .param_owners
                                    .iter()
                                    .position(|candidate| *candidate == owner)
                                    .map(SigOrigin::Param)
                            };
                            (dest_sig, frame.param_owners.clone(), frame.self_owner)
                        }
                        None => (None, Vec::new(), None),
                    }
                };
                // A destination owned by an ANCESTOR frame — captured
                // enclosing storage — derives a concrete `Bound` effect
                // (verbatim for an already-`Bound` dest); the frame that
                // owns the storage re-abstracts it above.
                let derived_dest = dest_sig
                    .map(|base| {
                        if dest_path.is_empty() {
                            base
                        } else {
                            SigOrigin::Projected(Box::new(base), dest_path.clone())
                        }
                    })
                    .or_else(|| {
                        self.owner_in_enclosing_scope(owner).then(|| {
                            SigOrigin::Bound(mojito_types::origin::Origin::Place(
                                mojito_types::origin::OriginPlace {
                                    root: owner,
                                    path: dest_path.clone(),
                                },
                            ))
                        })
                    });
                if let Some(dest_sig) = derived_dest {
                    // A value handed over while its type is still symbolic
                    // names its loans only at an instance: the frame's own
                    // summary carries the type on. A nested `def` carries
                    // none: its name is one summary key in every copy of the
                    // enclosing body, which is cloned per instance.
                    if let Some(stored) = &symbolic_value
                        && let [frame] = self.transfer_frames.borrow_mut().as_mut_slice()
                    {
                        frame.record(
                            mojito_checked::checked::TransferEffect {
                                dest: dest_sig.clone(),
                                src: SigOrigin::Carried(stored.clone()),
                                src_is_place: false,
                                mutable: false,
                            },
                            None,
                        );
                    }
                    for origin in &sources {
                        // A loan on the frame's own storage landing in its
                        // own interior (`next(self._inner)` storing into
                        // `self._inner._slice`) is an internal reshuffle,
                        // which self-loans no caller.
                        if let Some(src_sig) =
                            self.abstract_body_origin(origin, &param_owners, self_owner)
                            && sig_root(&src_sig) != sig_root(&dest_sig)
                        {
                            let src_is_place = {
                                let frames = self.transfer_frames.borrow();
                                match (&src_sig, frames.last()) {
                                    (SigOrigin::Param(index), Some(frame)) => {
                                        frame.param_borrowed.get(*index).copied().unwrap_or(false)
                                    }
                                    (SigOrigin::Self_, _) => true,
                                    _ => false,
                                }
                            };
                            let derived = mojito_checked::checked::TransferEffect {
                                dest: dest_sig.clone(),
                                src: src_sig,
                                src_is_place,
                                mutable: effect.mutable,
                            };
                            // A symbolic value read out of this frame's own
                            // storage lends that storage only where an
                            // instance's type carries a loan.
                            let latent = symbolic_value.clone().filter(|_| src_is_place);
                            if let Some(frame) = self.transfer_frames.borrow_mut().last_mut() {
                                frame.record(derived, latent);
                            }
                        }
                    }
                }
            }
            let dest_base = match &effect.dest {
                SigOrigin::Projected(base, _) => base.as_ref(),
                dest => dest,
            };
            let dest = match dest_base {
                SigOrigin::Self_ => CheckedTransferDest::Receiver,
                SigOrigin::Param(index) => CheckedTransferDest::Argument(*index),
                SigOrigin::Bound(mojito_types::origin::Origin::Place(place)) => {
                    CheckedTransferDest::Owner(place.root)
                }
                _ => continue,
            };
            if sources.is_empty() {
                continue;
            }
            call_transfers.push(CheckedCallTransfer {
                dest,
                dest_path,
                sources,
                mutable: exclusive,
            });
        }
        if !call_transfers.is_empty() {
            // Extend rather than insert: a call site may replay both the
            // name-keyed entry and the value-carried set; recorded transfers
            // union across the channels (deduplicated).
            let mut record = self.record_at(span.clone());
            let entry = record.call_transfers.get_or_insert_default();
            for transfer in call_transfers {
                if !entry.contains(&transfer) {
                    entry.push(transfer);
                }
            }
        }
        Ok(())
    }

    /// The owner of the storage a store into the place `expr` lands in, and
    /// the path below it: a pointee's are its pointer's origin's. A place at
    /// no single origin is its base name's, at no path.
    pub(in crate::checker) fn stored_into(
        &self,
        expr: &Expr,
    ) -> (
        Option<mojito_types::origin::OwnerId>,
        Vec<mojito_types::origin::OriginSeg>,
    ) {
        match self.place_origin(expr) {
            Ok(mojito_types::origin::Origin::Place(place)) => (Some(place.root), place.path),
            _ => (
                place_root_name(expr).and_then(|root| self.lookup_owner(root)),
                Vec::new(),
            ),
        }
    }

    /// Record an accepted outliving store as a transfer effect on the
    /// enclosing callable's accumulation frame. Constructor bodies record
    /// nothing (their arguments are caller-visible; the local aggregate path
    /// installs those loans), and self-to-self transfers are skipped so
    /// internal reshuffles do not self-loan every call. A `latent` store
    /// (its stored type) records its effect unpublished
    /// ([`TransferFrame::record`]), and publishes one whose source is the
    /// stored type itself, which a call closes with its receiver's
    /// arguments.
    pub(in crate::checker) fn record_transfer_effect(
        &self,
        place: &Expr,
        origins: &[mojito_types::origin::Origin],
        reference: Option<&mojito_types::origin::RefTy>,
        latent: Option<&Ty>,
    ) {
        use mojito_types::origin::SigOrigin;
        if self.self_initializing {
            return;
        }
        // The interior path below the destination root survives on the
        // effect, so call sites can install domain-precise loans.
        let (Some(owner), dest_path) = self.stored_into(place) else {
            return;
        };
        let mut frames = self.transfer_frames.borrow_mut();
        let nested = frames.len() > 1;
        let Some(frame) = frames.last_mut() else {
            return;
        };
        let dest = if Some(owner) == frame.self_owner {
            SigOrigin::Self_
        } else if let Some(index) = frame
            .param_owners
            .iter()
            .position(|candidate| *candidate == owner)
        {
            SigOrigin::Param(index)
        } else if self.owner_in_enclosing_scope(owner) {
            // A store through a CAPTURED enclosing owner (`self`/parameters
            // reached from a nested def) is not expressible relative to this
            // frame's signature. Owner ids are checker-global, so record the
            // concrete owner; invocation sites ground it directly and
            // enclosing frames propagate it verbatim until the frame that
            // owns the storage re-abstracts it.
            SigOrigin::Bound(mojito_types::origin::Origin::Place(
                mojito_types::origin::OriginPlace {
                    root: owner,
                    path: dest_path.clone(),
                },
            ))
        } else {
            // The remaining accepted-outward owners (e.g. the callee's own
            // variadic collector) are callee-owned storage: no caller-side
            // loan is implied.
            return;
        };
        let dest = match dest {
            bound @ SigOrigin::Bound(_) => bound,
            base if dest_path.is_empty() => base,
            base => SigOrigin::Projected(Box::new(base), dest_path),
        };
        let mutable = reference.is_none_or(|reference| {
            reference.mutability == mojito_types::origin::Mutability::Mutable
        });
        if let Some(stored) = latent
            && !nested
        {
            frame.record(
                mojito_checked::checked::TransferEffect {
                    dest: dest.clone(),
                    src: SigOrigin::Carried(stored.clone()),
                    src_is_place: false,
                    mutable: false,
                },
                None,
            );
        }
        let (param_owners, param_borrowed, self_owner) = (
            frame.param_owners.clone(),
            frame.param_borrowed.clone(),
            frame.self_owner,
        );
        for origin in origins {
            let Some(src) = self.abstract_body_origin(origin, &param_owners, self_owner) else {
                continue;
            };
            if src == dest {
                continue;
            }
            // A loan rooted at a borrowed (`mut`/`ref`) parameter's own
            // place is a loan on the CALLER's storage bound to that slot; an
            // owned parameter only forwards loans its moved value carries.
            let src_is_place = match &src {
                SigOrigin::Param(index) => param_borrowed.get(*index).copied().unwrap_or(false),
                SigOrigin::Self_ => true,
                _ => false,
            };
            let effect = mojito_checked::checked::TransferEffect {
                dest: dest.clone(),
                src,
                src_is_place,
                mutable,
            };
            frame.record(effect, latent.cloned());
        }
    }
}

impl Checker {
    /// `stored`, a type over a callee's binders, at this call: its struct
    /// binders bound to the arguments of the struct instance `receiver` is,
    /// and its own binders to `bindings`. `None` where a binder of the callee
    /// stays unbound.
    fn call_closed(&self, stored: &Ty, receiver: Option<&Expr>, bindings: &TySubst) -> Option<Ty> {
        let mut subst = bindings.clone();
        subst.extend(
            receiver
                .and_then(|receiver| self.receiver_bindings(receiver))
                .unwrap_or_default(),
        );
        let unbound = mojito_types::types::mentions(
            stored,
            &|ty| matches!(ty.kind(), TyKind::Param { binder, .. } if !subst.contains_key(&binder.id)),
        );
        (!unbound).then(|| substitute(stored, &subst))
    }

    /// The struct binders of the instance `receiver` is, bound to its
    /// arguments. `None` where the receiver is no declared struct instance.
    fn receiver_bindings(&self, receiver: &Expr) -> Option<TySubst> {
        let receiver = self
            .infer_reference_value(receiver)
            .map(|reference| reference.referent)
            .or_else(|| self.infer(receiver).ok())?;
        let (name, arguments) = receiver.kind().as_non_pointer_struct()?;
        let info = self.structs.get(name)?;
        Some(struct_subst(&info.params, arguments))
    }
}

/// The signature slot a projected origin is rooted at, or the origin itself.
fn sig_root(origin: &mojito_types::origin::SigOrigin) -> &mojito_types::origin::SigOrigin {
    match origin {
        mojito_types::origin::SigOrigin::Projected(base, _) => sig_root(base),
        other => other,
    }
}

/// The places the origins spelled in `ty` name: a reference's or a pointer's
/// origin, and a struct's origin arguments.
fn named_place_origins(ty: &Ty) -> Vec<mojito_types::origin::Origin> {
    use mojito_types::origin::Origin;
    fn places(origin: &Origin, into: &mut Vec<Origin>) {
        match origin {
            Origin::Place(_) if !into.contains(origin) => into.push(origin.clone()),
            Origin::Union(members) => members.iter().for_each(|member| places(member, into)),
            Origin::MutCast(inner, _) => places(inner, into),
            _ => {}
        }
    }
    let found = std::cell::RefCell::new(Vec::new());
    mojito_types::types::mentions(ty, &|ty| {
        let mut found = found.borrow_mut();
        match ty.kind() {
            TyKind::Ref(reference) => places(&reference.origin, &mut found),
            pointer if let Some(reference) = pointer.pointer_lit_ref() => {
                if let Some(origin) = reference.origin.pointer_loan_origin() {
                    places(&origin, &mut found);
                }
            }
            struct_ty if let Some((_, arguments)) = struct_ty.as_non_pointer_struct() => {
                for argument in arguments {
                    if let mojito_types::types::TyArg::Origin(origin, ..) = argument {
                        places(origin, &mut found);
                    }
                }
            }
            _ => {}
        }
        false
    });
    found.into_inner()
}
