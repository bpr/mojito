//! Call-site binding: the binding of a direct or receiver call's compile-time
//! parameters from the call's record under the enclosing instance, never from
//! an operand or result type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::declared_params::{holds_place, is_removed};
use mojito_dialect::kgen::param::domain::declared_struct;
use mojito_dialect::kgen::param::list::{elements, known_types};
use mojito_dialect::kgen::types::{ParamListType, ParamType, ParamTypeBody, PointerType};
use mojito_dialect::kgen::utils::is_elaborated_parametric;
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::type_decl_info::is_string_literal;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::mangling::instance_symbol;
use mojito_dialect::mojito::slot::peeled;
use mojito_dialect::pop::memory::holds_reference;
use mojito_dialect::types::isa;

/// A call's receiver as [`Specializer::infer_call`] reads it: the facts a call
/// holds, never its caller's body, so a call over registers and a `kgen.call`
/// over Pliron values bind alike.
#[derive(Clone)]
pub(in crate::native) struct CallReceiver {
    /// The receiver operand's type.
    pub(in crate::native) ty: TypeHandle,
    /// Whether the receiver is the call's result slot, an `out self` an
    /// initializer writes, which binds as the slot's element.
    pub(in crate::native) result_slot: bool,
}

/// What a receiver call demands of its callee besides the receiver.
#[derive(Clone, Copy, Default)]
pub(super) struct ReceiverCall<'a> {
    /// Explicit compile-time value arguments, by binder.
    pub(super) explicit: &'a [(ParamRef, ParamKey)],
    /// Whether the demand is a call, which names the generator without the
    /// callee's unused arguments ([`Bindings::reduced`]); a protocol or a
    /// member table reaches the full one.
    pub(super) reduced: bool,
    /// The compile-time arguments the checker solved for the call, one per
    /// binder the callee declares past its owner's, as a method call's
    /// `instantiated_args`; empty for a demand no call records.
    pub(super) instantiated: &'a [PayloadTyArg],
}

