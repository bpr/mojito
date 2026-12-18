//! Call-site binding: subscript rewrites, and the binding of a direct or
//! receiver call's compile-time parameters from the call's record under
//! the enclosing instance, never from an operand or result type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TyKind;

/// The accessor a subscript instruction calls, and the operand indexes it
/// sheds for the accessor's removed arguments, as upstream's rewritten call
/// passes none for them.
pub(super) struct DroppedOperands {
    /// The accessor's template, whose generator the call names.
    pub(super) target: String,
    /// Whether the call names the generator without the accessor's unused
    /// arguments ([`Bindings::reduced`]).
    pub(super) reduced: bool,
    /// The operands, past the receiver, that bind a removed argument: none
    /// unless `reduced`.
    pub(super) positional: BTreeSet<usize>,
}

/// A call's receiver as [`Specializer::infer_call`] reads it: the facts
/// a call holds, never its caller's body, so a call over MIR registers and
/// a `kgen.call` over Pliron values bind alike.
#[derive(Clone)]
pub(in crate::native) struct CallReceiver {
    /// The receiver operand's type.
    pub(in crate::native) ty: Ty,
    /// Whether the receiver is the call's result slot, an `out self` an
    /// initializer writes, which binds as the slot's element.
    pub(in crate::native) result_slot: bool,
}

impl CallReceiver {
    /// The receiver register `receiver` of a call in `caller` whose result
    /// slot, or destination when it passes none, is `out`. A register
    /// `caller` gives no type is refused by name, in `owner`.
    pub(super) fn of(
        caller: &MirFunction,
        receiver: Option<Reg>,
        out: Reg,
        owner: &str,
    ) -> Result<Option<Self>, MonoError> {
        receiver
            .map(|receiver| {
                reg_ty(caller, receiver, owner).map(|ty| Self {
                    ty: ty.clone(),
                    result_slot: receiver == out,
                })
            })
            .transpose()
    }
}

/// What a receiver call demands of its callee besides the receiver.
#[derive(Clone, Copy, Default)]
pub(super) struct ReceiverCall<'a> {
    /// Explicit compile-time value arguments, by binder.
    pub(super) explicit: &'a [(ParamRef, ParamExpr)],
    /// Whether the demand is a call, which names the generator without the
    /// callee's unused arguments ([`Bindings::reduced`]); a protocol or a
    /// member table reaches the full one.
    pub(super) reduced: bool,
    /// The compile-time arguments the checker solved for the call, one per
    /// binder the callee declares past its owner's, as a method call's
    /// `instantiated_args`; empty for a demand no call records.
    pub(super) instantiated: &'a [TyArg],
}

