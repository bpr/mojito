//! Overload scoring, call-boundary snapshots, and selected-method
//! conversion recording.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::call::SpreadBinding;
use mojito_checked::checked::NodeFacts;
use mojito_checked::emitted::ValueUse;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::lit::origin::{
    OriginOfAttr, SelfOriginAttr, mut_cast, origin_of, place_owner, replace_origins, reprojected,
    root_and_path, storage_of,
};

impl Checker<'_> {
    /// Rebase a symbolic `origin_of(self)` pointer origin in a method result
    /// onto the concrete receiver: the declared interior projection is
    /// appended to the receiver's place, so the returned pointer carries the
    /// receiver's interior-generation loan. The pointer keeps the `mut` its
    /// receiver's convention fixed (a read `self`'s `False`, a `mut`
    /// `self`'s `True`); only a symbolic one, a bare `ref self`'s
    /// `self_is_mut`, takes the receiver's, as upstream's call rebinds only
    /// that. Non-pointer results and
    /// unresolvable receivers pass through unchanged, as does a result
    /// whose `declared` type names no `origin_of(self)`: its symbolic
    /// receiver origin is the caller's, bound through the bracket
    /// (`p.unsafe_origin_cast[origin_of(self)]()` in a method's body).
    pub(super) fn rebase_self_place_pointer(
        &self,
        ty: AstType,
        receiver: &Expr,
        declared: Option<AstType>,
    ) -> AstType {
        // The projection below `origin_of(self)` a pointer's origin argument
        // names, when that is the receiver's.
        let self_place_path = |ty: AstType| {
            let pointer = ty.pointer_lit_ref(self.ctx)?;
            let (root, path) = root_and_path(self.ctx, pointer.origin.uncast(self.ctx));
            root.isa::<SelfOriginAttr>(self.ctx)
                .then_some((pointer, path))
        };
        if declared.is_some_and(|declared| self_place_path(declared).is_none()) {
            return ty;
        }
        let Some((pointer, path)) = self_place_path(ty) else {
            return ty;
        };
        let rebased = |origin: ParamKey, actual: OriginMutSlot| {
            let declared = self.reference_mutability(&pointer);
            let mutability = if declared.reads_binder(self.ctx) {
                actual
            } else {
                declared
            };
            let rebased = RefType {
                origin: mut_cast(self.ctx, reprojected(self.ctx, origin, &path), mutability),
                ..pointer.clone()
            };
            AstType::pointer_over(self.ctx, &rebased).unwrap_or(ty)
        };
        // A `ref[Self.o]` parameter receiver reads as the enclosing struct's
        // binder, as `Pointer(to=xs)` does: `array.unsafe_ptr()` in `Span`'s
        // constructor is a `Pointer[T, Self.origin._get_owned_interior[...]]`.
        if let ExprKind::Identifier(name) = &receiver.kind
            && let Some(binder) = self.lookup_reference_parameter_binder(name)
            && let Some(mutability) = binder.mutability(self.ctx)
        {
            return rebased(binder, mutability);
        }
        // A lent receiver's origin is its own, `origin_of(self)`.
        if let Some(mutability) = self.lent_receiver(receiver) {
            return rebased(self.receiver_symbol(), mutability);
        }
        let Ok(reference) = self.reference_actual(receiver) else {
            return ty;
        };
        // A place below a `ref` argument keeps its binder's mutability, as the
        // argument's own origin does.
        let origin = reference.origin.uncast(self.ctx);
        let named = place_owner(self.ctx, origin).is_some() || origin.decl_ref(self.ctx).is_some();
        match reference.origin.mutability(self.ctx).filter(|_| named) {
            Some(mutability) => rebased(origin, mutability),
            None => ty,
        }
    }

    /// Rebase a method result's struct instances over the receiver's
    /// origin (`origin_of(self)`) onto the concrete receiver, as upstream's
    /// call substitutes the callee's `self_is_origin` and `self_is_mut`
    /// together: each such origin argument becomes the receiver's, an
    /// interior projection re-applied, and the `mut=` slot it governs
    /// takes that origin's mutability. A pointer result is
    /// [`Self::rebase_self_place_pointer`]'s, and a receiver with no
    /// reference passes the result through.
    pub(in crate::checker) fn rebase_self_struct_result(
        &self,
        ty: AstType,
        receiver: &Expr,
    ) -> AstType {
        if ty.pointer_lit_ref(self.ctx).is_some() {
            return ty;
        }
        let Some(origin) = self.receiver_self_origin(receiver) else {
            return ty;
        };
        // A module binding's owner is one check's numbering, which no
        // package declaration carries: its origin stays the callee's, and
        // only the `mut=` slots it governs take the receiver's.
        let module_root = place_owner(self.ctx, origin.uncast(self.ctx))
            .is_some_and(|owner| self.owner_scope(owner) == Some(0));
        self.rebase_self_origins(ty, origin, !module_root)
    }

    /// The origin a call's `origin_of(self)` binds for `receiver`: a
    /// `ref[o]` parameter binding's clause binder `o`, as the binding's
    /// `!lit.ref<T, o>` carries it, a lent receiver's own `origin_of(self)`
    /// ([`Self::lent_receiver`]), and otherwise the receiver's reference
    /// origin. `None` for a temporary receiver, which keeps the abstract
    /// origin.
    pub(in crate::checker) fn receiver_self_origin(&self, receiver: &Expr) -> Option<ParamKey> {
        match &receiver.kind {
            ExprKind::Identifier(name)
                if let Some(binder) = self.lookup_reference_parameter_binder(name) =>
            {
                Some(binder)
            }
            _ if self.lent_receiver(receiver).is_some() => Some(self.receiver_symbol()),
            _ => self
                .reference_actual(receiver)
                .ok()
                .map(|reference| reference.origin.uncast(self.ctx)),
        }
    }

    /// Upstream's `origin_of` of a place whose reference is at `origin`
    /// ([`origin_of`]): `origin_of(o)` over a declared origin binder `o`,
    /// and a bare `ref` argument's implicit binder itself, which already is
    /// its argument's `origin_of(x)`.
    pub(in crate::checker) fn origin_of_reference(&self, origin: ParamKey) -> ParamKey {
        let is_implicit = (origin.decl_ref(self.ctx))
            .is_some_and(|id| self.is_implicit_ref_binder(&ParamRef::from(id)));
        if is_implicit {
            origin
        } else {
            origin_of(self.ctx, origin)
        }
    }

    /// `ty` with each associated application's `origin_of(j)` over a bare
    /// `ref` argument's implicit binder `j` of the enclosing signature read
    /// as `j`, which already is its argument's `origin_of(x)`
    /// ([`Self::origin_of_reference`]), as a call binding a callee's
    /// `origin_of(x)` to such an argument leaves it.
    pub(in crate::checker) fn settle_implicit_origin_of(&self, ty: AstType) -> AstType {
        if self.enclosing_params.is_empty(self.ctx) {
            return ty;
        }
        crate::checker::origins::map_member_origins(self.ctx, ty, &|origin| {
            let settled = replace_origins(self.ctx, origin, &|part| {
                (part.dyn_cast::<OriginOfAttr>(self.ctx))
                    .filter(|of| self.is_implicit_ref_binder(&ParamRef::from(&of.binder)))
                    .map(|_| storage_of(self.ctx, part))
            });
            Some(settled)
        })
    }

    /// Whether the enclosing signature's origin binder `id` is a bare
    /// `ref` argument's implicit `x_is_origin`
    /// ([`mojito_ast::ast::ref_binder_names`]), or the origin of its
    /// positional collector ([`DeclaredParam::is_collector_origin`]).
    pub(in crate::checker) fn is_implicit_ref_binder(&self, id: &ParamRef) -> bool {
        DeclaredParams::new(self.ctx, &self.enclosing_params.generator(self.ctx))
            .declaring(&id.id)
            .is_some_and(|param| {
                param.is_collector_origin()
                    || mojito_ast::ast::ref_binder_owner(&param.pog.name).is_some()
            })
    }

    /// `ty` with each struct instance's receiver-rooted origin argument
    /// (`origin_of(self)`, projected or cast) read as `receiver` when
    /// `rebase_origins` says so, and the
    /// `mut=` slot that origin governs, when the receiver's convention left
    /// it open (a bare `ref self`'s binder read), holding the rebased
    /// origin's mutability ([`Self::origin_mutability_slot`]); an associated
    /// application's arguments rebase as
    /// [`crate::checker::origins::bind_self_origin_arguments`] rebases them,
    /// its `mut=` arguments settling beside them
    /// ([`Self::settle_member_mutabilities`]).
    pub(in crate::checker) fn rebase_self_origins(
        &self,
        ty: AstType,
        receiver: ParamKey,
        rebase_origins: bool,
    ) -> AstType {
        let rule = StructArguments(|name: &str, mut arguments: Vec<PayloadTyArg>| {
            let Some(info) = self.structs.get(self.ctx, name) else {
                return Ok(arguments);
            };
            if arguments.len() != info.params.len(self.ctx) {
                return Ok(arguments);
            }
            let params = info.params.generator(self.ctx);
            let declared = DeclaredParams::new(self.ctx, &params);
            for (index, param) in declared.params().iter().enumerate() {
                let Some(origin) = arguments[index].as_origin() else {
                    continue;
                };
                let base = root_and_path(self.ctx, origin.uncast(self.ctx)).0;
                if !base.isa::<SelfOriginAttr>(self.ctx) {
                    continue;
                }
                let bound = crate::checker::origins::rebase_self_origin(self.ctx, origin, receiver);
                if let Some(mutability) = declared.governing_mutability(self.ctx, param)
                    && let Some(slot) = (declared.params().iter())
                        .position(|candidate| candidate.id() == mutability.id())
                    && is_open(self.ctx, &arguments[slot])
                {
                    let ty = mutability.value_type(self.ctx);
                    let value = self.origin_mutability_slot(ty, bound, None);
                    arguments[slot] = PayloadTyArg::value(self.ctx, value);
                }
                if rebase_origins {
                    arguments[index] = arguments[index].with_origin(self.ctx, bound);
                }
            }
            Ok(arguments)
        });
        let rebased = replaced(self.ctx, ty, &rule);
        if !rebase_origins {
            return rebased;
        }
        self.settle_member_mutabilities(crate::checker::origins::bind_self_origin_arguments(
            self.ctx,
            rebased,
            receiver,
            self.origin_of_reference(receiver),
        ))
    }

    /// Apply the implicit conversions selected while scoring one concrete method
    /// overload. Keyword-overflow arguments are materialized into the callee's
    /// `StringDict`, so their conversions must be recorded just like conversions
    /// for ordinary parameter slots.
    pub(in crate::checker) fn record_selected_method_conversions(
        &self,
        method: &str,
        resolved: &MethodCallResolution,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<(), TypeError> {
        for (index, slot) in resolved.slots.iter().enumerate() {
            let expression = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            if let Some(&expected) = resolved.param_types.get(index) {
                let actual = self.infer_with_expected(expression, expected, true)?;
                let binds = if expression.is_slice_literal() {
                    self.slice_literal_binding(expression, expected)?.is_some()
                } else {
                    self.has_index_normalization(expression, expected)
                        || self.record_implicit_conversion(expression, actual, expected)?
                };
                if !binds {
                    return Err(TypeError::TypeMismatch {
                        expected: expected.display(self.printer()).to_string(),
                        found: actual.display(self.printer()).to_string(),
                        context: format!("argument {} to method '{method}'", index + 1),
                    });
                }
            }
        }
        if let Some(element) = resolved.variadic_element {
            // A specialized heterogeneous pack records each overflow argument
            // against its per-index element (mirroring the scoring pass), so
            // a literal converts where a nominal String element is expected.
            for (pack_index, &position) in resolved.positional_overflow.iter().enumerate() {
                let expression = &args[position];
                // A forwarded pack was bound whole while scoring; it has no
                // element conversion to record.
                if self.forwarded_pack(expression).is_some() {
                    continue;
                }
                // A plain operand concatenated with unpacked packs binds its
                // materialized type, its segment's element.
                if element.list_spread(self.ctx).is_some() {
                    let actual = self.infer(expression)?;
                    let materialized = self.materialize_pack_element(actual);
                    self.record_implicit_conversion(expression, actual, materialized)?;
                    continue;
                }
                let expected = self.collected_type(element, pack_index).unwrap_or(element);
                let actual = self.infer_with_expected(expression, expected, true)?;
                if !self.record_implicit_conversion(expression, actual, expected)? {
                    return Err(TypeError::TypeMismatch {
                        expected: expected.display(self.printer()).to_string(),
                        found: actual.display(self.printer()).to_string(),
                        context: format!("variadic argument to method '{method}'"),
                    });
                }
            }
        }
        if let Some(element) = resolved.keyword_element {
            for &position in &resolved.keyword_overflow {
                let expression = &kwargs[position].value;
                let actual = self.infer(expression)?;
                if !self.record_implicit_conversion(expression, actual, element)? {
                    return Err(TypeError::TypeMismatch {
                        expected: element.display(self.printer()).to_string(),
                        found: actual.display(self.printer()).to_string(),
                        context: format!(
                            "keyword '{}' collected by method '{method}'",
                            kwargs[position].name
                        ),
                    });
                }
                self.check_consuming(
                    expression,
                    actual,
                    &format!(
                        "keyword '{}' collected by method '{method}'",
                        kwargs[position].name
                    ),
                )?;
            }
        }
        Ok(())
    }

    pub(in crate::checker) fn call_boundary_snapshot(
        &self,
        span: &SourceSpan,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> CallBoundarySnapshot {
        let records = self.emitter.borrow();
        let mut before = HashMap::new();
        for source in std::iter::once(span.clone())
            .chain(args.iter().map(Expr::source_span))
            .chain(kwargs.iter().map(|argument| argument.value.source_span()))
        {
            before
                .entry(source.clone())
                .or_insert_with(|| records.invalidations(&source));
        }
        CallBoundarySnapshot {
            invalidations: before,
        }
    }

    /// Freeze the value adaptations and generation changes belonging to one
    /// selected call. A later call may reuse the same source occurrence (the
    /// getter/setter pair of augmented subscript assignment), so these facts must
    /// travel with the call contract rather than remain only in source-keyed maps.
    pub(in crate::checker) fn checked_call_boundary(
        &self,
        span: &SourceSpan,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
        before: &CallBoundarySnapshot,
    ) -> mojito_checked::checked::CheckedCallBoundary {
        use mojito_checked::checked::{
            CheckedCallArgumentBoundary, CheckedCallArgumentSource, CheckedCallBoundary,
        };

        let records = self.emitter.borrow();
        let argument =
            |source: CheckedCallArgumentSource, expression: &Expr| -> CheckedCallArgumentBoundary {
                let value_source = expression.source_span();
                let adjustments = call_value_adjustments(records.nodes().value_use(&value_source));
                let prior = before
                    .invalidations
                    .get(&value_source)
                    .map_or_default(Vec::as_slice);
                let call_invalidations = (records.invalidations(&value_source).into_iter())
                    .filter(|fact| !prior.contains(fact))
                    .collect();
                CheckedCallArgumentBoundary {
                    source,
                    value_source,
                    adjustments,
                    invalidations: call_invalidations,
                }
            };

        let arguments = args
            .iter()
            .enumerate()
            .map(|(index, expression)| {
                argument(CheckedCallArgumentSource::Positional(index), expression)
            })
            .chain(kwargs.iter().enumerate().map(|(index, argument_value)| {
                argument(
                    CheckedCallArgumentSource::Keyword(index),
                    &argument_value.value,
                )
            }))
            .collect();
        let prior = before.invalidations.get(span).map_or_default(Vec::as_slice);
        let call_invalidations = (records.invalidations(span).into_iter())
            .filter(|fact| !prior.contains(fact))
            .collect();
        CheckedCallBoundary {
            arguments,
            invalidations: call_invalidations,
        }
    }

    pub(in crate::checker) fn snapshot_value_adjustments(
        &self,
        sources: &[SourceSpan],
    ) -> Vec<ValueAdjustmentSnapshot> {
        let records = self.emitter.borrow();
        sources
            .iter()
            .map(|source| {
                let facts = records.get(source).unwrap_or(&NodeFacts::EMPTY);
                let made = records.nodes().value_use(source);
                ValueAdjustmentSnapshot {
                    source: source.clone(),
                    overload_target: facts.overload_target.clone(),
                    implicit_conversion: made.implicit_conversion.clone(),
                    index_normalization: made.index_normalization.clone(),
                    construction: facts.construction.clone(),
                    spelled: facts.spelled_construction,
                    decided: facts.operation.clone(),
                    reference_result: facts.reference_result.clone(),
                }
            })
            .collect()
    }

    /// Put shared source operands back into their pre-call state after freezing a
    /// call boundary. Augmented subscripts then select the setter independently;
    /// neither call can overwrite the other's conversion or normalization.
    pub(in crate::checker) fn restore_value_adjustments(
        &self,
        snapshots: &[ValueAdjustmentSnapshot],
    ) {
        let mut records = self.emitter.borrow_mut();
        for snapshot in snapshots {
            let restores_any = snapshot.overload_target.is_some()
                || snapshot.construction.is_some()
                || snapshot.spelled.is_some()
                || snapshot.decided.is_some()
                || snapshot.reference_result.is_some();
            let facts = if restores_any {
                Some(records.record(snapshot.source.clone()))
            } else {
                records.get_mut(&snapshot.source)
            };
            if let Some(facts) = facts {
                facts.overload_target.clone_from(&snapshot.overload_target);
                facts.construction.clone_from(&snapshot.construction);
                facts.spelled_construction = snapshot.spelled;
                facts.operation.clone_from(&snapshot.decided);
                facts
                    .reference_result
                    .clone_from(&snapshot.reference_result);
            }
            let converts =
                snapshot.implicit_conversion.is_some() || snapshot.index_normalization.is_some();
            let made = if converts {
                Some(records.use_value(snapshot.source.clone()))
            } else {
                records.use_mut(&snapshot.source)
            };
            if let Some(made) = made {
                made.implicit_conversion
                    .clone_from(&snapshot.implicit_conversion);
                made.index_normalization
                    .clone_from(&snapshot.index_normalization);
            }
        }
        drop(records);
        for snapshot in snapshots {
            self.settle_passing(&snapshot.source);
        }
    }

    /// Remove call-local invalidations from the compatibility source tables once
    /// they have been frozen on a selected contract. Effects belonging to
    /// evaluation of the argument expression were present in the pre-call
    /// snapshot and therefore are not listed in `boundary` and remain untouched.
    pub(in crate::checker) fn remove_call_boundary_invalidations(
        &self,
        site: &SourceSpan,
        boundary: &mojito_checked::checked::CheckedCallBoundary,
    ) {
        let mut records = self.emitter.borrow_mut();
        let mut remove =
            |source: &SourceSpan, facts: &[mojito_checked::checked::InteriorInvalidation]| {
                if let Some(record) = records.get_mut(source)
                    && let Some(current) = record.interior_invalidations.as_mut()
                {
                    current.retain(|fact| !facts.contains(fact));
                    if current.is_empty() {
                        record.interior_invalidations = None;
                    }
                }
                if let Some(made) = records.use_mut(source)
                    && let Some(written) = made.written.as_mut()
                {
                    written.retain(|fact| !facts.contains(fact));
                    if written.is_empty() {
                        made.written = None;
                    }
                }
            };
        for argument in &boundary.arguments {
            remove(&argument.value_source, &argument.invalidations);
        }
        remove(site, &boundary.invalidations);
    }

    /// Put what the `getter` of the accessor pair at `site` ends back on the
    /// occurrence, its own op, once the pair's setter is selected: the setter's
    /// selection counts as its own only what is not there before it.
    pub(in crate::checker) fn return_getter_invalidations(
        &self,
        site: &SourceSpan,
        getter: &mojito_checked::checked::CheckedCallContract,
    ) {
        if !getter.boundary.invalidations.is_empty() {
            self.record_at(site.clone())
                .interior_invalidations
                .get_or_insert_default()
                .extend(getter.boundary.invalidations.iter().cloned());
        }
    }

    pub(in crate::checker) fn score_method_call(
        &self,
        signature: &MethodSig,
        params: &[AstType],
        variadic: Option<AstType>,
        kw_variadic: Option<AstType>,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<MethodCallScore, TypeError> {
        let forwarded_element = self.forwarded_kwargs_element("method", kwargs)?;
        if forwarded_element.is_some() && kw_variadic.is_none() {
            return Err(TypeError::BadCall {
                func: "method".to_string(),
                reason: "`**kwargs^` requires a callee with a `**kwargs` collector".to_string(),
            });
        }
        let keyword_names: Vec<_> = kwargs
            .iter()
            .filter(|argument| !argument.is_forwarded())
            .map(|arg| arg.name.as_str())
            .collect();
        let forwards = self.forwarded_pack_arguments("method", args, variadic.is_some())?;
        let matched = match_call_slots(
            &signature.names,
            &signature.required,
            signature.positional_only,
            signature.keyword_only,
            args.len(),
            &keyword_names,
            CallVariadics {
                positional: variadic.is_some(),
                keyword: kw_variadic.is_some(),
            },
        )
        .map_err(|error| error.into_type_error("method"))?;
        mojito_ast::call::bind_keyword_forward(&matched, forwarded_element.is_some())
            .map_err(|error| error.into_type_error("method"))?;
        let spread_binding = Self::bind_spreads("method", &matched, &forwards)?;
        let (slots, overflow) = (matched.slots, matched.positional_overflow);
        let mut score = 0;
        let mut simd_erasures = 0;
        for (index, slot) in slots.iter().enumerate() {
            let expression = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            let actual = self.infer_with_expected(expression, params[index], false)?;
            // A slice literal binds through its parameter type's
            // `__slice_literal__` constructor, at one cost whichever type
            // that is.
            let literal = expression.is_slice_literal();
            let binds = if literal {
                self.slice_literal_binding(expression, params[index])?
                    .is_some()
            } else {
                self.has_index_normalization(expression, params[index])
                    || self.value_coerces(actual, params[index])
            };
            if !binds
                && (literal
                    || self
                        .implicit_conversion_target((actual, Some(expression)), params[index])?
                        .is_none())
            {
                return Err(TypeError::TypeMismatch {
                    expected: params[index].display(self.printer()).to_string(),
                    found: actual.display(self.printer()).to_string(),
                    context: "method overload candidate".to_string(),
                });
            }
            if !literal {
                score += self.conversions(actual, params[index]);
            }
            simd_erasures += usize::from(
                index < signature.arguments.len()
                    && (signature.value_ty(self.ctx, index)).is_type_parameter(self.ctx)
                    && actual.simd_shape(self.ctx).is_some(),
            );
        }
        if let Some(element) = variadic {
            let bound = element.runtime_pack_elements(self.ctx);
            if spread_binding == Some(SpreadBinding::Concatenated)
                && let Some(bound) = &bound
            {
                return Err(self.concatenation_into_bound_pack("method", bound));
            }
            let bound_arity = |bound: &[AstType]| TypeError::ArityMismatch {
                name: "method".to_string(),
                expected: bound.len(),
                got: overflow.len(),
            };
            // A specialized heterogeneous pack (`RuntimePackType`) checks each overflow
            // argument against its per-index element type with exact arity; an
            // ordinary variadic checks every argument against one element type.
            for (pack_index, &position) in overflow.iter().enumerate() {
                let collected = self
                    .collected_type(element, pack_index)
                    .ok_or_else(|| bound_arity(bound.as_deref().unwrap_or_default()))?;
                // A concatenation the instantiation bound: each unpack was
                // checked there, and each plain operand binds its
                // materialized type.
                if element.list_spread(self.ctx).is_some() {
                    if Self::unpacked_at(&forwards, spread_binding, position).is_none() {
                        let actual = self.infer(&args[position])?;
                        let element = self.materialize_pack_element(actual);
                        score += self.conversions(actual, element);
                    }
                    continue;
                }
                if let Some(unpacked) = Self::unpacked_at(&forwards, spread_binding, position) {
                    // An unpack's conventions and bounds are its whole
                    // conversion, a pack forwarded whole or a segment of
                    // the concatenation.
                    self.bind_unpacked_pack(
                        "method",
                        &args[position],
                        unpacked,
                        collected,
                        Some(matches!(
                            signature.variadic_convention,
                            Some(ArgConvention::Var)
                        )),
                    )?;
                    continue;
                }
                let actual = self.infer_with_expected(&args[position], collected, false)?;
                if !self.converts_by_origins(actual, collected)
                    && self
                        .implicit_conversion_target((actual, Some(&args[position])), collected)?
                        .is_none()
                {
                    return Err(TypeError::TypeMismatch {
                        expected: collected.display(self.printer()).to_string(),
                        found: actual.display(self.printer()).to_string(),
                        context: "variadic method argument".to_string(),
                    });
                }
                score += self.conversions(actual, collected);
            }
            if let Some(bound) = bound.filter(|bound| bound.len() != overflow.len()) {
                return Err(bound_arity(&bound));
            }
        }
        let keyword_overflow = matched.keyword_overflow;
        if let Some(element) = kw_variadic {
            for &position in &keyword_overflow {
                let expression = &kwargs[position].value;
                let actual = self.infer(expression)?;
                if !self.value_coerces(actual, element)
                    && self
                        .implicit_conversion_target((actual, Some(expression)), element)?
                        .is_none()
                {
                    return Err(TypeError::TypeMismatch {
                        expected: element.display(self.printer()).to_string(),
                        found: actual.display(self.printer()).to_string(),
                        context: "keyword variadic method argument".to_string(),
                    });
                }
                score += self.conversions(actual, element);
            }
            if let Some(actual) = forwarded_element
                && !actual.is_equal_canon(self.ctx, element)
            {
                return Err(TypeError::TypeMismatch {
                    expected: self.string_dict_of(element),
                    found: self.string_dict_of(actual),
                    context: "forwarded keyword arguments to method".to_string(),
                });
            }
        }
        // A method's own compile-time parameters rank it exactly as a free
        // function's do: `s.m(String("t"))` selects a concrete `m(self, a:
        // String)` over a generic `m[T: Writable](self, a: T)`. `declared` holds
        // the method's own bracket list only — a struct's parameters live in
        // `StructInfo::params` — and a parameter no per-call clone bakes does
        // not make the candidate generic. Its origin binders count too,
        // the implicit one a `Pointer[T, _]` parameter declares among them,
        // so `p == q` over two pointers of one origin selects `__eq__(self,
        // rhs: Self)` beside `__eq__(self, rhs: Pointer[Self.T, _])`. The
        // implicit pair of a bare `ref` argument is left out (R2518).
        let baked = baked_param_count(self.ctx, &signature.declared)
            + DeclaredParams::new(self.ctx, &signature.declared.generator(self.ctx))
                .params()
                .iter()
                .filter(|param| {
                    param.is_origin()
                        && mojito_ast::ast::ref_binder_display(&param.pog.name).is_none()
                })
                .count()
            + inferred_origin_count(self.ctx, signature.param_tys(self.ctx));
        Ok(MethodCallScore {
            rank: overload_rank(
                score,
                variadic.is_some() || kw_variadic.is_some(),
                baked,
                baked > 0,
            ) + self
                .argument_binding(
                    variadic.map(|_| overflow.len()),
                    &slots,
                    &signature.conventions,
                    params,
                    args,
                    kwargs,
                )
                .rank(),
            simd_erasures,
            slots,
            positional_overflow: overflow,
            keyword_overflow,
        })
    }
}

/// The adaptations a call makes of one source operand (`made`), as the call's
/// boundary freezes them for that call alone. A conversion reads its
/// source by address when its constructor's declared parameter does, the
/// node's own [`mojito_checked::checked::ConversionSource::Read`].
pub(in crate::checker) fn call_value_adjustments(
    made: &ValueUse,
) -> Vec<mojito_checked::checked::CheckedCallValueAdjustment> {
    use mojito_checked::checked::CheckedCallValueAdjustment;
    if let Some(target) = &made.index_normalization {
        vec![CheckedCallValueAdjustment::IndexNormalization {
            target: target.clone(),
        }]
    } else if let Some(conversion) = &made.implicit_conversion {
        conversion
            .materialization
            .clone()
            .map(|materialization| {
                CheckedCallValueAdjustment::MaterializeSource(Box::new(materialization))
            })
            .into_iter()
            .chain([CheckedCallValueAdjustment::ImplicitConversion {
                target: conversion.constructor.as_str().to_string(),
                instantiated_args: conversion.instantiated_args.clone(),
                source_by_address: conversion.source
                    == mojito_checked::checked::ConversionSource::Read,
            }])
            .collect()
    } else {
        made.literal_materialization().map_or_default(|target| {
            vec![CheckedCallValueAdjustment::MaterializeLiteral { target }]
        })
    }
}
