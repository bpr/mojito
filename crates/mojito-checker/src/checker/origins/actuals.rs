//! Reference actuals: origin places for argument expressions,
//! materialized borrows, and receiver origin-argument resolution.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::checked::{AddressOp, DecidedOp};

/// Whether a substituted origin still names a signature origin parameter.
pub(in crate::checker) fn mentions_origin_param(origin: &mojito_types::origin::Origin) -> bool {
    mentions_origin_param_but(origin, &[])
}

/// [`mentions_origin_param`] for a binder other than those of `lent`.
pub(in crate::checker) fn mentions_origin_param_but(
    origin: &mojito_types::origin::Origin,
    lent: &[mojito_types::origin::OriginParamId],
) -> bool {
    use mojito_types::origin::Origin;
    match origin {
        Origin::Param(id) | Origin::Of(id) => !lent.contains(id),
        Origin::Union(members) => members
            .iter()
            .any(|member| mentions_origin_param_but(member, lent)),
        Origin::MutCast(inner, _) | Origin::Projected(inner, _) => {
            mentions_origin_param_but(inner, lent)
        }
        _ => false,
    }
}

impl Checker<'_> {
    /// Convert a source place into the stable, projection-sensitive identity
    /// used by checked origins. Index values are intentionally abstracted: the
    /// loan checker must conservatively treat arbitrary indices as overlapping.
    pub(in crate::checker) fn origin_place(
        &self,
        expr: &Expr,
    ) -> Result<mojito_types::origin::OriginPlace, TypeError> {
        use mojito_types::origin::{OriginPlace, OriginSeg};
        if let Some(construction) = self.spelled_construction(expr) {
            return self.origin_place(&construction);
        }
        if let Some(interior) = self.fact(&expr.source_span(), |facts| {
            facts.interior_reference.as_ref()
        }) {
            return Ok(interior);
        }
        match &expr.kind {
            ExprKind::Identifier(name) => {
                if let Some(reference) = self.lookup_ref_binding(name)
                    && let mojito_types::origin::Origin::Place(place) = &reference.origin
                {
                    return Ok(place.clone());
                }
                let root = self
                    .lookup_owner(name)
                    .ok_or_else(|| TypeError::UndefinedVariable(name.clone()))?;
                Ok(OriginPlace {
                    root,
                    path: Vec::new(),
                })
            }
            ExprKind::Member { object, field } => {
                let mut place = self.origin_place(object)?;
                place.path.push(OriginSeg::Field(field.clone()));
                Ok(place)
            }
            // A value getter's result is no place: a binding over it
            // materializes the value, as over any other owned call result.
            // A store's setter selection names the element place it writes.
            ExprKind::Index { .. }
                if self.has_fact(&expr.source_span(), |facts| {
                    facts.subscript_write_back.is_none()
                        && facts.selected_call.as_deref().is_some_and(|getter| {
                            getter.reference_result.is_none()
                                && mojito_symbol::symbol::split_method_symbol(&getter.target)
                                    .is_some_and(|(_, member)| member.starts_with("__getitem__"))
                        })
                }) =>
            {
                Err(TypeError::Unsupported(
                    "reference binding to a non-place expression".to_string(),
                ))
            }
            _ if let Some((name, _)) = expr.bracket_application()
                && self.is_variant_projection(expr) =>
            {
                let root = self
                    .lookup_owner(name)
                    .ok_or_else(|| TypeError::UndefinedVariable(name.to_string()))?;
                // `record_interior_reference` adds the payload's named
                // `Interior("value")` segment after this base is resolved.
                Ok(OriginPlace {
                    root,
                    path: Vec::new(),
                })
            }
            // A subscript is the place its accessor's result origin names; one
            // that names no single place, a dynamic index of its object.
            ExprKind::Index { .. } | ExprKind::MultiIndex { .. }
                if let Some(mojito_types::origin::Origin::Place(place)) = self
                    .subscript_reference(expr)
                    .map(|reference| reference.origin) =>
            {
                Ok(place)
            }
            ExprKind::Index { object, .. } => {
                let mut place = self.origin_place(object)?;
                place.path.push(OriginSeg::AnyIndex);
                Ok(place)
            }
            // A reference-returning call is a place: the one its result
            // origin names, so `inner(w).t` projects `w.t`.
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Invoke { .. }
                if let Some(mojito_types::origin::Origin::Place(place)) = self
                    .emitter
                    .borrow()
                    .get(&expr.source_span())
                    .and_then(|facts| facts.reference_result.as_ref())
                    .map(|reference| &reference.origin) =>
            {
                Ok(place.clone())
            }
            // A temporary already materialized (as the holder of a
            // dereferenced pointer field, `make(xs).src[]`, or the root of a
            // borrowed field chain, `V(1).xs`) is its hidden
            // owned slot, exactly like a materialized reference actual.
            _ if is_fresh_temporary(expr)
                && let Some(owner) = self.materialized_temporary_owner(expr) =>
            {
                Ok(OriginPlace {
                    root: owner,
                    path: Vec::new(),
                })
            }
            _ => Err(TypeError::Unsupported(
                "reference binding to a non-place expression".to_string(),
            )),
        }
    }

    /// The origin the place `expr` is at: [`Self::origin_place`]'s place,
    /// or, for a subscript or call returning a reference at an origin that is
    /// no single place, and for a field below one, that origin. A union
    /// names each of its places, and an untracked or static origin none the
    /// caller tracks.
    pub(in crate::checker) fn place_origin(
        &self,
        expr: &Expr,
    ) -> Result<mojito_types::origin::Origin, TypeError> {
        use mojito_types::origin::Origin;
        let (base, fields) = field_chain(expr);
        if let Some(reference) = self.returned_reference(base)
            && reference.origin.names_no_binder()
            && !matches!(reference.origin, Origin::Place(_))
        {
            return Ok(super::project_origin(reference.origin, &fields));
        }
        self.origin_place(expr).map(Origin::Place)
    }

    /// The mutability of a reference to the place `expr`: that of the
    /// reference a subscript or call on its path returns, whatever the
    /// storage the reference points into allows, or the owner's
    /// ([`Self::owner_reference_mutability`]).
    pub(in crate::checker) fn place_mutability(
        &self,
        expr: &Expr,
        origin: &mojito_types::origin::Origin,
    ) -> mojito_types::origin::Mutability {
        use mojito_types::origin::{Mutability, Origin};
        if let Some(reference) = self.returned_reference(field_chain(expr).0) {
            return reference.mutability;
        }
        match origin {
            Origin::Place(place) => self.owner_reference_mutability(place.root),
            _ => Mutability::Immutable,
        }
    }

    /// The reference the subscript or call `expr` returns, read in the
    /// enclosing body ([`Self::subscript_reference`]). `None` for one
    /// returning a value, and for any other expression.
    fn returned_reference(&self, expr: &Expr) -> Option<mojito_types::origin::RefTy> {
        match &expr.kind {
            ExprKind::Index { .. } | ExprKind::MultiIndex { .. } => self.subscript_reference(expr),
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Invoke { .. } => {
                self.fact(&expr.source_span(), |facts| facts.reference_result.as_ref())
            }
            _ => None,
        }
    }

    /// The reference the subscript `expr` is: its accessor's result, or a
    /// pointer's `ref[Self.origin]` where the subscript's own check records
    /// none (a store's target). `origin_of(self)` and a parameter's clause
    /// binder are read at the receiver's and the parameter's place.
    fn subscript_reference(&self, expr: &Expr) -> Option<mojito_types::origin::RefTy> {
        let (ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. }) = &expr.kind
        else {
            return None;
        };
        let mut reference = self
            .fact(&expr.source_span(), |facts| facts.reference_result.as_ref())
            .or_else(|| {
                let held = self
                    .fact(&object.source_span(), |facts| facts.ty.as_ref())
                    .or_else(|| self.infer(object).ok())?
                    .pointer_lit_ref(self.ctx)?;
                self.seam.reference_record(&held).ok()
            })?;
        reference.origin = self.origin_in_body(reference.origin);
        Some(reference)
    }

    /// `origin` as the enclosing body's places name it, below its mutability
    /// casts: `origin_of(self)` at the receiver's place, and the clause
    /// binder of a `ref[o]` parameter at the parameter's.
    fn origin_in_body(&self, origin: mojito_types::origin::Origin) -> mojito_types::origin::Origin {
        use mojito_types::origin::{Origin, OriginPlace};
        let origin = match self.lookup_owner("self") {
            Some(root) => super::subst::rebase_self_origin(
                &origin,
                &Origin::Place(OriginPlace {
                    root,
                    path: Vec::new(),
                }),
            ),
            None => origin,
        };
        self.clause_binders_in_body(origin).uncast().clone()
    }

    /// Resolve the reference capability actually supplied by an expression.
    /// A reference-valued identifier/field can carry a union of concrete
    /// referents; collapsing it to the handle slot would lose both escape and
    /// interior-generation facts when the handle is forwarded through another
    /// call. Plain places synthesize the corresponding place reference.
    pub(in crate::checker) fn reference_actual(
        &self,
        expr: &Expr,
    ) -> Result<mojito_types::origin::RefTy, TypeError> {
        use mojito_types::origin::{Mutability, Origin, RefTy};

        // A walrus yields its destination borrowed.
        if let Some(target) = self.walrus_place(expr) {
            let mut reference = self.reference_actual(target)?;
            reference.mutability = Mutability::Immutable;
            return Ok(reference);
        }
        if let Some(spelled) = self.spelled_construction(expr) {
            return self.reference_actual(&spelled);
        }
        if let Some(mut reference) = self.infer_reference_value(expr) {
            // A reference-returning call's result is at the origin its
            // signature names, and a conditional's at its arms', whatever its
            // arguments carry.
            if matches!(
                expr.kind,
                ExprKind::Call { .. }
                    | ExprKind::MethodCall { .. }
                    | ExprKind::Invoke { .. }
                    | ExprKind::IfExpr { .. }
            ) && self.has_fact(&expr.source_span(), |facts| {
                facts.reference_result.is_some()
            }) {
                return Ok(reference);
            }
            let retained = self.aggregate_origins(expr);
            if !retained.is_empty() {
                reference.origin = Origin::union(retained);
            }
            return Ok(reference);
        }

        if let Some(reference) = self.compile_time_memory_reference(expr) {
            return reference;
        }
        let origin = self.place_origin(expr)?;
        Ok(RefTy {
            referent: self.held_type(self.infer(expr)?)?,
            mutability: self.place_mutability(expr, &origin),
            origin,
            address_space: self.place_address_space(expr),
        })
    }

    /// The address space the place `expr` lives in: its storage's, read
    /// through the fields down to a reference (a `ref` binding, parameter,
    /// or result), `AddressSpace.generic` for a local's.
    pub(in crate::checker) fn place_address_space(
        &self,
        expr: &Expr,
    ) -> mojito_types::types::AddressSpaceSlot {
        let mut base = expr;
        loop {
            if let Some(reference) = self.infer_reference_value(base) {
                return reference.address_space;
            }
            match &base.kind {
                ExprKind::Member { object, .. } => base = object,
                _ => return mojito_types::types::AddressSpaceSlot::GENERIC,
            }
        }
    }

    /// [`Self::reference_actual`], extended with upstream's temporary-lifetime
    /// rule as a `ref` binding (`ref r = make()`) reads it: a non-place
    /// expression materializes as an anonymous mutable owned binding —
    /// lowering stores it in a hidden frame slot registered under the minted
    /// identity, so the borrow roots at a real frame-local place and the
    /// temporary lives as long as its borrower — and the binding owns that
    /// temporary mutably, as the pin's `origin_of(r).mut` is `True`.
    pub(in crate::checker) fn materialized_reference_actual(
        &self,
        expr: &Expr,
    ) -> Result<mojito_types::origin::RefTy, TypeError> {
        self.reference_actual_lending(expr, true, mojito_types::origin::Mutability::Mutable)
    }

    /// The reference an argument bound to a `ref` parameter (a `ref [o]`
    /// constructor or call parameter, a `ref self` receiver) supplies: a
    /// place's own reference, and an rvalue's hidden materialized slot lent
    /// immutably, before and after the slot is materialized alike. The pin
    /// never lends an rvalue mutably to an argument: `Span(List(…))` is
    /// `mut=False`, and a clause demanding a mutable reference rejects it
    /// ("cannot bind an `RValue` to a reference").
    pub(in crate::checker) fn argument_reference_actual(
        &self,
        expr: &Expr,
    ) -> Result<mojito_types::origin::RefTy, TypeError> {
        self.reference_actual_lending(expr, true, mojito_types::origin::Mutability::Immutable)
    }

    /// The reference a method's `ref[...] self` clause checks its receiver
    /// as: [`Self::argument_reference_actual`], except that an owned
    /// temporary receiver raises its hidden slot's lend to mutable only under
    /// a clause that demands a mutable receiver, so a read receiver keeps
    /// lending its slot immutably. The rvalue itself is lent immutably
    /// either way.
    pub(in crate::checker) fn receiver_reference_actual(
        &self,
        object: &Expr,
        signature: &mojito_types::origin::RefSig,
    ) -> Result<mojito_types::origin::RefTy, TypeError> {
        let mutable = matches!(
            signature.mutability,
            mojito_types::origin::SigMutability::Mutable
        );
        self.reference_actual_lending(object, mutable, mojito_types::origin::Mutability::Immutable)
    }

    /// The reference the call's one solve reads for an argument bound to a
    /// `ref` clause naming a declared origin binder: a place's own
    /// reference, and an rvalue's hidden materialized slot, lent immutably
    /// ([`Self::receiver_reference_actual`]), as the pin binds `o.mut` to
    /// `False` for `S().peek()` and `by(S())` and rejects a clause that
    /// demands a mutable one. A read of a compile-time binding lends the
    /// slot its parameter constant materializes into, the one the
    /// argument's own check reads ([`Self::parameter_constant_reference`]).
    pub(in crate::checker) fn solving_reference_actual(
        &self,
        expr: &Expr,
        signature: &mojito_types::origin::RefSig,
    ) -> Option<mojito_types::origin::RefTy> {
        use mojito_types::origin::{Origin, RefTy};
        // A `ref[o]` binding of the enclosing signature lends `o` itself
        // (`self.ptr()` in a `ref[origin] self` body).
        if let Some((id, mutability)) = self.clause_bound_place(expr) {
            return self.reference_actual(expr).ok().map(|reference| RefTy {
                origin: Origin::Param(id),
                mutability,
                ..reference
            });
        }
        // A lent receiver lends its own origin (`ptr(self)` in an `imm
        // self` body binds `o` to `origin_of(self)`).
        if let Some(mutability) = self.lent_receiver(expr) {
            return self.reference_actual(expr).ok().map(|reference| RefTy {
                origin: Origin::SelfParam,
                mutability,
                ..reference
            });
        }
        self.receiver_reference_actual(expr, signature).ok()
    }

    /// The place a borrow of a non-place expression lends, as upstream's
    /// `!lit.ref` into an rvalue's storage: a field chain over a fresh owned
    /// temporary (`V(1).xs`, `(a + b).xs`) materializes the chain's root and
    /// lends the field's projection inside it, so the temporary lives as
    /// long as the borrower; any other expression materializes itself.
    pub(in crate::checker) fn materialize_borrow_place(
        &self,
        expr: &Expr,
        mutable: bool,
    ) -> Result<mojito_types::origin::OriginPlace, TypeError> {
        use mojito_types::origin::OriginPlace;
        match self.temporary_field_chain(expr) {
            Some((root, path)) => Ok(OriginPlace {
                root: self.materialize_borrow_owner(root, mutable)?,
                path,
            }),
            None => Ok(OriginPlace {
                root: self.materialize_borrow_owner(expr, mutable)?,
                path: Vec::new(),
            }),
        }
    }

    /// The fresh owned temporary a field chain (`V(1).xs`, `(a + b).v.xs`)
    /// reads, and the fields it projects inside it: `None` when `expr` is no
    /// field chain, or roots at anything but an owned temporary (a
    /// reference result is not one).
    pub(in crate::checker) fn temporary_field_chain<'e>(
        &self,
        expr: &'e Expr,
    ) -> Option<(&'e Expr, Vec<mojito_types::origin::OriginSeg>)> {
        let (root, path) = field_chain(expr);
        // A reference-returning call is a place of its own, not storage.
        let owns_storage =
            self.place_origin(root).is_err() || self.materialized_temporary_owner(root).is_some();
        if path.is_empty() || !is_fresh_temporary(root) || !owns_storage {
            return None;
        }
        Some((root, path))
    }

    /// A run-time read of a compile-time binding (a value parameter, a
    /// `comptime for` variable), of a field chain off one (`q.s`), or of a
    /// type's compile-time member (`T.S`), whose
    /// value is no constant — a struct, a tuple, a `String` — is a temporary
    /// the parameter constant materializes into, as upstream's
    /// `kgen.param.constant` is: the read borrows a hidden slot the
    /// ownership analysis destroys, never storage of the binding's own. A
    /// local requested binding read in a compile-time position (`len(xs)`
    /// in a query's thunk) borrows such a slot too, since the thunk has no
    /// storage of the binding to borrow.
    pub(in crate::checker) fn materialize_parameter_read(&self, expr: &Expr, ty: AstType) {
        let runtime = self.comptime_positions.get() == 0;
        let read = if runtime {
            self.is_parameter_read(expr) || self.is_parameter_value_read(expr)
        } else {
            self.is_requested_binding_read(expr)
        };
        if read
            && ty.non_pointer_struct(self.ctx).is_some()
            && self.is_materialized_parameter_read(expr)
            && !self
                .consumed_parameter_reads
                .borrow()
                .contains(&expr.source_span())
            && !self.is_trivial_register_passable(ty)
            && !self.has_fact(&expr.source_span(), |facts| facts.copy_place_value_use)
        {
            let _ = self.materialize_borrow_owner(expr, false);
        }
    }

    /// A consumed read of a compile-time binding is the materialized value
    /// itself, handed to its consumer, and so has no temporary of its own
    /// ([`Self::materialize_parameter_read`]), however often its span is
    /// re-inferred.
    pub(in crate::checker) fn consume_parameter_read(&self, expr: &Expr) {
        if !self.is_parameter_read(expr) && !self.is_parameter_value_read(expr) {
            return;
        }
        self.consumed_parameter_reads
            .borrow_mut()
            .insert(expr.source_span());
        let mut records = self.emitter.borrow_mut();
        let Some(facts) = records.get_mut(&expr.source_span()) else {
            return;
        };
        let parameter_value = facts.param_constant().is_some()
            || (facts.construction.is_none() && facts.spelled_construction.is_none());
        if parameter_value {
            facts.materialized_temporary = None;
        }
    }

    /// Record `value` as the parameter constant read at `span`, converted
    /// to `literal_target` where it is used. A read recorded anew is the
    /// constant itself: a slot a borrow held an earlier record's read in
    /// goes with that record, and the borrow materializes the read again
    /// ([`Self::materialize_borrow_owner`]).
    pub(in crate::checker) fn record_param_read(
        &self,
        span: SourceSpan,
        value: mojito_types::param_expr::ParamExpr,
        literal_target: Option<AstType>,
    ) {
        let mut record = self.record_at(span);
        record.materialized_temporary = None;
        // The parameter read is the occurrence's one operation record.
        record.construction = None;
        record.spelled_construction = None;
        record.operation = Some(Box::new(DecidedOp::ParamConstant {
            value,
            literal_target,
        }));
    }

    /// Whether the check compiled `expr` to its parameter value: a
    /// compile-time member of a type (`T.S`, `A.S`, `Self.S`) or a module
    /// `comptime` name, read as a run-time value.
    pub(in crate::checker) fn is_parameter_value_read(&self, expr: &Expr) -> bool {
        self.emitter
            .borrow()
            .get(&expr.source_span())
            .is_some_and(|facts| facts.param_constant().is_some())
    }

    /// Whether `expr`, a parameter read ([`Self::is_parameter_read`]), is
    /// one whose value the elaborator materializes: the binding itself, or
    /// a field chain the checker compiled to its parameter expression. A
    /// field chain it could not compile still reads the whole binding.
    pub(in crate::checker) fn is_materialized_parameter_read(&self, expr: &Expr) -> bool {
        matches!(expr.kind, ExprKind::Identifier(_)) || self.is_parameter_value_read(expr)
    }

    /// A view-returning call's result type with the origin slots its contract
    /// resolved at this call (`call_result_origins`) written into the origin
    /// tail of the struct each slot's path names: `h.view()` over
    /// `-> View[origin_of(self)]` is a `View[origin_of(h)]` at the call site,
    /// and `fill(keep)` over `-> List[RefBox[origin_of(source)]]` a
    /// `List[RefBox[origin_of(keep)]]`. A slot the contract did not resolve
    /// keeps its declared entry.
    pub(in crate::checker) fn bind_call_result_origins(&self, span: &SourceSpan, ty: Ty) -> Ty {
        let recorded = self.call_result_origins.borrow();
        let Some(slots) = recorded.get(span) else {
            return ty;
        };
        slots.iter().fold(ty, |ty, (slot, origin, mutability)| {
            self.bind_result_origin_at(ty, &slot.path, slot.slot, origin, mutability.clone())
        })
    }

    /// The origin each argument slot of a call supplies to a view-return
    /// contract ([`ViewReturnOrigin`]): a place argument's origin, a `ref[o]`
    /// binding's `o` ([`Self::clause_bound_place`]), or the origins a view
    /// value that is no place carries (`id_view(s.rstrip())`'s argument
    /// binds the owned interior below `s`, not a temporary), so the result
    /// keeps borrowing what the argument borrowed.
    pub(in crate::checker) fn call_slot_origins(
        &self,
        slots: &[ArgSlot],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Vec<Option<mojito_types::origin::Origin>> {
        slots
            .iter()
            .map(|slot| {
                let expression = match slot {
                    ArgSlot::Positional(position) => &args[*position],
                    ArgSlot::Keyword(position) => &kwargs[*position].value,
                    ArgSlot::Default => return None,
                };
                if !crate::checker::places::is_place_expr(expression) {
                    let carried = self.carried_argument_origins(expression);
                    match carried.len() {
                        0 => {}
                        1 => return carried.into_iter().next(),
                        _ => return Some(mojito_types::origin::Origin::Union(carried)),
                    }
                }
                if let Some((id, _)) = self.clause_bound_place(expression) {
                    return Some(mojito_types::origin::Origin::Param(id));
                }
                self.reference_actual(expression)
                    .ok()
                    .map(|reference| reference.origin)
            })
            .collect()
    }

    /// Resolve a view-returning call's [`ViewReturnOrigin`] contract against
    /// the call's actual places and record the result's origin slots
    /// (`call_result_origins`): `make(xs)` over `-> P[origin_of(xs)]` binds
    /// `P`'s slot to `xs`, `h.view()` over `-> P[origin_of(self.xs)]` to
    /// `h`. A slot the callee holds immutably is also recorded as an
    /// immutable binder of the result, so a write through the result's
    /// pointer field is judged by the callee's capability, as upstream
    /// judges it. Nothing is recorded for a slot that resolves to no
    /// concrete place.
    pub(in crate::checker) fn record_call_result_origins(
        &self,
        span: &SourceSpan,
        contract: &[ViewReturnOrigin],
        slots: &[ArgSlot],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
        receiver: Option<&Expr>,
    ) {
        use mojito_types::origin::{Mutability, Origin, SigMutability};
        if contract.is_empty() {
            return;
        }
        let actual = self.call_slot_origins(slots, args, kwargs);
        // A receiver place, or a temporary receiver the view-result rule has
        // already materialized; a temporary is never materialized here, so
        // the slot's capability stays what its borrower needs.
        let self_origin = receiver.and_then(|receiver| self.receiver_self_origin(receiver));
        // The caller's `ref[o]` binders an argument lends, as `o` itself.
        let lent: Vec<_> = actual
            .iter()
            .flatten()
            .chain(&self_origin)
            .filter_map(|origin| match origin.uncast().projection_base() {
                Origin::Param(id) => Some(*id),
                _ => None,
            })
            .collect();
        let mut resolved = Vec::new();
        for (slot, sig) in contract.iter().filter_map(|origin| match &origin.slot {
            ViewReturnSlot::Struct(slot) => Some((slot, &origin.sig)),
            ViewReturnSlot::Member(_) => None,
        }) {
            let origin = super::subst::substitute_sig_origin_with_self(
                &sig.origin,
                &actual,
                self_origin.clone(),
            );
            let origin = match receiver {
                Some(receiver) => self.resolve_receiver_origin_arguments(origin, receiver),
                None => origin,
            };
            if matches!(&origin, Origin::Union(members) if members.is_empty()) {
                continue;
            }
            // An origin parameter bound only through a struct argument's
            // origin tail (`id_view[o](v: StringSpan[o]) -> StringSpan[o]`)
            // has no slot actual to substitute: the result carries what its
            // arguments carry, so the contract records nothing for it.
            if mentions_origin_param_but(&origin, &lent) {
                continue;
            }
            let mutability = match sig.mutability {
                SigMutability::Mutable => Some(Mutability::Mutable),
                SigMutability::Immutable => Some(Mutability::Immutable),
                SigMutability::BoolParam(_) | SigMutability::Infer => None,
            };
            // A slot the callee binds over a read parameter or receiver is
            // an `Origin[mut=False]` value, whatever the caller's place
            // allows.
            let origin = if mutability == Some(Mutability::Immutable) {
                Origin::immutable(origin)
            } else {
                origin
            };
            resolved.push((slot.clone(), origin, mutability));
        }
        if resolved.is_empty() {
            return;
        }
        self.call_result_origins
            .borrow_mut()
            .insert(span.clone(), resolved);
    }

    /// The hidden owner a call result has been materialized as, if any.
    pub(in crate::checker) fn materialized_temporary_owner(
        &self,
        expr: &Expr,
    ) -> Option<mojito_types::origin::OwnerId> {
        self.emitter
            .borrow()
            .get(&expr.source_span())
            .and_then(mojito_checked::checked::NodeFacts::materialized_owner)
    }

    /// The anonymous owner a temporary expression materializes as when a
    /// borrow needs a place: minted once per source span and recorded as
    /// the slot the occurrence's value is held in
    /// ([`mojito_checked::checked::ImplicitOp::MaterializeTemporary`]).
    /// Idempotent across re-inference.
    ///
    /// The slot is lent with the capability the borrow needs, raised by a
    /// second borrow rather than minting a rival owner. A view construction
    /// lends it mutably when any `ref` argument does, a parameter constant
    /// immutably, and a literal, a display, a view result, a pointer, or a
    /// call with environment accesses mutably. An occurrence that is any
    /// other operation (a variant op) is not materialized: the borrow is
    /// rejected, and a caller probing for a place falls back from the
    /// rejection.
    pub(in crate::checker) fn materialize_borrow_owner(
        &self,
        expr: &Expr,
        mutable: bool,
    ) -> Result<mojito_types::origin::OwnerId, TypeError> {
        use mojito_checked::checked::{CheckedConstruction, ImplicitOp, MaterializedTemporary};
        // Sugar the checker spells as a construction (a value pack read as
        // its `ParameterList`, a display) materializes that construction,
        // in the slot a reading before the spelling minted for the sugar.
        if let Some(construction) = self.spelled_construction(expr) {
            let mut owners = self.temporary_owners.borrow_mut();
            if let Some(&owner) = owners.get(&expr.source_span()) {
                owners.entry(construction.source_span()).or_insert(owner);
            }
            drop(owners);
            return self.materialize_borrow_owner(&construction, mutable);
        }
        let mut record = self.record_at(expr.source_span());
        let lent = match record.implicit_operation.as_deref() {
            _ if matches!(
                record.operation.as_deref(),
                Some(DecidedOp::Address(AddressOp::MvalueAsLitRef { .. }))
            ) =>
            {
                Some(true)
            }
            _ if let Some(arguments) = &record.borrowed_arguments => {
                Some(arguments.iter().any(|(_, mutable)| *mutable))
            }
            _ if record.view_result.is_some() => Some(true),
            _ if record.param_constant().is_some() => Some(false),
            _ if let Some(construction) = record.construction.as_deref() => match construction {
                CheckedConstruction::Collection(_) => Some(true),
                CheckedConstruction::Initializer(_) => return Err(non_place_reference()),
            },
            _ if record.spelled_construction.is_some() => {
                return Err(non_place_reference());
            }
            Some(ImplicitOp::Materialize { .. }) => Some(true),
            _ if record.call_capture_accesses.is_some() => Some(true),
            _ => None,
        };
        if let Some(temporary) = &mut record.materialized_temporary {
            temporary.mutable = lent.unwrap_or(temporary.mutable || mutable);
            return Ok(temporary.owner);
        }
        let owner = self.temporary_owner(expr)?;
        record.materialized_temporary = Some(MaterializedTemporary {
            owner,
            mutable: lent.unwrap_or(mutable),
        });
        Ok(owner)
    }

    /// The hidden slot the temporary `expr` materializes as: minted once
    /// per source span and kept across a probe that rolls the span's
    /// record back, so an overload the call selects after its candidates'
    /// solves lends the slot those solves bound an origin binder to.
    pub(in crate::checker) fn temporary_owner(
        &self,
        expr: &Expr,
    ) -> Result<mojito_types::origin::OwnerId, TypeError> {
        let span = expr.source_span();
        if let Some(owner) = self.temporary_owners.borrow().get(&span) {
            return Ok(*owner);
        }
        let owner = self.fresh_owner()?;
        self.temporary_owners.borrow_mut().insert(span, owner);
        Ok(owner)
    }

    /// Record the call at `span` as `__get_mvalue_as_litref(place)`, the
    /// `!lit.ref` of its place, `mutable` when the place's owner is
    /// ([`mojito_checked::checked::AddressOp::MvalueAsLitRef`]). A slot an
    /// earlier inference of the span held the reference in for a
    /// dereference of it is lent as a pointer's is
    /// ([`Self::materialize_borrow_owner`]).
    pub(in crate::checker) fn record_place_address(&self, span: SourceSpan, mutable: bool) {
        if let Some(temporary) = &mut self.record_at(span.clone()).materialized_temporary {
            temporary.mutable = true;
        }
        self.record_address_op(
            span,
            mojito_checked::checked::AddressOp::MvalueAsLitRef { mutable },
        );
    }

    /// The abstract origin a returned reference stays within when it is carried by,
    /// or projected out of, a reference *value* — a `ref[origin] T` field or
    /// binding whose declared origin is a struct/callable origin parameter rather
    /// than a concrete place. Such a handle already names its borrowed region, so
    /// returning the handle itself, or a field/element reached through it, stays
    /// within that region's parameter; `reference_actual` would otherwise
    /// re-synthesize the storage as a concrete place rooted at the receiver, losing
    /// the parameter binding a `ref[origin]` return contract is checked against.
    ///
    /// Recognized: a directly-read reference value (`self.value`), a field/element
    /// projected through one (`self.src[i]`, `self.pair.first`), and dereferencing
    /// a pointer whose origin is a parameter (`self.p[0]`, with
    /// `p: Pointer[T, o]`), whose selected getter's reference result names it.
    pub(in crate::checker) fn returned_reference_parameter_origin(
        &self,
        expr: &Expr,
    ) -> Option<mojito_types::origin::Origin> {
        use mojito_types::origin::{Origin, OriginSeg};
        fn is_abstract(origin: &Origin) -> bool {
            match origin {
                Origin::Place(_) => false,
                Origin::Union(members) => !members.is_empty() && members.iter().all(is_abstract),
                Origin::MutCast(inner, _) => is_abstract(inner),
                Origin::Param(_)
                | Origin::Of(_)
                | Origin::SelfParam
                | Origin::Implicit { .. }
                | Origin::Static
                | Origin::Untracked { .. }
                | Origin::UnsafeAny { .. }
                | Origin::Projected(..)
                | Origin::Unbound => true,
            }
        }
        // Whether `origin` names storage of an origin binder: the binder, a
        // projection below it, or a mutability cast of either. The
        // receiver's own origin is read at its place instead.
        fn binder_rooted(origin: &Origin) -> bool {
            match origin {
                Origin::Param(_) | Origin::Of(_) => true,
                Origin::Projected(base, _) | Origin::MutCast(base, _) => binder_rooted(base),
                _ => false,
            }
        }
        if let Some(spelled) = self.spelled_construction(expr) {
            return self.returned_reference_parameter_origin(&spelled);
        }
        // The place a `!lit.ref` refers to stays within the `!lit.ref`'s
        // own origin.
        if matches!(
            self.address_op(&expr.source_span()),
            Some(mojito_checked::checked::AddressOp::LitRefAsMvalue)
        ) {
            return self
                .infer_reference_value(expr)
                .map(|reference| reference.origin)
                .filter(is_abstract);
        }
        match &expr.kind {
            ExprKind::Transfer(inner) | ExprKind::Named { value: inner, .. } => {
                self.returned_reference_parameter_origin(inner)
            }
            // A reference-valued place carries its declared origin directly; a
            // field/element projected out of one stays within that origin's region.
            // The clause binder of a `ref[o]` parameter is the parameter's place,
            // and a field below it that place's field.
            ExprKind::Member { object, field } => self
                .infer_reference_value(expr)
                .map(|reference| reference.origin)
                .filter(is_abstract)
                .or_else(|| {
                    let object = self.returned_reference_parameter_origin(object)?;
                    let place = self.clause_binders_in_body(object.clone());
                    Some(if matches!(place.uncast(), Origin::Place(_)) {
                        super::project_origin(place, &[OriginSeg::Field(field.clone())])
                    } else {
                        object
                    })
                }),
            // A subscript's selected getter names the origin its reference
            // result has, as upstream reads it off the getter's result type:
            // dereferencing a pointer whose origin is a binder (`self.p[0]`,
            // `p: Pointer[T, o]`) reaches storage inside that binder, and an
            // element read through one (`self.src[][0]` over a
            // `Pointer[List[T], o]`) is the list's element interior below
            // it. A getter result the call concretized to the receiver's
            // place is re-instantiated against the receiver's abstract
            // origin. A subscript selecting no getter stays within its
            // object's region.
            ExprKind::Index { object, .. } => {
                let getter = self.fact(&expr.source_span(), |facts| facts.selected_call.as_deref());
                getter
                    .as_ref()
                    .and_then(|getter| getter.reference_result.as_ref())
                    .map(|reference| reference.origin.clone())
                    .filter(binder_rooted)
                    .or_else(|| {
                        self.self_rooted_result_origin(object, &getter?.target)
                            .filter(is_abstract)
                    })
                    .or_else(|| self.returned_reference_parameter_origin(object))
            }
            ExprKind::Identifier(_) => self
                .infer_reference_value(expr)
                .map(|reference| reference.origin)
                .filter(is_abstract),
            // A delegated ref-returning call: the returned handle stays within
            // the callee's declared return region. The call-site record may
            // already carry the abstract origin; otherwise re-instantiate the
            // callee's contract against the receiver's checked struct type
            // arguments (the loan-oriented record concretizes to the receiver
            // place, which is the wrong identity for the return contract).
            ExprKind::MethodCall { object, method, .. } => {
                let recorded = self
                    .emitter
                    .borrow()
                    .get(&expr.source_span())
                    .and_then(|facts| facts.reference_result.as_ref())
                    .map(|reference| reference.origin.clone());
                if let Some(origin) = recorded.filter(is_abstract) {
                    return Some(origin);
                }
                let inferred = self.held_type(self.infer(object).ok()?).ok()?;
                let (name, arguments) = inferred.kind().as_non_pointer_struct()?;
                let info = self.structs.get(name)?;
                let signature = info
                    .methods
                    .get(method)?
                    .iter()
                    .find(|signature| signature.ref_return.is_some())?;
                let declared = &signature.call_ref_return()?;
                // The callee's `self` is the receiver, not the enclosing
                // method's `self`: a self-rooted contract
                // (`ref[origin_of(self)._get_owned_interior["element"]]`)
                // stays within the receiver's own region. Only a receiver that
                // itself carries an abstract origin resolves abstractly; a
                // concrete receiver place leaves the call's concrete record
                // to the caller's `reference_actual`.
                if sig_origin_self_rooted(&declared.origin) {
                    let receiver = self.returned_reference_parameter_origin(object)?;
                    return Some(super::subst::substitute_sig_origin_with_self(
                        &declared.origin,
                        &[],
                        Some(receiver),
                    ))
                    .filter(is_abstract);
                }
                let mut origin = instantiate_sig_origin(
                    &declared.origin,
                    &info.instance_origin_bindings(arguments),
                );
                // Origin arguments erase from struct type identity, so the
                // callee's origin binder usually stays symbolic in its own
                // namespace; remap it through the field application's
                // recorded binder correspondences, then fall back to the
                // unambiguous single-binder case the signature resolver uses
                // for any binder the record leaves unmapped (the same
                // map-then-fallback chain as `map_delegated_sig_origin`).
                let map = self
                    .delegated_receiver_binder_map(object)
                    .unwrap_or_default();
                let unmapped = std::cell::Cell::new(false);
                origin = super::origins::substitute_origin_params(origin, &|id| {
                    let mapped = map
                        .iter()
                        .find(|(callee_index, _)| *callee_index == id.0)
                        .map(|(_, enclosing)| {
                            Origin::Param(mojito_types::origin::OriginParamId(*enclosing))
                        });
                    if mapped.is_none() {
                        unmapped.set(true);
                    }
                    mapped
                });
                if unmapped.get() {
                    let callee_binders = info
                        .origin_decls()
                        .filter(|(_, decl)| !is_origin_set(decl))
                        .count();
                    let mut enclosing =
                        self.enclosing_param_decls
                            .iter()
                            .filter_map(|decl| match decl {
                                ParamDecl::Origin { origin, .. } if !is_origin_set(decl) => {
                                    Some(*origin)
                                }
                                _ => None,
                            });
                    if let (Some(id), None, 1) =
                        (enclosing.next(), enclosing.next(), callee_binders)
                    {
                        let binder = Origin::Param(id);
                        origin = super::origins::substitute_origin_params(origin, &|_| {
                            Some(binder.clone())
                        });
                    } else if !receiver_rooted_at_self(object) {
                        // A parameter-rooted delegation nothing can name
                        // resolves to the carrier itself (the signature
                        // resolver's `receiver_fallback`): the concrete
                        // returned origin is the carrier's place.
                        return self.origin_place(object).ok().map(Origin::Place);
                    }
                }
                Some(origin).filter(is_abstract)
            }
            _ => None,
        }
    }

    /// The origin a returned pointer subscript (`p[]`, `p[i]`) supplies:
    /// the selected `Pointer.__getitem__`'s `ref[Self.origin]` result, as
    /// upstream reads it off the called getter's result type, with
    /// `origin_of(self)` read at the enclosing receiver's place, or the
    /// untracked origin, which lies within every other. `None` when
    /// that origin designates no tracked storage (a binder, a static or
    /// unsafe-any provenance, or a receiver origin with no
    /// receiver place); the holder's place, which
    /// [`Self::reference_actual`] keeps for loans, is not the origin a
    /// return contract names.
    pub(in crate::checker) fn returned_pointer_subscript_origin(
        &self,
        expr: &Expr,
        self_place: Option<&mojito_types::origin::OriginPlace>,
    ) -> Option<mojito_types::origin::Origin> {
        use mojito_types::origin::Origin;
        fn designates_storage(origin: &Origin) -> bool {
            match origin {
                Origin::Place(_) | Origin::Untracked { .. } => true,
                Origin::Union(members) => {
                    !members.is_empty() && members.iter().all(designates_storage)
                }
                Origin::MutCast(inner, _) => designates_storage(inner),
                _ => false,
            }
        }
        if let Some(spelled) = self.spelled_construction(expr) {
            return self.returned_pointer_subscript_origin(&spelled, self_place);
        }
        let origin = self.pointer_subscript_reference(expr)?.origin;
        let origin = match self_place {
            Some(place) => super::subst::rebase_self_origin(&origin, &Origin::Place(place.clone())),
            None => origin,
        };
        designates_storage(&origin).then_some(origin)
    }

    /// The reference `__get_litref_as_mvalue(operand)` is, for the
    /// `!lit.ref` type `litref` of `operand`: the place it refers to, of its
    /// element, under its origin and address space, writable as its origin
    /// is. An abstract provenance (untracked, unsafe-any, static) is the
    /// origin itself, an origin binder's or its interior's is that origin,
    /// and `origin_of(self)` is read at the enclosing receiver's place.
    pub(in crate::checker) fn litref_reference(
        &self,
        operand: &Expr,
        litref: AstType,
    ) -> Option<mojito_types::origin::RefTy> {
        use mojito_types::origin::{Mutability, Origin, OriginPlace, RefTy};
        let reference = self.held_reference(litref)?;
        let parts = reference
            .origin
            .canonical_pointer_parts(&reference.mutability)?;
        let binder = parts.0.binder_projection().map(|(id, _)| id);
        let mutability = match (self.pointer_write_capability(operand, &parts), binder) {
            (Some(mutable), _) => Mutability::of(mutable),
            (None, Some(_)) => self
                .rooted_binder_mutability(&parts.0)
                .unwrap_or_else(|| parts.1.clone()),
            (None, None) => Mutability::Immutable,
        };
        let receiver = self.lookup_owner("self").map(|root| OriginPlace {
            root,
            path: Vec::new(),
        });
        let origin = match (parts.0, binder) {
            (Origin::Untracked { mutable } | Origin::UnsafeAny { mutable }, _) => {
                Origin::Untracked { mutable }
            }
            (fixed, _) if *fixed.uncast() == Origin::Static => fixed,
            (binder, Some(_)) => binder,
            _ => origin_at_receiver(&reference.origin, receiver.as_ref())
                .unwrap_or(Origin::SelfParam),
        };
        Some(RefTy {
            referent: reference.referent.clone(),
            origin,
            mutability,
            address_space: reference.address_space,
        })
    }

    /// Resolve any abstract struct origin parameters in a method-returned
    /// reference's origin to the receiver's concrete stored origin arguments. A
    /// method returning `ref[o] T` for a struct origin parameter `o` yields the
    /// abstract `Origin::Param(o)`; the loan machinery only tracks concrete places,
    /// so this maps `o` back to the origin the receiver's `ref[o]` (or origin-bearing
    /// `Pointer[..., o]`) field borrows — recorded when the aggregate was
    /// constructed — mirroring what `reference_actual` does for a directly-read
    /// reference field. Without it a returned reference records no loan on its
    /// ultimate source, so the source is dropped while the reference is still live.
    /// The receiver's declared struct is its nominal one, so a pointer
    /// receiver binds `Pointer`'s own `origin` to its origin argument.
    pub(in crate::checker) fn resolve_receiver_origin_arguments(
        &self,
        origin: mojito_types::origin::Origin,
        object: &Expr,
    ) -> mojito_types::origin::Origin {
        let Ok(inferred) = self.infer(object) else {
            return origin;
        };
        let Some(applied) = self.nominal_struct(inferred) else {
            return origin;
        };
        let Ok(arguments) = self.held_arguments(&applied.args) else {
            return origin;
        };
        let (name, arguments) = (applied.symbol.as_str(), arguments.as_slice());
        let Some(info) = self.structs.get(name) else {
            return origin;
        };
        // The receiver type's own origin tail binds the struct's binders
        // directly: a constructed value names the place it borrows, and a
        // receiver typed by the enclosing struct's binder (`self.src` of type
        // `Span[T, Self.origin]`) names that binder. An unbound slot,
        // or a call result's not-yet-resolved `origin_of(self)`, falls back to
        // the aggregate's construction-time facts.
        let tail = info.instance_origin_bindings(arguments);
        let field_origins = self.aggregate_field_origins(object);
        let flat = self.aggregate_origins(object);
        // The concrete origin(s) the receiver's field carrying origin parameter
        // `id` borrows, from the aggregate's construction-time bindings (falling
        // back to the flat receiver origins for a single-origin-param struct).
        let concrete =
            |id: mojito_types::origin::OriginParamId| -> Option<mojito_types::origin::Origin> {
                if let Some(bound) = tail.get(&id)
                    && !matches!(
                        bound,
                        mojito_types::origin::Origin::Unbound
                            | mojito_types::origin::Origin::SelfParam
                    )
                {
                    return Some(bound.clone());
                }
                let mut retained: Vec<mojito_types::origin::Origin> = Vec::new();
                for (field, ty) in &info.fields {
                    // A direct ref/pointer field names its binder in its checked
                    // type; a struct-typed field's linkage survives only in the
                    // recorded origin application (`var second: EntryCursor[Self.o2]`).
                    let carries = field_carries_origin_param(&self.seam, ty.handle(), id)
                        || info.field_origin_arguments.get(field).is_some_and(|pairs| {
                            pairs.iter().any(|(_, enclosing)| *enclosing == id.0)
                        });
                    if !carries {
                        continue;
                    }
                    let origins = field_origins
                        .get(field)
                        .filter(|origins| !origins.is_empty())
                        .cloned()
                        .unwrap_or_else(|| flat.clone());
                    for origin in origins {
                        if !retained.contains(&origin) {
                            retained.push(origin);
                        }
                    }
                }
                if retained.is_empty() {
                    let origin_params = info
                        .origin_decls()
                        .filter(|(_, decl)| !is_origin_set(decl))
                        .map(|(id, _)| id)
                        .collect::<Vec<_>>();
                    if origin_params.as_slice() == [id] {
                        retained.extend(flat.clone());
                    }
                }
                (!retained.is_empty()).then(|| mojito_types::origin::Origin::union(retained))
            };
        substitute_origin_params(origin, &concrete)
    }

    /// Lower a reference-signature origin clause, first resolving upstream's
    /// expression-origin spelling `ref [recv.method().field...]` — a delegated
    /// ref-returning call projection — into the existing `SigOrigin` forms.
    /// Non-delegated clauses fall through to the pure `lower_ref_sig`.
    ///
    /// Supported delegated subset (each violation is a contextual error): a
    /// single origin member; a zero-argument callee method; a receiver path
    /// rooted at `self` or a parameter through struct fields; a callee whose
    /// explicit (non-`Infer`) ref-return contract is already registered.
    /// Trailing field projections (`.key`) stay within the delegated call's
    /// returned region and are dropped from the origin identity, exactly as
    /// `returned_reference_parameter_origin` documents for projections
    /// through a reference value.
    ///
    /// `collector` is the callable's `read` heterogeneous collector
    /// ([`super::sig::pack_collector`]): a member naming its pack origin
    /// (`args.origin`, `type_of(args).origin`) is the callable's implicit
    /// pack binder, which each call binds to its collected arguments.
    pub(in crate::checker) fn lower_ref_sig_resolved(
        &self,
        spec: &mojito_ast::ast::OriginSpec,
        decls: &[ParamDecl],
        params: &[&FnParam],
        struct_params: usize,
        collector: Option<&str>,
    ) -> Result<mojito_types::origin::RefSig, TypeError> {
        use mojito_types::origin::{Origin, OriginParamId, RefSig, SigMutability, SigOrigin};
        let (origins, address_space) = super::sig::split_ref_clause(spec, decls, self)?;
        let (pack, rest): (Vec<&Expr>, Vec<&Expr>) = origins.iter().partition(|member| {
            collector.is_some_and(|collector| super::sig::names_pack_origin(member, collector))
        });
        if !pack.is_empty() {
            // The pack origin is `Origin[mut=False]` for a `read` collector,
            // so the reference it joins is immutable.
            let pack = SigOrigin::Bound(Origin::Param(OriginParamId::pack_binder()));
            let origin = if rest.is_empty() {
                pack
            } else {
                let rest: mojito_ast::ast::OriginSpec = rest.into_iter().cloned().collect();
                SigOrigin::union(vec![
                    pack,
                    self.lower_ref_sig_resolved(&rest, decls, params, struct_params, None)?
                        .origin,
                ])
            };
            return Ok(RefSig {
                origin,
                mutability: SigMutability::Immutable,
                address_space,
            });
        }
        if let [member] = &*origins
            && let Some(resolved) = self.delegated_call_ref_sig(member, decls, params)?
        {
            return Ok(RefSig {
                address_space,
                ..resolved
            });
        }
        lower_ref_sig(spec, decls, params, struct_params, self)
    }

    /// The immutable borrow of the temporary a compile-time value (a value
    /// parameter, a `comptime for` variable, a local `comptime` alias, a
    /// struct's own value parameter `Self.k`, a type's compile-time member
    /// `T.S`) or a field chain off one materializes into: a parameter
    /// constant, not storage, as upstream's `kgen.param.constant` is. In
    /// a compile-time position the borrow is of compile-time memory, as
    /// [`Self::compile_time_memory_reference`]'s is, and a lifted body
    /// anchors the slot there, never destroyed. `None` when `expr` reads
    /// no such value.
    fn parameter_constant_reference(
        &self,
        expr: &Expr,
    ) -> Option<Result<mojito_types::origin::RefTy, TypeError>> {
        use mojito_types::origin::{Mutability, Origin, OriginPlace, RefTy};
        if !self.is_compile_time_value_read(expr) {
            return None;
        }
        let referent = match self.infer(expr).and_then(|ty| self.held_type(ty)) {
            Ok(referent) => referent,
            Err(error) => return Some(Err(error)),
        };
        self.is_materialized_parameter_read(expr).then(|| {
            let root = self.materialize_borrow_owner(expr, false)?;
            Ok(RefTy {
                referent,
                origin: if self.comptime_positions.get() != 0 {
                    Origin::Static
                } else {
                    Origin::Place(OriginPlace {
                        root,
                        path: Vec::new(),
                    })
                },
                mutability: Mutability::Immutable,
                address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
            })
        })
    }

    /// The borrow a compile-time position takes of a compile-time value
    /// (a value parameter, a `comptime for` variable, a local or module
    /// `comptime` binding, `T.S`) or a field chain off one: an immutable
    /// reference into compile-time memory, as upstream's `store_to_mem`
    /// of a parameter-domain value is a `ref[ComptimeOrigin]`, so
    /// `coefficients[:]` in a bracket is the `Span` its application
    /// builds. `None` outside a compile-time position, or for any other
    /// expression.
    fn compile_time_memory_reference(
        &self,
        expr: &Expr,
    ) -> Option<Result<mojito_types::origin::RefTy, TypeError>> {
        use mojito_types::origin::{Mutability, Origin, RefTy};
        if self.comptime_positions.get() == 0 || !self.is_compile_time_value_read(expr) {
            return None;
        }
        let referent = self.infer(expr).and_then(|ty| self.held_type(ty));
        Some(referent.map(|referent| RefTy {
            referent,
            origin: Origin::Static,
            mutability: Mutability::Immutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        }))
    }

    /// Whether `expr` reads a compile-time value or a field chain off one
    /// ([`Self::parameter_constant_reference`]).
    fn is_compile_time_value_read(&self, expr: &Expr) -> bool {
        self.is_parameter_read(expr)
            || self.is_parameter_value_read(expr)
            || self.is_local_comptime_read(expr)
    }

    /// Whether `expr` reads a local `comptime` binding by name: a parameter
    /// alias with no storage of its own, which every read materializes as
    /// upstream's `kgen.param.constant`.
    fn is_local_comptime_read(&self, expr: &Expr) -> bool {
        matches!(&expr.kind, ExprKind::Identifier(name)
            if self.lookup_owner(name).is_some_and(|owner| self.comptime_binding_owners.contains(&owner)))
    }

    /// [`Self::reference_actual`] with a non-place expression materialized
    /// into its hidden slot, lent mutably only when `lend_mutably`, and an
    /// rvalue's reference (the slot minted for the expression or for its
    /// field chain's root) reported at `rvalue`, whether or not the slot is
    /// materialized yet.
    fn reference_actual_lending(
        &self,
        expr: &Expr,
        lend_mutably: bool,
        rvalue: mojito_types::origin::Mutability,
    ) -> Result<mojito_types::origin::RefTy, TypeError> {
        use mojito_types::origin::{Origin, RefTy};
        if let Some(reference) = self.parameter_constant_reference(expr) {
            return reference;
        }
        match self.reference_actual(expr) {
            Err(TypeError::Unsupported(message))
                if message.contains("reference binding to a non-place expression") =>
            {
                let referent = self.held_type(self.infer(expr)?)?;
                Ok(RefTy {
                    referent,
                    origin: Origin::Place(self.materialize_borrow_place(expr, lend_mutably)?),
                    mutability: rvalue,
                    address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                })
            }
            Ok(mut reference)
                if matches!(&reference.origin, Origin::Place(place)
                    if self.rvalue_slot(expr) == Some(place.root)) =>
            {
                reference.mutability = rvalue;
                Ok(reference)
            }
            other => other,
        }
    }

    /// The hidden slot minted for the rvalue `expr` reads: the fresh
    /// temporary itself, or the root of a field chain over one (`V(1).xs`).
    /// Read from the minted-slot table, which a probe's rollback keeps, so a
    /// solve's reading and the committed one agree.
    fn rvalue_slot(&self, expr: &Expr) -> Option<mojito_types::origin::OwnerId> {
        let spelled = self.spelled_construction(expr);
        let expr = spelled.as_ref().unwrap_or(expr);
        let root = self
            .temporary_field_chain(expr)
            .map_or(expr, |(root, _)| root);
        if !is_fresh_temporary(root) {
            return None;
        }
        self.temporary_owners
            .borrow()
            .get(&root.source_span())
            .copied()
    }

    /// The reference result of the `Pointer.__getitem__` a pointer
    /// subscript (`p[]`, `p[i]`) selected, `Self.origin` bound from the
    /// receiver pointer's type.
    fn pointer_subscript_reference(&self, expr: &Expr) -> Option<mojito_types::origin::RefTy> {
        let ExprKind::Index { object, .. } = &expr.kind else {
            return None;
        };
        if !self.infer(object).ok()?.is_pointer(self.ctx) {
            return None;
        }
        self.fact(&expr.source_span(), |facts| facts.selected_call.as_deref())
            .and_then(|getter| getter.reference_result)
    }

    /// The origin the method `target` selected on `object` returns under,
    /// when its declared `ref` result is rooted at the callee's own `self`
    /// (`ref[origin_of(self)._get_owned_interior["element"]]`): that
    /// contract with `self` read as the origin `object` itself returns
    /// under ([`Self::returned_reference_parameter_origin`]). `None` for a
    /// contract naming anything else, or a receiver with no such origin.
    fn self_rooted_result_origin(
        &self,
        object: &Expr,
        target: &str,
    ) -> Option<mojito_types::origin::Origin> {
        let inferred = self.infer(object).ok()?;
        let applied = inferred.non_pointer_struct(self.ctx)?;
        let name = applied.symbol.as_str();
        let (method, qualifier) = mojito_symbol::symbol::method_of_symbol(name, target)?;
        let declared = self
            .structs
            .get(name)?
            .methods
            .get(method)?
            .iter()
            .find(|signature| signature.overload.as_deref() == qualifier)?
            .call_ref_return()?;
        if !sig_origin_self_rooted(&declared.origin) {
            return None;
        }
        let receiver = self.returned_reference_parameter_origin(object)?;
        Some(super::subst::substitute_sig_origin_with_self(
            &declared.origin,
            &[],
            Some(receiver),
        ))
    }

    /// `ty` with the origin binder `slot` of the struct at `path` below it
    /// bound to `origin`, and that binder's `mut=` binder with it, as
    /// upstream substitutes a callee's `x_is_mut` with its `x_is_origin`: a
    /// callee's own read of its argument's mutability is no value at the
    /// call. Each path step is a type parameter's position among its
    /// struct's declared parameters; a step the type does not spell leaves
    /// `ty` as it is.
    fn bind_result_origin_at(
        &self,
        ty: Ty,
        path: &[usize],
        slot: mojito_types::origin::OriginParamId,
        origin: &mojito_types::origin::Origin,
        mutability: Option<mojito_types::origin::Mutability>,
    ) -> Ty {
        let Some((name, arguments)) = ty.kind().as_non_pointer_struct() else {
            return ty;
        };
        let Some(info) = self.structs.get(name) else {
            return ty;
        };
        let mut arguments = arguments.clone();
        let whole = arguments.len() == info.params.decls().len();
        if let Some((&step, rest)) = path.split_first() {
            let position = if whole {
                Some(step)
            } else {
                // An application that leaves out a binder spells its type
                // arguments in declared order.
                let nth = info.params.decls()[..step.min(info.params.decls().len())]
                    .iter()
                    .filter(|decl| matches!(decl, ParamDecl::Type { .. }))
                    .count();
                arguments
                    .iter()
                    .enumerate()
                    .filter(|(_, argument)| matches!(argument, TyArg::Ty(_)))
                    .nth(nth)
                    .map(|(position, _)| position)
            };
            let Some(TyArg::Ty(inner)) = position.and_then(|position| arguments.get_mut(position))
            else {
                return ty;
            };
            *inner = self.bind_result_origin_at(inner.clone(), rest, slot, origin, mutability);
            return self.instance_of(name, &arguments).unwrap_or(ty);
        }
        let Some(position) = info.origin_decls().position(|(id, _)| id == slot) else {
            return ty;
        };
        if let Some(argument) = arguments
            .iter_mut()
            .filter(|argument| matches!(argument, TyArg::Origin(..)))
            .nth(position)
        {
            *argument = argument.with_origin(origin.clone());
        }
        // A raw `_mlir_origin` binder holds the origin its sibling now does.
        ParamDecl::place_raw_origins(info.params.decls(), &mut arguments);
        if let Some(index) = ParamDecl::governing_mutability_binder(info.params.decls(), slot)
            .and_then(|decl| {
                info.params
                    .decls()
                    .iter()
                    .position(|candidate| candidate.id() == decl.id())
            })
            .filter(|_| whole)
            && arguments[index].is_unsolved()
        {
            arguments[index] = TyArg::expr(self.origin_mutability_slot(
                &info.params.decls()[index],
                origin,
                mutability.as_ref(),
            ));
        }
        self.instance_of(name, &arguments).unwrap_or(ty)
    }

    /// Whether `expr` names a local `comptime` binding of a requested
    /// compile-time value.
    fn is_requested_binding_read(&self, expr: &Expr) -> bool {
        let ExprKind::Identifier(name) = &expr.kind else {
            return false;
        };
        self.binding_scope(name).is_some_and(|scope| {
            self.local_comptime_parameters
                .get(scope)
                .is_some_and(|scope| scope.contains_key(name))
                || (scope == 0 && self.installs(interface::Table::ComptimeParameters, name))
        })
    }
}

