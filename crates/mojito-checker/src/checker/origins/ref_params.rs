//! Reference-parameter handles and loan-carrying type queries,
//! including capture origins.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::lit::origin::uncast;
use mojito_dialect::lit::types::RefType;

impl Checker<'_> {
    /// `binder`: the enclosing struct's origin binder the parameter's clause
    /// names (`ref[Self.o] xs`), when it names one — see
    /// [`Checker::reference_parameter_struct_binder`].
    pub(in crate::checker) fn register_reference_parameter(
        &mut self,
        name: &str,
        referent: Ty,
        mutable: bool,
        binder: Option<(
            mojito_types::origin::OriginParamId,
            mojito_types::origin::Mutability,
        )>,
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
        self.reference_parameter_scopes[scope].insert(
            name.to_string(),
            mojito_types::origin::RefTy {
                referent,
                origin: mojito_types::origin::Origin::Place(mojito_types::origin::OriginPlace {
                    root: owner,
                    path: Vec::new(),
                }),
                mutability: if mutable {
                    mojito_types::origin::Mutability::Mutable
                } else {
                    mojito_types::origin::Mutability::Immutable
                },
                address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
            },
        );
    }

    /// Record `binder`, the origin binder the `ref` binding `name`'s clause
    /// names alone ([`Self::reference_parameter_clause_binder`]), as the
    /// binding's origin inside the body.
    pub(in crate::checker) fn register_reference_clause_binder(
        &mut self,
        name: &str,
        binder: (
            mojito_types::origin::OriginParamId,
            mojito_types::origin::Mutability,
        ),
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
            .and_then(|spec| split_ref_clause(spec, &self.enclosing_param_decls, self).ok())
            .map_or(
                mojito_types::types::AddressSpaceSlot::GENERIC,
                |(_, space)| space,
            );
        if !address_space.is_generic()
            && let Some(handle) = self
                .binding_scope(name)
                .and_then(|scope| self.reference_parameter_scopes[scope].get_mut(name))
        {
            handle.address_space = address_space;
        }
        let Some(binder) = self
            .lookup_reference_parameter_binder(name)
            .map(|(_, mutability)| mutability)
            .filter(|mutability| matches!(mutability, mojito_types::origin::Mutability::Param(_)))
        else {
            return;
        };
        if let Some(handle) = self
            .binding_scope(name)
            .and_then(|scope| self.reference_parameter_scopes[scope].get_mut(name))
            && handle.mutability == mojito_types::origin::Mutability::Immutable
        {
            handle.mutability = binder;
        }
    }

    /// The mutability of a reference rooted at `owner`: mutable over
    /// writable storage, the mutability of the origin binder a `ref`
    /// parameter's clause names ([`Self::register_reference_clause_binder`]),
    /// immutable otherwise.
    pub(in crate::checker) fn owner_reference_mutability(
        &self,
        owner: mojito_types::origin::OwnerId,
    ) -> mojito_types::origin::Mutability {
        if self.owner_is_mutable(owner) {
            return mojito_types::origin::Mutability::Mutable;
        }
        self.reference_parameter_binders.get(&owner).map_or(
            mojito_types::origin::Mutability::Immutable,
            |(_, mutability)| mutability.clone(),
        )
    }

    /// The enclosing struct's origin binder a `ref` parameter's clause names
    /// (`ref[Self.o] xs`), with its declared `mut`: the `origin` and `mut` arguments
    /// of the `Pointer[T, Self.o]` a field declares. `None` for a
    /// method-own binder, an inferred clause, or any other spelling.
    pub(in crate::checker) fn reference_parameter_struct_binder(
        &self,
        origin: Option<&[Expr]>,
    ) -> Option<(
        mojito_types::origin::OriginParamId,
        mojito_types::origin::Mutability,
    )> {
        let origins = clause_origins(origin, &self.enclosing_param_decls)?;
        let [expression] = &*origins else {
            return None;
        };
        let name = origin_binder_name(expression)?;
        let (_, id) = origin_decl(&self.enclosing_param_decls, name)?;
        if id.0 as usize >= self.enclosing_struct_type_params.get() {
            return None;
        }
        self.enclosing_origin_param(name).ok()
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
    ) -> Option<(
        mojito_types::origin::OriginParamId,
        mojito_types::origin::Mutability,
    )> {
        let origins = clause_origins(origin, &self.enclosing_param_decls)?;
        let [expression] = &*origins else {
            return None;
        };
        let name = origin_binder_name(expression)?;
        let (decl, id) = origin_decl(&self.enclosing_param_decls, name)?;
        Some((id, self.declared_origin_mutability(decl, id)?))
    }

    /// The binder recorded for a `ref` parameter binding, by name.
    pub(in crate::checker) fn lookup_reference_parameter_binder(
        &self,
        name: &str,
    ) -> Option<(
        mojito_types::origin::OriginParamId,
        mojito_types::origin::Mutability,
    )> {
        let owner = self.lookup_owner(name)?;
        self.reference_parameter_binders.get(&owner).cloned()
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
    pub(in crate::checker) fn clause_bound_place(
        &self,
        place: &Expr,
    ) -> Option<(
        mojito_types::origin::OriginParamId,
        mojito_types::origin::Mutability,
    )> {
        use mojito_types::origin::Origin;
        if let Some(binder) = crate::checker::places::place_path(place)
            .filter(|(_, path)| path.is_empty())
            .and_then(|(root, _)| self.signature_argument_binder(root))
        {
            return Some(binder);
        }
        match &place.kind {
            ExprKind::Identifier(name) => {
                self.lookup_reference_parameter_binder(name).or_else(|| {
                    match &self.lookup_ref_binding(name)?.origin {
                        Origin::Place(place) if place.path.is_empty() => {
                            self.reference_parameter_binders.get(&place.root)
                        }
                        Origin::SelfParam => self
                            .lookup_owner("self")
                            .and_then(|owner| self.reference_parameter_binders.get(&owner)),
                        _ => None,
                    }
                    .cloned()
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
    pub(in crate::checker) fn lent_receiver(
        &self,
        place: &Expr,
    ) -> Option<mojito_types::origin::Mutability> {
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
        origin: mojito_types::origin::Origin,
        owners: impl IntoIterator<Item = mojito_types::origin::OwnerId>,
    ) -> mojito_types::origin::Origin {
        use mojito_types::origin::{Origin, OriginPlace};
        let places: HashMap<_, _> = owners
            .into_iter()
            .filter_map(|root| {
                self.reference_parameter_binders.get(&root).map(|&(id, _)| {
                    (
                        id,
                        Origin::Place(OriginPlace {
                            root,
                            path: Vec::new(),
                        }),
                    )
                })
            })
            .collect();
        if places.is_empty() {
            return origin;
        }
        super::subst::substitute_origin_params(origin, &|id| places.get(&id).cloned())
    }

    /// `origin` with the clause binder of each of the enclosing body's
    /// parameters and receiver read at its place
    /// ([`Self::clause_binders_at_parameters`]), so a body place
    /// (`b.items`) meets the binder (`origin_of(b)`) it projects.
    pub(in crate::checker) fn clause_binders_in_body(
        &self,
        origin: mojito_types::origin::Origin,
    ) -> mojito_types::origin::Origin {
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

    pub(in crate::checker) fn lookup_reference_parameter(
        &self,
        name: &str,
    ) -> Option<mojito_types::origin::RefTy> {
        self.reference_parameter_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    pub(in crate::checker) fn type_contains_reference(&self, ty: &Ty) -> bool {
        self.type_storage_contains(ty, false)
    }

    /// Whether storage of this type carries owner loans: reference-valued
    /// leaves, or pointers whose provenance designates checked storage.
    pub(in crate::checker) fn type_carries_loans(&self, ty: &Ty) -> bool {
        self.type_storage_contains(ty, true)
    }

    /// Whether a type MAY carry loans once populated: it carries loans
    /// already, or it contains an abstract type parameter, which may be
    /// instantiated with a loan-carrying type. Origin bookkeeping stays
    /// conservative for such storage so generic bodies record transfer
    /// effects.
    pub(in crate::checker) fn type_may_carry_loans(&self, ty: &Ty) -> bool {
        let open = |ty: &Ty| contains_type_parameter(self.ctx, self.asked(ty));
        // A struct's fields, at the application's arguments, may hold
        // a type parameter the arguments leave open.
        self.type_carries_loans(ty)
            || open(ty)
            || ty
                .kind()
                .as_non_pointer_struct()
                .and_then(|(name, arguments)| self.structs.get(name).zip(Some(arguments)))
                .is_some_and(|(info, arguments)| {
                    let subst = field_arguments(&self.seam, info, arguments);
                    info.fields.iter().any(|(_, field)| {
                        contains_type_parameter(
                            self.ctx,
                            subst.rebound_type(self.ctx, field.handle()),
                        )
                    })
                })
    }

    /// The origins a value of `ty` holds loans on, and how a use of it may
    /// access them. A struct contributes its fields at its arguments, its
    /// origin parameters bound to its origin tail.
    pub(in crate::checker) fn capture_origins_in_type(
        &self,
        ty: &Ty,
    ) -> Vec<mojito_types::origin::CaptureOrigin> {
        use mojito_types::origin::{CaptureOrigin, CaptureOriginSet, Origin, OriginParamId};

        type Bindings = HashMap<OriginParamId, Origin>;

        fn bound(origin: Origin, origins: &Bindings) -> Origin {
            super::subst::substitute_origin_params(origin, &|id| origins.get(&id).cloned())
        }

        fn collect(checker: &Checker, ty: &Ty, origins: &Bindings, out: &mut Vec<CaptureOrigin>) {
            if let Some(element) = list_element(ty).or_else(|| set_element(ty)) {
                collect(checker, element, origins, out);
                return;
            }
            if let Some((key, value)) = dict_elements(ty) {
                collect(checker, key, origins, out);
                collect(checker, value, origins, out);
                return;
            }
            if let Some(elements) = tuple_elements(ty) {
                for element in elements {
                    collect(checker, element, origins, out);
                }
                return;
            }
            if let Some(reference) = checker.held_reference(ty) {
                out.push(CaptureOrigin::read(bound(reference.origin, origins)));
                return;
            }
            for part in checker.held_parts(ty) {
                collect(checker, &part, origins, out);
            }
            match ty.kind() {
                handle if let Some(reference) = handle.pointer_or_lit_ref() => {
                    if let Some(origin) = reference.origin.pointer_loan_origin() {
                        out.push(CaptureOrigin::read(bound(origin, origins)));
                    }
                    collect(checker, &reference.referent, origins, out);
                }
                struct_ty if let Some((name, arguments)) = struct_ty.as_non_pointer_struct() => {
                    let Some(info) = checker.structs.get(name) else {
                        return;
                    };
                    let subst = field_arguments(&checker.seam, info, arguments);
                    let own: Bindings = info
                        .instance_origin_bindings(arguments)
                        .into_iter()
                        .map(|(id, origin)| (id, bound(origin, origins)))
                        .collect();
                    for (_, field) in &info.fields {
                        collect(
                            checker,
                            &subst.rebound(&checker.seam, field.ty()),
                            &own,
                            out,
                        );
                    }
                }
                _ if let Some(CaptureOriginSet(captures)) =
                    ty.callable().and_then(|func| func.environment.captures()) =>
                {
                    out.extend(captures.iter().cloned());
                }
                _ => {}
            }
        }

        let mut origins = Vec::new();
        collect(self, ty, &HashMap::new(), &mut origins);
        CaptureOriginSet::concrete(origins).0
    }

    pub(in crate::checker) fn checked_capture(
        &self,
        name: &str,
        binding: mojito_types::origin::OwnerId,
        ty: Ty,
        kind: mojito_ast::ast::CaptureKind,
    ) -> mojito_checked::checked::CheckedCapture {
        use mojito_types::origin::{CaptureAccess, CaptureOrigin, Origin, OriginPlace};
        // A `ref` capture takes the captured binding's mutability, as
        // upstream's `ref` convention takes its origin's.
        let kind = match kind {
            mojito_ast::ast::CaptureKind::Ref if !self.is_binding_mutable(name) => {
                mojito_ast::ast::CaptureKind::Imm
            }
            kind => kind,
        };
        let mut origins = self.capture_origins_in_type(&ty);
        match kind {
            mojito_ast::ast::CaptureKind::Imm => origins.push(CaptureOrigin {
                origin: Origin::Place(OriginPlace {
                    root: binding,
                    path: Vec::new(),
                }),
                access: CaptureAccess::Read,
            }),
            mojito_ast::ast::CaptureKind::Mut | mojito_ast::ast::CaptureKind::Ref => {
                origins.push(CaptureOrigin {
                    origin: Origin::Place(OriginPlace {
                        root: binding,
                        path: Vec::new(),
                    }),
                    access: CaptureAccess::Write,
                });
            }
            mojito_ast::ast::CaptureKind::Copy | mojito_ast::ast::CaptureKind::Move => {}
        }
        let origins = mojito_types::origin::CaptureOriginSet::concrete(origins).0;
        mojito_checked::checked::CheckedCapture {
            name: name.to_string(),
            binding,
            ty,
            kind,
            origins,
            binds_reference: self.owner_binds_reference(binding),
        }
    }

    pub(in crate::checker) fn type_storage_contains(&self, ty: &Ty, pointer_loans: bool) -> bool {
        fn contains(
            checker: &Checker,
            ty: &Ty,
            pointer_loans: bool,
            seen: &mut HashSet<String>,
        ) -> bool {
            if let Some(element) = list_element(ty).or_else(|| set_element(ty)) {
                return contains(checker, element, pointer_loans, seen);
            }
            if let Some((key, value)) = dict_elements(ty) {
                return contains(checker, key, pointer_loans, seen)
                    || contains(checker, value, pointer_loans, seen);
            }
            if let Some(elements) = tuple_elements(ty) {
                return elements
                    .into_iter()
                    .any(|element| contains(checker, element, pointer_loans, seen));
            }
            if checker.asked(ty).isa::<RefType>(checker.ctx)
                || checker
                    .held_parts(ty)
                    .iter()
                    .any(|part| contains(checker, part, pointer_loans, seen))
            {
                return true;
            }
            match ty.kind() {
                handle if let Some(reference) = handle.pointer_or_lit_ref() => {
                    (pointer_loans && reference.origin.pointer_loan_origin().is_some())
                        || contains(checker, &reference.referent, pointer_loans, seen)
                }
                struct_ty if let Some((name, args)) = struct_ty.as_non_pointer_struct() => {
                    let key = ty.to_string();
                    if !seen.insert(key.clone()) {
                        return false;
                    }
                    let result = checker.structs.get(name).is_some_and(|info| {
                        let subst = field_arguments(&checker.seam, info, args);
                        info.fields.iter().any(|(_, field)| {
                            contains(
                                checker,
                                &subst.rebound(&checker.seam, field.ty()),
                                pointer_loans,
                                seen,
                            )
                        })
                    });
                    seen.remove(&key);
                    result
                }
                _ if let Some(mojito_types::origin::CaptureOriginSet(captures)) =
                    ty.callable().and_then(|func| func.environment.captures()) =>
                {
                    captures.iter().any(|capture| {
                        matches!(
                            capture.origin,
                            mojito_types::origin::Origin::Place(_)
                                | mojito_types::origin::Origin::Param(_)
                        )
                    })
                }
                _ => false,
            }
        }
        contains(self, ty, pointer_loans, &mut HashSet::new())
    }

    /// Whether a value of `ty` holds a pointer of an unsafe-any origin.
    pub(in crate::checker) fn type_contains_unsafe_any_pointer(&self, ty: AstType) -> bool {
        let ctx = self.ctx;
        if let Some(reference) = ty.pointer_lit_ref(ctx) {
            return matches!(
                uncast(ctx, reference.origin.origin).get(ctx),
                OriginPayload::Any(_)
            ) || self.type_contains_unsafe_any_pointer(AstType(reference.referent));
        }
        ty.list_element(ctx)
            .or_else(|| ty.set_element(ctx))
            .into_iter()
            .chain(
                ty.dict_elements(ctx)
                    .into_iter()
                    .flat_map(<[AstType; 2]>::from),
            )
            .chain(ty.tuple_elements(ctx).into_iter().flatten())
            .chain(ty.held_parts(ctx).into_iter().flatten())
            .any(|part| self.type_contains_unsafe_any_pointer(part))
    }

    /// The types of the parts a storage, a collector, or a compile-time list
    /// holds; none for any other type.
    fn held_parts(&self, ty: &Ty) -> Vec<Ty> {
        self.asked(ty)
            .held_parts(self.ctx)
            .and_then(|parts| self.held_types(parts).ok())
            .unwrap_or_default()
    }

    /// Origins retained by a value expression. This follows only value flow;
    /// ordinary arithmetic and reads cannot invent a stored reference handle.
    pub(in crate::checker) fn aggregate_origins(
        &self,
        expression: &Expr,
    ) -> Vec<mojito_types::origin::Origin> {
        use mojito_types::origin::Origin;

        fn append_unique(into: &mut Vec<Origin>, values: impl IntoIterator<Item = Origin>) {
            for value in values {
                if !into.contains(&value) {
                    into.push(value);
                }
            }
        }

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
                if let Some(reference) = self.lookup_ref_binding(name) {
                    return vec![reference.origin.clone()];
                }
                let found = self.lookup(name);
                match found.map(Ty::kind) {
                    Some(handle) if let Some(reference) = handle.pointer_or_lit_ref() => reference
                        .origin
                        .pointer_loan_origin()
                        .map_or_default(|origin| vec![origin]),
                    Some(kind) if kind.callable().is_some() => self
                        .capture_origins_in_type(found.expect("matched a callable"))
                        .into_iter()
                        .map(|capture| capture.origin)
                        .collect(),
                    _ if found.is_some_and(|ty| self.is_callable_struct(ty)) => self
                        .capture_origins_in_type(found.expect("matched a callable struct"))
                        .into_iter()
                        .map(|capture| capture.origin)
                        .collect(),
                    _ => self
                        .lookup_reference_parameter(name)
                        .map_or_default(|reference| vec![reference.origin]),
                }
            }
            ExprKind::Member { object, field } => {
                if let Some(origins) = self.aggregate_field_origins(object).get(field) {
                    return origins.clone();
                }
                let aggregate = self.aggregate_origins(object);
                if aggregate.is_empty() {
                    self.infer_reference_value(expression)
                        .map_or_default(|reference| vec![reference.origin])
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
                                        name,
                                        "__init__",
                                        signature,
                                        instance.as_ref(),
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
                            let refs = signature.ref_params.clone();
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
                                if refs.get(index).is_some_and(Option::is_some) {
                                    if let Ok(reference) = self.argument_reference_actual(argument)
                                    {
                                        append_unique(&mut result, [reference.origin]);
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
                    && let Some(pointer) = contract.result_ty.pointer_lit_ref()
                    && let Some(origin) = pointer.origin.pointer_loan_origin()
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
                        append_unique(&mut carried, [origin]);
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
    fn view_result_origins(
        &self,
        expression: &Expr,
        object: &Expr,
    ) -> Vec<mojito_types::origin::Origin> {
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
    fn conversion_borrow_origins(
        &self,
        expression: &Expr,
    ) -> Option<Vec<mojito_types::origin::Origin>> {
        use mojito_types::origin::Origin;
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
        let named: Vec<Origin> = self
            .fact(&expression.source_span(), |facts| {
                facts.implicit_conversion.as_ref()
            })
            .and_then(|conversion| {
                mojito_types::types::nominal_parts(&conversion.ty).map(|(_, arguments)| {
                    arguments
                        .iter()
                        .filter_map(|argument| match argument {
                            mojito_types::types::TyArg::Origin(origin, ..) => {
                                Some(origin.uncast().clone())
                            }
                            _ => None,
                        })
                        .filter(|origin| {
                            matches!(origin, Origin::Place(place)
                            if place.path.iter().any(|segment| matches!(
                                segment,
                                mojito_types::origin::OriginSeg::Interior(_)
                            )))
                        })
                        .collect()
                })
            })
            .unwrap_or_default();
        if !named.is_empty() {
            return Some(named);
        }
        if let Ok(origin) = self.place_origin(expression) {
            return Some(vec![origin]);
        }
        // A reference result lends the referent its origin names.
        if let Some(reference) = self.infer_reference_value(expression) {
            return Some(vec![reference.origin]);
        }
        // A temporary source lends its materialized anonymous owner (a
        // frame-local slot), so the view cannot escape the frame.
        self.materialized_temporary_owner(expression).map(|owner| {
            vec![Origin::Place(mojito_types::origin::OriginPlace {
                root: owner,
                path: Vec::new(),
            })]
        })
    }

    /// The origins a view-returning call's result carries when its return
    /// contract bound the returned struct's origin slots at this call
    /// (`call_result_origins`); `None` for a call that recorded nothing.
    pub(in crate::checker) fn call_result_bound_origins(
        &self,
        expression: &Expr,
    ) -> Option<Vec<mojito_types::origin::Origin>> {
        let recorded = self.call_result_origins.borrow();
        let slots = recorded.get(&expression.source_span())?;
        let mut origins = Vec::new();
        for (_, origin, _) in slots {
            let origin = origin.uncast();
            if !origins.contains(origin) {
                origins.push(origin.clone());
            }
        }
        Some(origins)
    }

    /// Project a view-returning call's carried origins through the owned
    /// interior its declared return origin names (`s.rstrip()` carries
    /// `s.<bytes>`, not `s`). A call with no declared projection keeps them.
    pub(in crate::checker) fn project_view_result_interior(
        &self,
        call: &Expr,
        carried: Vec<mojito_types::origin::Origin>,
    ) -> Vec<mojito_types::origin::Origin> {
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
            .map(|tag| mojito_types::origin::OriginSeg::Interior(tag.into()))
            .collect();
        carried
            .into_iter()
            .map(|origin| super::project_origin(origin, &path))
            .collect()
    }

    /// The origins a call whose checked result is a pointer carries: its
    /// origin, as its type names it, and none for a `!kgen.pointer`. `None`
    /// for any other expression.
    fn pointer_result_origins(
        &self,
        expression: &Expr,
    ) -> Option<Vec<mojito_types::origin::Origin>> {
        let ty = self.fact(&expression.source_span(), |facts| facts.ty.as_ref())?;
        if self.asked(&ty).kgen_pointee(self.ctx).is_some() {
            return Some(Vec::new());
        }
        ty.pointer_lit_ref()
            .map(|pointer| pointer.origin.pointer_loan_origin().into_iter().collect())
    }
}

/// What a field's type is read under in the instance of the struct `info` at
/// `arguments`. A type argument no dialect has leaves each field as declared.
fn field_arguments(seam: &Seam<'_>, info: &StructInfo, arguments: &[TyArg]) -> SolvedTypes {
    SolvedTypes::of_instance(seam, info.params.decls(), arguments).unwrap_or_default()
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
