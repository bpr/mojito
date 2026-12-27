//! Binding substitution over declarations, signatures, types, and their
//! arguments; and the closing of an op's lane-mask, field-index, and
//! variant-index attributes.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_checked::declaration::AssociatedLookupError;
use mojito_types::param_expr::ParamRef;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::LaneMask;
use mojito_types::types::TyKind;
use mojito_types::types::{AddressSpaceSlot, ArraySize, FieldIndex, FuncTy, VariantIndex};

/// What answers a `conforms_to` query at the instance a substitution
/// builds: whether the subject conforms to the named trait, or `None` for a
/// subject the instance leaves open.
pub(super) type ConformsAnswer<'a> = dyn Fn(&ParamExpr, &str) -> Option<bool> + 'a;

/// How a dispatched `copy()` reaches a receiver operand of type `ty` whose
/// copy is a value read: `Some(false)` for the value itself, `Some(true)`
/// for a receiver passed by address, as upstream's `read self` operand
/// `!lit.ref<Self>` ([`mojito_checked::declarations::addressed_receiver`]); `None` for
/// any other receiver.
pub(super) fn builtin_copy_receiver(ty: &Ty) -> Option<bool> {
    let addressed = mojito_checked::declarations::addressed_receiver(ty);
    let value = addressed.map_or(ty, |reference| &reference.referent);
    mojito_types::types::builtin_copy_is_value_read(value.kind()).then_some(addressed.is_some())
}

pub(super) fn substitute_declaration(
    ctx: &Context,
    decl: &mut FunctionDeclaration,
    bindings: &Bindings,
) -> Result<(), MonoError> {
    for ty in &mut decl.param_types {
        *ty = substitute_ty(ctx, ty, bindings)?;
    }
    // The receiver's `!lit.ref` is over `Self`, which its instance
    // stays: only its mutability and address space close.
    if let Some(reference) = &mut decl.receiver_ref {
        reference.mutability = substitute_reference_mutability(
            ctx,
            &reference.origin,
            &reference.mutability,
            bindings,
        );
        reference.address_space = substitute_address_space(ctx, &reference.address_space, bindings);
    }
    if let Some(ty) = &mut decl.variadic {
        *ty = substitute_ty(ctx, ty, bindings)?;
    }
    if let Some(ty) = &mut decl.kw_variadic {
        *ty = substitute_ty(ctx, ty, bindings)?;
    }
    decl.ret_ty = substitute_ty(ctx, &decl.ret_ty, bindings)?;
    if let Some(ty) = &mut decl.error_ty {
        *ty = substitute_ty(ctx, ty, bindings)?;
    }
    for default in decl.defaults.iter_mut().flatten() {
        if let CheckedConst::Construct {
            parameter,
            instantiated_args,
            ..
        } = default
        {
            if let Some(ty) = parameter {
                *ty = substitute_ty(ctx, ty, bindings)?;
            }
            for argument in instantiated_args {
                *argument = substitute_arg(ctx, argument, bindings)?;
            }
        }
    }
    Ok(())
}

/// A closed struct type's source declaration, with its own parameters bound
/// at the type's arguments.
pub(super) struct StructInstance<'b> {
    /// The source declaration's name, which a generic instance's symbol
    /// extends.
    pub(super) template: &'b str,
    pub(super) declaration: &'b StructDeclaration,
    /// The bindings a member type over the struct's own parameters
    /// substitutes under.
    pub(super) bindings: Bindings,
}

/// The source struct `ty` instantiates, read off the shapes `bindings`
/// carries. `None` where `ty` is no struct the source declares, or is a
/// `SIMD` application, whose associated and `comptime` members are still
/// the compiler's own rules (R1575); reflection and field projection read
/// [`declared_struct_instance`] instead.
pub(super) fn struct_instance<'b>(
    ctx: &Context,
    ty: &'b Ty,
    bindings: &'b Bindings,
) -> Result<Option<StructInstance<'b>>, MonoError> {
    if ty.is_simd() {
        return Ok(None);
    }
    declared_struct_instance(ctx, ty, bindings)
}

/// The source struct `ty` instantiates, `SIMD` included: a scalar's fields
/// are `SIMD`'s declared `_mlir_value`, as upstream's reflection reads
/// them. `None` where `ty` is no struct the source declares.
pub(super) fn declared_struct_instance<'b>(
    ctx: &Context,
    ty: &'b Ty,
    bindings: &'b Bindings,
) -> Result<Option<StructInstance<'b>>, MonoError> {
    let Some((struct_name, struct_args)) = mojito_types::types::nominal_parts(ty) else {
        return Ok(None);
    };
    let Some((template, declaration)) = [struct_name, nominal_template(struct_name)]
        .into_iter()
        .find_map(|name| Some((name, bindings.structs.declaration(name)?)))
    else {
        return Ok(None);
    };
    let mut instance = Bindings {
        structs: Rc::clone(&bindings.structs),
        self_instance: Some((template.to_string(), imported(ctx, ty)?)),
        applications: bindings.applications.clone(),
        exports: Rc::clone(&bindings.exports),
        ..Bindings::default()
    };
    let struct_args = imported_args(ctx, &struct_args)?;
    bind_application(ctx, declaration, &struct_args, &mut instance).map_err(|construct| {
        MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct,
        }
    })?;
    apply_defaults(ctx, &declaration.argument_view(), &[], &mut instance)?;
    Ok(Some(StructInstance {
        template,
        declaration,
        bindings: instance,
    }))
}