/// The expression the field chain `expr` (`e.a.b`) projects, and the fields
/// it projects below it: `expr` itself and none when it is no chain.
fn field_chain(expr: &Expr) -> (&Expr, Vec<mojito_types::origin::OriginSeg>) {
    let mut path = Vec::new();
    let mut root = expr;
    while let ExprKind::Member { object, field } = &root.kind {
        path.push(mojito_types::origin::OriginSeg::Field(field.clone()));
        root = object;
    }
    path.reverse();
    (root, path)
}

/// The origin a pointer or `!lit.ref` under the origin argument `origin`
/// designates, with `origin_of(self)` read at the receiver's place
/// `self_place`: `None` for a binder's origin, one holding no loan, or a
/// receiver one with no receiver place.
fn origin_at_receiver(
    origin: &mojito_types::origin::Origin,
    self_place: Option<&mojito_types::origin::OriginPlace>,
) -> Option<mojito_types::origin::Origin> {
    use mojito_types::origin::Origin;
    let origin = origin.uncast();
    match origin.projection_base() {
        Origin::SelfParam => {
            let mut place = self_place?.clone();
            if let Origin::Projected(_, path) = origin {
                place.path.extend(path.iter().cloned());
            }
            Some(Origin::Place(place))
        }
        Origin::Param(_) => None,
        _ => origin.pointer_loan_origin(),
    }
}

