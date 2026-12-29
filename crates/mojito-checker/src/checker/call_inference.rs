//! Free-function and callable-value call inference: `infer_call` dispatch,
//! callable-type application, generic-call instantiation, and forwarded-kwargs
//! element typing. Extracted from `checker.rs`; see `docs/symbol-map.md`.

use super::constraints::LACKING_EVIDENCE;
use super::origins::{CallValues, CollectedElements, ExclusivityCallee};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::call::SpreadBinding;
use mojito_ast::lang_items::LangItem;
use mojito_checked::ast_type::{AstType, Seam, SignatureTypes};
use mojito_dialect::kgen::param::generator::declared_type;
use mojito_dialect::kgen::types::{FuncType, GeneratorType, ParamType, ParamTypeBody};
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::OriginPayload;
use mojito_dialect::lit::signature::PayloadEnvironment;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::types::PayloadTyArg;
use mojito_types::types::{FuncGeneratorTy, FuncTy};

/// A call typed against one callable: its result, rank, error type, the
/// erased-origin bindings, and how many arguments with a lane it binds to a
/// bare type parameter (`CallableOverloadMatch::simd_erasures`).
/// A typed call: its result, overload rank, raised error, bool origin
/// bindings, SIMD erasures, and what each of its bracket arguments bound to.
/// A checked call: its result, overload score, error type, the `Bool`
/// binders its origins bound, its SIMD erasures, the attributes its bracket
/// bound over the callee's declared list, and the callee with what the
/// bracket bound substituted into its signature.
type InferredCall = (
    AstType,
    usize,
    Option<AstType>,
    HashMap<usize, bool>,
    usize,
    DeclaredAttributes,
    AstType,
);