pub(super) fn substitute_ty(ctx: &Context, ty: &Ty, bindings: &Bindings) -> Result<Ty, MonoError> {
    let unsupported = |what: String| MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: what,
    };
    Ok(match ty.kind() {
        TyKind::Param { binder, .. } => match bindings.ty(ctx, binder) {
            Some(ty) => ty,
            None if bindings.removed.contains(binder) => {
                return Err(MonoError {
                    kind: MonoErrorKind::Instantiation,
                    function: None,
                    construct: removed_parameter_read(binder),
                });
            }
            None => {
                return Err(unsupported(format!(
                    "unresolved type parameter `{}`",
                    binder.name
                )));
            }
        },
        // A literal's symbolic value closes as the literal it names, kept
        // under its template name as every reader of its text expects; one
        // the bindings do not close stays as spelled, for the concreteness
        // check to name.
        kind if let Some(value) = kind
            .string_literal_value()
            .or_else(|| kind.numeric_literal_slot()) =>
        {
            closed_literal(ctx, ty, value, bindings)
        }
        // A pointer's provenance substitutes by its own arm below: its
        // origin binding is still the compiler's rule (R2501).
        struct_ty
            if let Some((name, original)) = struct_ty.as_non_simd_struct()
                && !struct_ty.is_pointer() =>
        {
            if original.is_empty() {
                // `Tuple` applied to no element is the empty tuple's
                // instance, not the template.
                if mojito_types::types::binds_pack_elementwise(name)
                    && bindings.structs.is_generic(name)
                {
                    return Ok(TyKind::Struct(
                        SymbolRef::new(instance_name(ctx, name, &[])?),
                        Vec::new(),
                    )
                    .into());
                }
                return Ok(TyKind::Struct(name.clone(), Vec::new()).into());
            }
            let slotted = closed_mutability_arguments(ctx, name, original, bindings);
            let original: &[TyArg] = &slotted;
            // An argument that names a parameter the instance removed is
            // erased whole, as upstream's generator spells `_REMOVED_ARG`;
            // a struct type argument erases its own arguments instead.
            let erased: Vec<TyArg>;
            let original = if original.iter().any(|arg| erases_whole(arg, bindings)) {
                erased = original
                    .iter()
                    .map(|arg| {
                        if erases_whole(arg, bindings) {
                            TyArg::value(CtValue::RemovedArg)
                        } else {
                            arg.clone()
                        }
                    })
                    .collect();
                &erased
            } else {
                original
            };
            // A spread of a bound pack is a whole argument list: element by
            // element for `Tuple` and `TString`, one bound list for any other
            // struct, as `expand_pack_spread` spells it. A spread of a list
            // computed from packs is that list's elements under the
            // instance's bindings. The list sits beside its visible binder's
            // zero-sized `TypeList`, which an elementwise spelling drops.
            let args = substituted_struct_arguments(ctx, name, original, bindings)?;
            // A literal type argument (`Tuple[IntLiteral, String]`, the type
            // of `(1, "a")`) names the instance its materialized form names.
            let args: Vec<TyArg> = args
                .into_iter()
                .map(|argument| match argument {
                    TyArg::Ty(ty) => TyArg::Ty(mojito_types::types::default_literal(&ty)),
                    other => other,
                })
                .collect();
            // Every concrete application of a generic template takes its
            // instance symbol, so distinct instantiations get distinct output
            // declarations. Checker-specialized structs (empty `param_decls`)
            // and already-renamed instances keep their names; symbolic
            // applications stay for a later substitution or a contextual
            // rejection. A `Pointer` application keeps its name, so it
            // folds to the compiler's pointer type.
            let keys = args
                .iter()
                .filter_map(|arg| match arg {
                    TyArg::Ty(ty) => Some(Some(InstanceArg::Ty(ty.clone()))),
                    TyArg::Origin(..) => None,
                    value @ TyArg::Val(_) => Some(
                        imported_args(ctx, std::slice::from_ref(value))
                            .ok()
                            .and_then(|imported| argument_binding(ctx, imported.first()?))
                            .and_then(|binding| bindings.exported_value(ctx, binding))
                            .map(InstanceArg::Value),
                    ),
                })
                .collect::<Option<Vec<_>>>();
            let concrete_name = match keys {
                Some(keys)
                    if !args.iter().any(arg_has_symbolic)
                        && name != LangItem::Simd.linked()
                        && name != LangItem::Pointer.linked()
                        && nominal_template(name) == name
                        && bindings.structs.is_generic(name) =>
                {
                    SymbolRef::new(instance_name(ctx, name, &keys)?)
                }
                _ => name.clone(),
            };
            ty.reusing(TyKind::Struct(concrete_name, args))
        }
        TyKind::Tuple(v) => TyKind::Tuple(sub_spread_types(ctx, v, bindings)?).into(),
        // A symbolic size the bindings close becomes the known slot; one
        // they do not close stays as spelled, for the concreteness check.
        TyKind::PopArray { size, element } => TyKind::PopArray {
            size: match size {
                ArraySize::Expr(expr) => match eval_ct(ctx, expr, bindings) {
                    Ok(CtValue::Index(known)) if known >= 0 => ArraySize::Known(known as u64),
                    _ => size.clone(),
                },
                ArraySize::Known(_) => size.clone(),
            },
            element: substitute_ty(ctx, element, bindings)?,
        }
        .into(),
        TyKind::RuntimePack(v) => TyKind::RuntimePack(sub_spread_types(ctx, v, bindings)?).into(),
        TyKind::Variant(v) => TyKind::Variant(sub_spread_types(ctx, v, bindings)?).into(),
        TyKind::Overload(v) => TyKind::Overload(sub_types(ctx, v, bindings)?).into(),
        TyKind::ComptimeList(v) => TyKind::ComptimeList(substitute_ty(ctx, v, bindings)?).into(),
        TyKind::ParamList(v) => TyKind::ParamList(substitute_ty(ctx, v, bindings)?).into(),
        // A collector over a bound type pack is the tuple of its elements.
        TyKind::VariadicPack(v)
            if let Some(TyKind::Param { binder, .. }) =
                (mojito_types::types::pack_spread(std::slice::from_ref(v))).map(Ty::kind)
                && let Some(elements) = bindings.runtime_elements(ctx, binder) =>
        {
            TyKind::Tuple(sub_types(ctx, &elements, bindings)?).into()
        }
        TyKind::VariadicPack(v) => TyKind::VariadicPack(substitute_ty(ctx, v, bindings)?).into(),
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&mojito_types::origin::RefTy {
                referent: substitute_ty(ctx, &reference.referent, bindings)?,
                address_space: substitute_address_space(ctx, &reference.address_space, bindings),
                mutability: substitute_mutability(
                    ctx,
                    &reference.origin,
                    &reference.mutability,
                    bindings,
                ),
                ..reference
            })
        }
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(
            substitute_ty(ctx, element, bindings)?,
            substitute_address_space(ctx, address_space, bindings),
        ),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = substitute_ty(ctx, &reference.referent, bindings)?;
            reference.address_space =
                substitute_address_space(ctx, &reference.address_space, bindings);
            reference.mutability = substitute_reference_mutability(
                ctx,
                &reference.origin,
                &reference.mutability,
                bindings,
            );
            Ty::lit_ref(reference)
        }
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => TyKind::LitRefPack {
            elements: sub_spread_types(ctx, elements, bindings)?,
            origin: origin.clone(),
            mutability: substitute_reference_mutability(ctx, origin, mutability, bindings),
        }
        .into(),
        // A pack bound to a list computed from packs (a call's
        // concatenation) is the pack of its elements once they close, as a
        // pack parameter's binding is.
        TyKind::Dependent(_) if let Some(list) = mojito_types::types::list_spread(ty) => {
            concatenated_pack(ctx, list, bindings)?
        }
        TyKind::Dependent(dependent) => {
            let Some((elements, index)) = dependent.selection() else {
                // An element of a pack that is still a parameter (`Ts[i]`)
                // closes once the pack and the index are bound.
                let closed = mojito_types::types::replace_parameters(
                    &ParamContext::detached(),
                    ty,
                    &ct_bindings(ctx, bindings),
                    0,
                )
                .map_err(|error| unsupported(error.to_string()))?;
                if !matches!(closed.kind(), TyKind::Dependent(_)) {
                    return substitute_ty(ctx, &closed, bindings);
                }
                // An element of a reflected field-type list
                // (`reflect[T].field_types()[i]`) closes once the instance
                // answers the query.
                return match eval_ct(ctx, dependent.expr(), bindings) {
                    Ok(CtValue::Type(element)) => substitute_ty(ctx, &element, bindings),
                    _ => Err(unsupported(format!(
                        "dependent type `{ty}` has no concrete declaration fact"
                    ))),
                };
            };
            let value = eval_ct(ctx, index, bindings)?;
            let index = match value {
                CtValue::Int(v) | CtValue::Index(v) => usize::try_from(v).ok(),
                CtValue::UInt(v) => usize::try_from(v).ok(),
                _ => None,
            }
            .ok_or_else(|| {
                unsupported("dependent type index is not a non-negative integer".to_string())
            })?;
            substitute_ty(
                ctx,
                elements.get(index).ok_or_else(|| {
                    unsupported(format!("dependent type index {index} is out of range"))
                })?,
                bindings,
            )?
        }
        TyKind::Assoc { base, name, args } => {
            declared_associated_type(ctx, base, name, args, bindings)?.ok_or_else(|| {
                unsupported(format!(
                    "associated type `{ty}` has no concrete declaration fact"
                ))
            })?
        }
        // A generic callable remains as a transient storage type until its
        // statically named producer and dependent call sites are rewritten.
        // A generator over origin binders alone is a runtime closure's type,
        // and its origins erase: the instance holds its signature.
        TyKind::GenericFunc(generic) if generic.binds_only_origins() => substitute_ty(
            ctx,
            &TyKind::Func(Box::new(generic.func.clone())).into(),
            bindings,
        )?,
        TyKind::GenericFunc(_) => ty.clone(),
        TyKind::SelfType | TyKind::Infer => {
            return Err(unsupported(format!("unresolved type `{ty}`")));
        }
        TyKind::Func(func) => {
            TyKind::Func(Box::new(substituted_signature(ctx, func, bindings)?)).into()
        }
        // A symbolic lane or width the bindings close — a layout application
        // the instance's oracle answers — becomes the known slot; one they do
        // not close stays as spelled, for the concreteness check to name.
        kind if let Some((dtype, width)) = kind.as_simd() => Ty::simd(
            match &dtype {
                SimdDtype::Expr(expr) => match eval_ct(ctx, expr, bindings) {
                    Ok(value) if let Some(known) = mojito_types::types::dtype_of_value(&value) => {
                        SimdDtype::Known(known)
                    }
                    _ => dtype,
                },
                SimdDtype::Known(_) => dtype,
            },
            match width {
                SimdWidth::Expr(_) => match width
                    .lanes(&ParamContext::detached())
                    .map(|lanes| eval_ct(ctx, &lanes, bindings))
                {
                    Ok(Ok(CtValue::Int(known))) => SimdWidth::Known(known),
                    _ => width,
                },
                SimdWidth::Known(_) => width,
            },
        ),
        // A vector's storage closes as the vector it stores.
        TyKind::KgenSimd { dtype, width } => {
            let vector = substitute_ty(ctx, &Ty::simd(dtype.clone(), width.clone()), bindings)?;

            mojito_types::types::simd_storage(&vector).unwrap_or(vector)
        }
        // A vector of addresses closes its width as an `int` vector would.
        TyKind::KgenAddressSimd { width } => {
            let vector = substitute_ty(
                ctx,
                &Ty::simd(SimdDtype::Known(mojito_ast::ast::Dtype::Int), width.clone()),
                bindings,
            )?;
            match vector.kind().as_simd() {
                Some((_, width)) => TyKind::KgenAddressSimd { width }.into(),
                None => vector,
            }
        }
        _ => ty.clone(),
    })
}

