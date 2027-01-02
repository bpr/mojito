//! Reference actuals: origin places for argument expressions,
//! materialized borrows, and receiver origin-argument resolution.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::checked::{AddressOp, DecidedOp};
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::attrs::UnknownAttr;
use mojito_dialect::lit::origin::{
    OwnerId, PayloadSeg, SelfOriginAttr, append_origins, binder_projection, is_static_storage,
    is_untracked, loan_origin, mut_cast, named_parameter, names_no_binder, origin_parameter,
    place_owner, projected_binder, reprojected, root_and_path, static_at, static_mutability, step,
    stepped, union, untracked,
};
use mojito_dialect::types::PayloadAddressSpace;

/// Whether a substituted origin still names a signature origin parameter.
pub(in crate::checker) fn mentions_origin_param(ctx: &Context, origin: ParamKey) -> bool {
    mentions_origin_param_but(ctx, origin, &[])
}

/// [`mentions_origin_param`] for a binder other than those of `lent`.
pub(in crate::checker) fn mentions_origin_param_but(
    ctx: &Context,
    origin: ParamKey,
    lent: &[ParamRef],
) -> bool {
    let root = root_and_path(ctx, origin).0;
    named_parameter(ctx, root).is_some_and(|id| !lent.contains(&ParamRef::from(id)))
        || (root.union_members(ctx).into_iter().flatten())
            .any(|member| mentions_origin_param_but(ctx, *member, lent))
        || (root.cast_operand(ctx))
            .is_some_and(|operand| mentions_origin_param_but(ctx, operand, lent))
}