/// Whether every member of a declared reference contract is rooted at the
/// callee's own `self` (`ref[self]`, `ref[origin_of(self.xs)]`, a projection
/// such as `._get_owned_interior["element"]`, or a union of those).
fn sig_origin_self_rooted(origin: &mojito_types::origin::SigOrigin) -> bool {
    use mojito_types::origin::SigOrigin;
    match origin {
        SigOrigin::Self_ => true,
        SigOrigin::Projected(base, _) => sig_origin_self_rooted(base),
        SigOrigin::Union(members) => {
            !members.is_empty() && members.iter().all(sig_origin_self_rooted)
        }
        _ => false,
    }
}

/// Whether `expression` evaluates to a fresh owned value of its own, the root
/// a borrow of its field materializes: the checker-side mirror of the
/// emitter's fresh temporaries for the roots a field chain can have.
const fn is_fresh_temporary(expression: &Expr) -> bool {
    matches!(
        expression.kind,
        ExprKind::Call { .. }
            | ExprKind::MethodCall { .. }
            | ExprKind::Invoke { .. }
            | ExprKind::Infix(..)
            | ExprKind::Prefix(..)
    )
}

/// A reference bound to an expression that is no place and holds no
/// temporary.
fn non_place_reference() -> TypeError {
    TypeError::Unsupported("reference binding to a non-place expression".to_string())
}