/// [`sub_types`] over an element list that may be one spread of a bound
/// pack (`__RuntimeTuple[*Self.Ts]`): the spread is the pack's elements, as
/// `expand_pack_spread` spells it.
/// The literal type `ty` (`StringLiteral[v]`, `IntLiteral[v]`,
/// `FloatLiteral[v]`) at its `value` closed under `bindings`, through the
/// [`Ty::new`] bridge; `ty` itself while the value stays symbolic.
fn closed_literal(ctx: &Context, ty: &Ty, value: &TyArg, bindings: &Bindings) -> Ty {
    let Some(expr) = value.as_residual() else {
        return ty.clone();
    };
    eval_ct(ctx, expr, bindings)
        .ok()
        .and_then(|closed| {
            let (name, _) = mojito_types::types::nominal_parts(ty)?;
            let closed = Ty::new(TyKind::Struct(
                SymbolRef::new(name),
                vec![TyArg::value(closed)],
            ));
            (closed.is_string_literal() || closed.is_numeric_literal()).then_some(closed)
        })
        .unwrap_or_else(|| ty.clone())
}

/// The arguments `original` of the struct `name` under `bindings`.
fn substituted_struct_arguments(
    ctx: &Context,
    name: &str,
    original: &[TyArg],
    bindings: &Bindings,
) -> Result<Vec<TyArg>, MonoError> {
    let unsupported = |what: String| MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: what,
    };
    let elementwise = mojito_types::types::binds_pack_elementwise(name);
    let spread_arguments = |argument: &TyArg| -> Result<Option<Vec<TyArg>>, MonoError> {
        let TyArg::Ty(ty) = argument else {
            return Ok(None);
        };
        if let Some(TyKind::Param { binder, .. }) =
            mojito_types::types::pack_spread(std::slice::from_ref(ty)).map(Ty::kind)
        {
            let Some(elements) = bindings.runtime_elements(ctx, binder) else {
                return Ok(None);
            };
            let elements = sub_types(ctx, &elements, bindings)?;
            return Ok(Some(if elementwise {
                elements.into_iter().map(TyArg::Ty).collect()
            } else {
                vec![TyArg::type_list(elements)]
            }));
        }
        let Some(list) = mojito_types::types::list_spread(ty) else {
            return Ok(None);
        };
        let closed = ParamContext::detached()
            .replace(list, &ct_bindings(ctx, bindings))
            .and_then(|list| mojito_types::types::spread_arguments(name, &list))
            .map_err(|error| unsupported(error.to_string()))?;
        if mojito_types::types::list_spread_argument(&closed).is_some() {
            return Err(unsupported(format!(
                "spread list `{list}` has no concrete elements"
            )));
        }
        closed
            .iter()
            .map(|arg| substitute_arg(ctx, arg, bindings))
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    };
    let mut args = Vec::with_capacity(original.len());
    for argument in original {
        match spread_arguments(argument)? {
            Some(spread) => args.extend(spread),
            None if elementwise && argument.is_pack_value() => {}
            None => args.push(substitute_arg(ctx, argument, bindings)?),
        }
    }
    Ok(args)
}