impl Checker<'_> {
    /// Convert a source place into the stable, projection-sensitive identity
    /// used by checked origins. Index values are intentionally abstracted: the
    /// loan checker must conservatively treat arbitrary indices as overlapping.
    pub(in crate::checker) fn origin_place(&self, expr: &Expr) -> Result<ParamKey, TypeError> {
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
                if let Some(reference) = self.ref_binding(name)
                    && place_owner(self.ctx, reference.origin.uncast(self.ctx)).is_some()
                {
                    return Ok(reference.origin.uncast(self.ctx));
                }
                self.lookup_owner(name)
                    .map(|root| self.owner_place(root))
                    .ok_or_else(|| TypeError::UndefinedVariable(name.clone()))
            }
            ExprKind::Member { object, field } => {
                let place = self.origin_place(object)?;
                Ok(step(self.ctx, place, PayloadSeg::Field(field.clone())))
            }
            // A value getter's result is no place until a borrow materializes
            // the value, as it does any other owned call result. A store's setter selection names the element place it writes.
            ExprKind::Index { .. }
                if self
                    .value_use(&expr.source_span())
                    .subscript_write_back
                    .is_none()
                    && self.has_fact(&expr.source_span(), |facts| {
                        facts.selected_call.as_deref().is_some_and(|getter| {
                            getter.reference_result.is_none()
                                && mojito_symbol::symbol::split_method_symbol(&getter.target)
                                    .is_some_and(|(_, member)| member.starts_with("__getitem__"))
                        })
                    }) =>
            {
                self.materialized_temporary_owner(expr)
                    .map(|owner| self.owner_place(owner))
                    .ok_or_else(non_place_reference)
            }
            _ if let Some((name, _)) = expr.bracket_application()
                && self.is_variant_projection(expr) =>
            {
                // `record_interior_reference` adds the payload's named
                // `Interior("value")` segment after this base is resolved.
                self.lookup_owner(name)
                    .map(|root| self.owner_place(root))
                    .ok_or_else(|| TypeError::UndefinedVariable(name.to_string()))
            }
            // A subscript is the place its accessor's result origin names; one
            // that names no single place, a dynamic index of its object.
            ExprKind::Index { .. } | ExprKind::MultiIndex { .. }
                if let Some(place) = (self.subscript_reference(expr))
                    .map(|reference| reference.origin.uncast(self.ctx))
                    .filter(|origin| place_owner(self.ctx, *origin).is_some()) =>
            {
                Ok(place)
            }
            ExprKind::Index { object, .. } => {
                let place = self.origin_place(object)?;
                Ok(step(self.ctx, place, PayloadSeg::AnyIndex))
            }
            // A reference-returning call is a place: the one its result
            // origin names, so `inner(w).t` projects `w.t`.
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Invoke { .. }
                if let Some(place) = (self.recorded_reference(expr))
                    .map(|reference| reference.origin.uncast(self.ctx))
                    .filter(|origin| place_owner(self.ctx, *origin).is_some()) =>
            {
                Ok(place)
            }
            // A temporary already materialized (as the holder of a
            // dereferenced pointer field, `make(xs).src[]`, or the root of a
            // borrowed field chain, `V(1).xs`) is its hidden
            // owned slot, exactly like a materialized reference actual.
            _ if is_fresh_temporary(expr)
                && let Some(owner) = self.materialized_temporary_owner(expr) =>
            {
                Ok(self.owner_place(owner))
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
    pub(in crate::checker) fn place_origin(&self, expr: &Expr) -> Result<ParamKey, TypeError> {
        let (base, fields) = field_chain(expr);
        if let Some(origin) =
            (self.returned_reference(base)).map(|held| held.origin.uncast(self.ctx))
            && names_no_binder(self.ctx, origin)
            && place_owner(self.ctx, origin).is_none()
        {
            return Ok(super::project_origin(self.ctx, origin, &fields));
        }
        self.origin_place(expr)
    }

    /// The mutability of a reference to the place `expr`: that of the
    /// reference a subscript or call on its path returns, whatever the
    /// storage the reference points into allows, or the owner's
    /// ([`Self::owner_reference_mutability`]).
    pub(in crate::checker) fn place_mutability(
        &self,
        expr: &Expr,
        origin: ParamKey,
    ) -> OriginMutSlot {
        if let Some(reference) = self.returned_reference(field_chain(expr).0) {
            return or_immutable(reference.origin.mutability(self.ctx));
        }
        or_immutable(
            place_owner(self.ctx, origin).map(|owner| self.owner_reference_mutability(owner)),
        )
    }

    /// The reference the subscript or call `expr` returns, read in the
    /// enclosing body ([`Self::subscript_reference`]). `None` for one
    /// returning a value, and for any other expression.
    fn returned_reference(&self, expr: &Expr) -> Option<RefType> {
        match &expr.kind {
            ExprKind::Index { .. } | ExprKind::MultiIndex { .. } => self.subscript_reference(expr),
            ExprKind::Call { .. }
            | ExprKind::MethodCall { .. }
            | ExprKind::Invoke { .. }
            | ExprKind::IfExpr { .. } => self.recorded_reference(expr),
            _ => None,
        }
    }

    /// The reference the check recorded the call or subscript `expr` returns.
    fn recorded_reference(&self, expr: &Expr) -> Option<RefType> {
        self.fact(&expr.source_span(), |facts| facts.reference_result.as_ref())
    }

    /// The reference the subscript `expr` is: its accessor's result, or a
    /// pointer's `ref[Self.origin]` where the subscript's own check records
    /// none (a store's target). `origin_of(self)` and a parameter's clause
    /// binder are read at the receiver's and the parameter's place.
    fn subscript_reference(&self, expr: &Expr) -> Option<RefType> {
        let (ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. }) = &expr.kind
        else {
            return None;
        };
        let reference = self.recorded_reference(expr).or_else(|| {
            self.type_at(&object.source_span())
                .or_else(|| self.query(|| self.infer(object)).ok())?
                .pointer_lit_ref(self.ctx)
        })?;
        let origin = self.origin_in_body(reference.origin.uncast(self.ctx));
        Some(self.reference_at(reference, origin))
    }

    /// `origin` as the enclosing body's places name it, below its mutability
    /// casts: `origin_of(self)` at the receiver's place, and the clause
    /// binder of a `ref[o]` parameter at the parameter's.
    fn origin_in_body(&self, origin: ParamKey) -> ParamKey {
        let origin = self.receiver_origin().map_or(origin, |receiver| {
            rebase_self_origin(self.ctx, origin, receiver)
        });
        self.clause_binders_in_body(origin).uncast(self.ctx)
    }

    /// `reference` over `origin`, as mutable as it is.
    fn reference_at(&self, reference: RefType, origin: ParamKey) -> RefType {
        let mutability = or_immutable(reference.origin.mutability(self.ctx));
        self.reference_lent(reference, origin, mutability)
    }

    /// `reference` over `origin`, as mutable as `mutability`.
    fn reference_lent(
        &self,
        reference: RefType,
        origin: ParamKey,
        mutability: OriginMutSlot,
    ) -> RefType {
        RefType {
            origin: mut_cast(self.ctx, origin, mutability),
            ..reference
        }
    }

    /// The reference to a `referent` in the generic address space, over
    /// `origin` as mutable as `mutability`.
    fn generic_reference(
        &self,
        referent: AstType,
        origin: ParamKey,
        mutability: OriginMutSlot,
    ) -> RefType {
        RefType {
            referent: referent.0,
            origin: mut_cast(self.ctx, origin, mutability),
            address_space: PayloadAddressSpace::Known(0),
        }
    }

    /// Resolve the reference capability actually supplied by an expression.
    /// A reference-valued identifier/field can carry a union of concrete
    /// referents; collapsing it to the handle slot would lose both escape and
    /// interior-generation facts when the handle is forwarded through another
    /// call. Plain places synthesize the corresponding place reference.
    pub(in crate::checker) fn reference_actual(&self, expr: &Expr) -> Result<RefType, TypeError> {
        // A walrus yields its destination borrowed.
        if let Some(target) = self.walrus_place(expr) {
            let reference = self.reference_actual(target)?;
            let origin = reference.origin.uncast(self.ctx);
            return Ok(self.reference_lent(reference, origin, OriginMutSlot::Known(false)));
        }
        if let Some(spelled) = self.spelled_construction(expr) {
            return self.reference_actual(&spelled);
        }
        if let Some(reference) = self.infer_reference_value(expr) {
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
            if retained.is_empty() {
                return Ok(reference);
            }
            let retained = union(self.ctx, retained);
            return Ok(self.reference_at(reference, retained));
        }

        if let Some(reference) = self.compile_time_memory_reference(expr) {
            return reference;
        }
        let origin = self.place_origin(expr)?;
        let referent = self.infer(expr)?;
        let mutability = self.place_mutability(expr, origin);
        Ok(RefType {
            referent: referent.0,
            origin: mut_cast(self.ctx, origin, mutability),
            address_space: self.place_address_space(expr),
        })
    }

    /// The address space the place `expr` lives in: its storage's, read
    /// through the fields down to a reference (a `ref` binding, parameter,
    /// or result), `AddressSpace.generic` for a local's.
    pub(in crate::checker) fn place_address_space(&self, expr: &Expr) -> PayloadAddressSpace {
        let mut base = expr;
        loop {
            if let Some(reference) = self.infer_reference_value(base) {
                return reference.address_space;
            }
            match &base.kind {
                ExprKind::Member { object, .. } => base = object,
                _ => return PayloadAddressSpace::Known(0),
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
    ) -> Result<RefType, TypeError> {
        self.reference_actual_lending(expr, true, OriginMutSlot::Known(true))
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
    ) -> Result<RefType, TypeError> {
        self.reference_actual_lending(expr, true, OriginMutSlot::Known(false))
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
        reference: &RefType,
    ) -> Result<RefType, TypeError> {
        let mutable = reference.is_mutable(self.ctx);
        self.reference_actual_lending(object, mutable, OriginMutSlot::Known(false))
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
        reference: &RefType,
    ) -> Option<RefType> {
        let lending = |origin, mutability| {
            (self.reference_actual(expr).ok())
                .map(|reference| self.reference_lent(reference, origin, mutability))
        };
        // A `ref[o]` binding of the enclosing signature lends `o` itself
        // (`self.ptr()` in a `ref[origin] self` body).
        if let Some(binder) = self.clause_bound_place(expr)
            && let Some(mutability) = binder.mutability(self.ctx)
        {
            return lending(binder, mutability);
        }
        // A lent receiver lends its own origin (`ptr(self)` in an `imm
        // self` body binds `o` to `origin_of(self)`).
        if let Some(mutability) = self.lent_receiver(expr) {
            return lending(self.receiver_symbol(), mutability);
        }
        self.receiver_reference_actual(expr, reference).ok()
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
    ) -> Result<ParamKey, TypeError> {
        let (root, path) = (self.temporary_field_chain(expr)).unwrap_or((expr, Vec::new()));
        let root = self.owner_place(self.materialize_borrow_owner(root, mutable)?);
        Ok(reprojected(self.ctx, root, &path))
    }

    /// The fresh owned temporary a field chain (`V(1).xs`, `(a + b).v.xs`)
    /// reads, and the fields it projects inside it: `None` when `expr` is no
    /// field chain, or roots at anything but an owned temporary (a
    /// reference result is not one).
    pub(in crate::checker) fn temporary_field_chain<'e>(
        &self,
        expr: &'e Expr,
    ) -> Option<(&'e Expr, Vec<PayloadSeg>)> {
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
            && !self.value_use(&expr.source_span()).copied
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
        let constructed = self.has_fact(&expr.source_span(), |facts| {
            facts.param_constant().is_none()
                && (facts.construction.is_some() || facts.spelled_construction.is_some())
        }) || self.value_use(&expr.source_span()).construction.is_some();
        if !constructed && let Some(mut made) = self.use_mut(&expr.source_span()) {
            made.materialized_temporary = None;
        }
    }

    /// Record `value` as the parameter constant read at `span`. A read
    /// recorded anew is the constant itself: a slot a borrow held an earlier
    /// record's read in goes with that record, and the borrow materializes the
    /// read again ([`Self::materialize_borrow_owner`]). So does the conversion
    /// of an earlier constant's literal. An operation folded to the constant
    /// (`c - 3` of `c - 3 and f.n`) keeps the conversion made of it.
    pub(in crate::checker) fn record_param_read(&self, span: SourceSpan, value: ParamKey) {
        let constant = self.has_fact(&span, |facts| facts.param_constant().is_some());
        if let Some(mut made) = self.use_mut(&span) {
            made.materialized_temporary = None;
            made.construction = None;
            if constant {
                made.clear_literal_materialization();
            }
        }
        let mut record = self.record_at(span);
        // The parameter read is the occurrence's one operation record.
        record.construction = None;
        record.spelled_construction = None;
        record.operation = Some(Box::new(DecidedOp::ParamConstant {
            value: value.into(),
        }));
    }

    /// Whether the occurrence at `span` is recorded as a read of `value`.
    pub(in crate::checker) fn reads_parameter_value(
        &self,
        span: &SourceSpan,
        value: ParamKey,
    ) -> bool {
        self.has_fact(span, |facts| {
            (facts.param_constant()).is_some_and(|held| same(self.ctx, held.key(), value))
        })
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
    pub(in crate::checker) fn bind_call_result_origins(
        &self,
        span: &SourceSpan,
        ty: AstType,
    ) -> AstType {
        let recorded = self.call_result_origins.borrow();
        let Some(slots) = recorded.get(span) else {
            return ty;
        };
        slots.iter().fold(ty, |ty, (slot, origin, mutability)| {
            self.bind_result_origin_at(ty, &slot.path, &slot.slot, *origin, mutability.as_ref())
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
    ) -> Vec<Option<ParamKey>> {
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
                    if !carried.is_empty() {
                        return Some(union(self.ctx, carried));
                    }
                }
                if let Some(binder) = self.clause_bound_place(expression) {
                    return Some(binder);
                }
                (self.reference_actual(expression).ok())
                    .map(|reference| reference.origin.uncast(self.ctx))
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
            .filter_map(|origin| projected_binder(self.ctx, origin.uncast(self.ctx)))
            .collect();
        let mut resolved = Vec::new();
        for (slot, view) in contract.iter().filter_map(|view| match &view.slot {
            ViewReturnSlot::Struct(slot) => Some((slot, &view.origin)),
            ViewReturnSlot::Member(_) => None,
        }) {
            let lent_places =
                super::at_arguments(
                    self.ctx,
                    view.uncast(self.ctx),
                    &|argument| match argument {
                        CalleeArgument::Receiver => self_origin,
                        CalleeArgument::Regular(at) => actual.get(at).copied().flatten(),
                    },
                );
            let Some(origin) = lent_places else {
                continue;
            };
            let origin = receiver.map_or(origin, |receiver| {
                self.resolve_receiver_origin_arguments(origin, receiver)
            });
            // An origin parameter bound only through a struct argument's
            // origin tail (`id_view[o](v: StringSpan[o]) -> StringSpan[o]`)
            // has no slot actual to substitute: the result carries what its
            // arguments carry, so the contract records nothing for it.
            if mentions_origin_param_but(self.ctx, origin, &lent) {
                continue;
            }
            let mutability = (view.mutability(self.ctx))
                .and_then(|slot| slot.known())
                .map(OriginMutSlot::Known);
            // A slot the callee binds over a read parameter or receiver is
            // an `Origin[mut=False]` value, whatever the caller's place
            // allows.
            let origin = match mutability {
                Some(OriginMutSlot::Known(false)) => {
                    mut_cast(self.ctx, origin, OriginMutSlot::Known(false))
                }
                _ => origin,
            };
            resolved.push((slot.clone(), origin, mutability));
        }
        if !resolved.is_empty() {
            self.call_result_origins
                .borrow_mut()
                .insert(span.clone(), resolved);
        }
    }

    /// The hidden owner a call result has been materialized as, if any.
    pub(in crate::checker) fn materialized_temporary_owner(&self, expr: &Expr) -> Option<OwnerId> {
        self.value_use(&expr.source_span()).materialized_owner()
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
    ) -> Result<OwnerId, TypeError> {
        use mojito_checked::checked::MaterializedTemporary;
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
        let lent = self.lent_temporary(expr)?;
        let mut made = self.use_at(expr.source_span());
        if let Some(temporary) = &mut made.materialized_temporary {
            temporary.mutable = lent.unwrap_or(temporary.mutable || mutable);
            return Ok(temporary.owner);
        }
        let owner = self.temporary_owner(expr)?;
        made.materialized_temporary = Some(MaterializedTemporary {
            owner,
            mutable: lent.unwrap_or(mutable),
        });
        Ok(owner)
    }

    /// The capability the slot of the temporary `expr` is lent with whatever
    /// its borrow needs, which decides it where this is `None`
    /// ([`Self::materialize_borrow_owner`]). An operation that holds no slot is
    /// an error.
    fn lent_temporary(&self, expr: &Expr) -> Result<Option<bool>, TypeError> {
        use mojito_checked::checked::CheckedConstruction;
        let emitter = self.emitter.borrow();
        let Some(record) = emitter.get(&expr.source_span()) else {
            return Ok(None);
        };
        let made = emitter.nodes().value_use(&expr.source_span());
        let lent = match record.construction.as_deref() {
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
            Some(CheckedConstruction::Collection(_)) => Some(true),
            Some(CheckedConstruction::Initializer(_)) => return Err(non_place_reference()),
            None if record.spelled_construction.is_some() || made.construction.is_some() => {
                return Err(non_place_reference());
            }
            None => (made.literal_materialization().is_some()
                || record.call_capture_accesses.is_some())
            .then_some(true),
        };
        Ok(lent)
    }

    /// The hidden slot the temporary `expr` materializes as: minted once
    /// per source span and kept across a probe that rolls the span's
    /// record back, so an overload the call selects after its candidates'
    /// solves lends the slot those solves bound an origin binder to.
    pub(in crate::checker) fn temporary_owner(&self, expr: &Expr) -> Result<OwnerId, TypeError> {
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
        if let Some(mut made) = self.use_mut(&span)
            && let Some(temporary) = &mut made.materialized_temporary
        {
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
    ) -> Option<ParamKey> {
        fn names_no_place(ctx: &Context, origin: ParamKey) -> bool {
            if let Some(members) = origin.union_members(ctx) {
                return members.iter().all(|member| names_no_place(ctx, *member));
            }
            origin.cast_operand(ctx).map_or_else(
                || place_owner(ctx, origin).is_none(),
                |operand| names_no_place(ctx, operand),
            )
        }
        // Whether `origin` names storage of an origin binder: the binder, a
        // projection below it, or a mutability cast of either. The
        // receiver's own origin is read at its place instead.
        fn names_binder(ctx: &Context, origin: ParamKey) -> bool {
            let root = root_and_path(ctx, origin).0;
            named_parameter(ctx, root).is_some()
                || (root.cast_operand(ctx)).is_some_and(|operand| names_binder(ctx, operand))
        }
        let is_abstract = |origin: &ParamKey| names_no_place(self.ctx, *origin);
        let binder_rooted = |origin: &ParamKey| names_binder(self.ctx, *origin);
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
                .map(|reference| reference.origin.uncast(self.ctx))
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
                .map(|reference| reference.origin.uncast(self.ctx))
                .filter(is_abstract)
                .or_else(|| {
                    let object = self.returned_reference_parameter_origin(object)?;
                    let place = self.clause_binders_in_body(object);
                    let field = [PayloadSeg::Field(field.clone())];
                    Some(match place_owner(self.ctx, place.uncast(self.ctx)) {
                        Some(_) => super::project_origin(self.ctx, place, &field),
                        None => object,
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
                    .map(|reference| reference.origin.uncast(self.ctx))
                    .filter(binder_rooted)
                    .or_else(|| {
                        self.self_rooted_result_origin(object, &getter?.target)
                            .filter(is_abstract)
                    })
                    .or_else(|| self.returned_reference_parameter_origin(object))
            }
            ExprKind::Identifier(_) => self
                .infer_reference_value(expr)
                .map(|reference| reference.origin.uncast(self.ctx))
                .filter(is_abstract),
            // A delegated ref-returning call: the returned handle stays within
            // the callee's declared return region. The call-site record may
            // already carry the abstract origin; otherwise re-instantiate the
            // callee's contract against the receiver's checked struct type
            // arguments (the loan-oriented record concretizes to the receiver
            // place, which is the wrong identity for the return contract).
            ExprKind::MethodCall { object, method, .. } => {
                let recorded = self.recorded_reference(expr);
                if let Some(origin) = recorded
                    .map(|reference| reference.origin.uncast(self.ctx))
                    .filter(is_abstract)
                {
                    return Some(origin);
                }
                let inferred = self.infer(object).ok()?;
                let applied = inferred.non_pointer_struct(self.ctx)?;
                let info = self.structs.get(self.ctx, applied.symbol.as_str())?;
                let signature = info
                    .methods
                    .get(method)?
                    .iter()
                    .find(|signature| signature.returns_reference)?;
                let references = signature.references_at(self.ctx, &info.params, &applied.args);
                // The callee's `self` is the receiver, not the enclosing
                // method's `self`: a self-rooted contract
                // (`ref[origin_of(self)._get_owned_interior["element"]]`)
                // stays within the receiver's own region. Only a receiver that
                // itself carries an abstract origin resolves abstractly; a
                // concrete receiver place leaves the call's concrete record
                // to the caller's `reference_actual`.
                if references.result_is_self_rooted(self.ctx) {
                    let receiver = self.returned_reference_parameter_origin(object)?;
                    return (references.result_at(self.ctx, receiver)).filter(is_abstract);
                }
                let declared = references.receiver_result(self.ctx)?;
                let mut origin = instantiate_bound_origin(
                    self.ctx,
                    declared.origin.uncast(self.ctx),
                    &info.instance_origin_bindings(self.ctx, &applied.args),
                );
                // Origin arguments erase from struct type identity, so the
                // callee's origin binder usually stays symbolic in its own
                // namespace; remap it through the field application's
                // recorded binder correspondences, then fall back to the
                // unambiguous single-binder case the signature resolver uses
                // for any binder the record leaves unmapped (the same
                // map-then-fallback chain as `map_delegated_origin`).
                let map = self
                    .delegated_receiver_binder_map(object)
                    .unwrap_or_default();
                let unmapped = std::cell::Cell::new(false);
                origin = super::origins::substitute_origin_params(self.ctx, origin, &|id| {
                    let mapped = map
                        .iter()
                        .find(|(callee, _)| *callee == id)
                        .map(|(_, enclosing)| *enclosing);
                    if mapped.is_none() {
                        unmapped.set(true);
                    }
                    mapped
                });
                if unmapped.get() {
                    let callee_binders = single_origins(self.ctx, &info.params).len();
                    let enclosing = single_origins(self.ctx, &self.enclosing_params);
                    if let ([binder], 1) = (enclosing.as_slice(), callee_binders) {
                        origin =
                            super::origins::substitute_origin_params(self.ctx, origin, &|_| {
                                Some(*binder)
                            });
                    } else if !receiver_rooted_at_self(object) {
                        // A parameter-rooted delegation nothing can name
                        // resolves to the carrier itself (the signature
                        // resolver's `receiver_fallback`): the concrete
                        // returned origin is the carrier's place.
                        return self.origin_place(object).ok();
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
        receiver: Option<OwnerId>,
    ) -> Option<ParamKey> {
        fn designates_storage(ctx: &Context, origin: ParamKey) -> bool {
            if let Some(members) = origin.union_members(ctx) {
                return (members.iter()).all(|member| designates_storage(ctx, *member));
            }
            origin.cast_operand(ctx).map_or_else(
                || origin.is_empty_union(ctx) || place_owner(ctx, origin).is_some(),
                |operand| designates_storage(ctx, operand),
            )
        }
        if let Some(spelled) = self.spelled_construction(expr) {
            return self.returned_pointer_subscript_origin(&spelled, receiver);
        }
        let origin = self
            .pointer_subscript_reference(expr)?
            .origin
            .uncast(self.ctx);
        let origin = receiver.map_or(origin, |root| {
            rebase_self_origin(self.ctx, origin, self.owner_place(root))
        });
        designates_storage(self.ctx, origin).then_some(origin)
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
    ) -> Option<RefType> {
        let ctx = &*self.ctx;
        let reference = litref.dyn_cast::<RefType>(ctx)?.clone();
        let held = reference.origin;
        let parts = (held.uncast(ctx), held.mutability(ctx)?);
        let (named, own) = &parts;
        let binder = binder_projection(ctx, *named);
        let mutability = match (self.pointer_write_capability(operand, &parts), &binder) {
            (Some(mutable), _) => OriginMutSlot::Known(mutable),
            (None, Some(_)) => named.solved_mutability(ctx).unwrap_or_else(|| own.clone()),
            (None, None) => OriginMutSlot::Known(false),
        };
        let origin = match (static_mutability(ctx, *named), binder) {
            (Some(mutable), _) if is_untracked(ctx, *named) => untracked(ctx, mutable),
            _ if is_static_storage(ctx, *named) => *named,
            (_, Some(_)) => *named,
            _ => origin_at_receiver(ctx, held, self.receiver_origin())
                .unwrap_or_else(|| self.receiver_symbol()),
        };
        Some(self.reference_lent(reference, origin, mutability))
    }

    /// Resolve any abstract struct origin parameters in a method-returned
    /// reference's origin to the receiver's concrete stored origin arguments. A
    /// method returning `ref[o] T` for a struct origin parameter `o` yields the
    /// abstract binder `o`; the loan machinery only tracks concrete places,
    /// so this maps `o` back to the origin the receiver's `ref[o]` (or origin-bearing
    /// `Pointer[..., o]`) field borrows — recorded when the aggregate was
    /// constructed — mirroring what `reference_actual` does for a directly-read
    /// reference field. Without it a returned reference records no loan on its
    /// ultimate source, so the source is dropped while the reference is still live.
    /// The receiver's declared struct is its nominal one, so a pointer
    /// receiver binds `Pointer`'s own `origin` to its origin argument.
    pub(in crate::checker) fn resolve_receiver_origin_arguments(
        &self,
        origin: ParamKey,
        object: &Expr,
    ) -> ParamKey {
        let Ok(inferred) = self.infer(object) else {
            return origin;
        };
        let Some(applied) = self.nominal_struct(inferred) else {
            return origin;
        };
        let Some(info) = self.structs.get(self.ctx, applied.symbol.as_str()) else {
            return origin;
        };
        // The receiver type's own origin tail binds the struct's binders
        // directly: a constructed value names the place it borrows, and a
        // receiver typed by the enclosing struct's binder (`self.src` of type
        // `Span[T, Self.origin]`) names that binder. An unbound slot,
        // or a call result's not-yet-resolved `origin_of(self)`, falls back to
        // the aggregate's construction-time facts.
        let tail = info.instance_origin_bindings(self.ctx, &applied.args);
        let field_origins = self.aggregate_field_origins(object);
        let flat = self.aggregate_origins(object);
        // The concrete origin(s) the receiver's field carrying origin parameter
        // `id` borrows, from the aggregate's construction-time bindings (falling
        // back to the flat receiver origins for a single-origin-param struct).
        let concrete = |id: ParamRef| {
            if let Some(bound) = tail.get(&id)
                && !bound.isa::<UnknownAttr>(self.ctx)
                && !bound.isa::<SelfOriginAttr>(self.ctx)
            {
                return Some(*bound);
            }
            let mut retained = Vec::new();
            for (field, ty) in &info.fields {
                // A direct ref/pointer field names its binder in its checked
                // type; a struct-typed field's linkage survives only in the
                // recorded origin application (`var second: EntryCursor[Self.o2]`).
                let carries = field_carries_origin_param(self.ctx, *ty, &id)
                    || info
                        .field_origin_arguments
                        .get(field)
                        .is_some_and(|pairs| pairs.iter().any(|(_, enclosing)| *enclosing == id));
                if !carries {
                    continue;
                }
                let origins = field_origins
                    .get(field)
                    .filter(|origins| !origins.is_empty())
                    .cloned()
                    .unwrap_or_else(|| flat.clone());
                append_origins(self.ctx, &mut retained, origins);
            }
            let only = single_origins(self.ctx, &info.params);
            if retained.is_empty()
                && matches!(*only, [only] if origin_parameter(self.ctx, only) == Some(id))
            {
                retained.extend(flat.clone());
            }
            if retained.is_empty() {
                return None;
            }
            Some(union(self.ctx, retained))
        };
        substitute_origin_params(self.ctx, origin, &concrete)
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
    fn parameter_constant_reference(&self, expr: &Expr) -> Option<Result<RefType, TypeError>> {
        if !self.is_compile_time_value_read(expr) {
            return None;
        }
        let referent = match self.infer(expr) {
            Ok(referent) => referent,
            Err(error) => return Some(Err(error)),
        };
        self.is_materialized_parameter_read(expr).then(|| {
            let root = self.materialize_borrow_owner(expr, false)?;
            let origin = if self.comptime_positions.get() != 0 {
                static_at(self.ctx, false)
            } else {
                self.owner_place(root)
            };
            Ok(self.generic_reference(referent, origin, OriginMutSlot::Known(false)))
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
    fn compile_time_memory_reference(&self, expr: &Expr) -> Option<Result<RefType, TypeError>> {
        if self.comptime_positions.get() == 0 || !self.is_compile_time_value_read(expr) {
            return None;
        }
        Some(self.infer(expr).map(|referent| {
            let origin = static_at(self.ctx, false);
            self.generic_reference(referent, origin, OriginMutSlot::Known(false))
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
        rvalue: OriginMutSlot,
    ) -> Result<RefType, TypeError> {
        if let Some(reference) = self.parameter_constant_reference(expr) {
            return reference;
        }
        match self.reference_actual(expr) {
            Err(TypeError::Unsupported(message))
                if message.contains("reference binding to a non-place expression") =>
            {
                let referent = self.infer(expr)?;
                let place = self.materialize_borrow_place(expr, lend_mutably)?;
                Ok(self.generic_reference(referent, place, rvalue))
            }
            Ok(reference)
                if place_owner(self.ctx, reference.origin.uncast(self.ctx))
                    .is_some_and(|owner| self.rvalue_slot(expr) == Some(owner)) =>
            {
                let origin = reference.origin.uncast(self.ctx);
                Ok(self.reference_lent(reference, origin, rvalue))
            }
            other => other,
        }
    }

    /// The hidden slot minted for the rvalue `expr` reads: the fresh
    /// temporary itself, or the root of a field chain over one (`V(1).xs`).
    /// Read from the minted-slot table, which a probe's rollback keeps, so a
    /// solve's reading and the committed one agree.
    fn rvalue_slot(&self, expr: &Expr) -> Option<OwnerId> {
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
    fn pointer_subscript_reference(&self, expr: &Expr) -> Option<RefType> {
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
    fn self_rooted_result_origin(&self, object: &Expr, target: &str) -> Option<ParamKey> {
        let inferred = self.infer(object).ok()?;
        let applied = inferred.non_pointer_struct(self.ctx)?;
        let name = applied.symbol.as_str();
        let (method, qualifier) = mojito_symbol::symbol::method_of_symbol(name, target)?;
        let info = self.structs.get(self.ctx, name)?;
        let signature = (info.methods.get(method)?.iter())
            .find(|signature| signature.overload.as_deref() == qualifier)?;
        let declared = signature.references_at(self.ctx, &info.params, &applied.args);
        if !declared.result_is_self_rooted(self.ctx) {
            return None;
        }
        let receiver = self.returned_reference_parameter_origin(object)?;
        declared.result_at(self.ctx, receiver)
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
        ty: AstType,
        path: &[usize],
        slot: &ParamRef,
        origin: ParamKey,
        mutability: Option<&OriginMutSlot>,
    ) -> AstType {
        let Some(applied) = ty.non_pointer_struct(self.ctx) else {
            return ty;
        };
        let name = applied.symbol.as_str();
        let Some(info) = self.structs.get(self.ctx, name) else {
            return ty;
        };
        let mut arguments = applied.args.clone();
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let whole = arguments.len() == params.params().len();
        if let Some((&step, rest)) = path.split_first() {
            let position = if whole {
                Some(step)
            } else {
                // An application that leaves out a binder spells its type
                // arguments in declared order.
                let nth = (params.params().iter().take(step))
                    .filter(|param| !param.is_value() && !param.is_origin())
                    .count();
                arguments
                    .iter()
                    .enumerate()
                    .filter(|(_, argument)| matches!(argument, PayloadTyArg::Ty(_)))
                    .nth(nth)
                    .map(|(position, _)| position)
            };
            let Some(PayloadTyArg::Ty(inner)) =
                position.and_then(|position| arguments.get_mut(position))
            else {
                return ty;
            };
            let bound = self.bind_result_origin_at(AstType(*inner), rest, slot, origin, mutability);
            *inner = bound.into();
            return self.applied(name, arguments);
        }
        let Some(position) = (params.origin_references()).position(|binder| binder == *slot) else {
            return ty;
        };
        if let Some(argument) = arguments
            .iter_mut()
            .filter(|argument| matches!(argument, PayloadTyArg::Origin(_)))
            .nth(position)
        {
            *argument = argument.with_origin(self.ctx, origin);
        }
        // A raw `_mlir_origin` binder holds the origin its sibling now does.
        params.place_raw_origins(&mut arguments);
        if whole
            && let Some(governing) = (params.declaring(&slot.id))
                .and_then(|origin| params.governing_mutability(self.ctx, origin))
            && let Some(index) =
                (params.params().iter()).position(|param| param.id() == governing.id())
            && is_open(self.ctx, &arguments[index])
        {
            let ty = governing.value_type(self.ctx);
            let value = self.origin_mutability_slot(ty, origin, mutability);
            arguments[index] = PayloadTyArg::value(self.ctx, value);
        }
        self.applied(name, arguments)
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
fn field_chain(expr: &Expr) -> (&Expr, Vec<PayloadSeg>) {
    let mut path = Vec::new();
    let mut root = expr;
    while let ExprKind::Member { object, field } = &root.kind {
        path.push(PayloadSeg::Field(field.clone()));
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
    ctx: &Context,
    origin: ParamKey,
    self_place: Option<ParamKey>,
) -> Option<ParamKey> {
    let (root, path) = root_and_path(ctx, origin.uncast(ctx));
    if root.isa::<SelfOriginAttr>(ctx) {
        Some(stepped(ctx, self_place?, path))
    } else if root.decl_ref(ctx).is_some() {
        None
    } else {
        loan_origin(ctx, origin)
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
            | ExprKind::IfExpr { .. }
            | ExprKind::Index { .. }
            | ExprKind::MultiIndex { .. }
    )
}

/// A reference bound to an expression that is no place and holds no
/// temporary.
fn non_place_reference() -> TypeError {
    TypeError::Unsupported("reference binding to a non-place expression".to_string())
}
