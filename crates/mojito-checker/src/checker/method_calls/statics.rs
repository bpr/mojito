//! Static-method inference on plain and parameterized nominal types.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::lit::origin::{OriginKey, coerces_to};

/// What a static call bound its struct application to: the instance's
/// arguments and its bracket arguments' attributes, keyed by the struct's
/// declared parameters, as upstream's op carries the receiver's one binding.
#[derive(Default)]
pub(super) struct StaticReceiver {
    pub(super) arguments: Vec<PayloadTyArg>,
    pub(super) attributes: DeclaredAttributes,
}

impl Checker<'_> {
    /// The error for a static call through a type application no declared
    /// static answers. For `Pointer`, a bracket binding no origin is the
    /// partial application
    /// `Pointer[T, _]`: the pin looks the attribute up on it first, then
    /// fails to infer the parent struct's parameters for a static it
    /// declares.
    pub(in crate::checker) fn pointer_static_error(
        &self,
        tyname: &str,
        targs: &[mojito_ast::ast::ParamArg],
        method: &str,
    ) -> TypeError {
        if tyname != LangItem::Pointer.linked() {
            return TypeError::NoSuchMethod {
                object_type: format!("{tyname}[…]"),
                method: method.to_string(),
            };
        }
        let bracket = match self.pointer_bracket(targs) {
            Ok(bracket) => bracket,
            Err(error) => return error,
        };
        let declared_static = self
            .structs
            .get(tyname)
            .and_then(|info| info.methods.get(method))
            .is_some_and(|sigs| sigs.iter().any(|sig| !sig.has_self));
        if let (Some(element), None) = (&bracket.element, &bracket.origin) {
            return match method {
                "dangling" => dangling_renamed(),
                _ if declared_static => uninferred_parent_parameter(method, bracket.mutability),
                _ => TypeError::NoTypeAttribute {
                    type_name: format!(
                        "{}[{}, _]",
                        LangItem::Pointer.linked(),
                        self.spelled_type(*element)
                    ),
                    attribute: method.to_string(),
                },
            };
        }
        match (method, self.pointer_type(targs)) {
            // The pre-rename spelling is gone upstream and stays gone here.
            ("dangling", _) => dangling_renamed(),
            (_, Ok((ptr_ty, _))) => TypeError::NoSuchMethod {
                object_type: self.spelled_type(ptr_ty),
                method: method.to_string(),
            },
            (_, Err(error)) => error,
        }
    }

    /// Type a static method on a (possibly parametric) registered struct:
    /// `Dict[Int, Int].fromkeys(...)` (explicit `struct_targs` from a
    /// bracket receiver) or `Dict.fromkeys(keys, 0)` (empty `struct_targs`;
    /// the struct's parameters are inferred from the call's argument types).
    /// Mirrors the instance-receiver arm of [`Self::infer_method_call`]: the
    /// struct substitution applies first, method-level generics instantiate on
    /// the substituted signature, and overloads resolve through the shared
    /// scoring/selection machinery. Symbols stay template-owned
    /// (`method_lowered_name` + `self_instance_ty`); no instantiated owner is
    /// ever spelled.
    /// An instance method called through its type with the receiver as the
    /// first argument (`List[Int].__len__(xs)`, `Point.norm(p)`,
    /// `Int8.__add__(x, x)`), which current Mojo checks as the method call
    /// on that argument once it converts to the type. The type is spelled
    /// by its struct and bracket (whose explicit type arguments, when they
    /// resolve, must agree with the receiver's; a bare parametric struct
    /// takes the receiver's own), or denoted as `instance`
    /// (an alias's, a `type_of`'s), which a `SIMD` receiver matches
    /// exactly. An argument of another type that converts implicitly is
    /// the construction of the type from it (`Float64.__int__(2.5)`). The
    /// call then types as `xs.__len__()`, and the seal installs that call
    /// in place of the call through the type
    /// ([`mojito_checked::checked::NodeFacts::receiver_from_first_argument`]).
    pub(in crate::checker) fn infer_type_receiver_instance_call(
        &self,
        span: SourceSpan,
        (sname, struct_targs, application, instance): (
            &str,
            &[mojito_ast::ast::ParamArg],
            Option<SourceSpan>,
            Option<AstType>,
        ),
        method: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            parameterized_syntax,
            preserves_receiver_interiors,
        } = call;
        let Some((receiver, rest)) = args.split_first() else {
            unreachable!("type-receiver instance calls carry a receiver argument")
        };
        let info = self.structs.get(sname).ok_or_else(|| {
            TypeError::InvariantViolation(format!("struct '{sname}' was not registered"))
        })?;
        let actual = self.infer(receiver)?;
        let expected = if let Some(instance) = instance {
            Some(instance)
        } else if struct_targs.is_empty() {
            // A bare parametric struct's arguments are the receiver's own.
            (!info.params.takes_arguments(self.ctx))
                .then(|| self.struct_instance_type(sname, Vec::new()))
        } else {
            let bracket = self.struct_bracket(sname, struct_targs)?;
            let params = info.params.generator(self.ctx);
            let params = DeclaredParams::new(self.ctx, &params);
            self.resolve_explicit_use_params(
                sname,
                &params,
                (struct_targs, &bracket.explicit),
                &[],
                &[],
            )
            .ok()
            .map(|bound| {
                if let Some(application) = application {
                    self.record_declared_attributes(application, &bound.attributes);
                }
                let arguments = self.place_struct_bracket(info, bound.arguments, None, &bracket);
                self.struct_instance_type(sname, arguments)
            })
        };
        let compatible = match expected {
            None => actual
                .dyn_cast::<StructType>(self.ctx)
                .is_some_and(|applied| applied.symbol.as_str() == sname),
            Some(expected) if expected.is_simd(self.ctx) => {
                expected.is_equal_canon(self.ctx, actual)
            }
            Some(expected) => self.serves_as_receiver(actual, expected),
        };
        let converted = match expected {
            Some(expected) if !compatible => self.converted_receiver(receiver, actual, expected)?,
            _ => None,
        };
        if !compatible && converted.is_none() {
            return Err(TypeError::TypeMismatch {
                expected: expected.map_or_else(
                    || sname.to_string(),
                    |ty| ty.display(self.printer()).to_string(),
                ),
                found: actual.display(self.printer()).to_string(),
                context: format!("value passed to 'self' of '{sname}.{method}'"),
            });
        }
        let ty = self.infer_method_call(
            &span,
            converted.as_ref().unwrap_or(receiver),
            method,
            MethodCallArguments {
                param_args,
                args: rest,
                kwargs,
                parameterized_syntax,
                preserves_receiver_interiors,
            },
        )?;
        self.record_at(span).receiver_from_first_argument = true;
        Ok(ty)
    }

    /// Record what a static call's spelled receiver (`Pair[Self.U]` in
    /// `Pair[Self.U].count()`) bound, `receiver`, at the receiver
    /// expression: each bracket argument's attribute, and the instance it
    /// names as its type. No argument of such a call need carry the
    /// struct's parameters, so lowering hands the elaborator this type.
    pub(super) fn record_static_receiver(
        &self,
        object: &Expr,
        sname: &str,
        receiver: &StaticReceiver,
    ) {
        self.record_declared_attributes(object.source_span(), &receiver.attributes);
        if !receiver.arguments.is_empty() {
            self.record_at(object.source_span()).ty =
                Some(self.applied(sname, receiver.arguments.clone()));
        }
    }

    /// Whether a value of `actual` is the receiver of a method spelled through
    /// the instance `expected`: one struct at the same types, each origin one
    /// that converts to `expected`'s or that `expected` leaves unbound.
    fn serves_as_receiver(&self, actual: AstType, expected: AstType) -> bool {
        let ctx = self.ctx;
        let Some((actual, expected)) =
            (actual.dyn_cast::<StructType>(ctx)).zip(expected.dyn_cast::<StructType>(ctx))
        else {
            return false;
        };
        let types = |arguments: &[PayloadTyArg]| -> Vec<AstType> {
            (arguments.iter())
                .filter_map(|argument| match argument {
                    PayloadTyArg::Ty(ty) => Some(AstType(*ty)),
                    PayloadTyArg::Val(_) | PayloadTyArg::Origin { .. } => None,
                })
                .collect()
        };
        let (held, declared) = (types(&actual.args), types(&expected.args));
        let widens = |held: OriginKey, declared: OriginKey| {
            matches!(declared.get(ctx), OriginPayload::Unbound)
                || coerces_to(ctx, held, declared)
                || super::super::origins::is_immutable_cast_of(ctx, declared, held)
        };
        actual.symbol == expected.symbol
            && held.len() == declared.len()
            && (held.iter().zip(declared)).all(|(held, ty)| held.is_equal_canon(ctx, ty))
            && (actual.args.iter().zip(&expected.args)).all(|pair| match pair {
                (
                    PayloadTyArg::Origin { origin: held, .. },
                    PayloadTyArg::Origin {
                        origin: declared, ..
                    },
                ) => widens(*held, *declared),
                _ => true,
            })
    }

    /// The arguments of the instance a static's spelled receiver names
    /// (`Pair[Self.U]`), recording it as [`Self::record_static_receiver`]
    /// does when `record` is set.
    pub(super) fn static_receiver_arguments(
        &self,
        object: &Expr,
        sname: &str,
        struct_targs: &[mojito_ast::ast::ParamArg],
        record: bool,
    ) -> Result<Vec<PayloadTyArg>, TypeError> {
        let BoundParameters {
            arguments,
            attributes,
            ..
        } = self.resolve_struct_use_args(sname, struct_targs, &[], &[])?;
        let receiver = StaticReceiver {
            arguments,
            attributes,
        };
        if record {
            self.record_static_receiver(object, sname, &receiver);
        }
        Ok(receiver.arguments)
    }

    pub(super) fn infer_struct_static_method(
        &self,
        span: SourceSpan,
        sname: &str,
        receiver: (&[mojito_ast::ast::ParamArg], Option<AstType>),
        method: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        self.infer_struct_static_call(span, sname, receiver, method, call)
            .map(|(ty, _)| ty)
    }

    /// [`Self::infer_struct_static_method`], also returning what the
    /// selected static's binding of the struct application bound: the
    /// receiver's explicit arguments, those its argument types infer, and
    /// the declared defaults of the rest, with each spelled bracket
    /// argument's attribute.
    pub(super) fn infer_struct_static_call(
        &self,
        span: SourceSpan,
        sname: &str,
        (struct_targs, receiver): (&[mojito_ast::ast::ParamArg], Option<AstType>),
        method: &str,
        call: MethodCallArguments<'_>,
    ) -> Result<(AstType, StaticReceiver), TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            parameterized_syntax,
            ..
        } = call;
        let info = self.structs.get(sname).ok_or_else(|| {
            TypeError::InvariantViolation(format!("struct '{sname}' was not registered"))
        })?;
        // The receiver application binds over the struct's whole declared
        // list once, as construction does (`Span[Int, origin_of(xs)]`,
        // `V[origin_of(w)]`): the explicit origins are checked against the
        // arguments binding those slots once a static is selected.
        let bracket = self.struct_bracket(sname, struct_targs)?;
        let receiver_spelling = || {
            if struct_targs.is_empty() {
                sname.to_string()
            } else {
                format!("{sname}[…]")
            }
        };
        let signatures = info
            .methods
            .get(method)
            .ok_or_else(|| TypeError::NoSuchMethod {
                object_type: receiver_spelling(),
                method: method.to_string(),
            })?;
        let mut matches = Vec::new();
        // The signature behind each match (origin binding needs the declared
        // binders) and its binding of the struct application.
        let mut candidate_sigs: Vec<&MethodSig> = Vec::new();
        let mut candidate_struct_args: Vec<BoundParameters> = Vec::new();
        let mut candidate_instances: Vec<Vec<PayloadTyArg>> = Vec::new();
        let mut availability_failure = None;
        let single_candidate = signatures.iter().filter(|sig| !sig.has_self).count() == 1;
        for sig in signatures.iter().filter(|sig| !sig.has_self) {
            // Solve the struct's own parameters: explicit receiver arguments
            // bind first, the remainder unifies from the argument types (`H`
            // fills from its declared default). A sole candidate propagates
            // the solver's diagnostic (`WrongTypeArgCount`,
            // `CannotInferTypeParam`, ...) instead of collapsing it into a
            // generic no-overload failure.
            let bound = match self.static_struct_arguments(
                sname,
                method,
                sig,
                (struct_targs, &bracket, receiver),
                args,
                kwargs,
            ) {
                Ok(bound) => bound,
                // The call's own parameter list binds first: a run-time
                // value in it is the error, before the receiver's
                // inference, as at the pin.
                Err(error) if single_candidate => {
                    return Err(
                        match self.instantiate_method_generics(
                            &format!("{sname}.{method}"),
                            sig,
                            &sig.param_tys(self.ctx),
                            sig.variadic,
                            sig.kw_variadic,
                            param_args,
                            args,
                            kwargs,
                            None,
                        ) {
                            Err(dynamic @ TypeError::DynamicParameterValue) => dynamic,
                            _ => error,
                        },
                    );
                }
                Err(_) => continue,
            };
            let tyargs = &bound.arguments;
            // The explicit application's origin tail binds the struct's
            // origin binders in the member's signature, as a receiver's
            // type does (`View[origin_of(x)].same(p)` over `p: Pointer[T,
            // Self.o]`).
            let instance: Vec<PayloadTyArg> =
                self.place_struct_bracket(info, tyargs.iter().cloned(), None, &bracket);
            let at_instance = |ty: AstType| {
                self.resolve_assoc_ty(self.substitute_at_instance(ty, info, &instance))
            };
            let receiver_params: Vec<AstType> = (sig.param_tys(self.ctx).into_iter())
                .map(at_instance)
                .collect();
            let receiver_variadic = sig
                .variadic
                .as_ref()
                .map(|ty| self.substitute_variadic_at(*ty, info, tyargs))
                .map(|ty| self.resolve_assoc_ty(ty));
            let receiver_kw_variadic = (sig.kw_variadic.as_ref()).map(|ty| at_instance(*ty));
            // A default reading the struct's own binder (`[m: Int =
            // Self.n + 1]`) reads the receiver's argument, as a method
            // call's does.
            let at_receiver = self.method_decls_at_receiver(sig, info, tyargs);
            // The sole candidate's failed instantiation is the call's
            // diagnostic, as at the pin.
            let instantiated = match self.instantiate_method_generics(
                &format!("{sname}.{method}"),
                at_receiver.as_ref().unwrap_or(sig),
                &receiver_params,
                receiver_variadic,
                receiver_kw_variadic,
                param_args,
                args,
                kwargs,
                None,
            ) {
                Ok(instantiation) => instantiation,
                Err(error) if single_candidate => return Err(error),
                Err(_) => continue,
            };
            let references = instantiated.references(self, sig, Some((&info.params, &instance)));
            let solved = self
                .solved_static_origins(
                    (sname, method, sig),
                    (info, &bracket, receiver),
                    &instantiated.params,
                    args,
                    kwargs,
                )
                .map(|origins| {
                    let arguments = tyargs.iter().cloned();
                    let mutabilities = &bracket.mutabilities;
                    self.place_struct_origins(&info.params, arguments, origins, mutabilities)
                });
            let declared_ret = instantiated.bound_result(
                self,
                self.substitute_at_instance(
                    sig.result_ty(self.ctx),
                    info,
                    solved.as_ref().unwrap_or(&instance),
                ),
            );
            let enclosing = info.instance_substitution(self.ctx, &instance);
            let accesses = instantiated.bound_accesses(self.ctx, &sig.accesses, &enclosing);
            let MethodInstantiation {
                params,
                variadic,
                kw_variadic,
                subst: method_subst,
                arguments: method_arguments,
                declared: declared_arguments,
                values: call_values,
                attributes: bracket_attributes,
                ..
            } = instantiated;
            let instantiation = method_instantiation_arguments(self.ctx, sig, &method_arguments);
            let declared_instantiation =
                method_declared_arguments(self.ctx, sig, &method_arguments, &declared_arguments);
            let struct_params = info.params.generator(self.ctx);
            let struct_params = DeclaredParams::new(self.ctx, &struct_params);
            if let Err(failure) = self.method_constraint_result(
                sig,
                declared_instantiation
                    .as_deref()
                    .unwrap_or(&method_arguments),
                &struct_params,
                tyargs,
            ) {
                if single_candidate
                    && availability_failure.is_none()
                    && self
                        .score_method_call(sig, &params, variadic, kw_variadic, args, kwargs)
                        .is_ok()
                {
                    availability_failure = Some(failure.reason(self.printer()));
                }
                continue;
            }
            if let Ok(scored) =
                self.score_method_call(sig, &params, variadic, kw_variadic, args, kwargs)
            {
                let expanded = super::super::generics::expand_solved_packs(
                    self.ctx,
                    declared_ret,
                    &sig.declared,
                    &method_arguments,
                );
                let return_type = self.close_method_values(
                    method_subst.rebound_type(self.ctx, expanded),
                    &call_values,
                );
                let error = sig.error.as_ref().map(|error| {
                    let error = self.substitute_at(*error, info, tyargs);
                    method_subst.rebound_type(self.ctx, error)
                });
                candidate_sigs.push(sig);
                matches.push(MethodCallResolution {
                    conversion_score: scored.rank,
                    simd_erasures: scored.simd_erasures,
                    slots: scored.slots,
                    positional_overflow: scored.positional_overflow,
                    keyword_overflow: scored.keyword_overflow,
                    variadic_element: variadic,
                    variadic_convention: sig.variadic_convention,
                    variadic_name: sig.variadic_name.clone(),
                    keyword_element: kw_variadic,
                    conventions: sig.conventions.clone(),
                    self_convention: sig.self_convention,
                    return_type,
                    result_adapter: None,
                    raises: sig.raises,
                    error,
                    mutates_receiver: false,
                    consumes_receiver: false,
                    lowered_name: if sig.overload.is_some() {
                        Some(self.method_symbol(sname, method, sig))
                    } else if parameterized_syntax {
                        Some(format!("{sname}.{method}"))
                    } else {
                        None
                    },
                    references,
                    param_types: params,
                    param_decls: sig.declared.clone(),
                    instantiation,
                    declared_instantiation,
                    parameter_names: sig.names.clone(),
                    view_return_interior: sig.view_return_interior.clone(),
                    view_return: sig.view_return.clone(),
                    declared_return: None,
                    declared_params: sig.param_tys(self.ctx),
                    accesses,
                    bracket_attributes,
                    refined_bound: None,
                });
                candidate_instances.push(solved.unwrap_or_else(|| {
                    let arguments = bound.arguments.iter().cloned();
                    self.place_struct_bracket(info, arguments, receiver, &bracket)
                }));
                candidate_struct_args.push(bound);
            }
        }
        if matches.is_empty()
            && let Some(message) = availability_failure
        {
            return Err(TypeError::BadCall {
                func: format!("{sname}.{method}"),
                reason: message,
            });
        }
        let selected =
            select_method_overload_index(&matches, None).map_err(|kind| TypeError::BadCall {
                func: format!("{sname}.{method}"),
                reason: match kind {
                    OverloadSelect::NoMatch => "no overload matches the supplied arguments",
                    OverloadSelect::Ambiguous => "ambiguous overloaded call",
                }
                .to_string(),
            })?;
        // The selected static's binding of the struct application is the
        // receiver's one binding, which every record below reads.
        let bound = candidate_struct_args.swap_remove(selected);
        let receiver_binding = StaticReceiver {
            arguments: candidate_instances.swap_remove(selected),
            attributes: bound.attributes,
        };
        self.finish_static_call(
            span,
            (sname, method),
            (matches.swap_remove(selected), candidate_sigs[selected]),
            &info.params,
            &bracket.bound,
            call,
        )
        .map(|ty| (ty, receiver_binding))
    }

    /// Complete a call of the static `selected`, of the signature `sig`:
    /// record what its bracket and its arguments solved its own parameters
    /// to, bind the struct's origin parameters from `ref [Self.o]` arguments
    /// (a static returning `V[Self.o]` is a constructor in all but name — the
    /// explicit origins are checked against those arguments and the result
    /// keeps them lent), retain `mut`/`ref` caller places and alias-check as
    /// an instance call does (statics return before that shared tail), then
    /// record the selected conversions, symbol, and error effect.
    pub(super) fn finish_static_call(
        &self,
        span: SourceSpan,
        (sname, method): (&str, &str),
        (selected, sig): (MethodCallResolution, &MethodSig),
        struct_params: &TableParams,
        explicit_origins: &[crate::checker::BoundOrigin],
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            parameterized_syntax,
            ..
        } = call;
        self.record_declared_attributes(span.clone(), &selected.bracket_attributes);
        self.type_runtime_param_args(param_args, &selected.bracket_attributes.source_order())?;
        if parameterized_syntax {
            self.record_at(span.clone()).parameterized_method_call =
                Some(selected.param_decls.handle());
        }
        // A generic static records its instantiation, as an instance call
        // does: the elaborator instantiates its template per call.
        if let Some(arguments) = &selected.instantiation {
            self.record_dtype_parameter_arguments(param_args, arguments);
            self.record_at(span.clone()).method_instantiation =
                Some(selected.whole_instantiation().unwrap_or_default().to_vec());
            self.record_folded_bracket_attributes(
                &span,
                &crate::checker::call_inference::folded_parameter_attributes(
                    self.ctx,
                    &selected.param_decls,
                    param_args,
                    arguments,
                ),
            );
        }
        let param_types = &selected.param_types;
        let mut declared = selected.declared_params.clone();
        let mut accesses = selected.accesses.clone();
        if (0..sig.arguments.len()).any(|index| sig.owner_origin_binder(self.ctx, index).is_some())
            || !explicit_origins.is_empty()
        {
            let mut bound_slots = Vec::new();
            let mut arg_tys = Vec::new();
            for (index, slot) in selected.slots.iter().enumerate() {
                let expression = match slot {
                    ArgSlot::Positional(position) => &args[*position],
                    ArgSlot::Keyword(position) => &kwargs[*position].value,
                    ArgSlot::Default => continue,
                };
                bound_slots.push((index, expression, param_types[index]));
                arg_tys.push(self.infer(expression)?);
            }
            let bindings = self.bind_constructor_origins(
                sname,
                method,
                struct_params,
                sig,
                &bound_slots,
                &arg_tys,
                crate::checker::origins::StructApplication {
                    origins: explicit_origins,
                    mutabilities: &[],
                    own: &[],
                },
            )?;
            declared = declared
                .iter()
                .map(|parameter| bindings.bind(self.ctx, *parameter))
                .collect();
            // An own binder is bound already, to an origin whose ids are the
            // caller's; a refinement whose binder stays open refines nothing.
            if super::super::origins::declared_origin_binders(self.ctx, &sig.declared)
                .next()
                .is_none()
            {
                accesses =
                    super::super::origins::bind_access_contract(self.ctx, &accesses, &|id| {
                        bindings.bound.origins.get(&id).copied()
                    });
            }
            self.record_constructor_reference_borrows(&span, &selected.references, &selected.slots);
        }
        self.check_consuming_collected(
            selected.variadic_convention == Some(ArgConvention::Var),
            &selected.positional_overflow,
            args,
            &format!("method '{method}'"),
        )?;
        // `mut`/`ref` arguments keep their caller places and alias-check as
        // on an instance call (statics return before that shared tail). A
        // static has no receiver, so its return origin names argument slots
        // exactly as a free function's does.
        let arguments = selected.arguments(method, args, kwargs);
        let (effective_conventions, returned) = self
            .solve_call_origins(&arguments, &selected.references)
            .and_then(|(effective, origins)| {
                let returned =
                    self.call_reference_result(&arguments, &selected.references, origins, None)?;
                Ok((effective, returned))
            })
            .map_err(|error| {
                super::super::call_inference::name_ref_origin_mismatch(
                    error,
                    method,
                    &selected.parameter_names,
                )
            })?;
        let returned = match returned {
            Some(returned) => {
                let reference = over(returned, selected.return_type);
                self.record_at(span.clone()).reference_result = Some(reference.clone());
                Some(reference)
            }
            None => None,
        };
        for (index, slot) in selected.slots.iter().enumerate() {
            let expression = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            let Some(parameter) = selected.param_types.get(index) else {
                continue;
            };
            let ty = self.infer_with_expected(expression, *parameter, true)?;
            if let Some(ArgConvention::Var | ArgConvention::Deinit) =
                selected.conventions.get(index).copied().flatten()
            {
                self.check_consuming_as(
                    expression,
                    ty,
                    &format!("argument {} to method '{}'", index + 1, method),
                    crate::checker::traits::ConsumeKind::Forward,
                )?;
            }
        }
        let collected = self.method_collected_arguments(&selected, args)?;
        self.check_argument_origin_exclusivity(
            &ExclusivityCallee {
                call: &span,
                name: method,
                parameter_names: &selected.parameter_names,
                declared: &declared,
                bound: &selected.param_types,
                references: &selected.references,
                accesses: std::borrow::Cow::Borrowed(&accesses),
                collected: Some(&collected),
                initializer: false,
            },
            None,
            &effective_conventions,
            &selected.slots,
            args,
            kwargs,
        )?;
        self.record_call_conventions(
            &span,
            &selected.slots,
            &effective_conventions,
            &self.declared_slots(
                &selected.conventions,
                &selected.declared_params,
                &selected.param_types,
            ),
            selected.gathered_arguments(),
        );
        self.record_argument_borrows(
            &selected.slots,
            &effective_conventions,
            selected.gathered_arguments(),
            args,
            kwargs,
            None,
        );
        self.record_selected_method_conversions(method, &selected, args, kwargs)?;
        if let Some(target) = selected.lowered_name.clone() {
            self.record_at(span.clone()).overload_target = Some(target);
        }
        let raises = selected.raises.then(|| self.raised_type(selected.error));
        self.record_static_call_contract(
            &span,
            param_args,
            &selected,
            super::call_contract::SelectedMethodCall {
                target: selected
                    .lowered_name
                    .clone()
                    .unwrap_or_else(|| format!("{sname}.{method}")),
                raises,
                receiver_convention: None,
                conventions: effective_conventions,
                reference_result: returned,
                boundary: mojito_checked::checked::CheckedCallBoundary::default(),
            },
        );
        if let Some(error) = raises {
            self.require_call_error(
                span,
                format!("call to raising method '{sname}.{method}'"),
                error,
            )?;
        }
        Ok(selected.return_type)
    }

    /// Solve a struct's compile-time parameters for a static-method call:
    /// bind the receiver's explicit `[…]` arguments and unify the remainder
    /// from the call's argument types against the method's *unsubstituted*
    /// parameter patterns (the same shape `resolve_use_params` serves for
    /// constructors). Slot matching mirrors `instantiate_method_generics` so
    /// keyword and variadic arguments contribute their patterns too.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn static_struct_arguments(
        &self,
        sname: &str,
        method: &str,
        sig: &MethodSig,
        (struct_targs, bracket, receiver): (
            &[mojito_ast::ast::ParamArg],
            &crate::checker::type_resolution::StructBracket,
            Option<AstType>,
        ),
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<BoundParameters, TypeError> {
        let matched = static_slots(sig, args, kwargs)
            .map_err(|error| error.into_type_error(&format!("{sname}.{method}")))?;
        let mut patterns = Vec::new();
        let mut actuals = Vec::new();
        for (index, slot) in matched.slots.iter().enumerate() {
            let expression = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            patterns.push(sig.value_ty(self.ctx, index));
            actuals.push(self.infer(expression)?);
        }
        // A forwarded pack that is still a parameter (`*args`) solves no
        // struct parameter: the collector binds it whole.
        if let Some(element) = sig.variadic.as_ref() {
            for position in matched.positional_overflow {
                if self.forwarded_pack(&args[position]).is_some() {
                    continue;
                }
                patterns.push(*element);
                actuals.push(self.infer(&args[position])?);
            }
        }
        if let Some(element) = sig.kw_variadic.as_ref() {
            for position in matched.keyword_overflow {
                patterns.push(*element);
                actuals.push(self.infer(&kwargs[position].value)?);
            }
        }
        if receiver.is_none() {
            self.reject_uninferred_struct_origins(sname, method, bracket, (&patterns, sig))?;
        }
        // A receiver bound to its instance solves the struct's parameters
        // as a construction's instance does.
        let (patterns, actuals) =
            self.constructed_unification(sname, receiver, &patterns, &actuals);
        let params = self.struct_params(sname);
        let params =
            (params.as_deref()).map_or_default(|params| DeclaredParams::new(self.ctx, params));
        self.resolve_explicit_use_params(
            sname,
            &params,
            (struct_targs, &bracket.explicit),
            &patterns,
            &actuals,
        )
    }

    /// The origin each origin parameter of the struct `info` takes at a call
    /// of its static `sig` through an application (`bracket`) leaving one to
    /// inference, solved from the arguments as a construction solves them
    /// (`View.make(z)` over `ref[Self.o] x`).
    ///
    /// `param_types` are the call's parameter types. `None` when the
    /// application binds every one, when `receiver` does, or when the
    /// arguments do not solve them, which [`Self::finish_static_call`]
    /// reports for the selected static.
    fn solved_static_origins(
        &self,
        (sname, method, sig): (&str, &str, &MethodSig),
        (info, bracket, receiver): (
            &crate::checker::StructInfo,
            &crate::checker::type_resolution::StructBracket,
            Option<AstType>,
        ),
        param_types: &[AstType],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Vec<OriginKey>> {
        let open = |origin: &OriginKey| matches!(origin.get(self.ctx), OriginPayload::Unbound);
        if receiver.is_some() || !bracket.origins.iter().any(open) {
            return None;
        }
        let slots = static_slots(sig, args, kwargs).ok()?.slots;
        let (bound, actuals): (Vec<_>, Vec<_>) = (slots.iter().enumerate())
            .filter_map(|(index, slot)| {
                let expression = match slot {
                    ArgSlot::Positional(position) => &args[*position],
                    ArgSlot::Keyword(position) => &kwargs[*position].value,
                    ArgSlot::Default => return None,
                };
                let actual = self.infer(expression).ok()?;
                Some(((index, expression, *param_types.get(index)?), actual))
            })
            .unzip();
        let application = bracket.application(&[]);
        let bindings = self
            .bind_constructor_origins(
                sname,
                method,
                &info.params,
                sig,
                &bound,
                &actuals,
                application,
            )
            .ok()?;
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        Some(bindings.applied_origins(self.ctx, &params, &bracket.origins))
    }

    /// Reject a static call through `sname` whose application (`bracket`)
    /// leaves an origin binder of the struct unbound that neither a
    /// parameter type the call's arguments bind (`patterns`) nor a `ref
    /// [Self.o]` convention of the method (`sig`) names, as upstream fails
    /// to infer a parent struct's parameter the call's arguments cannot
    /// bind, in upstream's words
    /// ([`crate::checker::origins::uninferred_origin_parameter`]).
    pub(super) fn reject_uninferred_struct_origins(
        &self,
        sname: &str,
        method: &str,
        bracket: &crate::checker::type_resolution::StructBracket,
        (patterns, sig): (&[AstType], &MethodSig),
    ) -> Result<(), TypeError> {
        let Some(info) = self.structs.get(sname) else {
            return Ok(());
        };
        let origin_bound = |id: OriginParamId| {
            bracket
                .explicit
                .origins()
                .iter()
                .any(|spelled| spelled.id == id)
                || bracket
                    .origins
                    .iter()
                    .zip(crate::checker::origins::declared_origin_binders(
                        self.ctx,
                        &info.params,
                    ))
                    .any(|(origin, slot)| slot == id && !self.is_unbound(*origin))
                || patterns.iter().any(|pattern| {
                    crate::checker::origins::names_origin_binder_in(self.ctx, *pattern, &|named| {
                        named == id
                    })
                })
                || (0..sig.arguments.len())
                    .filter_map(|index| sig.owner_origin_binder(self.ctx, index))
                    .any(|(binder, _)| binder == id)
        };
        crate::checker::origins::uninferred_origin_parameter(
            self.ctx,
            &info.params,
            &origin_bound,
            &|binder| bracket.mutabilities.iter().any(|(id, _)| id == binder),
        )
        .map_or(Ok(()), |parameter| {
            Err(TypeError::BadCall {
                func: method.to_string(),
                reason: format!(
                    "failed to infer parameter '{parameter}' of parent struct '{sname}'"
                ),
            })
        })
    }
}

