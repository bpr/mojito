//! Type-level verification rules: compatibility, checked-type
//! instantiation, and iterator-result adapters.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::param_expr::{ParamBindings, ParamContext, ParamExpr};
use mojito_types::types::TyKind;
use mojito_types::types::{FuncTy, TySubst};

/// Compatibility for verification purposes: either direction of the checker's
/// coercion predicate. Lowering emits checker-approved conversions before
/// values flow, so remaining differences are representational (erased
/// origins, generic instantiation), not errors to re-litigate. A literal,
/// string or numeric, is never one of them: it is compatible only with its
/// own type. A
/// type mentioning an unsubstituted parameter is not compared — instantiation
/// is the checker's domain and the verifier never re-derives it.
pub(super) fn types_compatible(found: &Ty, expected: &Ty) -> bool {
    pub(super) fn callable_environment(
        ty: &Ty,
    ) -> Option<&mojito_types::origin::CallableEnvironment> {
        ty.callable().map(|func| &func.environment)
    }
    // Some semantic-only sum types (notably unresolved overload sets) are not
    // ordinary value-coercion sources or destinations. Identity is still the
    // strongest possible compatibility proof and must precede those structural
    // special cases.
    if found == expected {
        return true;
    }
    // A literal is used only at its own type, as upstream's
    // `StringLiteral[v]`, `IntLiteral[v]`, and `FloatLiteral[v]` are: two
    // texts are two types, and a numeric conversion is an explicit
    // `literal.materialize` (`#pop.int_literal_convert`). A side mentioning
    // a parameter is the instance's to bind, possibly to the literal
    // itself.
    let is_literal = |ty: &Ty| ty.is_numeric_literal() || ty.is_string_literal();
    if is_literal(found) || is_literal(expected) {
        return contains_type_param(found) || contains_type_param(expected);
    }
    if let (Some(found), Some(expected)) =
        (callable_environment(found), callable_environment(expected))
        && !mojito_types::types::callable_environment_coerces(found, expected)
    {
        // Environment differences are semantic, not a representational detail
        // that lowering may erase. In particular, an inference/default contract
        // is not a general MIR-level wildcard for a concrete capture set.
        // This is deliberately the permissive bound-channel predicate: the
        // checker's strict value-coercion rule (no capturing closure into an
        // unqualified `def(...)` value) has already run, and comptime callable
        // bounds legitimately ground `Capturing` values against `Default`
        // contracts here.
        return false;
    }
    // Once the environments agree by that predicate, the rest of the
    // contract compares structurally: a capturing closure stored in the
    // unqualified callable storage of a specialized instance is one value.
    if let (Some(found_environment), Some(expected_environment)) =
        (callable_environment(found), callable_environment(expected))
        && found_environment != expected_environment
    {
        let mut respelled = found.clone();
        respelled.update(|kind| {
            if let Some(func) = kind.callable_mut() {
                func.environment = expected_environment.clone();
            }
        });
        return types_compatible(&respelled, expected);
    }
    // Two residual sizes over the same binders are one type only when they
    // are one canonical expression: a parameter occurring in both does not
    // make `Buf[n + 1]` and `Buf[n + 2]` interchangeable.
    if !found.is_simd() && !expected.is_simd() && residual_arguments_conflict(found, expected) {
        return false;
    }
    if contains_type_param(found) || contains_type_param(expected) {
        return true;
    }
    // A vector whose lane dtype or width is still a parameter expression is
    // a generator's pattern: it stands for every vector whose known slots
    // agree with its known ones, a native scalar (`Int`, `Float64`, a
    // `Bool` lane) included.
    if let Some(compatible) = symbolic_simd_compatible(found, expected)
        .or_else(|| symbolic_simd_compatible(expected, found))
    {
        return compatible;
    }
    // So is an array whose size is still a parameter expression.
    if let (
        TyKind::PopArray {
            size: found_size,
            element: found_element,
        },
        TyKind::PopArray {
            size: expected_size,
            element: expected_element,
        },
    ) = (found.kind(), expected.kind())
    {
        return (found_size.is_symbolic()
            || expected_size.is_symbolic()
            || found_size.known() == expected_size.known())
            && types_compatible(found_element, expected_element);
    }
    // Two pointers in different known address spaces are distinct types;
    // only a `pop.pointer.bitcast` moves a pointer between them.
    if let (Some(found_space), Some(expected_space)) = (
        found.kind().pointer_address_space(),
        expected.kind().pointer_address_space(),
    ) && let (Some(found_space), Some(expected_space)) =
        (found_space.known(), expected_space.known())
        && found_space != expected_space
    {
        return false;
    }
    // A `!kgen.pointer` is its element's address.
    if let (
        TyKind::KgenPointer {
            element: found_element,
            ..
        },
        TyKind::KgenPointer {
            element: expected_element,
            ..
        },
    ) = (found.kind(), expected.kind())
    {
        return types_compatible(found_element, expected_element);
    }
    // Pointer provenance erases from the runtime ABI: `unsafe_origin_cast` retypes
    // a pointer without any runtime operation (lowering forwards the
    // receiver register), so ABI compatibility compares elements only. The
    // checker and ownership analysis own origin discipline.
    if let (Some(found_element), Some(expected_element)) = (
        found.pointer_layout().map(|(element, _)| element),
        expected.pointer_layout().map(|(element, _)| element),
    ) {
        return types_compatible(found_element, expected_element);
    }
    // So do a callable's signature origins: a function value specialized at
    // a caller's origin (`borrow[origin_of(x)]`) and one relative to its
    // argument slots are one runtime value.
    if let (TyKind::Func(_), TyKind::Func(_)) = (found.kind(), expected.kind())
        && signature_origins_erased(found) == signature_origins_erased(expected)
    {
        return true;
    }
    // So does a generator over origin binders alone, the runtime closure a
    // reference to such a function is: its binders erase like any origin,
    // so two whose signatures agree slot by slot are one value.
    if let (Some(found), Some(expected)) = (
        origin_generator_signature(found),
        origin_generator_signature(expected),
    ) {
        return types_compatible(&found, &expected);
    }
    // So does a reference's: a specialized instance erases the origins of
    // its type arguments, so a `ref T` element slot holds a reference of any
    // origin in the same address space at no more than the permission held.
    // A symbolic `mut` binder on either side is the instance's to bind, as
    // an origin is.
    if let (Some(found_reference), Some(expected_reference)) =
        (reference_record(found), reference_record(expected))
        && mutability_weakens(found_reference.mutability, expected_reference.mutability)
        && found_reference.address_space == expected_reference.address_space
    {
        return types_compatible(&found_reference.referent, &expected_reference.referent);
    }
    // So do a tuple's elements' origins, element by element.
    if let (TyKind::Tuple(found_elements), TyKind::Tuple(expected_elements))
    | (TyKind::RuntimePack(found_elements), TyKind::RuntimePack(expected_elements))
    | (
        TyKind::LitRefPack {
            elements: found_elements,
            ..
        },
        TyKind::LitRefPack {
            elements: expected_elements,
            ..
        },
    ) = (found.kind(), expected.kind())
        && found_elements.len() == expected_elements.len()
        && found_elements
            .iter()
            .zip(expected_elements)
            .all(|(found, expected)| types_compatible(found, expected))
    {
        return true;
    }
    // The origin arguments erase from the runtime ABI like a pointer
    // origin: the checker owns origin identity, so two
    // instantiations that differ only in their origin arguments, or spell
    // them on one side alone (an instance's own spelling holds none), are
    // one type here.
    if let (Some((found_name, found_args)), Some((expected_name, expected_args))) = (
        found.kind().as_non_simd_struct(),
        expected.kind().as_non_simd_struct(),
    ) && found_name == expected_name
    {
        let binding = |arguments: &'_ [TyArg]| {
            arguments
                .iter()
                .filter(|argument| !matches!(argument, TyArg::Origin(_)))
                .cloned()
                .collect::<Vec<_>>()
        };
        let (found_args, expected_args) = (binding(found_args), binding(expected_args));
        if found_args.len() == expected_args.len()
            && found_args
                .iter()
                .zip(&expected_args)
                .all(|(found, expected)| match (found, expected) {
                    (TyArg::Ty(found), TyArg::Ty(expected)) => types_compatible(found, expected),
                    (TyArg::Val(_), TyArg::Val(_)) => arguments_compatible(found, expected),
                    _ => false,
                })
        {
            return true;
        }
    }
    if erased_struct_agrees(found, expected) {
        return true;
    }
    // A contextual selection narrows an overload set to one member.
    if let TyKind::Overload(members) = found.kind() {
        return members
            .iter()
            .any(|member| types_compatible(member, expected));
    }
    // A struct may nominally conform to a `def(...)` callable trait; the
    // conformance is checker-verified and not yet recorded in MIR
    // declarations, so the verifier does not re-check it here.
    if found.kind().is_non_simd_struct() && matches!(expected.kind(), TyKind::Func(_)) {
        return true;
    }
    mojito_types::types::value_coerces(found, expected)
        || mojito_types::types::value_coerces(expected, found)
}

