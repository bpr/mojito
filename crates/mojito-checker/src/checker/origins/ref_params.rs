//! Reference-parameter handles and loan-carrying type queries,
//! including capture origins.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::lit::origin::{
    OriginKey, PayloadSeg, PayloadTag, append_origins, binder_origin, loan_origin, mut_cast,
    origin_parameter, place_owner, place_parts,
};
use mojito_dialect::lit::signature::{PayloadCapture, PayloadEnvironment};
use mojito_dialect::lit::types::{OriginType, RefType};
use mojito_dialect::types::PayloadAddressSpace;

impl Checker<'_> {
    /// Record the `ref` parameter `name`'s reference: at its own place, as
    /// mutable as the place is.
    ///
    /// `binder`: the enclosing struct's origin binder the parameter's clause
    /// names (`ref[Self.o] xs`), when it names one — see
    /// [`Checker::reference_parameter_clause_binder`].
    pub(in crate::checker) fn register_reference_parameter(
        &mut self,
        name: &str,
        referent: AstType,
        binder: Option<OriginKey>,
    ) {
        let Some(scope) = self.binding_scope(name) else {
            return;
        };
        let Some(owner) = self.lookup_owner(name) else {
            return;
        };
        if let Some(binder) = binder {
            self.register_reference_clause_binder(name, binder);
        }
        let origin = self.owner_place(owner);
        self.reference_parameter_scopes[scope].insert(
            name.to_string(),
            RefType {
                referent: referent.0,
                origin,
                address_space: PayloadAddressSpace::Known(0),
            },
        );
    }

    /// Record `binder`, the origin binder the `ref` binding `name`'s clause
    /// names alone ([`Self::reference_parameter_clause_binder`]), as the
    /// binding's origin inside the body.
    pub(in crate::checker) fn register_reference_clause_binder(
        &mut self,
        name: &str,
        binder: OriginKey,
    ) {
        if let Some(owner) = self.lookup_owner(name) {
            self.reference_parameter_binders.insert(owner, binder);
        }
    }

    /// Record the address space the `ref` parameter `name`'s clause names
    /// on its handle, and the mutability of the one origin binder the clause
    /// names alone ([`Self::register_reference_clause_binder`]) when that
    /// binder's `mut` is open (`ref[o]` over `o: Origin[mut=m]`), the
    /// implicit `x_is_origin` of a bare `ref` among them. A reference
    /// reached through it carries the binder
    /// ([`Checker::reference_actual`]), which reads `m`.
    pub(in crate::checker) fn register_reference_binder(
        &mut self,
        name: &str,
        convention: Option<ArgConvention>,
        origin: Option<&[Expr]>,
    ) {
        if convention != Some(ArgConvention::Ref) {
            return;
        }
        let address_space = origin
            .and_then(|spec| split_ref_clause(self.ctx, spec, &self.enclosing_params, self).ok())
            .map_or(PayloadAddressSpace::GENERIC, |(_, space)| space);
        if address_space != PayloadAddressSpace::GENERIC
            && let Some(handle) = self
                .binding_scope(name)
                .and_then(|scope| self.reference_parameter_scopes[scope].get_mut(name))
        {
            handle.address_space = address_space;
        }
        let Some(binder) = self
            .lookup_reference_parameter_binder(name)
            .and_then(|binder| binder.mutability(self.ctx))
            .filter(|mutability| mutability.reads_binder(self.ctx))
        else {
            return;
        };
        if let Some(handle) = self
            .binding_scope(name)
            .and_then(|scope| self.reference_parameter_scopes[scope].get_mut(name))
            && handle.origin.mutability(self.ctx) == Some(OriginMutSlot::Known(false))
        {
            handle.origin = mut_cast(self.ctx, handle.origin, binder);
        }
    }

    /// The mutability of a reference rooted at `owner`: mutable over
    /// writable storage, the mutability of the origin binder a `ref`
    /// parameter's clause names ([`Self::register_reference_clause_binder`]),
    /// immutable otherwise.
    pub(in crate::checker) fn owner_reference_mutability(&self, owner: OwnerId) -> OriginMutSlot {
        if self.owner_is_mutable(owner) {
            return OriginMutSlot::Known(true);
        }
        self.reference_parameter_binders
            .get(&owner)
            .and_then(|binder| binder.mutability(self.ctx))
            .unwrap_or(OriginMutSlot::Known(false))
    }

    /// Whether a body writes through its parameter `param`, whose `ref`
    /// type is `clause` when it is a regular `ref` one: the convention
    /// grants it, or the reference, or the origin binder a `ref`
    /// collector's clause names, is mutable.
    pub(in crate::checker) fn parameter_binding_is_writable(
        &self,
        param: &FnParam,
        clause: Option<&RefType>,
    ) -> bool {
        parameter_is_writable(&param.convention)
            || param.convention == Some(ArgConvention::Ref)
                && match clause {
                    Some(clause) => clause.is_mutable(self.ctx),
                    None => (self.reference_parameter_clause_binder(param.origin.as_deref()))
                        .is_some_and(|binder| {
                            binder.mutability(self.ctx) == Some(OriginMutSlot::Known(true))
                        }),
                }
    }

    /// The origin binder a `ref` parameter's clause names alone
    /// (`ref[Self.o] xs`, `ref[o] self`), with its declared `mut`: the
    /// enclosing struct's or the signature's own. Inside the body the
    /// binding's origin is that binder, as upstream's `ref[o] x` types `x`
    /// as `!lit.ref<T, o>` and `origin_of(x)` is `o`. `None` for an
    /// inferred clause or any other spelling.
    pub(in crate::checker) fn reference_parameter_clause_binder(
        &self,
        origin: Option<&[Expr]>,
    ) -> Option<OriginKey> {
        let origins = clause_origins(self.ctx, origin, &self.enclosing_params)?;
        let [expression] = &*origins else {
            return None;
        };
        let name = origin_binder_name(expression)?;
        let (position, _) = origin_named(self.ctx, &self.enclosing_params, name)?;
        let enclosing = self.enclosing_params.generator(self.ctx);
        let enclosing = DeclaredParams::new(self.ctx, &enclosing);
        let param = enclosing.params().get(position)?;
        let mutability = self.declared_origin_mutability(param)?;
        let ty = OriginType::get(self.ctx, mutability).into();
        Some(binder_origin(self.ctx, &param.origin_reference()?, ty))
    }

    /// The binder recorded for a `ref` parameter binding, by name.
    pub(in crate::checker) fn lookup_reference_parameter_binder(
        &self,
        name: &str,
    ) -> Option<OriginKey> {
        let owner = self.lookup_owner(name)?;
        self.reference_parameter_binders.get(&owner).copied()
    }

    /// The clause binder of the `ref[o]` binding `place` names, directly or
    /// through a local `ref` rebinding of the whole binding (`ref source =
    /// self`), whose `!lit.ref<T, o>` keeps `o`. A field below one
    /// (`self.x`) is not `o`: upstream's `origin_of(self.x)` is the field
    /// projection `o.x`. In a signature, which binds no place, a `ref[o]`
    /// argument reads `o` ([`Self::signature_argument_binder`]); a field
    /// below it is the argument slot's projection, which each call binds to
    /// its argument's place, since an `Origin::Param` carries no field path
    /// (R1213).
    pub(in crate::checker) fn clause_bound_place(&self, place: &Expr) -> Option<OriginKey> {
        if let Some(binder) = crate::checker::places::place_path(place)
            .filter(|(_, path)| path.is_empty())
            .and_then(|(root, _)| self.signature_argument_binder(root))
        {
            return Some(binder);
        }
        match &place.kind {
            ExprKind::Identifier(name) => {
                self.lookup_reference_parameter_binder(name).or_else(|| {
                    match self
                        .ref_binding(name)?
                        .origin
                        .uncast(self.ctx)
                        .get(self.ctx)
                    {
                        OriginPayload::Local(owner) => {
                            self.reference_parameter_binders.get(&OwnerId(*owner))
                        }
                        OriginPayload::SelfRef => self
                            .lookup_owner("self")
                            .and_then(|owner| self.reference_parameter_binders.get(&owner)),
                        _ => None,
                    }
                    .copied()
                })
            }
            _ => None,
        }
    }

    /// The mutability of the method receiver `place` names whole, when the
    /// body borrows it (`imm`, `mut`, or a bare `ref` `self`): upstream
    /// types that argument `!lit.ref<Self, self_is_origin>`, so its address
    /// is at `Origin::SelfParam`, the origin `origin_of(self)` names in the
    /// signature, as a `ref[o]` binding's is at `o`
    /// ([`Self::clause_bound_place`]). A body nested in the method has no
    /// receiver of its own, so its `self` is the captured place.
    pub(in crate::checker) fn lent_receiver(&self, place: &Expr) -> Option<OriginMutSlot> {
        if !self.self_lent || !matches!(&place.kind, ExprKind::Identifier(name) if name == "self") {
            return None;
        }
        let owner = self.lookup_owner("self")?;
        let receiver = self
            .transfer_frames
            .borrow()
            .last()
            .and_then(|frame| frame.self_owner);
        (receiver == Some(owner)).then(|| self.owner_reference_mutability(owner))
    }

    /// `origin` with the clause binder of each `ref[o]` parameter among
    /// `owners` read at that parameter's place: inside the body the binding's
    /// origin is `o` ([`Self::register_reference_clause_binder`]), the one
    /// origin a return contract names by the parameter (`ref[self]`).
    pub(in crate::checker) fn clause_binders_at_parameters(
        &self,
        origin: OriginKey,
        owners: impl IntoIterator<Item = OwnerId>,
    ) -> OriginKey {
        let places: HashMap<_, _> = owners
            .into_iter()
            .filter_map(|root| {
                let binder = self.reference_parameter_binders.get(&root)?;
                Some((origin_parameter(self.ctx, *binder)?, self.owner_place(root)))
            })
            .collect();
        super::substitute_origin_params(self.ctx, origin, &|id| places.get(&id).copied())
    }

    /// `origin` with the clause binder of each of the enclosing body's
    /// parameters and receiver read at its place
    /// ([`Self::clause_binders_at_parameters`]), so a body place
    /// (`b.items`) meets the binder (`origin_of(b)`) it projects.
    pub(in crate::checker) fn clause_binders_in_body(&self, origin: OriginKey) -> OriginKey {
        let owners: Vec<_> = self
            .transfer_frames
            .borrow()
            .last()
            .map_or_default(|frame| {
                frame
                    .param_owners
                    .iter()
                    .copied()
                    .chain(frame.self_owner)
                    .collect()
            });
        self.clause_binders_at_parameters(origin, owners)
    }

    pub(in crate::checker) fn lookup_reference_parameter(&self, name: &str) -> Option<RefType> {
        self.reference_parameter_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    pub(in crate::checker) fn type_contains_reference(&self, ty: AstType) -> bool {
        self.type_storage_contains(ty, false)
    }

    /// Whether storage of this type carries owner loans: reference-valued
    /// leaves, or pointers whose provenance designates checked storage.
    pub(in crate::checker) fn type_carries_loans(&self, ty: AstType) -> bool {
        self.type_storage_contains(ty, true)
    }

    /// Whether a type MAY carry loans once populated: it carries loans
    /// already, or it contains an abstract type parameter, which may be
    /// instantiated with a loan-carrying type. Origin bookkeeping stays
    /// conservative for such storage so generic bodies record transfer
    /// effects.
    pub(in crate::checker) fn type_may_carry_loans(&self, ty: AstType) -> bool {
        // A struct's fields, at the application's arguments, may hold
        // a type parameter the arguments leave open.
        self.type_carries_loans(ty)
            || contains_type_parameter(self.ctx, ty)
            || (self.declared_field_types(ty).into_iter())
                .any(|field| contains_type_parameter(self.ctx, field))
    }

    /// The origins a value of `ty` holds loans on, and how a use of it may
    /// access them. A struct contributes its fields at its arguments.
    pub(in crate::checker) fn capture_origins_in_type(&self, ty: AstType) -> Vec<PayloadCapture> {
        fn collect(
            checker: &Checker,
            ty: AstType,
            seen: &mut HashSet<TypeHandle>,
            out: &mut Vec<PayloadCapture>,
        ) {
            let ctx = checker.ctx;
            if let Some(reference) = ty.dyn_cast::<RefType>(ctx) {
                out.push(PayloadCapture::read(reference.origin.uncast(ctx)));
            } else if let Some(reference) = ty.pointer_lit_ref(ctx) {
                out.extend(
                    loan_origin(ctx, reference.origin.uncast(ctx)).map(PayloadCapture::read),
                );
                collect(checker, AstType(reference.referent), seen, out);
            } else if let Some(captures) = environment_captures(ctx, ty) {
                out.extend(captures);
            } else if seen.insert(ty.0) {
                let parts = held_values(ctx, ty).unwrap_or_else(|| checker.field_types(ty));
                for part in parts {
                    collect(checker, part, seen, out);
                }
                seen.remove(&ty.0);
            }
        }

        let mut origins = Vec::new();
        collect(self, ty, &mut HashSet::new(), &mut origins);
        PayloadCapture::canonical(self.ctx, origins)
    }

    pub(in crate::checker) fn checked_capture(
        &self,
        name: &str,
        binding: OwnerId,
        ty: AstType,
        kind: mojito_ast::ast::CaptureKind,
    ) -> mojito_checked::checked::CheckedCapture {
        // A `ref` capture takes the captured binding's mutability, as
        // upstream's `ref` convention takes its origin's.
        let kind = match kind {
            mojito_ast::ast::CaptureKind::Ref if !self.is_binding_mutable(name) => {
                mojito_ast::ast::CaptureKind::Imm
            }
            kind => kind,
        };
        let mut origins = self.capture_origins_in_type(ty);
        let place = self.owner_place(binding);
        match kind {
            mojito_ast::ast::CaptureKind::Imm => origins.push(PayloadCapture::read(place)),
            mojito_ast::ast::CaptureKind::Mut | mojito_ast::ast::CaptureKind::Ref => {
                origins.push(PayloadCapture::write(place));
            }
            mojito_ast::ast::CaptureKind::Copy | mojito_ast::ast::CaptureKind::Move => {}
        }
        let origins = PayloadCapture::canonical(self.ctx, origins);
        mojito_checked::checked::CheckedCapture {
            name: name.to_string(),
            binding,
            ty,
            kind,
            origins,
            binds_reference: self.owner_binds_reference(binding),
        }
    }

    pub(in crate::checker) fn type_storage_contains(
        &self,
        ty: AstType,
        pointer_loans: bool,
    ) -> bool {
        fn contains(
            checker: &Checker,
            ty: AstType,
            pointer_loans: bool,
            seen: &mut HashSet<TypeHandle>,
        ) -> bool {
            let ctx = checker.ctx;
            if ty.isa::<RefType>(ctx) {
                return true;
            }
            if let Some(reference) = ty.pointer_lit_ref(ctx) {
                return (pointer_loans && loan_origin(ctx, reference.origin.uncast(ctx)).is_some())
                    || contains(checker, AstType(reference.referent), pointer_loans, seen);
            }
            if let Some(captures) = environment_captures(ctx, ty) {
                return captures.iter().any(|capture| {
                    place_owner(ctx, capture.origin).is_some()
                        || matches!(capture.origin.get(ctx), OriginPayload::Binder(_))
                });
            }
            if !seen.insert(ty.0) {
                return false;
            }
            let parts = held_values(ctx, ty).unwrap_or_else(|| checker.declared_field_types(ty));
            let held = (parts.into_iter()).any(|part| contains(checker, part, pointer_loans, seen));
            seen.remove(&ty.0);
            held
        }
        contains(self, ty, pointer_loans, &mut HashSet::new())
    }

    /// Whether a value of `ty` holds a pointer of an unsafe-any origin.
    pub(in crate::checker) fn type_contains_unsafe_any_pointer(&self, ty: AstType) -> bool {
        let ctx = self.ctx;
        if let Some(reference) = ty.pointer_lit_ref(ctx) {
            return matches!(reference.origin.uncast(ctx).get(ctx), OriginPayload::Any)
                || self.type_contains_unsafe_any_pointer(AstType(reference.referent));
        }
        (held_values(ctx, ty).into_iter().flatten())
            .any(|part| self.type_contains_unsafe_any_pointer(part))
    }

    /// Origins retained by a value expression. This follows only value flow;
    /// ordinary arithmetic and reads cannot invent a stored reference handle.
    pub(in crate::checker) fn aggregate_origins(&self, expression: &Expr) -> Vec<OriginKey> {
        let append_unique = |into: &mut Vec<OriginKey>, values: Vec<OriginKey>| {
            append_origins(self.ctx, into, values);
        };

        // A construction spelled through a type alias (`StringSlice(s)`)
        // carries what the construction it spells carries.
        if let Some(construction) = self.spelled_construction(expression) {
            return self.aggregate_origins(&construction);
        }
        if let Some(origins) = self.conversion_borrow_origins(expression) {
            return origins;
        }

        match &expression.kind {
            ExprKind::Identifier(name) => {
                let aggregate = self.lookup_aggregate_origins(name);
                if !aggregate.is_empty() {
                    return aggregate;
                }
                if let Some(reference) = self.ref_binding(name) {
                    return vec![reference.origin.uncast(self.ctx)];
                }
                match self.lookup(name) {
                    Some(ty) if let Some(reference) = ty.pointer_or_lit_ref(self.ctx) => {
                        loan_origin(self.ctx, reference.origin.uncast(self.ctx))
                            .into_iter()
                            .collect()
                    }
                    Some(ty) if ty.callable(self.ctx).is_some() || self.is_callable_struct(ty) => {
                        self.capture_origins_in_type(ty)
                            .into_iter()
                            .map(|capture| capture.origin)
                            .collect()
                    }
                    _ => self
                        .lookup_reference_parameter(name)
                        .map_or_default(|reference| vec![reference.origin.uncast(self.ctx)]),
                }
            }
            ExprKind::Member { object, field } => {
                if let Some(origins) = self.aggregate_field_origins(object).get(field) {
                    return origins.clone();
                }
                let aggregate = self.aggregate_origins(object);
                if aggregate.is_empty() {
                    self.infer_reference_value(expression)
                        .map(|reference| reference.origin.uncast(self.ctx))
                        .into_iter()
                        .collect()
                } else {
                    aggregate
                }
            }
            ExprKind::Transfer(inner) | ExprKind::Named { value: inner, .. } => {
                self.aggregate_origins(inner)
            }
            ExprKind::ListLit(values) | ExprKind::TupleLit(values) => {
                let mut result = Vec::new();
                for value in values {
                    append_unique(&mut result, self.aggregate_origins(value));
                }
                result
            }
            ExprKind::IfExpr {
                then_branch,
                else_branch,
                ..
            } => {
                let mut result = self.aggregate_origins(then_branch);
                append_unique(&mut result, self.aggregate_origins(else_branch));
                result
            }
            ExprKind::Call {
                name, args, kwargs, ..
            } => {
                // A view-returning call carries exactly the origins its
                // return contract bound to the call's places.
                if let Some(bound) = self.call_result_bound_origins(expression) {
                    return bound;
                }
                // A checked `__get_mvalue_as_litref(place)` retains exactly
                // its source place; the checker recorded the decision when it
                // typed the call, so a shadowed name cannot match here.
                if matches!(
                    self.address_op(&expression.source_span()),
                    Some(mojito_checked::checked::AddressOp::MvalueAsLitRef { .. })
                ) && let Some(argument) = args.first()
                    && let Ok(origin) = self.place_origin(argument)
                {
                    return vec![origin];
                }
                if let Some(origins) = self.pointer_result_origins(expression) {
                    return origins;
                }
                let mut result = Vec::new();
                if let Some(info) = self.structs.get(name) {
                    if info.fieldwise_init {
                        for argument in args.iter().take(info.fields.len()) {
                            append_unique(&mut result, self.aggregate_origins(argument));
                        }
                    } else if let Some(signatures) = info.methods.get("__init__") {
                        // Slot the call against the constructor the check
                        // selected (`StaticString(lit)` takes its
                        // `StringLiteral` by value, not `String`'s `ref`
                        // slot), else the first whose parameter shape
                        // accepts it (positional and keyword arguments alike
                        // — `Span(unsafe_ptr=…, length=…)`), so a `ref` slot
                        // contributes its reference origin and every other
                        // slot its value's aggregate origins.
                        let keyword_names: Vec<&str> =
                            kwargs.iter().map(|kw| kw.name.as_str()).collect();
                        let selected = self
                            .fact(&expression.source_span(), |facts| {
                                facts.overload_target.as_ref()
                            })
                            .and_then(|target| {
                                let instance = self.self_instance_ty(name);
                                signatures.iter().find(|signature| {
                                    super::super::overload_support::selected_method_symbol(
                                        self.ctx, name, "__init__", signature, instance,
                                    ) == target
                                })
                            });
                        for signature in selected.into_iter().chain(signatures) {
                            let Ok(matched) = mojito_ast::call::match_call_slots(
                                &signature.names,
                                &signature.required,
                                signature.positional_only,
                                signature.keyword_only,
                                args.len(),
                                &keyword_names,
                                mojito_ast::call::CallVariadics {
                                    positional: signature.variadic.is_some(),
                                    keyword: signature.kw_variadic.is_some(),
                                },
                            ) else {
                                continue;
                            };
                            if !matched.keyword_overflow.is_empty() {
                                continue;
                            }
                            for (index, slot) in matched.slots.iter().enumerate() {
                                let argument = match slot {
                                    mojito_ast::call::ArgSlot::Positional(position) => {
                                        &args[*position]
                                    }
                                    mojito_ast::call::ArgSlot::Keyword(position) => {
                                        &kwargs[*position].value
                                    }
                                    mojito_ast::call::ArgSlot::Default => continue,
                                };
                                if signature.ref_clause(self.ctx, index).is_some() {
                                    if let Ok(lent) = self.argument_reference_actual(argument) {
                                        append_unique(
                                            &mut result,
                                            vec![lent.origin.uncast(self.ctx)],
                                        );
                                    }
                                } else {
                                    append_unique(
                                        &mut result,
                                        self.carried_argument_origins(argument),
                                    );
                                }
                            }
                            for position in &matched.positional_overflow {
                                append_unique(
                                    &mut result,
                                    self.aggregate_origins(&args[*position]),
                                );
                            }
                            break;
                        }
                    }
                }
                if result.is_empty() {
                    for argument in args {
                        append_unique(&mut result, self.aggregate_origins(argument));
                    }
                    for argument in kwargs {
                        append_unique(&mut result, self.aggregate_origins(&argument.value));
                    }
                }
                result
            }
            // A view-typed slice result (a Span sub-slice or a StringSpan
            // keyword slice) inherits its receiver's carried origins.
            ExprKind::Index { object, index } if index.is_slice_literal() => {
                self.view_result_origins(expression, object)
            }
            ExprKind::MultiIndex { object, .. } => self.view_result_origins(expression, object),
            ExprKind::Invoke { args, kwargs, .. } | ExprKind::MethodCall { args, kwargs, .. } => {
                // A view-returning call carries exactly the origins its
                // return contract bound to the call's places.
                if let Some(bound) = self.call_result_bound_origins(expression) {
                    return bound;
                }
                // A declared member's pointer result (a cast or an offset)
                // carries exactly the origin its checked type names.
                if let Some(origins) = self.pointer_result_origins(expression) {
                    return origins;
                }
                // A method whose selected contract returns an origin-bearing
                // pointer (`xs.unsafe_ptr()`) carries that rebased origin.
                if let Some(contract) = self
                    .emitter
                    .borrow()
                    .get(&expression.source_span())
                    .and_then(|facts| facts.selected_call.as_deref())
                    && let Some(origin) = self.pointer_loan_origin(contract.result_ty)
                {
                    return vec![origin];
                }
                // The view result is read out before recursing into the
                // receiver, whose inference may record facts of its own.
                let view_result = self.has_fact(&expression.source_span(), |facts| {
                    facts.view_result.is_some()
                });
                let receiver_value = self.has_fact(&expression.source_span(), |facts| {
                    facts.receiver_value_result
                });
                // A value of the receiver's own type (`l[0].copy()`) names
                // the origins its receiver's value names, and no more.
                if receiver_value && let ExprKind::MethodCall { object, .. } = &expression.kind {
                    return self.aggregate_origins(object);
                }
                // A method returning a ref-field struct (a borrowing
                // view/iterator) carries its receiver's origins, exactly as a
                // view-typed slice result does, and a named or element
                // receiver place itself: the result must outlive a view
                // receiver, not only the storage the view borrows.
                if view_result && let ExprKind::MethodCall { object, .. } = &expression.kind {
                    let mut carried = self.aggregate_origins(object);
                    if matches!(
                        object.kind,
                        ExprKind::Identifier(_) | ExprKind::Member { .. } | ExprKind::Index { .. }
                    ) && let Ok(origin) = self.place_origin(object)
                    {
                        append_unique(&mut carried, vec![origin]);
                    }
                    return self.project_view_result_interior(expression, carried);
                }
                let mut result = Vec::new();
                for argument in args {
                    append_unique(&mut result, self.aggregate_origins(argument));
                }
                for argument in kwargs {
                    append_unique(&mut result, self.aggregate_origins(&argument.value));
                }
                result
            }
            _ => Vec::new(),
        }
    }

    /// The origins the view-typed subscript `expression` of `object`
    /// carries: its receiver's carried origins, or the receiver's place when
    /// it is itself the owner. None when the result is no view.
    fn view_result_origins(&self, expression: &Expr, object: &Expr) -> Vec<OriginKey> {
        if self.has_fact(&expression.source_span(), |facts| {
            facts.view_result.is_some()
        }) {
            let carried = self.aggregate_origins(object);
            if !carried.is_empty() {
                return self.project_view_result_interior(expression, carried);
            }
            if matches!(
                object.kind,
                ExprKind::Identifier(_) | ExprKind::Member { .. }
            ) && let Ok(origin) = self.place_origin(object)
            {
                return self.project_view_result_interior(expression, vec![origin]);
            }
        }
        Vec::new()
    }

    /// The origins a view-constructor implicit conversion's result carries,
    /// when `expression` is one.
    fn conversion_borrow_origins(&self, expression: &Expr) -> Option<Vec<OriginKey>> {
        // A view-constructor implicit conversion produces a value borrowing
        // its source place: the conversion result carries that origin exactly
        // like the explicit construction's `ref [origin]` argument does, so
        // escape and staleness checks see through the implicit spelling.
        if !self.has_fact(&expression.source_span(), |facts| {
            facts
                .implicit_conversion
                .as_ref()
                .is_some_and(|conversion| {
                    matches!(
                        conversion.source,
                        mojito_checked::checked::ConversionSource::Borrow { .. }
                    )
                })
        }) {
            return None;
        }
        // A constructor refining `out self` to an interior of its source
        // names what the result carries in its type.
        let interior = |origin: &OriginKey| {
            place_parts(self.ctx, *origin).is_some_and(|(_, path)| {
                path.iter()
                    .any(|segment| matches!(segment, PayloadSeg::Interior(_)))
            })
        };
        let named: Vec<OriginKey> = self
            .fact(&expression.source_span(), |facts| {
                facts.implicit_conversion.as_ref()
            })
            .and_then(|conversion| conversion.ty.dyn_cast::<StructType>(self.ctx))
            .map_or_default(|applied| {
                (applied.args.iter())
                    .filter_map(|argument| match argument {
                        PayloadTyArg::Origin { origin, .. } => Some(origin.uncast(self.ctx)),
                        _ => None,
                    })
                    .filter(interior)
                    .collect()
            });
        if !named.is_empty() {
            return Some(named);
        }
        if let Ok(origin) = self.place_origin(expression) {
            return Some(vec![origin]);
        }
        // A reference result lends the referent its origin names.
        if let Some(reference) = self.infer_reference_value(expression) {
            return Some(vec![reference.origin.uncast(self.ctx)]);
        }
        // A temporary source lends its materialized anonymous owner (a
        // frame-local slot), so the view cannot escape the frame.
        self.materialized_temporary_owner(expression)
            .map(|owner| vec![self.owner_place(owner)])
    }

    /// The origins a view-returning call's result carries when its return
    /// contract bound the returned struct's origin slots at this call
    /// (`call_result_origins`); `None` for a call that recorded nothing.
    pub(in crate::checker) fn call_result_bound_origins(
        &self,
        expression: &Expr,
    ) -> Option<Vec<OriginKey>> {
        let recorded = self.call_result_origins.borrow();
        let slots = recorded.get(&expression.source_span())?;
        let mut origins = Vec::new();
        let bound = (slots.iter()).map(|(_, origin, _)| origin.uncast(self.ctx));
        append_origins(self.ctx, &mut origins, bound);
        Some(origins)
    }

    /// Project a view-returning call's carried origins through the owned
    /// interior its declared return origin names (`s.rstrip()` carries
    /// `s.<bytes>`, not `s`). A call with no declared projection keeps them.
    pub(in crate::checker) fn project_view_result_interior(
        &self,
        call: &Expr,
        carried: Vec<OriginKey>,
    ) -> Vec<OriginKey> {
        let Some(tags) = self
            .view_result_interiors
            .borrow()
            .get(&call.source_span())
            .cloned()
        else {
            return carried;
        };
        let path: Vec<_> = tags
            .into_iter()
            .map(|tag| PayloadSeg::Interior(PayloadTag::Known(tag)))
            .collect();
        carried
            .into_iter()
            .map(|origin| super::project_origin(self.ctx, origin, &path))
            .collect()
    }

    /// The types of the fields of a value of the struct type `ty` at its
    /// arguments, each origin parameter bound among them. None for a pointer
    /// and for any other type.
    fn field_types(&self, ty: AstType) -> Vec<AstType> {
        ty.non_pointer_struct(self.ctx)
            .map_or_default(|applied| self.applied_fields(&applied.symbol, &applied.args))
    }

    /// [`Self::field_types`] with each origin parameter left as the struct
    /// declares it: a field over one can hold a loan, whichever origin the
    /// instance gives it.
    fn declared_field_types(&self, ty: AstType) -> Vec<AstType> {
        ty.non_pointer_struct(self.ctx).map_or_default(|applied| {
            let mut arguments = applied.args.clone();
            arguments.retain(|argument| !matches!(argument, PayloadTyArg::Origin { .. }));
            self.applied_fields(&applied.symbol, &arguments)
        })
    }

    /// The types of the fields of the struct `symbol` applied to `arguments`
    /// ([`DeclaredParams::application`]), each as declared where the arguments
    /// leave a parameter it names open.
    fn applied_fields(&self, symbol: &str, arguments: &[PayloadTyArg]) -> Vec<AstType> {
        let ctx = self.ctx;
        self.structs.get(symbol).map_or_default(|info| {
            let generator = info.params.generator(ctx);
            let application =
                DeclaredParams::new(ctx, &generator).application(ctx, symbol, arguments);
            (info.fields.iter())
                .map(|(_, field)| (application.rebound_type(ctx, field.0)).map_or(*field, AstType))
                .collect()
        })
    }

    /// The origins a call whose checked result is a pointer carries: its
    /// origin, as its type names it, and none for a `!kgen.pointer`. `None`
    /// for any other expression.
    fn pointer_result_origins(&self, expression: &Expr) -> Option<Vec<OriginKey>> {
        let ty = self.fact(&expression.source_span(), |facts| facts.ty.as_ref())?;
        if ty.kgen_pointee(self.ctx).is_some() {
            return Some(Vec::new());
        }
        ty.is_pointer(self.ctx)
            .then(|| self.pointer_loan_origin(ty).into_iter().collect())
    }

    /// The origin a use of a pointer of `ty` borrows.
    fn pointer_loan_origin(&self, ty: AstType) -> Option<OriginKey> {
        let pointer = ty.pointer_lit_ref(self.ctx)?;
        loan_origin(self.ctx, pointer.origin.uncast(self.ctx))
    }
}