fn sub_spread_types(
    ctx: &Context,
    types: &[Ty],
    bindings: &Bindings,
) -> Result<Vec<Ty>, MonoError> {
    if let Some(TyKind::Param { binder, .. }) =
        mojito_types::types::pack_spread(types).map(Ty::kind)
        && let Some(elements) = bindings.runtime_elements(ctx, binder)
    {
        return sub_types(ctx, &elements, bindings);
    }
    // A spread of a computed list (`variadic_ptr_map` of a pack) is its
    // elements once the bindings close it.
    if let [spread] = types
        && let Some(list) = mojito_types::types::list_spread(spread)
    {
        let elements = ParamContext::detached()
            .replace(list, &ct_bindings(ctx, bindings))
            .and_then(|list| mojito_types::types::list_spread_elements(&list))
            .map_err(|error| MonoError {
                kind: MonoErrorKind::Unsupported,
                function: None,
                construct: error.to_string(),
            })?;
        return sub_types(ctx, &elements, bindings);
    }
    sub_types(ctx, types, bindings)
}

pub(super) fn substitute_arg(
    ctx: &Context,
    arg: &TyArg,
    bindings: &Bindings,
) -> Result<TyArg, MonoError> {
    Ok(match arg {
        TyArg::Ty(ty) => TyArg::Ty(substitute_ty(ctx, ty, bindings)?),
        // A pack bound as one list of types, open or not, closes type by
        // type, each materialized as an elementwise argument is.
        value @ TyArg::Val(_) if let Some(types) = value.type_list_elements() => TyArg::type_list(
            types
                .iter()
                .map(|ty| {
                    substitute_ty(ctx, ty, bindings).map(|ty| mojito_types::types::default_literal(&ty))
                })
                .collect::<Result<_, _>>()?,
        ),
        // A residual closes under the mono environment, to its constant or
        // to the application it keys the instance by unevaluated, or it is
        // the contextual unsupported boundary; nothing symbolic reaches
        // lowering.
        // A type node closes as a type argument does.
        value @ TyArg::Val(_)
            if value.as_residual().is_some()
                && let Some(ty) = value.as_type_value() =>
        {
            TyArg::value(CtValue::Type(substitute_ty(ctx, ty, bindings)?))
        }
        // A `Bool` binder's read the instance leaves unbound (an origin's
        // `mut=` binder its key erases) stays the read, as the unbound
        // origin beside it does.
        value @ TyArg::Val(_)
            if let Some(binder) = value.as_decl_ref()
                && !bindings.values.contains_key(binder)
                && value
                    .as_expr()
                    .is_some_and(|read| matches!(read.meta(), mojito_types::param_expr::MetaTy::Value(ty) if ty.kind().is_bool())) =>
        {
            value.clone()
        }
        value @ TyArg::Val(_) if let Some(expr) = value.as_residual() => {
            TyArg::expr(closed_expr(ctx, expr, bindings)?)
        }
        // A specialization's arguments close under the instance too
        // (`twice[k]`).
        value @ TyArg::Val(_) if let Some(CtValue::FuncSymbol(function)) = value.as_value() => {
            TyArg::value(CtValue::FuncSymbol(substitute_func_ref(ctx,
                function, bindings,
            )?))
        }
        value @ TyArg::Val(_) => value.clone(),
        // A template's origin is its own binder or a place its body owns:
        // upstream keeps an instance's origin parameters unspecialized, and
        // the bindings carry none ([`Bindings::erase_origins`]). Only a
        // cast's mutability, a value, closes.
        TyArg::Origin(origin, kind) => TyArg::Origin(closed_cast_origin(ctx, origin, bindings)?, *kind),
    })
}

