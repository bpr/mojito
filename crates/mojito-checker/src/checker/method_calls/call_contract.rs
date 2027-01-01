//! Recording a selected method call's checked contract.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

/// What `infer_method_call` solved about a selected call beyond its
/// resolution, recorded into the checked call contract.
pub(super) struct SelectedMethodCall {
    pub(super) target: String,
    pub(super) raises: Option<AstType>,
    pub(super) receiver_convention: Option<ArgConvention>,
    pub(super) conventions: Vec<Option<ArgConvention>>,
    /// The type of the reference it returns, a `!lit.ref`.
    pub(super) reference_result: Option<RefType>,
    pub(super) boundary: mojito_checked::checked::CheckedCallBoundary,
}

/// Each argument slot's convention, `None` for the default `read`.
pub(in crate::checker) type SlotConventions<'a> = &'a [Option<ArgConvention>];

/// What a direct call of a declared `def`, or a construction, bound where
/// it stands in a compile-time position: each slot's source and solved
/// parameter type, the run its collector gathers, its own compile-time
/// arguments over its whole declared list, and its result.
pub(in crate::checker) struct BoundCall<'a> {
    pub(in crate::checker) slots: &'a [ArgSlot],
    /// The parameter type each slot binds, solved.
    pub(in crate::checker) param_types: &'a [AstType],
    /// Each slot's declared convention.
    pub(in crate::checker) conventions: &'a [Option<ArgConvention>],
    /// Each slot's convention as the call's origins solved it.
    pub(in crate::checker) effective: &'a [Option<ArgConvention>],
    pub(in crate::checker) by_address: &'a [bool],
    /// Each positional argument its collector gathers, at the type it binds.
    pub(in crate::checker) gathered: Vec<(usize, AstType)>,
    pub(in crate::checker) collector_convention: Option<ArgConvention>,
    /// The callee's whole declared list, as a fact records it.
    pub(in crate::checker) param_decls: Option<AstType>,
    pub(in crate::checker) instantiated_args: Vec<PayloadTyArg>,
    /// The value it returns, the referent of a reference result.
    pub(in crate::checker) result: AstType,
    /// The type of the reference it returns, a `!lit.ref`.
    pub(in crate::checker) reference_result: Option<RefType>,
    pub(in crate::checker) raises: Option<AstType>,
}

/// The occurrence of a call the check makes of `expression`'s value, which no node
/// holds: its `ordinal` is past every one a desugar derives, so the call's facts
/// never meet the expression's own. Whoever makes the call takes its contract off it
/// ([`Checker::take_call`]).
pub(in crate::checker) fn call_of_its_own(expression: &Expr, ordinal: u32) -> SourceSpan {
    SourceSpan::syntax(
        expression.source.clone(),
        expression.span,
        SyntaxId::derived(expression.syntax_id, ordinal),
    )
}

