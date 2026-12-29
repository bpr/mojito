//! The effects and ownership rules of a resolved method call: replayed
//! callee effects, receiver conventions, argument checks, and the reference
//! result.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl Checker<'_> {
    /// Replay the callee's loan-transfer effects against the actuals, and
    /// resolve any higher-order call-through residues against the concrete
    /// callables this call supplies.
    pub(super) fn replay_callee_effects(
        &self,
        site: MethodCallSite<'_>,
        resolved: &MethodCallResolution,
        selected_target: Option<&str>,
    ) -> Result<(), TypeError> {
        let MethodCallSite {
            span,
            object,
            method,
            call,
            obj_ty,
        } = site;
        let MethodCallArguments {
            param_args, args, ..
        } = call;
        // The method's own binders, at the types this call solved for them.
        let bindings = resolved.instantiation.as_deref().map_or_else(
            || Ok(SolvedTypes::default()),
            |arguments| {
                let decls = ParamDecl::argument_view(resolved.param_decls.decls());
                SolvedTypes::of_instance(&self.seam, &decls, &self.held_arguments(arguments)?)
            },
        )?;
        if let Some(applied) = obj_ty.non_pointer_struct(self.ctx) {
            let method_key = format!("{}.{method}", applied.symbol);
            let effect_key = selected_target.unwrap_or(&method_key);
            self.apply_transfer_effects(effect_key, Some(object), args, span, &bindings)?;
            self.apply_call_through_effects(
                effect_key,
                &ParamDecl::argument_view(resolved.param_decls.decls()),
                Some(object),
                param_args,
                args,
                span,
            )?;
        } else if obj_ty.is_type_parameter(self.ctx) || obj_ty.is_conditional(self.ctx) {
            let bounds = self.refined_bound(obj_ty).unwrap_or_default();
            // Abstract trait dispatch has no concrete body: replay the union
            // of effects over every conforming implementation of the method
            // — the whole-program dispatch set. The method-name pre-filter is
            // syntactic (round-stable), and one observation per conformer
            // key keeps the two-phase pass exact even for conformers whose
            // effects commit in a later round.
            for key in self.dispatch_conformers(&bounds, method) {
                self.apply_transfer_effects(&key, Some(object), args, span, &bindings)?;
                self.apply_call_through_effects(
                    &key,
                    &ParamDecl::argument_view(resolved.param_decls.decls()),
                    Some(object),
                    param_args,
                    args,
                    span,
                )?;
            }
        }
        Ok(())
    }

    /// A `mut self` method mutates its receiver, so the receiver must be a
    /// writable place (the mutation is written back to it): a variable, a
    /// field/index chain, or `self` in a `mut self` method.
    pub(super) fn check_mutated_receiver(
        &self,
        site: MethodCallSite<'_>,
        resolved: &MethodCallResolution,
    ) -> Result<(), TypeError> {
        let MethodCallSite {
            span,
            object,
            method,
            call,
            obj_ty,
        } = site;
        let MethodCallArguments {
            preserves_receiver_interiors,
            ..
        } = call;
        if resolved.mutates_receiver {
            let returned_reference = self
                .emitter
                .borrow()
                .get(&object.source_span())
                .and_then(|facts| facts.reference_result.clone());
            if let Some(reference) = returned_reference {
                if !Self::require_writable_reference(&reference.mutability) {
                    return Err(TypeError::ImmutableBinding(
                        "reference-returning method receiver".to_string(),
                    ));
                }
                // The method writes through a handle whose mutability is the
                // instance's: it lends mutably, as a store through it does.
                if matches!(
                    reference.mutability,
                    mojito_types::origin::Mutability::Param(_)
                ) {
                    self.record_at(object.source_span()).reference_value_use = Some(true);
                }
            } else {
                // An rvalue receiver is upstream's "invalid use of mutating
                // method on rvalue".
                self.check_place(object).map_err(|error| match error {
                    TypeError::ImmutableExpression => TypeError::BadCall {
                        func: method.to_string(),
                        reason: format!(
                            "invalid use of mutating method on rvalue of type '{}'",
                            obj_ty.display(self.printer())
                        ),
                    },
                    other => other,
                })?;
            }
            if !preserves_receiver_interiors {
                self.record_interior_invalidation(span.clone(), object);
            }
        }
        Ok(())
    }

    /// Whether a write through a reference of `mutability` may stand: only
    /// a provably mutable one. A parametric one (`Origin[mut=m]`), whether
    /// over the enclosing struct's binder or the function's own, is judged
    /// in the generic body as upstream judges it, where `m` is not provably
    /// `True` however a caller binds it, and rejects.
    pub(in crate::checker) fn require_writable_reference(
        mutability: &mojito_types::origin::Mutability,
    ) -> bool {
        *mutability == mojito_types::origin::Mutability::Mutable
    }

    /// Record that the call at `span` returns `reference` by its `ref`
    /// result convention, as upstream's `lit.call` hands back the
    /// `!lit.ref` the expression reads through, and give the referent as
    /// the expression's type ([`mojito_checked::checked::ImplicitOp::ReadReference`]).
    pub(in crate::checker) fn record_reference_result(
        &self,
        span: &SourceSpan,
        reference: mojito_types::origin::RefTy,
    ) -> Ty {
        let referent = reference.referent.clone();
        self.record_at(span.clone()).reference_result = Some(reference);
        referent
    }

    /// A `ref self` receiver classifies as an immutable access for
    /// ownership unless the call needs the receiver's mutable capability
    /// for a reference result (whose loan carries the receiver's
    /// mutability), and then only when the receiver is provably mutable. A `ref self` method returning a
    /// value (`s[byte=a:b]`, `xs.__iter__()`) names `origin_of(self)` for
    /// the result's shared loan and cannot store into its receiver, so it
    /// reads: two live byte views of one String coexist. Receiver-aliasing
    /// exclusivity below still uses the raw declared convention.
    pub(super) fn effective_receiver_convention(
        &self,
        site: MethodCallSite<'_>,
        resolved: &MethodCallResolution,
    ) -> Result<Option<ArgConvention>, TypeError> {
        let MethodCallSite { object, .. } = site;
        Ok(
            if resolved.self_convention == Some(ArgConvention::Ref)
                && (resolved.references.result.is_none()
                    || self.argument_reference_actual(object)?.mutability
                        != mojito_types::origin::Mutability::Mutable)
            {
                Some(ArgConvention::Imm)
            } else {
                resolved.self_convention
            },
        )
    }

    /// The receiver a call lends, copies, or consumes: a `^` receiver of a
    /// read method, and the copy, move, and explicit-destructor rules of a
    /// consuming one.
    pub(super) fn check_consumed_receiver(
        &self,
        site: MethodCallSite<'_>,
        resolved: &MethodCallResolution,
    ) -> Result<(), TypeError> {
        let MethodCallSite {
            object,
            method,
            obj_ty,
            ..
        } = site;
        // A `^` receiver of a read method lends its place instead of moving
        // it, as a `^` into a read parameter does.
        if !resolved.consumes_receiver
            && matches!(resolved.self_convention, None | Some(ArgConvention::Imm))
            && let ExprKind::Transfer(inner) = &object.kind
        {
            for span in [object.source_span(), inner.source_span()] {
                self.record_at(span).borrowed_read_call_place = true;
            }
        }
        // A temporary receiver the method only borrows is destroyed once the
        // call returns.
        if !resolved.consumes_receiver {
            self.record_unconsumed_temporary(object);
        }
        // A `deinit self` call always consumes its receiver. Mojo may satisfy
        // that consumption by implicitly copying an `ImplicitlyCopyable` place;
        // a merely movable (or explicitly-copy-only) place still requires `^`.
        if resolved.consumes_receiver
            && (self.designates_place(object) || self.infer_reference_value(object).is_some())
        {
            if !self.is_implicitly_copyable(obj_ty) {
                let context = format!("consuming receiver of method '{method}'");
                if !self.is_copyable(obj_ty) {
                    return Err(TypeError::NonCopyable {
                        ty: obj_ty
                            .display(self.printer().eliding_infer_only())
                            .to_string(),
                        context,
                    });
                }
                let transferable = self.is_movable(obj_ty)
                    && crate::checker::places::place_path(object)
                        .is_some_and(|(root, _)| self.is_binding_mutable(root));
                return Err(TypeError::ImplicitCopy {
                    ty: obj_ty.display(self.printer()).to_string(),
                    context,
                    transferable,
                    copyable: true,
                });
            }
            self.record_at(object.source_span())
                .implicitly_copied_consuming_receiver = true;
        }
        // A `var self` receiver takes ownership by move, so a declared
        // `Movable where False` opt-out rejects it; `deinit self` is
        // consumption-for-destruction and stays legal for non-Movable values.
        // A type parameter's value is handed over where it lies, so its
        // bounds need not prove `Movable`, as at the pin.
        if resolved.consumes_receiver
            && resolved.self_convention == Some(mojito_ast::ast::ArgConvention::Var)
            && !obj_ty.is_type_parameter(self.ctx)
            && !self.is_movable(obj_ty)
        {
            return Err(TypeError::TraitNotSatisfied {
                param: format!("receiver of method '{method}'"),
                ty: obj_ty.display(self.printer()).to_string(),
                trait_name: "Movable".to_string(),
                reason: self
                    .trait_failure_reason(obj_ty, "Movable")
                    .or_else(|| Some("its 'Movable' conformance condition is false".to_string())),
            });
        }
        // An explicit destructor's `^` receiver is consumed where it lies.
        if resolved.consumes_receiver
            && matches!(object.kind, ExprKind::Transfer(_))
            && let Some(applied) = obj_ty.non_pointer_struct(self.ctx)
            && self
                .structs
                .get(applied.symbol.as_str())
                .is_some_and(|info| info.explicit_destructors.contains_key(method))
        {
            self.record_at(object.source_span()).destroyed_transfer = true;
        }
        Ok(())
    }

    /// Check the selected signature's arguments: consumption, origin
    /// solving, aliasing against each other and the receiver, and origin
    /// exclusivity. Returns the effective conventions and the origins the
    /// call solved.
    pub(super) fn check_method_arguments(
        &self,
        site: MethodCallSite<'_>,
        resolved: &MethodCallResolution,
    ) -> Result<(Vec<Option<ArgConvention>>, CallOrigins), TypeError> {
        let MethodCallSite {
            object,
            method,
            call,
            obj_ty,
            ..
        } = site;
        let MethodCallArguments { args, kwargs, .. } = call;
        for (index, slot) in resolved.slots.iter().enumerate() {
            let expression = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            let expected = resolved
                .param_types
                .get(index)
                .expect("selected method slot has a parameter type");
            let ty = self.infer_with_expected(expression, *expected, true)?;
            if let Some(ArgConvention::Var | ArgConvention::Deinit) =
                resolved.conventions.get(index).copied().flatten()
            {
                self.check_consuming_as(
                    expression,
                    ty,
                    &format!("argument {} to method '{}'", index + 1, method),
                    crate::checker::traits::ConsumeKind::Forward,
                )?;
            }
        }
        self.check_consuming_collected(
            resolved.variadic_convention == Some(ArgConvention::Var),
            &resolved.positional_overflow,
            args,
            &format!("method '{method}'"),
        )?;
        let arguments = resolved.arguments(method, args, kwargs);
        self.check_receiver_ref(object, &arguments, &resolved.references)
            .map_err(|error| {
                super::super::call_inference::name_ref_origin_mismatch(
                    error,
                    method,
                    &["self".to_string()],
                )
            })?;
        let (effective_conventions, origins) = self
            .solve_call_origins(&arguments, &resolved.references)
            .map_err(|error| {
                super::super::call_inference::name_ref_origin_mismatch(
                    error,
                    method,
                    &resolved.parameter_names,
                )
            })?;
        crate::checker::places::reject_transfer_into_mutable(
            method,
            &resolved.slots,
            &effective_conventions,
            args,
            kwargs,
        )?;
        self.bind_mutable_subscript_arguments(
            method,
            &resolved.slots,
            &effective_conventions,
            args,
            kwargs,
        )?;
        // The receiver's origin tail binds the struct's own binders in the
        // declared signature (`Self`, `RefBox[Self.o]`), whose slots fix
        // their own mutability; type parameters stay abstract there.
        let instance = obj_ty.non_pointer_struct(self.ctx).and_then(|applied| {
            let info = self.structs.get(applied.symbol.as_str())?;
            Some((applied, info))
        });
        let (tail_bindings, self_declared) = match instance {
            Some((applied, info)) => {
                let targs = self.held_arguments(&applied.args)?;
                let mut bindings = held(info.instance_substitution(&self.seam, &targs))?;
                bindings.govern(info.params.decls());
                held(
                    bindings
                        .infer_mutabilities(self.ctx, &|_, origin| self.rooted_mutability(origin)),
                )?;
                (
                    bindings,
                    held(self.seam.applied(&applied.symbol, &info.self_arguments()))?,
                )
            }
            None => (OriginBindings::default(), obj_ty),
        };
        let declared: Vec<AstType> = resolved
            .declared_params
            .iter()
            .map(|parameter| replace_struct_origins(self.ctx, *parameter, &tail_bindings))
            .collect();
        let collected = self.method_collected_arguments(resolved, args)?;
        self.check_argument_origin_exclusivity(
            &ExclusivityCallee {
                call: site.span,
                name: method,
                parameter_names: &resolved.parameter_names,
                declared: &declared,
                bound: &resolved.param_types,
                references: &resolved.references,
                accesses: std::borrow::Cow::Borrowed(&resolved.accesses),
                collected: Some(&collected),
                initializer: false,
            },
            Some(&ExclusivityReceiver {
                object,
                convention: resolved.self_convention,
                declared: replace_struct_origins(self.ctx, self_declared, &tail_bindings),
                bound: obj_ty,
            }),
            &effective_conventions,
            &resolved.slots,
            args,
            kwargs,
        )?;
        if resolved.self_convention == Some(ArgConvention::Mut) {
            self.check_mutable_receiver_carried_aliases(
                object,
                method,
                &resolved.parameter_names,
                &resolved.slots,
                args,
                kwargs,
            )?;
        }
        self.record_argument_borrows(
            &resolved.slots,
            &effective_conventions,
            resolved.gathered_arguments(),
            args,
            kwargs,
            Some((object, resolved.self_convention)),
        );
        self.record_abandoned_defaults(
            site.span,
            &resolved.slots,
            &effective_conventions,
            &resolved.param_types,
        );
        Ok((effective_conventions, origins))
    }

    /// The reference a `ref`-returning method hands back, over the receiver
    /// and the `origins` the call solved.
    pub(super) fn method_reference_result(
        &self,
        site: MethodCallSite<'_>,
        resolved: &MethodCallResolution,
        origins: CallOrigins,
    ) -> Result<Option<mojito_types::origin::RefTy>, TypeError> {
        let MethodCallSite {
            span,
            object,
            method,
            call,
            ..
        } = site;
        let MethodCallArguments { args, kwargs, .. } = call;
        let returned = self.call_reference_result(
            &resolved.arguments(method, args, kwargs),
            &resolved.references,
            origins,
            Some((object, resolved.self_convention)),
        )?;
        let Some(returned) = returned else {
            return Ok(None);
        };
        let reference = held(self.seam.reference_record(&RefType {
            referent: resolved.return_type.0,
            ..returned
        }))?;
        crate::checker::call_inference::reject_parametric_interior(
            Some(&reference),
            &reference.referent,
        )?;
        self.record_reference_result(span, reference.clone());
        // Iterator refinement: a `ref`-returning `__next__` satisfying a
        // by-value `Self.Element` contract is read out as a checked copy
        // (`CopyIteratorReference`). The generic body sees only the
        // by-value contract, so the monomorphized re-check must not
        // demand `ImplicitlyCopyable` where upstream sees no copy at all.
        if method == "__next__" && self.is_copyable(resolved.return_type) {
            self.copyable_reference_result_reads
                .borrow_mut()
                .insert(span.clone());
        }
        Ok(Some(reference))
    }
}