/// A function reference with its applied arguments under `bindings`: a
/// specialization over a binder (`twice[k]`) closes under the instance.
pub(super) fn substitute_func_ref(
    ctx: &Context,
    function: &mojito_types::ct::FuncSymbolRef,
    bindings: &Bindings,
) -> Result<mojito_types::ct::FuncSymbolRef, MonoError> {
    Ok(mojito_types::ct::FuncSymbolRef {
        symbol: function.symbol.clone(),
        arguments: function
            .arguments
            .iter()
            .map(|argument| substitute_arg(ctx, argument, bindings))
            .collect::<Result<_, _>>()?,
    })
}

/// A `!lit.ref`'s mutability under `bindings`, beside its `origin`: a
/// binder's symbolic one closed at the value the instance binds the binder
/// to, and immutable over an origin that is (an immutable untracked or the
/// static one), which no binder's value makes writable.
fn substitute_reference_mutability(
    ctx: &Context,
    origin: &mojito_types::origin::Origin,
    mutability: &mojito_types::origin::Mutability,
    bindings: &Bindings,
) -> mojito_types::origin::Mutability {
    if origin.static_mutability() == Some(false) {
        return mojito_types::origin::Mutability::Immutable;
    }
    mutability.replaced(|read| bindings.value(ctx, read.as_decl_ref()?))
}

/// A pointer's mutability under `bindings`, beside its `origin`: the one
/// an origin that alone decides it gives (an untracked or static one), else
/// a binder's symbolic one closed at the value the instance binds the
/// binder to, as the struct's `mut` argument closes, and one the instance
/// leaves unbound stays the binder's, as the origin beside it does.
fn substitute_mutability(
    ctx: &Context,
    origin: &mojito_types::origin::Origin,
    mutability: &mojito_types::origin::Mutability,
    bindings: &Bindings,
) -> mojito_types::origin::Mutability {
    origin.static_mutability().map_or_else(
        || mutability.replaced(|read| bindings.value(ctx, read.as_decl_ref()?)),
        mojito_types::origin::Mutability::of,
    )
}

/// A struct field's type under `bindings`. A pointer field whose pointee
/// names a parameter the instance removed, or erases an argument
/// (`Optional[Entry[_REMOVED_ARG]]`), points to `None`, as `LowerLIT`
/// lowers a pointer field's pointee: the instance's layout holds its
/// address alone, and no layout of the pointee is needed.
pub(super) fn substitute_field(
    ctx: &Context,
    ty: &Ty,
    bindings: &Bindings,
) -> Result<Ty, MonoError> {
    let to_none = |reference| {
        Ty::pointer_from_lit_ref(&mojito_types::origin::RefTy {
            referent: Ty::none(),
            ..reference
        })
    };
    let Some(reference) = ty.kind().pointer_lit_ref() else {
        return substitute_ty(ctx, ty, bindings);
    };
    if bindings
        .removed
        .iter()
        .any(|binder| mojito_types::types::names_binder(&reference.referent, binder))
    {
        return substitute_ty(ctx, &to_none(reference), bindings);
    }
    let substituted = substitute_ty(ctx, ty, bindings)?;
    match substituted.kind().pointer_lit_ref() {
        Some(reference) if mojito_types::types::erases_an_argument(&reference.referent) => {
            Ok(to_none(reference))
        }
        _ => Ok(substituted),
    }
}