/// Whether a reference held at `found` mutability may stand where one at
/// `expected` is declared: a mutable one weakens to an immutable one, and a
/// symbolic binder on either side is an instance's to bind.
const fn mutability_weakens(found: Mutability, expected: Mutability) -> bool {
    !matches!(
        (found, expected),
        (Mutability::Immutable, Mutability::Mutable)
    )
}

/// Whether two compile-time arguments are one value at run time: equal, or
/// a type or a list of them (a `VariadicPack`'s element types) that agrees
/// by [`types_compatible`], so the origins it erases inside a struct's
/// argument erase inside a type-valued one too.
fn arguments_compatible(found: &TyArg, expected: &TyArg) -> bool {
    if let (Some(found), Some(expected)) =
        (found.type_list_elements(), expected.type_list_elements())
    {
        return found.len() == expected.len()
            && found
                .iter()
                .zip(&expected)
                .all(|(found, expected)| types_compatible(found, expected));
    }
    if let (Some(found), Some(expected)) = (found.spelled_value(), expected.spelled_value()) {
        return values_compatible(&found, &expected);
    }
    found == expected || found.as_deferred().is_some() || expected.as_deferred().is_some()
}

fn values_compatible(found: &CtValue, expected: &CtValue) -> bool {
    match (found, expected) {
        (CtValue::Type(found), CtValue::Type(expected)) => types_compatible(found, expected),
        (CtValue::Tuple(found), CtValue::Tuple(expected))
        | (CtValue::List(found), CtValue::List(expected)) => {
            found.len() == expected.len()
                && found
                    .iter()
                    .zip(expected)
                    .all(|(found, expected)| values_compatible(found, expected))
        }
        // A deferred value (an unbound origin's `mut=`) agrees with any,
        // as an unbound origin does.
        (found, expected) => {
            found == expected
                || matches!(found, CtValue::Deferred(_))
                || matches!(expected, CtValue::Deferred(_))
        }
    }
}

