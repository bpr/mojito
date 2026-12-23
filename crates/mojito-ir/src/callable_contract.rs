//! The contract a call of a generic callable value binds.
//!
//! It is the value's `def[...]` type at the arguments the check solved, as
//! upstream's `#kgen.bind_params` instantiates a generator's signature. The
//! call's op carries it, so the MIR lowering and the emitter both derive it
//! here ([`call_instantiation`]), and MIR's verifier derives it again to
//! check what a call carries.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

use mojito_checked::checked::CheckedCallee;
use mojito_types::param_expr::{ParamBindings, ParamContext, ParamExpr};
use mojito_types::types::{
    DependentType, FuncTy, GenericFuncTy, ParamDecl, Ty, TyArg, TyKind, TySubst,
};

/// The instantiation a call through the generic callable `callable_ty`
/// carries, as Mojo's `#kgen.bind_params` does.
///
/// It is the contract the check recorded on `callee`, or the one its solved arguments instantiate, with
/// those arguments in declaration order. A `def[...]` binder, a generic
/// lambda or nested `def`, an expression callee, and a value of a
/// `def[...]` bound all carry one; `None` for a callee that is not
/// generic, or a call the check left unsolved.
pub fn call_instantiation(
    callee: Option<&CheckedCallee>,
    callable_ty: Option<&Ty>,
) -> Option<(Ty, Vec<TyArg>)> {
    let callee = callee?;
    callee.callable_contract.clone().or_else(|| {
        let arguments = callee.instantiated_args.clone()?;
        applied_callable_contract(callable_ty?, &arguments).map(|contract| (contract, arguments))
    })
}

/// The contract a call at `arguments` instantiates of the generic callee
/// of type `callable_ty`; `None` for a callee that is not generic, or a
/// call naming no argument.
pub fn applied_callable_contract(callable_ty: &Ty, arguments: &[TyArg]) -> Option<Ty> {
    let contract = generic_callable_contract(callable_ty).filter(|_| !arguments.is_empty())?;
    instantiate_generic_callable_contract(contract, arguments).ok()
}

/// Rebuild the executable callable shape from the symbolic generic contract.
///
/// The full dependent/type substitution is performed here rather than by
/// inspecting parameter-materialization instructions; `arguments` is the
/// checker-retained declaration-order witness. The caller's binders the
/// contract or its arguments name (`T._union_case_types[id]`, a `comptime
/// for`'s `$iter`, an enclosing pack `Ts`) stay bound in the result, as
/// `#kgen.bind_params` keeps them; only the contract's own binders must be
/// substituted.
pub fn instantiate_generic_callable_contract(
    contract: &Ty,
    arguments: &[TyArg],
) -> Result<Ty, String> {
    let Some(GenericFuncTy {
        decls: binders,
        func:
            FuncTy {
                environment,
                params,
                names,
                ret,
                required,
                variadic,
                kw_variadic,
                positional_only,
                keyword_only,
                raises,
                error,
                conventions,
                ref_params,
                ref_return,
                transfers,
            },
    }) = contract.as_generic_func()
    else {
        return Err("retained contract is not generic".to_string());
    };
    let decls = binders.as_slice();
    if decls.len() != arguments.len() {
        return Err(format!(
            "{} retained argument(s) for {} declaration(s)",
            arguments.len(),
            decls.len()
        ));
    }
    let argument_maps = generic_argument_maps(decls, arguments)?;
    let packs = solved_packs(decls, arguments);
    let bound = caller_binders(contract, arguments);
    let mut instantiate = |ty: &Ty| {
        // A collector typed by a solved pack (`*args: *Ts`) collects its
        // elements; a spread of it elsewhere (`Tuple[*Ts]`) lists them.
        let expanded = match ty.kind() {
            TyKind::Param { binder, .. } => packs
                .iter()
                .find(|(pack, _)| *pack == binder.name.trim_start_matches('*'))
                .map_or_else(
                    || ty.clone(),
                    |(_, elements)| TyKind::RuntimePack(elements.clone()).into(),
                ),
            _ => packs.iter().fold(ty.clone(), |ty, (pack, elements)| {
                mojito_types::types::expand_pack_spread(&ty, pack, elements)
            }),
        };
        instantiate_checked_type(
            &expanded,
            &argument_maps.types,
            &argument_maps.values,
            &bound,
        )
    };
    let instantiated = Ty::new(TyKind::Func(Box::new(FuncTy {
        environment: environment.clone(),
        params: params
            .iter()
            .map(&mut instantiate)
            .collect::<Result<Vec<_>, _>>()?,
        names: names.clone(),
        ret: instantiate(ret)?,
        required: required.clone(),
        variadic: variadic.as_ref().map(&instantiate).transpose()?,
        kw_variadic: kw_variadic.as_ref().map(&instantiate).transpose()?,
        positional_only: *positional_only,
        keyword_only: *keyword_only,
        raises: *raises,
        error: error.as_ref().map(instantiate).transpose()?,
        conventions: conventions.clone(),
        ref_params: ref_params.clone(),
        ref_return: ref_return.clone(),
        transfers: transfers.clone(),
    })));
    validate_dependent_bindings_in(&instantiated, &bound)?;
    Ok(instantiated)
}