/// The pre-rename `Pointer.dangling()` spelling, gone upstream.
fn dangling_renamed() -> TypeError {
    TypeError::Unsupported(
        "'dangling()' was renamed in Mojo; use 'Pointer[T, origin].unsafe_dangling()'".to_string(),
    )
}

/// A static call through the partial application `Pointer[T, _]`: the pin
/// infers `mut` first, then the origin a `mut=` literal leaves open.
fn uninferred_parent_parameter(method: &str, mutability: Option<bool>) -> TypeError {
    let parameter = if mutability.is_some() {
        "origin"
    } else {
        "mut"
    };
    TypeError::BadCall {
        func: method.to_string(),
        reason: format!("failed to infer parameter '{parameter}' of parent struct 'Pointer'"),
    }
}

/// How a call passing `args` and `kwargs` fills the slots of the static `sig`.
fn static_slots(
    sig: &MethodSig,
    args: &[Expr],
    kwargs: &[mojito_ast::ast::KwArg],
) -> Result<mojito_ast::call::CallSlots, mojito_ast::call::MatchError> {
    let keyword_names: Vec<_> = kwargs
        .iter()
        .filter(|argument| !argument.is_forwarded())
        .map(|arg| arg.name.as_str())
        .collect();
    match_call_slots(
        &sig.names,
        &sig.required,
        sig.positional_only,
        sig.keyword_only,
        args.len(),
        &keyword_names,
        CallVariadics {
            positional: sig.variadic.is_some(),
            keyword: sig.kw_variadic.is_some(),
        },
    )
}