impl Checker<'_> {
    /// The contract a direct call or a construction bound to `target`
    /// ([`BoundCall`]), held for its application in a compile-time
    /// position, as upstream's `emitCallInParamContext` wraps the call its
    /// `CallEmitter` bound in `#pop.apply`. The call has no receiver, and an
    /// application carries no run-time argument boundary.
    pub(in crate::checker) fn bound_call_contract(
        &self,
        target: String,
        bound: BoundCall<'_>,
    ) -> mojito_checked::checked::CheckedCallContract {
        use mojito_checked::checked::{CheckedCallArgument, CheckedCallArgumentSource};
        let BoundCall {
            slots,
            param_types,
            conventions,
            effective,
            by_address,
            gathered,
            collector_convention,
            param_decls,
            instantiated_args,
            result,
            reference_result,
            raises,
        } = bound;
        let collector = collector_convention
            .filter(|convention| matches!(convention, ArgConvention::Var | ArgConvention::Deinit));
        let mut arguments = Vec::with_capacity(slots.len() + gathered.len());
        for (index, slot) in slots.iter().enumerate() {
            arguments.push(CheckedCallArgument {
                source: match slot {
                    ArgSlot::Positional(position) => {
                        CheckedCallArgumentSource::Positional(*position)
                    }
                    ArgSlot::Keyword(position) => CheckedCallArgumentSource::Keyword(*position),
                    ArgSlot::Default => CheckedCallArgumentSource::Default,
                },
                parameter_ty: self.held_parameter(param_types.get(index)),
                requires_place: matches!(
                    conventions.get(index).copied().flatten(),
                    Some(ArgConvention::Mut | ArgConvention::Ref)
                ),
                convention: effective.get(index).copied().flatten(),
                by_address: by_address.get(index).copied().unwrap_or(false),
            });
        }
        for (position, parameter) in gathered {
            arguments.push(CheckedCallArgument {
                source: CheckedCallArgumentSource::Positional(position),
                parameter_ty: parameter,
                requires_place: false,
                convention: collector,
                by_address: false,
            });
        }
        let (result_ty, reference_result) = self.held_result(result, reference_result);
        mojito_checked::checked::CheckedCallContract {
            target,
            raises,
            result_ty,
            result_adapter: None,
            receiver_requires_place: false,
            receiver_elided: false,
            receiver_convention: None,
            arguments,
            captures: Vec::new(),
            reference_result,
            parameter_arguments: Vec::new(),
            param_decls,
            instantiated_args,
            boundary: mojito_checked::checked::CheckedCallBoundary::default(),
            refined_bound: None,
            raise_conversion: None,
        }
    }

    /// Hold the contract the call at `span` of the `def` `name` bound
    /// ([`Self::bound_call_contract`]) for [`Self::infer_call`] to name and
    /// record, where the call stands in a compile-time position: each slot
    /// at its solved parameter type `bound` (`declared` before the solve),
    /// the run its collector `gathered` (`None` when one has no element to
    /// take it, which records nothing) taken under its convention, its own arguments over its whole declared list, and its
    /// result, read through `reference` for a reference result. A `Never`
    /// error raises nothing.
    pub(in crate::checker) fn stash_direct_call(
        &self,
        (span, name): (&SourceSpan, &str),
        (slots, declared, bound, conventions, effective): (
            &[ArgSlot],
            &[AstType],
            &[AstType],
            SlotConventions<'_>,
            SlotConventions<'_>,
        ),
        (gathered, collector_convention): (Option<Vec<(usize, AstType)>>, Option<ArgConvention>),
        (param_decls, instantiated_args): (Option<AstType>, &[PayloadTyArg]),
        (result, reference, raises): (AstType, Option<&RefType>, Option<AstType>),
    ) {
        let Some(gathered) = gathered.filter(|_| !self.crosses_to_runtime()) else {
            return;
        };
        let by_address = self.declared_by_address_slots(conventions, declared, bound);
        let contract = self.bound_call_contract(
            name.to_string(),
            BoundCall {
                slots,
                param_types: bound,
                conventions,
                effective,
                by_address: &by_address,
                gathered,
                collector_convention,
                param_decls,
                instantiated_args: instantiated_args.to_vec(),
                result,
                reference_result: reference.map(|reference| over(reference.clone(), result)),
                raises: raises.filter(|error| !self.is_never(*error)),
            },
        );
        self.bound_direct_calls
            .borrow_mut()
            .insert(span.clone(), contract);
    }

    /// Record `contract`, a direct call's ([`Self::bound_call_contract`]),
    /// at `span`, with the explicit compile-time arguments `param_args`
    /// its bracket bound, where the call stands in a compile-time position.
    /// A run-time direct call is lowered from its own records, so it
    /// records none.
    pub(in crate::checker) fn record_direct_call_contract(
        &self,
        span: &SourceSpan,
        param_args: &[mojito_ast::ast::ParamArg],
        mut contract: mojito_checked::checked::CheckedCallContract,
    ) {
        if self.crosses_to_runtime() {
            return;
        }
        contract.parameter_arguments = checked_parameter_arguments(
            param_args,
            &self
                .fact(span, |facts| facts.parameter_attributes.as_ref())
                .unwrap_or_default(),
        );
        self.use_at(span.clone()).applied_call = Some(Box::new(contract));
    }

    /// Take the contract of the call checked at `call` ([`call_of_its_own`]) off its
    /// record, and the interiors the call ends. The contract then holds the
    /// conversion of its error too, which any other call's node holds.
    pub(in crate::checker) fn take_call(
        &self,
        call: &SourceSpan,
        what: &str,
    ) -> Result<
        (
            mojito_checked::checked::CheckedCallContract,
            Vec<mojito_checked::checked::InteriorInvalidation>,
        ),
        TypeError,
    > {
        let ended = self.emitter.borrow().invalidations(call);
        let facts = self.emitter.borrow_mut().remove(call).unwrap_or_default();
        self.remove_occurrence_facts(call);
        let mut contract = *facts.selected_call.ok_or_else(|| {
            TypeError::InvariantViolation(format!("{what} lost its selected call contract"))
        })?;
        contract.raise_conversion = facts.raise_conversion;
        Ok((contract, ended))
    }

    /// Retain the complete selected-call payload independently of the
    /// compatibility adjustment slot. This is the authoritative handoff for
    /// nominal subscripts, and lets reference results coexist with descriptor
    /// and capture metadata at one source expression.
    pub(super) fn record_selected_method_call(
        &self,
        site: MethodCallSite<'_>,
        resolved: &MethodCallResolution,
        selected: SelectedMethodCall,
    ) {
        let MethodCallSite {
            span,
            object,
            method,
            call,
            obj_ty,
        } = site;
        let MethodCallArguments {
            param_args,
            args,
            kwargs,
            ..
        } = call;
        let SelectedMethodCall {
            target,
            raises,
            receiver_convention,
            conventions,
            reference_result,
            boundary,
        } = selected;
        let receiver_elided = self.receiver_is_elided(obj_ty, method, &target);
        let by_address = self.declared_by_address_slots(
            &resolved.conventions,
            &resolved.declared_params,
            &resolved.param_types,
        );
        let arguments = self.checked_call_arguments(resolved, &conventions, &by_address);
        // A capturing closure bound to a compile-time callable parameter
        // runs while the call is active, as a runtime callable argument does,
        // and a closure's own `__call__` runs it, as a call through it does.
        let called_closure =
            (method == "__call__" && self.is_closure_storage(obj_ty)).then_some(obj_ty);
        let attributes = self.recorded_bracket_attributes(span);
        let argument_types = called_closure.into_iter().chain(
            super::super::runtime_param_arg_expressions(param_args, &attributes)
                .into_iter()
                .chain(args)
                .chain(kwargs.iter().map(|argument| &argument.value))
                .filter_map(|expression| self.type_at(&expression.source_span())),
        );
        let captures = self.call_capture_effects(argument_types);
        let parameter_arguments = checked_parameter_arguments(
            param_args,
            &self
                .fact(span, |facts| facts.parameter_attributes.as_ref())
                .unwrap_or_default(),
        );
        if reference_result.is_none() && !captures.is_empty() {
            self.record_capture_accesses(span.clone(), &captures);
        }
        let declared_return = resolved.declared_return;
        let return_type = self.rebase_self_place_pointer(
            self.rebase_self_struct_result(resolved.return_type, object),
            object,
            declared_return,
        );
        if reference_result.is_none() && captures.is_empty() {
            self.record_view_result(site, resolved, return_type);
        }
        let return_type = self.bind_call_result_origins(span, return_type);
        if reference_result.is_none() {
            self.record_at(span.clone()).declared_result = declared_return;
            self.settle_passing(span);
        }
        let (result_ty, reference_result) = self.held_result(return_type, reference_result);
        self.record_at(span.clone()).selected_call =
            Some(Box::new(mojito_checked::checked::CheckedCallContract {
                target,
                raises,
                result_ty,
                result_adapter: resolved.result_adapter,
                receiver_requires_place: matches!(
                    resolved.self_convention,
                    Some(ArgConvention::Mut | ArgConvention::Ref)
                ),
                receiver_elided,
                receiver_convention,
                arguments,
                captures,
                reference_result,
                parameter_arguments,
                param_decls: resolved.param_decls.recorded(self.ctx),
                instantiated_args: resolved.whole_instantiation().unwrap_or_default().to_vec(),
                boundary,
                refined_bound: resolved.refined_bound.clone(),
                raise_conversion: None,
            }));
    }

    /// Record the contract a static call through its type (`P[3].twice(5)`,
    /// `S.app[inc](7)`) bound, where the call stands in a compile-time
    /// position: there the bound call is what its application applies, as
    /// upstream's `emitCallInParamContext` wraps the call its `CallEmitter`
    /// bound in `#pop.apply`. A run-time static call is lowered from its
    /// own records, so it records none. The call has no receiver, and an
    /// application carries no run-time argument boundary.
    pub(super) fn record_static_call_contract(
        &self,
        span: &SourceSpan,
        param_args: &[mojito_ast::ast::ParamArg],
        resolved: &MethodCallResolution,
        selected: SelectedMethodCall,
    ) {
        if self.crosses_to_runtime() {
            return;
        }
        let SelectedMethodCall {
            target,
            raises,
            conventions,
            reference_result,
            ..
        } = selected;
        let by_address = self.declared_by_address_slots(
            &resolved.conventions,
            &resolved.declared_params,
            &resolved.param_types,
        );
        let parameter_arguments = checked_parameter_arguments(
            param_args,
            &self
                .fact(span, |facts| facts.parameter_attributes.as_ref())
                .unwrap_or_default(),
        );
        let (result_ty, reference_result) =
            self.held_result(resolved.return_type, reference_result);
        let arguments = self.checked_call_arguments(resolved, &conventions, &by_address);
        self.use_at(span.clone()).applied_call =
            Some(Box::new(mojito_checked::checked::CheckedCallContract {
                target,
                raises,
                result_ty,
                result_adapter: None,
                receiver_requires_place: false,
                receiver_elided: false,
                receiver_convention: None,
                arguments,
                captures: Vec::new(),
                reference_result,
                parameter_arguments,
                param_decls: resolved.param_decls.recorded(self.ctx),
                instantiated_args: resolved.whole_instantiation().unwrap_or_default().to_vec(),
                boundary: mojito_checked::checked::CheckedCallBoundary::default(),
                refined_bound: None,
                raise_conversion: None,
            }));
    }

    /// A `@staticmethod` reached through an instance takes no receiver: the
    /// lowering evaluates the receiver for its effect and calls the static
    /// symbol with the arguments alone.
    fn receiver_is_elided(&self, obj_ty: AstType, method: &str, target: &str) -> bool {
        match self.nominal_struct(obj_ty) {
            Some(applied) => self
                .structs
                .get(self.ctx, applied.symbol.as_str())
                .is_some_and(|info| {
                    info.methods.get(method).is_some_and(|signatures| {
                        // The target spells the overload symbol only when
                        // the name is overloaded (see `lowered_name` above).
                        let name = applied.symbol.as_str();
                        let self_ty = self.self_instance_ty(name);
                        signatures.iter().any(|sig| {
                            !sig.has_self
                                && selected_method_symbol(self.ctx, name, method, sig, self_ty)
                                    == target
                        })
                    })
                }),
            None => false,
        }
    }

    /// A method whose non-consuming receiver hands back a ref-field
    /// struct (a borrowing view/iterator), or an associated projection
    /// applied at an origin (`C.IteratorType[origin_of(items)]`), lends
    /// the receiver to the result, exactly as a view-typed subscript does: the loan keeps
    /// the source alive while the view does and rejects source
    /// mutation. Capture-carrying calls keep their capture adjustment;
    /// reference results already carry their own loan channel. A
    /// result whose loans arrive only through a type argument
    /// (`List[Span[Int, o]].pop()`) is an element, not a view, and one of
    /// the receiver's own type (`l[0].copy()`, a `-> Self` method) names
    /// only the origins the receiver's value names: it carries that value's
    /// loans and lends no receiver place
    /// ([`mojito_checked::checked::CheckedCallee::receiver_value_result`]).
    fn record_view_result(
        &self,
        site: MethodCallSite<'_>,
        resolved: &MethodCallResolution,
        return_type: AstType,
    ) {
        let MethodCallSite {
            span,
            object,
            call,
            obj_ty,
            ..
        } = site;
        let MethodCallArguments { args, kwargs, .. } = call;
        let lends_receiver = !resolved.consumes_receiver
            && if return_type.non_pointer_struct(self.ctx).is_some() {
                self.type_carries_loans(return_type)
                    && resolved
                        .declared_return
                        .is_none_or(|declared| self.type_carries_loans(declared))
            } else {
                let held = return_type.dyn_cast::<ParamType>(self.ctx);
                held.is_some_and(|held| {
                    matches!(&held.0, ParamTypeBody::Assoc { args, .. }
                        if args.iter().any(|argument| matches!(argument, PayloadTyArg::Origin(_))))
                })
            };
        if !lends_receiver {
            return;
        }
        if return_type.is_equal_canon(self.ctx, obj_ty) {
            self.record_at(span.clone()).receiver_value_result = true;
            return;
        }
        self.record_at(span.clone())
            .view_result
            .get_or_insert_with(|| resolved.view_return_interior.clone());
        if !resolved.view_return_interior.is_empty() {
            self.view_result_interiors
                .borrow_mut()
                .insert(span.clone(), resolved.view_return_interior.clone());
        }
        // An owning temporary receiver (`String("abc").codepoints()`)
        // has no place to lend, so materialize it as an anonymous
        // owned binding: the hidden slot gives the loan a real place
        // and the temporary its borrower's lifetime, exactly as a
        // temporary bound to a `ref [origin]` parameter gets one. A
        // borrowing temporary receiver (`StringSpan(s).split(",")`)
        // already anchors on its own loans. A field of an owning
        // temporary (`mk().name.codepoints()`) lends that field inside
        // the materialized temporary. A rejection leaves the
        // receiver alone: another adjustment owns its lowering
        // contract.
        if (!self.designates_place(object) || self.temporary_field_chain(object).is_some())
            && !self.type_carries_loans(obj_ty)
        {
            let _ = self.materialize_borrow_place(object, resolved.mutates_receiver);
        }
        self.record_call_result_origins(
            span,
            &resolved.view_return,
            &resolved.slots,
            args,
            kwargs,
            Some(object),
        );
    }

    /// The selected signature's arguments in slot order, then the variadic and
    /// keyword overflow; `by_address` is each slot's verdict.
    fn checked_call_arguments(
        &self,
        resolved: &MethodCallResolution,
        effective_conventions: &[Option<ArgConvention>],
        by_address: &[bool],
    ) -> Vec<mojito_checked::checked::CheckedCallArgument> {
        use mojito_checked::checked::{CheckedCallArgument, CheckedCallArgumentSource};
        let mut arguments = Vec::with_capacity(resolved.slots.len());
        for (index, slot) in resolved.slots.iter().enumerate() {
            arguments.push(CheckedCallArgument {
                source: match slot {
                    ArgSlot::Positional(position) => {
                        CheckedCallArgumentSource::Positional(*position)
                    }
                    ArgSlot::Keyword(position) => CheckedCallArgumentSource::Keyword(*position),
                    ArgSlot::Default => CheckedCallArgumentSource::Default,
                },
                parameter_ty: self.held_parameter(resolved.param_types.get(index)),
                requires_place: matches!(
                    resolved.conventions.get(index).copied().flatten(),
                    Some(ArgConvention::Mut | ArgConvention::Ref)
                ),
                convention: effective_conventions.get(index).copied().flatten(),
                by_address: by_address.get(index).copied().unwrap_or(false),
            });
        }
        // An owning (`var`/`deinit`) collector takes each element it gathers.
        let collector = resolved
            .variadic_convention
            .filter(|convention| matches!(convention, ArgConvention::Var | ArgConvention::Deinit));
        if let Some(element) = resolved.variadic_element {
            for (pack_index, position) in resolved.positional_overflow.iter().enumerate() {
                arguments.push(CheckedCallArgument {
                    source: CheckedCallArgumentSource::Positional(*position),
                    parameter_ty: self
                        .held_parameter(self.collected_type(element, pack_index).as_ref()),
                    requires_place: false,
                    convention: collector,
                    by_address: false,
                });
            }
        }
        // The keyword collector's dictionary takes each value it gathers, as its
        // `_insert` takes an owned value.
        if let Some(element) = resolved.keyword_element {
            arguments.extend(resolved.keyword_overflow.iter().map(|position| {
                CheckedCallArgument {
                    source: CheckedCallArgumentSource::Keyword(*position),
                    parameter_ty: element,
                    requires_place: false,
                    convention: Some(ArgConvention::Var),
                    by_address: false,
                }
            }));
        }
        arguments
    }

    /// The type of the parameter an argument binds, as a checked call holds
    /// it.
    fn held_parameter(&self, parameter: Option<&AstType>) -> AstType {
        parameter
            .copied()
            .unwrap_or_else(|| AstType::error(self.ctx))
    }

    /// The type of a call's result, as a checked call holds it: the value
    /// `result`, or `reference`, the `!lit.ref` a call returning one has,
    /// beside its record.
    fn held_result(
        &self,
        result: AstType,
        reference: Option<RefType>,
    ) -> (AstType, Option<RefType>) {
        (
            (reference.as_ref()).map_or(result, |reference| AstType(reference.handle(self.ctx))),
            reference,
        )
    }
}