/// Ensure each symbolic dependent index is owned by an explicit enclosing
/// value-parameter binder, and that every parameter expression a type carries
/// may cross into MIR at all.
///
/// This permits generic MIR to remain symbolic
/// while rejecting a misspelled or escaped index name, an out-of-range or
/// mistyped signature slot, and an unknown or unbound parameter before
/// wildcard compatibility could hide it. The binders in `enclosing`, which
/// the declaration owning the body declares, bind too.
pub fn validate_dependent_bindings_in<S: BuildHasher>(
    ty: &Ty,
    enclosing: &HashSet<String, S>,
) -> Result<(), String> {
    /// `frames` holds the value-binder types of each enclosing generic
    /// signature, innermost last; a type parameter's slot holds `None`.
    fn check_expr(
        expr: &mojito_types::param_expr::ParamExpr,
        frames: &[Vec<Option<Ty>>],
    ) -> Result<(), String> {
        use mojito_types::param_expr::{MetaTy, ParamKind};
        // A tabulation's element names its index as the slot of a binder of
        // its own.
        if let ParamKind::ListTabulate { count, element } = expr.kind() {
            check_expr(count, frames)?;
            let mut inner = frames.to_vec();
            inner.push(vec![Some(Ty::int())]);
            return check_expr(element, &inner);
        }
        let finding = match expr.kind() {
            ParamKind::Hole { .. } => {
                Some("an unknown or unbound parameter cannot cross into MIR".to_string())
            }
            ParamKind::Unsolved => Some("an unsolved parameter cannot cross into MIR".to_string()),
            ParamKind::IndexRef { depth, index } => {
                let slot = frames
                    .len()
                    .checked_sub(1 + *depth as usize)
                    .and_then(|frame| frames[frame].get(*index as usize));
                match slot {
                    None => Some(format!(
                        "signature slot {depth}.{index} names no enclosing binder"
                    )),
                    Some(None) => Some(format!(
                        "signature slot {depth}.{index} names a type parameter"
                    )),
                    Some(Some(declared)) if MetaTy::value(declared.clone()) != *expr.meta() => {
                        Some(format!(
                            "signature slot {depth}.{index} is declared `{declared}`, not `{}`",
                            expr.meta()
                        ))
                    }
                    Some(Some(_)) => None,
                }
            }
            _ => None,
        };
        match finding {
            Some(finding) => Err(finding),
            None => expr
                .operands()
                .into_iter()
                .try_for_each(|operand| check_expr(operand, frames)),
        }
    }

    fn walk(
        ty: &Ty,
        bound: &HashSet<String>,
        frames: &mut Vec<Vec<Option<Ty>>>,
    ) -> Result<(), String> {
        match ty.kind() {
            TyKind::Dependent(dependent) => {
                let mut referenced = HashSet::new();
                dependent.expr().referenced_parameters(&mut referenced);
                let mut unbound: Vec<_> = referenced.difference(bound).cloned().collect();
                unbound.sort();
                if !unbound.is_empty() {
                    return Err(format!(
                        "dependent index references unbound parameter(s): {}",
                        unbound.join(", ")
                    ));
                }
                check_expr(dependent.expr(), frames)?;
                for element in dependent
                    .selection()
                    .map_or(&[][..], |(elements, _)| elements)
                {
                    walk(element, bound, frames)?;
                }
            }
            TyKind::GenericFunc(generic) => {
                let GenericFuncTy {
                    decls,
                    func:
                        FuncTy {
                            params,
                            ret,
                            variadic,
                            kw_variadic,
                            error,
                            ..
                        },
                } = &**generic;

                let mut signature_scope = bound.clone();
                frames.push(
                    decls
                        .iter()
                        .map(|declaration| match declaration {
                            ParamDecl::Value { ty, .. } => Some(ty.clone()),
                            ParamDecl::Type { .. } | ParamDecl::Origin { .. } => None,
                        })
                        .collect(),
                );
                let checked = (|| -> Result<(), String> {
                    for declaration in decls {
                        match declaration {
                            ParamDecl::Type {
                                callable_bound,
                                default,
                                ..
                            } => {
                                if let Some(callable) = callable_bound {
                                    walk(callable, &signature_scope, frames)?;
                                }
                                if let Some(default) = default {
                                    walk(default, &signature_scope, frames)?;
                                }
                            }
                            ParamDecl::Value { name, ty, .. } => {
                                walk(ty, &signature_scope, frames)?;
                                signature_scope.insert(name.trim_start_matches('*').to_string());
                            }
                            ParamDecl::Origin { .. } => {}
                        }
                    }
                    for parameter in params {
                        walk(parameter, &signature_scope, frames)?;
                    }
                    walk(ret, &signature_scope, frames)?;
                    if let Some(parameter) = variadic {
                        walk(parameter, &signature_scope, frames)?;
                    }
                    if let Some(parameter) = kw_variadic {
                        walk(parameter, &signature_scope, frames)?;
                    }
                    if let Some(error) = error {
                        walk(error, &signature_scope, frames)?;
                    }
                    Ok(())
                })();
                frames.pop();
                checked?;
            }
            TyKind::Func(func) => {
                let FuncTy {
                    params,
                    ret,
                    variadic,
                    kw_variadic,
                    error,
                    ..
                } = &**func;

                for parameter in params {
                    walk(parameter, bound, frames)?;
                }
                walk(ret, bound, frames)?;
                if let Some(parameter) = variadic {
                    walk(parameter, bound, frames)?;
                }
                if let Some(parameter) = kw_variadic {
                    walk(parameter, bound, frames)?;
                }
                if let Some(error) = error {
                    walk(error, bound, frames)?;
                }
            }
            TyKind::Param {
                callable_bound: Some(callable),
                ..
            } => walk(callable, bound, frames)?,
            struct_ty if let Some((_, arguments)) = struct_ty.as_non_simd_struct() => {
                for argument in arguments {
                    match argument {
                        TyArg::Ty(ty) => walk(ty, bound, frames)?,
                        argument @ TyArg::Val(_)
                            if let Some(expr) = argument.as_residual()
                                && expr.as_type().is_none() =>
                        {
                            check_expr(expr, frames)?;
                        }
                        TyArg::Val(_) | TyArg::Origin(..) => {}
                    }
                }
            }
            TyKind::ComptimeList(element) | TyKind::VariadicPack(element) => {
                walk(element, bound, frames)?;
            }
            pointer if let Some((element, _)) = pointer.pointer_layout() => {
                walk(element, bound, frames)?;
            }
            TyKind::Tuple(elements)
            | TyKind::RuntimePack(elements)
            | TyKind::Variant(elements)
            | TyKind::Overload(elements) => {
                for element in elements {
                    walk(element, bound, frames)?;
                }
            }
            TyKind::Assoc { base, .. } => walk(base, bound, frames)?,
            TyKind::Ref(reference) => walk(&reference.referent, bound, frames)?,
            // A symbolic lane or width of a vector or its `!kgen.simd`
            // storage is a parameter expression like a struct's value
            // argument; `verify/scope.rs` checks its binders and kind, and
            // the concrete mode rejects it.
            kind if let Some((dtype, width)) = kind
                .as_simd()
                .or_else(|| mojito_types::types::kgen_simd_slots(kind)) =>
            {
                if let mojito_types::types::SimdDtype::Expr(expr) = dtype {
                    check_expr(&expr, frames)?;
                }
                if let mojito_types::types::SimdWidth::Expr(expr) = width {
                    check_expr(&expr, frames)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    walk(ty, &enclosing.iter().cloned().collect(), &mut Vec::new())
}

/// `ty` with the type binders of `type_arguments` and the named value
/// binders of `value_arguments` replaced, and what they close folded. A
/// dependent type may keep only the binders in `bound_values`.
fn instantiate_checked_type(
    ty: &Ty,
    type_arguments: &TySubst,
    value_arguments: &HashMap<String, ParamExpr>,
    bound_values: &HashSet<String>,
) -> Result<Ty, String> {
    Ok(match ty.kind() {
        TyKind::Param {
            binder,
            bounds,
            callable_bound,
            trait_param,
        } => type_arguments.get(&binder.id).cloned().unwrap_or_else(|| {
            TyKind::Param {
                binder: binder.clone(),
                bounds: bounds.clone(),
                callable_bound: callable_bound.clone(),
                trait_param: trait_param.clone(),
            }
            .into()
        }),
        TyKind::Dependent(dependent) => {
            let context = ParamContext::detached();
            let bindings = ParamBindings::from_named_values(&context, value_arguments);
            let expr = match dependent.selection() {
                Some((elements, index)) => {
                    let elements = elements
                        .iter()
                        .map(|element| {
                            instantiate_checked_type(
                                element,
                                type_arguments,
                                value_arguments,
                                bound_values,
                            )
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    context
                        .replace(index, &bindings)
                        .and_then(|index| context.fold(&index))
                        .and_then(|index| {
                            context.select_as(elements, &index, dependent.expr().meta())
                        })
                }
                None => context.replace(dependent.expr(), &bindings),
            }
            .map_err(|error| error.to_string())?;
            let instantiated = DependentType::resolve(expr);
            if let TyKind::Dependent(residual) = instantiated.kind() {
                let mut referenced = HashSet::new();
                residual.expr().referenced_parameters(&mut referenced);
                if referenced.is_empty() {
                    return Err(
                        "dependent index did not evaluate to a compile-time value".to_string()
                    );
                }
                let mut unbound: Vec<_> = referenced.difference(bound_values).cloned().collect();
                unbound.sort();
                if !unbound.is_empty() {
                    return Err(format!(
                        "dependent index references unsubstituted parameter(s): {}",
                        unbound.join(", ")
                    ));
                }
            }
            instantiated
        }
        struct_ty if let Some((name, arguments)) = struct_ty.as_non_simd_struct() => {
            ty.reusing(TyKind::Struct(
                name.clone(),
                arguments
                    .iter()
                    .map(|argument| {
                        instantiate_checked_argument(
                            argument,
                            type_arguments,
                            value_arguments,
                            bound_values,
                        )
                    })
                    .collect::<Result<Vec<_>, String>>()?,
            ))
        }
        TyKind::ComptimeList(element) => TyKind::ComptimeList(instantiate_checked_type(
            element,
            type_arguments,
            value_arguments,
            bound_values,
        )?)
        .into(),
        TyKind::ParamList(element) => TyKind::ParamList(instantiate_checked_type(
            element,
            type_arguments,
            value_arguments,
            bound_values,
        )?)
        .into(),
        TyKind::Tuple(elements) => TyKind::Tuple(
            elements
                .iter()
                .map(|ty| {
                    instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
        .into(),
        TyKind::RuntimePack(elements) => TyKind::RuntimePack(
            elements
                .iter()
                .map(|ty| {
                    instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
        .into(),
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => TyKind::LitRefPack {
            elements: elements
                .iter()
                .map(|ty| {
                    instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                })
                .collect::<Result<Vec<_>, _>>()?,
            origin: origin.clone(),
            mutability: mutability.clone(),
        }
        .into(),
        TyKind::PopArray { size, element } => TyKind::PopArray {
            size: size
                .try_map(|size| {
                    let context = ParamContext::detached();
                    let bindings = ParamBindings::from_named_values(&context, value_arguments);
                    context
                        .replace(size, &bindings)
                        .and_then(|size| context.fold(&size))
                })
                .map_err(|error| error.to_string())?,
            element: instantiate_checked_type(
                element,
                type_arguments,
                value_arguments,
                bound_values,
            )?,
        }
        .into(),
        TyKind::VariadicPack(element) => TyKind::VariadicPack(instantiate_checked_type(
            element,
            type_arguments,
            value_arguments,
            bound_values,
        )?)
        .into(),
        TyKind::Variant(elements) => TyKind::Variant(
            elements
                .iter()
                .map(|ty| {
                    instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
        .into(),
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&mojito_types::origin::RefTy {
                referent: instantiate_checked_type(
                    &reference.referent,
                    type_arguments,
                    value_arguments,
                    bound_values,
                )?,
                address_space: instantiate_address_space(
                    &reference.address_space,
                    value_arguments,
                )?,
                ..reference
            })
        }
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(
            instantiate_checked_type(element, type_arguments, value_arguments, bound_values)?,
            instantiate_address_space(address_space, value_arguments)?,
        ),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = instantiate_checked_type(
                &reference.referent,
                type_arguments,
                value_arguments,
                bound_values,
            )?;
            reference.address_space =
                instantiate_address_space(&reference.address_space, value_arguments)?;
            Ty::lit_ref(reference)
        }
        TyKind::Assoc { base, name, args } => TyKind::Assoc {
            base: instantiate_checked_type(base, type_arguments, value_arguments, bound_values)?,
            name: name.clone(),
            args: args
                .iter()
                .map(|argument| {
                    instantiate_checked_argument(
                        argument,
                        type_arguments,
                        value_arguments,
                        bound_values,
                    )
                })
                .collect::<Result<Vec<_>, String>>()?,
        }
        .into(),
        TyKind::Overload(candidates) => TyKind::Overload(
            candidates
                .iter()
                .map(|ty| {
                    instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
        .into(),
        TyKind::Func(func) => {
            let FuncTy {
                environment,
                params,
                names,
                ret,
                required,
                variadic,
                kw_variadic,
                positional_only,
                keyword_only,
                raises,
                error,
                conventions,
                ref_params,
                ref_return,
                transfers,
            } = &**func;
            TyKind::Func(Box::new(FuncTy {
                environment: environment.clone(),
                params: params
                    .iter()
                    .map(|ty| {
                        instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                names: names.clone(),
                ret: instantiate_checked_type(ret, type_arguments, value_arguments, bound_values)?,
                required: required.clone(),
                variadic: variadic
                    .as_ref()
                    .map(|ty| {
                        instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                    })
                    .transpose()?,
                kw_variadic: kw_variadic
                    .as_ref()
                    .map(|ty| {
                        instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                    })
                    .transpose()?,
                positional_only: *positional_only,
                keyword_only: *keyword_only,
                raises: *raises,
                error: error
                    .as_ref()
                    .map(|ty| {
                        instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                    })
                    .transpose()?,
                conventions: conventions.clone(),
                ref_params: ref_params.clone(),
                ref_return: ref_return.clone(),
                transfers: transfers.clone(),
            }))
            .into()
        }
        // Nested generic callable contracts own their own binder scope. The
        // outer verifier validates that scope recursively; retaining it is
        // sound and avoids capturing same-spelled outer substitution names.
        TyKind::GenericFunc(_) => ty.clone(),
        _ => ty.clone(),
    })
}

/// The generic contract a callee of type `ty` is called through: its own
/// `def[...]` type, behind any reference, or its `def[...]` bound's.
fn generic_callable_contract(ty: &Ty) -> Option<&Ty> {
    match ty.kind() {
        TyKind::GenericFunc(_) => Some(ty),
        TyKind::Ref(reference) => generic_callable_contract(&reference.referent),
        TyKind::Param {
            callable_bound: Some(bound),
            ..
        } => generic_callable_contract(bound),
        _ => None,
    }
}

/// `arguments` by the binders of `declarations` they close: a type one by
/// its identity, a value one by its name.
fn generic_argument_maps(
    declarations: &[ParamDecl],
    arguments: &[TyArg],
) -> Result<GenericArgumentMaps, String> {
    let mut types = HashMap::new();
    let mut values = HashMap::new();
    for (declaration, argument) in declarations.iter().zip(arguments) {
        let name = declaration.name().trim_start_matches('*').to_string();
        match (declaration, argument) {
            (ParamDecl::Type { id, .. }, TyArg::Ty(ty)) => {
                types.insert(id.clone(), ty.clone());
            }
            // A value the call leaves to the elaborated instance (an
            // origin's `mut=` the caller's binders decide) binds nothing
            // here.
            (_, argument) if argument.leaves_open(declaration) => {}
            // An argument with no binding (an aggregate holding a deferred
            // slot) binds nothing, so its references stay.
            (
                ParamDecl::Value { .. } | ParamDecl::Type { variadic: true, .. },
                argument @ TyArg::Val(_),
            ) => {
                if let Some(value) = argument.value_expr() {
                    values.insert(name, value);
                }
            }
            (ParamDecl::Type { .. }, TyArg::Val(_)) => {
                return Err(format!(
                    "type parameter '{}' retains a value argument",
                    declaration.name()
                ));
            }
            (ParamDecl::Value { .. }, TyArg::Ty(_)) => {
                return Err(format!(
                    "value parameter '{}' retains a type argument",
                    declaration.name()
                ));
            }
            // Origins erase from the runtime ABI, so they contribute no entry to
            // the type/value argument maps used for generic instantiation.
            (_, TyArg::Origin(..)) => {}
            (ParamDecl::Origin { .. }, _) => {
                return Err(format!(
                    "origin parameter '{}' retains a type or value argument",
                    declaration.name()
                ));
            }
        }
    }
    Ok(GenericArgumentMaps { types, values })
}

/// One application argument of a struct or associated member under
/// [`instantiate_checked_type`]: a residual value argument binds through
/// the same replacement the checker used, so an erased instance compares
/// canonical expressions, not spellings.
fn instantiate_checked_argument(
    argument: &TyArg,
    type_arguments: &TySubst,
    value_arguments: &HashMap<String, ParamExpr>,
    bound_values: &HashSet<String>,
) -> Result<TyArg, String> {
    match argument {
        TyArg::Ty(ty) => {
            instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                .map(TyArg::Ty)
        }
        TyArg::Val(_) => {
            let context = ParamContext::detached();
            let bindings = ParamBindings::from_named_values(&context, value_arguments);
            mojito_types::types::replace_argument_parameters(&context, argument, &bindings)
                .map_err(|error| error.to_string())
        }
        TyArg::Origin(origin, ..) => Ok(TyArg::origin(origin.clone())),
    }
}

/// A pointer's address-space slot at a checked instance's value
/// arguments, as a `!pop.array`'s size closes.
fn instantiate_address_space(
    address_space: &mojito_types::types::AddressSpaceSlot,
    value_arguments: &HashMap<String, ParamExpr>,
) -> Result<mojito_types::types::AddressSpaceSlot, String> {
    address_space
        .try_map(|space| {
            let context = ParamContext::detached();
            let bindings = ParamBindings::from_named_values(&context, value_arguments);
            context
                .replace(space, &bindings)
                .and_then(|space| context.fold(&space))
        })
        .map_err(|error| error.to_string())
}

/// The packs `declarations` declares that `arguments` solve, each with its
/// element types.
fn solved_packs<'a>(declarations: &'a [ParamDecl], arguments: &[TyArg]) -> Vec<(&'a str, Vec<Ty>)> {
    declarations
        .iter()
        .zip(arguments)
        .filter_map(|(declaration, argument)| match (declaration, argument) {
            (ParamDecl::Type { variadic: true, .. }, argument) => argument
                .type_list_elements()
                .map(|elements| (declaration.name().trim_start_matches('*'), elements)),
            _ => None,
        })
        .collect()
}

/// The caller's binders a call through `contract` with `arguments` names:
/// those free in the symbolic contract and those its arguments reference.
fn caller_binders(contract: &Ty, arguments: &[TyArg]) -> HashSet<String> {
    let mut binders = HashSet::new();
    mojito_types::types::referenced_parameters(contract, &mut binders);
    for argument in arguments {
        if let TyArg::Ty(ty) = argument {
            mojito_types::types::referenced_parameters(ty, &mut binders);
        } else if let Some(ty) = argument.as_type_value() {
            mojito_types::types::referenced_parameters(ty, &mut binders);
        } else if let Some(expr) = argument.as_residual() {
            expr.referenced_parameters(&mut binders);
        }
    }
    binders
}

/// A generic contract's compile-time arguments by the binder each closes.
struct GenericArgumentMaps {
    types: TySubst,
    values: HashMap<String, ParamExpr>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_ast::ast::InfixOp;
    use mojito_types::ct::CtValue;
    use mojito_types::param_expr::{MetaTy, ParamId};
    use mojito_types::symbol_ref::SymbolRef;

    #[test]
    fn a_bound_residual_folds_to_its_constant() {
        let context = ParamContext::new();
        let constant = |value| context.constant(CtValue::Int(value)).expect("closed");
        let n = context.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
        let sized = |size| -> Ty { TyKind::Struct(SymbolRef::new("Buf"), vec![size]).into() };
        let bound = instantiate_checked_type(
            &sized(TyArg::expr(
                context
                    .infix(InfixOp::Add, &n, &constant(1))
                    .expect("Int + Int builds"),
            )),
            &HashMap::new(),
            &HashMap::from([("n".to_string(), constant(3))]),
            &HashSet::new(),
        )
        .expect("instantiation");
        assert_eq!(bound, sized(TyArg::value(CtValue::Int(4))));
    }
}