/// Whether two instances of one struct template agree once either side's
/// erased arguments are set aside, at any depth: an instance whose
/// generator removed a parameter takes the struct with each argument naming
/// it erased ([`CtValue::RemovedArg`], upstream's `_REMOVED_ARG`), which the
/// elaborator declares only where no field reads an erased argument, so it
/// lays out as every instance agreeing on the kept ones. Origin arguments
/// erase from the layout, and an instance that removed every parameter
/// keeps none. A kept type argument agrees either way round: the reduced generator is keyed by the
/// elaborator's instance identity, which spells a callable without its
/// environment, so its `self` holds the struct a `thin` instance names.
fn erased_struct_agrees(found: &Ty, expected: &Ty) -> bool {
    // A symbolic `SIMD` pattern is judged slot-wise
    // (`symbolic_simd_compatible`).
    let (Some((found_name, found_args)), Some((expected_name, expected_args))) = (
        found.kind().as_non_simd_struct(),
        expected.kind().as_non_simd_struct(),
    ) else {
        return false;
    };
    let erased = TyArg::is_removed;
    let kept = |args: &'_ [TyArg]| -> Vec<TyArg> {
        args.iter()
            .filter(|arg| !matches!(arg, TyArg::Origin(_)))
            .cloned()
            .collect()
    };
    let (found_args, expected_args) = (kept(found_args), kept(expected_args));
    mojito_types::types::struct_template(found_name)
        == mojito_types::types::struct_template(expected_name)
        && found_args.len() == expected_args.len()
        && (mojito_types::types::erases_an_argument(found)
            || mojito_types::types::erases_an_argument(expected))
        && found_args
            .iter()
            .zip(&expected_args)
            .all(|(found, expected)| match (found, expected) {
                _ if erased(found) || erased(expected) => true,
                (TyArg::Ty(found), TyArg::Ty(expected)) => {
                    types_compatible(found, expected) || types_compatible(expected, found)
                }
                (TyArg::Val(_), TyArg::Val(_)) => found == expected,
                _ => false,
            })
}