impl Specializer<'_> {
    /// Bind a direct or method call's compile-time arguments and name its
    /// instance. Every binder is bound from the call's record under the
    /// enclosing instance's bindings, as upstream's elaborator evaluates the
    /// callee's parameter list under the enclosing instance; no operand,
    /// result, pack overflow, or keyword type is read. The receiver fills
    /// only the struct binders a method call's record does not restate, and
    /// a trait member's receiver is its `Self` argument.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::native) fn infer_call(
        &self,
        ctx: &Context,
        owner: &str,
        target: &str,
        receiver: Option<&CallReceiver>,
        param_args: &[mojito_dialect::value::CallParamArg],
        instantiated: &[PayloadTyArg],
        scope: Option<&Bindings>,
        static_receiver: Option<TypeHandle>,
    ) -> Result<(String, Bindings, Vec<InstanceArg>), MonoError> {
        let declaration = self.declarations.get(target).ok_or_else(|| {
            self.error(
                Some(owner),
                format!("callee `{target}` lacks declaration facts"),
            )
        })?;
        // A direct call names the generator with its template's unused
        // arguments removed; the caller drops their arguments
        // ([`Self::drop_removed_arguments`]).
        let mut bindings = Bindings {
            reduced: true,
            ..self.base_bindings()
        };
        bindings.reduced = self.reduces(target, &bindings);
        // A nested `def` is a generator over its enclosing declaration's
        // binders beside its own: a call in `scope` binds them first, so its
        // record's arguments read them.
        let inherited_arguments = match scope {
            Some(scope) if declaration.enclosing.is_some() => {
                let (inherited, arguments) =
                    self.nested_bindings(ctx, target, scope, bindings.reduced)?;
                inherit_bindings(&mut bindings, inherited);
                arguments
            }
            _ => Vec::new(),
        };
        // A static call's spelled owner (`W[S].make`) binds the struct's
        // parameters, which no record restates for a static.
        if let Some(spelled) = static_receiver {
            self.bind_static_receiver(ctx, owner, target, spelled, &mut bindings)?;
            // A trait member's clone without its receiver binds `Self`
            // from the receiver its call spells, as the receiver did.
            if receiver.is_none()
                && declaration.enclosing.is_none()
                && let Some(trait_self) = self
                    .trait_owner_binders(target)
                    .and_then(|binders| binders.first())
            {
                bind_type(
                    ctx,
                    &trait_self.binder(),
                    peeled(ctx, spelled),
                    &mut bindings,
                )
                .map_err(|e| self.error(Some(owner), format!("monomorphizing `{target}`: {e}")))?;
            }
        }
        let receiver_pattern_for_instance =
            receiver.and_then(|_| self.receiver_pattern(owner, target).ok());
        // An `out self` passed as a result slot is the slot's element.
        let actual_receiver = receiver.map(|receiver| {
            dyn_cast::<PointerType>(ctx, receiver.ty)
                .filter(|_| receiver.result_slot)
                .map_or_else(|| peeled(ctx, receiver.ty), |slot| slot.element)
        });
        // A trait member's receiver binds its trait's `_Self`, not an owner
        // instance: the receiver's struct is a conformer, never the member's
        // owner, so its arguments key the instance in the binder's place.
        let trait_binders = declaration
            .enclosing
            .is_none()
            .then(|| self.trait_owner_binders(target))
            .flatten();
        // A construction's solved arguments restate its struct's, as its
        // declaration does; a method call's are the method's own. Either
        // holds a value for every declared parameter, origins included.
        let declared_start =
            actual_receiver.map_or(0, |actual| self.owner_declared_prefix(ctx, target, actual));
        let instantiated_start = if receiver.is_some_and(|receiver| receiver.result_slot) {
            0
        } else {
            declared_start
        };
        self.bind_instantiated_arguments(
            ctx,
            owner,
            target,
            &declaration.param_decls[instantiated_start..],
            instantiated,
            &mut bindings,
        )?;
        // The receiver binds the struct binders a method's record leaves
        // (a constructor's restated prefix is already bound); a trait
        // member's receiver names no owner instance.
        let receiver_covered = match actual_receiver {
            Some(actual) => self.bind_call_receiver(ctx, owner, target, actual, &mut bindings)?,
            None => 0,
        };
        let mut owner_covered = if trait_binders.is_some() {
            bindings.self_instance = None;
            0
        } else {
            receiver_covered
        };
        let removed = self.removed_params(target, bindings.reduced);
        bind_explicit_value_arguments(
            ctx,
            &declaration.param_decls,
            &removed,
            param_args,
            &mut bindings,
            target,
            &self.enclosing,
        )?;
        apply_defaults(ctx, &declaration.argument_view(), &removed, &mut bindings)?;
        if bindings.self_instance.is_none()
            && let Some(receiver_pattern) = receiver_pattern_for_instance.as_ref()
            && !peel_refs(receiver_pattern).is_string_literal()
            && let Some(covered) =
                self.name_receiver(ctx, receiver_pattern, declaration, &mut bindings)?
        {
            owner_covered = covered;
        }
        let mut arguments = inherited_arguments;
        arguments.extend(
            trait_binders
                .unwrap_or_default()
                .iter()
                .filter(|decl| !removed.contains(decl.id()))
                .map(|decl| bound_argument(ctx, decl, &bindings, target))
                .collect::<Result<Vec<_>, _>>()?,
        );
        arguments.extend(match actual_receiver {
            Some(actual) if bindings.self_instance.is_none() && trait_binders.is_none() => {
                self.uninstanced_owner_arguments(ctx, actual, &bindings, target)?
            }
            _ => Vec::new(),
        });
        // The owner-restating prefix (`__init__` prepends the struct's
        // `param_decls`) is already carried by the instance's `owner`
        // identity; keep only the method's own parameters.
        arguments.extend(self.own_arguments(
            ctx,
            &declaration.argument_view(),
            &bindings,
            target,
            owner_covered,
        )?);
        arguments.extend(self.mutability_arguments(ctx, declaration, &mut bindings, target)?);
        Ok((target.to_string(), bindings, arguments))
    }

    /// Bind the owner's parameters of a static call from its spelled
    /// receiver (`Pair[Int].count()`), and name the instance under that
    /// owner: no runtime argument need carry them.
    pub(super) fn bind_static_receiver(
        &self,
        ctx: &Context,
        owner: &str,
        target: &str,
        receiver: TypeHandle,
        bindings: &mut Bindings,
    ) -> Result<(), MonoError> {
        let Some(applied) = dyn_cast::<StructType>(ctx, receiver) else {
            return Ok(());
        };
        let arguments = &applied.args;
        let template = nominal_template(&applied.symbol);
        let Some(struct_decl) = self.structs.get(template) else {
            return Ok(());
        };
        let decls = &struct_decl.param_decls;
        if ParamDecl::instance_binders(decls).next().is_none() {
            return Ok(());
        }
        bind_application(ctx, struct_decl, arguments, bindings).map_err(|e| {
            self.error(
                Some(owner),
                format!("monomorphizing receiver for `{target}`: {e}"),
            )
        })?;
        // A `SIMD` receiver binds its slots; no instance names its methods.
        if bindings.self_instance.is_none() && declared_struct(ctx, receiver).is_some() {
            // An erased argument (`S[_REMOVED_ARG]`, spelled where the body
            // removed the parameter it named) binds nothing and names the
            // erased instance.
            let erased: Vec<&ParamDecl> = ParamDecl::aligned_pairs(decls, arguments)
                .filter(|(_, argument)| is_removed(ctx, argument))
                .map(|(decl, _)| decl)
                .collect();
            let solutions = ParamDecl::instance_binders(decls)
                .map(|decl| {
                    if erased.iter().any(|erased| erased.id() == decl.id()) {
                        Ok(removed_argument(ctx))
                    } else {
                        owner_solution(ctx, decl, decls, bindings, template)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            let instance = instance_symbol(ctx, template, &solutions);
            bindings.self_instance =
                Some((template.to_string(), application(ctx, &instance, solutions)));
        }
        Ok(())
    }

    /// The receiver-typed sibling of [`Self::infer_call`] for method calls
    /// carried by iterator and subscript instructions, which name their
    /// receiver as a variable slot or carry no argument registers. The
    /// receiver binds the owner's parameters, the demand's record the
    /// method's own, and a trait member's receiver its `Self`.
    pub(super) fn infer_receiver_call(
        &self,
        ctx: &Context,
        owner: &str,
        target: &str,
        receiver: TypeHandle,
        demand: ReceiverCall<'_>,
    ) -> Result<(Bindings, Vec<InstanceArg>, Ty), MonoError> {
        let declaration = self.declarations.get(target).ok_or_else(|| {
            self.error(
                Some(owner),
                format!("callee `{target}` lacks declaration facts"),
            )
        })?;
        let receiver = peeled(ctx, receiver);
        let mut bindings = self.base_bindings();
        bindings.reduced = demand.reduced;
        bindings.reduced = self.reduces(target, &bindings);
        for (binder, value) in demand.explicit {
            if declaration
                .argument_binders()
                .any(|decl| decl.binder() == *binder)
            {
                bindings.values.insert(binder.clone(), *value);
            }
        }
        let declared_start = self.owner_declared_prefix(ctx, target, receiver);
        self.bind_instantiated_arguments(
            ctx,
            owner,
            target,
            &declaration.param_decls[declared_start..],
            demand.instantiated,
            &mut bindings,
        )?;
        let mut owner_covered =
            self.bind_call_receiver(ctx, owner, target, receiver, &mut bindings)?;
        apply_defaults(
            ctx,
            &declaration.argument_view(),
            &self.removed_params(target, bindings.reduced),
            &mut bindings,
        )?;
        let receiver_pattern = self.receiver_pattern(owner, target)?;
        if bindings.self_instance.is_none()
            && let Some(covered) =
                self.name_receiver(ctx, &receiver_pattern, declaration, &mut bindings)?
        {
            owner_covered = covered;
        }
        let mut arguments = if bindings.self_instance.is_none() {
            self.uninstanced_owner_arguments(ctx, receiver, &bindings, target)?
        } else {
            Vec::new()
        };
        arguments.extend(self.own_arguments(
            ctx,
            &declaration.argument_view(),
            &bindings,
            target,
            owner_covered,
        )?);
        arguments.extend(self.mutability_arguments(ctx, declaration, &mut bindings, target)?);
        let result = substitute_ty(ctx, &declaration.ret_ty, &bindings).map_err(|e| {
            self.error(
                Some(owner),
                format!("monomorphizing `{target}` result: {}", e.construct),
            )
        })?;
        Ok((bindings, arguments, result))
    }

    /// The arguments the checker solved for the call, substituted under the
    /// enclosing instance's bindings before this runs, bind the callee's own
    /// binders. The verified application holds no placeholder at any depth
    /// (`verify_application`), so the substituted record is closed; a type
    /// argument still symbolic here binds nothing.
    pub(super) fn bind_instantiated_arguments(
        &self,
        ctx: &Context,
        owner: &str,
        target: &str,
        decls: &[ParamDecl],
        instantiated: &[PayloadTyArg],
        bindings: &mut Bindings,
    ) -> Result<(), MonoError> {
        let failed =
            |error: String| self.error(Some(owner), format!("monomorphizing `{target}`: {error}"));
        for (decl, argument) in ParamDecl::aligned_pairs(decls, instantiated) {
            match (decl, argument) {
                // A pack the caller forwarded whole (`show(*args)`) was
                // recorded as the caller's own pack, which substitution has
                // bound to its elements.
                (ParamDecl::Type { variadic: true, .. }, PayloadTyArg::Ty(pack))
                    if let Some(elements) = pack_elements(ctx, *pack)
                        && !is_elaborated_parametric(ctx, *pack) =>
                {
                    bind_pack(ctx, &decl.binder(), &elements, bindings);
                }
                (ParamDecl::Type { .. }, PayloadTyArg::Ty(ty))
                    if !is_elaborated_parametric(ctx, *ty) =>
                {
                    bind_type(ctx, &decl.binder(), *ty, bindings).map_err(failed)?;
                }
                // A pack's visible binder is its zero-sized `ParameterList`
                // or `TypeList`, whatever its list.
                (ParamDecl::Value { variadic: true, .. }, _)
                    if let Some(value) = decl.pack_value() =>
                {
                    bindings.bind_constant(ctx, decl.binder(), &value);
                }
                // A value pack's list is the list of values the checker
                // recorded, or the caller's own pack forwarded whole
                // (`total[*mask]()`), closed under the caller's bindings.
                (ParamDecl::Value { .. }, PayloadTyArg::Val(list))
                    if decl.is_pack_list() && is_value_list(ctx, *list) =>
                {
                    if let Some(list) = self.closed_list(ctx, *list) {
                        bindings.values.insert(decl.binder(), list);
                    }
                }
                // A value the checker solved from an argument's type (`dt`
                // from a `Scalar[dt]` parameter) binds here, as does an
                // expression the caller's bindings close (an applied local
                // constant); a deferred `mut=` no origin decides erases.
                (
                    ParamDecl::Value {
                        variadic: false, ..
                    },
                    PayloadTyArg::Val(value),
                ) if !leaves_open(ctx, argument, decl) && !is_removed(ctx, argument) => {
                    let Some(closed) = self.closed_value(ctx, *value) else {
                        continue;
                    };
                    let closed = declared_value(ctx, decl, closed);
                    bind_value(ctx, &decl.binder(), closed, bindings).map_err(failed)?;
                }
                // A type pack's solution is the element list the checker
                // recorded, bound whole.
                (ParamDecl::Type { variadic: true, .. }, PayloadTyArg::Val(list))
                    if let Some(types) = known_types(ctx, *list, None) =>
                {
                    // The checker spells each element as the template
                    // application; the instance names its own symbol.
                    let elements = types
                        .iter()
                        .map(|ty| {
                            let spelled = (!is_elaborated_parametric(ctx, *ty))
                                .then(|| bindings.exported(ctx, *ty))
                                .flatten()?;
                            let named = substitute_ty(ctx, &spelled, bindings).ok()?;
                            import_type(ctx, &named).ok()
                        })
                        .collect::<Option<Vec<_>>>();
                    if let Some(elements) = elements {
                        bind_pack(ctx, &decl.binder(), &elements, bindings);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The constant `value`, or what the expression `value` closes to under
    /// the enclosing instance ([`closed_argument`]). `None` when it stays
    /// open.
    fn closed_value(&self, ctx: &Context, value: ParamKey) -> Option<ParamKey> {
        if ParamAttr(value).value(ctx).is_some() {
            return Some(value);
        }
        let expr = self.enclosing.exported_value(ctx, value)?;
        closed_argument(ctx, &expr, &self.enclosing).ok()
    }

    /// The constant list a value pack's solution `list` is: itself, or what
    /// the enclosing instance closes it to, whole or each element of it alone
    /// (`(SIMDLength(1), SIMDLength(2))`, a construction freezing to its
    /// struct constant). `None` while an element stays open.
    fn closed_list(&self, ctx: &Context, list: ParamKey) -> Option<ParamKey> {
        if let Some(value) = ParamAttr(list).value(ctx) {
            return (!holds_place(ctx, list))
                .then(|| elaborated_constant(ctx, value.clone()))
                .flatten();
        }
        let evaluated = |key: ParamKey| {
            let expr = self.enclosing.exported_value(ctx, key)?;
            eval_ct(ctx, &expr, &self.enclosing).ok()
        };
        let value = evaluated(list).or_else(|| {
            let closed = self.closed_value(ctx, list)?;
            elements(ctx, closed, None)
                .ok()??
                .into_iter()
                .map(evaluated)
                .collect::<Option<Vec<_>>>()
                .map(CtValue::Tuple)
        })?;
        value_binding(ctx, &value)
    }

    /// A method of a struct the elaborator mints no instance of (`SIMD`,
    /// which the compiler's type holds, and a string literal, whose type the
    /// elaborator keeps under its template name, so its text names its
    /// instance, `Specializer::slot_instance_ty`) is a generator over its
    /// struct's parameters before its own, as upstream's method generator
    /// lists them: the owner's arguments lead the instance's. Empty for any
    /// other receiver.
    fn uninstanced_owner_arguments(
        &self,
        ctx: &Context,
        receiver: TypeHandle,
        bindings: &Bindings,
        target: &str,
    ) -> Result<Vec<InstanceArg>, MonoError> {
        let owner = dyn_cast::<StructType>(ctx, receiver)
            .filter(|_| {
                declared_struct(ctx, receiver).is_none() || is_string_literal(ctx, receiver)
            })
            .and_then(|applied| self.structs.get(&applied.symbol));
        match owner {
            Some(struct_decl) => {
                self.own_arguments(ctx, &struct_decl.argument_view(), bindings, target, 0)
            }
            None => Ok(Vec::new()),
        }
    }

    /// Name the instance of the owner struct the receiver type `pattern`
    /// applies under `bindings`: how many of the leading argument binders of
    /// `declaration` restate the struct's. `None` when `pattern` applies no
    /// struct to arguments.
    fn name_receiver(
        &self,
        ctx: &Context,
        pattern: &Ty,
        declaration: &FunctionDeclaration,
        bindings: &mut Bindings,
    ) -> Result<Option<usize>, MonoError> {
        let pattern = peel_refs(pattern);
        let Some((name, arguments)) = pattern.kind().as_non_simd_struct() else {
            return Ok(None);
        };
        if arguments.is_empty() {
            return Ok(None);
        }
        let template = nominal_template(name);
        let concrete = imported(ctx, &substitute_ty(ctx, pattern, bindings)?)?;
        bindings.self_instance = Some((template.to_string(), concrete));
        Ok(self.structs.get(template).map(|struct_decl| {
            owner_covered_prefix(&struct_decl.argument_view(), &declaration.argument_view())
        }))
    }
}

/// Bind a trait member's `Self` from its receiver: a receiver parameter
/// typed by a bare binder (`_Self`) takes the receiver's value type, the
/// one argument the member's trait declares. Any other receiver pattern is
/// a struct's, whose arguments the receiver's type already bound.
pub(super) fn bind_trait_self(
    ctx: &Context,
    pattern: TypeHandle,
    actual: TypeHandle,
    bindings: &mut Bindings,
) -> Result<(), String> {
    let pattern = dyn_cast::<ParamType>(ctx, peeled(ctx, pattern));
    let Some(ParamTypeBody::Binder { binder, .. }) = pattern.as_deref().map(|held| &held.0) else {
        return Ok(());
    };
    let binder = binder
        .reference()
        .map_err(|error| error.disp(ctx).to_string())?;
    bind_type(ctx, &binder, peeled(ctx, actual), bindings)
}

/// Bind an enclosing instance's solutions in a nested body's call-site
/// bindings, beside the body's own binders.
fn inherit_bindings(bindings: &mut Bindings, inherited: Bindings) {
    for (binder, ty) in inherited.types {
        bindings.types.entry(binder).or_insert(ty);
    }
    for (binder, value) in inherited.values {
        bindings.values.entry(binder).or_insert(value);
    }
    if bindings.self_instance.is_none() {
        bindings.self_instance = inherited.self_instance;
    }
}

impl Specializer<'_> {
    /// Bind a call's receiver type into `bindings`: the owning struct's
    /// parameters from its arguments, where the record left them unbound,
    /// the owner's concrete identity when the receiver is instance-named,
    /// and a trait member's `Self`. Returns how many of the leading
    /// argument binders restating the struct's the instance identity covers.
    fn bind_call_receiver(
        &self,
        ctx: &Context,
        owner: &str,
        target: &str,
        actual_receiver: TypeHandle,
        bindings: &mut Bindings,
    ) -> Result<usize, MonoError> {
        let declaration = &self.declarations[target];
        let mut owner_covered = 0;
        if let Some(applied) = dyn_cast::<StructType>(ctx, actual_receiver)
            && let template = nominal_template(&applied.symbol)
            && let Some(struct_decl) = self.structs.get(template)
        {
            bind_application(ctx, struct_decl, &applied.args, bindings).map_err(|e| {
                self.error(
                    Some(owner),
                    format!("monomorphizing receiver for `{target}`: {e}"),
                )
            })?;
            // An instance-named receiver carries the owner's concrete
            // identity: record it so the method instance is named under
            // the owner and its body's bare `self` spelling resolves. So
            // does a folded `Pointer`, which keeps its template's name:
            // its kept binders, `mut` among them, key the member.
            if template != applied.symbol || holds_reference(ctx, actual_receiver) {
                bindings.self_instance = Some((template.to_string(), actual_receiver));
                owner_covered = owner_covered_prefix(
                    &struct_decl.argument_view(),
                    &declaration.argument_view(),
                );
            }
        }
        let pattern = imported(ctx, &self.receiver_pattern(owner, target)?)?;
        bind_trait_self(ctx, pattern, actual_receiver, bindings)
            .map_err(|e| self.error(Some(owner), format!("monomorphizing `{target}`: {e}")))?;
        Ok(owner_covered)
    }

    /// How many leading declared parameters of `target` restate the
    /// parameters of the struct a `receiver` of its names: a constructor's
    /// declaration restates its struct's list, a method's declares none of
    /// it.
    fn owner_declared_prefix(&self, ctx: &Context, target: &str, receiver: TypeHandle) -> usize {
        dyn_cast::<StructType>(ctx, receiver)
            .and_then(|applied| self.structs.get(nominal_template(&applied.symbol)))
            .map_or(0, |struct_decl| {
                owner_covered_prefix(
                    &struct_decl.param_decls,
                    &self.declarations[target].param_decls,
                )
            })
    }

    /// The declared type of `target`'s receiver parameter, which its
    /// generator's entry block types; an initializer's `out self`, its result's.
    fn receiver_pattern(&self, owner: &str, target: &str) -> Result<Ty, MonoError> {
        let declaration = self.declarations.get(target);
        declaration
            .filter(|declaration| mojito_dialect::slots::returns_out_self(target, declaration))
            .map(|declaration| declaration.ret_ty.clone())
            .or_else(|| {
                let header = self.functions.get(target)?;
                Signature::of(declaration).param_ty_with(0, |_| header.receiver)
            })
            .ok_or_else(|| {
                self.error(
                    Some(owner),
                    format!("method `{target}` lacks a receiver type"),
                )
            })
    }
}

/// Whether the parameter `list` is a list of values: one whose elements are
/// known, or a parameter list still open.
fn is_value_list(ctx: &Context, list: ParamKey) -> bool {
    matches!(elements(ctx, list, None), Ok(Some(_)))
        || ParamAttr(list).value(ctx).is_none() && isa::<ParamListType>(ctx, list.get(ctx).ty)
}