/// The call's explicit compile-time arguments, one parameter per declared
/// slot of `binding` (the binding its binder recorded, keyed by
/// declaration over the callee's whole declared list), then one per
/// argument bound to none. A value argument bound to no attribute names
/// its run-time operand by its source; one bound to an origin is an erased
/// argument of its origin binder's slot.
fn checked_parameter_arguments(
    param_args: &[mojito_ast::ast::ParamArg],
    binding: &mojito_checked::checked::BracketBinding,
) -> Vec<mojito_checked::checked::CheckedCallParameter> {
    use mojito_checked::checked::{CheckedCallParameter, CheckedCallParameterArgument};
    let argument = |argument: &mojito_ast::ast::ParamArg, attribute: Option<&PayloadTyArg>| {
        let argument = match argument {
            mojito_ast::ast::ParamArg::Named { value, .. } => &**value,
            argument @ mojito_ast::ast::ParamArg::Value(_) => argument,
        };
        let operand = match (argument, attribute) {
            (mojito_ast::ast::ParamArg::Value(value), None) => Some(value.source_span()),
            _ => None,
        };
        CheckedCallParameterArgument { operand }
    };
    let mut placed = vec![false; param_args.len()];
    let mut parameters = binding
        .slots
        .iter()
        .map(|slot| CheckedCallParameter {
            arguments: slot
                .iter()
                .filter(|bound| {
                    bound.position < placed.len()
                        && !std::mem::replace(&mut placed[bound.position], true)
                })
                .map(|bound| argument(&param_args[bound.position], bound.attribute.as_ref()))
                .collect(),
        })
        .collect::<Vec<_>>();
    parameters.extend(
        param_args
            .iter()
            .zip(placed)
            .filter(|(_, placed)| !placed)
            .map(|(param_arg, _)| CheckedCallParameter {
                arguments: vec![argument(param_arg, None)],
            }),
    );
    parameters
}