/// The types of the values a container, a storage, a collector, or a
/// compile-time list holds. `None` for any other type.
fn held_values(ctx: &Context, ty: AstType) -> Option<Vec<AstType>> {
    ty.list_element(ctx)
        .or_else(|| ty.set_element(ctx))
        .map(|element| vec![element])
        .or_else(|| ty.dict_elements(ctx).map(|(key, value)| vec![key, value]))
        .or_else(|| ty.tuple_elements(ctx))
        .or_else(|| ty.held_parts(ctx))
}

/// What the function type `ty`'s concrete environment captures. `None` for a
/// function with no such environment, and for any other type.
fn environment_captures(ctx: &Context, ty: AstType) -> Option<Vec<PayloadCapture>> {
    match ty.callable(ctx)?.metadata.origins.environment {
        PayloadEnvironment::Capturing(captures) => Some(captures),
        PayloadEnvironment::Default | PayloadEnvironment::Thin => None,
    }
}

/// Whether a value of `ty` stores one of a type parameter, whatever origins
/// it names.
fn contains_type_parameter(ctx: &Context, ty: AstType) -> bool {
    ty.is_type_parameter(ctx)
        || ty.non_pointer_struct(ctx).is_some_and(|applied| {
            applied.args.iter().any(|argument| {
                matches!(argument, PayloadTyArg::Ty(argument)
                    if contains_type_parameter(ctx, AstType(*argument)))
            })
        })
        || ty
            .referent(ctx)
            .is_some_and(|referent| contains_type_parameter(ctx, referent))
        || ty.storage_elements(ctx).is_some_and(|elements| {
            elements
                .into_iter()
                .any(|element| contains_type_parameter(ctx, element))
        })
}