pub(super) fn sub_types(
    ctx: &Context,
    types: &[Ty],
    bindings: &Bindings,
) -> Result<Vec<Ty>, MonoError> {
    types
        .iter()
        .map(|ty| substitute_ty(ctx, ty, bindings))
        .collect()
}

/// The explicit failure of a read of a parameter an erased struct instance
/// does not bind: its layout or a member's body needs an argument the
/// instance's generator removed.
pub(super) fn removed_parameter_read(binder: &ParamRef) -> String {
    format!(
        "parameter `{}` is read, but an instance that removed it erased its \
         struct argument (`_REMOVED_ARG`)",
        binder.name
    )
}

/// A callable `ref` contract at the instance's bindings: its address
/// space closes as a pointer's does.
fn substitute_ref_sig(
    ctx: &Context,
    sig: &mojito_types::origin::RefSig,
    bindings: &Bindings,
) -> mojito_types::origin::RefSig {
    mojito_types::origin::RefSig {
        address_space: substitute_address_space(ctx, &sig.address_space, bindings),
        ..sig.clone()
    }
}

/// A pointer's address-space slot at the instance's bindings: a binder
/// slot closes to the space its bound `AddressSpace` value is.
fn substitute_address_space(
    ctx: &Context,
    slot: &AddressSpaceSlot,
    bindings: &Bindings,
) -> AddressSpaceSlot {
    slot.expr()
        .and_then(|expr| eval_ct(ctx, expr, bindings).ok())
        .and_then(|value| AddressSpaceSlot::of_argument(&TyArg::value(value)))
        .unwrap_or_else(|| slot.clone())
}

/// `original`, an application of the struct `name`, with each origin's
/// `mut=` argument closed for the instance it keys: a slot naming a binder
/// the generator removed erases, one its origin decides is that origin's
/// mutability, one over a binder the instance binds (a member's `Self`, or
/// a declaration's own `mut=` binder beside an origin it erased) takes the
/// bound value, and one no binder decides (an unbound origin's) erases
/// ([`StructCatalog::closed_mutability`]).
fn closed_mutability_arguments(
    ctx: &Context,
    name: &str,
    original: &[TyArg],
    bindings: &Bindings,
) -> Vec<TyArg> {
    bindings
        .structs
        .closed_mutability(name, original, |argument, origin| {
            let removed = argument
                .as_decl_ref()
                .is_some_and(|binder| bindings.removed.contains(binder))
                || (argument.as_residual().is_some() && erases_whole(argument, bindings));
            if removed {
                return Some(TyArg::value(CtValue::RemovedArg));
            }
            if let Some(mutable) = origin.and_then(mojito_types::origin::Origin::static_mutability)
            {
                return Some(TyArg::value(CtValue::Bool(mutable)));
            }
            match (argument.as_decl_ref(), argument.as_residual()) {
                // A raw `x_is_mut`'s binding fills the `Bool` slot as the
                // `Bool` it creates.
                (Some(binder), Some(read)) => bindings.value(ctx, binder).map(|binding| {
                    TyArg::expr(
                        ParamContext::detached()
                            .bool_at(&binding, read.meta())
                            .unwrap_or(binding),
                    )
                }),
                (_, Some(expr)) => closed_expr(ctx, expr, bindings).ok().map(TyArg::expr),
                _ => None,
            }
        })
        .into_owned()
}

/// Whether the struct argument `arg` names a parameter the instance
/// removed ([`Bindings::removed`]) other than inside a struct type it
/// holds, whose own arguments erase where they name one.
fn erases_whole(arg: &TyArg, bindings: &Bindings) -> bool {
    fn names_outside_structs(ty: &Ty, removed: &[ParamRef]) -> bool {
        match ty.kind() {
            pointer if let Some((element, _)) = pointer.pointer_layout() => {
                names_outside_structs(element, removed)
            }
            struct_ty if let Some(_) = struct_ty.as_non_simd_struct() => false,
            TyKind::KgenPointer { element, .. }
            | TyKind::Ref(mojito_types::origin::RefTy {
                referent: element, ..
            })
            | TyKind::PopArray { element, .. } => names_outside_structs(element, removed),
            TyKind::Tuple(elements)
            | TyKind::RuntimePack(elements)
            | TyKind::Variant(elements)
            | TyKind::LitRefPack { elements, .. } => elements
                .iter()
                .any(|element| names_outside_structs(element, removed)),
            _ => removed
                .iter()
                .any(|binder| mojito_types::types::names_binder(ty, binder)),
        }
    }
    if bindings.removed.is_empty() {
        return false;
    }
    match arg {
        TyArg::Ty(ty) => names_outside_structs(ty, &bindings.removed),
        // A pack bound as one list of types (`VariadicPack`'s) is never
        // erased whole: each type substitutes as a tuple's element does.
        value
            if value
                .type_list_elements()
                .is_some_and(|types| !types.is_empty()) =>
        {
            false
        }
        TyArg::Val(_) => {
            let holder = TyKind::Struct(SymbolRef::new(String::new()), vec![arg.clone()]).into();
            bindings
                .removed
                .iter()
                .any(|binder| mojito_types::types::names_binder(&holder, binder))
        }
        TyArg::Origin(..) => false,
    }
}

/// `ty` with each `conforms_to` query it holds answered by `conforms`, as
/// a substitution answers them before it substitutes the type.
pub(super) fn answer_type_conformances(
    ty: &Ty,
    conforms: &ConformsAnswer<'_>,
) -> Result<Ty, MonoError> {
    if ty.is_closed() {
        return Ok(ty.clone());
    }
    ParamContext::detached()
        .answer_type_conformances(ty, &mut |subject, trait_name| conforms(subject, trait_name))
        .map_err(|error| unsupported_param(&error))
}