/// Whether `actual` fits the vector or `!kgen.simd` storage `pattern` when
/// one of the pattern's slots is symbolic, read in the pattern's own form:
/// a vector's slots off a vector (a `Bool` one lane of `bool`), a
/// storage's off a storage; `None` when the pattern is neither.
fn symbolic_simd_compatible(pattern: &Ty, actual: &Ty) -> Option<bool> {
    let storage = matches!(pattern.kind(), TyKind::KgenSimd { .. });
    let slots = |ty: &Ty| {
        if storage {
            mojito_types::types::kgen_simd_slots(ty.kind())
        } else {
            ty.kind().as_simd()
        }
    };
    let (dtype, width) = slots(pattern)?;

    if !dtype.is_symbolic() && !width.is_symbolic() {
        return None;
    }
    let (actual_dtype, actual_width) = match actual.kind() {
        kind if kind.is_bool() && !storage => (
            mojito_types::types::SimdDtype::Known(mojito_ast::ast::Dtype::Bool),
            mojito_types::types::SimdWidth::Known(1),
        ),
        _ => match slots(actual) {
            Some(slots) => slots,
            None => return Some(false),
        },
    };
    Some(
        slot_fits(dtype.known(), actual_dtype.known())
            && slot_fits(width.known(), actual_width.known()),
    )
}

/// Whether two vector slots agree where both are known.
fn slot_fits<T: PartialEq>(known: Option<T>, actual: Option<T>) -> bool {
    match (known, actual) {
        (Some(known), Some(actual)) => known == actual,
        _ => true,
    }
}

pub(super) fn declared<'a>(
    declarations: &'a MirDeclarations,
    callee: &str,
) -> Option<&'a MirFunctionDeclaration> {
    declarations.function(callee)
}

pub(super) fn contains_runtime_pack(ty: &Ty) -> bool {
    match ty.kind() {
        TyKind::RuntimePack(_) => true,
        TyKind::ComptimeList(inner)
        | TyKind::PopArray { element: inner, .. }
        | TyKind::KgenPointer { element: inner, .. }
        | TyKind::Ref(mojito_types::origin::RefTy {
            referent: inner, ..
        }) => contains_runtime_pack(inner),
        pointer if let Some((inner, _)) = pointer.pointer_layout() => contains_runtime_pack(inner),
        TyKind::Tuple(elements)
        | TyKind::Variant(elements)
        | TyKind::Overload(elements)
        | TyKind::LitRefPack { elements, .. } => elements.iter().any(contains_runtime_pack),
        struct_ty if let Some((_, arguments)) = struct_ty.as_non_simd_struct() => {
            arguments.iter().any(|argument| match argument {
                mojito_types::types::TyArg::Ty(inner) => contains_runtime_pack(inner),
                mojito_types::types::TyArg::Val(_) | mojito_types::types::TyArg::Origin(_) => false,
            })
        }
        TyKind::Assoc { base, .. } => contains_runtime_pack(base),
        TyKind::Func(_) | TyKind::GenericFunc(_) => ty
            .callable()
            .is_some_and(|func| func.types().any(contains_runtime_pack)),
        _ => false,
    }
}

