//! Call-site binding: the binding of a direct or receiver call's compile-time
//! parameters from the call's record under the enclosing instance, never from
//! an operand or result type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::call_contract::CalleeResults;
use mojito_dialect::kgen::declared_params::{DeclaredParams, holds_place, is_removed};
use mojito_dialect::kgen::module::Callee;
use mojito_dialect::kgen::param::domain::declared_struct;
use mojito_dialect::kgen::param::list::{elements, known_types, value_list};
use mojito_dialect::kgen::pog::DeclExtra;
use mojito_dialect::kgen::types::{ParamListType, ParamType, ParamTypeBody, PointerType};
use mojito_dialect::kgen::utils::is_elaborated_parametric;
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::type_decl_info::is_string_literal;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::mangling::instance_symbol;
use mojito_dialect::mojito::slot::peeled;
use mojito_dialect::pop::memory::holds_reference;
use mojito_dialect::slots::signature_returns_out_self;
use mojito_dialect::type_facts::is_abstract_self;
use mojito_dialect::types::isa;
use mojito_symbol::symbol::split_method_symbol;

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
        instantiated: &[PayloadTyArg],
        scope: Option<&Bindings>,
        static_receiver: Option<TypeHandle>,
    ) -> Result<(String, Bindings, Vec<PayloadTyArg>), MonoError> {
        let callee = self.declared_callee(ctx, owner, target)?;
        let generic = generator(ctx, callee.signature)?;
        let params = DeclaredParams::new(ctx, &generic);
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
            Some(scope) if callee.enclosing.is_some() => {
                let (inherited, arguments) =
                    self.nested_bindings(ctx, target, scope, bindings.reduced)?;
                inherit_bindings(&mut bindings, inherited);
                arguments
            }
            _ => Vec::new(),
        };
        // A trait member's receiver binds its trait's `_Self`, not an owner
        // instance: the receiver's struct is a conformer, never the member's
        // owner, so its arguments key the instance in the parameter's place.
        let trait_generator = match callee.enclosing {
            Some(_) => None,
            None => self.trait_params(ctx, target)?,
        };
        let trait_params = trait_generator
            .as_ref()
            .map(|generator| DeclaredParams::new(ctx, generator));
        // A static call's spelled owner (`W[S].make`) binds the struct's
        // parameters, which no record restates for a static.
        if let Some(spelled) = static_receiver {
            self.bind_static_receiver(ctx, owner, target, spelled, &mut bindings)?;
            // A trait member's clone without its receiver binds `Self`
            // from the receiver its call spells, as the receiver did.
            if receiver.is_none()
                && let Some(trait_self) = trait_params
                    .as_ref()
                    .and_then(|params| params.params().first())
            {
                bind_type(
                    ctx,
                    &trait_self.reference(),
                    peeled(ctx, spelled),
                    &mut bindings,
                )
                .map_err(|e| self.error(Some(owner), format!("monomorphizing `{target}`: {e}")))?;
            }
        }
        let receiver_pattern_for_instance =
            receiver.and_then(|_| self.receiver_pattern(ctx, owner, target).ok());
        // An `out self` passed as a result slot is the slot's element.
        let actual_receiver = receiver.map(|receiver| {
            dyn_cast::<PointerType>(ctx, receiver.ty)
                .filter(|_| receiver.result_slot)
                .map_or_else(|| peeled(ctx, receiver.ty), |slot| slot.element)
        });
        // A construction's solved arguments restate its struct's, as its
        // declaration does; a method call's are the method's own. Either
        // holds a value for every declared parameter, origins included.
        let declared_start =
            actual_receiver.map_or(0, |actual| self.owner_declared_prefix(ctx, &params, actual));
        let instantiated_start = if receiver.is_some_and(|receiver| receiver.result_slot) {
            0
        } else {
            declared_start
        };
        self.bind_instantiated_arguments(
            ctx,
            owner,
            target,
            &params.clone().past(instantiated_start),
            instantiated,
            &mut bindings,
        )?;
        // The receiver binds the struct binders a method's record leaves
        // (a constructor's restated prefix is already bound); a trait
        // member's receiver names no owner instance.
        let receiver_covered = match actual_receiver {
            Some(actual) => {
                self.bind_call_receiver(ctx, owner, (target, &params), actual, &mut bindings)?
            }
            None => 0,
        };
        let mut owner_covered = if trait_params.is_some() {
            bindings.self_instance = None;
            0
        } else {
            receiver_covered
        };
        let removed = self.removed_params(target, bindings.reduced);
        let own = params.argument_view();
        apply_defaults(ctx, &own, &removed, &mut bindings)?;
        if bindings.self_instance.is_none()
            && let Some(receiver_pattern) = receiver_pattern_for_instance
            && !is_string_literal(ctx, peeled(ctx, receiver_pattern))
            && let Some(covered) = self.name_receiver(ctx, receiver_pattern, &own, &mut bindings)?
        {
            owner_covered = covered;
        }
        let mut arguments = inherited_arguments;
        arguments.extend(
            trait_params
                .iter()
                .flat_map(DeclaredParams::params)
                .filter(|param| !param.is_among(&removed))
                .map(|param| bound_solution(ctx, param, &bindings, target))
                .collect::<Result<Vec<_>, _>>()?,
        );
        arguments.extend(match actual_receiver {
            Some(actual) if bindings.self_instance.is_none() && trait_params.is_none() => {
                self.uninstanced_owner_arguments(ctx, actual, &bindings, target)?
            }
            _ => Vec::new(),
        });
        // The owner-restating prefix (`__init__` prepends the struct's
        // parameters) is already carried by the instance's `owner`
        // identity; keep only the method's own parameters.
        arguments.extend(self.own_arguments(ctx, &own.past(owner_covered), &bindings, target)?);
        arguments.extend(self.mutability_arguments(ctx, &params, &mut bindings, target)?);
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
        let Some(generic) = self.struct_catalog.params(ctx, template) else {
            return Ok(());
        };
        let params = DeclaredParams::new(ctx, &generic);
        if params.instance_params().next().is_none() {
            return Ok(());
        }
        bind_application(ctx, &params, arguments, bindings).map_err(|e| {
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
            let erased: Vec<ParamId> = params
                .aligned(arguments)
                .into_iter()
                .filter(|(_, argument)| is_removed(ctx, argument))
                .map(|(param, _)| param.param_id())
                .collect();
            let solutions = params
                .instance_params()
                .map(|param| {
                    if param.is_among(&erased) {
                        Ok(param.removed_argument(ctx))
                    } else {
                        owner_solution(ctx, param, bindings, template)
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
    ) -> Result<(Bindings, Vec<PayloadTyArg>), MonoError> {
        let callee = self.declared_callee(ctx, owner, target)?;
        let generic = generator(ctx, callee.signature)?;
        let params = DeclaredParams::new(ctx, &generic);
        let own = params.argument_view();
        let receiver = peeled(ctx, receiver);
        let mut bindings = self.base_bindings();
        bindings.reduced = demand.reduced;
        bindings.reduced = self.reduces(target, &bindings);
        for (binder, value) in demand.explicit {
            if own
                .params()
                .iter()
                .any(|param| param.reference() == *binder)
            {
                bindings.values.insert(binder.clone(), *value);
            }
        }
        let declared_start = self.owner_declared_prefix(ctx, &params, receiver);
        self.bind_instantiated_arguments(
            ctx,
            owner,
            target,
            &params.clone().past(declared_start),
            demand.instantiated,
            &mut bindings,
        )?;
        let mut owner_covered =
            self.bind_call_receiver(ctx, owner, (target, &params), receiver, &mut bindings)?;
        apply_defaults(
            ctx,
            &own,
            &self.removed_params(target, bindings.reduced),
            &mut bindings,
        )?;
        let receiver_pattern = self.receiver_pattern(ctx, owner, target)?;
        if bindings.self_instance.is_none()
            && let Some(covered) = self.name_receiver(ctx, receiver_pattern, &own, &mut bindings)?
        {
            owner_covered = covered;
        }
        let mut arguments = if bindings.self_instance.is_none() {
            self.uninstanced_owner_arguments(ctx, receiver, &bindings, target)?
        } else {
            Vec::new()
        };
        arguments.extend(self.own_arguments(ctx, &own.past(owner_covered), &bindings, target)?);
        arguments.extend(self.mutability_arguments(ctx, &params, &mut bindings, target)?);
        Ok((bindings, arguments))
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
        params: &DeclaredParams<'_>,
        instantiated: &[PayloadTyArg],
        bindings: &mut Bindings,
    ) -> Result<(), MonoError> {
        let failed =
            |error: String| self.error(Some(owner), format!("monomorphizing `{target}`: {error}"));
        for (param, argument) in params.aligned(instantiated) {
            match (param.decl, argument) {
                // A pack the caller forwarded whole (`show(*args)`) was
                // recorded as the caller's own pack, which substitution has
                // bound to its elements.
                (_, PayloadTyArg::Ty(pack))
                    if param.is_type_pack()
                        && let Some(elements) = pack_elements(ctx, *pack)
                        && !is_elaborated_parametric(ctx, *pack) =>
                {
                    bind_pack(ctx, &param.reference(), &elements, bindings);
                }
                (DeclExtra::Type { .. }, PayloadTyArg::Ty(ty))
                    if !is_elaborated_parametric(ctx, *ty) =>
                {
                    bind_type(ctx, &param.reference(), *ty, bindings).map_err(failed)?;
                }
                // A pack's visible parameter is its zero-sized `ParameterList`
                // or `TypeList`, whatever its list.
                (DeclExtra::Value { .. }, _) if param.pack_list(ctx).is_some() => {
                    bind_pack_value(ctx, param, bindings);
                }
                // A value pack's list is the list of values the checker
                // recorded, or the caller's own pack forwarded whole
                // (`total[*mask]()`), closed under the caller's bindings.
                (DeclExtra::Value { .. }, PayloadTyArg::Val(list))
                    if param.is_pack_list() && is_value_list(ctx, *list) =>
                {
                    if let Some(list) = self.closed_list(ctx, *list) {
                        bindings.values.insert(param.reference(), list);
                    }
                }
                // A value the checker solved from an argument's type (`dt`
                // from a `Scalar[dt]` parameter) binds here, as does an
                // expression the caller's bindings close (an applied local
                // constant); a deferred `mut=` no origin decides erases.
                (DeclExtra::Value { .. }, PayloadTyArg::Val(value))
                    if !param.is_variadic()
                        && !param.leaves_open(ctx, argument)
                        && !is_removed(ctx, argument) =>
                {
                    let Some(closed) = self.closed_value(ctx, *value) else {
                        continue;
                    };
                    let closed = declared_value(ctx, param, closed, bindings);
                    bind_value(ctx, &param.reference(), closed, bindings).map_err(failed)?;
                }
                // A type pack's solution is the element list the checker
                // recorded, bound whole.
                (_, PayloadTyArg::Val(list))
                    if param.is_type_pack()
                        && let Some(types) = known_types(ctx, *list, None) =>
                {
                    // The checker spells each element as the template
                    // application; the instance names its own symbol.
                    let elements = types
                        .iter()
                        .map(|ty| {
                            (!is_elaborated_parametric(ctx, *ty))
                                .then(|| close_type(ctx, *ty, bindings).ok())
                                .flatten()
                        })
                        .collect::<Option<Vec<_>>>();
                    if let Some(elements) = elements {
                        bind_pack(ctx, &param.reference(), &elements, bindings);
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
        if value.is_constant(ctx) {
            return Some(value);
        }
        closed_argument(ctx, value, &self.enclosing).ok()
    }

    /// The constant list a value pack's solution `list` is: itself, or what
    /// the enclosing instance closes it to, whole or each element of it alone
    /// (`(SIMDLength(1), SIMDLength(2))`, a construction freezing to its
    /// struct constant). `None` while an element stays open.
    fn closed_list(&self, ctx: &Context, list: ParamKey) -> Option<ParamKey> {
        if list.is_constant(ctx) {
            return (!holds_place(ctx, list))
                .then(|| elaborated_constant(ctx, list))
                .flatten();
        }
        let evaluated = |key: ParamKey| evaluator::evaluate(ctx, key, &self.enclosing).ok();
        let value = evaluated(list).or_else(|| {
            let closed = self.closed_value(ctx, list)?;
            let declared = dyn_cast::<ParamListType>(ctx, closed.ty(ctx))?.0;
            let elements = elements(ctx, closed, None)
                .ok()??
                .into_iter()
                .map(evaluated)
                .collect::<Option<Vec<_>>>()?;
            value_list(ctx, elements, declared).ok()
        })?;
        elaborated_constant(ctx, value)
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
    ) -> Result<Vec<PayloadTyArg>, MonoError> {
        let owner = dyn_cast::<StructType>(ctx, receiver)
            .filter(|_| {
                declared_struct(ctx, receiver).is_none() || is_string_literal(ctx, receiver)
            })
            .and_then(|applied| self.struct_catalog.params(ctx, &applied.symbol));
        owner.map_or_else(
            || Ok(Vec::new()),
            |generic| {
                let params = DeclaredParams::new(ctx, &generic).argument_view();
                self.own_arguments(ctx, &params, bindings, target)
            },
        )
    }

    /// Name the instance of the owner struct the receiver type `pattern`
    /// applies under `bindings`: how many of the leading parameters `own`, those
    /// a call of the member gives an argument, restate the struct's. `None`
    /// when `pattern` applies no struct to arguments.
    fn name_receiver(
        &self,
        ctx: &Context,
        pattern: TypeHandle,
        own: &DeclaredParams<'_>,
        bindings: &mut Bindings,
    ) -> Result<Option<usize>, MonoError> {
        let pattern = peeled(ctx, pattern);
        let Some(applied) = declared_struct(ctx, pattern).filter(|held| !held.args.is_empty())
        else {
            return Ok(None);
        };
        let template = nominal_template(&applied.symbol);
        let concrete = close_type(ctx, pattern, bindings)?;
        bindings.self_instance = Some((template.to_string(), concrete));
        Ok(self.struct_catalog.params(ctx, template).map(|generic| {
            DeclaredParams::new(ctx, &generic)
                .argument_view()
                .restated_by(own)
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
    /// Bind the receiver type of a call of `target`, which declares `params`,
    /// into `bindings`: the owning struct's
    /// parameters from its arguments, where the record left them unbound,
    /// the owner's concrete identity when the receiver is instance-named,
    /// and a trait member's `Self`. Returns how many of the leading
    /// argument binders restating the struct's the instance identity covers.
    fn bind_call_receiver(
        &self,
        ctx: &Context,
        owner: &str,
        (target, params): (&str, &DeclaredParams<'_>),
        actual_receiver: TypeHandle,
        bindings: &mut Bindings,
    ) -> Result<usize, MonoError> {
        let mut owner_covered = 0;
        if let Some(applied) = dyn_cast::<StructType>(ctx, actual_receiver)
            && let template = nominal_template(&applied.symbol)
            && let Some(generic) = self.struct_catalog.params(ctx, template)
        {
            let declared = DeclaredParams::new(ctx, &generic);
            bind_application(ctx, &declared, &applied.args, bindings).map_err(|e| {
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
                owner_covered = declared
                    .argument_view()
                    .restated_by(&params.argument_view());
            }
        }
        let pattern = self.receiver_pattern(ctx, owner, target)?;
        bind_trait_self(ctx, pattern, actual_receiver, bindings)
            .map_err(|e| self.error(Some(owner), format!("monomorphizing `{target}`: {e}")))?;
        Ok(owner_covered)
    }

    /// How many of the leading parameters `params` a callee declares restate
    /// the parameters of the struct a `receiver` of its names: a constructor's
    /// declaration restates its struct's list, a method's declares none of
    /// it.
    fn owner_declared_prefix(
        &self,
        ctx: &Context,
        params: &DeclaredParams<'_>,
        receiver: TypeHandle,
    ) -> usize {
        let owner = dyn_cast::<StructType>(ctx, receiver).and_then(|applied| {
            self.struct_catalog
                .params(ctx, nominal_template(&applied.symbol))
        });
        owner.map_or(0, |generic| {
            DeclaredParams::new(ctx, &generic).restated_by(params)
        })
    }

    /// The declared type of `target`'s receiver, an initializer's `out self`
    /// its result's.
    fn receiver_pattern(
        &self,
        ctx: &Context,
        owner: &str,
        target: &str,
    ) -> Result<TypeHandle, MonoError> {
        let missing = || {
            self.error(
                Some(owner),
                format!("method `{target}` lacks a receiver type"),
            )
        };
        let callee = self.struct_catalog.callee(ctx, target)?;
        let Callee {
            signature,
            operands,
            ..
        } = callee.ok_or_else(missing)?;
        if signature_returns_out_self(target, operands) {
            let returned = || Some(CalleeResults::of(ctx, *signature)?.returned);
            let result = operands.result.map(|result| result.ty);
            return result.or_else(returned).ok_or_else(missing);
        }
        let (_, input) = operands.slot(0).ok_or_else(missing)?;
        if is_abstract_self(ctx, input.ty) {
            self.owner_self_type(ctx, target)?.ok_or_else(missing)
        } else {
            Ok(input.ty)
        }
    }

    /// What `Self` is in the member `name`: its struct applied to the struct's
    /// own parameters, or the parameter `_Self` of its trait.
    fn owner_self_type(&self, ctx: &Context, name: &str) -> Result<Option<TypeHandle>, MonoError> {
        let Some((owner, _)) = split_method_symbol(name) else {
            return Ok(None);
        };
        if let Some(structure) = self.struct_catalog.op(owner) {
            return Ok(structure.self_type(ctx));
        }
        let Some(generator) = self.trait_params(ctx, name)? else {
            return Ok(None);
        };
        let own = DeclaredParams::new(ctx, &generator).own_arguments(ctx);
        Ok(match own.as_slice() {
            [PayloadTyArg::Ty(own)] => Some(*own),
            _ => None,
        })
    }

    /// The callee `target` of a call in `owner`.
    fn declared_callee(
        &self,
        ctx: &Context,
        owner: &str,
        target: &str,
    ) -> Result<&Callee, MonoError> {
        self.struct_catalog.callee(ctx, target)?.ok_or_else(|| {
            self.error(
                Some(owner),
                format!("callee `{target}` lacks declaration facts"),
            )
        })
    }
}

/// Whether the parameter `list` is a list of values: one whose elements are
/// known, or a parameter list still open.
fn is_value_list(ctx: &Context, list: ParamKey) -> bool {
    matches!(elements(ctx, list, None), Ok(Some(_)))
        || !list.is_constant(ctx) && isa::<ParamListType>(ctx, list.ty(ctx))
}