/// `arg` with each `conforms_to` query its expression holds answered by
/// `conforms`, as a substitution answers them before it substitutes the
/// argument.
pub(super) fn answer_arg_conformances(
    arg: &TyArg,
    conforms: &ConformsAnswer<'_>,
) -> Result<TyArg, MonoError> {
    let Some(expr) = arg.as_residual() else {
        return Ok(arg.clone());
    };
    ParamContext::detached()
        .answer_conformances(expr, &mut |subject, trait_name| {
            conforms(subject, trait_name)
        })
        .map(TyArg::expr)
        .map_err(|error| unsupported_param(&error))
}

/// The failure of an initializer witness call of `witness` an instance
/// left unfolded ([`Specializer::unconstructed`]).
pub(super) fn unconstructed_error(witness: &mojito_dialect::value::GetWitness) -> MonoError {
    let verb = if witness.requirement.as_str()
        == mojito_checked::declaration::TraitDeclaration::copy_initializer().dispatch
    {
        "copying through"
    } else {
        "constructing"
    };
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: format!(
            "{verb} `{}` through the `{}` initializer without a concrete binding",
            witness.ty, witness.trait_name
        ),
    }
}

/// Close a template's lane-mask attribute to its constant once the
/// instance binds it; one the bindings leave open stays.
pub(super) fn close_lane_mask(ctx: &Context, mask: &mut LaneMask, bindings: &Bindings) {
    if let LaneMask::Attribute(value) = mask
        && let Some(constant) = eval_ct(ctx, value, bindings)
            .ok()
            .and_then(|constant| ParamContext::detached().constant(constant).ok())
    {
        *value = constant;
    }
}

/// Close a template's `kgen.struct.gep` index once the instance binds it,
/// as upstream's elaborator folds the parameter attribute. An index the
/// bindings leave open stays for the concreteness check to name, and one
/// out of the struct's range for the verifier.
pub(super) fn close_field_index(ctx: &Context, index: &mut FieldIndex, bindings: &Bindings) {
    if let FieldIndex::Expr(expr) = &*index
        && let Some(position) = eval_ct(ctx, expr, bindings)
            .ok()
            .and_then(|value| mojito_types::param_expr::fold::integer_value(&value))
            .and_then(|value| value.to_u64())
            .and_then(|value| usize::try_from(value).ok())
    {
        *index = FieldIndex::Known(position);
    }
}