pub(super) fn instantiate_checked_type(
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
                        .and_then(|index| context.select(elements, &index))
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
            mutability: *mutability,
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

/// Whether two instantiations of one struct hold, in the same slot, distinct
/// residual expressions over the same set of parameters. An instance binding
/// maps both alike, so they can never become equal; residuals over different
/// binders (a caller's `n + 1` against a callee's `m + 1`) are not judged,
/// and neither is one over a type that is still a pattern (`G[k].f()`
/// against `G[2].f()`), whose binders sit inside the type.
pub(super) fn residual_arguments_conflict(found: &Ty, expected: &Ty) -> bool {
    use mojito_types::param_expr::ParamKind;
    use mojito_types::types::TyArg;
    fn over_type_pattern(expr: &ParamExpr) -> bool {
        let mut pattern = false;
        expr.visit(&mut |node| pattern |= matches!(node.kind(), ParamKind::TypeShape(_)));
        pattern
    }
    // A symbolic `SIMD` pattern is judged slot-wise
    // (`symbolic_simd_compatible`).
    let (Some((found_name, found_args)), Some((expected_name, expected_args))) = (
        found.kind().as_non_simd_struct(),
        expected.kind().as_non_simd_struct(),
    ) else {
        return false;
    };
    found_name == expected_name
        && found_args.len() == expected_args.len()
        && found_args.iter().zip(expected_args).any(|pair| match pair {
            (TyArg::Ty(left), TyArg::Ty(right)) => residual_arguments_conflict(left, right),
            (left, right) => match (left.as_residual(), right.as_residual()) {
                _ if left.as_type_value().is_some() || right.as_type_value().is_some() => false,
                (Some(left), Some(right)) => {
                    left != right
                        && left.free_parameters() == right.free_parameters()
                        && !over_type_pattern(left)
                        && !over_type_pattern(right)
                }
                _ => false,
            },
        })
}

pub(super) fn contains_type_param(ty: &Ty) -> bool {
    match ty.kind() {
        TyKind::Param { .. } | TyKind::Assoc { .. } | TyKind::Dependent(_) => true,
        TyKind::ComptimeList(inner)
        | TyKind::ParamList(inner)
        | TyKind::VariadicPack(inner)
        | TyKind::PopArray { element: inner, .. }
        | TyKind::KgenPointer { element: inner, .. }
        | TyKind::Ref(mojito_types::origin::RefTy {
            referent: inner, ..
        }) => contains_type_param(inner),
        pointer if let Some((inner, _)) = pointer.pointer_layout() => contains_type_param(inner),
        TyKind::Tuple(elements)
        | TyKind::RuntimePack(elements)
        | TyKind::Variant(elements)
        | TyKind::LitRefPack { elements, .. } => elements.iter().any(contains_type_param),
        kind if let Some(value) = kind
            .string_literal_value()
            .or_else(|| kind.numeric_literal_slot()) =>
        {
            value.as_residual().is_some()
        }
        struct_ty if let Some((_, arguments)) = struct_ty.as_non_simd_struct() => {
            arguments.iter().any(|argument| match argument {
                mojito_types::types::TyArg::Ty(inner) => contains_type_param(inner),
                // A symbolic value argument (`Counter[Self.length]` in an erased
                // method's signature) is an ABI slot the instance binds.
                argument @ mojito_types::types::TyArg::Val(_) => {
                    argument.as_type_value().map_or_else(
                        || argument.as_residual().is_some() || argument.as_deferred().is_some(),
                        contains_type_param,
                    )
                }
                mojito_types::types::TyArg::Origin(_) => false,
            })
        }
        TyKind::Func(_) | TyKind::GenericFunc(_) => ty
            .callable()
            .is_some_and(|func| func.types().any(contains_type_param)),
        _ => false,
    }
}

/// `ty` with every reference origin in its callable signature spelled alike,
/// keeping each reference's mutability.
/// The signature of `ty` when it is a generator whose declared binders are
/// all origins, with binders numbered by position.
fn origin_generator_signature(ty: &Ty) -> Option<Ty> {
    let generic = ty.as_generic_func()?;
    generic
        .binds_only_origins()
        .then(|| TyKind::Func(Box::new(generic.func.clone())).into())
}

fn signature_origins_erased(ty: &Ty) -> Ty {
    let mut erased = ty.clone();
    if erased.as_func().is_none() {
        return erased;
    }
    erased.update(|kind| {
        if let Some(FuncTy {
            ref_params,
            ref_return,
            ..
        }) = kind.as_func_mut()
        {
            for signature in ref_params
                .iter_mut()
                .flatten()
                .chain(ref_return.iter_mut().map(AsMut::as_mut))
            {
                signature.origin = mojito_types::origin::SigOrigin::Static;
            }
        }
    });
    erased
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
        TyArg::Origin(origin) => Ok(TyArg::Origin(origin.clone())),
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

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_ast::ast::InfixOp;
    use mojito_types::ct::CtValue;
    use mojito_types::param_expr::{MetaTy, ParamExpr, ParamId};
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::TyArg;

    fn validate_unscoped(ty: &Ty) -> Result<(), String> {
        super::super::calls::validate_dependent_bindings_in(ty, &HashSet::new())
    }

    fn sized(size: ParamExpr) -> Ty {
        TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::expr(size)]).into()
    }

    fn plus(context: &ParamContext, parameter: &ParamExpr, offset: i64) -> ParamExpr {
        context
            .infix(
                InfixOp::Add,
                parameter,
                &context
                    .constant(CtValue::Int(offset))
                    .expect("an Int is a constant"),
            )
            .expect("Int + Int builds")
    }

    /// A parameter occurring on both sides is not a wildcard: two residual
    /// sizes over the same binder are compatible only as one canonical node.
    #[test]
    fn distinct_residual_sizes_are_not_compatible() {
        let context = ParamContext::new();
        let n = context.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
        let m = context.decl_ref(ParamId::new("g", 0), "m", MetaTy::int());
        assert!(types_compatible(
            &sized(plus(&context, &n, 1)),
            &sized(plus(&context, &n, 1))
        ));
        assert!(!types_compatible(
            &sized(plus(&context, &n, 1)),
            &sized(plus(&context, &n, 2))
        ));
        // Residuals over different binders are an instance binding's to
        // relate, so the verifier does not judge them.
        assert!(types_compatible(
            &sized(plus(&context, &n, 1)),
            &sized(plus(&context, &m, 1))
        ));
        // A bound residual re-folds and then compares as a constant.
        let bound = instantiate_checked_type(
            &sized(plus(&context, &n, 1)),
            &HashMap::new(),
            &HashMap::from([(
                "n".to_string(),
                context.constant(CtValue::Int(3)).expect("closed"),
            )]),
            &HashSet::new(),
        )
        .expect("instantiation");
        assert_eq!(
            bound,
            TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::value(CtValue::Int(4))])
        );
    }

    #[test]
    fn signature_slots_and_holes_are_checked_at_the_mir_boundary() {
        let context = ParamContext::new();
        let dangling = sized(context.index_ref(0, 0, MetaTy::int()));
        assert!(
            validate_unscoped(&dangling)
                .is_err_and(|finding| finding.contains("names no enclosing binder"))
        );
        let hole = sized(context.hole(mojito_types::param_expr::HoleKind::Unbound, MetaTy::int()));
        assert!(
            validate_unscoped(&hole)
                .is_err_and(|finding| finding.contains("cannot cross into MIR"))
        );
        // A symbolic lane width crosses as a parameter expression; a hole
        // in it is the same boundary error as anywhere else.
        let symbolic = |width: mojito_types::param_expr::ParamExpr| {
            Ty::simd(
                mojito_types::types::SimdDtype::Known(mojito_ast::ast::Dtype::Int32),
                mojito_types::types::SimdWidth::Expr(
                    mojito_types::types::simd_length_converted(
                        &context,
                        "SIMDLength.__init__$ov$Int",
                        &width,
                    )
                    .expect("an Int converts"),
                ),
            )
        };
        assert!(
            validate_unscoped(&symbolic(context.decl_ref(
                mojito_types::param_expr::ParamId::new("f", 0),
                "width",
                MetaTy::int(),
            )))
            .is_ok()
        );
        assert!(
            validate_unscoped(&symbolic(
                context.hole(mojito_types::param_expr::HoleKind::Unbound, MetaTy::int())
            ))
            .is_err_and(|finding| finding.contains("cannot cross into MIR"))
        );
    }

    /// An erased argument agrees with any argument at its position of an
    /// instance of the same template, in either direction; the kept
    /// arguments still compare.
    #[test]
    fn an_erased_struct_argument_agrees_with_every_instance() {
        let pair = |name: &str, a: CtValue, b: CtValue| -> Ty {
            TyKind::Struct(SymbolRef::new(name), vec![TyArg::value(a), TyArg::value(b)]).into()
        };
        let erased = pair(
            "Pair$mono$V$REMOVED$ARG$V2",
            CtValue::RemovedArg,
            CtValue::Int(2),
        );
        let first = pair("Pair$mono$V1$V2", CtValue::Int(1), CtValue::Int(2));
        let other = pair("Pair$mono$V1$V3", CtValue::Int(1), CtValue::Int(3));
        assert!(types_compatible(&first, &erased));
        assert!(types_compatible(&erased, &first));
        assert!(!types_compatible(&other, &erased));
        assert!(!types_compatible(
            &erased,
            &pair("Other$mono$V1$V2", CtValue::Int(1), CtValue::Int(2))
        ));
    }

    #[test]
    fn a_numeric_literal_is_compatible_only_with_its_own_type() {
        let five = Ty::int_literal_of(&mojito_common::literal::IntLiteral::from(5));
        let six = Ty::int_literal_of(&mojito_common::literal::IntLiteral::from(6));
        assert!(types_compatible(&five, &five));
        assert!(!types_compatible(&five, &six));
        assert!(!types_compatible(&five, &Ty::int()));
        assert!(!types_compatible(&five, &Ty::float64()));
        assert!(!types_compatible(&Ty::int(), &five));
    }

    #[test]
    fn a_string_literal_is_compatible_only_with_its_own_type() {
        let a = Ty::string_literal_of("a");
        let b = Ty::string_literal_of("b");
        assert!(types_compatible(&a, &a));
        assert!(!types_compatible(&a, &b));
        assert!(!types_compatible(&b, &a));
        assert!(!types_compatible(&a, &Ty::new(TyKind::KgenString)));
    }
}