impl Specializer<'_> {
    /// Retarget one checker-selected subscript invocation (the
    /// `__getitem__`/`__setitem__` family) to its concrete instance. The
    /// receiver binds the owner's parameters and the call's recorded
    /// application the accessor's own binders, one the receiver's place
    /// decides (`ref[_, a] self`, `mut=m`) and an anonymous `Some[Trait]`
    /// index's among them. A subscript is a call of its accessor, so it
    /// names the generator without the accessor's unused arguments, as
    /// upstream's rewritten call does, and its contract loses the arguments
    /// that bound them: returns the accessor and the operand indexes the
    /// instruction sheds of the `operands` it passes past the receiver, in
    /// the accessor's layout, or `None` when no instance is named.
    pub(super) fn rewrite_subscript_call(
        &mut self,
        owner: &str,
        function: &MirFunction,
        receiver: Reg,
        operands: usize,
        dest: Option<Reg>,
        call: &mut mojito_mir::mir::MirSubscriptCall,
    ) -> Result<Option<DroppedOperands>, MonoError> {
        let Some(receiver_ty) = function.reg_types.get(&receiver.0) else {
            return Ok(None);
        };
        let receiver_ty = peel_refs(receiver_ty).clone();
        let Some((receiver_name, _)) = mojito_types::types::nominal_parts(&receiver_ty) else {
            return Ok(None);
        };
        let method = if dest.is_some() {
            "__getitem__"
        } else {
            "__setitem__"
        };
        let target = if mojito_symbol::symbol::is_trait_dispatch_symbol(&call.target) {
            self.witness(owner, receiver_name, &call.target)?
        } else {
            mojito_symbol::symbol::resolve_method_symbol(
                &self.functions,
                nominal_template(receiver_name),
                method,
                Some(&call.target),
                call.arguments.len(),
            )
        };
        if !self.functions.contains_key(target.as_str()) {
            return Ok(None);
        }
        let callable_parameter =
            self.declarations[target.as_str()]
                .argument_binders()
                .any(|decl| {
                    matches!(
                        decl,
                        ParamDecl::Type {
                            callable_bound: Some(_),
                            ..
                        }
                    )
                });
        // An accessor keyed on a value parameter of its own
        // (`Tuple.__getitem_param__[index: Int]`) varies by it: the constant
        // index binds before the receiver is inferred, so the result type
        // over it closes, and joins the instance identity.
        let mut explicit = Vec::new();
        let removed = self.removed_params(&target, true);
        for (decl, param_arg) in
            mojito_mir::mir::supplied_parameter_arguments(&call.param_decls, &call.param_arg_regs)
        {
            // The argument of a parameter the accessor removed is no longer
            // passed ([`mojito_mir::mir::with_removed_forwards_erased`]).
            let erased = param_arg.value.is_none()
                && param_arg.expr.is_none()
                && removed.contains(decl.id());
            if !matches!(decl, ParamDecl::Value { .. }) || erased {
                continue;
            }
            // A constant register is the value; an index built from the
            // caller's binders is its recorded expression under the caller
            // instance's bindings.
            // One that applies a lowered function keys the instance by the
            // application, which the register's constant has evaluated.
            let residual = param_arg
                .expr
                .as_ref()
                .and_then(|expr| closed_argument(expr, &self.enclosing).ok())
                .filter(is_closed_residual);
            let value = residual
                .or_else(|| {
                    param_arg.value.and_then(|reg| {
                        self.constant_values
                            .get(&reg.0)
                            .cloned()
                            .or_else(|| const_reg_value(function, reg))
                            .and_then(value_binding)
                    })
                })
                .or_else(|| {
                    param_arg
                        .expr
                        .as_ref()
                        .and_then(|expr| eval_ct(expr, &self.enclosing).ok())
                        .and_then(value_binding)
                });
            let Some(value) = value else {
                return Ok(None);
            };
            explicit.push((decl.binder(), value));
        }
        let (target, mut bindings, mut arguments) = if callable_parameter {
            let receiver =
                CallReceiver::of(function, Some(receiver), dest.unwrap_or(receiver), owner)?;
            self.infer_call(
                owner,
                &target,
                receiver.as_ref(),
                &call.param_arg_regs,
                &call.instantiated_args,
                None,
                None,
            )?
        } else {
            let (bindings, arguments, _) = self.infer_receiver_call(
                owner,
                &target,
                &receiver_ty,
                ReceiverCall {
                    explicit: &explicit,
                    reduced: true,
                    instantiated: &call.instantiated_args,
                },
            )?;
            (target, bindings, arguments)
        };
        let declared = self.declarations[target.as_str()].argument_view();
        for (binder, value) in explicit {
            if bindings.values.contains_key(&binder) {
                continue;
            }
            bindings.values.insert(binder.clone(), value.clone());
            if !declared.iter().any(|decl| decl.binder() == binder) {
                arguments.push(InstanceArg::Value(value));
            }
        }
        let reduced = bindings.reduced;
        call.target = SymbolRef::new(self.enqueue(&target, bindings, arguments)?);
        call.param_arg_regs.clear();
        call.param_decls.clear();
        call.instantiated_args.clear();
        let (true, Some(declaration), Some(generator)) = (
            reduced,
            self.declarations.get(target.as_str()),
            self.functions.get(target.as_str()),
        ) else {
            return Ok(Some(DroppedOperands {
                target,
                reduced: false,
                positional: BTreeSet::new(),
            }));
        };
        let positional = mojito_mir::mir::removed_argument_operands(
            declaration,
            &generator.removed_args,
            operands,
        );
        mojito_mir::mir::shed_subscript_contract(
            call,
            declaration,
            &generator.removed_args,
            &positional,
        );
        Ok(Some(DroppedOperands {
            target,
            reduced: true,
            positional,
        }))
    }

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
        owner: &str,
        target: &str,
        receiver: Option<&CallReceiver>,
        param_args: &[mojito_mir::mir::MirParamArg],
        instantiated: &[TyArg],
        scope: Option<&Bindings>,
        static_receiver: Option<&Ty>,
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
                    self.nested_bindings(target, scope, bindings.reduced)?;
                inherit_bindings(&mut bindings, inherited);
                arguments
            }
            _ => Vec::new(),
        };
        // A static call's spelled owner (`W[S].make`) binds the struct's
        // parameters, which no record restates for a static.
        if let Some(spelled) = static_receiver {
            self.bind_static_receiver(owner, target, spelled, &mut bindings)?;
            // A trait member's clone without its receiver binds `Self`
            // from the receiver its call spells, as the receiver did.
            if receiver.is_none()
                && declaration.enclosing.is_none()
                && let Some(trait_self) = self
                    .trait_owner_binders(target)
                    .and_then(|binders| binders.first())
            {
                bind_type(&trait_self.binder(), peel_refs(spelled), &mut bindings).map_err(
                    |e| self.error(Some(owner), format!("monomorphizing `{target}`: {e}")),
                )?;
            }
        }
        let receiver_pattern_for_instance =
            receiver.and_then(|_| self.receiver_pattern(owner, target).ok());
        // An `out self` passed as a result slot is the slot's element.
        let actual_receiver = receiver.map(|receiver| match receiver.ty.kind() {
            TyKind::KgenPointer { element, .. } if receiver.result_slot => element,
            _ => peel_refs(&receiver.ty),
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
            actual_receiver.map_or(0, |actual| self.owner_declared_prefix(target, actual));
        let instantiated_start = if receiver.is_some_and(|receiver| receiver.result_slot) {
            0
        } else {
            declared_start
        };
        self.bind_instantiated_arguments(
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
            Some(actual) => self.bind_call_receiver(owner, target, actual, &mut bindings)?,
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
            &declaration.param_decls,
            removed,
            param_args,
            &self.constant_values,
            &mut bindings,
            target,
            &self.enclosing,
        )?;
        apply_defaults(&declaration.argument_view(), removed, &mut bindings)?;
        if bindings.self_instance.is_none()
            && let Some(receiver_pattern) = receiver_pattern_for_instance.as_ref()
            && !carries_instance_in_slots(peel_refs(receiver_pattern))
            && let Some((template, arguments)) =
                peel_refs(receiver_pattern).kind().as_non_simd_struct()
            && !arguments.is_empty()
        {
            let concrete = substitute_ty(peel_refs(receiver_pattern), &bindings)?;
            bindings.self_instance = Some((nominal_template(template).to_string(), concrete));
            if let Some(struct_decl) = self.structs.get(nominal_template(template)) {
                owner_covered = owner_covered_prefix(
                    &struct_decl.argument_view(),
                    &declaration.argument_view(),
                );
            }
        }
        let mut arguments = inherited_arguments;
        arguments.extend(
            trait_binders
                .unwrap_or_default()
                .iter()
                .filter(|decl| !removed.contains(decl.id()))
                .map(|decl| bound_argument(decl, &bindings, target))
                .collect::<Result<Vec<_>, _>>()?,
        );
        arguments.extend(match actual_receiver {
            Some(actual) if bindings.self_instance.is_none() && trait_binders.is_none() => {
                self.uninstanced_owner_arguments(actual, &bindings, target)?
            }
            _ => Vec::new(),
        });
        // The owner-restating prefix (`__init__` prepends the struct's
        // `param_decls`) is already carried by the instance's `owner`
        // identity; keep only the method's own parameters.
        arguments.extend(self.own_arguments(
            &declaration.argument_view(),
            &bindings,
            target,
            owner_covered,
        )?);
        arguments.extend(self.mutability_arguments(declaration, &mut bindings, target)?);
        Ok((target.to_string(), bindings, arguments))
    }

    /// Bind the owner's parameters of a static call from its spelled
    /// receiver (`Pair[Int].count()`), and name the instance under that
    /// owner: no runtime argument need carry them.
    pub(super) fn bind_static_receiver(
        &self,
        owner: &str,
        target: &str,
        receiver: &Ty,
        bindings: &mut Bindings,
    ) -> Result<(), MonoError> {
        let Some((receiver_name, arguments)) = mojito_types::types::nominal_parts(receiver) else {
            return Ok(());
        };
        let template = nominal_template(receiver_name);
        let Some(struct_decl) = self.structs.get(template) else {
            return Ok(());
        };
        if ParamDecl::instance_binders(&struct_decl.param_decls)
            .next()
            .is_none()
        {
            return Ok(());
        }
        bind_mutability_args(&struct_decl.param_decls, &arguments, bindings);
        bind_ty_args(
            &struct_decl.argument_view(),
            &struct_decl.view_arguments(&arguments),
            bindings,
        )
        .map_err(|e| {
            self.error(
                Some(owner),
                format!("monomorphizing receiver for `{target}`: {e}"),
            )
        })?;
        // A `SIMD` receiver binds its slots; no instance names its methods.
        if bindings.self_instance.is_none() && !receiver.kind().is_simd() {
            // An erased argument (`S[_REMOVED_ARG]`, spelled where the body
            // removed the parameter it named) binds nothing and names the
            // erased instance.
            let decls = &struct_decl.param_decls;
            let erased: Vec<&ParamDecl> = ParamDecl::aligned_pairs(decls, &arguments)
                .filter(|(_, argument)| argument.is_removed())
                .map(|(decl, _)| decl)
                .collect();
            let owner_arguments = ParamDecl::instance_binders(decls)
                .map(|decl| {
                    if erased.iter().any(|erased| erased.id() == decl.id()) {
                        Ok(InstanceArg::Value(
                            ParamContext::detached().placeholder(CtValue::RemovedArg),
                        ))
                    } else {
                        owner_argument(decl, decls, bindings, template)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            let ty_arguments = owner_arguments
                .iter()
                .map(|argument| match argument {
                    InstanceArg::Ty(ty) => TyArg::Ty(ty.clone()),
                    InstanceArg::Value(value) => TyArg::expr(value.clone()),
                })
                .collect();
            let instance = mojito_symbol::symbol::instance_symbol(template, &owner_arguments);
            bindings.self_instance = Some((
                template.to_string(),
                TyKind::Struct(SymbolRef::new(instance), ty_arguments).into(),
            ));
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
        owner: &str,
        target: &str,
        receiver: &Ty,
        demand: ReceiverCall<'_>,
    ) -> Result<(Bindings, Vec<InstanceArg>, Ty), MonoError> {
        let declaration = self.declarations.get(target).ok_or_else(|| {
            self.error(
                Some(owner),
                format!("callee `{target}` lacks declaration facts"),
            )
        })?;
        let receiver = peel_refs(receiver);
        let mut bindings = self.base_bindings();
        bindings.reduced = demand.reduced;
        bindings.reduced = self.reduces(target, &bindings);
        for (binder, value) in demand.explicit {
            if declaration
                .argument_binders()
                .any(|decl| decl.binder() == *binder)
            {
                bindings.values.insert(binder.clone(), value.clone());
            }
        }
        let declared_start = self.owner_declared_prefix(target, receiver);
        self.bind_instantiated_arguments(
            owner,
            target,
            &declaration.param_decls[declared_start..],
            demand.instantiated,
            &mut bindings,
        )?;
        let mut owner_covered = self.bind_call_receiver(owner, target, receiver, &mut bindings)?;
        apply_defaults(
            &declaration.argument_view(),
            self.removed_params(target, bindings.reduced),
            &mut bindings,
        )?;
        let receiver_pattern = self.receiver_pattern(owner, target)?;
        if bindings.self_instance.is_none()
            && let Some((template, arguments)) =
                peel_refs(&receiver_pattern).kind().as_non_simd_struct()
            && !arguments.is_empty()
        {
            let concrete = substitute_ty(peel_refs(&receiver_pattern), &bindings)?;
            bindings.self_instance = Some((nominal_template(template).to_string(), concrete));
            if let Some(struct_decl) = self.structs.get(nominal_template(template)) {
                owner_covered = owner_covered_prefix(
                    &struct_decl.argument_view(),
                    &declaration.argument_view(),
                );
            }
        }
        let mut arguments = if bindings.self_instance.is_none() {
            self.uninstanced_owner_arguments(receiver, &bindings, target)?
        } else {
            Vec::new()
        };
        arguments.extend(self.own_arguments(
            &declaration.argument_view(),
            &bindings,
            target,
            owner_covered,
        )?);
        arguments.extend(self.mutability_arguments(declaration, &mut bindings, target)?);
        let result = substitute_ty(&declaration.ret_ty, &bindings).map_err(|e| {
            self.error(
                Some(owner),
                format!("monomorphizing `{target}` result: {}", e.construct),
            )
        })?;
        Ok((bindings, arguments, result))
    }

    /// The arguments the checker solved for the call, substituted under
    /// the enclosing instance's bindings before this runs
    /// (`materialize_body`), bind the callee's own binders. The verified
    /// application holds no placeholder at any depth (`verify_application`),
    /// so the substituted record is closed; a type argument still symbolic
    /// here binds nothing.
    pub(super) fn bind_instantiated_arguments(
        &self,
        owner: &str,
        target: &str,
        decls: &[ParamDecl],
        instantiated: &[TyArg],
        bindings: &mut Bindings,
    ) -> Result<(), MonoError> {
        for (decl, argument) in ParamDecl::aligned_pairs(decls, instantiated) {
            match (decl, argument) {
                // A pack the caller forwarded whole (`show(*args)`) was
                // recorded as the caller's own pack, which substitution has
                // bound to its elements.
                (ParamDecl::Type { variadic: true, .. }, TyArg::Ty(pack))
                    if let TyKind::RuntimePack(elements) = pack.kind()
                        && !elements.iter().any(is_symbolic) =>
                {
                    bind_pack(&decl.binder(), elements.clone(), bindings);
                }
                (ParamDecl::Type { .. }, TyArg::Ty(ty)) if !is_symbolic(ty) => {
                    bind_type(&decl.binder(), ty, bindings).map_err(|e| {
                        self.error(Some(owner), format!("monomorphizing `{target}`: {e}"))
                    })?;
                }
                // A pack's visible binder is its zero-sized `ParameterList`
                // or `TypeList`, whatever its list.
                (ParamDecl::Value { variadic: true, .. }, _)
                    if let Some(value) = decl.pack_value() =>
                {
                    bindings.bind_constant(decl.binder(), value);
                }
                // A value pack's list is the list of values the checker
                // recorded, or the caller's own pack forwarded whole
                // (`total[*mask]()`), closed under the caller's bindings.
                (ParamDecl::Value { .. }, argument)
                    if decl.is_pack_list()
                        && (argument.value_list_elements().is_some()
                            || argument.as_residual().is_some_and(|expr| {
                                matches!(
                                    expr.meta(),
                                    mojito_types::param_expr::MetaTy::ParamList(_)
                                )
                            })) =>
                {
                    let list = match argument.as_residual() {
                        Some(expr) => eval_ct(expr, &self.enclosing)
                            .ok()
                            .or_else(|| elementwise_list(expr, &self.enclosing)),
                        None => argument
                            .as_value()
                            .filter(|list| !mojito_types::types::ct_value_is_symbolic(list))
                            .cloned(),
                    };
                    if let Some(list) = list {
                        bindings.bind_constant(decl.binder(), list);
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
                    argument,
                ) if argument.is_value()
                    && !argument.leaves_open(decl)
                    && !argument.is_removed() =>
                {
                    let closed = match argument.as_residual() {
                        Some(expr) => match closed_argument(expr, &self.enclosing) {
                            Ok(value) => TyArg::expr(value),
                            Err(_) => continue,
                        },
                        None => argument.clone(),
                    };
                    bind_value(&decl.binder(), &declared_argument(decl, &closed), bindings)
                        .map_err(|e| {
                            self.error(Some(owner), format!("monomorphizing `{target}`: {e}"))
                        })?;
                }
                // A type pack's solution is the element list the checker
                // recorded, bound whole.
                (ParamDecl::Type { variadic: true, .. }, argument)
                    if let Some(elements) = argument.type_list_elements() =>
                {
                    // The checker spells each element as the template
                    // application; the instance names its own symbol.
                    let elements = elements
                        .iter()
                        .map(|ty| {
                            (!is_symbolic(ty))
                                .then(|| substitute_ty(ty, bindings).ok())
                                .flatten()
                        })
                        .collect::<Option<Vec<Ty>>>();
                    if let Some(elements) = elements {
                        bind_pack(&decl.binder(), elements, bindings);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// A method of a struct the elaborator mints no instance of (`SIMD`,
    /// which the compiler's type holds, and a string literal,
    /// [`carries_instance_in_slots`]) is a generator over its struct's
    /// parameters before its own, as upstream's method generator lists
    /// them: the owner's arguments lead the instance's. Empty for any other
    /// receiver.
    fn uninstanced_owner_arguments(
        &self,
        receiver: &Ty,
        bindings: &Bindings,
        target: &str,
    ) -> Result<Vec<InstanceArg>, MonoError> {
        match mojito_types::types::nominal_parts(receiver)
            .filter(|_| {
                !receiver.kind().is_non_simd_struct() || carries_instance_in_slots(receiver)
            })
            .and_then(|(name, _)| self.structs.get(name))
        {
            Some(struct_decl) => {
                self.own_arguments(&struct_decl.argument_view(), bindings, target, 0)
            }
            None => Ok(Vec::new()),
        }
    }
}

/// Whether a receiver of `ty` carries its instance in its slots rather
/// than as a minted `self_instance`: a `StringLiteral[v]`, whose type the
/// elaborator keeps under its template name (`substitute_ty`), so its text
/// names its instance (`Specializer::slot_instance_ty`), as a `SIMD`'s
/// dtype and width do.
fn carries_instance_in_slots(ty: &Ty) -> bool {
    ty.is_string_literal()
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

/// The list a value pack's residual list (`(SIMDLength(1), SIMDLength(2))`)
/// closes to under `enclosing`, each element evaluated alone, a
/// construction freezing to its struct constant. `None` when an element
/// stays open.
fn elementwise_list(expr: &ParamExpr, enclosing: &Bindings) -> Option<CtValue> {
    closed_argument(expr, enclosing)
        .ok()?
        .value_list_elements()?
        .iter()
        .map(|element| eval_ct(element, enclosing).ok())
        .collect::<Option<Vec<_>>>()
        .map(CtValue::Tuple)
}

impl Specializer<'_> {
    /// Bind a call's receiver type into `bindings`: the owning struct's
    /// parameters from its arguments, where the record left them unbound,
    /// the owner's concrete identity when the receiver is instance-named,
    /// and a trait member's `Self`. Returns how many of the leading
    /// argument binders restating the struct's the instance identity covers.
    fn bind_call_receiver(
        &self,
        owner: &str,
        target: &str,
        actual_receiver: &Ty,
        bindings: &mut Bindings,
    ) -> Result<usize, MonoError> {
        let declaration = &self.declarations[target];
        let mut owner_covered = 0;
        if let Some((receiver_name, arguments)) =
            mojito_types::types::nominal_parts(actual_receiver)
            && let Some(struct_decl) = self.structs.get(nominal_template(receiver_name))
        {
            bind_mutability_args(&struct_decl.param_decls, &arguments, bindings);
            bind_ty_args(
                &struct_decl.argument_view(),
                &struct_decl.view_arguments(&arguments),
                bindings,
            )
            .map_err(|e| {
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
            if nominal_template(receiver_name) != receiver_name || actual_receiver.is_pointer() {
                bindings.self_instance = Some((
                    nominal_template(receiver_name).to_string(),
                    actual_receiver.clone(),
                ));
                owner_covered = owner_covered_prefix(
                    &struct_decl.argument_view(),
                    &declaration.argument_view(),
                );
            }
        }
        let receiver_pattern = self.receiver_pattern(owner, target)?;
        bind_trait_self(&receiver_pattern, actual_receiver, bindings)
            .map_err(|e| self.error(Some(owner), format!("monomorphizing `{target}`: {e}")))?;
        Ok(owner_covered)
    }

    /// How many leading declared parameters of `target` restate the
    /// parameters of the struct a `receiver` of its names: a constructor's
    /// declaration restates its struct's list, a method's declares none of
    /// it.
    fn owner_declared_prefix(&self, target: &str, receiver: &Ty) -> usize {
        mojito_types::types::nominal_parts(receiver)
            .and_then(|(receiver_name, _)| self.structs.get(nominal_template(receiver_name)))
            .map_or(0, |struct_decl| {
                owner_covered_prefix(
                    &struct_decl.param_decls,
                    &self.declarations[target].param_decls,
                )
            })
    }

    /// The declared type of `target`'s receiver parameter, which its body's
    /// entry types; an initializer's `out self`, its result's.
    fn receiver_pattern(&self, owner: &str, target: &str) -> Result<Ty, MonoError> {
        let out_self = self
            .declarations
            .get(target)
            .filter(|declaration| mojito_mir::mir::returns_out_self(target, declaration))
            .map(|declaration| declaration.ret_ty.clone());
        out_self
            .or_else(|| {
                self.functions
                    .get(target)
                    .and_then(|function| mojito_mir::mir::body_slot_ty(function, 0))
            })
            .ok_or_else(|| {
                self.error(
                    Some(owner),
                    format!("method `{target}` lacks a receiver type"),
                )
            })
    }
}

/// Bind a trait member's `Self` from its receiver: a receiver parameter
/// typed by a bare binder (`_Self`) takes the receiver's value type, the
/// one argument the member's trait declares. Any other receiver pattern is
/// a struct's, whose arguments the receiver's type already bound.
pub(super) fn bind_trait_self(
    pattern: &Ty,
    actual: &Ty,
    bindings: &mut Bindings,
) -> Result<(), String> {
    match peel_refs(pattern).kind() {
        TyKind::Param { binder, .. } => bind_type(binder, peel_refs(actual), bindings),
        _ => Ok(()),
    }
}