/// Close a template's `_get_type_index[T, *Ts]()` once the instance binds
/// the pack and `T`, or an `enum` storage's case index (`id` in
/// `_unsafe_get_union_payload[id]`) once it binds the index. A `T` the pack
/// lacks fails the instance, as upstream's `Variant._check[T]()` does; an
/// index the bindings leave open stays for the concreteness check to name.
pub(super) fn close_variant_index(
    ctx: &Context,
    index: &mut VariantIndex,
    bindings: &Bindings,
) -> Result<(), MonoError> {
    let VariantIndex::Expr(expr) = &*index else {
        return Ok(());
    };
    let ParamKind::PackQuery {
        pack,
        query: PackQuery::IndexOf(element),
    } = expr.kind()
    else {
        if let Ok(value) = eval_ct(ctx, expr, bindings)
            && let Some(case) = mojito_types::param_expr::fold::integer_value(&value)
                .and_then(|case| case.to_u64())
                .and_then(|case| usize::try_from(case).ok())
        {
            *index = VariantIndex::Known(case);
        }
        return Ok(());
    };
    // The pack is its binder, bound to the instance's runtime pack, or the
    // list of types a substitution above bound it to.
    let alternatives = match pack.kind() {
        ParamKind::DeclRef(binder) => match bindings.runtime_elements(ctx, binder) {
            Some(alternatives) => alternatives,
            None => return Ok(()),
        },
        ParamKind::Constant(CtValue::Tuple(elements)) => {
            let Some(types) = elements
                .iter()
                .map(|element| match element {
                    CtValue::Type(ty) => Some(ty.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
            else {
                return Ok(());
            };
            types
        }
        _ => return Ok(()),
    };
    let alternatives = sub_types(ctx, &alternatives, bindings)?;
    let selected = match element.kind() {
        ParamKind::TypeShape(ty) => substitute_ty(ctx, ty, bindings)?,
        ParamKind::Constant(CtValue::Type(ty)) => ty.clone(),
        _ => return Ok(()),
    };
    if is_symbolic(&selected) || alternatives.iter().any(is_symbolic) {
        return Ok(());
    }
    let wanted = imported(ctx, &selected)?;
    let mut handles = alternatives
        .iter()
        .map(|alternative| imported(ctx, alternative))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter();
    *index = VariantIndex::Known(
        handles
            .position(|alternative| ty_equal_modulo_origins(ctx, alternative, wanted))
            .ok_or_else(|| MonoError {
                kind: MonoErrorKind::Instantiation,
                function: None,
                construct: format!(
                    "constraint failed: Type does not exist in Variant. ('{selected}' is not \
                     one of {})",
                    TyKind::Variant(alternatives.clone())
                ),
            })?,
    );
    Ok(())
}

/// The associated type `name` of the instance `base` resolves to: the
/// member its struct's declaration finds
/// ([`StructDeclaration::associated_member`]), the struct's own origins
/// and the member's bound there, under the instance's bindings and, for a
/// parameterized member (`C.IteratorType[o]`), the application's
/// arguments, its type and value parameters', a deferred `mut=` binder's
/// read deferred in each struct slot it fills. `None` where `base` is no
/// struct that declares the member.
///
/// [`StructDeclaration::associated_member`]: mojito_checked::declaration::StructDeclaration::associated_member
fn declared_associated_type(
    ctx: &Context,
    base: &Ty,
    name: &str,
    args: &[TyArg],
    bindings: &Bindings,
) -> Result<Option<Ty>, MonoError> {
    let base = substitute_ty(ctx, base, bindings)?;
    let instance_ty = peel_refs(&base);
    let Some(instance) = struct_instance(ctx, instance_ty, bindings)? else {
        return Ok(None);
    };
    let arguments =
        mojito_types::types::nominal_parts(instance_ty).map_or_default(|(_, arguments)| arguments);
    let args = args
        .iter()
        .map(|arg| substitute_arg(ctx, arg, bindings))
        .collect::<Result<Vec<_>, _>>()?;
    let member = match instance
        .declaration
        .associated_member(&arguments, name, &args)
    {
        None => return Ok(None),
        Some(Ok(member)) => member,
        Some(Err(AssociatedLookupError::Mismatch)) => {
            return Err(MonoError {
                kind: MonoErrorKind::Unsupported,
                function: None,
                construct: format!(
                    "associated type `{base}.{name}`: an argument's kind is not its parameter's"
                ),
            });
        }
    };
    let mut member_bindings = instance.bindings;
    for (binder, ty) in member.types {
        member_bindings.types.insert(binder, imported(ctx, &ty)?);
    }
    // A binder the application leaves undecided leaves each `mut=` slot
    // reading it undecided too, its own binder's reference.
    let mut open = Vec::new();
    for (binder, argument) in member.values {
        if argument.leaves_open(&binder.id) {
            open.push(binder.id);
        } else if let Some(binding) = elaborated_argument(ctx, imported_param(ctx, &argument)?) {
            member_bindings.values.insert(binder, binding);
        }
    }
    let decls_of = |name: &str| {
        bindings
            .structs
            .declaration(name)
            .or_else(|| bindings.structs.declaration(nominal_template(name)))
            .map(|declaration| declaration.param_decls.as_slice())
    };
    let template = mojito_types::types::defer_mutability_reads(&member.template, &open, &decls_of);
    substitute_ty(ctx, &template, &member_bindings).map(Some)
}

/// The element type and length of an `Array` instance, a mono-named one
/// included.
pub(super) fn array_instance_parts(ty: &Ty) -> Option<(&Ty, i64)> {
    let (name, arguments) = ty.kind().as_non_simd_struct()?;
    if nominal_template(name) != LangItem::Array.linked() {
        return None;
    }
    match arguments.as_slice() {
        [TyArg::Ty(element), length] if let Some(CtValue::Int(length)) = length.as_value() => {
            Some((element, *length))
        }
        _ => None,
    }
}

/// A parameter expression error a substitution meets as the contextual
/// unsupported boundary.
pub(super) fn unsupported_param(error: &mojito_types::param_expr::ParamError) -> MonoError {
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: error.to_string(),
    }
}

/// The pack of the elements a computed list (a call's concatenation) closes
/// to under `bindings`.
fn concatenated_pack(
    ctx: &Context,
    list: &ParamExpr,
    bindings: &Bindings,
) -> Result<Ty, MonoError> {
    let elements = ParamContext::detached()
        .replace(list, &ct_bindings(ctx, bindings))
        .and_then(|list| mojito_types::types::list_spread_elements(&list))
        .map_err(|error| unsupported_param(&error))?;
    if elements
        .iter()
        .any(|element| mojito_types::types::list_spread(element).is_some())
    {
        return Err(MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: format!("spread list `{list}` has no concrete elements"),
        });
    }
    Ok(TyKind::RuntimePack(sub_types(ctx, &elements, bindings)?).into())
}

/// `func` at the instance `bindings` names, its origins as they are.
fn substituted_signature(
    ctx: &Context,
    func: &FuncTy,
    bindings: &Bindings,
) -> Result<FuncTy, MonoError> {
    let FuncTy {
        environment,
        params,
        names,
        ret,
        required,
        variadic,
        variadic_convention,
        kw_variadic,
        positional_only,
        keyword_only,
        raises,
        error,
        conventions,
        ref_params,
        ref_return,
        transfers,
        defaults,
    } = func;
    Ok(FuncTy {
        environment: environment.clone(),
        params: sub_types(ctx, params, bindings)?,
        names: names.clone(),
        ret: substitute_ty(ctx, ret, bindings)?,
        required: required.clone(),
        variadic: variadic
            .as_ref()
            .map(|t| substitute_ty(ctx, t, bindings))
            .transpose()?,
        variadic_convention: *variadic_convention,
        kw_variadic: kw_variadic
            .as_ref()
            .map(|t| substitute_ty(ctx, t, bindings))
            .transpose()?,
        positional_only: *positional_only,
        keyword_only: *keyword_only,
        raises: *raises,
        error: error
            .as_ref()
            .map(|t| substitute_ty(ctx, t, bindings))
            .transpose()?,
        conventions: conventions.clone(),
        ref_params: ref_params
            .iter()
            .map(|sig| {
                sig.as_ref()
                    .map(|sig| substitute_ref_sig(ctx, sig, bindings))
            })
            .collect(),
        ref_return: ref_return
            .as_deref()
            .map(|sig| Box::new(substitute_ref_sig(ctx, sig, bindings))),
        transfers: transfers.clone(),
        defaults: defaults.clone(),
    })
}