impl Checker<'_> {
    /// Reject a reference to the module function `name` as a value when
    /// it is `@unavailable`, as a call selecting it is.
    pub(super) fn reject_unavailable_reference(&self, name: &str) -> Result<(), TypeError> {
        if self.binding_scope(name) != Some(0) {
            return Ok(());
        }
        match self.lookup_callable_origins(name).as_deref() {
            Some([signature]) => reject_unavailable(Some(signature)),
            _ => Ok(()),
        }
    }

    /// A call of a built-in or a struct construction: a name no binding
    /// shadows.
    fn infer_unbound_call(
        &self,
        span: SourceSpan,
        name: &str,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<AstType, TypeError> {
        match name {
            _ if self.structs.contains_key(name) => {
                let constructed = self.infer_construction(&span, name, param_args, args, kwargs)?;
                self.type_runtime_param_args(param_args, &self.recorded_bracket_attributes(&span))?;
                Ok(constructed)
            }
            "__get_mvalue_as_litref" => self.infer_mvalue_as_litref(span, param_args, args, kwargs),
            // Compiler-private tagged-union storage:
            // `__VariantStorage[T0, ...](value^)` selects the alternative
            // by the payload's type; `(init_with=factory)` by the
            // factory's result type.
            // An `enum`'s storage: `__EnumStorage[T0, ...](payload,
            // index=i)` builds case `i` from its payload, by index, since
            // cases may share a payload type.
            _ if name == mojito_types::types::ENUM_STORAGE_TYPE_NAME => {
                if !self.enum_storage_allowed() {
                    return Err(TypeError::Unsupported(format!(
                        "'{name}' is the storage of an 'enum'; declare one instead"
                    )));
                }
                self.infer_enum_storage_construction(span, param_args, args, kwargs)
            }
            _ if name == mojito_types::types::VARIANT_STORAGE_TYPE_NAME => {
                if !self.bundled_stdlib_declaration {
                    return Err(TypeError::Unsupported(format!(
                        "'{name}' is compiler-private storage; use Variant from std.utils"
                    )));
                }
                self.infer_variant_construction(span, param_args, args, kwargs)
            }
            // One the elaborator left is over a binder of a template body
            // (`materialize[names[i]]()`): the runtime value of its
            // compile-time operand, which the emitter lowers in its place.
            "materialize" if args.is_empty() && kwargs.is_empty() => {
                self.infer_template_materialize(&span, param_args)
            }
            // One the elaborator left is over a binder of a template
            // body (`comptime(len(L))`): the runtime value of its
            // compile-time operand, as `materialize[...]()` is.
            "comptime" if args.len() == 1 && param_args.is_empty() && kwargs.is_empty() => {
                self.infer_template_comptime(&args[0])
            }
            // `conforms_to(T, Tr)`: a compile-time `Bool` read as a
            // runtime value, the parameter constant of its query.
            "conforms_to" if param_args.is_empty() && kwargs.is_empty() => {
                let [subject, traits] = args else {
                    return Err(TypeError::ArityMismatch {
                        name: "conforms_to".to_string(),
                        expected: 2,
                        got: args.len(),
                    });
                };
                let value = self.conformance_query(subject, traits)?;
                self.record_member_value(span, value);
                Ok(AstType::bool(self.ctx))
            }
            _ if !kwargs.is_empty() => Err(TypeError::BadCall {
                func: name.to_string(),
                reason: "keyword arguments are not supported here".to_string(),
            }),
            // Upstream's libc FFI spelling over Mojito's closed callee
            // table (`mojito_types::ffi`): the op `pop.external_call` its
            // body emits.
            "external_call" => self.infer_external_call(&span, param_args, args),
            // `_unqualified_type_name[T]()` (upstream `std.reflection`):
            // the `StaticString` of one checked type's unqualified
            // spelling, answered per instance over a symbolic type.
            "_unqualified_type_name" => {
                if param_args.len() != 1 {
                    return Err(TypeError::WrongTypeArgCount {
                        name: "_unqualified_type_name".to_string(),
                        expected: 1,
                        got: param_args.len(),
                    });
                }
                if !args.is_empty() {
                    return Err(TypeError::ArityMismatch {
                        name: "_unqualified_type_name".to_string(),
                        expected: 0,
                        got: args.len(),
                    });
                }
                let ty = self.type_param_argument(&param_args[0], "_unqualified_type_name")?;
                let attributes = DeclaredAttributes::of_builtin(
                    &self.seam,
                    "_unqualified_type_name",
                    T_PARAMS,
                    param_args,
                    self.types_attributes(param_args, &[ty])?,
                )?;
                self.record_declared_attributes(span.clone(), &attributes);
                self.reflected_static_name(
                    span,
                    ty,
                    mojito_types::param_expr::TypeNameForm::Unqualified,
                )
            }
            // The `with` desugar's liveness anchor: a named local kept
            // alive to this statement without a copy or a move (HIR
            // lowers the statement to `KeepAlive`).
            name if name == with_stmt::KEEP_ALIVE_BUILTIN => {
                let [argument] = args else {
                    return Err(TypeError::ArityMismatch {
                        name: name.to_string(),
                        expected: 1,
                        got: args.len(),
                    });
                };
                let ExprKind::Identifier(local) = &argument.kind else {
                    return Err(TypeError::BadCall {
                        func: name.to_string(),
                        reason: "the argument must name a local variable".to_string(),
                    });
                };
                if !self.binds(local) {
                    return Err(TypeError::UndefinedVariable(local.clone()));
                }
                self.infer(argument)?;
                Ok(AstType::none(self.ctx))
            }
            _ if name == LangItem::List.linked() => {
                self.infer_list_construction(&span, param_args, args)
            }
            _ if name == LangItem::Set.linked() => {
                let (collection, attributes) = self.set_type(param_args)?;
                self.record_declared_attributes(span, &attributes);
                let element = collection
                    .set_element(self.ctx)
                    .expect("Set type helper returns a nominal Set");
                for argument in args {
                    let actual = self.infer(argument)?;
                    if !self.converts_by_origins(actual, element) {
                        return Err(TypeError::TypeMismatch {
                            expected: element.display(self.printer()).to_string(),
                            found: actual.display(self.printer()).to_string(),
                            context: "Set construction element".to_string(),
                        });
                    }
                    self.record_literal_materializations(argument, actual, element)?;
                    self.check_consuming(argument, actual, "Set construction element")?;
                }
                self.nominal_set(element)
            }
            _ if name == LangItem::Dict.linked() => {
                if !args.is_empty() {
                    return Err(TypeError::ArityMismatch {
                        name: LangItem::Dict.name().to_string(),
                        expected: 0,
                        got: args.len(),
                    });
                }
                let (dict, attributes) = self.dict_type(param_args)?;
                self.record_declared_attributes(span, &attributes);
                Ok(dict)
            }
            _ if name == LangItem::Tuple.linked() => {
                let tuple = self.infer_tuple_construction(&span, param_args, args)?;
                if let Some(applied) = tuple.non_pointer_struct(self.ctx)
                    && applied.symbol != LangItem::Tuple.linked()
                {
                    self.record_at(span).overload_target = Some(applied.symbol.clone());
                }
                Ok(tuple)
            }
            // The enclosing struct's own parameter is spelled `Self.<name>`
            // inside the body; the bare spelling is upstream's error.
            _ if self.is_enclosing_struct_param(name) && self.lookup_tparam(name).is_none() => {
                Err(TypeError::UnqualifiedStructParam(name.to_string()))
            }
            _ => Err(TypeError::UndefinedVariable(name.to_string())),
        }
    }

    /// A construction the checker spelled for a type with no source
    /// spelling, bound to `instance`: a struct's `__init__` overloads solve
    /// its parameters against the instance, a `SIMD`'s as an alias's do.
    fn infer_instance_construction(
        &self,
        span: &SourceSpan,
        ty: AstType,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<AstType, TypeError> {
        let ctx = self.ctx;
        let construct =
            |name: &str| self.infer_construction_of(span, name, Some(ty), &[], args, kwargs);
        // A numeric literal's construction is its declared struct's.
        if let Some(applied) = ty
            .dyn_cast::<StructType>(ctx)
            .filter(|_| ty.is_numeric_literal(ctx) || ty.is_simd(ctx))
        {
            return construct(&applied.symbol);
        }
        // An origin slot the arguments leave open is the instance's.
        if let Some(expected) = ty.non_pointer_struct(ctx) {
            let constructed = construct(&expected.symbol)?;
            let Some(applied) = constructed
                .non_pointer_struct(ctx)
                .filter(|applied| applied.args.len() == expected.args.len())
            else {
                return Ok(constructed);
            };
            let arguments = applied
                .args
                .iter()
                .zip(&expected.args)
                .map(|pair| match pair {
                    (
                        PayloadTyArg::Origin { origin, .. },
                        expected @ PayloadTyArg::Origin { .. },
                    ) if *origin.get(ctx) == OriginPayload::Unbound => expected.clone(),
                    (argument, _) => argument.clone(),
                })
                .collect();
            return Ok(AstType(application(ctx, &applied.symbol, arguments)));
        }
        // A pointer's construction is its declared initializers'; its bracket
        // is the instance's.
        if ty.is_pointer(ctx) {
            let constructed = construct(LangItem::Pointer.linked())?;
            return if self.converts_by_origins(constructed, ty) {
                Ok(ty)
            } else {
                Err(TypeError::TypeMismatch {
                    expected: ty.display(self.printer()).to_string(),
                    found: constructed.display(self.printer()).to_string(),
                    context: "the construction of a 'Pointer'".to_string(),
                })
            };
        }
        // A reflected field type's default construction.
        if ty.expression(ctx).is_some() && args.is_empty() && kwargs.is_empty() {
            return self.construct_dependent(span.clone(), ty);
        }
        Err(TypeError::Unsupported(format!(
            "cannot emit initializer list for '{}': the type has no construction \
             to spell",
            ty.display(self.printer())
        )))
    }

    /// Check every member of a free-function overload set against the
    /// call, each inside a probe: whatever a candidate records is undone,
    /// and only the selected candidate's re-run leaves facts. The call's
    /// nested calls and operator expressions, which type alike under every
    /// candidate, are typed once before the probes open, keeping their
    /// facts, as upstream emits each argument once and ranks the
    /// candidates over the typed values; the argument memo hands each
    /// candidate their types.
    fn probe_overload_candidates(
        &self,
        call: &OverloadCall<'_>,
        candidates: &[AstType],
        origin_signatures: &[CallableOriginSignature],
    ) -> OverloadProbes {
        for argument in call
            .args
            .iter()
            .chain(call.kwargs.iter().map(|kwarg| &kwarg.value))
            .filter(|argument| {
                matches!(
                    argument.kind,
                    ExprKind::Call { .. }
                        | ExprKind::Invoke { .. }
                        | ExprKind::MethodCall { .. }
                        | ExprKind::Infix(..)
                        | ExprKind::Prefix(..)
                )
            })
        {
            let _ = self.infer(argument);
        }
        let mut probes = OverloadProbes {
            matches: Vec::new(),
            availability_failures: Vec::new(),
            bound_failures: Vec::new(),
            argument_failure: None,
        };
        for (index, &candidate) in candidates.iter().enumerate() {
            match self.probe(|| {
                self.check_overload_candidate(call, index, candidate, origin_signatures.get(index))
            }) {
                CandidateOutcome::Match(found) => probes.matches.push(found),
                CandidateOutcome::Unavailable(reason) => probes.availability_failures.push(reason),
                CandidateOutcome::Bound(failure) => probes.bound_failures.push(failure),
                CandidateOutcome::Argument(failure) => {
                    probes.argument_failure.get_or_insert(failure);
                }
                CandidateOutcome::Rejected => {}
            }
        }
        probes
    }

    /// Check one member of a free-function overload set against the call.
    fn check_overload_candidate(
        &self,
        call: &OverloadCall<'_>,
        index: usize,
        candidate: AstType,
        signature: Option<&CallableOriginSignature>,
    ) -> CandidateOutcome {
        let Ok(declared) = self.held_type(candidate) else {
            return CandidateOutcome::Rejected;
        };
        match self.infer_callable_ty(
            call.span,
            call.name,
            candidate,
            (call.param_args, signature),
            call.args,
            call.kwargs,
        ) {
            Ok((ret, score, error, _, simd_erasures, ..)) => {
                let Some(target) = callable_lowered_name(call.name, &declared) else {
                    return CandidateOutcome::Rejected;
                };
                CandidateOutcome::Match(CallableOverloadMatch {
                    ret,
                    score,
                    target,
                    index,
                    error,
                    owned: owned_parameters(&declared),
                    owned_arguments: owned_arguments(&declared, call.args, call.kwargs),
                    simd_erasures,
                })
            }
            Err(TypeError::BadCall { reason, .. })
                if reason.starts_with("constraint failed: ")
                    || reason.starts_with("violated constraint; ")
                    || reason.starts_with(LACKING_EVIDENCE) =>
            {
                // Generic constraints are validated while solving type
                // arguments, before the final coercion and alias checks.
                // Probe the same candidate without those availability
                // predicates so only an otherwise call-compatible shape
                // can contribute a retained diagnostic.
                let unconstrained = without_constraints(self.ctx, candidate);
                if self
                    .infer_callable_ty(
                        call.span,
                        call.name,
                        unconstrained,
                        (call.param_args, signature),
                        call.args,
                        call.kwargs,
                    )
                    .is_ok()
                {
                    // A sole candidate's own failed assertion or unproven
                    // constraint is the call's diagnostic, as upstream
                    // reports it.
                    CandidateOutcome::Unavailable(
                        (reason.starts_with("constraint failed: ")
                            || reason.starts_with(LACKING_EVIDENCE))
                        .then_some(reason),
                    )
                } else {
                    CandidateOutcome::Rejected
                }
            }
            // A candidate whose only failure is a trait bound on a solved
            // type argument (`hash(x)` over a non-Hashable `x` against
            // `hash[T: Hashable, //, ...]`) keeps its conformance
            // diagnostic, like a single callable's.
            Err(failure @ TypeError::TraitNotSatisfied { .. }) => CandidateOutcome::Bound(failure),
            // An argument with no runtime form fails every candidate alike.
            Err(failure @ TypeError::ComptimeCrossing(_)) => CandidateOutcome::Argument(failure),
            Err(_) => CandidateOutcome::Rejected,
        }
    }

    /// The type a value of `ty` materializes to where it becomes a run-time
    /// value: the target its register-passable struct's
    /// `@__nonmaterializable(T)` names, as upstream's materialization reads
    /// the attribute. `None` for a materializable type, and on a seam that
    /// links no declaration of the literal's struct.
    pub(super) fn materialization_target(&self, ty: AstType) -> Option<AstType> {
        self.materializes_to(ty).map(TableType::handle)
    }

    /// The type a type parameter deduced from an argument of type `actual`
    /// binds: the type its struct materializes to by a constructor, else
    /// `actual` with its literal arguments defaulted.
    pub(super) fn deduced_type(&self, actual: AstType) -> AstType {
        (!actual.is_numeric_literal(self.ctx))
            .then(|| self.materializes_to(actual))
            .flatten()
            .map_or_else(|| actual.default_literal(self.ctx), TableType::handle)
    }

    /// The row of [`Self::materialization_target`].
    fn materializes_to(&self, ty: AstType) -> Option<&TableType> {
        let applied = ty.dyn_cast::<StructType>(self.ctx)?;
        let target = self
            .structs
            .get(&applied.symbol)?
            .materializes_to
            .as_ref()?;
        (self.register_passability(ty) == super::traits::RegisterPassability::Proven)
            .then_some(target)
    }

    /// Whether a value of `ty` materializes through its target's implicit
    /// constructor (a `StringLiteral`, a user struct), rather than by the
    /// compiler's literal folding (`IntLiteral`, `FloatLiteral`).
    pub(super) fn materializes_by_construction(&self, ty: AstType) -> bool {
        !ty.is_numeric_literal(self.ctx) && self.materialization_target(ty).is_some()
    }

    /// Materialize the value of type `ty` at `span` as a run-time value (an
    /// inferred binding, a display element): record its target's implicit
    /// constructor at `span` and report the target, or keep `ty` when it
    /// does not materialize or the target declares no such constructor.
    pub(super) fn materialize_at(
        &self,
        ty: AstType,
        span: SourceSpan,
    ) -> Result<AstType, TypeError> {
        let Some(target) = self
            .materialization_target(ty)
            .filter(|_| self.materializes_by_construction(ty))
        else {
            return Ok(ty);
        };
        let Some(selected) = self.implicit_conversion_constructor(ty, target)? else {
            return Ok(ty);
        };
        // The constructor's own parameters solved from the value (`String`'s
        // `__init__(data: StringLiteral)` binds the literal's `value`) are
        // its call's arguments, as any conversion passes them.
        let instantiation = self.conversion_instantiation(&selected, None)?;
        // A view conversion already recorded at this span supersedes the
        // materialization; re-inferring the expression must not revert it.
        let mut facts = self.record_at(span);
        if facts.index_normalization.is_none() {
            let conversion = facts.implicit_conversion.get_or_insert_with(|| {
                Box::new(mojito_checked::checked::ImplicitConstruct::named(
                    self.ctx,
                    &selected.target,
                ))
            });
            if conversion.constructor.as_str() == selected.target
                && conversion.instantiated_args.is_empty()
            {
                conversion.instantiated_args = self.argument_handles(&instantiation)?;
            }
        }
        Ok(target)
    }

    /// `T(copy=x)` on a type parameter: construction through the bound's
    /// `Copyable` initializer, `__init__(out self, *, copy: Self)`, which
    /// borrows a value of the parameter's own type. Recorded as that
    /// initializer's witness ([`mojito_checked::checked::CheckedInitializer::copy`]);
    /// its argument stays the call's own.
    pub(super) fn infer_type_param_copy_construction(
        &self,
        span: SourceSpan,
        name: &str,
        ty: AstType,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<AstType, TypeError> {
        let Some(bounds) = ty.type_binder_bounds(self.ctx) else {
            return Err(TypeError::InvariantViolation(format!(
                "constructing '{name}' names no type parameter"
            )));
        };
        // A nullary requirement (`Defaultable`'s) is `T()`'s, never this
        // call's.
        if let Some(bound) = bounds.iter().find(|bound| {
            self.traits
                .get(bound.as_str())
                .and_then(|info| info.methods.get("__init__"))
                .is_some_and(|inits| inits.iter().any(|init| !init.params.is_empty()))
        }) {
            return Err(TypeError::Unsupported(format!(
                "constructing type parameter '{name}' through the `__init__` requirement \
                 of trait '{bound}'"
            )));
        }
        let ([], [], [source]) = (param_args, args, kwargs) else {
            return Err(TypeError::BadCall {
                func: name.to_string(),
                reason: "a type parameter is constructed only through its bound's \
                         initializers, `()` or `(copy=value)`"
                    .to_string(),
            });
        };
        if source.name != "copy" {
            return Err(TypeError::BadCall {
                func: name.to_string(),
                reason: format!(
                    "no initializer of the parameter's bound takes keyword '{}'",
                    source.name
                ),
            });
        }
        if !self.is_copyable(ty) {
            return Err(TypeError::TraitNotSatisfied {
                param: name.to_string(),
                ty: ty.display(self.printer()).to_string(),
                trait_name: "Copyable".to_string(),
                reason: self.trait_failure_reason(ty, "Copyable"),
            });
        }
        let expected = ty;
        let found = self.infer(&source.value)?;
        if !found.coerces(self.ctx, expected) {
            return Err(TypeError::TypeMismatch {
                expected: expected.display(self.printer()).to_string(),
                found: found.display(self.printer()).to_string(),
                context: format!("argument 'copy' of '{name}'"),
            });
        }
        // The source binds the bound's `read copy: Self`, judged at the
        // parameter as the requirement's signature declares it.
        self.record_operand_convention(
            &span,
            mojito_checked::checked::CheckedCallArgumentSource::Keyword(0),
            None,
            self.memory_only(ty),
        );
        self.record_construction(
            span,
            mojito_checked::checked::CheckedConstruction::Initializer(Box::new(
                mojito_checked::checked::CheckedInitializer::copy(ty),
            )),
        );
        Ok(ty)
    }

    /// The `copy: Self` argument of a synthesized copy initializer at
    /// `expected`, converted to it as any argument is; answers the argument's own type.
    pub(super) fn copy_argument(
        &self,
        name: &str,
        expected: AstType,
        source: &mojito_ast::ast::KwArg,
    ) -> Result<AstType, TypeError> {
        let found = self.infer_with_expected(&source.value, expected, true)?;
        if !self.record_implicit_conversion(&source.value, found, expected)? {
            return Err(TypeError::TypeMismatch {
                expected: expected.display(self.printer()).to_string(),
                found: found.display(self.printer()).to_string(),
                context: format!("argument 'copy' of '{name}'"),
            });
        }
        Ok(found)
    }

    /// Type the call `call` of the value `name` as its method call
    /// `name.__call__(args)` ([`Self::infer_call_method`]). `None` for a
    /// callee no binding names, and for a nested `def` named by its
    /// declaration, whose call by name is a direct call of its lifted body;
    /// the call by name types both.
    pub(super) fn infer_value_method_call(
        &self,
        call: &Expr,
        name: &str,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<AstType, TypeError>> {
        self.binding_scope(name)?;
        let ty = self.lookup(name)?;
        if self.is_closure_storage(ty)
            && self
                .lookup_owner(name)
                .is_some_and(|owner| self.nested_function_owners.contains(&owner))
        {
            return None;
        }
        let receiver = super::initializer_list::spelled_node(
            call,
            1,
            ExprKind::Identifier(name.to_string()),
            call.span,
        );
        if param_args.is_empty() {
            return self.infer_call_method(call, receiver, ty, args, kwargs);
        }
        self.infer_element_call_method(call, receiver.clone(), ty, param_args, args, kwargs)
            .or_else(|| {
                self.infer_bracketed_call_method(call, receiver, ty, param_args, args, kwargs)
            })
    }

    /// Type the call `value[params](args)` of a struct value declaring
    /// `__call__` and none of `__getitem__`, `__setitem__`, and
    /// `__getattr__` as the parameterized method call
    /// `value.__call__[params](args)`, as upstream's `SubscriptNode` binds
    /// such a bracket to `__call__`'s parameters. `None` for any other
    /// value.
    pub(super) fn infer_bracketed_call_method(
        &self,
        call: &Expr,
        receiver: Expr,
        ty: AstType,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<AstType, TypeError>> {
        let applied = ty.non_pointer_struct(self.ctx)?;
        let info = self.structs.get(applied.symbol.as_str())?;
        if !info.methods.contains_key("__call__")
            || ["__getitem__", "__setitem__", "__getattr__"]
                .iter()
                .any(|method| info.methods.contains_key(method))
        {
            return None;
        }
        let callee = super::initializer_list::spelled_node(
            call,
            3,
            ExprKind::Member {
                object: Box::new(receiver),
                field: "__call__".to_string(),
            },
            call.span,
        );
        let spelled = super::initializer_list::spelled_node(
            call,
            0,
            ExprKind::Invoke {
                callee: Box::new(callee),
                param_args: param_args.to_vec(),
                args: args.to_vec(),
                kwargs: kwargs.to_vec(),
            },
            call.span,
        );
        Some(self.infer_spelled(call, spelled))
    }

    /// Type the call `base[i, …](args)` of a subscripted struct value as
    /// the element's method call `base[i, …].__call__(args)`
    /// ([`Self::infer_call_method`]): `None` unless the bracket holds
    /// run-time indices over a struct declaring `__getitem__` and no
    /// callable contract, and its element declares `__call__`.
    pub(super) fn infer_element_call_method(
        &self,
        call: &Expr,
        base: Expr,
        base_ty: AstType,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<AstType, TypeError>> {
        let indices = param_args
            .iter()
            .map(|argument| match argument {
                mojito_ast::ast::ParamArg::Value(value) => Some(value.clone()),
                mojito_ast::ast::ParamArg::Named { .. } => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let applied = base_ty.non_pointer_struct(self.ctx)?;
        if self.declared_callable_contract(base_ty).is_some()
            || !self
                .structs
                .get(applied.symbol.as_str())
                .is_some_and(|info| info.methods.contains_key("__getitem__"))
        {
            return None;
        }
        let subscript = match <[Expr; 1]>::try_from(indices) {
            Ok([index]) => ExprKind::Index {
                object: Box::new(base),
                index: Box::new(index),
            },
            Err(indices) => ExprKind::MultiIndex {
                object: Box::new(base),
                args: indices
                    .into_iter()
                    .map(mojito_ast::ast::SubscriptArg::Index)
                    .collect(),
            },
        };
        let element = super::initializer_list::spelled_node(call, 2, subscript, call.span);
        // The element is typed only to read its type: the method call types
        // the receiver it spells, and an element declaring no `__call__` is
        // the element call's.
        let element_ty = self.evaluating(|| self.infer(&element)).ok()?;
        self.infer_call_method(call, element, element_ty, args, kwargs)
    }

    /// Whether `object.name` reads a struct's callable value parameter:
    /// `object` is `Self` or a struct type (`S[seven]`), and `name` one of
    /// its parameters of a callable type.
    pub(super) fn is_struct_callable_parameter(&self, object: &Expr, name: &str) -> bool {
        let declares = |decls: &[ParamDecl]| {
            decls.iter().any(|decl| {
                matches!(decl, ParamDecl::Value { name: parameter, ty, .. }
                    if parameter == name
                        && ty.is_function())
            })
        };
        match &object.kind {
            ExprKind::Identifier(spelled) if spelled == "Self" => {
                !self.binds("Self") && declares(&self.self_decls)
            }
            _ => self
                .member_type_operand(object)
                .and_then(|ty| {
                    let applied = ty.non_pointer_struct(self.ctx)?;
                    self.structs
                        .get(&applied.symbol)
                        .map(|info| declares(&info.decls()))
                })
                .unwrap_or(false),
        }
    }

    /// Type the call `Self.f(args)` (or `S[g].f(args)`) of a struct's
    /// callable value parameter `f` as the call of the value `Self.f`, as the pin
    /// calls the `#kgen.func.symbol` it binds. The checked arena hands HIR
    /// the spelled `(Self.f)(args)` in the call's place. `None` when `f`
    /// is no such parameter.
    pub(super) fn infer_struct_callable_parameter_call(
        &self,
        call: &Expr,
        object: &Expr,
        parameter: &str,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<AstType, TypeError>> {
        if !self.is_struct_callable_parameter(object, parameter) {
            return None;
        }
        let callee = super::initializer_list::spelled_node(
            call,
            1,
            ExprKind::Member {
                object: Box::new(object.clone()),
                field: parameter.to_string(),
            },
            call.span,
        );
        let spelled = super::initializer_list::spelled_node(
            call,
            0,
            ExprKind::Invoke {
                callee: Box::new(callee),
                param_args: Vec::new(),
                args: args.to_vec(),
                kwargs: kwargs.to_vec(),
            },
            call.span,
        );
        Some(self.infer(&spelled).and_then(|ty| {
            self.record_spelled_construction(call, spelled, ty)?;
            Ok(ty)
        }))
    }

    /// Type the call `object.field(args)` of a struct field no method
    /// answers as the field's method call `object.field.__call__(args)`
    /// ([`Self::infer_call_method`]). `None` when `object` has no such field.
    pub(super) fn infer_field_call_method(
        &self,
        call: &Expr,
        object: &Expr,
        field: &str,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<AstType, TypeError>> {
        let object_ty = self.infer(object).ok()?;
        let applied = object_ty.non_pointer_struct(self.ctx)?;
        let info = self.structs.get(applied.symbol.as_str())?;
        let (_, field_ty) = info.fields.iter().find(|(name, _)| name == field)?;
        let arguments = self.seam.arguments(&applied.args).ok()?;
        let field_ty = self.substitute_at(field_ty.handle(), info, &arguments);
        let receiver = super::initializer_list::spelled_node(
            call,
            1,
            ExprKind::Member {
                object: Box::new(object.clone()),
                field: field.to_string(),
            },
            call.span,
        );
        self.infer_call_method(call, receiver, field_ty, args, kwargs)
    }

    /// Type the call `call` of `receiver`, a value of type `ty`, as its
    /// method call `receiver.__call__(args)`, as upstream's `CallNode`
    /// resolves a callee that is no function: a struct value declaring
    /// `__call__`, or a value of a type parameter whose bounds declare it.
    /// The checked arena hands HIR the spelled method call in the call's
    /// place. `None` for any other callee.
    pub(super) fn infer_call_method(
        &self,
        call: &Expr,
        receiver: Expr,
        ty: AstType,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Option<Result<AstType, TypeError>> {
        let bound = ty.unbounded_type_binder(self.ctx).is_some();
        let declared = ty.non_pointer_struct(self.ctx).is_some_and(|applied| {
            self.structs
                .get(&applied.symbol)
                .is_some_and(|info| info.methods.contains_key("__call__"))
        });
        if !bound && !declared {
            return None;
        }
        let spelled = super::initializer_list::spelled_node(
            call,
            0,
            ExprKind::MethodCall {
                object: Box::new(receiver),
                method: "__call__".to_string(),
                args: args.to_vec(),
                kwargs: kwargs.to_vec(),
            },
            call.span,
        );
        match self.infer(&spelled) {
            // A type parameter whose bounds declare no `__call__`: the method
            // call was typed only to find that out.
            Err(TypeError::NoSuchMethod { .. }) if bound => {
                self.emitter.borrow_mut().discard_unheld(&spelled);
                None
            }
            result => Some(result.and_then(|ty| {
                self.record_spelled_construction(call, spelled, ty)?;
                Ok(ty)
            })),
        }
    }

    #[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
    pub(super) fn infer_call(
        &self,
        span: SourceSpan,
        name: &str,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<AstType, TypeError> {
        let spelled = self.spelled_instances.borrow().get(&span).copied();
        if let Some(instance) = spelled {
            return self.infer_instance_construction(&span, instance, args, kwargs);
        }
        if name == "__RuntimeTuple"
            && (self.bundled_stdlib_declaration
                || super::overload_support::is_bundled_module_source(span.source.as_deref()))
            && param_args.is_empty()
            && kwargs.is_empty()
        {
            let elements = args
                .iter()
                .map(|argument| self.infer(argument))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(AstType::storage_of(self.ctx, elements));
        }
        if let Some(element) = self.infer_pack_element_construction(
            span.clone(),
            name,
            false,
            param_args,
            args,
            kwargs,
        ) {
            return element;
        }
        if param_args.is_empty() {
            let type_parameter = self
                .param_scopes
                .borrow()
                .types
                .iter()
                .rev()
                .find_map(|scope| scope.get(name).map(TableType::handle))
                .or_else(|| {
                    self.self_decls
                        .iter()
                        .filter(|declaration| declaration.name() == name)
                        .find_map(|declaration| self.type_parameter(declaration).ok().flatten())
                })
                // A trait member's `Self` is its `_Self` binder.
                .or_else(|| {
                    self.self_ty
                        .as_ref()
                        .map(TableType::handle)
                        .filter(|ty| name == "Self" && ty.is_type_parameter(self.ctx))
                });
            if let Some(ty) = type_parameter
                && let Some(binder) = ty.type_binder(self.ctx)
                && let Some(bounds) = ty.type_binder_bounds(self.ctx)
                && (!args.is_empty()
                    || !kwargs.is_empty()
                    || bounds
                        .iter()
                        .any(|bound| self.bound_default_constructs(bound)))
            {
                if !(args.is_empty() && kwargs.is_empty()) {
                    return self.infer_type_param_copy_construction(
                        span,
                        &binder.name,
                        ty,
                        param_args,
                        args,
                        kwargs,
                    );
                }
                self.record_default_construction(span, &binder.name, &self.held_type(ty)?)?;
                return Ok(ty);
            }
        }
        self.reject_nested_self_reference(name)?;
        if !self.binds(name) {
            return self.infer_unbound_call(span, name, param_args, args, kwargs);
        }
        // A call through a compile-time function value (`comptime h = sq`,
        // `h(7)`) is the call of the function it folds to, `sq(7)`, never
        // of the binding.
        let folded = self
            .folded_function_callee(name)
            .filter(|function| function.symbol != name);
        if let Some(function) = folded.as_ref().filter(|function| {
            function.is_bare() && self.binding_scope(&function.symbol) == Some(0)
        }) {
            let called =
                self.infer_call(span.clone(), &function.symbol, param_args, args, kwargs)?;
            self.record_at(span)
                .overload_target
                .get_or_insert_with(|| function.symbol.to_string());
            return Ok(called);
        }
        self.record_permitted_call_capture(name);
        if let Some(owner) = self.lookup_owner(name) {
            self.record_at(span.clone()).binding = Some(owner);
        }
        let origin_signatures = self.lookup_callable_origins(name).unwrap_or_default();
        if let Some(candidates) = self.lookup_overloads(name) {
            return self.with_argument_memo(|| {
                let OverloadProbes {
                    matches,
                    availability_failures,
                    bound_failures,
                    argument_failure,
                } = self.probe_overload_candidates(
                    &OverloadCall {
                        span: &span,
                        name,
                        param_args,
                        args,
                        kwargs,
                    },
                    &candidates,
                    &origin_signatures,
                );
                match select_callable_overload(matches) {
                    Ok((ret, target, selected_index, error)) => {
                        reject_unavailable(origin_signatures.get(selected_index))?;
                        self.record_at(span.clone()).overload_target = Some(target.clone());
                        if let Some(&selected) = candidates.get(selected_index) {
                            let (.., attributes, prepared) = self.infer_callable_ty(
                                &span,
                                name,
                                selected,
                                (param_args, origin_signatures.get(selected_index)),
                                args,
                                kwargs,
                            )?;
                            self.record_declared_attributes(span.clone(), &attributes);
                            if let Some(mut contract) =
                                self.bound_direct_calls.borrow_mut().remove(&span)
                            {
                                contract.target.clone_from(&target);
                                self.record_direct_call_contract(&span, param_args, contract);
                            }
                            self.record_call_environment_effects(
                                span.clone(),
                                prepared,
                                param_args,
                                &attributes.source_order(),
                                args,
                                kwargs,
                            )?;
                            // Overloads share the bare-name effect entry (a
                            // conservative union); replay it and any call-through
                            // residues exactly like the single-callable path.
                            let bindings = self.call_bindings.borrow_mut().remove(&span);
                            self.apply_transfer_effects(
                                name,
                                None,
                                args,
                                &span,
                                &bindings.unwrap_or_default(),
                            )?;
                            let prepared = self.held_type(prepared)?;
                            self.record_call_through(name, &prepared, args);
                            let callee_decls = prepared
                                .as_generic_func()
                                .map_or_default(|generic| generic.argument_view());
                            self.apply_call_through_effects(
                                name,
                                &callee_decls,
                                None,
                                param_args,
                                args,
                                &span,
                            )?;
                            self.record_free_call_result_origins(
                                &span,
                                &prepared,
                                origin_signatures.get(selected_index),
                                args,
                                kwargs,
                            );
                        }
                        if let Some(error) = error.filter(|ty| !self.is_never(*ty)) {
                            self.require_call_error(
                                span.clone(),
                                format!(
                                    "call to raising function '{}'",
                                    mojito_common::error::declared_spelling(name)
                                ),
                                error,
                            )?;
                        }
                        self.record_view_result_borrow(&span, ret);
                        self.type_handle(
                            &self.bind_call_result_origins(&span, self.held_type(ret)?),
                        )
                    }
                    Err(OverloadSelect::NoMatch) => {
                        // The stdlib scalar `range` family: upstream's overloads
                        // are dtype-inferred with no explicit spelling, so a
                        // scalar argument can never match the Int defs. The
                        // stdlib-set guard (a candidate returning a range-family
                        // struct) keeps a user's shadowing `range` overloads on
                        // the ordinary diagnostic path.
                        if super::builtins::names_range(name)
                            && param_args.is_empty()
                            && kwargs.is_empty()
                            && candidates
                                .iter()
                                .filter_map(|ty| ty.dyn_cast::<FuncType>(self.ctx))
                                .filter_map(|func| {
                                    SignatureTypes::of(self.ctx, &func)
                                        .result?
                                        .non_pointer_struct(self.ctx)
                                })
                                .any(|applied| {
                                    mojito_types::types::SCALAR_RANGE_FAMILY
                                        .iter()
                                        .any(|family| applied.symbol.contains(family.name()))
                                })
                            && let Some(ty) = self.infer_scalar_range(&span, args)?
                        {
                            return Ok(ty);
                        }
                        if let Some(failure) = argument_failure {
                            return Err(failure);
                        }
                        if availability_failures.is_empty()
                            && let [failure] = bound_failures.as_slice()
                        {
                            return Err(failure.clone());
                        }
                        Err(TypeError::BadCall {
                            func: mojito_common::error::declared_spelling(name).to_string(),
                            reason: match availability_failures.as_slice() {
                                [Some(reason)] => reason.clone(),
                                _ => "no overload matches the supplied arguments".to_string(),
                            },
                        })
                    }
                    Err(OverloadSelect::Ambiguous) => Err(TypeError::BadCall {
                        func: mojito_common::error::declared_spelling(name).to_string(),
                        reason: "ambiguous overloaded call".to_string(),
                    }),
                }
            });
        }
        // `objs[0](3)` / `grid[i, j](x)`: value brackets over an indexable
        // runtime binding are a subscript, not compile-time parameter
        // application — current Mojo dispatches the element call. A struct
        // carrying its own callable contract keeps parameter application
        // (specialized callable values), and non-value bracket forms keep the
        // parenthesization hint in `infer_callable_ty`.
        let Some(ty) = self.lookup(name) else {
            return Err(TypeError::InvariantViolation(format!(
                "callee '{name}' is bound to no value"
            )));
        };
        if let Some(applied) = ty.non_pointer_struct(self.ctx)
            && !param_args.is_empty()
            && param_args
                .iter()
                .all(|argument| matches!(argument, mojito_ast::ast::ParamArg::Value(_)))
            && self.declared_callable_contract(ty).is_none()
            && self
                .structs
                .get(applied.symbol.as_str())
                .is_some_and(|info| info.methods.contains_key("__getitem__"))
        {
            let indices: Vec<Expr> = param_args
                .iter()
                .filter_map(|argument| match argument {
                    mojito_ast::ast::ParamArg::Value(value) => Some(value.clone()),
                    mojito_ast::ast::ParamArg::Named { .. } => None,
                })
                .collect();
            let Some(syntax_id) = span.syntax else {
                return Err(TypeError::InvariantViolation(
                    "an element call has no syntax identity".to_string(),
                ));
            };
            let call = Expr {
                kind: ExprKind::Identifier(name.to_string()),
                span: span.span,
                source: span.source,
                syntax_id,
            };
            let receiver = super::initializer_list::spelled_node(
                &call,
                1,
                ExprKind::Identifier(name.to_string()),
                call.span,
            );
            return self.infer_element_call(&call, receiver, indices, args, kwargs);
        }
        reject_unavailable(origin_signatures.first())?;
        let dispatches = ty.non_pointer_struct(self.ctx).is_some()
            || ty.callable_contract(self.ctx).is_some()
                && self.binding_scope(name).is_some_and(|scope| scope > 0);
        let indirect_target = dispatches
            .then(|| self.indirect_callable_target(ty))
            .flatten();
        let contract = self.closure_contract(ty).unwrap_or(ty);
        if indirect_target.is_some() && contract.generic_func(self.ctx).is_some() {
            let (contract, arguments) = self.instantiate_generic_callable_value(
                name,
                self.held_type(contract)?,
                param_args,
            )?;
            self.record_at(span.clone()).instantiated_callable_contract = Some((
                self.type_handle(&contract)?,
                self.argument_handles(&arguments)?,
            ));
        }
        self.reject_trait_callable_call(ty)?;
        self.record_callable_defaults(&span, ty)?;
        let (ret, _, error, _, _, attributes, ty) = self.infer_callable_ty(
            &span,
            name,
            ty,
            (param_args, origin_signatures.first()),
            args,
            kwargs,
        )?;
        self.record_declared_attributes(span.clone(), &attributes);
        // A module `def` is applied by its name, and a capture-free nested
        // one, which a run-time call reaches through its closure, by the
        // symbol it lowers to.
        let nested = self
            .nested_application(name)
            .and_then(|listed| listed.first()?.symbol())
            .map(str::to_string);
        let bound_call = self
            .bound_direct_calls
            .borrow_mut()
            .remove(&span)
            .filter(|_| indirect_target.is_none() || nested.is_some());
        // Replay the callee's loan-transfer effects against the actuals.
        let bindings = self.call_bindings.borrow_mut().remove(&span);
        self.apply_transfer_effects(name, None, args, &span, &bindings.unwrap_or_default())?;
        // A call through one of the current body's own callable parameters
        // records a higher-order residue for this body's callers to resolve;
        // a call to a callee WITH such residues resolves them against the
        // concrete callables this call supplies.
        let callee = self.held_type(ty)?;
        self.record_call_through(name, &callee, args);
        let callee_decls = callee
            .as_generic_func()
            .map_or_default(|generic| generic.argument_view());
        self.apply_call_through_effects(name, &callee_decls, None, param_args, args, &span)?;
        // A callable struct value dispatches `Struct.__call__`; replay its
        // effects with the callee binding as the receiver actual.
        if let Some(applied) = ty.non_pointer_struct(self.ctx) {
            let callee_value = Expr {
                kind: ExprKind::Identifier(name.to_string()),
                span: span.span,
                source: span.source.clone(),
                syntax_id: mojito_common::token::SyntaxId::fresh(),
            };
            let method_key = format!("{}.__call__", applied.symbol);
            let effect_key = indirect_target.as_deref().unwrap_or(&method_key);
            self.apply_transfer_effects(
                effect_key,
                Some(&callee_value),
                args,
                &span,
                &SolvedTypes::default(),
            )?;
        }
        self.record_call_environment_effects(
            span.clone(),
            ty,
            param_args,
            &attributes.source_order(),
            args,
            kwargs,
        )?;
        if let Some(target) = indirect_target {
            self.record_at(span.clone()).overload_target = Some(target);
        }
        self.record_view_result_borrow(&span, ret);
        if let Some(generic) = callee.as_generic_func() {
            self.record_at(span.clone()).declared_result =
                Some(self.type_handle(generic.func.result_ty())?);
        }
        self.record_free_call_result_origins(
            &span,
            &callee,
            origin_signatures.first(),
            args,
            kwargs,
        );
        // A call through a module constant's function value (`comptime g =
        // twice[4]`, `g()`, or an overload its annotation selected), typed
        // by the selected signature, is the call of that function, as
        // upstream folds a call of a `#kgen.func.symbol` constant; a local
        // one calls its slot.
        let module_def = self.binding_scope(name) == Some(0) && ty.callable(self.ctx).is_some();
        let mut bound_call =
            bound_call
                .filter(|_| module_def || nested.is_some())
                .map(|mut contract| {
                    if let Some(symbol) = nested {
                        contract.target = symbol;
                    }
                    contract
                });
        if let Some(function) = folded.filter(|_| self.binding_scope(name) == Some(0)) {
            let arguments = self.folded_call_arguments(&span, &callee, &function)?;
            // The call applies the function the constant folds to, over
            // its whole declared list.
            if let Some(contract) = bound_call.as_mut() {
                contract.target = function.symbol.to_string();
                if !function.is_bare() {
                    contract.param_decls = self
                        .function_symbol_signature(&function.symbol)
                        .as_ref()
                        .and_then(Ty::as_generic_func)
                        .map_or_default(|generic| generic.decls.to_vec());
                    contract.instantiated_args.clone_from(&arguments);
                }
            }
            let mut record = self.record_at(span.clone());
            record.overload_target = Some(function.symbol.to_string());
            if !function.is_bare() {
                record.generic_instantiation =
                    Some(mojito_checked::checked::GenericInstantiation {
                        callee: function.symbol.into_string(),
                        arguments,
                    });
            }
        }
        if let Some(contract) = bound_call {
            self.record_direct_call_contract(&span, param_args, contract);
        }
        let ret = self.bind_call_result_origins(&span, self.held_type(ret)?);
        if let Some(error) = error.filter(|ty| !self.is_never(*ty)) {
            let message = format!(
                "call to raising function '{}'",
                mojito_common::error::declared_spelling(name)
            );
            self.require_call_error(span, message, error)?;
        }
        self.type_handle(&ret)
    }

    /// The whole declared list of `function`, the symbol a module constant
    /// folds to, as the call at `span` through that constant's value of
    /// type `value` binds it. `function`'s arguments already hold that
    /// whole list, each slot the bracket left open being `Origin::Unbound`
    /// for each call to infer (`declared_symbol_arguments`); the call fills
    /// each such slot, by its binder, with what it inferred over the
    /// generator `value`.
    fn folded_call_arguments(
        &self,
        span: &SourceSpan,
        value: &Ty,
        function: &mojito_types::ct::FuncSymbolRef,
    ) -> Result<Vec<PayloadTyArg>, TypeError> {
        let bound = self.argument_handles(&function.arguments)?;
        let open = value.as_generic_func().map(|generic| generic.decls);
        let declared = self
            .function_symbol_signature(&function.symbol)
            .as_ref()
            .and_then(Ty::as_generic_func)
            .map(|generic| generic.decls.to_vec());
        let inferred = self.fact(span, |facts| {
            facts
                .generic_instantiation
                .as_ref()
                .map(|instantiation| &instantiation.arguments)
        });
        let (Some(open), Some(declared), Some(inferred)) = (open, declared, inferred) else {
            return Ok(bound);
        };
        if bound.len() != declared.len() {
            return Ok(bound);
        }
        Ok(declared
            .iter()
            .zip(&bound)
            .map(|(decl, bound)| {
                open.iter()
                    .position(|candidate| candidate.id() == decl.id())
                    .and_then(|slot| inferred.get(slot))
                    .unwrap_or(bound)
                    .clone()
            })
            .collect())
    }

    /// The declared parameter types of the function the module constant
    /// `name` folds to when it applies that function at compile-time
    /// arguments (`comptime b = ident[Int]`), before their substitution.
    fn folded_declared_params(&self, name: &str) -> Option<Vec<Ty>> {
        if self.binding_scope(name) != Some(0) {
            return None;
        }
        let function = self
            .folded_function_callee(name)
            .filter(|function| function.symbol != name && !function.is_bare())?;
        self.function_symbol_signature(&function.symbol)?
            .as_generic_func()
            .map(|generic| generic.func.value_types().cloned().collect())
    }

    /// A non-method call whose result is a ref-field struct (a borrowing
    /// view/iterator) lends its borrowed sources to the result, exactly as the
    /// method-receiver rule in `infer_method_call` does: record the
    /// view-result adjustment so lowering anchors the result and establishes
    /// caller-side loans. Reference results carry their own loan channel, and
    /// an already-recorded adjustment (captures, instantiated contracts) wins.
    fn record_view_result_borrow(&self, span: &SourceSpan, ret: AstType) {
        // Reference fields and origin-bearing pointer fields (upstream's
        // `Pointer[T, Self.o]` iterator storage) both borrow.
        if ret.non_pointer_struct(self.ctx).is_some() && self.type_carries_loans(ret) {
            self.record_at(span.clone())
                .view_result
                .get_or_insert_default();
        }
    }

    /// Resolve a free call's view-return contract (the selected overload's
    /// `CallableOriginSignature::view_return`) against its arguments and
    /// record the result's origin slots; see `record_call_result_origins`.
    /// The slots are matched exactly as the call typing matched them.
    fn record_free_call_result_origins(
        &self,
        span: &SourceSpan,
        callee: &Ty,
        signature: Option<&super::CallableOriginSignature>,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) {
        let Some(signature) = signature.filter(|signature| !signature.view_return.is_empty())
        else {
            return;
        };
        let Some(FuncTy {
            names,
            required,
            variadic,
            kw_variadic,
            positional_only,
            keyword_only,
            ..
        }) = callee.callable()
        else {
            return;
        };
        let kw_names: Vec<&str> = kwargs
            .iter()
            .filter(|argument| !argument.is_forwarded())
            .map(|argument| argument.name.as_str())
            .collect();
        let Ok(matched) = match_call_slots(
            names,
            required,
            *positional_only,
            *keyword_only,
            args.len(),
            &kw_names,
            CallVariadics {
                positional: variadic.is_some(),
                keyword: kw_variadic.is_some(),
            },
        ) else {
            return;
        };
        self.record_call_result_origins(
            span,
            &signature.view_return,
            &matched.slots,
            args,
            kwargs,
            None,
        );
    }

    /// Type the bare element-call spelling `call` — `objs[0](3)`,
    /// `a.b[i](x)`, `grid[i, j](x)` — as the invocation of the element its
    /// brackets subscript, `(receiver[indices])(args)`, as current Mojo
    /// reads it: the brackets are a run-time subscript of `receiver`, an
    /// indexable value with no callable contract of its own. The call's
    /// node holds that spelled construction.
    pub(super) fn infer_element_call(
        &self,
        call: &Expr,
        receiver: Expr,
        indices: Vec<Expr>,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<AstType, TypeError> {
        let subscript = match <[Expr; 1]>::try_from(indices) {
            Ok([index]) => ExprKind::Index {
                object: Box::new(receiver),
                index: Box::new(index),
            },
            Err(indices) => ExprKind::MultiIndex {
                object: Box::new(receiver),
                args: indices
                    .into_iter()
                    .map(mojito_ast::ast::SubscriptArg::Index)
                    .collect(),
            },
        };
        let element = super::initializer_list::spelled_node(call, 2, subscript, call.span);
        let spelled = super::initializer_list::spelled_node(
            call,
            0,
            ExprKind::Invoke {
                callee: Box::new(element),
                param_args: Vec::new(),
                args: args.to_vec(),
                kwargs: kwargs.to_vec(),
            },
            call.span,
        );
        let ty = self.infer(&spelled)?;
        self.record_spelled_construction(call, spelled, ty)?;
        Ok(ty)
    }

    /// Record on the call at `span` of a value of type `ty` the function whose
    /// defaults its type holds.
    pub(super) fn record_callable_defaults(
        &self,
        span: &SourceSpan,
        ty: AstType,
    ) -> Result<(), TypeError> {
        if ty.callable(self.ctx).is_none() {
            return Ok(());
        }
        let ty = self.held_type(ty)?;
        if let Some(defaults) = ty.callable().and_then(|func| func.defaults.clone()) {
            self.record_at(span.clone()).callable_defaults = Some(defaults);
        }
        Ok(())
    }

    /// Reject invoking a value whose type is a non-`thin` `def(...)`: that
    /// spelling names a trait, so the value has upstream's
    /// `AnyTrait[def(...)]` type, which its `__call__` requirement's `Self`
    /// cannot take.
    pub(super) fn reject_trait_callable_call(&self, ty: AstType) -> Result<(), TypeError> {
        match ty.dyn_cast::<FuncType>(self.ctx) {
            Some(func) if func.metadata.origins.environment == PayloadEnvironment::Default => {
                let ty = ty.display(self.printer());
                Err(TypeError::BadCall {
                    func: "__call__".to_string(),
                    reason: format!(
                        "parameter '_Self' has '{ty}' type, but value has type 'AnyTrait[{ty}]'"
                    ),
                })
            }
            _ => Ok(()),
        }
    }

    /// Check a call of `ty`, named `name`, with bracket `param_args`;
    /// `signature` lists the `ref` contracts over each of the callee's
    /// origin binders, for an origin the bracket binds.
    pub(super) fn infer_callable_ty(
        &self,
        span: &SourceSpan,
        name: &str,
        ty: AstType,
        (param_args, signature): (
            &[mojito_ast::ast::ParamArg],
            Option<&CallableOriginSignature>,
        ),
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<InferredCall, TypeError> {
        // The bracket binds the whole declared list first, and what it
        // bound is substituted into the signature; then the ordinary
        // arguments bind, and infer the compile-time parameters left open.
        if ty.generic_func(self.ctx).is_some() {
            let callee = self.held_type(ty)?;
            let decls = callee.generator_params().unwrap_or_default();
            let explicit = self.explicit_type_args(name, decls, param_args)?;
            let bound = self.bind_bracket_origins(callee.clone(), explicit.origins());
            return self.infer_generic_call(
                span,
                (name, signature),
                self.type_handle(&bound)?,
                (param_args, explicit),
                args,
                kwargs,
            );
        }
        let callable = match ty.callable_bound(self.ctx) {
            Some(bound) => Some(bound),
            None => match ty.non_simd_struct(self.ctx) {
                Some(applied) => {
                    Some(self.declared_callable_contract(ty).ok_or_else(|| {
                        self.struct_not_callable(name, &applied.symbol, param_args)
                    })?)
                }
                None => None,
            },
        };
        if let Some(callable) = callable {
            return self
                .infer_callable_ty(span, name, callable, (param_args, signature), args, kwargs)
                .map(|call| with_callee(call, ty));
        }
        let callee = self.held_type(ty)?;
        let Some(func) = callee.as_func() else {
            return Err(TypeError::NotCallable {
                name: name.to_string(),
                ty: ty.display(self.printer()).to_string(),
            });
        };
        // A non-generic function takes no compile-time parameters.
        if !param_args.is_empty() {
            return Err(TypeError::WrongTypeArgCount {
                name: name.to_string(),
                expected: 0,
                got: param_args.len(),
            });
        }
        let super::origins::CallableContracts {
            params: ref_params,
            result: ref_return,
        } = super::origins::CallableContracts::of(func, &[]);
        let params: Vec<Ty> = func.value_types().cloned().collect();
        let ret = func.result_ty().clone();
        let FuncTy {
            names,
            required,
            variadic,
            variadic_convention,
            kw_variadic,
            positional_only,
            keyword_only,
            error,
            conventions,
            ..
        } = func.clone();

        // Match positional then keyword arguments to the regular parameter slots
        // (extra positional args overflow into a `*args` parameter), then check
        // each supplied argument coerces to its parameter's type (an unfilled slot
        // uses the default, already type-checked at the definition site).
        let forwarded_element = self.forwarded_kwargs_element(name, kwargs)?;
        let kw_names: Vec<&str> = kwargs
            .iter()
            .filter(|argument| !argument.is_forwarded())
            .map(|argument| argument.name.as_str())
            .collect();
        let has_kw_collector = kw_variadic.is_some();
        let kw_collector = kw_variadic;
        if forwarded_element.is_some() && kw_collector.is_none() {
            return Err(TypeError::BadCall {
                func: name.to_string(),
                reason: "`**kwargs^` requires a callee with a `**kwargs` collector".to_string(),
            });
        }
        let forwards = self.forwarded_pack_arguments(name, args, variadic.is_some())?;
        let matched = match_call_slots(
            &names,
            &required,
            positional_only,
            keyword_only,
            args.len(),
            &kw_names,
            CallVariadics {
                positional: variadic.is_some(),
                keyword: kw_collector.is_some(),
            },
        )
        .map_err(|e| e.into_type_error(name))?;
        let collector = self.optional_handle(variadic.as_ref())?;
        self.reject_forwarded_pack(name, args, (&forwards, collector), &matched)?;
        mojito_ast::call::bind_keyword_forward(&matched, forwarded_element.is_some())
            .map_err(|error| error.into_type_error(name))?;
        let (slots, overflow, kw_overflow) = (
            matched.slots,
            matched.positional_overflow,
            matched.keyword_overflow,
        );
        // A call through a module constant applying a function at its
        // compile-time arguments calls that function's specialization,
        // whose declaration says which parameters it receives by address.
        let addressed = self
            .folded_declared_params(name)
            .filter(|folded| folded.len() == params.len())
            .unwrap_or_else(|| params.clone());
        let addressed = self.type_handles(&addressed)?;
        let expecteds = self.type_handles(&params)?;
        let mut score = 0;
        for (i, slot) in slots.iter().enumerate() {
            let arg = match slot {
                ArgSlot::Positional(p) => &args[*p],
                ArgSlot::Keyword(k) => &kwargs[*k].value,
                ArgSlot::Default => continue,
            };
            let expected = expecteds[i];
            let arg_ty = self.infer_with_expected(arg, expected, true)?;
            self.reject_generic_function_value(name, &names[i], arg, arg_ty, expected)?;
            if !self.record_implicit_conversion(arg, arg_ty, expected)? {
                return Err(self.argument_mismatch(name, &names[i], expected, arg_ty));
            }
            score += self.conversions(arg_ty, expected);
            // Only a `var`/`deinit` parameter *consumes* its argument (moving the
            // value in). `read` (the default), `mut`, and `ref` all **borrow** — no
            // copy — so passing a non-Copyable value to them is fine.
            if let Some(Some(ArgConvention::Var | ArgConvention::Deinit)) = conventions.get(i) {
                self.check_consuming_as(
                    arg,
                    arg_ty,
                    &format!("argument '{}' to '{}'", names[i], name),
                    super::traits::ConsumeKind::Forward,
                )?;
            }
        }
        let collected = match &variadic {
            Some(element) => {
                let (collected_score, collected) =
                    self.check_collected_arguments(name, element, &overflow, args)?;
                score += collected_score;
                collected
            }
            None => Vec::new(),
        };
        self.check_owned_collector((name, variadic_convention), &overflow, args)?;
        if let Some(elem) = kw_collector {
            let expected = self.type_handle(&elem)?;
            for index in kw_overflow {
                let expression = &kwargs[index].value;
                let found = self.infer_with_expected(expression, expected, true)?;
                if !self.record_implicit_conversion(expression, found, expected)? {
                    return Err(TypeError::TypeMismatch {
                        expected: elem.to_string(),
                        found: found.display(self.printer()).to_string(),
                        context: format!(
                            "keyword '{}' collected by '{}'",
                            kwargs[index].name, name
                        ),
                    });
                }
                self.check_consuming(
                    expression,
                    found,
                    &format!("keyword '{}' collected by '{name}'", kwargs[index].name),
                )?;
                score += self.conversions(found, expected);
            }
            if let Some(found) = forwarded_element
                && !found.is_equal_canon(self.ctx, expected)
            {
                return Err(TypeError::TypeMismatch {
                    expected: self.string_dict_of(expected),
                    found: self.string_dict_of(found),
                    context: format!("forwarded keyword arguments to '{name}'"),
                });
            }
        }

        // Borrow check (mutable-XOR-shared), root-sensitive: within one call a
        // variable borrowed exclusively (`mut`/`ref`) or moved (`^`) may not be
        // borrowed again — mutably, shared, or moved.
        let (effective_conventions, return_ref, bool_bindings) = self
            .solve_call_origins_with_bool_bindings(
                &slots,
                &conventions,
                (
                    &ref_params,
                    self.bind_ref_sig_pack_origin(ref_return.as_ref(), &overflow, args)?
                        .as_ref(),
                    &|_| false,
                ),
                args,
                kwargs,
                super::origins::CalleeArguments {
                    names: &names,
                    receiver: super::origins::CalleeReceiver::Absent,
                },
            )
            .map_err(|error| name_ref_origin_mismatch(error, name, &names))?;
        let collected = self.collected_arguments((name, variadic_convention), collected);
        let bound = self.type_handles(&params)?;
        self.check_free_call_aliasing(
            &ExclusivityCallee::of_function(
                (span, name),
                &names,
                (&bound, &bound),
                &ref_params,
                signature.map_or_else(Default::default, |signature| {
                    std::borrow::Cow::Borrowed(&signature.accesses)
                }),
                Some(&collected),
            ),
            &effective_conventions,
            &slots,
            args,
            kwargs,
        )?;
        self.record_call_conventions(
            span,
            &slots,
            &effective_conventions,
            &self.declared_slots(&conventions, &addressed, &bound),
            Gathered::of_convention(variadic_convention, &overflow),
        );
        self.record_argument_borrows(
            &slots,
            &effective_conventions,
            Gathered::of_convention(variadic_convention, &overflow),
            args,
            kwargs,
            None,
        );

        self.stash_direct_call(
            (span, name),
            (
                &slots,
                &addressed,
                &bound,
                &conventions,
                &effective_conventions,
            ),
            (
                gathered_at_elements(
                    &self.seam,
                    variadic.as_ref(),
                    &overflow,
                    (&[], &[]),
                    |element| Ok(element.clone()),
                )?,
                variadic_convention,
            ),
            (&[], &[]),
            (&ret, return_ref.as_ref(), error.as_ref()),
        )?;
        let result = self.free_call_result(span, return_ref, ret)?;
        Ok((
            self.type_handle(&result)?,
            concrete_overload_rank(
                self.ctx,
                score,
                variadic.is_some() || has_kw_collector,
                bound.iter().copied(),
            ) + self
                .argument_binding(
                    variadic.as_ref().map(|_| overflow.len()),
                    &slots,
                    &conventions,
                    &expecteds,
                    args,
                    kwargs,
                )
                .rank(),
            self.optional_handle(error.as_ref())?,
            bool_bindings,
            0,
            DeclaredAttributes::default(),
            ty,
        ))
    }

    /// Type a call to a generic function: solve its type parameters from the
    /// argument types, then check each argument coerces to the substituted
    /// parameter type and return the substituted result type.
    /// [`Self::infer_callable_ty`] of the generic function `generic`, with
    /// what its bracket `param_args` bound, `explicit`, already substituted
    /// into its signature. An argument the call leaves out solves the
    /// binders its parameter's type names from its default's solved type
    /// in `signature`, as an argument of that type would.
    fn infer_generic_call(
        &self,
        span: &SourceSpan,
        (name, signature): (&str, Option<&CallableOriginSignature>),
        generic: AstType,
        (param_args, explicit): (&[mojito_ast::ast::ParamArg], ExplicitTypes),
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<InferredCall, TypeError> {
        let callee = self.held_type(generic)?;
        let Some(FuncGeneratorTy {
            decls: binders,
            func:
                func @ FuncTy {
                    names,
                    required,
                    variadic,
                    variadic_convention,
                    kw_variadic,
                    positional_only,
                    keyword_only,
                    raises: _,
                    error,
                    conventions,
                    ..
                },
        }) = callee.as_generic_func()
        else {
            return Err(TypeError::InvariantViolation(format!(
                "generic call inference received non-generic callee '{name}'"
            )));
        };
        let contracts = super::origins::CallableContracts::of(func, binders);
        let ref_params = &contracts.params;
        let patterns: Vec<Ty> = func.value_types().cloned().collect();
        let default_solves = signature.map_or(&[][..], |signature| &signature.default_solves);
        let decls = &*ParamDecl::argument_view(binders);
        let forwarded_element = self.forwarded_kwargs_element(name, kwargs)?;
        if forwarded_element.is_some() && kw_variadic.is_none() {
            return Err(TypeError::BadCall {
                func: name.to_string(),
                reason: "`**kwargs^` requires a callee with a `**kwargs` collector".to_string(),
            });
        }
        let kw_names: Vec<&str> = kwargs
            .iter()
            .filter(|argument| !argument.is_forwarded())
            .map(|argument| argument.name.as_str())
            .collect();
        let forwards = self.forwarded_pack_arguments(name, args, variadic.is_some())?;
        let matched = match_call_slots(
            names,
            required,
            *positional_only,
            *keyword_only,
            args.len(),
            &kw_names,
            CallVariadics {
                positional: variadic.is_some(),
                keyword: kw_variadic.is_some(),
            },
        )
        .map_err(|e| e.into_type_error(name))?;
        mojito_ast::call::bind_keyword_forward(&matched, forwarded_element.is_some())
            .map_err(|error| error.into_type_error(name))?;
        let spread_binding = Self::bind_spreads(name, &matched, &forwards)?;
        let (slots, overflow, kw_overflow) = (
            matched.slots,
            matched.positional_overflow,
            matched.keyword_overflow,
        );
        let mut use_params = Vec::new();
        let mut use_names = Vec::new();
        let mut arg_tys = Vec::new();
        let mut arg_exprs = Vec::new();
        // What the one solve reads: a `ref` argument whose clause names an
        // `AddressSpace` binder solves as the reference it lends.
        let (mut solve_params, mut solve_actuals) = (Vec::new(), Vec::new());
        let solving = |arg: &Expr, parameter: AstType, earlier: (&[AstType], &[AstType])| {
            self.solving_argument_ty(arg, parameter, decls, &explicit.subst, earlier)
        };
        for (i, slot) in slots.iter().enumerate() {
            let arg = match slot {
                ArgSlot::Positional(p) => &args[*p],
                ArgSlot::Keyword(k) => &kwargs[*k].value,
                ArgSlot::Default => continue,
            };
            let parameter = &patterns[i];
            use_params.push(parameter.clone());
            use_names.push(names[i].clone());
            let pattern = self.type_handle(parameter)?;
            let actual = solving(arg, pattern, (&solve_params, &solve_actuals))?;
            let actual = self.callable_bound_argument(name, &names[i], arg, actual, pattern)?;
            let (solve_param, solve_actual) = self.reference_solve_pair(
                ref_params.get(i).and_then(Option::as_ref),
                (pattern, actual),
                arg,
                binders,
            )?;
            solve_params.push(solve_param);
            solve_actuals.push(solve_actual);
            arg_tys.push(actual);
            arg_exprs.push(arg);
        }
        if let Some(elem) = variadic.as_ref() {
            let pattern = self.type_handle(elem)?;
            for &p in &overflow {
                use_params.push(elem.clone());
                use_names.push(self.collector_name(name).to_string());
                let actual = match Self::unpacked_at(&forwards, spread_binding, p) {
                    Some(unpacked) => self.bind_unpacked_pack(
                        name,
                        &args[p],
                        unpacked,
                        pattern,
                        Some(*variadic_convention == Some(ArgConvention::Var)),
                    )?,
                    None => solving(&args[p], pattern, (&solve_params, &solve_actuals))?,
                };
                arg_tys.push(actual);
                arg_exprs.push(&args[p]);
            }
        }
        let mut keyword_actuals = Vec::new();
        if let Some(element) = kw_variadic.as_ref() {
            for &index in &kw_overflow {
                let actual = self.infer(&kwargs[index].value)?;
                use_params.push(element.clone());
                use_names.push(kwargs[index].name.clone());
                arg_tys.push(actual);
                keyword_actuals.push((index, actual));
            }
            if let Some(actual) = forwarded_element {
                use_params.push(element.clone());
                use_names.push("kwargs".to_string());
                arg_tys.push(actual);
            }
        }
        // One solve binds the declared list: its origin binders from the
        // places the arguments lend, and from the solved default of each
        // argument the call leaves out, beside its type and value binders.
        let SolvedCall {
            bound:
                BoundParameters {
                    subst,
                    arguments: tyargs,
                    mut attributes,
                    ..
                },
            origins,
        } = self.resolve_generic_call_params(
            (name, binders),
            (param_args, &explicit),
            (
                &use_names,
                (&solve_params, &use_params),
                (&solve_actuals, &arg_tys, &arg_exprs),
            ),
            (&slots, names, &patterns, default_solves),
        )?;
        if spread_binding == Some(SpreadBinding::Concatenated) {
            Self::reject_concatenation_into_bracket(name, decls, &tyargs)?;
        }
        let (use_params, params, variadic, ret, ref_return) = self.bound_generic_callee(
            func,
            contracts.result,
            origins.as_ref(),
            &use_params,
            binders,
        );
        let bracket = explicit
            .origins()
            .iter()
            .map(|bound| (bound.id, bound.origin.clone()))
            .collect::<HashMap<_, _>>();
        let declared = self.declared_call_arguments(binders, &tyargs, &bracket, origins.as_ref());
        let CallValues { values, open } = Self::call_values((binders, &declared), decls, &tyargs);
        let resolve_type = |ty: AstType| {
            let expanded = super::generics::expand_solved_packs(&self.seam, ty, decls, &tyargs);
            let substituted = self.resolve_assoc_ty(subst.rebound_type(self.ctx, expanded));
            self.resolve_dependent_ty(substituted, &values)
                .map(|resolved| self.defer_mutability_reads(resolved, &open))
        };
        let resolve = |ty: &Ty| self.held_type(resolve_type(self.type_handle(ty)?)?);
        self.record_pack_element_conversions(decls, &tyargs, &use_params, &arg_tys, &arg_exprs)?;
        let (mut conversions, mut simd_erasures) = (0, 0);
        for ((aty, pty), expression) in arg_tys.iter().zip(&use_params).zip(arg_exprs) {
            let pattern = self.type_handle(pty)?;
            if pattern.is_pack_spread(self.ctx) {
                // Each pack element was checked independently against the pack's
                // bounds during inference; there is intentionally no single
                // substituted element type to coerce every argument into.
                conversions += pack_element_conversion_count(self.ctx, *aty);
                continue;
            }
            simd_erasures += usize::from(
                pattern.is_type_parameter(self.ctx) && aty.simd_shape(self.ctx).is_some(),
            );
            // Re-inferred against the solved parameter: a display argument
            // constructs that parameter's collection.
            let expected = resolve_type(pattern)?;
            let actual = self.infer_with_expected(expression, expected, true)?;
            if !self.record_implicit_conversion(expression, actual, expected)? {
                return Err(TypeError::TypeMismatch {
                    expected: expected.display(self.printer()).to_string(),
                    found: actual.display(self.printer()).to_string(),
                    context: format!(
                        "argument to '{}'",
                        mojito_common::error::declared_spelling(name)
                    ),
                });
            }
            conversions += self.conversions(actual, expected);
        }
        if let Some(element) = kw_variadic.as_ref() {
            conversions += self.check_collected_keywords(
                name,
                resolve_type(self.type_handle(element)?)?,
                (keyword_actuals, forwarded_element),
                kwargs,
            )?;
        }
        let expected = |slot: usize| resolve_type(self.type_handle(&params[slot])?);
        self.check_consumed_slots((name, names), &slots, conventions, expected, args, kwargs)?;
        let collector = (name, *variadic_convention);
        self.check_owned_collector(collector, &overflow, args)?;
        let open = |id| binds_from_arguments(binders, &explicit, id);
        let (ref_params, ref_return) = closed_call_ref_sigs(
            (ref_params, ref_return.as_ref()),
            &|ty: &Ty| resolve(ty).unwrap_or_else(|_| ty.clone()),
            &|index| super::origins::declared_projection_operand(binders, &declared, index),
        );
        let (effective_conventions, return_ref, bool_bindings) = self
            .solve_call_origins_with_bool_bindings(
                &slots,
                conventions,
                (
                    &ref_params,
                    self.bind_ref_sig_pack_origin(ref_return.as_ref(), &overflow, args)?
                        .as_ref(),
                    &open,
                ),
                args,
                kwargs,
                super::origins::CalleeArguments {
                    names,
                    receiver: super::origins::CalleeReceiver::Absent,
                },
            )
            .map_err(|error| name_ref_origin_mismatch(error, name, names))?;
        let declared_types = self.type_handles(&params)?;
        let bound = self.bound_parameter_types(&params, resolve)?;
        let elements = variadic.as_ref();
        let collected =
            self.generic_collected_arguments(collector, elements, &overflow, args, resolve)?;
        let accesses = signature.map_or_else(Default::default, |signature| {
            signature.bound_accesses(&bracket, origins.as_ref())
        });
        let (slot_types, gathers) = ((&declared_types[..], &bound[..]), Some(&collected));
        let site = (span, name);
        let aliasing =
            ExclusivityCallee::of_function(site, names, slot_types, &ref_params, accesses, gathers);
        self.check_free_call_aliasing(&aliasing, &effective_conventions, &slots, args, kwargs)?;
        let facts = self.declared_slots(conventions, &declared_types, &bound);
        let gathered = Gathered::of_convention(*variadic_convention, &overflow);
        self.record_call_conventions(span, &slots, &effective_conventions, &facts, gathered);
        self.record_argument_borrows(&slots, &effective_conventions, gathered, args, kwargs, None);
        let view_return = signature.map_or(&[][..], |signature| &signature.view_return);
        let ret = self.bind_member_result_origins(&ret, view_return, &slots, args, kwargs);
        let referent = resolve(&ret)?;
        let error = error.as_ref().map(resolve).transpose()?;
        self.stash_direct_call(
            (span, name),
            (
                &slots,
                &declared_types,
                &bound,
                conventions,
                &effective_conventions,
            ),
            (
                gathered_at_elements(&self.seam, elements, &overflow, (decls, &tyargs), resolve)?,
                *variadic_convention,
            ),
            (binders, &declared),
            (&referent, return_ref.as_ref(), error.as_ref()),
        )?;
        let result = self.free_call_result(span, return_ref, referent)?;
        self.call_bindings.borrow_mut().insert(span.clone(), subst);
        attributes.merge(folded_parameter_attributes(
            &self.seam, binders, param_args, &tyargs,
        )?);
        // An overload candidate's write here is undone with its probe; the
        // selected candidate's re-run is the only one kept.
        let solved = (binders, declared);
        self.record_generic_application(span, name, &callee, (param_args, decls), &tyargs, solved)?;
        Ok((
            self.type_handle(&result)?,
            overload_rank(
                conversions,
                variadic.is_some() || kw_variadic.is_some(),
                decls.len(),
                true,
            ) + self
                .argument_binding(
                    variadic.as_ref().map(|_| overflow.len()),
                    &slots,
                    conventions,
                    &declared_types,
                    args,
                    kwargs,
                )
                .rank(),
            self.optional_handle(error.as_ref())?,
            bool_bindings,
            simd_erasures,
            attributes,
            generic,
        ))
    }

    /// Check that each argument an owning parameter takes is consumed there,
    /// at the type `expected` gives its slot.
    fn check_consumed_slots(
        &self,
        (name, names): (&str, &[String]),
        slots: &[ArgSlot],
        conventions: &[Option<ArgConvention>],
        expected: impl Fn(usize) -> Result<AstType, TypeError>,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<(), TypeError> {
        for (i, slot) in slots.iter().enumerate() {
            if let Some(Some(ArgConvention::Var | ArgConvention::Deinit)) = conventions.get(i) {
                let arg = match slot {
                    ArgSlot::Positional(p) => &args[*p],
                    ArgSlot::Keyword(k) => &kwargs[*k].value,
                    ArgSlot::Default => continue,
                };
                let ty = self.infer_with_expected(arg, expected(i)?, true)?;
                self.check_consuming_as(
                    arg,
                    ty,
                    &format!("argument '{}' to '{}'", names[i], name),
                    super::traits::ConsumeKind::Forward,
                )?;
            }
        }
        Ok(())
    }

    /// `ret` with each associated-application origin argument its callee's
    /// view-return contract names (`-> C.IteratorType[origin_of(items)]`,
    /// [`super::ViewReturnSlot::Member`]) bound to the call's actual place,
    /// before the member resolves, and the member's own `mut=` argument
    /// beside it settled from the bound origin
    /// ([`Self::settle_member_mutabilities`]), as upstream's call
    /// substitutes the callee's implicit origin binder into the member's
    /// whole list. A slot the callee holds immutably binds as an
    /// `Origin[mut=False]` value. A contract position counts the explicit
    /// parameters the signature spells.
    fn bind_member_result_origins(
        &self,
        ret: &Ty,
        contract: &[super::ViewReturnOrigin],
        slots: &[ArgSlot],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Ty {
        use mojito_types::origin::{Origin, SigMutability};
        let ctx = self.ctx;
        let Ok(handle) = self.seam.handle(ret) else {
            return ret.clone();
        };
        let held = handle.dyn_cast::<ParamType>(ctx);
        let Some(ParamType(ParamTypeBody::Assoc {
            base,
            name,
            args: members,
        })) = held.as_deref()
        else {
            return ret.clone();
        };
        let mut positions = contract
            .iter()
            .filter_map(|origin| match &origin.slot {
                super::ViewReturnSlot::Member(position) => Some((*position, &origin.sig)),
                super::ViewReturnSlot::Struct(_) => None,
            })
            .peekable();
        if positions.peek().is_none() {
            return ret.clone();
        }
        // A contract position counts the explicit parameters a signature
        // spells; the application carries the whole list.
        let explicit: Vec<usize> = self
            .parameterized_assoc_params(AstType(*base), name)
            .filter(|params| params.len() == members.len())
            .map_or_else(
                || (0..members.len()).collect(),
                |params| {
                    params
                        .iter()
                        .enumerate()
                        .filter(|(_, param)| !param.infer_only)
                        .map(|(index, _)| index)
                        .collect()
                },
            );
        let actual = self.call_slot_origins(slots, args, kwargs);
        let mut members = members.clone();
        for (position, sig) in positions {
            let Some(PayloadTyArg::Origin { origin: slot, .. }) = explicit
                .get(position)
                .and_then(|index| members.get_mut(*index))
                .filter(|member| {
                    matches!(member, PayloadTyArg::Origin { origin, .. }
                        if *origin.get(ctx) == OriginPayload::Unbound)
                })
            else {
                continue;
            };
            let origin = super::origins::substitute_sig_origin(&sig.origin, &actual);
            if matches!(&origin, Origin::Union(members) if members.is_empty())
                || super::origins::mentions_origin_param(&origin)
            {
                continue;
            }
            let origin = if sig.mutability == SigMutability::Immutable {
                Origin::immutable(origin)
            } else {
                origin
            };
            if let Ok(origin) = self.seam.origin_key(&origin) {
                *slot = origin;
            }
        }
        let bound = ParamTypeBody::Assoc {
            base: *base,
            name: name.clone(),
            args: members,
        };
        let bound = AstType(ParamType::get(ctx, bound).into());
        self.held_type(self.settle_member_mutabilities(bound))
            .unwrap_or_else(|_| ret.clone())
    }

    /// A free call's result: `referent`, read through the reference it
    /// `returned` by its `ref` result convention, which the call records.
    /// A result left at a parametric interior tag is rejected
    /// ([`reject_parametric_interior`]).
    fn free_call_result(
        &self,
        span: &SourceSpan,
        returned: Option<mojito_types::origin::RefTy>,
        referent: Ty,
    ) -> Result<Ty, TypeError> {
        reject_parametric_interior(returned.as_ref(), &referent)?;
        Ok(match returned {
            Some(reference) => self.record_reference_result(
                span,
                mojito_types::origin::RefTy {
                    referent,
                    ..reference
                },
            ),
            None => referent,
        })
    }

    /// The `where` clauses of `binders`' origin `mut=` binders, the last
    /// binders of their generator, at a call whose solved arguments over
    /// the whole declared list are `declared`
    /// ([`Self::declared_call_arguments`]), as upstream evaluates a
    /// generator's clause with every parameter bound. The argument view's
    /// own clauses were checked as the call solved it.
    fn validate_mutability_clauses(
        &self,
        name: &str,
        binders: &[ParamDecl],
        declared: &[TyArg],
    ) -> Result<(), TypeError> {
        if declared.len() != binders.len()
            || ParamDecl::mutability_binders(binders).all(|binder| binder.constraints().is_empty())
        {
            return Ok(());
        }
        let environment = ConstraintEnvironment::declared(binders, declared);
        ParamDecl::mutability_binders(binders)
            .flat_map(ParamDecl::constraints)
            .try_for_each(|constraint| {
                self.validate_constraint_in_environment(name, constraint, &environment)
            })
    }

    /// Record the call at `span` of `generic`, named `name`, with bracket
    /// `param_args` and solved arguments `tyargs` over its argument view
    /// `decls`, once its `mut=` binders' clauses hold over its arguments
    /// over the whole declared list `binders`
    /// ([`Self::validate_mutability_clauses`]): the already-minted clone a
    /// closed inferred application retargets to by exact name instead of
    /// requesting a discovery round of its own (an earlier round minted it
    /// for another occurrence), or the application, with those arguments,
    /// `declared`, its solved arguments over the whole list
    /// ([`Self::declared_call_arguments`]).
    fn record_generic_application(
        &self,
        span: &SourceSpan,
        name: &str,
        generic: &Ty,
        (param_args, decls): (&[mojito_ast::ast::ParamArg], &[ParamDecl]),
        tyargs: &[TyArg],
        (binders, declared): (&[ParamDecl], Vec<TyArg>),
    ) -> Result<(), TypeError> {
        if generic.as_generic_func().is_none() {
            return Ok(());
        }
        self.validate_mutability_clauses(name, binders, &declared)?;
        if param_args.is_empty()
            && let Some(clone) = self.existing_def_clone(name, decls, tyargs)
        {
            self.clear_fact(span, |facts| facts.generic_instantiation.take());
            self.record_at(span.clone()).overload_target = Some(clone);
        } else {
            self.record_at(span.clone()).generic_instantiation =
                Some(mojito_checked::checked::GenericInstantiation {
                    callee: name.to_string(),
                    arguments: self.argument_handles(&declared)?,
                });
        }
        Ok(())
    }

    /// The already-minted clone of bound-generic `name` for a closed inferred
    /// application, when the program declares it: the specializer names a
    /// clone `mangle(name, values)` over the declaration-order type and value
    /// arguments (`def_request_values`), so an occurrence whose clone exists
    /// needs no discovery round. Anything that does not resolve to a declared
    /// concrete function keeps the request path.
    pub(super) fn existing_def_clone(
        &self,
        name: &str,
        decls: &[ParamDecl],
        arguments: &[TyArg],
    ) -> Option<String> {
        if decls.is_empty() || decls.len() != arguments.len() {
            return None;
        }
        let mut values = Vec::new();
        for (decl, argument) in ParamDecl::aligned_pairs(decls, arguments) {
            match (decl, argument) {
                (ParamDecl::Type { variadic: true, .. }, _) => return None,
                // A deferred callable-value slot or an unsolved `mut=` is
                // not part of the key; a residual value names no clone at
                // all (`mangle` refuses it).
                (_, argument) if argument.leaves_open(decl) || argument.is_unsolved() => continue,
                (ParamDecl::Type { .. }, TyArg::Ty(ty)) => {
                    values.push(CtValue::Type(ty.clone()));
                }
                (ParamDecl::Value { .. }, TyArg::Val(_)) => {
                    let value = argument.as_value()?;
                    values.push(value.clone());
                }
                _ => return None,
            }
        }
        if values.is_empty() {
            return None;
        }
        let clone = mojito_symbol::symbol::mangle(name, &values).ok()?;
        self.lookup(&clone)
            .is_some_and(|ty| ty.isa::<FuncType>(self.ctx))
            .then_some(clone)
    }

    /// The keyword dictionary holding `element`s, as a diagnostic spells it.
    pub(super) fn string_dict_of(&self, element: AstType) -> String {
        format!(
            "{}[{}]",
            LangItem::StringDict.name(),
            element.display(self.printer())
        )
    }

    pub(super) fn forwarded_kwargs_element(
        &self,
        callee: &str,
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<Option<AstType>, TypeError> {
        let mut forwarded = kwargs.iter().filter(|argument| argument.is_forwarded());
        let Some(argument) = forwarded.next() else {
            return Ok(None);
        };
        if forwarded.next().is_some() {
            return Err(TypeError::BadCall {
                func: callee.to_string(),
                reason: "only one keyword dictionary can be forwarded".to_string(),
            });
        }
        if !matches!(&argument.value.kind, ExprKind::Transfer(_)) {
            return Err(TypeError::BadCall {
                func: callee.to_string(),
                reason: "keyword forwarding requires ownership transfer (`**kwargs^`)".to_string(),
            });
        }
        let found = self.infer(&argument.value)?;
        let Some(dictionary) = found
            .non_pointer_struct(self.ctx)
            .filter(|applied| applied.symbol.as_str() == LangItem::StringDict.linked())
        else {
            return Err(TypeError::TypeMismatch {
                expected: format!("{}[T]", LangItem::StringDict.name()),
                found: found.display(self.printer()).to_string(),
                context: format!("forwarded keyword arguments to '{callee}'"),
            });
        };
        match dictionary.args.as_slice() {
            [PayloadTyArg::Ty(element)] => Ok(Some(AstType(*element))),
            _ => Err(TypeError::InvariantViolation(format!(
                "{} must carry one value type",
                LangItem::StringDict.name()
            ))),
        }
    }

    /// How a candidate binds the call's arguments to its regular parameters,
    /// for the terms `ArgumentBinding` owns. `collector` is how many
    /// arguments the candidate's `*args` collector takes, or `None` when it
    /// has none: a candidate without a collector pays only the copies, so its
    /// parameter types are never asked whether they are trivially
    /// register-passable.
    pub(in crate::checker) fn argument_binding(
        &self,
        collector: Option<usize>,
        slots: &[ArgSlot],
        conventions: &[Option<ArgConvention>],
        params: &[AstType],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> ArgumentBinding {
        let mut binding = ArgumentBinding::new(collector);
        for (index, slot) in slots.iter().enumerate() {
            let argument = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            binding.bind(
                conventions.get(index).copied().flatten(),
                collector.is_some()
                    && params
                        .get(index)
                        .is_some_and(|param| self.is_trivial_register_passable(*param)),
                argument,
            );
        }
        binding
    }

    /// [`Self::resolve_use_params`] for a call of `name`, over `decls`, its
    /// callee's whole declared list, as upstream's one solve binds it: the
    /// origin binders the bracket leaves open bind from the places the
    /// arguments lend the parameters naming them (`patterns`, named
    /// `names`, against `actuals`), and its type and value binders solve
    /// from the arguments' types with those origins bound. A `_` the
    /// bracket spells for an origin binder takes the origin it bound as its
    /// attribute. An argument the element bound of the callee's pack
    /// collector refuses is reported as such
    /// ([`Self::collector_element_failure`]).
    pub(super) fn resolve_call_params(
        &self,
        name: &str,
        decls: &[ParamDecl],
        bracket: (&[mojito_ast::ast::ParamArg], &ExplicitTypes),
        (names, patterns): (&[String], &[AstType]),
        (actuals, arguments): (&[AstType], &[Option<&Expr>]),
    ) -> Result<SolvedCall, TypeError> {
        let open: Vec<_> = super::origins::declared_origin_binders(decls)
            .filter(|id| !bracket.1.origins().iter().any(|bound| bound.id == *id))
            .collect();
        // A compile-time argument lends the origin binders its parameter's
        // type names, after the run-time arguments.
        let compile_time = if open.is_empty() {
            Vec::new()
        } else {
            self.bracket_origin_places(name, decls, bracket.0)
        };
        let solved = self.solve_call_lending(
            name,
            decls,
            bracket,
            (names, patterns),
            actuals,
            (&open, &compile_time),
        )?;
        // An argument whose view conversion the solve's type binders
        // decide (`List[Int]` at `elems: Span[T, _]`), and a compile-time
        // one its check converts (a list display at `Span[Scalar[dtype],
        // _]`), lend the origin of the value the conversion builds, as
        // upstream unifies the parameter's type with the converted value's:
        // the solve runs again over that type.
        let run_time = self.converted_run_time_actuals(
            decls,
            (patterns, actuals, arguments),
            (&open, &solved),
        );
        let converted =
            converted_compile_time_places(&self.seam, decls, &compile_time, &solved.bound);
        let solved = if run_time.is_none() && converted.is_none() {
            solved
        } else {
            self.solve_call_lending(
                name,
                decls,
                bracket,
                (names, patterns),
                run_time.as_deref().unwrap_or(actuals),
                (&open, converted.as_deref().unwrap_or(&compile_time)),
            )?
        };
        reject_unresolved_conversions(
            &self.seam,
            (name, decls),
            (names, patterns),
            actuals,
            &open,
            &solved,
        )?;
        Ok(solved)
    }

    /// `actuals` with each argument (`arguments`, aligned with `patterns`)
    /// whose parameter names an origin binder of `open` the first solve
    /// (`solved`) left unbound converted through its view conversion at
    /// the parameter the solve's type binders substitute
    /// ([`Self::view_conversion_actual`]), or `None` when none converts.
    fn converted_run_time_actuals(
        &self,
        decls: &[ParamDecl],
        (patterns, actuals, arguments): (&[AstType], &[AstType], &[Option<&Expr>]),
        (open, solved): (&[mojito_types::origin::OriginParamId], &SolvedCall),
    ) -> Option<Vec<AstType>> {
        let unsolved = |id| {
            open.contains(&id)
                && solved
                    .origins
                    .as_ref()
                    .is_none_or(|origins| !origins.bound.origins.contains_key(&id))
        };
        let mut converted = false;
        let actuals = actuals
            .iter()
            .enumerate()
            .map(|(index, actual)| {
                let conversion = patterns
                    .get(index)
                    .copied()
                    .zip(arguments.get(index).copied().flatten())
                    .filter(|(pattern, _)| {
                        super::origins::names_origin_binder_in(self.ctx, *pattern, &unsolved)
                    })
                    .and_then(|(pattern, argument)| {
                        let pattern = solved.bound.subst.rebound_type(self.ctx, pattern);
                        self.view_conversion_actual((pattern, *actual), argument, decls)
                    });
                converted |= conversion.is_some();
                conversion.unwrap_or(*actual)
            })
            .collect();
        converted.then_some(actuals)
    }

    /// [`Self::resolve_call_params`] with `compile_time`, each compile-time
    /// parameter whose type names an origin binder, that type, and its
    /// argument's, lending the origin binders `open` after the run-time
    /// arguments.
    fn solve_call_lending(
        &self,
        name: &str,
        decls: &[ParamDecl],
        bracket: (&[mojito_ast::ast::ParamArg], &ExplicitTypes),
        (names, patterns): (&[String], &[AstType]),
        actuals: &[AstType],
        (open, compile_time): (&[mojito_types::origin::OriginParamId], &[CompileTimePlace]),
    ) -> Result<SolvedCall, TypeError> {
        let lent_names: Vec<String> = names
            .iter()
            .cloned()
            .chain(compile_time.iter().map(|(name, _, _)| name.clone()))
            .collect();
        let lent: Vec<AstType> = patterns
            .iter()
            .copied()
            .chain(compile_time.iter().map(|(_, declared, _)| *declared))
            .collect();
        // The solve of the origins reads a `Ty`.
        let lent_tys = self.held_types(lent.clone())?;
        let patterns = &lent_tys[..patterns.len()];
        let lent_places: Vec<(usize, Ty)> = lent
            .iter()
            .zip(
                actuals
                    .iter()
                    .chain(compile_time.iter().map(|(_, _, actual)| actual)),
            )
            .enumerate()
            .filter(|(_, (pattern, _))| super::origins::names_origin_binder(self.ctx, **pattern))
            .map(|(index, (_, actual))| Ok((index, self.held_type(*actual)?)))
            .collect::<Result<_, TypeError>>()?;
        let places: Vec<(usize, &Ty)> = lent_places
            .iter()
            .map(|(index, actual)| (*index, actual))
            .collect();
        let origins = if open.is_empty() || places.is_empty() {
            None
        } else {
            Some(self.bind_callee_origins(
                name,
                &lent_names,
                &lent_tys,
                &places,
                super::origins::CalleeBinders::Declared(open.to_vec()),
            )?)
            .filter(|origins| !origins.is_empty())
            .map(|mut origins| {
                origins.bound.govern(decls);
                origins.fix_declared_mutabilities(decls);
                origins
            })
        };
        if let Some(origins) = &origins {
            self.check_bracket_fixed_mutability(
                name,
                decls,
                bracket.1,
                (&lent_names, &lent_tys),
                (&places, origins),
            )?;
        }
        // An origin binder no parameter names fails to infer, as upstream
        // reports it ahead of any other parameter. One a parameter names is
        // its argument's to bind, through the argument's conversion when
        // its place does not (a `List` passed as `Span[Int, o]`).
        let named = |id: mojito_types::origin::OriginParamId| {
            lent.iter().any(|pattern| {
                super::origins::names_origin_binder_in(self.ctx, *pattern, &|named| named == id)
            })
        };
        reject_uninferred_origins(name, decls, bracket.1, origins.as_ref(), &named)?;
        let substituted = origins.as_ref().map_or_else(
            || lent[..patterns.len()].to_vec(),
            |origins| {
                origins.substitute_result_all(&self.seam, &lent[..patterns.len()], &|_, origin| {
                    self.bound_origin_mutability(origin)
                })
            },
        );
        // A compile-time argument is checked against its parameter's type
        // with the origins the call bound, as a run-time one is, and one
        // still open is the conversion's to bind, as the run-time view
        // conversion's target leaves it ([`Self::view_target`]).
        let typed: Option<Vec<ParamDecl>> = (!compile_time.is_empty()).then(|| {
            let unsolved = |id| {
                open.contains(&id)
                    && origins
                        .as_ref()
                        .is_none_or(|origins| !origins.bound.origins.contains_key(&id))
            };
            decls
                .iter()
                .map(|decl| match decl {
                    ParamDecl::Value { ty, .. }
                        if super::origins::names_origin_binder(self.ctx, self.asked(ty)) =>
                    {
                        // The `mut=` binder its type reads binds with the
                        // origin, as a result's does.
                        decl.with_value_type(rewritten(&self.seam, ty, |ty| {
                            let ty = self.view_target(ty, &unsolved).unwrap_or(ty);
                            Ok(origins.as_ref().map_or(ty, |origins| {
                                origins.substitute_result(&self.seam, ty, &|_, origin| {
                                    self.bound_origin_mutability(origin)
                                })
                            }))
                        }))
                    }
                    _ => decl.clone(),
                })
                .collect()
        });
        let mut bound = self
            .resolve_explicit_use_params(
                name,
                typed.as_deref().unwrap_or(decls),
                bracket,
                &substituted,
                actuals,
            )
            .map_err(|failure| self.collector_element_failure(name, decls, failure))?;
        bind_unbound_origin_attributes(
            &self.seam,
            &mut bound.attributes,
            (decls, bracket.0),
            origins.as_ref(),
        )?;
        Ok(SolvedCall { bound, origins })
    }

    /// The type the default `default` of the parameter `name`, of type
    /// `expected`, solves the binders of `decls` that type names to, as a
    /// signature reads it before its declaration's check, which records
    /// the default's facts ([`Self::solved_default_parameter`]); `None`
    /// when the type names none, the default fits it as it is, or it does
    /// not type yet. The check reports a default that fits neither way.
    pub(super) fn signature_default_solve(
        &self,
        (name, default): (&str, &Expr),
        expected: &Ty,
        decls: &[ParamDecl],
    ) -> Option<Ty> {
        if !decls
            .iter()
            .any(|decl| names_declared_binder(&self.seam, expected, decl))
        {
            return None;
        }
        let parameter = self.type_handle(expected).ok()?;
        self.probe(|| {
            let found = self.infer_in_context(default, parameter, true).ok()?;
            if self.converts_by_origins(found, parameter)
                || self
                    .implicit_conversion_constructor(found, parameter)
                    .ok()?
                    .is_some()
            {
                return None;
            }
            self.solved_default_parameter((name, default), decls, expected, found)
        })
    }

    /// The parameter type `pattern`, of the parameter `name`, with the
    /// binders of `decls` it names solved from its default's type `found`
    /// in the one solve a call passing the default binds them in, as
    /// upstream's call leaving the argument out binds them from its typed
    /// default attribute; `None` when that solve fails or leaves one of
    /// them open. A binder the type does not name is another argument's.
    pub(super) fn solved_default_parameter(
        &self,
        (name, default): (&str, &Expr),
        decls: &[ParamDecl],
        pattern: &Ty,
        found: AstType,
    ) -> Option<Ty> {
        let binders: Vec<ParamDecl> = decls
            .iter()
            .filter(|decl| names_declared_binder(&self.seam, pattern, decl))
            .cloned()
            .collect();
        if binders.is_empty() {
            return None;
        }
        let pattern = self.seam.handle(pattern).ok()?;
        let pair = (pattern, found);
        let (solve_pattern, actual) =
            (self.reference_solve_pair(None, pair, default, &binders)).ok()?;
        let SolvedCall {
            bound: BoundParameters {
                subst, arguments, ..
            },
            origins,
        } = self
            .resolve_call_params(
                name,
                &binders,
                (&[], &ExplicitTypes::default()),
                (&[name.to_string()], &[solve_pattern]),
                (&[actual], &[Some(default)]),
            )
            .ok()?;
        let pattern =
            (origins.as_ref()).map_or(pattern, |origins| origins.bind(&self.seam, pattern));
        let declared =
            self.declared_call_arguments(&binders, &arguments, &HashMap::new(), origins.as_ref());
        let view = ParamDecl::argument_view(&binders);
        let CallValues { values, .. } = Self::call_values((&binders, &declared), &view, &arguments);
        let expanded = super::generics::expand_solved_packs(&self.seam, pattern, &view, &arguments);
        let substituted = self.resolve_assoc_ty(subst.rebound_type(self.ctx, expanded));
        let solved = self.resolve_dependent_ty(substituted, &values).ok()?;
        let solved = self.held_type(solved).ok()?;
        (!binders
            .iter()
            .any(|decl| names_declared_binder(&self.seam, &solved, decl)))
        .then_some(solved)
    }

    /// [`Self::resolve_call_params`] for a generic call of `name` over its
    /// declared list `decls`: the supplied arguments' names `use_names`,
    /// with the solve pairs `solve_params` and `solve_actuals` leading the
    /// parameters `use_params` and argument types `arg_tys`, then, for each
    /// parameter whose slot the call leaves out (`ArgSlot::Default`) and
    /// whose default solves the binders its type names (`default_solves`),
    /// its name, its declared type, and that solved type.
    fn resolve_generic_call_params(
        &self,
        (name, decls): (&str, &[ParamDecl]),
        bracket: (&[mojito_ast::ast::ParamArg], &ExplicitTypes),
        supplied: SuppliedSolve<'_>,
        (slots, names, params, default_solves): OmittedSolve<'_>,
    ) -> Result<SolvedCall, TypeError> {
        let (use_names, (solve_params, use_params), (solve_actuals, arg_tys, arguments)) = supplied;
        let mut solve_names = use_names.to_vec();
        let mut patterns = solve_params.to_vec();
        patterns.extend(self.type_handles(&use_params[solve_params.len()..])?);
        let mut actuals = solve_actuals.to_vec();
        actuals.extend_from_slice(&arg_tys[solve_actuals.len()..]);
        for (index, slot) in slots.iter().enumerate() {
            if let (ArgSlot::Default, Some(Some(solved))) = (slot, default_solves.get(index)) {
                solve_names.push(names[index].clone());
                patterns.push(self.type_handle(&params[index])?);
                actuals.push(solved.handle());
            }
        }
        self.resolve_call_params(
            name,
            decls,
            bracket,
            (&solve_names, &patterns),
            (
                &actuals,
                &arguments.iter().copied().map(Some).collect::<Vec<_>>(),
            ),
        )
    }

    /// Reject an argument binding an origin binder to an immutable origin
    /// where the call's bracket fixed that binder's `mut=` binder to
    /// `True`, as upstream binds the explicit parameters before the
    /// arguments: `f[t=MutUntrackedOrigin](q)` over `[m: Bool, //, o:
    /// Origin[mut=m], t: Origin[mut=m]](p: Pointer[Int, o])` (or
    /// `f[m=True](q)`) binds `m = True`, so an immutable `q` no longer
    /// converts to `Pointer[Int, o]`. `places` pairs each parameter index
    /// naming a binder with its actual, and `bindings` the binders they
    /// bound ([`super::origins::bracket_mutable_binders`]).
    fn check_bracket_fixed_mutability(
        &self,
        name: &str,
        decls: &[ParamDecl],
        explicit: &ExplicitTypes,
        (names, patterns): (&[String], &[Ty]),
        (places, bindings): (&[(usize, &Ty)], &super::origins::ConstructorOriginBindings),
    ) -> Result<(), TypeError> {
        use mojito_types::origin::Mutability;
        let fixed = super::origins::bracket_mutable_binders(
            decls,
            explicit
                .mutabilities()
                .iter()
                .filter_map(|bound| Some((&bound.id, bound.value.as_expr()?))),
            explicit.origins(),
        );
        let immutable: Vec<_> = fixed
            .into_iter()
            .filter(|id| {
                bindings.bound_mutability(*id, &|owner| self.owner_reference_mutability(owner))
                    == Some(Mutability::Immutable)
            })
            .collect();
        if immutable.is_empty() {
            return Ok(());
        }
        for &(index, actual) in places {
            let Some(pattern) = patterns.get(index) else {
                continue;
            };
            if super::origins::names_origin_binder_in(self.ctx, self.asked(pattern), &|id| {
                immutable.contains(&id)
            }) {
                let parameter = names.get(index).map_or("?", String::as_str);
                let expected = spelled_with_binders(decls, pattern);
                return Err(TypeError::BadCall {
                    func: name.to_string(),
                    reason: format!(
                        "value passed to '{parameter}' cannot be converted from '{actual}' to \
                         '{expected}'"
                    ),
                });
            }
        }
        Ok(())
    }

    /// Record each pack element's conversion to the element the call
    /// solved, when it solved the pack. Each element was checked against the
    /// pack's bounds during inference, and there is no single substituted
    /// element type to coerce every argument into; a literal element
    /// converts to its solved element, which the template's instance takes
    /// it as.
    fn record_pack_element_conversions(
        &self,
        decls: &[ParamDecl],
        tyargs: &[TyArg],
        use_params: &[Ty],
        arg_tys: &[AstType],
        arg_exprs: &[&Expr],
    ) -> Result<(), TypeError> {
        let mut solved = None;
        let mut concatenated = false;
        for (decl, argument) in ParamDecl::aligned_pairs(decls, tyargs) {
            if let ParamDecl::Type { variadic: true, .. } = decl {
                solved = solved.or_else(|| argument.type_list_elements());
                concatenated |= matches!(argument,
                    TyArg::Ty(ty) if mojito_types::types::list_spread(ty).is_some());
            }
        }
        let pack_arguments = use_params
            .iter()
            .zip(arg_tys)
            .zip(arg_exprs)
            .filter(|((pty, _), _)| self.asked(pty).is_pack_spread(self.ctx));
        // A plain operand concatenated with unpacked packs binds its
        // materialized type, its segment's element.
        if concatenated {
            for ((_, &found), expression) in pack_arguments {
                if !found.is_pack_spread(self.ctx) {
                    let element = self.materialize_pack_element(found)?;
                    self.record_implicit_conversion(
                        expression,
                        found,
                        self.type_handle(&element)?,
                    )?;
                }
            }
            return Ok(());
        }
        let Some(elements) = solved else {
            return Ok(());
        };
        for (((_, &found), expression), element) in pack_arguments.zip(&elements) {
            self.record_implicit_conversion(expression, found, self.type_handle(element)?)?;
        }
        Ok(())
    }

    /// The type a call binds each of a generic callee's `params` at: as
    /// `resolve` closes it, or as declared where it refuses to.
    fn bound_parameter_types(
        &self,
        params: &[Ty],
        resolve: impl Fn(&Ty) -> Result<Ty, TypeError>,
    ) -> Result<Vec<AstType>, TypeError> {
        params
            .iter()
            .map(|ty| self.type_handle(&resolve(ty).unwrap_or_else(|_| ty.clone())))
            .collect()
    }

    /// Check each argument a `*args` collector gathers at `overflow` against
    /// its element type, returning the
    /// conversion score and each element's declared and found types for the
    /// exclusivity rule.
    fn check_collected_arguments<'a>(
        &self,
        name: &str,
        element: &Ty,
        overflow: &[usize],
        args: &'a [Expr],
    ) -> Result<(usize, CollectedElements<'a>), TypeError> {
        let arity_mismatch = |expected: usize| TypeError::ArityMismatch {
            name: name.to_string(),
            expected,
            got: overflow.len(),
        };
        let element = self.type_handle(element)?;
        let pack = element.runtime_pack_elements(self.ctx);
        let mut score = 0;
        let mut collected = Vec::new();
        for (pack_index, &position) in overflow.iter().enumerate() {
            let bound = self
                .collected_type(element, pack_index)
                .ok_or_else(|| arity_mismatch(pack.as_ref().map_or(0, Vec::len)))?;
            let expected = &self.held_type(bound)?;
            let argument = &args[position];
            let found = self.infer_with_expected(argument, self.type_handle(expected)?, true)?;
            // A checker-minted pack clone materializes a literal element
            // as its nominal type (`"lit"` → `String`): the element
            // converts exactly as a regular argument does.
            if !self.record_implicit_conversion(argument, found, self.type_handle(expected)?)? {
                return Err(TypeError::TypeMismatch {
                    expected: expected.to_string(),
                    found: found.display(self.printer()).to_string(),
                    context: format!("variadic argument to '{name}'"),
                });
            }
            score += self.conversions(found, self.type_handle(expected)?);
            collected.push((argument, vec![bound, found]));
        }
        match pack {
            Some(elements) if elements.len() != overflow.len() => {
                Err(arity_mismatch(elements.len()))
            }
            _ => Ok((score, collected)),
        }
    }

    /// [`Self::check_consuming_collected`] for the free callee `name`, whose
    /// collector takes its arguments under `convention`.
    fn check_owned_collector(
        &self,
        (name, convention): (&str, Option<ArgConvention>),
        overflow: &[usize],
        args: &[Expr],
    ) -> Result<(), TypeError> {
        self.check_consuming_collected(
            convention == Some(ArgConvention::Var),
            overflow,
            args,
            &format!("'{name}'"),
        )
    }

    /// Upstream's rejection of an argument the element bound of `name`'s
    /// pack collector refuses (`*values: *Ts` over `*Ts: Writable`): the
    /// call names the collector and the element's type, where any other
    /// `failure` stands.
    fn collector_element_failure(
        &self,
        name: &str,
        decls: &[ParamDecl],
        failure: TypeError,
    ) -> TypeError {
        let TypeError::TraitNotSatisfied {
            param,
            ty,
            trait_name,
            ..
        } = &failure
        else {
            return failure;
        };
        let Some(collector) = self.collector_names.get(name) else {
            return failure;
        };
        if ParamDecl::type_pack_list(decls, param).is_none() {
            return failure;
        }
        TypeError::BadCall {
            func: mojito_common::error::declared_spelling(name).to_string(),
            reason: format!(
                "an element of '{collector}' with type '{ty}' does not conform to trait \
                 '{trait_name}'; either prove the conformance with 'conforms_to', or add \
                 conformance"
            ),
        }
    }

    /// The rejection of a call on a value of struct `struct_name` that
    /// declares no `__call__`. Value brackets over an indexable runtime
    /// value were re-dispatched as an element call before reaching here, so
    /// bracket arguments are type, named, or empty ones: neither a runtime
    /// subscript nor parameter application on a callable.
    fn struct_not_callable(
        &self,
        name: &str,
        struct_name: &str,
        param_args: &[mojito_ast::ast::ParamArg],
    ) -> TypeError {
        if !param_args.is_empty()
            && self
                .structs
                .get(struct_name)
                .is_some_and(|info| info.methods.contains_key("__getitem__"))
        {
            return TypeError::Unsupported(format!(
                "'{name}' is a runtime value of type '{struct_name}': \
                 '{name}[…](…)' dispatches a subscripted element call only \
                 for runtime index arguments, and a value takes no \
                 compile-time parameters"
            ));
        }
        TypeError::NotCallable {
            name: name.to_string(),
            ty: struct_name.to_string(),
        }
    }

    /// Check the keywords a `**kwargs` collector gathers against its
    /// solved element `expected`, and a forwarded collector's element
    /// (`forwarded`); the conversions they take.
    fn check_collected_keywords(
        &self,
        name: &str,
        expected: AstType,
        (keyword_actuals, forwarded): (Vec<(usize, AstType)>, Option<AstType>),
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<usize, TypeError> {
        let mut conversions = 0;
        for (index, actual) in keyword_actuals {
            let expression = &kwargs[index].value;
            if !self.record_implicit_conversion(expression, actual, expected)? {
                return Err(TypeError::TypeMismatch {
                    expected: expected.display(self.printer()).to_string(),
                    found: actual.display(self.printer()).to_string(),
                    context: format!("keyword '{}' collected by '{}'", kwargs[index].name, name),
                });
            }
            self.check_consuming(
                expression,
                actual,
                &format!("keyword '{}' collected by '{name}'", kwargs[index].name),
            )?;
            conversions += self.conversions(actual, expected);
        }
        if let Some(actual) = forwarded
            && !actual.is_equal_canon(self.ctx, expected)
        {
            return Err(TypeError::TypeMismatch {
                expected: self.string_dict_of(expected),
                found: self.string_dict_of(actual),
                context: format!("forwarded keyword arguments to '{name}'"),
            });
        }
        Ok(conversions)
    }

    /// Current Mojo does not infer a generic function's specialization from the
    /// parameter it is passed to, as it does not from a local annotation: only an
    /// explicit specialization (`f[...]`) is a non-generic function value.
    fn reject_generic_function_value(
        &self,
        func: &str,
        parameter: &str,
        argument: &Expr,
        found: AstType,
        expected: AstType,
    ) -> Result<(), TypeError> {
        let ctx = self.ctx;
        if found.generic_func(ctx).is_some()
            && expected.callable(ctx).is_some()
            && expected.generic_func(ctx).is_none()
            && (matches!(argument.kind, ExprKind::Identifier(_))
                || argument.bracket_application().is_some())
        {
            return Err(TypeError::BadCall {
                func: func.to_string(),
                reason: format!(
                    "value passed to '{parameter}' cannot be converted from the generic function \
                     '{}' to '{}'; specialize it explicitly",
                    found.display(self.printer()),
                    expected.display(self.printer())
                ),
            });
        }
        Ok(())
    }

    /// The rejection of an argument of type `found` bound to the parameter
    /// `param` of `callee`, declared `expected`: a type passed as a value is
    /// upstream's metatype conversion failure.
    fn argument_mismatch(
        &self,
        callee: &str,
        param: &str,
        expected: AstType,
        found: AstType,
    ) -> TypeError {
        let callee = mojito_common::error::declared_spelling(callee);
        let (expected, shown) = (
            expected.display(self.printer()).to_string(),
            found.display(self.printer()).to_string(),
        );
        if found.is_metatype(self.ctx) {
            return TypeError::MetatypeArgument {
                callee: callee.to_string(),
                param: param.to_string(),
                found: shown,
                expected,
            };
        }
        TypeError::TypeMismatch {
            expected,
            found: shown,
            context: format!("argument '{param}' to '{callee}'"),
        }
    }

    /// The `(pattern, actual)` the call's one solve reads for `argument`:
    /// a `ref` argument whose clause names an `AddressSpace` binder
    /// (`ref[_, a] x`) or a declared origin binder (`ref[o] x`) solves as
    /// upstream's `!lit.ref<T, o, a>` against the reference it lends,
    /// binding `a` to the space its place lives in, `o` to its origin, and
    /// `o`'s `mut=` binder to the capability it lends; any other as its
    /// parameter type against its own. A temporary argument lends its
    /// materialized slot ([`Self::solving_reference_actual`]). Only a binder
    /// of the callee's own declared list (`decls`) binds so: an enclosing
    /// struct's is its instance's.
    pub(super) fn reference_solve_pair(
        &self,
        signature: Option<&mojito_types::origin::RefSig>,
        (parameter, actual): (AstType, AstType),
        argument: &Expr,
        decls: &[ParamDecl],
    ) -> Result<(AstType, AstType), TypeError> {
        use mojito_types::origin::{Mutability, Origin, SigOrigin};
        let binder = signature.and_then(|signature| match signature.origin {
            SigOrigin::Bound(Origin::Param(id))
                if super::origins::declared_origin_binders(decls).any(|own| own == id) =>
            {
                Some(id)
            }
            _ => None,
        });
        let lent = binder
            .and(signature)
            .and_then(|signature| self.solving_reference_actual(argument, signature));
        let Some(signature) =
            signature.filter(|signature| signature.address_space.is_symbolic() || lent.is_some())
        else {
            let converted = self.view_conversion_actual((parameter, actual), argument, decls);
            return Ok((parameter, converted.unwrap_or(actual)));
        };
        let address_space = self.place_address_space(argument);
        match (binder, lent) {
            (Some(id), Some(lent)) => lent_reference_solve_pair(
                &self.seam,
                (signature, decls),
                id,
                (parameter, actual),
                (&lent.origin, &lent.mutability),
                &address_space,
            ),
            _ => Ok((
                held(self.seam.reference_to(
                    parameter,
                    (&Origin::Static, &Mutability::Immutable),
                    &signature.address_space,
                ))?,
                held(self.seam.reference_to(
                    actual,
                    (&Origin::Static, &Mutability::Immutable),
                    &address_space,
                ))?,
            )),
        }
    }

    /// The type `argument` solves as where it converts implicitly to
    /// `parameter`, a view naming one of the callee's own origin binders
    /// (`decls`): the instance its converting constructor builds, as
    /// upstream unifies the parameter with the converted value's type and
    /// so solves the binder and its `mut=` binder together. A constructor
    /// borrowing the argument by `ref [Self.origin]` builds one whose origin
    /// is the argument's place and whose governing `mut=` binder is the
    /// place's mutability (`hx(bs)` over `hx[m: Bool, //, o:
    /// Origin[mut=m]](s: Span[Byte, o])` binds `o` to `bs` and `m` to its
    /// capability); one refining `out self` builds the instance it names
    /// (`g("xy")` over `g[o: ImmOrigin](s: StringSpan[o])` binds `o` to the
    /// static origin of `out self: StaticString`).
    pub(super) fn view_conversion_actual(
        &self,
        (parameter, actual): (AstType, AstType),
        argument: &Expr,
        decls: &[ParamDecl],
    ) -> Option<AstType> {
        let view = parameter.non_pointer_struct(self.ctx)?;
        if actual
            .non_pointer_struct(self.ctx)
            .is_some_and(|source| source.symbol == view.symbol)
        {
            return None;
        }
        let own = |id| super::origins::declared_origin_binders(decls).any(|own| own == id);
        let target = self.view_target(parameter, &own)?;
        self.converted_instance(target, actual, argument)
    }

    /// The target a conversion to `parameter` builds before the call binds
    /// the callee's origin binders (`own`): each slot over one open, and
    /// the `mut=` slot it governs unsolved, as the solved parameter's are.
    /// `None` for a parameter naming none.
    fn view_target(
        &self,
        parameter: AstType,
        own: &dyn Fn(mojito_types::origin::OriginParamId) -> bool,
    ) -> Option<AstType> {
        use mojito_types::origin::Origin;
        use mojito_types::types::OriginMutability;
        let view = parameter.non_pointer_struct(self.ctx)?;
        if !super::origins::names_origin_binder_in(self.ctx, parameter, own) {
            return None;
        }
        let params = self.structs.get(view.symbol.as_str())?.params.decls();
        let arguments = self.seam.arguments(&view.args).ok()?;
        if params.len() != arguments.len() {
            return None;
        }
        let open: Vec<_> = params
            .iter()
            .zip(&arguments)
            .filter_map(|(decl, argument)| match (decl, argument) {
                (
                    ParamDecl::Origin {
                        mutability: OriginMutability::Binder(binder),
                        ..
                    },
                    TyArg::Origin(Origin::Param(id), ..),
                ) if own(*id) => Some(binder.id.clone()),
                _ => None,
            })
            .collect();
        let target: Vec<TyArg> = params
            .iter()
            .zip(&arguments)
            .map(|(decl, argument)| match argument {
                TyArg::Origin(Origin::Param(id), ..) if own(*id) => {
                    argument.with_origin(Origin::Unbound)
                }
                TyArg::Val(_)
                    if open.contains(decl.id())
                        && !matches!(argument.as_value(), Some(CtValue::Bool(_))) =>
                {
                    TyArg::unsolved(decl)
                }
                argument => argument.clone(),
            })
            .collect();
        self.seam.applied(&view.symbol, &target).ok()
    }

    /// The instance the implicit conversion of `argument`, of type
    /// `actual`, to `target`, a struct type whose origin slots may be open,
    /// builds: the origin its `ref [Self.origin]` initializer borrows from
    /// the argument, or the one a refined `out self` (`out self:
    /// StaticString`) names, as upstream's converted value's type. The
    /// reference the argument lends is read without keeping its facts, so
    /// a candidate a call does not select materializes nothing. `None`
    /// when no conversion applies or it leaves an origin open.
    pub(super) fn converted_instance(
        &self,
        target: AstType,
        actual: AstType,
        argument: &Expr,
    ) -> Option<AstType> {
        let view = target.non_pointer_struct(self.ctx)?;
        let params = self.structs.get(view.symbol.as_str())?.params.decls();
        let selected = self
            .probe(|| self.source_conversion_constructor((actual, Some(argument)), target))
            .ok()??;
        let constructed = selected.constructed;
        let Some(id) = selected.borrowed_origin else {
            return constructed
                .dyn_cast::<StructType>(self.ctx)
                .is_some_and(|applied| {
                    !applied.args.iter().any(|argument| {
                        matches!(argument, PayloadTyArg::Origin { origin, .. }
                            if *origin.get(self.ctx) == OriginPayload::Unbound)
                    })
                })
                .then_some(constructed);
        };
        let (origin, lent) = self.probe(|| self.reference_argument(argument))?;
        // The instance unifies with `target`: one fixing the borrowed
        // origin's `mut=` slot at `True` (`Span[Byte, o]` over `o:
        // MutOrigin`) meets no place lending less than a mutable reference.
        let instance = self.held_type(constructed).ok()?;
        if super::governing_mutability_argument(params, &instance, id)
            .and_then(|slot| slot.as_bool())
            == Some(true)
            && self
                .slot_mutability(&origin, lent.as_ref())
                .is_some_and(|lends| lends.as_bool() != Some(true))
        {
            return None;
        }
        self.instance_with_origin(params, constructed, (id, &origin), |decl| {
            self.origin_mutability_slot(decl, &origin, lent.as_ref())
        })
        .ok()
    }

    /// A generic callee's argument patterns `use_params`, parameters,
    /// `*args` element, result, and `ref` result contract `ref_return`, each
    /// a value's type, with the origin
    /// binders its call's solve bound (`origins`) substituted, its type
    /// parameters still abstract. The result reads each bare-`ref` binder
    /// of `binders`, the callee's declared list, as `origin_of` of what it
    /// binds ([`super::origins::mark_implicit_origin_of`]).
    fn bound_generic_callee(
        &self,
        func: &FuncTy,
        ref_return: Option<mojito_types::origin::RefSig>,
        origins: Option<&super::origins::ConstructorOriginBindings>,
        use_params: &[Ty],
        binders: &[ParamDecl],
    ) -> GenericCalleeOrigins {
        let binder_mutability =
            |_, origin: &mojito_types::origin::Origin| self.bound_origin_mutability(origin);
        let bind = |ty: &Ty| {
            origins.map_or_else(
                || ty.clone(),
                |origins| {
                    rewritten(&self.seam, ty, |ty| {
                        Ok(origins.substitute_result(&self.seam, ty, &binder_mutability))
                    })
                },
            )
        };
        let implicit = super::origins::implicit_ref_origins(binders);
        let ret = rewritten(&self.seam, func.result_ty(), |ret| {
            Ok(super::origins::mark_implicit_origin_of(
                &self.seam, ret, &implicit,
            ))
        });
        let (ret, ref_return) = self.bound_callee_result(origins, &ret, ref_return);
        (
            use_params.iter().map(bind).collect(),
            func.value_types().map(bind).collect(),
            func.variadic.as_ref().map(bind),
            ret,
            ref_return,
        )
    }

    /// A callee's result and `ref` result contract with the origin binders
    /// its call bound substituted
    /// ([`ConstructorOriginBindings::substitute_ref_sig`]).
    fn bound_callee_result(
        &self,
        bindings: Option<&super::origins::ConstructorOriginBindings>,
        ret: &Ty,
        ref_return: Option<mojito_types::origin::RefSig>,
    ) -> (Ty, Option<mojito_types::origin::RefSig>) {
        let Some(bindings) = bindings else {
            return (ret.clone(), ref_return);
        };
        (
            rewritten(&self.seam, ret, |ret| {
                Ok(bindings.substitute_result(&self.seam, ret, &|_, origin| {
                    self.bound_origin_mutability(origin)
                }))
            }),
            ref_return.map(|reference| {
                bindings
                    .substitute_ref_sig(&reference, &|owner| self.owner_reference_mutability(owner))
            }),
        )
    }
}

/// The attributes of the bracket arguments `param_args` supplies to a
/// non-variadic value parameter of `decls` solved to a closed value
/// ([`CtValue::is_parameter_attribute`]), each that value keyed by its
/// declaration. `decls` is the whole declared list and `arguments` the
/// values its argument view's binders solved to. Mojo's call carries such
/// an argument as a parameter attribute alone, so it has no run-time form
/// at the call site.
pub(super) fn folded_parameter_attributes(
    seam: &Seam<'_>,
    decls: &[ParamDecl],
    param_args: &[mojito_ast::ast::ParamArg],
    arguments: &[TyArg],
) -> Result<DeclaredAttributes, TypeError> {
    let mut folded = DeclaredAttributes::new(decls);
    for (position, (argument, index)) in param_args
        .iter()
        .zip(bracket_argument_slots(decls, param_args))
        .enumerate()
    {
        let Some(index) = index else {
            continue;
        };
        let Some(ParamDecl::Value {
            variadic: false, ..
        }) = decls.get(index)
        else {
            continue;
        };
        let Some(value) = ParamDecl::argument_position(decls, index)
            .and_then(|index| arguments.get(index))
            .filter(|value| value.is_value())
        else {
            continue;
        };
        let is_value = match argument {
            mojito_ast::ast::ParamArg::Value(_) => true,
            mojito_ast::ast::ParamArg::Named { value, .. } => {
                matches!(&**value, mojito_ast::ast::ParamArg::Value(_))
            }
        };
        if is_value && value.is_parameter_attribute() {
            folded.bind(index, position, Some(held(seam.argument(value))?));
        }
    }
    Ok(folded)
}

/// What a call's one solve bound: its declared list's type and value
/// binders, and the origin binders its arguments' places bound.
pub(super) struct SolvedCall {
    pub(super) bound: BoundParameters,
    pub(super) origins: Option<super::origins::ConstructorOriginBindings>,
}

/// The `(pattern, actual)` a `ref[o]` parameter (`parameter`, under
/// `signature`) whose clause names the callee's own origin binder `id`
/// solves as against an argument of type `actual` lending `lent` from
/// `address_space`: upstream's `!lit.ref<T, o>` against the reference the
/// argument lends, so the solve binds `o` to the lent origin and `o`'s
/// `mut=` binder to the lent capability.
pub(super) fn lent_reference_solve_pair(
    seam: &Seam<'_>,
    (signature, decls): (&mojito_types::origin::RefSig, &[ParamDecl]),
    id: mojito_types::origin::OriginParamId,
    (parameter, actual): (AstType, AstType),
    lent: (
        &mojito_types::origin::Origin,
        &mojito_types::origin::Mutability,
    ),
    address_space: &mojito_types::types::AddressSpaceSlot,
) -> Result<(AstType, AstType), TypeError> {
    use mojito_types::origin::{Mutability, Origin, SigMutability};
    let declared = match signature.mutability {
        SigMutability::BoolParam(_) => {
            ParamDecl::origin_mutability(decls, id).unwrap_or(Mutability::Immutable)
        }
        _ => Mutability::Immutable,
    };
    Ok((
        held(seam.reference_to(
            parameter,
            (&Origin::Param(id), &declared),
            &signature.address_space,
        ))?,
        held(seam.reference_to(actual, lent, address_space))?,
    ))
}

/// A call's `ref` contracts, its parameters' and its result's, at the
/// solved binders: a clause's `AddressSpace` binder closes to the space the
/// call bound (`close`, [`close_ref_space`]), and an interior tag naming a
/// binder takes the tag the call bound (`tag`,
/// [`bind_ref_sig_operands`](super::origins::bind_ref_sig_operands)).
fn closed_call_ref_sigs(
    (ref_params, ref_return): (
        &[Option<mojito_types::origin::RefSig>],
        Option<&mojito_types::origin::RefSig>,
    ),
    close: &dyn Fn(&Ty) -> Ty,
    tag: &dyn Fn(usize) -> Option<ParamExpr>,
) -> (
    Vec<Option<mojito_types::origin::RefSig>>,
    Option<mojito_types::origin::RefSig>,
) {
    let bind = |signature| super::origins::bind_ref_sig_operands(signature, tag);
    (
        close_ref_sigs(ref_params, close)
            .into_iter()
            .map(|signature| signature.map(bind))
            .collect(),
        ref_return.map(|signature| bind(close_ref_space(signature.clone(), close))),
    )
}

/// Reject a call result, its reference `returned` or its `referent` type,
/// that projects an interior at a tag the call left parametric
/// ([`Origin::has_parametric_interior`]), as upstream rejects the call:
/// the tag must be a string literal where it is used.
///
/// [`Origin::has_parametric_interior`]: mojito_types::origin::Origin::has_parametric_interior
pub(in crate::checker) fn reject_parametric_interior(
    returned: Option<&mojito_types::origin::RefTy>,
    referent: &Ty,
) -> Result<(), TypeError> {
    let parametric = std::cell::Cell::new(
        returned.is_some_and(|reference| reference.origin.has_parametric_interior()),
    );
    mojito_types::types::map_origins(referent, &|origin| {
        if origin.has_parametric_interior() {
            parametric.set(true);
        }
        origin.clone()
    });
    if parametric.get() {
        return Err(TypeError::ParametricInteriorTag);
    }
    Ok(())
}

/// `signatures` with each address space closed by `close`
/// ([`close_ref_space`]).
pub(super) fn close_ref_sigs(
    signatures: &[Option<mojito_types::origin::RefSig>],
    close: &dyn Fn(&Ty) -> Ty,
) -> Vec<Option<mojito_types::origin::RefSig>> {
    signatures
        .iter()
        .map(|signature| {
            signature
                .clone()
                .map(|signature| close_ref_space(signature, close))
        })
        .collect()
}

/// `signature` with a symbolic address space closed as the call closes
/// its result type (`close`): at the call's bound binders, and a method's
/// at its receiver's struct arguments (`ref[Self.o, Self.a]`).
pub(super) fn close_ref_space(
    mut signature: mojito_types::origin::RefSig,
    close: &dyn Fn(&Ty) -> Ty,
) -> mojito_types::origin::RefSig {
    if !signature.address_space.is_symbolic() {
        return signature;
    }
    // A pointer in the space holds it as the argument `close` reads.
    let closed = close(&Ty::pointer_from_lit_ref(&mojito_types::origin::RefTy {
        referent: Ty::none(),
        origin: mojito_types::origin::Origin::Static,
        mutability: mojito_types::origin::Mutability::Immutable,
        address_space: signature.address_space.clone(),
    }));
    if let Some(closed) = closed.pointer_lit_ref() {
        signature.address_space = closed.address_space;
    }
    signature
}

/// Rewrite the solver's slot-indexed `ref` argument mismatch, of an exact
/// origin or of an address space, into upstream's call diagnostic naming
/// the function and the parameter.
pub(super) fn name_ref_origin_mismatch(
    error: TypeError,
    func: &str,
    names: &[String],
) -> TypeError {
    match error {
        TypeError::RefOriginMismatch {
            slot,
            ty,
            expected,
            actual,
        } => TypeError::BadCall {
            func: func.to_string(),
            reason: format!(
                "value passed to '{}' cannot be converted from '{ty}' to ref '{ty}'\nnote: operand origin '{actual}' doesn't match expected origin '{expected}'",
                names.get(slot).map_or("argument", String::as_str)
            ),
        },
        TypeError::RefAddressSpaceMismatch {
            slot,
            ty,
            expected,
            actual,
        } => TypeError::BadCall {
            func: func.to_string(),
            reason: format!(
                "value passed to '{}' cannot be converted from '{ty}' to ref '{ty}'\nnote: operand address space '{actual}' doesn't match expected address space '{expected}'",
                names.get(slot).map_or("argument", String::as_str)
            ),
        },
        TypeError::RefMutabilityMismatch { slot, ty } => TypeError::BadCall {
            func: func.to_string(),
            reason: format!(
                "value passed to '{}' cannot be converted from '{ty}' to ref '{ty}'\nnote: operand mutability 'False' doesn't match expected mutability 'True'",
                names.get(slot).map_or("argument", String::as_str)
            ),
        },
        other => other,
    }
}

/// A generic callee's origin-bound argument patterns, parameters, `*args`
/// element, result, and `ref` result contract.
type GenericCalleeOrigins = (
    Vec<Ty>,
    Vec<Ty>,
    Option<Ty>,
    Ty,
    Option<mojito_types::origin::RefSig>,
);

/// A free call whose callee is an overload set, as each candidate is
/// checked against it.
struct OverloadCall<'a> {
    span: &'a SourceSpan,
    name: &'a str,
    param_args: &'a [mojito_ast::ast::ParamArg],
    args: &'a [Expr],
    kwargs: &'a [mojito_ast::ast::KwArg],
}

/// What probing an overload set's candidates found: the call-compatible
/// ones, the failed availability clauses, the failed trait bounds, and an
/// argument that fails every candidate alike.
struct OverloadProbes {
    matches: Vec<CallableOverloadMatch>,
    availability_failures: Vec<Option<String>>,
    bound_failures: Vec<TypeError>,
    argument_failure: Option<TypeError>,
}

/// What checking one overload candidate contributes to the selection.
enum CandidateOutcome {
    Match(CallableOverloadMatch),
    /// Call-compatible, but an availability clause failed, with the
    /// clause's message when it declared one.
    Unavailable(Option<String>),
    /// Rejected only by a trait bound on a solved type argument.
    Bound(TypeError),
    /// Rejected by an argument itself, whatever the candidate.
    Argument(TypeError),
    Rejected,
}

/// `candidate`, a generic function's type, without its declared list's `where`
/// clauses.
fn without_constraints(ctx: &Context, candidate: AstType) -> AstType {
    let Some(mut generator) = candidate
        .dyn_cast::<GeneratorType>(ctx)
        .map(|generator| generator.clone())
    else {
        return candidate;
    };
    generator.params.body_constraints.clear();
    AstType(declared_type(ctx, generator))
}

/// Whether origin binder `id` of the declared list `binders` is one a call
/// binds from its arguments: one its bracket (`explicit`) left open.
fn binds_from_arguments(
    binders: &[ParamDecl],
    explicit: &ExplicitTypes,
    id: mojito_types::origin::OriginParamId,
) -> bool {
    binders
        .iter()
        .any(|decl| matches!(decl, ParamDecl::Origin { origin, .. } if *origin == id))
        && !explicit.origins().iter().any(|bound| bound.id == id)
}

/// Reject a use of the declaration `signature` describes when it is
/// `@unavailable`, with its decorator's message.
fn reject_unavailable(signature: Option<&CallableOriginSignature>) -> Result<(), TypeError> {
    signature
        .and_then(|signature| signature.unavailable.clone())
        .map_or(Ok(()), |message| Err(TypeError::Unavailable(message)))
}

/// The declaration each bracket argument binds, one entry per argument, as
/// [`mojito_ast::call::match_parameter_slots`] binds them; every entry is
/// `None` when the list does not bind.
fn bracket_argument_slots(
    decls: &[ParamDecl],
    param_args: &[mojito_ast::ast::ParamArg],
) -> Vec<Option<usize>> {
    let keywords = mojito_ast::call::bracket_keywords(param_args);
    mojito_ast::call::match_parameter_slots(decls, &keywords).map_or_else(
        |_| vec![None; param_args.len()],
        |slots| slots.into_iter().map(Some).collect(),
    )
}

/// `call` with `callee` as the callee it checked: a call through a
/// callable bound or a struct's `__call__` contract keeps the callee it
/// named.
fn with_callee(call: InferredCall, callee: AstType) -> InferredCall {
    let (ret, score, error, bool_bindings, simd_erasures, attributes, _) = call;
    (
        ret,
        score,
        error,
        bool_bindings,
        simd_erasures,
        attributes,
        callee,
    )
}

/// Record, as the attribute of each `_` a call's bracket `param_args`
/// spells for an origin binder of `decls`, the origin the call's arguments
/// bound that binder to (`origins`), as upstream's call carries every bound
/// parameter. One no argument's place binds the call already rejected
/// ([`reject_uninferred_origins`]).
fn bind_unbound_origin_attributes(
    seam: &Seam<'_>,
    attributes: &mut DeclaredAttributes,
    (decls, param_args): (&[ParamDecl], &[mojito_ast::ast::ParamArg]),
    origins: Option<&super::origins::ConstructorOriginBindings>,
) -> Result<(), TypeError> {
    let listed = match param_args.last() {
        Some(last)
            if mojito_ast::call::unbound_marker(last) == Some(mojito_ast::call::Unbound::Rest) =>
        {
            &param_args[..param_args.len() - 1]
        }
        _ => param_args,
    };
    let Ok(slots) =
        mojito_ast::call::match_parameter_slots(decls, &mojito_ast::call::bracket_keywords(listed))
    else {
        return Ok(());
    };
    for (position, (argument, slot)) in listed.iter().zip(slots).enumerate() {
        let argument = match argument {
            mojito_ast::ast::ParamArg::Named { value, .. } => &**value,
            positional @ mojito_ast::ast::ParamArg::Value(_) => positional,
        };
        if mojito_ast::call::unbound_marker(argument) != Some(mojito_ast::call::Unbound::Hole) {
            continue;
        }
        let Some(decl @ ParamDecl::Origin { origin, .. }) = decls.get(slot) else {
            continue;
        };
        if let Some(bound) = origins.and_then(|origins| origins.tail(*origin)) {
            let bound = held(seam.argument(&TyArg::origin_for(decl, bound)))?;
            attributes.bind(slot, position, Some(bound));
        }
    }
    Ok(())
}

/// Reject an argument that converts to its parameter (`patterns`, named
/// `names`, against `actuals`) where the parameter names an origin binder
/// of `open` the call's solve (`solved`) left unbound, as upstream
/// converts the argument only to a resolved type: `h(bs)` over `h[o:
/// MutOrigin](s: Span[Byte, o])` with `bs` a read parameter, whose
/// conversion builds a `Span` at `mut=False` that cannot bind `o`.
fn reject_unresolved_conversions(
    seam: &Seam<'_>,
    (name, decls): (&str, &[ParamDecl]),
    (names, patterns): (&[String], &[AstType]),
    actuals: &[AstType],
    open: &[mojito_types::origin::OriginParamId],
    solved: &SolvedCall,
) -> Result<(), TypeError> {
    let bound = |id| {
        solved
            .origins
            .as_ref()
            .is_some_and(|origins| origins.tail(id).is_some())
    };
    let unresolved = |id| open.contains(&id) && !bound(id);
    let ctx = seam.ctx();
    let Some((index, id)) =
        patterns
            .iter()
            .zip(actuals)
            .enumerate()
            .find_map(|(index, (pattern, actual))| {
                let view = pattern.non_pointer_struct(ctx)?;
                let converts = actual
                    .non_pointer_struct(ctx)
                    .is_none_or(|source| source.symbol != view.symbol);
                let id = view.args.iter().find_map(|argument| match argument {
                    PayloadTyArg::Origin { origin, .. } => match origin.get(ctx) {
                        OriginPayload::Binder(id) => Some(mojito_types::origin::OriginParamId(*id))
                            .filter(|id| unresolved(*id)),
                        _ => None,
                    },
                    _ => None,
                })?;
                converts.then_some((index, id))
            })
    else {
        return Ok(());
    };
    let binder =
        super::origins::uninferred_origin_parameter(decls, &|other| other != id, &|_| true)
            .unwrap_or_else(|| "?".to_string());
    Err(TypeError::BadCall {
        func: name.to_string(),
        reason: format!(
            "value passed to '{}' cannot be converted from '{}' to '{}', it depends on an \
             unresolved parameter '{binder}'",
            names.get(index).map_or("?", String::as_str),
            held(seam.ty(actuals[index]))?,
            spelled_with_binders(decls, &held(seam.ty(patterns[index]))?),
        ),
    })
}

/// `pattern`, a callee's parameter type, with each origin binder of
/// `decls` spelled by its declared name (`Pointer[Int, o]`), as upstream
/// prints it.
fn spelled_with_binders(decls: &[ParamDecl], pattern: &Ty) -> String {
    use mojito_types::origin::Origin;
    let mut binders: Vec<_> = decls
        .iter()
        .filter_map(|decl| match decl {
            ParamDecl::Origin { origin, .. } => Some((*origin, decl.name())),
            _ => None,
        })
        .collect();
    binders.sort_by_key(|(id, _)| std::cmp::Reverse(id.0));
    binders
        .iter()
        .fold(pattern.to_string(), |text, (id, binder)| {
            text.replace(&Origin::Param(*id).to_string(), binder)
        })
}

/// Reject a call whose bracket (`explicit`) and arguments' places
/// (`origins`) leave an origin binder of `decls` unbound, or the `mut=`
/// binder governing one, as upstream's call fails to infer it, naming it in
/// upstream's words ([`super::origins::uninferred_origin_parameter`]). A
/// binder `named` holds of counts as bound, left to a later check.
fn reject_uninferred_origins(
    name: &str,
    decls: &[ParamDecl],
    explicit: &ExplicitTypes,
    origins: Option<&super::origins::ConstructorOriginBindings>,
    named: &dyn Fn(mojito_types::origin::OriginParamId) -> bool,
) -> Result<(), TypeError> {
    let origin_bound = |id| {
        named(id)
            || explicit.origins().iter().any(|bound| bound.id == id)
            || origins.is_some_and(|origins| origins.tail(id).is_some())
    };
    let value_bound = |id: &mojito_types::param_expr::ParamId| {
        explicit.mutabilities().iter().any(|bound| bound.id == *id)
    };
    super::origins::uninferred_origin_parameter(decls, &origin_bound, &value_bound).map_or(
        Ok(()),
        |parameter| {
            Err(TypeError::BadCall {
                func: name.to_string(),
                reason: format!("failed to infer parameter '{parameter}'"),
            })
        },
    )
}

/// Whether `ty` names the binder `decl` declares.
fn names_declared_binder(seam: &Seam<'_>, ty: &Ty, decl: &ParamDecl) -> bool {
    match decl {
        ParamDecl::Origin { origin, .. } => {
            super::origins::names_origin_binder_in(seam.ctx(), seam.asked(ty), &|id| id == *origin)
        }
        decl => seam
            .handle(ty)
            .is_ok_and(|ty| ty.names_binder(seam.ctx(), decl.id())),
    }
}

/// A generic call's supplied arguments as its one solve reads them:
/// their names, the solve patterns leading the parameters, and the solve
/// actuals leading the argument types, beside each argument's expression.
type SuppliedSolve<'a> = (
    &'a [String],
    (&'a [AstType], &'a [Ty]),
    (&'a [AstType], &'a [AstType], &'a [&'a Expr]),
);

/// A generic call's slots, with its callee's parameter names, types, and
/// solved defaults, which an argument the call leaves out solves from.
type OmittedSolve<'a> = (
    &'a [ArgSlot],
    &'a [String],
    &'a [Ty],
    &'a [Option<TableType>],
);

/// A compile-time value parameter whose type names an origin binder: its
/// name, that type, and the type of the argument its bracket binds.
pub(super) type CompileTimePlace = (String, AstType, AstType);

/// `compile_time` ([`Checker::bracket_origin_places`]) with each argument
/// its check converted to its parameter's struct at the type of the value
/// `bound` holds for it (`Span[False, Float64, ImmStaticOrigin]` for a list
/// display at `Span[Float64, _]`), or `None` when the check converted none.
fn converted_compile_time_places(
    seam: &Seam<'_>,
    decls: &[ParamDecl],
    compile_time: &[CompileTimePlace],
    bound: &BoundParameters,
) -> Option<Vec<CompileTimePlace>> {
    let template = |ty: AstType| {
        ty.dyn_cast::<StructType>(seam.ctx())
            .map(|applied| applied.symbol.clone())
    };
    let view = ParamDecl::argument_view(decls);
    let mut converted = false;
    let places = compile_time
        .iter()
        .map(|(name, declared, actual)| {
            let value = view
                .iter()
                .position(|decl| decl.name() == name)
                .and_then(|index| bound.arguments.get(index)?.as_residual())
                .and_then(|value| seam.handle(value.meta().as_value()?).ok())
                .filter(|value| {
                    template(*actual) != template(*declared)
                        && template(*value) == template(*declared)
                });
            converted |= value.is_some();
            (name.clone(), *declared, value.unwrap_or(*actual))
        })
        .collect();
    converted.then_some(places)
}

/// The argument each of a collector's `overflow` positions gathers, at its
/// element: the solved element of a type pack among `decls` (`cnt(5,
/// True)` binds `*Ts` to `(Int, Bool)`), else the collector's element as
/// `resolve` closes it. `None` when one has no element to take it.
fn gathered_at_elements(
    seam: &Seam<'_>,
    element: Option<&Ty>,
    overflow: &[usize],
    (decls, arguments): (&[ParamDecl], &[TyArg]),
    resolve: impl Fn(&Ty) -> Result<Ty, TypeError>,
) -> Result<Option<Vec<(usize, AstType)>>, TypeError> {
    let Some(element) = element else {
        return Ok(Some(Vec::new()));
    };
    let pack = (held(seam.handle(element))?.pack_binder(seam.ctx())).map(|binder| {
        ParamDecl::aligned_pairs(decls, arguments)
            .find(|(decl, _)| is_declared_by(&binder, decl.id()))
            .and_then(|(_, argument)| argument.type_list_elements())
    });
    overflow
        .iter()
        .enumerate()
        .map(|(index, position)| {
            match &pack {
                Some(elements) => {
                    (elements.as_ref()).and_then(|elements| elements.get(index).cloned())
                }
                None => resolve(element).ok(),
            }
            .map(|ty| held(seam.handle(&ty)).map(|ty| (*position, ty)))
            .transpose()
        })
        .collect()
}
