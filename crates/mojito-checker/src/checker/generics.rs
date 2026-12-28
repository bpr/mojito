//! Generic parameter classification, solving, substitution, and bound checks.

use super::constraints::LACKING_EVIDENCE;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::call::CompileTimeParam;
use mojito_ast::lang_items::LangItem;
pub(super) use mojito_symbol::symbol::materialized_pack_element;
use mojito_types::ct::FuncSymbolRef;
use mojito_types::origin::{RefSig, SigOrigin};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TyKind;
use mojito_types::types::{FuncGeneratorTy, FuncTy, GenericFuncTy};
pub use mojito_types::types::{map_tyargs, substitute};

pub(super) fn unify(
    pattern: &Ty,
    actual: &Ty,
    subst: &mut TySubst,
    deduce: &dyn Fn(&Ty) -> Ty,
) -> Result<(), TypeError> {
    match pattern.kind() {
        // A `_` in the type the pattern meets leaves the parameter for the
        // call's arguments to deduce, as upstream's unbound parameter does.
        TyKind::Param { .. } if *actual.kind() == TyKind::Infer => Ok(()),
        // A generic function leaving its own parameters unbound is no
        // runtime value, so it solves no type binder; only a callable
        // binder (`F: def(Int) -> Int`) takes a function as its value.
        TyKind::Param {
            callable_bound: None,
            ..
        } if super::is_unbound_generic_function(actual) => {
            Err(super::parametric_runtime_closure(actual))
        }
        TyKind::Param { binder, .. } => {
            // An argument binds the type it materializes to, as the pin's
            // deduction materializes a `@__nonmaterializable` struct.
            let solved = deduce(actual);
            match subst.get(&binder.id) {
                None => {
                    subst.insert(binder.id.clone(), solved);
                }
                Some(existing) if *existing == solved => {}
                // A literal argument against an already-bound parameter
                // (`Pair[Float64](0.5, 1)`) materializes to the binding, as
                // it does against a concrete parameter type.
                Some(existing)
                    if actual.kind().is_numeric_literal() && coerces(actual, existing) => {}
                Some(existing) => {
                    return Err(TypeError::TypeMismatch {
                        expected: existing.to_string(),
                        found: solved.to_string(),
                        context: format!("type parameter '{}'", binder.name),
                    });
                }
            }
            Ok(())
        }
        // Recurse into a parameterized struct pattern to solve nested type
        // parameters (`Pair[T]` against `Pair[Int]` solves `T = Int`). Value
        // arguments contribute no type solution. A structural mismatch is left
        // for the caller's coercion check to report.
        struct_ty if let Some((pn, pargs)) = struct_ty.as_non_pointer_struct() => {
            // A spread of a pack against a closed element list is a whole
            // argument list, which `solve_value_args` binds: its one slot is
            // no element pattern. Against another spread it forwards that
            // pack, which the slot below binds.
            if mojito_types::types::pack_spread_argument(pargs).is_some()
                && !actual
                    .kind()
                    .as_non_pointer_struct()
                    .is_some_and(|(_, aargs)| {
                        mojito_types::types::pack_spread_argument(aargs).is_some()
                    })
            {
                return Ok(());
            }
            if let Some((an, aargs)) = actual.kind().as_non_pointer_struct()
                && pn == an
                && pargs.len() == aargs.len()
            {
                for (p, a) in pargs.iter().zip(aargs) {
                    if let (TyArg::Ty(p), TyArg::Ty(a)) = (p, a) {
                        unify(p, a, subst, deduce)?;
                    }
                }
            } else if is_span_struct_name(pn)
                && let Some(element_pattern) = pargs.iter().find_map(|argument| match argument {
                    TyArg::Ty(element) => Some(element),
                    _ => None,
                })
                && let Some(element) = list_element(actual)
            {
                // The checked analog of `Span`'s `@implicit` constructor from
                // a `List`: a `List[X]` argument solves a `Span[T, _]`
                // parameter's element (`join[T](elems: Span[T, _])` called with
                // a `List[String]`); the argument then converts as a call
                // argument does.
                unify(element_pattern, element, subst, deduce)?;
            }
            Ok(())
        }
        TyKind::Variant(pattern_alternatives) => {
            if let TyKind::Variant(actual_alternatives) = actual.kind()
                && pattern_alternatives.len() == actual_alternatives.len()
            {
                for (pattern, actual) in pattern_alternatives.iter().zip(actual_alternatives) {
                    unify(pattern, actual, subst, deduce)?;
                }
            }
            Ok(())
        }
        TyKind::Func(func) => {
            let FuncTy {
                environment: pattern_environment,
                params: pattern_params,
                ret: pattern_ret,
                error: pattern_error,
                ..
            } = &**func;

            if let Some(
                actual_func @ FuncTy {
                    environment: actual_environment,
                    params: actual_params,
                    ret: actual_ret,
                    ..
                },
            ) = actual.as_func()
            {
                if !callable_environment_coerces(actual_environment, pattern_environment) {
                    return Ok(());
                }
                for (pattern, actual) in pattern_params.iter().zip(actual_params) {
                    unify(pattern, actual, subst, deduce)?;
                }
                unify(pattern_ret, actual_ret, subst, deduce)?;
                if let Some(pattern) = pattern_error {
                    let raised = actual_func.raised_error().unwrap_or_else(Ty::never);
                    unify(pattern, &raised, subst, deduce)?;
                }
            }
            Ok(())
        }
        // A raw parameter list solves through its element
        // (`KGENParamList[type]` against `KGENParamList[Int]`).
        TyKind::ParamList(pattern_element) => match actual.kind() {
            TyKind::ParamList(element) => unify(pattern_element, element, subst, deduce),
            _ => Ok(()),
        },
        // A reference pattern solves through its referent, against another
        // reference only.
        TyKind::Ref(pattern_reference) => match actual.kind() {
            TyKind::Ref(actual_reference) => unify(
                &pattern_reference.referent,
                &actual_reference.referent,
                subst,
                deduce,
            ),
            _ => Ok(()),
        },
        // A pointer pattern solves through its pointee (`Pointer[Self.T,
        // Self.origin]` against `Pointer[Int, …]` solves `T = Int`); the
        // provenance is bound separately (constructor origin binding).
        pointer if let Some(pattern_element) = pointer.pointer_element() => {
            if let Some(element) = actual.pointer_element() {
                unify(pattern_element, element, subst, deduce)?;
            }
            Ok(())
        }
        // So does its raw `!kgen.pointer`.
        TyKind::KgenPointer {
            element: pattern_element,
            ..
        } => match actual.kind() {
            TyKind::KgenPointer { element, .. } => unify(pattern_element, element, subst, deduce),
            _ => Ok(()),
        },
        TyKind::LitRefPack {
            elements: pattern_elements,
            ..
        } => match actual.kind() {
            TyKind::LitRefPack { elements, .. } => pattern_elements
                .iter()
                .zip(elements)
                .try_for_each(|(pattern, element)| unify(pattern, element, subst, deduce)),
            _ => Ok(()),
        },
        // A projection solves through its base against the same projection
        // of another base (`I.Element` against `T.IteratorOwnedType.Element`
        // solves `I = T.IteratorOwnedType`), as the pin's deduction matches
        // an associated-type access structurally.
        TyKind::Assoc {
            base: pattern_base,
            name: pattern_name,
            args: pattern_args,
        } => {
            if let TyKind::Assoc { base, name, args } = actual.kind()
                && name == pattern_name
                && args.len() == pattern_args.len()
            {
                unify(pattern_base, base, subst, deduce)?;
                for (pattern, actual) in pattern_args.iter().zip(args) {
                    if let (TyArg::Ty(pattern), TyArg::Ty(actual)) = (pattern, actual) {
                        unify(pattern, actual, subst, deduce)?;
                    }
                }
            }
            Ok(())
        }
        // A non-parameter pattern contributes no solution; coercion is checked
        // separately by the caller.
        _ => Ok(()),
    }
}

/// Reject receiver `actual` of `func` unless it is its custom receiver type
/// `declared` (`self: Box[Int]`) up to origins, the pin's implicit
/// `identical` clauses: a placeholder pointer origin (`Pointer[U, _]`)
/// accepts any origin and mutability.
fn check_custom_receiver(func: &str, declared: &Ty, actual: &Ty) -> Result<(), TypeError> {
    let matches = match (declared.pointer_lit_ref(), actual.pointer_lit_ref()) {
        (Some(declared), Some(actual))
            if matches!(
                declared.origin.uncast(),
                mojito_types::origin::Origin::UnsafeAny { .. }
            ) =>
        {
            declared.address_space == actual.address_space
                && mojito_types::types::erase_origins(&declared.referent)
                    == mojito_types::types::erase_origins(&actual.referent)
        }
        _ => {
            mojito_types::types::erase_origins(declared)
                == mojito_types::types::erase_origins(actual)
        }
    };
    if matches {
        return Ok(());
    }
    Err(TypeError::BadCall {
        func: func.to_string(),
        reason: format!(
            "value passed to 'self' cannot be converted from '{actual}' to '{declared}'"
        ),
    })
}

/// The declaration the binder `id` belongs to, as a diagnostic names its
/// callee; `None` for a function type's slot, which no declaration owns.
pub(super) fn binder_callee(id: &ParamId) -> Option<String> {
    id.signature_depth().is_none().then(|| {
        mojito_symbol::symbol::declaration_owner_name(&id.owner)
            .unwrap_or(&id.owner)
            .to_string()
    })
}

/// Expand every spread of a variadic struct's pack in a member template type
/// (`Tuple[*Self.Ts]`, `other: Self`) to the elements a closed application
/// binds it to, whether the application spells the pack element by element
/// (`Tuple[Int, Bool]`) or as one bound list (a resolved `Pair[Int, Bool]`).
/// A type over a pack still open, or of a struct with no pack, is returned as
/// it is.
pub(super) fn expand_bound_pack(ty: &Ty, decls: &[ParamDecl], targs: &[TyArg]) -> Ty {
    match bound_pack_elements(decls, targs) {
        Some((pack, elements)) => mojito_types::types::expand_pack_spread(ty, &pack, &elements),
        None => ty.clone(),
    }
}

/// `ty` with every spread of a pack the callable itself declares expanded to
/// the elements this use solved it to.
///
/// `other: Tuple[*OtherTs]` at `OtherTs = [Int, Bool]` is `Tuple[Int,
/// Bool]`. A pack still open, or forwarded from the caller's, keeps its
/// spread.
pub(super) fn expand_solved_packs(ty: &Ty, decls: &[ParamDecl], tyargs: &[TyArg]) -> Ty {
    ParamDecl::aligned_pairs(decls, tyargs)
        .filter_map(|(decl, argument)| match (decl, argument) {
            (ParamDecl::Type { variadic: true, .. }, argument) => argument
                .type_list_elements()
                .map(|elements| (decl.id(), elements)),
            _ => None,
        })
        .fold(ty.clone(), |ty, (pack, elements)| {
            mojito_types::types::expand_pack_spread(&ty, pack, &elements)
        })
}

/// The pack a closed application of a variadic struct binds, with its
/// element types, in either spelling — the pack's own argument beside the
/// struct's other parameters (`Bad[Int, Bool]` of `Bad[T, *Ts]`), or the
/// sole pack's elements spelled positionally; `None` while the pack is open
/// (a forwarded spread) or the struct has no pack.
pub(super) fn bound_pack_elements(
    decls: &[ParamDecl],
    targs: &[TyArg],
) -> Option<(ParamId, Vec<Ty>)> {
    (decls.len() == targs.len())
        .then(|| {
            ParamDecl::aligned_pairs(decls, targs).find_map(|(decl, argument)| match decl {
                ParamDecl::Type { variadic: true, .. } => argument
                    .type_list_elements()
                    .map(|elements| (decl.id().clone(), elements)),
                _ => None,
            })
        })
        .flatten()
        .or_else(|| {
            positional_pack_binding(decls, targs).and_then(|(pack, binding)| {
                binding
                    .type_list_elements()
                    .map(|elements| (pack, elements))
            })
        })
}

/// The value-parameter bindings a resolved application implies: each
/// `ParamDecl::Value` paired with its solved `TyArg::Val` argument, and each
/// type pack with its element list, which a dependent `Ts[i]` reads.
pub(super) fn solved_value_bindings(
    decls: &[ParamDecl],
    tyargs: &[TyArg],
) -> HashMap<String, ParamExpr> {
    // A type pack's list binder is keyed as the pack, `*Ts`, whose
    // visible binder's `TypeList` binds nothing a type reads.
    ParamDecl::aligned_pairs(decls, tyargs)
        .filter(|(decl, _)| !decl.is_type_pack())
        .filter_map(|(decl, argument)| match decl {
            ParamDecl::Value { .. } | ParamDecl::Type { variadic: true, .. } => argument
                .as_expr()
                .map(|value| (decl.binder().name.to_string(), value.clone())),
            _ => None,
        })
        .collect()
}

/// Solve value parameters from a pattern/actual type pair, the value-argument
/// counterpart of [`unify`]: a pattern's residual value argument binds to the actual's value argument in the same slot (`Array[T, length]`
/// against `Array[Int, 3]` solves `length = 3`). First solution wins; a
/// structural mismatch contributes nothing, exactly like `unify`.
pub(super) fn solve_value_args(pattern: &Ty, actual: &Ty, out: &mut HashMap<String, ParamExpr>) {
    match (pattern.kind(), actual.kind()) {
        // A symbolic lane binds to the actual's own dtype (`Scalar[dt]`
        // against `Scalar[DType.int32]` solves `dt`), and a numeric literal
        // binds it at the literal's default type (`kind(3)` solves
        // `DType.int`, `kind(2.5)` `DType.float64`), as upstream materializes
        // it. A `Bool` is no SIMD but converts into `Scalar[DType.bool]`, so
        // it binds `DType.bool`. The width slot holds a `SIMDLength`, so it
        // is a struct value argument: a `SIMDLength` binder (`SIMD[dt, w]`
        // with `w: SIMDLength`) binds to the actual's length, `SIMDLength(4)`
        // for a four-lane vector, and an `Int` binder is solved from the
        // construction that converted the actual's width, `SIMDLength(w)`
        // against `SIMDLength(n)`, as at the pin. A known width, or a length
        // no conversion spells (`m`, `m + 1`, an alias), solves no `Int`
        // binder.
        // `!kgen.simd` storage solves its slots as the vector it stores, but
        // only from a slot a binder spells (`!kgen.simd<width._mlir_value,
        // dtype._mlir_value>` in a body generic over them), as the pin's
        // unifier does: a concrete or literal slot binds nothing, so
        // `SIMD(mlir_value=v._mlir_value)` over a concrete `v` infers no
        // `dtype` or `length`. A template's selection is the one every
        // instance runs; no instance re-solves its storage patterns.
        (TyKind::KgenSimd { .. }, TyKind::KgenSimd { .. }) => {
            let slots = |ty: &Ty| {
                mojito_types::types::storage_simd(ty)
                    .and_then(|vector| mojito_types::types::simd_slots(vector.kind()))
            };
            if let (Some((dtype, width)), Some((actual_dtype, actual_width))) =
                (slots(pattern), slots(actual))
            {
                // Only a slot that is a binder itself binds: a width an
                // `Int` binder converts to (`SIMD[dt, n]` over `n: Int`)
                // spells no `SIMDLength` the pin's unifier can read back.
                let dtype_binder = matches!(&actual_dtype,
                    SimdDtype::Expr(slot) if slot.as_decl_ref().is_some());
                let width_binder = matches!(&actual_width,
                    SimdWidth::Expr(slot) if slot.as_decl_ref().is_some());
                solve_simd_slot_values(
                    &dtype,
                    &width,
                    dtype_binder.then_some(actual_dtype),
                    width_binder.then_some(actual_width),
                    out,
                );
            }
        }
        // A vector of addresses solves its width as an `int` vector's
        // storage of that width would.
        (
            TyKind::KgenAddressSimd { width },
            TyKind::KgenAddressSimd {
                width: actual_width,
            },
        ) => {
            let storage = |width: &SimdWidth| -> Ty {
                TyKind::KgenSimd {
                    dtype: SimdDtype::Known(mojito_ast::ast::Dtype::Int),
                    width: width.clone(),
                }
                .into()
            };
            solve_value_args(&storage(width), &storage(actual_width), out);
        }
        // A literal's value binds an `IntLiteral[v]` or `FloatLiteral[v]`
        // pattern's binder, as a literal's text binds a `StringLiteral[v]`
        // one's through the struct arm below.
        (pattern_kind, actual_kind)
            if let Some((pattern, actual)) = pattern_kind
                .int_literal_slot()
                .zip(actual_kind.int_literal_slot())
                .or_else(|| {
                    pattern_kind
                        .float_literal_slot()
                        .zip(actual_kind.float_literal_slot())
                }) =>
        {
            if let Some(expr) = pattern.as_residual() {
                if let Some(reference) = expr.as_decl_ref() {
                    if let Some(actual) = actual.value_expr() {
                        out.entry(reference.name.to_string()).or_insert(actual);
                    }
                } else if let Some(actual) = actual.as_residual() {
                    solve_applied_args(expr, actual, out);
                }
            }
        }
        (pattern_kind, actual_kind)
            if let Some(pattern) = pattern_kind.float_literal_slot()
                && actual_kind.is_int_literal() =>
        {
            if let Some(expr) = pattern.as_residual()
                && let Some(reference) = expr.as_decl_ref()
                && let Some(value) = mojito_types::types::int_literal_as_float(actual)
            {
                out.entry(reference.name.to_string())
                    .or_insert_with(|| ParamContext::shared().argument_node(value));
            }
        }
        (kind, _) if let Some((dtype, width)) = kind.as_simd() => {
            let actual_slots = match actual.kind() {
                kind if kind.is_bool() => {
                    Some((SimdDtype::Known(Dtype::Bool), SimdWidth::Known(1)))
                }
                _ => simd_slots(actual),
            };
            if let Some((actual_dtype, actual_width)) = actual_slots {
                solve_simd_slot_values(&dtype, &width, Some(actual_dtype), Some(actual_width), out);
            }
        }
        // A pointer's address space is a value argument of its own: a
        // binder slot (`Pointer[T, _, address_space=a]`) binds to the
        // actual's space, and the pointees solve as types do.
        (pattern_kind, actual_kind)
            if let (Some((pattern_element, pattern_space)), Some((element, address_space))) =
                (pattern_kind.address_parts(), actual_kind.address_parts())
                && pattern_kind.is_pointer() == actual_kind.is_pointer()
                && std::mem::discriminant(pattern_kind) == std::mem::discriminant(actual_kind) =>
        {
            if let Some(reference) = pattern_space.expr().and_then(ParamExpr::as_decl_ref) {
                out.entry(reference.name.to_string())
                    .or_insert_with(|| address_space.parameter());
            }
            solve_value_args(pattern_element, element, out);
        }
        // A spread of a pack that is still a parameter (`Tuple[*Self.Ts]`
        // against `Tuple[Int, Bool]`, the fieldwise constructor of a variadic
        // struct) binds the pack to the actual's whole element list, whether
        // the actual spells it element by element or as one bound pack. A
        // pack forwarded from another still-open pack solves nothing here.
        (TyKind::Struct(pn, pargs), TyKind::Struct(an, aargs))
            if let Some(TyKind::Param { binder, .. }) =
                (mojito_types::types::pack_spread_argument(pargs)).map(Ty::kind)
                && mojito_types::types::pack_spread_argument(aargs).is_none()
                && (pn == an
                    || (pn == LangItem::Tuple.linked()
                        && mojito_types::types::tuple_elements(actual).is_some())) =>
        {
            // A public Tuple actual may already be spelled by its concrete
            // specialization symbol (a later discovery round); its retained
            // element types are the list either way.
            let type_list = |types: Vec<Ty>| {
                let context = ParamContext::shared();
                context.argument_node(context.type_list(types))
            };
            let elements = match aargs.as_slice() {
                [argument] if argument.type_list_elements().is_some() => {
                    argument.as_expr().cloned()
                }
                _ if pn == LangItem::Tuple.linked() => mojito_types::types::tuple_elements(actual)
                    .map(|types| type_list(types.into_iter().cloned().collect())),
                _ => aargs
                    .iter()
                    .map(|argument| match argument {
                        TyArg::Ty(ty) => Some(ty.clone()),
                        TyArg::Val(_) | TyArg::Origin(..) => None,
                    })
                    .collect::<Option<Vec<_>>>()
                    .map(type_list),
            };
            if let Some(elements) = elements {
                out.entry(binder.name.trim_start_matches('*').to_string())
                    .or_insert(elements);
            }
        }
        (TyKind::Struct(pn, pargs), TyKind::Struct(an, aargs))
            if pn == an && pargs.len() == aargs.len() =>
        {
            for (p, a) in pargs.iter().zip(aargs) {
                match (p, a) {
                    // A direct reference binds. Any other residual (`n + 1`
                    // against `4`) is an equation this solver leaves alone:
                    // the substituted signature compares canonically later.
                    (p, TyArg::Val(value)) if let Some(expr) = p.as_residual() => {
                        if let Some(reference) = expr.as_decl_ref() {
                            out.entry(reference.name.to_string())
                                .or_insert_with(|| value.clone());
                        } else if let Some(actual) = a.as_residual() {
                            solve_applied_args(expr, actual, out);
                        }
                    }
                    (TyArg::Ty(p), TyArg::Ty(a)) => solve_value_args(p, a, out),
                    _ => {}
                }
            }
        }
        (TyKind::Ref(pattern_reference), TyKind::Ref(actual_reference)) => {
            if let Some(reference) = pattern_reference
                .address_space
                .expr()
                .and_then(ParamExpr::as_decl_ref)
            {
                out.entry(reference.name.to_string())
                    .or_insert_with(|| actual_reference.address_space.parameter());
            }
            solve_value_args(&pattern_reference.referent, &actual_reference.referent, out);
        }
        (TyKind::Ref(pattern_reference), _) => {
            solve_value_args(&pattern_reference.referent, actual, out);
        }
        _ => {}
    }
}

/// Replace every `TyKind::SelfType` in `ty` with `replacement` (the conforming
/// struct type, or a bounded `T`). Recurses into struct/function types.
pub(super) fn substitute_self(ty: &Ty, replacement: &Ty) -> Ty {
    match ty.kind() {
        TyKind::SelfType => replacement.clone(),
        TyKind::Param {
            binder,
            bounds,
            callable_bound,
            trait_param,
        } => TyKind::Param {
            binder: binder.clone(),
            bounds: bounds.clone(),
            callable_bound: callable_bound
                .as_ref()
                .map(|bound| substitute_self(bound, replacement)),
            trait_param: trait_param.clone(),
        }
        .into(),
        struct_ty if let Some((name, args)) = struct_ty.as_non_pointer_struct() => {
            ty.reusing(TyKind::Struct(
                name.clone(),
                map_tyargs(args, |t| substitute_self(t, replacement)),
            ))
        }
        TyKind::Dependent(dependent) => dependent.map_types(|ty| substitute_self(ty, replacement)),
        TyKind::ComptimeList(elem) => {
            TyKind::ComptimeList(substitute_self(elem, replacement)).into()
        }
        TyKind::ParamList(elem) => TyKind::ParamList(substitute_self(elem, replacement)).into(),
        TyKind::Tuple(elems) => TyKind::Tuple(
            elems
                .iter()
                .map(|t| substitute_self(t, replacement))
                .collect(),
        )
        .into(),
        TyKind::RuntimePack(elems) => TyKind::RuntimePack(
            elems
                .iter()
                .map(|t| substitute_self(t, replacement))
                .collect(),
        )
        .into(),
        TyKind::VariadicPack(element) => {
            TyKind::VariadicPack(substitute_self(element, replacement)).into()
        }
        TyKind::Variant(alternatives) => TyKind::Variant(
            alternatives
                .iter()
                .map(|ty| substitute_self(ty, replacement))
                .collect(),
        )
        .into(),
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&mojito_types::origin::RefTy {
                referent: substitute_self(&reference.referent, replacement),
                ..reference
            })
        }
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(substitute_self(element, replacement), address_space.clone()),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = substitute_self(&reference.referent, replacement);
            TyKind::Ref(reference).into()
        }
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => TyKind::LitRefPack {
            elements: elements
                .iter()
                .map(|element| substitute_self(element, replacement))
                .collect(),
            origin: origin.clone(),
            mutability: mutability.clone(),
        }
        .into(),
        TyKind::Assoc { base, name, args } => TyKind::Assoc {
            base: substitute_self(base, replacement),
            name: name.clone(),
            args: map_tyargs(args, |t| substitute_self(t, replacement)),
        }
        .into(),
        TyKind::Func(func) => TyKind::Func(Box::new(
            func.map_types(|ty| substitute_self(ty, replacement)),
        ))
        .into(),
        TyKind::Overload(candidates) => TyKind::Overload(
            candidates
                .iter()
                .map(|candidate| substitute_self(candidate, replacement))
                .collect(),
        )
        .into(),
        _ => ty.clone(),
    }
}

/// What a function value reads: a binding in scope (`twice`), or a static
/// method reached through its struct (`S.st`, `P[Int].st`), upstream's
/// overload set for that attribute of the struct type, read at the
/// instance's `receiver` arguments (none for a non-parametric struct).
#[derive(Clone, Copy)]
pub(super) enum CallableValueSource<'n> {
    Binding(&'n str),
    Static {
        owner: &'n str,
        method: &'n str,
        receiver: &'n [TyArg],
    },
}

/// The bindings concrete resolution of a parameterized associated type
/// substitutes into its symbolic template: type parameters by name (the
/// enclosing struct's and the member's), value parameters by binder identity
/// (`ids`) or else by name, and origin parameters by `OriginParamId`.
pub(super) struct AssocBindings {
    pub types: TySubst,
    pub values: HashMap<String, ParamExpr>,
    pub ids: mojito_types::param_expr::ParamBindings,
    pub origins: HashMap<u32, mojito_types::origin::Origin>,
}

/// Substitute a parameterized associated type's template with concrete
/// arguments, every binder at once. Origin parameters (`Origin::Param`) are
/// replaced first, while the template names only its own: an origin id is a
/// slot number, so a type argument's binder of the same number (an enclosing
/// clone's) must not be reached. Residual value arguments go next, for the same reason: they bind by name, and a
/// type argument may hold another application of the same struct
/// (`Pointer[Pointer[T, o, address_space=a], …]`), whose binders share
/// those names. Types are substituted last, with the ordinary type
/// substitution.
pub(super) fn substitute_assoc(ty: &Ty, bindings: &AssocBindings) -> Ty {
    let bound = mojito_types::types::bind_origin_params(ty, &bindings.origins);
    let mut values = bindings.ids.clone();
    values.bind_named_values(&bindings.values);
    substitute(&substitute_values(&bound, &values), &bindings.types)
}

/// `ty` with every origin argument naming an explicitly bound origin
/// binder rebound to that origin, a pointer's included, and each bound
/// binder's `mut` at the mutability `binder_mutability` gives the bound
/// origin, as upstream infers the binder's `mut` with the origin its
/// bracket binds ([`super::origins::OriginBindings::inferred`]).
pub(super) fn bind_struct_origins(
    ty: &Ty,
    tails: &HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
    binder_mutability: super::origins::BinderMutability<'_>,
) -> Ty {
    super::origins::substitute_struct_origins(
        ty,
        &super::origins::OriginBindings::inferred(tails.clone(), binder_mutability),
    )
}

fn substitute_values(ty: &Ty, bindings: &mojito_types::param_expr::ParamBindings) -> Ty {
    let recur = |t: &Ty| substitute_values(t, bindings);
    let context = ParamContext::shared();
    let space = |slot: &mojito_types::types::AddressSpaceSlot| {
        slot.map_or_keep(|space| context.replace(space, bindings))
    };
    let mutability = |mutability: &mojito_types::origin::Mutability| {
        mutability.replaced(|read| context.replace(read, bindings).ok())
    };
    let map_args = |args: &[TyArg]| -> Vec<TyArg> {
        args.iter()
            .map(|argument| match argument {
                TyArg::Ty(inner) => TyArg::Ty(recur(inner)),
                argument @ TyArg::Val(_) => {
                    mojito_types::types::replace_argument_parameters(&context, argument, bindings)
                        .unwrap_or_else(|_| argument.clone())
                }
                TyArg::Origin(origin, kind) => TyArg::Origin(origin.clone(), *kind),
            })
            .collect()
    };
    match ty.kind() {
        struct_ty if let Some((name, args)) = struct_ty.as_non_pointer_struct() => {
            TyKind::Struct(name.clone(), map_args(args)).into()
        }
        TyKind::Assoc { base, name, args } => TyKind::Assoc {
            base: recur(base),
            name: name.clone(),
            args: map_args(args),
        }
        .into(),
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&mojito_types::origin::RefTy {
                referent: recur(&reference.referent),
                address_space: space(&reference.address_space),
                mutability: mutability(&reference.mutability),
                ..reference
            })
        }
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(recur(element), space(address_space)),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = recur(&reference.referent);
            reference.address_space = space(&reference.address_space);
            reference.mutability = mutability(&reference.mutability);
            TyKind::Ref(reference).into()
        }
        TyKind::LitRefPack {
            elements,
            origin,
            mutability: own,
        } => TyKind::LitRefPack {
            elements: elements.iter().map(recur).collect(),
            origin: origin.clone(),
            mutability: mutability(own),
        }
        .into(),
        TyKind::Tuple(elements) => TyKind::Tuple(elements.iter().map(recur).collect()).into(),
        TyKind::RuntimePack(elements) => {
            TyKind::RuntimePack(elements.iter().map(recur).collect()).into()
        }
        TyKind::VariadicPack(element) => TyKind::VariadicPack(recur(element)).into(),
        TyKind::Variant(alternatives) => {
            TyKind::Variant(alternatives.iter().map(recur).collect()).into()
        }
        TyKind::ComptimeList(element) => TyKind::ComptimeList(recur(element)).into(),
        TyKind::ParamList(element) => TyKind::ParamList(recur(element)).into(),
        // A dependent type keeps what its bound references closed (`Ts[idx]`
        // at `idx = 0` is `Ts[0]` while `Ts` stays open).
        TyKind::Dependent(_) => {
            let resolved = mojito_types::types::replace_parameters(&context, ty, bindings, 0)
                .unwrap_or_else(|_| ty.clone());
            match resolved.kind() {
                TyKind::Dependent(dependent) => dependent.map_types(recur),
                _ => recur(&resolved),
            }
        }
        // A raw origin's symbolic mutability reads the bound `Bool`
        // (`_LitOriginTypeOfMut[m]` is `!lit.origin<m>`).
        TyKind::LitOrigin(mutability) => TyKind::LitOrigin(
            mutability
                .try_map(|mutability| context.replace(mutability, bindings))
                .unwrap_or_else(|_| mutability.clone()),
        )
        .into(),
        // A callable contract closes over the parameters its signature
        // names, its own binders excepted (`def(Scalar[Self.dtype])`), and
        // an existential over a trait-valued binder (`Some[Self.Tr]`) is
        // bounded by the trait it binds.
        kind if kind.callable().is_some()
            || matches!(
                kind,
                TyKind::Param {
                    trait_param: Some(_),
                    ..
                }
            ) =>
        {
            mojito_types::types::replace_parameters(&context, ty, bindings, 0)
                .unwrap_or_else(|_| ty.clone())
        }
        // A symbolic lane dtype or width closes the same way and
        // re-canonicalizes (`Scalar[Self.dt]` at `dt = DType.int` is `Int`).
        // A symbolic literal value closes the same way.
        kind if (kind.is_simd()
            || kind.string_literal_value().is_some()
            || kind.is_numeric_literal()
            || matches!(kind, TyKind::KgenSimd { .. } | TyKind::PopArray { .. }))
            && mojito_types::types::is_symbolic(ty) =>
        {
            mojito_types::types::replace_parameters(&context, ty, bindings, 0)
                .unwrap_or_else(|_| ty.clone())
        }
        _ => ty.clone(),
    }
}

/// The struct's type pack lists a receiver binds to a caller's pack still
/// open (`VariadicPack[..., *Ts]`), each bound to that pack's own list, so a
/// member type computed from the list (`variadic_ptr_map` of `Self.Ts`)
/// names the caller's pack.
fn forwarded_pack_lists(
    decls: &[ParamDecl],
    targs: &[TyArg],
) -> mojito_types::param_expr::ParamBindings {
    let context = ParamContext::shared();
    let mut bindings = mojito_types::param_expr::ParamBindings::new();
    for (decl, argument) in ParamDecl::aligned_pairs(decls, targs) {
        if let (ParamDecl::Type { variadic: true, .. }, TyArg::Ty(spread)) = (decl, argument)
            && let Some(TyKind::Param {
                binder,
                bounds,
                trait_param,
                ..
            }) = mojito_types::types::pack_spread(std::slice::from_ref(spread)).map(Ty::kind)
        {
            bindings.bind(
                decl.id().clone(),
                context.decl_ref(
                    binder.id.clone(),
                    &binder.name,
                    mojito_types::param_expr::MetaTy::type_pack_of(bounds, trait_param.as_deref()),
                ),
            );
        }
    }
    bindings
}

/// Solve value parameters from the arguments of one function's application
/// (`h(n)` against `h(2)` solves `n = 2`, `G[n].f()` against `G[2].f()` the
/// same through the instance), as the pin unifies a call in the parameter
/// domain argument by argument. A struct value a builtin `__init__` folds
/// to is matched by the construction it folded from, as the pin infers
/// through the call and not through the fields. Two canonical operator
/// nodes unify the same way, node by node (`w * 2` against `n * 2` solves
/// `w = n`); the solver never inverts an operation, so `w * 2` against `4`
/// solves nothing. First solution wins; any other pair of expressions
/// contributes nothing.
fn solve_applied_args(
    pattern: &ParamExpr,
    actual: &ParamExpr,
    out: &mut HashMap<String, ParamExpr>,
) {
    let construction = |expr: &ParamExpr| match expr.kind() {
        ParamKind::StructValue { spelling, .. } => spelling.0.clone(),
        _ => expr.clone(),
    };
    let (pattern, actual) = (construction(pattern), construction(actual));
    if matches!(
        (pattern.kind(), actual.kind()),
        (ParamKind::Op { .. }, ParamKind::Op { .. })
    ) {
        let mut solved = HashMap::new();
        if unify_operator_pattern(&pattern, &actual, &mut solved) {
            for (name, value) in solved {
                out.entry(name).or_insert(value);
            }
        }
        return;
    }
    let (
        ParamKind::Apply { function, args, .. },
        ParamKind::Apply {
            function: applied,
            args: actuals,
            ..
        },
    ) = (pattern.kind(), actual.kind())
    else {
        return;
    };
    if function != applied || args.len() != actuals.len() {
        return;
    }
    for (arg, actual) in args.iter().zip(actuals) {
        match (arg.kind(), actual.kind()) {
            (ParamKind::DeclRef(reference), _) => {
                out.entry(reference.name.to_string())
                    .or_insert_with(|| ParamContext::shared().argument_node(actual.clone()));
            }
            (
                ParamKind::TypeShape(pattern),
                ParamKind::TypeShape(actual) | ParamKind::Constant(CtValue::Type(actual)),
            ) => solve_value_args(pattern, actual, out),
            _ => solve_applied_args(arg, actual, out),
        }
    }
}

/// Unify a canonical operator pattern with an actual node by node: the same
/// operator and arity, a binder operand binding its actual (consistently,
/// when it occurs twice), a nested operator unifying recursively, and every
/// other operand equal to its actual. A mismatch anywhere fails the whole
/// pattern, which then binds nothing.
fn unify_operator_pattern(
    pattern: &ParamExpr,
    actual: &ParamExpr,
    solved: &mut HashMap<String, ParamExpr>,
) -> bool {
    if let Some(reference) = pattern.as_decl_ref() {
        return match solved.entry(reference.name.to_string()) {
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(ParamContext::shared().argument_node(actual.clone()));
                true
            }
            std::collections::hash_map::Entry::Occupied(slot) => {
                *slot.get() == ParamContext::shared().argument_node(actual.clone())
            }
        };
    }
    match (pattern.kind(), actual.kind()) {
        (
            ParamKind::Op { op, operands },
            ParamKind::Op {
                op: actual_op,
                operands: actuals,
            },
        ) => {
            op == actual_op
                && operands.len() == actuals.len()
                && operands
                    .iter()
                    .zip(actuals)
                    .all(|(operand, actual)| unify_operator_pattern(operand, actual, solved))
        }
        _ => pattern == actual,
    }
}

/// Solve a SIMD pattern's `dtype` and `length` binders from the actual's
/// slots; a slot given as `None` binds nothing.
fn solve_simd_slot_values(
    dtype: &SimdDtype,
    width: &SimdWidth,
    actual_dtype: Option<SimdDtype>,
    actual_width: Option<SimdWidth>,
    out: &mut HashMap<String, ParamExpr>,
) {
    let context = ParamContext::shared();
    if let SimdDtype::Expr(lane) = dtype
        && let Some(reference) = lane.as_decl_ref()
        && let Some(actual_dtype) = actual_dtype
    {
        let value = match actual_dtype {
            SimdDtype::Known(dtype) => {
                context.value_argument(mojito_types::types::dtype_value(dtype))
            }
            SimdDtype::Expr(expr) => match expr.require_constant() {
                Ok(value) => context.value_argument(value),
                Err(_) => context.argument_node(expr),
            },
        };
        out.entry(reference.name.to_string()).or_insert(value);
    }
    let (SimdWidth::Expr(length), Some(actual_width)) = (width, actual_width) else {
        return;
    };
    if let Some(reference) = length.as_decl_ref() {
        let value = match actual_width {
            SimdWidth::Known(count) => {
                context.value_argument(mojito_types::types::simd_length_value(count))
            }
            SimdWidth::Expr(actual) => context.argument_node(actual),
        };
        out.entry(reference.name.to_string()).or_insert(value);
    } else if let SimdWidth::Expr(actual) = &actual_width {
        solve_applied_args(length, actual, out);
    }
}

/// Callable specialization and method-generic instantiation moved from `checker.rs`.
impl Checker<'_> {
    /// The origin binder `name` names in the declared list `params`,
    /// classified by its annotation's resolved type as the check classifies
    /// the list ([`Self::origin_binder_at`]): its [`ParamDecl::Origin`] and
    /// the [`OriginParamId`](mojito_types::origin::OriginParamId) its
    /// position in `params` is. An `OriginSet` binder is one too.
    pub(super) fn origin_binder(
        &self,
        params: &[mojito_ast::ast::TypeParam],
        name: &str,
    ) -> Option<(ParamDecl, mojito_types::origin::OriginParamId)> {
        params
            .iter()
            .enumerate()
            .filter(|(_, param)| param.name == name)
            .find_map(|(index, _)| {
                self.origin_binder_at(params, index).map(|decl| {
                    (
                        decl,
                        mojito_types::origin::OriginParamId(
                            u32::try_from(index).unwrap_or(u32::MAX),
                        ),
                    )
                })
            })
    }

    /// The [`ParamDecl::Origin`] `params[index]` declares, `None` for any
    /// other binder: its annotation resolves with its siblings in scope, so
    /// an `Origin[mut=m]` names its list's `m` wherever the list is read.
    pub(super) fn origin_binder_at(
        &self,
        params: &[mojito_ast::ast::TypeParam],
        index: usize,
    ) -> Option<ParamDecl> {
        let param = params.get(index)?;
        self.push_empty_param_scope();
        let unresolved: Vec<&str> = params
            .iter()
            .filter(|sibling| sibling.name != param.name && !sibling.name.starts_with('*'))
            .map(|sibling| sibling.name.as_str())
            .filter(|name| self.value_parameter_in_scope(name).is_none())
            .collect();
        if let Some(scope) = self.param_scopes.borrow_mut().values.last_mut() {
            for name in unresolved {
                scope.insert(
                    name.to_string(),
                    ParamContext::shared().decl_ref(
                        ParamRef::unbound(name).id,
                        name,
                        MetaTy::Value(Ty::bool()),
                    ),
                );
            }
        }
        // The raw sibling its `_mlir_origin` names is an origin binder too,
        // declared ahead of it.
        let raw: Vec<ParamDecl> = params[..index]
            .iter()
            .enumerate()
            .filter(|(_, sibling)| {
                param.type_keyword_name("_mlir_origin").as_ref() == Some(&sibling.name)
            })
            .filter_map(|(slot, sibling)| {
                self.origin_binder_decl(sibling, slot, ParamId::new("$origin_binder", slot))
                    .ok()
                    .flatten()
            })
            .collect();
        let outer = self.classifying_param_decls.replace(raw);
        let decl = self
            .origin_binder_decl(param, index, ParamId::new("$origin_binder", index))
            .ok()
            .flatten();
        self.classifying_param_decls.replace(outer);
        self.pop_param_scope();
        // Leave no dead value level behind: a caller writing into the
        // innermost value scope writes into its own.
        let mut scopes = self.param_scopes.borrow_mut();
        let depth = scopes.types.len();
        scopes.values.truncate(depth);
        scopes.packs.truncate(depth);
        decl
    }

    /// The index among `params` of the origin binder whose mutability the
    /// `mut=` binder `binder` names, as [`ParamDecl::governing_origin_position`]
    /// finds it in a classified list: the first origin binder naming it that
    /// is no raw `_mlir_origin` binder
    /// ([`mojito_ast::ast::TypeParam::is_raw_origin_binder`]).
    pub(super) fn governing_origin_at(
        &self,
        params: &[mojito_ast::ast::TypeParam],
        binder: &str,
    ) -> Option<usize> {
        (0..params.len()).find(|candidate| {
            !params[*candidate].is_raw_origin_binder(params)
                && matches!(
                    self.origin_binder_at(params, *candidate),
                    Some(ParamDecl::Origin {
                        mutability: OriginMutability::Binder(named),
                        ..
                    }) if *named.name == *binder
                )
        })
    }

    /// Whether `params[index]` is origin metadata, which instances and calls
    /// infer from places rather than bind by position: an origin binder
    /// ([`Self::origin_binder_at`]), or the value binder a sibling origin
    /// binder names as its mutability (`m: Bool, //, o: Origin[mut=m]`), as
    /// [`ParamDecl::is_argument_binder`] reads a classified list.
    pub(super) fn is_origin_metadata(
        &self,
        params: &[mojito_ast::ast::TypeParam],
        index: usize,
    ) -> bool {
        let Some(param) = params.get(index) else {
            return false;
        };
        self.origin_binder_at(params, index).is_some()
            || (0..params.len()).filter(|peer| *peer != index).any(|peer| {
                matches!(
                    self.origin_binder_at(params, peer),
                    Some(ParamDecl::Origin {
                        mutability: OriginMutability::Binder(binder),
                        ..
                    }) if *binder.name == *param.name
                )
            })
    }

    /// Whether any binder of `params` is origin metadata
    /// ([`Self::is_origin_metadata`]).
    pub(super) fn declares_origin_metadata(&self, params: &[mojito_ast::ast::TypeParam]) -> bool {
        (0..params.len()).any(|index| self.is_origin_metadata(params, index))
    }

    /// Substitute a member template type at a receiver's type arguments: type
    /// parameters via [`substitute`], value parameters via the receiver's
    /// `TyArg::Val` bindings — `other: Self` on an `Array[Int, 3]` receiver
    /// becomes `Array[Int, 3]`, not `Array[Int, length]`.
    pub(super) fn substitute_at(&self, ty: &Ty, info: &StructInfo, targs: &[TyArg]) -> Ty {
        self.substitute_at_with(ty, info, targs, None)
    }

    /// A member's `*args` collector element at a receiver's type arguments:
    /// a bare struct pack (`*b: *Self.Ts`) closed by the receiver is the runtime
    /// pack of its elements, as a method-level pack solved from the call is. A
    /// caller's pack bound whole (`V[*Ts]`) is the struct's pack there, so it
    /// carries the struct pack's declared bounds, which a spread of the caller's
    /// collector must match exactly.
    pub(super) fn substitute_variadic_at(&self, ty: &Ty, info: &StructInfo, targs: &[TyArg]) -> Ty {
        let TyKind::Param { binder, .. } = ty.kind() else {
            return self.substitute_at(ty, info, targs);
        };
        let Some(declared) = info.params.decls().iter().find_map(|decl| match decl {
            ParamDecl::Type {
                id,
                bounds,
                variadic: true,
                ..
            } if *id == binder.id => Some(bounds),
            _ => None,
        }) else {
            return self.substitute_at(ty, info, targs);
        };
        let retyped = |element: &mut Ty| {
            if matches!(element.kind(), TyKind::Param { binder, .. } if binder.name.starts_with('*'))
            {
                element.update(|kind| {
                    if let TyKind::Param { bounds, .. } = kind {
                        bounds.clone_from(declared);
                    }
                });
            }
        };
        if let Some((_, mut elements)) =
            bound_pack_elements(&info.decls(), &info.view_arguments(targs))
        {
            if let [element] = elements.as_mut_slice() {
                retyped(element);
            }
            TyKind::RuntimePack(elements).into()
        } else {
            let mut element = self.substitute_at(ty, info, targs);
            retyped(&mut element);
            element
        }
    }

    /// [`Self::substitute_at`] for a member of the instance `targs` names (a
    /// receiver's type, or a static call's explicit `View[o]`): the
    /// instance's origin tail binds the struct's origin binders in pointer
    /// provenances too, so `get` declared `-> Pointer[T, Self.o]` on a
    /// `View[origin_of(x)]` names `origin_of(x)`, as upstream substitutes
    /// every parameter of the instance type into the member's signature. A
    /// slot holding an `ImmOrigin(...)` cast binds immutably, as the cast's
    /// `mut=False` does upstream.
    pub(super) fn substitute_at_instance(&self, ty: &Ty, info: &StructInfo, targs: &[TyArg]) -> Ty {
        self.substitute_at_with(
            ty,
            info,
            targs,
            Some(&|_, origin| self.bound_origin_mutability(origin)),
        )
    }

    /// [`Self::substitute_at`], deciding each bound binder's `mut` the
    /// instance leaves open by `binder_mutability` when given (see
    /// [`Self::substitute_at_instance`]), else by the bound origin alone; a
    /// pointer whose `mut` reads a binder still undecided keeps that binder.
    /// Every parameter of the instance binds at once, each origin's `mut=`
    /// binder among them ([`Self::bind_instance_mutabilities`]), as
    /// upstream substitutes the whole instance into a member's type.
    fn substitute_at_with(
        &self,
        ty: &Ty,
        info: &StructInfo,
        targs: &[TyArg],
        binder_mutability: Option<super::origins::BinderMutability<'_>>,
    ) -> Ty {
        let view = info.view_arguments(targs);
        let expanded = expand_bound_pack(ty, &info.decls(), &view);
        // The receiver's origin tail binds the struct's own origin binders in
        // struct-typed positions (`other: Self`, `-> Self`, a `RefBox[Self.o]`
        // parameter), so a member instantiated on `P[origin_of(xs)]` names that
        // origin where its declaration names `Self.o`. It binds the declaration
        // before the type arguments go in: a caller's origin binder inside a type
        // argument (`Span[Span[Int, o], _]`) shares the id space of the struct's
        // own slots, and must not be captured by them.
        let mut tails = info.instance_substitution(targs);
        if let Some(binder_mutability) = binder_mutability {
            tails.infer_mutabilities(binder_mutability);
        }
        tails.infer_mutabilities(&|_, origin| self.rooted_binder_mutability(origin));
        let bound = substitute_struct_origins(&expanded, &tails);
        let bound = self.bind_instance_mutabilities(&bound, info, targs);
        substitute_assoc(
            &bound,
            &AssocBindings {
                types: struct_subst(info.params.decls(), &view),
                values: solved_value_bindings(info.params.decls(), targs),
                ids: forwarded_pack_lists(&info.decls(), &view),
                origins: HashMap::new(),
            },
        )
    }

    /// `ty`, a member or field type of the struct `info`, with each origin
    /// `mut=` binder the struct declares bound as its instance `targs`
    /// binds it ([`Self::instance_mutability_bindings`]) and each one it
    /// leaves unsolved kept unsolved in every slot that reads it: the
    /// value-binding companion of a receiver's
    /// type substitution (`struct_subst`), as upstream substitutes every
    /// parameter of the instance at once.
    pub(super) fn bind_instance_mutabilities(
        &self,
        ty: &Ty,
        info: &StructInfo,
        targs: &[TyArg],
    ) -> Ty {
        let mut bindings = mojito_types::param_expr::ParamBindings::new();
        let open = self.instance_mutability_bindings(info, targs, &mut bindings);
        self.defer_mutability_reads(&substitute_values(ty, &bindings), &open)
    }

    /// Bind into `bindings` each origin `mut=` binder the struct `info`
    /// declares as its instance `targs` binds it: to the instance's own
    /// argument when it holds one (neither unsolved nor the binder's own
    /// read inside its declaration), else to the mutability the instance's governed
    /// origin decides ([`Self::origin_mutability_slot`]), as
    /// `Origin[mut=mut]` ties the two. A binder neither decides is listed
    /// open, for [`Self::defer_mutability_reads`] to leave unsolved as its
    /// origin is.
    pub(super) fn instance_mutability_bindings(
        &self,
        info: &StructInfo,
        targs: &[TyArg],
        bindings: &mut mojito_types::param_expr::ParamBindings,
    ) -> Vec<mojito_types::param_expr::ParamId> {
        let params = info.params.decls();
        let whole = targs.len() == params.len();
        let origins: Vec<_> = ParamDecl::instance_origins(params, targs).collect();
        let mut open = Vec::new();
        for decl in ParamDecl::mutability_binders(params) {
            let own = params
                .iter()
                .position(|candidate| candidate.id() == decl.id())
                .filter(|_| whole)
                .map(|index| &targs[index])
                .filter(|argument| {
                    argument.is_value() && !argument.is_unsolved() && !argument.leaves_open(decl)
                })
                .cloned();
            let value = own.or_else(|| {
                let governed = ParamDecl::governing_origin(params, decl.id())?;
                let (_, origin) = origins.iter().find(|(id, _)| *id == governed)?;
                self.slot_mutability(origin, None).map(TyArg::expr)
            });
            let read = value.and_then(|value| value.value_expr());
            match read {
                Some(read) => bindings.bind(decl.id().clone(), read),
                None => open.push(decl.id().clone()),
            }
        }
        open
    }

    /// The mutability a parametric origin binder (`Origin[mut=mut]`) takes
    /// when bound to `origin`: an `ImmOrigin(...)` cast's `False`, a
    /// place's owner's, the one the receiver's convention gives
    /// ([`Self::argument_mutability`]), a projection's base's, an untracked
    /// or static origin's own, a caller's own binder's declared one
    /// (itself, when that is parametric too), or its pack origin's.
    pub(super) fn bound_origin_mutability(
        &self,
        origin: &mojito_types::origin::Origin,
    ) -> Option<mojito_types::origin::Mutability> {
        use mojito_types::origin::{Mutability, Origin};
        match origin {
            Origin::MutCast(..) => origin.static_mutability().map(Mutability::of),
            Origin::Place(place) => Some(self.owner_reference_mutability(place.root)),
            Origin::SelfParam => self.argument_mutability("self"),
            // An interior or subtree projection keeps its base's `mut`, and
            // `origin_of(o)` is `o`'s storage.
            Origin::Projected(base, _) => self.bound_origin_mutability(base),
            Origin::Of(id) => self.bound_origin_mutability(&Origin::Param(*id)),
            Origin::Untracked { mutable } | Origin::UnsafeAny { mutable } => {
                Some(Mutability::of(*mutable))
            }
            Origin::Static => Some(Mutability::Immutable),
            // A union is mutable only when every member is.
            Origin::Union(members) => {
                members
                    .iter()
                    .try_fold(Mutability::Mutable, |union, member| {
                        match self.bound_origin_mutability(member)? {
                            Mutability::Mutable => Some(union),
                            Mutability::Immutable => Some(Mutability::Immutable),
                            Mutability::Param(_) => None,
                        }
                    })
            }
            // A collector's pack origin is `Origin[mut=elt_is_mutable]`, which
            // a `read` collector, the only `VariadicPack` one, binds `False`.
            Origin::Param(id) if id.is_pack_binder() => Some(Mutability::Immutable),
            // A sibling of the list being classified is declared already.
            Origin::Param(id) => {
                let sibling = self
                    .classifying_param_decls
                    .borrow()
                    .iter()
                    .find(|decl| matches!(decl, ParamDecl::Origin { origin, .. } if origin == id))
                    .cloned();
                sibling
                    .or_else(|| self.origin_binder_at(&self.enclosing_type_params, id.0 as usize))
                    .and_then(|decl| self.declared_origin_mutability(&decl, *id))
                    .or_else(|| self.enclosing_origin_mutability(*id))
            }
            Origin::Unbound => None,
        }
    }

    /// A method call's `Pointer[mut=m, T, o.unsafe_mut_cast[m]()]` result
    /// whose `m` stays symbolic (a generic body's `p.unsafe_mut_cast[m]()`),
    /// as the pointer to `o` at the mutability `o` alone has: a pointer's
    /// `mut` names no value parameter. Any other type is `ty`.
    pub(super) fn settle_symbolic_cast_pointer(&self, ty: Ty) -> Ty {
        let TyKind::Struct(name, args) = ty.kind() else {
            return ty;
        };
        let [
            TyArg::Val(_),
            TyArg::Ty(element),
            TyArg::Origin(origin, ..),
            space @ TyArg::Val(_),
        ] = args.as_slice()
        else {
            return ty;
        };
        if name != LangItem::Pointer.linked() || origin.symbolic_cast_mutability().is_none() {
            return ty;
        }
        let base = origin.uncast();
        self.bound_origin_mutability(base)
            .and_then(|mutability| base.canonical_pointer_parts(&mutability))
            .zip(mojito_types::types::AddressSpaceSlot::of_argument(space))
            .map_or_else(
                || ty.clone(),
                |((origin, mutability), address_space)| {
                    Ty::pointer_from_lit_ref(&mojito_types::origin::RefTy {
                        referent: element.clone(),
                        origin,
                        mutability,
                        address_space,
                    })
                },
            )
    }

    /// `ty` with each origin argument cast to the mutability its base
    /// already has folded to the base ([`Self::fold_origin_mut_cast`]), as
    /// upstream's cast of an `Origin[mut=m]` value to `m` is that value: a
    /// struct type converts between the two slots only then.
    pub(super) fn fold_origin_mut_casts(&self, ty: &Ty) -> Ty {
        mojito_types::types::map_origins(ty, &|origin| self.fold_origin_mut_cast(origin))
    }

    /// Whether `origin` is an `Origin[mut=False]` value: a place whose owner
    /// in scope is read-only, a binder declared `mut=False`, a cast, an
    /// immutable builtin origin, or a union with an immutable member.
    pub(super) fn origin_is_immutable(&self, origin: &mojito_types::origin::Origin) -> bool {
        use mojito_types::origin::{Mutability, Origin};
        match origin {
            Origin::Static
            | Origin::Untracked { mutable: false }
            | Origin::UnsafeAny { mutable: false } => true,
            Origin::Place(place) if self.owner_scope(place.root).is_none() => false,
            Origin::Union(members) => members
                .iter()
                .any(|member| self.origin_is_immutable(member)),
            _ => self.bound_origin_mutability(origin) == Some(Mutability::Immutable),
        }
    }

    /// The origin and `mut=` arguments among `bound`, a bracket's arguments
    /// bound against `decls`, the whole declared list of `name`, as
    /// upstream's binder binds them: each in its binder's declared slot,
    /// read back from `explicit` when it resolved them already. Each origin
    /// argument converts to its slot's `Origin[mut=…]` type, and each `mut=`
    /// argument is a `Bool` its origin's capability allows. A `use_` of
    /// [`BracketUse::Type`] keeps an origin's casts in the type it names,
    /// and binds a signature's origin naming places only the body resolves
    /// unbound. An `OriginSet` binder takes the set its argument converts to
    /// ([`Self::bound_bracket_origin_set`]).
    pub(super) fn bound_bracket_origins(
        &self,
        name: &str,
        decls: &[ParamDecl],
        bound: &[Vec<(usize, &mojito_ast::ast::ParamArg)>],
        (explicit, use_): (&ExplicitTypes, BracketUse),
    ) -> Result<BracketOrigins, TypeError> {
        let mut origins = Vec::new();
        let mut mutabilities = Vec::new();
        for (index, (decl, arguments)) in decls.iter().zip(bound).enumerate() {
            if decl.is_argument_binder(decls) {
                continue;
            }
            // A `_` leaves its binder to the call's arguments.
            let arguments = arguments
                .iter()
                .filter(|(_, argument)| mojito_ast::call::unbound_marker(argument).is_none());
            for &(position, argument) in arguments {
                if decl.is_origin_mutability_binder(decls) {
                    mutabilities.push((index, decl, position, argument));
                    continue;
                }
                let ParamDecl::Origin {
                    origin: id,
                    mutability,
                    ..
                } = decl
                else {
                    continue;
                };
                if let Some(resolved) = explicit.origin(index, position) {
                    origins.push(resolved.clone());
                    continue;
                }
                if *mutability == mojito_types::types::OriginMutability::Set {
                    origins.push(self.bound_bracket_origin_set(
                        (name, decl, *id),
                        (index, position, argument),
                        use_,
                    )?);
                    continue;
                }
                origins.push(self.bound_bracket_origin(
                    (name, decls),
                    (index, decl, *id),
                    (position, argument),
                    use_,
                )?);
            }
        }
        let mutabilities = mutabilities
            .into_iter()
            .map(|(index, decl, position, argument)| {
                if let Some(resolved) = explicit.mutability(index, position) {
                    return Ok(resolved.clone());
                }
                self.bound_bracket_mutability(
                    name,
                    decls,
                    (index, decl),
                    (position, argument),
                    (&mut origins, use_),
                )
            })
            .collect::<Result<_, _>>()?;
        Ok(BracketOrigins {
            origins,
            mutabilities,
        })
    }

    /// `callable` with the origins its bracket bound substituted into its
    /// signature, as upstream substitutes a bound declared list: each
    /// parameter, collector, and result type naming a bound origin binder
    /// (`Span[Int, o]`, `Pointer[Pointer[Int, o], …]`), and each `ref`
    /// contract over one.
    pub(super) fn bind_bracket_origins(&self, callable: Ty, origins: &[BoundOrigin]) -> Ty {
        if origins.is_empty() || callable.callable().is_none() {
            return callable;
        }
        let tails = origins
            .iter()
            .map(|bound| (bound.id, bound.origin.clone()))
            .collect();
        bind_callable_origins(
            bind_callable_ref_origins(callable, &tails),
            &tails,
            &|_, origin| self.bound_origin_mutability(origin),
        )
    }

    /// Materialize the monomorphic checked view of an explicitly specialized
    /// generic function value: its bracket `arguments` bound against its
    /// whole declared list, and what they bound substituted into its
    /// signature. Generic execution remains type-erased; only its callable
    /// contract is instantiated here.
    pub(super) fn instantiate_generic_callable_value(
        &self,
        name: &str,
        callable: Ty,
        arguments: &[mojito_ast::ast::ParamArg],
    ) -> Result<(Ty, Vec<TyArg>), TypeError> {
        self.bind_generic_callable_value(name, callable, arguments)
            .map(|bound| (bound.contract, bound.view))
    }

    /// [`Self::instantiate_generic_callable_value`] with the bracket's
    /// arguments over the callee's whole declared list too, and the origin
    /// binders it left open, which the contract still names.
    fn bind_generic_callable_value(
        &self,
        name: &str,
        callable: Ty,
        arguments: &[mojito_ast::ast::ParamArg],
    ) -> Result<BoundCallableValue, TypeError> {
        let Some(generic) = callable.as_generic_func() else {
            return Ok(BoundCallableValue {
                contract: callable,
                view: Vec::new(),
                declared: Vec::new(),
                open: Vec::new(),
            });
        };
        let BoundParameters {
            subst,
            arguments: tyargs,
            mut origins,
            ..
        } = self.resolve_use_params(name, generic.decls, arguments, &[], &[])?;
        origins.extend(raw_origin_bindings(generic.decls, &origins));
        let open = generic
            .decls
            .iter()
            .filter(|decl| {
                matches!(decl, ParamDecl::Origin { origin, .. }
                    if !origins.iter().any(|bound| bound.id == *origin))
            })
            .cloned()
            .collect();
        let declared = self.declared_symbol_arguments(generic.decls, &tyargs, &origins);
        let bound = self.bind_bracket_origins(callable.clone(), &origins);
        let Some(FuncGeneratorTy { decls, func }) = bound.as_generic_func() else {
            return Ok(BoundCallableValue {
                contract: bound,
                view: tyargs,
                declared,
                open,
            });
        };
        let values = Self::call_values(
            (decls, &declared),
            &ParamDecl::argument_view(decls),
            &tyargs,
        );
        // An interior tag naming a binder takes the tag the bracket bound.
        let tag = |index| super::origins::declared_projection_operand(decls, &declared, index);
        let decls = ParamDecl::argument_view(decls);
        let resolve = |ty: &Ty| {
            let expanded = expand_solved_packs(ty, &decls, &tyargs);
            let substituted = self.resolve_assoc_ty(&substitute(&expanded, &subst));
            self.resolve_call_dependent_ty(&substituted, &values)
        };
        let mut func = func.try_map_types(resolve)?;
        for signature in func
            .ref_params
            .iter_mut()
            .flatten()
            .chain(func.ref_return.as_deref_mut())
        {
            *signature = super::origins::bind_ref_sig_operands(signature.clone(), &tag);
        }
        let contract = TyKind::Func(Box::new(func));
        Ok(BoundCallableValue {
            contract: contract.into(),
            view: tyargs,
            declared,
            open,
        })
    }

    /// A function value's bracket arguments `view` over the argument view
    /// of `decls`, its callee's whole declared list, as that whole list, as
    /// upstream's symbol reference binds a generator's declared list: each
    /// origin binder holds the origin the bracket bound (`origins`) or
    /// stays unbound for each call to infer, and each `mut=` binder the
    /// mutability its origin decides.
    fn declared_symbol_arguments(
        &self,
        decls: &[ParamDecl],
        view: &[TyArg],
        origins: &[BoundOrigin],
    ) -> Vec<TyArg> {
        if !decls.iter().any(ParamDecl::is_origin) {
            return view.to_vec();
        }
        let placed = decls.iter().filter_map(|decl| match decl {
            ParamDecl::Origin { origin: id, .. } => Some(
                origins
                    .iter()
                    .find(|bound| bound.id == *id)
                    .map_or(mojito_types::origin::Origin::Unbound, |bound| {
                        bound.origin.clone()
                    }),
            ),
            _ => None,
        });
        self.place_struct_origins(decls, view.iter().cloned(), placed, &[])
    }

    pub(super) fn specialize_callable_value_candidate(
        &self,
        name: &str,
        arguments: &[mojito_ast::ast::ParamArg],
        callable: Ty,
    ) -> Result<(Ty, Vec<TyArg>), TypeError> {
        // The pinned compiler accepts explicit Origin specialization of a
        // stateless nested function as a value but rejects materializing one
        // that has a capture environment.
        if !arguments.is_empty()
            && (super::is_closure_storage(&callable)
                || callable
                    .callable()
                    .is_some_and(|FuncTy { environment, .. }| environment.captures().is_some()))
        {
            return Err(TypeError::Unsupported(format!(
                "cannot materialize an explicit Origin specialization of '{name}': it has a \
                 capture environment; call it directly or use a capture-free function"
            )));
        }
        match callable.kind() {
            // A bare reference or an empty bracket binds none of the
            // declared parameters, defaulted ones included, so the function
            // stays parametric; only inferred origins are left to bind.
            _ if let Some(generic) = callable.as_generic_func()
                && arguments.is_empty()
                && ParamDecl::first_unbound(generic.decls).is_some() =>
            {
                Ok((callable, Vec::new()))
            }
            // A bracket leaving origin binders open (`first[_, 6]`) binds a
            // generator over them, as upstream's partial binding is: each
            // call of the value infers them. Only a `_`, a `...`, or an
            // infer-only binder leaves one open.
            _ if let Some(generic) = callable.as_generic_func() => {
                let decls = generic.decls.to_vec();
                let BoundCallableValue {
                    contract,
                    declared: bound,
                    open,
                    ..
                } = self.bind_generic_callable_value(name, callable, arguments)?;
                reject_unspelled_origins(name, (&decls, arguments), &open)?;
                let contract = match contract.kind() {
                    TyKind::Func(func) if !open.is_empty() => Ty::func_generator(GenericFuncTy {
                        decls: open,
                        func: (**func).clone(),
                    }),
                    _ => contract,
                };
                Ok((contract, bound))
            }
            TyKind::Func(_) if arguments.is_empty() => Ok((callable, Vec::new())),
            TyKind::Func(_) => Err(TypeError::WrongTypeArgCount {
                name: name.to_string(),
                expected: 0,
                got: arguments.len(),
            }),
            other => Err(TypeError::NotCallable {
                name: name.to_string(),
                ty: other.to_string(),
            }),
        }
    }

    /// The function a bracket after a name binds and the operands it binds,
    /// when the name denotes a declared function or a compile-time callable:
    /// upstream's `SubscriptNode` over an overload set or a callable
    /// parameter, whose operands are parameter bindings (`twice[4]`,
    /// `pair[a=3, b=4]`, `total[]`). `None` for any other base, a runtime
    /// local holding a function value included: upstream subscripts that.
    pub(super) fn bracket_callable(
        &self,
        expr: &Expr,
    ) -> Option<(String, Vec<mojito_ast::ast::ParamArg>)> {
        let (name, args) = expr.bracket_application()?;
        self.binds_bracket_parameters(name)
            .then(|| (name.to_string(), args.into_owned()))
    }

    /// The name a bracket applies and the operands it spells, when the
    /// bracket is a parameter application rather than a runtime subscript:
    /// upstream's classification of a `SubscriptNode`'s base. A base with no
    /// value binding (a type, alias, trait, or builtin head) or a callable
    /// [`Self::bracket_callable`] binds is applied; a runtime value is
    /// subscripted.
    pub(super) fn parameter_application<'e>(
        &self,
        expr: &'e Expr,
    ) -> Option<(&'e str, std::borrow::Cow<'e, [mojito_ast::ast::ParamArg]>)> {
        let (name, args) = expr.bracket_application()?;
        (self.lookup(name).is_none() || self.binds_bracket_parameters(name)).then_some((name, args))
    }

    /// Type a bracket over a function, which binds its parameters, or
    /// `None` for any other base. A bracket over a function's name binds
    /// its parameters in place (`twice[4]`), and one over a static read
    /// through its struct binds the static's (`S.gst[10]`).
    pub(super) fn infer_bracket_callable(&self, expr: &Expr) -> Option<Result<Ty, TypeError>> {
        if let Some((name, args)) = self.bracket_callable(expr) {
            return Some(self.bind_bracket_callable(expr, &name, &args, None, true));
        }
        self.static_method_bracket(expr)
            .map(|bracket| self.infer_static_method_bracket(expr, &bracket))
    }

    /// Bind the bracket `expr` over the function `name` to `args` in place,
    /// as upstream binds a `SubscriptNode` over an overload set: the
    /// specialization `expected` selects, recorded at the bracket itself.
    pub(super) fn bind_bracket_callable(
        &self,
        expr: &Expr,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
        expected: Option<&Ty>,
        record: bool,
    ) -> Result<Ty, TypeError> {
        self.infer_specialized_callable_value(
            expr.source_span(),
            CallableValueSource::Binding(name),
            args,
            expected,
            record,
        )?
        .ok_or_else(|| super::inference::type_read_as_value(name))
    }

    /// Whether `value` reads a function its bracket specialized
    /// (`borrow[origin_of(v)]`, `twice[4]`) as a value.
    pub(super) fn specializes_callable_value(&self, value: &Expr) -> bool {
        self.bracket_callable(value).is_some()
            && self.has_fact(&value.source_span(), |facts| {
                facts.overload_target.is_some()
            })
    }

    pub(super) fn infer_specialized_callable_value(
        &self,
        span: SourceSpan,
        source: CallableValueSource<'_>,
        arguments: &[mojito_ast::ast::ParamArg],
        expected: Option<&Ty>,
        record: bool,
    ) -> Result<Option<Ty>, TypeError> {
        let Some((selected, instance_arguments, target)) =
            self.specialized_callable_value(&span, source, arguments, expected, record)?
        else {
            return Ok(None);
        };
        let selected = match source {
            CallableValueSource::Binding(name) => {
                self.with_named_defaults(name, &target, &instance_arguments, selected)
            }
            CallableValueSource::Static { receiver, .. } => self.with_declared_defaults(
                &FuncSymbolRef {
                    symbol: SymbolRef::new(target.clone()),
                    arguments: receiver.to_vec(),
                },
                &instance_arguments,
                selected,
            ),
        };
        if record {
            // A generic function's value names its instance at the arguments
            // the bracket bound, as upstream's symbol reference names a
            // specialization; the emitter carries them to the elaborator.
            if !instance_arguments.is_empty() {
                self.record_at(span.clone()).generic_instantiation =
                    Some(mojito_checked::checked::GenericInstantiation {
                        callee: target.clone(),
                        arguments: instance_arguments,
                    });
            }
            self.record_at(span.clone()).overload_target = Some(target);
            self.record_at(span).ty = Some(selected.clone());
        }
        Ok(Some(selected))
    }

    /// `ty`, the type of the function value the binding `name` reads,
    /// carrying the defaults of the function it names ([`FuncTy::defaults`])
    /// at its `own` arguments: a module function lowered as `target`, a
    /// nested `def` that captures nothing, or the function a compile-time
    /// constant folds to. A variable's type carries its own already.
    pub(super) fn with_named_defaults(
        &self,
        name: &str,
        target: &str,
        own: &[TyArg],
        ty: Ty,
    ) -> Ty {
        if !takes_defaults(&ty) || !self.crosses_to_runtime() {
            return ty;
        }
        if let Some(function) = self.folded_function_callee(name) {
            let function = self.shared_defaults(function, None, &ty);
            return holding_defaults(ty, function);
        }
        if !self.is_local_binding(name) {
            let function = FuncSymbolRef {
                symbol: SymbolRef::new(target),
                arguments: Vec::new(),
            };
            return self.with_declared_defaults(&function, own, ty);
        }
        match self.nested_binding_symbol(name) {
            Some(function) if own.is_empty() && matches!(ty.kind(), TyKind::Func(_)) => {
                let function = self.shared_defaults(function, Some(name), &ty);
                holding_defaults(ty, function)
            }
            Some(function) => self.with_declared_defaults(&function, own, ty),
            None => ty,
        }
    }

    /// `ty`, the type of a value of the function `declared` names at the
    /// arguments of the binders in scope around it, carrying that
    /// function's defaults ([`FuncTy::defaults`]) at its `own` arguments:
    /// those of its declared binders when the value names no instance.
    ///
    /// A compile-time position reads the declared type: its constant is
    /// the function itself.
    pub(super) fn with_declared_defaults(
        &self,
        declared: &FuncSymbolRef,
        own: &[TyArg],
        ty: Ty,
    ) -> Ty {
        if !takes_defaults(&ty) || !self.crosses_to_runtime() {
            return ty;
        }
        let mut function = declared.clone();
        match ty.kind() {
            _ if let Some(generic) = ty.as_generic_func()
                && own.is_empty() =>
            {
                function
                    .arguments
                    .extend(generic.decls.iter().map(ParamDecl::own_argument));
            }
            TyKind::Func(_) if own.is_empty() => {
                function = self.shared_defaults(function, None, &ty);
            }
            _ => function.arguments.extend_from_slice(own),
        }
        holding_defaults(ty, function)
    }

    /// The function value `source` reads at the bracket `arguments`: its
    /// type, the instance arguments the bracket bound, and the symbol it
    /// lowers to, the candidate `expected` selects from an overload set.
    pub(super) fn specialized_callable_value(
        &self,
        span: &SourceSpan,
        source: CallableValueSource<'_>,
        arguments: &[mojito_ast::ast::ParamArg],
        expected: Option<&Ty>,
        record: bool,
    ) -> Result<Option<(Ty, Vec<TyArg>, String)>, TypeError> {
        let Some(CallableValueCandidates {
            name,
            callable,
            targets,
        }) = self.callable_value_candidates(span, source, record)?
        else {
            return Ok(None);
        };
        let name = name.as_str();
        let ((selected, instance_arguments), target) = if let TyKind::Overload(candidates) =
            callable.kind()
        {
            let expected = expected.ok_or_else(|| TypeError::BadCall {
                func: name.to_string(),
                reason: "an overloaded function value requires a contextual callable type"
                    .to_string(),
            })?;
            // Each candidate is specialized inside a probe; the one that
            // fits is specialized again below, which alone keeps its facts.
            let mut matches = candidates
                .iter()
                .enumerate()
                .filter_map(|(index, candidate)| {
                    self.probe(|| {
                        self.specialize_callable_value_candidate(name, arguments, candidate.clone())
                            .ok()
                            .filter(|(specialized, _)| self.value_coerces(specialized, expected))
                    })
                    .and_then(|_| targets.get(index).cloned().flatten())
                    .map(|target| (index, target))
                })
                .collect::<Vec<_>>();
            let (index, target) = match matches.len() {
                0 => {
                    return Err(TypeError::TypeMismatch {
                        expected: expected.to_string(),
                        found: format!("specialization of overload({name})"),
                        context: "overloaded callable value".to_string(),
                    });
                }
                1 => matches.pop().expect("one callable-value candidate"),
                _ => {
                    return Err(TypeError::BadCall {
                        func: name.to_string(),
                        reason: format!(
                            "multiple specialized overloads fit expected type '{expected}'"
                        ),
                    });
                }
            };
            let specialized = self.specialize_callable_value_candidate(
                name,
                arguments,
                candidates[index].clone(),
            )?;
            (specialized, target)
        } else {
            let specialized =
                self.specialize_callable_value_candidate(name, arguments, callable)?;
            let target = targets
                .into_iter()
                .next()
                .flatten()
                .unwrap_or_else(|| name.to_string());
            (specialized, target)
        };
        Ok(Some((selected, instance_arguments, target)))
    }

    /// The declared signature of the function `symbol` lowers to, the
    /// generator a folded `#kgen.func.symbol` over it binds: a module
    /// function's, or the overload of a non-parametric struct's static
    /// (`S.get`) that lowers to it.
    pub(super) fn function_symbol_signature(&self, symbol: &str) -> Option<Ty> {
        if let Some(ty) = self.lookup(symbol) {
            return Some(ty.clone());
        }
        let (owner, method) = mojito_symbol::symbol::split_method_symbol(
            super::comptime_validation::overload_base(symbol),
        )?;
        let CallableValueCandidates {
            callable, targets, ..
        } = self.static_value_candidates(owner, method, &[]).ok()??;
        let candidates = match callable.kind() {
            TyKind::Overload(candidates) => candidates.clone(),
            _ => vec![callable],
        };
        candidates
            .into_iter()
            .zip(targets)
            .find_map(|(candidate, target)| {
                (target.as_deref() == Some(symbol)).then_some(candidate)
            })
    }

    /// The type an argument solves its parameter's binders from, before
    /// they are solved. `explicit` substitutes the binders the brackets
    /// already bound first. A display, initializer list, or leading-dot
    /// chain against a parameter type naming none of `decls` is checked
    /// against it, as upstream types an argument at its bound parameter
    /// (`[[1, 2], []]` at a `Self.T` bound to `List[Int]`, `.red` at
    /// `Color`). A list, set, or dictionary display against a collection
    /// whose element (key, value) is one of `decls`' open binders takes
    /// its element type from its own elements, as an annotation hole
    /// (`List[_]`) does, so `f(["a"])` solves `K` in `List[K]`. The solve
    /// is shallow, and anything else is inferred bare.
    pub(super) fn solving_argument_ty(
        &self,
        expression: &Expr,
        pattern: &Ty,
        decls: &[ParamDecl],
        explicit: &TySubst,
    ) -> Result<Ty, TypeError> {
        let pattern = substitute(pattern, explicit);
        let contextual = matches!(
            expression.kind,
            ExprKind::ListLit(_) | ExprKind::BraceLit(_) | ExprKind::InitializerList { .. }
        ) || super::inference::contextual_root_span(expression).is_some();
        if contextual
            && !decls
                .iter()
                .any(|decl| mojito_types::types::names_binder(&pattern, &decl.binder()))
        {
            return self
                .infer_with_expected(expression, &pattern, false)
                .or_else(|_| self.infer(expression));
        }
        let holes = match &expression.kind {
            ExprKind::ListLit(values) if !values.is_empty() => 1,
            ExprKind::BraceLit(entries)
                if entries.first().is_some_and(|(_, value)| value.is_some()) =>
            {
                2
            }
            ExprKind::BraceLit(entries) if !entries.is_empty() => 1,
            _ => return self.infer(expression),
        };
        let shaped = match holes {
            2 => dict_elements(&pattern).is_some(),
            _ => match &expression.kind {
                ExprKind::ListLit(_) => list_element(&pattern).is_some(),
                _ => set_element(&pattern).is_some(),
            },
        };
        let Some((name, arguments)) = pattern.kind().as_non_pointer_struct() else {
            return self.infer(expression);
        };
        if !shaped {
            return self.infer(expression);
        }
        let open = |ty: &Ty| {
            matches!(ty.kind(), TyKind::Param { binder, .. }
                if decls.iter().any(|decl| matches!(decl,
                    ParamDecl::Type { id, variadic: false, .. } if *id == binder.id)))
        };
        let holed = Ty::new(TyKind::Struct(
            name.clone(),
            arguments
                .iter()
                .enumerate()
                .map(|(index, argument)| match argument {
                    TyArg::Ty(ty) if index < holes && open(ty) => TyArg::Ty(Ty::infer()),
                    argument => argument.clone(),
                })
                .collect(),
        ));
        if holed == pattern {
            return self.infer(expression);
        }
        // A display the hole rule cannot type is left to the solved
        // parameter's check, which reports it.
        self.infer_with_expected(expression, &holed, false)
            .or_else(|_| self.infer(expression))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn instantiate_method_generics(
        &self,
        name: &str,
        signature: &MethodSig,
        params: &[Ty],
        variadic: Option<&Ty>,
        kw_variadic: Option<&Ty>,
        param_args: &[mojito_ast::ast::ParamArg],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
        receiver: Option<(&Ty, &Expr)>,
    ) -> Result<MethodInstantiation, TypeError> {
        // The bracket binds the method's whole declared list, as a free
        // call's does, and the origins it bound are substituted into the
        // signature; the call's one solve then binds the origin binders it
        // left open from the arguments' places, beside its type and value
        // binders.
        let explicit = self.explicit_type_args(name, signature.declared.decls(), param_args)?;
        let bracket_origins: HashMap<_, _> = explicit
            .origins()
            .iter()
            .map(|bound| (bound.id, bound.origin.clone()))
            .collect();
        let binder_mutability =
            |_, origin: &mojito_types::origin::Origin| self.bound_origin_mutability(origin);
        let bind = |ty: &Ty| bind_struct_origins(ty, &bracket_origins, &binder_mutability);
        let bracket_params: Vec<Ty> = params.iter().map(bind).collect();
        let params = bracket_params.as_slice();
        let bracket_variadic = variadic.map(bind);
        let variadic = bracket_variadic.as_ref();
        let kw_variadic = kw_variadic.map(bind);
        let kw_variadic = kw_variadic.as_ref();
        // A custom receiver type is argument 0's declared type, at the
        // receiver instance's own arguments (`Self.T` is the receiver's).
        let custom_receiver = receiver.and_then(|(receiver_ty, _)| {
            let declared = signature.custom_self.as_ref()?;
            let at_receiver = mojito_types::types::nominal_parts(receiver_ty)
                .and_then(|(owner, targs)| {
                    Some(self.substitute_at(declared.ty(), self.structs.get(owner)?, &targs))
                })
                .unwrap_or_else(|| declared.ty().clone());
            Some((bind(&self.resolve_assoc_ty(&at_receiver)), receiver_ty))
        });
        if signature.declared.decls().is_empty() {
            if let Some((declared, actual)) = &custom_receiver {
                check_custom_receiver(name, declared, actual)?;
            }
            let BoundParameters { attributes, .. } = self.resolve_explicit_use_params(
                name,
                signature.declared.decls(),
                (param_args, &explicit),
                &[],
                &[],
            )?;
            return Ok(MethodInstantiation {
                params: params.to_vec(),
                variadic: variadic.cloned(),
                kw_variadic: kw_variadic.cloned(),
                subst: HashMap::new(),
                arguments: Vec::new(),
                declared: Vec::new(),
                values: CallValues::default(),
                attributes,
                origin_bindings: None,
                bracket_origins,
                implicit_origins: Vec::new(),
            });
        }
        let forwarded_element = self.forwarded_kwargs_element(name, kwargs)?;
        if forwarded_element.is_some() && kw_variadic.is_none() {
            return Err(TypeError::BadCall {
                func: name.to_string(),
                reason: "`**kwargs^` requires a callee with a `**kwargs` collector".to_string(),
            });
        }
        let keyword_names: Vec<_> = kwargs
            .iter()
            .filter(|argument| !argument.is_forwarded())
            .map(|arg| arg.name.as_str())
            .collect();
        let forwards = self.forwarded_pack_arguments(name, args, variadic.is_some())?;
        let matched = match_call_slots(
            &signature.names,
            &signature.required,
            signature.positional_only,
            signature.keyword_only,
            args.len(),
            &keyword_names,
            CallVariadics {
                positional: variadic.is_some(),
                keyword: kw_variadic.is_some(),
            },
        )
        .map_err(|error| error.into_type_error(name))?;
        mojito_ast::call::bind_keyword_forward(&matched, forwarded_element.is_some())
            .map_err(|error| error.into_type_error(name))?;
        let spread_binding = Self::bind_spreads(name, &matched, &forwards)?;
        let collector = || {
            signature
                .variadic_name
                .clone()
                .unwrap_or_else(|| "args".to_string())
        };
        let mut patterns = Vec::new();
        let mut pattern_arguments: Vec<Option<&Expr>> = Vec::new();
        let mut pattern_names = Vec::new();
        let mut actuals = Vec::new();
        // The receiver is argument 0: its clause's binders (`ref[o] self`,
        // `ref[_, a] self`) are deduced from the reference it lends, as a
        // `ref` parameter's are. Its type is the receiver's own instance,
        // which names none of the method's binders: its origins are the
        // caller's, whose ids may coincide with the method's, so its
        // pattern leaves them unbound.
        if let (Some(self_ref), Some((receiver_ty, receiver))) = (&signature.self_ref, receiver) {
            let receiver_pattern = mojito_types::types::map_every_origin(receiver_ty, &|_| {
                mojito_types::origin::Origin::Unbound
            });
            let (pattern, actual) = self.reference_solve_pair(
                Some(self_ref),
                (&receiver_pattern, receiver_ty),
                receiver,
                signature.declared.decls(),
            );
            pattern_names.push("self".to_string());
            patterns.push(pattern);
            pattern_arguments.push(Some(receiver));
            actuals.push(actual);
        }
        if let Some((declared, actual)) = &custom_receiver {
            pattern_names.push("self".to_string());
            patterns.push(declared.clone());
            pattern_arguments.push(None);
            actuals.push((*actual).clone());
        }
        for (index, slot) in matched.slots.iter().enumerate() {
            let expression = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                // An argument left out solves the binders its parameter's
                // type names from its default's solved type.
                ArgSlot::Default => {
                    if let Some(Some(solved)) = signature.default_solves.get(index) {
                        pattern_names.push(signature.names[index].clone());
                        patterns.push(params[index].clone());
                        pattern_arguments.push(None);
                        actuals.push(solved.ty().clone());
                    }
                    continue;
                }
            };
            pattern_names.push(signature.names[index].clone());
            let actual = self.solving_argument_ty(
                expression,
                &params[index],
                &signature.decls(),
                &explicit.subst,
            )?;
            let actual = self.callable_bound_argument(
                name,
                &signature.names[index],
                expression,
                actual,
                &params[index],
            )?;
            let (pattern, actual) = self.reference_solve_pair(
                signature.ref_params.get(index).and_then(Option::as_ref),
                (&params[index], &actual),
                expression,
                signature.declared.decls(),
            );
            patterns.push(pattern);
            pattern_arguments.push(Some(expression));
            actuals.push(actual);
        }
        if let Some(element) = variadic {
            for position in matched.positional_overflow {
                patterns.push(element.clone());
                pattern_arguments.push(Some(&args[position]));
                pattern_names.push(collector());
                let actual = match Self::unpacked_at(&forwards, spread_binding, position) {
                    Some(unpacked) => self.bind_unpacked_pack(
                        name,
                        &args[position],
                        unpacked,
                        element,
                        Some(matches!(
                            signature.variadic_convention,
                            Some(ArgConvention::Var)
                        )),
                    )?,
                    None => self.solving_argument_ty(
                        &args[position],
                        element,
                        &signature.decls(),
                        &explicit.subst,
                    )?,
                };
                actuals.push(actual);
            }
        }
        if let Some(element) = kw_variadic {
            for position in matched.keyword_overflow {
                patterns.push(element.clone());
                pattern_arguments.push(Some(&kwargs[position].value));
                pattern_names.push(kwargs[position].name.clone());
                actuals.push(self.infer(&kwargs[position].value)?);
            }
            if let Some(actual) = forwarded_element {
                patterns.push(element.clone());
                pattern_arguments.push(None);
                pattern_names.push("kwargs".to_string());
                actuals.push(actual);
            }
        }
        let super::call_inference::SolvedCall {
            bound:
                BoundParameters {
                    subst,
                    arguments: tyargs,
                    attributes,
                    ..
                },
            origins: origin_bindings,
        } = self.resolve_call_params(
            name,
            signature.declared.decls(),
            (param_args, &explicit),
            (&pattern_names, &patterns),
            (&actuals, &pattern_arguments),
        )?;
        let bound = |ty: &Ty| {
            origin_bindings
                .as_ref()
                .map_or_else(|| ty.clone(), |origins| origins.substitute(ty))
        };
        let params: Vec<Ty> = params.iter().map(bound).collect();
        let params = params.as_slice();
        let bound_variadic = variadic.map(bound);
        let variadic = bound_variadic.as_ref();
        let declared = self.declared_call_arguments(
            signature.declared.decls(),
            &tyargs,
            &bracket_origins,
            origin_bindings.as_ref(),
        );
        let values = Self::call_values(
            (signature.declared.decls(), &declared),
            &signature.decls(),
            &tyargs,
        );
        let resolve = |ty: &Ty| self.instantiated_ty(signature, (&tyargs, &subst, &values), ty);
        // The receiver binds argument 0 exactly: upstream ties each of
        // `Self`'s binders to the annotation's argument by an implicit
        // `identical` clause, so no receiver conversion exists.
        if let Some((declared, actual)) = &custom_receiver {
            check_custom_receiver(name, &resolve(&bound(declared))?, actual)?;
        }
        // A method-level type pack (`*args: *Ts`) inferred from the overflow
        // arguments resolves to the heterogeneous element list, so each
        // overflow argument scores and converts against its own element
        // (the specialized-pack shape the selection pass already handles).
        let resolved_variadic = match variadic.map(Ty::kind) {
            Some(TyKind::Param { binder, .. }) if binder.name.starts_with('*') => {
                let pack = signature
                    .decls()
                    .iter()
                    .position(|decl| decl.id() == &binder.id)
                    .and_then(|index| tyargs.get(index));
                match pack.and_then(TyArg::type_list_elements) {
                    Some(types) => Some(TyKind::RuntimePack(types).into()),
                    None => variadic.map(resolve).transpose()?,
                }
            }
            _ => variadic.map(resolve).transpose()?,
        };
        Ok(MethodInstantiation {
            params: params.iter().map(resolve).collect::<Result<Vec<_>, _>>()?,
            variadic: resolved_variadic,
            kw_variadic: kw_variadic.map(resolve).transpose()?,
            subst,
            arguments: tyargs,
            declared,
            values,
            attributes,
            origin_bindings,
            bracket_origins,
            implicit_origins: super::origins::implicit_ref_origins(signature.declared.decls()),
        })
    }

    /// `ty`, a type `signature` declares, at its call's solved type and
    /// value arguments (`tyargs`, `subst`, `values`): its packs expanded,
    /// its type binders substituted, and its associated members and
    /// dependent values closed. Its origin binders are left as `ty` names
    /// them.
    pub(super) fn instantiated_ty(
        &self,
        signature: &MethodSig,
        (tyargs, subst, values): (&[TyArg], &TySubst, &super::origins::CallValues),
        ty: &Ty,
    ) -> Result<Ty, TypeError> {
        let expanded = expand_solved_packs(ty, &signature.decls(), tyargs);
        let substituted = self.resolve_assoc_ty(&substitute(&expanded, subst));
        self.resolve_call_dependent_ty(&substituted, values)
    }

    /// `signature` with each own value parameter's type closed under the
    /// receiver's arguments, when one names a pack element of the struct's
    /// (`elt_handler: def[index: Int](var element: Self.Ts[index])`) or a
    /// callable contract names its parameters (`h: def(Scalar[Self.dtype])`),
    /// or a type parameter's callable bound names them (`FuncType:
    /// def[w: SIMDLength](Self._T[w]) …`), or its bound is the struct's
    /// trait-valued binder (`t: Some[Self.Tr]`); `None` when no declaration
    /// does.
    pub(super) fn method_decls_at_receiver(
        &self,
        signature: &MethodSig,
        info: &StructInfo,
        targs: &[TyArg],
    ) -> Result<Option<MethodSig>, TypeError> {
        struct CloseElements<'a> {
            checker: &'a Checker<'a>,
            decls: &'a [ParamDecl],
            pack: &'a [TyArg],
            closed: bool,
        }

        impl mojito_types::types::TyRewrite for CloseElements<'_> {
            fn whole(&mut self, ty: &Ty) -> Option<Ty> {
                if !matches!(ty.kind(), TyKind::Dependent(dependent) if dependent.pack_element().is_some())
                {
                    return None;
                }
                let closed = self
                    .checker
                    .close_pack_elements(ty.clone(), &[(self.decls, self.pack)]);
                self.closed |= closed != *ty;
                Some(closed)
            }

            fn expr(
                &mut self,
                expr: &ParamExpr,
            ) -> Result<ParamExpr, mojito_types::param_expr::ParamError> {
                Ok(expr.clone())
            }
        }

        if targs.is_empty()
            || !signature.declared.decls().iter().any(|decl| {
                matches!(
                    decl,
                    ParamDecl::Value { .. }
                        | ParamDecl::Type {
                            default: Some(_),
                            ..
                        }
                        | ParamDecl::Type {
                            callable_bound: Some(_),
                            ..
                        }
                        | ParamDecl::Type {
                            trait_param: Some(_),
                            ..
                        }
                        | ParamDecl::Origin {
                            mutability: OriginMutability::Binder(_),
                            ..
                        }
                )
            })
        {
            return Ok(None);
        }
        let view = info.view_arguments(targs);
        let owner_values = owner_value_bindings(&info.decls(), &view);
        let pack = positional_pack_arguments(&info.decls(), &view);
        let mut rewrite = CloseElements {
            checker: self,
            decls: &info.decls(),
            pack: &pack,
            closed: false,
        };
        let mut declared = signature.declared.decls().to_vec();
        let mut retyped = false;
        for decl in &mut declared {
            match decl {
                ParamDecl::Value { ty, default, .. } => {
                    let rewritten = mojito_types::types::rewrite_ty(ty, &mut rewrite)
                        .unwrap_or_else(|_| (*ty).clone());
                    // A value parameter typed by the struct's own type binder
                    // (`[v: Self.T]`) takes the receiver's argument for it.
                    let at_receiver = self.substitute_at(&rewritten, info, targs);
                    retyped |= at_receiver != rewritten;
                    *ty = at_receiver;
                    // A default reading the struct's own binder
                    // (`[n: Int = Self.k]`) reads the receiver's argument.
                    if let Some(value) = default
                        && let Ok(replaced) = mojito_types::param_expr::ParamContext::shared()
                            .replace(value, &owner_values)
                        && replaced != *value
                    {
                        *value = replaced;
                        retyped = true;
                    }
                }
                ParamDecl::Type {
                    bounds,
                    trait_param,
                    default,
                    callable_bound,
                    ..
                } => {
                    // A binder bounded by the struct's trait-valued binder
                    // (`Some[Self.Tr]`) is bounded by the trait the
                    // receiver binds it to.
                    if let Some(binder) = trait_param
                        && let Some(CtValue::Trait(traits)) = info
                            .params
                            .decls()
                            .iter()
                            .position(|decl| decl.id() == &binder.id)
                            .and_then(|slot| targs.get(slot))
                            .and_then(TyArg::as_value)
                    {
                        bounds.clone_from(traits);
                        *trait_param = None;
                        retyped = true;
                    }
                    for ty in callable_bound.iter_mut().chain(default.iter_mut()) {
                        let rewritten = mojito_types::types::rewrite_ty(ty, &mut rewrite)
                            .unwrap_or_else(|_| (*ty).clone());
                        let at_receiver = self.substitute_at(&rewritten, info, targs);
                        let at_receiver = mojito_types::types::replace_parameters(
                            &mojito_types::param_expr::ParamContext::shared(),
                            &at_receiver,
                            &owner_values,
                            0,
                        )
                        .unwrap_or(at_receiver);
                        retyped |= at_receiver != *ty;
                        *ty = at_receiver;
                    }
                }
                // An origin binder typed by the struct's own `Bool` binder
                // (`[t: Origin[mut=Self.mut]]`) takes the receiver's
                // argument for it: a `Bool`, or the caller's binder that
                // decides it (`Origin[mut=m]` through a `Pointer[T, o]`
                // over `o: Origin[mut=m]`).
                ParamDecl::Origin { mutability, .. } => {
                    let OriginMutability::Binder(binder) = mutability else {
                        continue;
                    };
                    let argument = info
                        .params
                        .decls()
                        .iter()
                        .position(|decl| decl.id() == &binder.id)
                        .and_then(|slot| targs.get(slot));
                    let receiver = argument.and_then(|argument| match argument.as_value() {
                        Some(CtValue::Bool(fixed)) => Some(OriginMutability::Fixed(*fixed)),
                        _ => argument
                            .as_decl_ref()
                            .map(|read| OriginMutability::Binder(read.clone())),
                    });
                    if let Some(receiver) = receiver.filter(|receiver| receiver != mutability) {
                        *mutability = receiver;
                        retyped = true;
                    }
                }
            }
        }
        (rewrite.closed || retyped)
            .then(|| {
                Ok(MethodSig {
                    declared: self.table_params(declared)?,
                    ..signature.clone()
                })
            })
            .transpose()
    }

    /// `ty` with its member reads on concrete subjects
    /// ([`Checker::resolve_assoc_ty`]) and the method's own value binders
    /// closed at a call's solved arguments (`Scalar[dt]` at `dt =
    /// DType.int16` is `Int16`), as a generic `def`'s result closes; a binder
    /// the call leaves symbolic stays as it stands, but a `mut=` binder's
    /// read is deferred ([`Checker::call_values`]).
    pub(super) fn close_method_values(&self, ty: &Ty, values: &CallValues) -> Ty {
        let ty = self.resolve_assoc_ty(ty);
        if values.values.is_empty() && values.open.is_empty() {
            return ty;
        }
        self.resolve_call_dependent_ty(&ty, values).unwrap_or(ty)
    }

    /// Type the `DType` arguments a method call's brackets spell
    /// (`lanes.double[DType.int32](3)`): a call its template serves passes
    /// each as a register of that type.
    pub(super) fn record_dtype_parameter_arguments(
        &self,
        param_args: &[mojito_ast::ast::ParamArg],
        arguments: &[TyArg],
    ) {
        if !arguments
            .iter()
            .filter_map(TyArg::as_value)
            .any(|value| mojito_types::types::dtype_of_value(value).is_some())
        {
            return;
        }
        for argument in param_args {
            let expression = match argument {
                mojito_ast::ast::ParamArg::Value(expression) => expression,
                mojito_ast::ast::ParamArg::Named { value, .. } => match value.as_ref() {
                    mojito_ast::ast::ParamArg::Value(expression) => expression,
                    mojito_ast::ast::ParamArg::Named { .. } => continue,
                },
            };
            if self.fold_ct_expr(expression).is_ok_and(|value| {
                value
                    .as_constant()
                    .and_then(mojito_types::types::dtype_of_value)
                    .is_some()
            }) {
                // Its value was solved already; inference only records how
                // it lowers.
                let _ = self.infer(expression);
            }
        }
    }

    pub(super) fn method_constraints_apply(
        &self,
        signature: &MethodSig,
        arguments: &[TyArg],
        struct_decls: &[ParamDecl],
        struct_arguments: &[TyArg],
    ) -> bool {
        self.method_constraint_result(signature, arguments, struct_decls, struct_arguments)
            .is_ok()
    }

    /// Evaluate method availability, keeping what a call diagnostic needs:
    /// the retained `(condition, "message")` text, or the violated clause
    /// itself, which may explain a sole-candidate call failure. `arguments`
    /// bind the method's own parameters, its argument view or, as upstream
    /// evaluates a generator's clause with every parameter bound, its whole
    /// declared list ([`method_declared_arguments`]), and
    /// `struct_arguments` its struct's `struct_decls`, each position by
    /// position; a lone variadic struct parameter binds the whole
    /// positional list as its pack.
    pub(super) fn method_constraint_result<'signature>(
        &self,
        signature: &'signature MethodSig,
        arguments: &[TyArg],
        struct_decls: &[ParamDecl],
        struct_arguments: &[TyArg],
    ) -> Result<(), ConstraintFailure<'signature>> {
        let struct_arguments = positional_pack_arguments(struct_decls, struct_arguments);
        let mut environment = if arguments.len() == signature.declared.decls().len() {
            ConstraintEnvironment::declared(signature.declared.decls(), arguments)
        } else {
            ConstraintEnvironment::declared(&signature.decls(), arguments)
        };
        environment.bind_declared(struct_decls, &struct_arguments);
        for constraint in &signature.availability {
            match self.constraint_verdict(constraint, &environment) {
                Ok(ConstraintVerdict::Proven) => {}
                Ok(ConstraintVerdict::Residual(proposition))
                    if self.assumptions_prove(&proposition) => {}
                Ok(ConstraintVerdict::Residual(_)) => {
                    return Err(ConstraintFailure::Unproven(constraint));
                }
                Ok(ConstraintVerdict::Disproven) | Err(_) => {
                    return Err(match constraint.condition_and_message() {
                        (_, Some(message)) => ConstraintFailure::Message(message),
                        (violated, None) => ConstraintFailure::Violated(violated),
                    });
                }
            }
        }
        Ok(())
    }
    /// Whether a bracket after `name` binds a callable's parameters: the
    /// name denotes a function, and it is a declared `def` or a compile-time
    /// callable (a callable parameter, a `comptime` binding) rather than a
    /// runtime value holding one.
    fn binds_bracket_parameters(&self, name: &str) -> bool {
        self.lookup(name)
            .is_some_and(|ty| ty.is_function_or_overload() || super::is_closure_storage(ty))
            && (self.lookup_callable_origins(name).is_some()
                || self.is_compile_time_binding(name)
                || self.is_value_parameter(name))
    }

    /// The candidates `source` reads as a function value, or `None` when it
    /// names no function: the value's type (an `Overload` of several), each
    /// candidate's origin signature, and the symbol each lowers to.
    fn callable_value_candidates(
        &self,
        span: &SourceSpan,
        source: CallableValueSource<'_>,
        record: bool,
    ) -> Result<Option<CallableValueCandidates>, TypeError> {
        match source {
            CallableValueSource::Static {
                owner,
                method,
                receiver,
            } => self.static_value_candidates(owner, method, receiver),
            CallableValueSource::Binding(name) => {
                let Some(callable) = self.lookup(name).cloned() else {
                    return Ok(None);
                };
                if !callable.is_function_or_overload() && !super::is_closure_storage(&callable) {
                    return Ok(None);
                }
                self.check_capture_access(name, false)?;
                if record && let Some(owner) = self.lookup_owner(name) {
                    self.record_at(span.clone()).binding = Some(owner);
                }
                let targets = match callable.kind() {
                    TyKind::Overload(candidates) => candidates
                        .iter()
                        .map(|candidate| callable_lowered_name(name, candidate))
                        .collect(),
                    _ => vec![Some(name.to_string())],
                };
                Ok(Some(CallableValueCandidates {
                    name: name.to_string(),
                    callable,
                    targets,
                }))
            }
        }
    }

    /// The statics `method` of `owner`, at the instance `receiver`
    /// applies, read as a function value: an initializer or a static,
    /// never an instance method. `None` when `owner` declares none.
    fn static_value_candidates(
        &self,
        owner: &str,
        method: &str,
        receiver: &[TyArg],
    ) -> Result<Option<CallableValueCandidates>, TypeError> {
        let synthesized;
        let signatures = if let Some(signatures) = self
            .structs
            .get(owner)
            .and_then(|info| info.methods.get(method))
        {
            signatures
        } else {
            synthesized = Vec::from_iter(self.fieldwise_initializer_sig(owner, method)?);
            &synthesized
        };
        // An initializer's `out self` is its result, as upstream's
        // `__init__` is a function returning the struct it initializes; an
        // instance method's receiver is its first parameter.
        let instance = TyKind::Struct(SymbolRef::new(owner), receiver.to_vec()).into();
        let statics = signatures.iter().collect::<Vec<_>>();
        let info = self.structs.get(owner);
        let mut types = statics
            .iter()
            .map(|sig| {
                let ty = method_value_ty(sig, &instance);
                match info {
                    Some(info) if !receiver.is_empty() => {
                        self.resolve_assoc_ty(&self.substitute_at(&ty, info, receiver))
                    }
                    _ => ty,
                }
            })
            .collect::<Vec<_>>();
        // A method sharing its name with another lowers to its overload's
        // symbol, as the static call through the struct names it.
        let targets = statics
            .iter()
            .map(|sig| {
                Some(selected_method_symbol(
                    owner,
                    method,
                    sig,
                    self.self_instance_ty(owner).as_ref(),
                ))
            })
            .collect();
        let callable = match types.len() {
            0 => return Ok(None),
            1 => types.pop().expect("one static"),
            _ => TyKind::Overload(types).into(),
        };
        Ok(Some(CallableValueCandidates {
            name: format!("{owner}.{method}"),
            callable,
            targets,
        }))
    }

    /// `origin` folded as [`Self::fold_origin_mut_casts`] folds a type's
    /// origin arguments: a cast `o.unsafe_mut_cast[m]()` (`ImmOrigin(o)`
    /// at `m = False`) to the mutability `o` already has is `o`, as the pin
    /// compares them.
    pub(in crate::checker) fn fold_origin_mut_cast(
        &self,
        origin: &mojito_types::origin::Origin,
    ) -> mojito_types::origin::Origin {
        use mojito_types::origin::Origin;
        match origin {
            Origin::MutCast(inner, mutability) => {
                let inner = self.fold_origin_mut_cast(inner);
                if self.origin_has_mutability(&inner, mutability) {
                    inner
                } else {
                    Origin::mut_cast(inner, mutability.clone())
                }
            }
            Origin::Union(members) => Origin::Union(
                members
                    .iter()
                    .map(|member| self.fold_origin_mut_cast(member))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// Whether `origin` is an `Origin[mut=mutability]` value already: an
    /// immutable one for `False`, a mutable one for `True`, and an origin
    /// binder declared `Origin[mut=m]` for a read of its own `m`.
    fn origin_has_mutability(
        &self,
        origin: &mojito_types::origin::Origin,
        mutability: &mojito_types::types::LitOriginMut,
    ) -> bool {
        use mojito_types::origin::{Mutability, Origin};
        use mojito_types::types::LitOriginMut;
        match mutability {
            LitOriginMut::Known(false) => self.origin_is_immutable(origin),
            LitOriginMut::Known(true) => {
                origin.static_mutability() == Some(true)
                    || self.bound_origin_mutability(origin) == Some(Mutability::Mutable)
            }
            LitOriginMut::Expr(read) => {
                let Origin::Param(id) = origin else {
                    return false;
                };
                let declared = |params: &[mojito_ast::ast::TypeParam]| {
                    self.origin_binder_at(params, id.0 as usize)
                        .and_then(|decl| match decl {
                            ParamDecl::Origin {
                                mutability: OriginMutability::Binder(binder),
                                ..
                            } => Some(binder.name),
                            _ => None,
                        })
                };
                let own = self.callable_type_params.borrow().last().cloned();
                read.as_decl_ref().is_some_and(|read| {
                    own.and_then(|own| declared(&own))
                        .or_else(|| declared(&self.enclosing_type_params))
                        .is_some_and(|binder| binder == read.name)
                })
            }
        }
    }

    /// The origin argument `argument`, at source `position`, of the origin
    /// binder `decl` declared at `index` as `id`, converted to the binder's
    /// type ([`Self::bound_bracket_origins`]).
    fn bound_bracket_origin(
        &self,
        (name, decls): (&str, &[ParamDecl]),
        (index, decl, id): (usize, &ParamDecl, mojito_types::origin::OriginParamId),
        (position, argument): (usize, &mojito_ast::ast::ParamArg),
        use_: BracketUse,
    ) -> Result<BoundOrigin, TypeError> {
        use mojito_types::origin::{Mutability, Origin};
        use mojito_types::types::OriginMutability;
        self.convert_bracket_origin(decls, decl, argument)?;
        self.check_origin_argument_representation(name, decl, argument)?;
        let (origin, mutability, attribute) = match use_ {
            BracketUse::Type(strictness) => {
                let (origin, mutability) = match self.resolve_origin_param_arg(argument) {
                    Ok(resolved) => super::type_resolution::immutable_slot_origin(decl, resolved),
                    // A signature annotation may name places only the body
                    // resolves (`origin_of(self.entries)`): an origin-shaped
                    // argument binds its slot unbound.
                    // Its `mut=` is still the argument's own, which the
                    // signature's convention gives (`origin_of(xs)` over a
                    // `mut xs` is `True`).
                    Err(_)
                        if self.signature_origin_leniency.get()
                            && super::type_resolution::syntactic_origin_argument(argument) =>
                    {
                        (Origin::Unbound, self.signature_origin_mutability(argument))
                    }
                    Err(error) => return Err(error),
                };
                // A value-shaped origin argument of a storage annotation
                // is no attribute of the annotation's application.
                let attribute = (strictness == super::StorageStrictness::Off
                    || !matches!(argument, mojito_ast::ast::ParamArg::Value(_)))
                .then(|| TyArg::origin(origin.clone()));
                (origin, mutability, attribute)
            }
            BracketUse::Call => {
                let origin = self.explicit_origin_argument(argument)?;
                let own = self
                    .resolve_origin_param_arg(argument)
                    .ok()
                    .and_then(|(_, own)| own);
                // A parametric binder's `mut=` is the argument's own
                // mutability, an `ImmOrigin(o)` conversion's `False`; an
                // immutable binder converts a mutable argument to
                // `ImmOrigin`.
                let origin = match decl {
                    ParamDecl::Origin {
                        mutability: OriginMutability::Binder(_),
                        ..
                    } if own == Some(Mutability::Immutable) => Origin::immutable(origin),
                    ParamDecl::Origin {
                        mutability: OriginMutability::Fixed(false),
                        ..
                    } if own == Some(Mutability::Mutable) => Origin::immutable(origin),
                    _ => origin,
                };
                let attribute = bracket_attribute(argument, &TyArg::origin(origin.clone()));
                (origin, own, attribute)
            }
        };
        Ok(BoundOrigin {
            slot: index,
            id,
            position,
            attribute,
            origin,
            mutability,
        })
    }

    /// The origin argument `argument`, at source `position`, of the
    /// `OriginSet` binder `decl` of `name`, declared at `index` as `id`: the
    /// set a raw origin or an in-scope `OriginSet` binder converts to
    /// ([`Self::origin_set_argument`]), which carries no mutability.
    fn bound_bracket_origin_set(
        &self,
        (name, decl, id): (&str, &ParamDecl, mojito_types::origin::OriginParamId),
        (index, position, argument): (usize, usize, &mojito_ast::ast::ParamArg),
        use_: BracketUse,
    ) -> Result<BoundOrigin, TypeError> {
        let mut value = argument;
        while let mojito_ast::ast::ParamArg::Named { value: inner, .. } = value {
            value = inner;
        }
        let origin = self
            .origin_set_argument(value)
            .ok_or_else(|| self.origin_set_argument_error(name, decl, value, use_))??;
        let attribute = match use_ {
            BracketUse::Type(_) => Some(TyArg::origin_set(origin.clone())),
            BracketUse::Call => bracket_attribute(argument, &TyArg::origin_set(origin.clone())),
        };
        Ok(BoundOrigin {
            slot: index,
            id,
            position,
            attribute,
            origin,
            mutability: None,
        })
    }

    /// The rejection of `value` supplied for the `OriginSet` binder `decl`
    /// of `name` that converts to no set: an `Origin` value is no origin
    /// set, so its type mismatches the binder's in upstream's words.
    fn origin_set_argument_error(
        &self,
        name: &str,
        decl: &ParamDecl,
        value: &mojito_ast::ast::ParamArg,
        use_: BracketUse,
    ) -> TypeError {
        use mojito_types::origin::Mutability;
        let fixed = match self.resolve_origin_param_arg(value) {
            Ok((_, Some(Mutability::Mutable))) => Some(true),
            Ok((_, Some(Mutability::Immutable))) => Some(false),
            Ok(_) => None,
            Err(error) => return error,
        };
        let param = decl.name().to_string();
        let expected = LangItem::OriginSet.name().to_string();
        let found = super::origin_value_type(fixed, false);
        match use_ {
            BracketUse::Call => TypeError::ParamValueType {
                callee: Some(name.to_string()),
                param,
                expected,
                found,
            },
            BracketUse::Type(_) => TypeError::TypeParamValueType {
                owner: name.to_string(),
                param,
                expected,
                found,
            },
        }
    }

    /// The `mut=` argument `argument`, at source `position`, of the
    /// mutability binder `binder` declared at `index` among `decls`: a
    /// `Bool`, `True` only where the origin `origins` bind its slot to may
    /// be mutable. A call's `False` converts that origin to `ImmOrigin`, as
    /// upstream passes the origin argument at the binder's type.
    fn bound_bracket_mutability(
        &self,
        name: &str,
        decls: &[ParamDecl],
        (index, binder): (usize, &ParamDecl),
        (position, argument): (usize, &mojito_ast::ast::ParamArg),
        (origins, use_): (&mut [BoundOrigin], BracketUse),
    ) -> Result<BoundMutability, TypeError> {
        use mojito_types::origin::{Mutability, Origin};
        check_origin_mutability_argument(name, decls, binder, argument, origins)?;
        let value = self.origin_mutability_argument_value(argument);
        if let Some(read) = &value
            && read.as_constant().is_none()
            && let Some(found) = read.meta().as_value()
            && !found.kind().is_bool()
        {
            return Err(TypeError::TypeMismatch {
                expected: ScalarKind::Bool.name().to_string(),
                found: found.to_string(),
                context: format!("parameter '{}' of '{name}'", binder.name()),
            });
        }
        if use_ == BracketUse::Call && value.as_ref().and_then(ParamExpr::as_bool) == Some(false) {
            for bound in origins
                .iter_mut()
                .filter(|bound| governs_origin(decls, binder, bound.slot))
            {
                if bound.mutability != Some(Mutability::Immutable) {
                    bound.origin = Origin::immutable(bound.origin.clone());
                    bound.mutability = Some(Mutability::Immutable);
                    bound.attribute = bound
                        .attribute
                        .as_ref()
                        .map(|_| TyArg::origin(bound.origin.clone()));
                }
            }
        }
        Ok(BoundMutability {
            slot: index,
            id: binder.id().clone(),
            position,
            value: value.map_or_else(|| TyArg::unsolved(binder), TyArg::expr),
        })
    }

    /// The value an explicit `mut=` keyword `argument` gives the origin's
    /// mutability binder, built as any `Bool` parameter argument is, as
    /// upstream binds it: a literal folds to its `Bool`, and a binder read
    /// (`m`, `Self.mut`) stays symbolic. `None` for `_` or a spelling the
    /// builder cannot build, which leaves the slot to infer.
    fn origin_mutability_argument_value(
        &self,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Option<ParamExpr> {
        use mojito_ast::ast::ParamArg;
        let mut value = argument;
        while let ParamArg::Named { value: inner, .. } = value {
            value = inner;
        }
        match value {
            ParamArg::Value(expression) if expression.identifier() != Some("_") => {
                self.compile_dependent_ct_expr(expression).ok()
            }
            _ => None,
        }
    }

    /// Convert bracket origin `argument` to the `Origin[mut=…]` type its
    /// binder `decl` declares among `decls`, as upstream passes a bracket
    /// value: every origin converts to an `ImmOrigin` binder, a `MutOrigin`
    /// binder takes only a mutable one, and a binder whose `mut=` reads a
    /// binder outside `decls` the call leaves symbolic
    /// (`Origin[mut=Self.mut]` through a receiver `Pointer[T, o]` over `o:
    /// Origin[mut=m]`) takes only an origin whose `mut` is that same binder.
    fn convert_bracket_origin(
        &self,
        decls: &[ParamDecl],
        decl: &ParamDecl,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Result<(), TypeError> {
        use mojito_types::origin::Mutability;
        let ParamDecl::Origin {
            mutability, lit, ..
        } = decl
        else {
            return Ok(());
        };
        let Ok((origin, own)) = self.resolve_origin_param_arg(argument) else {
            return Ok(());
        };
        // A cast to a `mut` expression over binders (`o.unsafe_mut_cast[not
        // m]()`) has that expression's `mut`: a binder's when it reads one,
        // else one no `Bool` or binder decides.
        let cast = origin.symbolic_cast_mutability();
        let own = match (own, cast) {
            (Some(own), _) => Some(own),
            (None, Some(cast)) => cast.as_decl_ref().cloned().map(Mutability::param),
            (None, None) => return Ok(()),
        };
        let converts = match mutability {
            OriginMutability::Fixed(true) => own == Some(Mutability::Mutable),
            OriginMutability::Binder(binder)
                if !binder.is_unbound() && !decls.iter().any(|own| own.id() == &binder.id) =>
            {
                matches!(&own, Some(Mutability::Param(read)) if read.id == binder.id)
            }
            _ => true,
        };
        if converts {
            return Ok(());
        }
        let found = match (&own, cast) {
            (Some(Mutability::Param(read)), _) => spelled_origin_type(read, *lit),
            (Some(fixed), _) => super::origin_value_type(fixed.known(), *lit),
            (None, Some(cast)) => format!("{}[mut={cast}]", LangItem::Origin.name()),
            (None, None) => super::origin_value_type(None, *lit),
        };
        let expected = match mutability {
            OriginMutability::Fixed(fixed) => super::origin_value_type(Some(*fixed), *lit),
            OriginMutability::Binder(binder) => spelled_origin_type(binder, *lit),
            OriginMutability::Set => mutability.to_string(),
        };
        Err(TypeError::ParamListConversion {
            param: decl.name().to_string(),
            from: found,
            to: expected,
        })
    }
}

/// Why an availability clause rejected a call.
pub(super) enum ConstraintFailure<'a> {
    /// The `(condition, "message")` form: the message is the diagnostic.
    Message(&'a str),
    /// A message-less clause: the diagnostic spells the clause itself.
    Violated(&'a GenericConstraint),
    /// A clause neither proven nor disproven, which the scope's
    /// assumptions do not discharge.
    Unproven(&'a GenericConstraint),
}

impl ConstraintFailure<'_> {
    /// The call diagnostic's reason. A retained message keeps its
    /// `constraint failed:` shape; a violated clause reports upstream's note.
    pub(super) fn reason(&self) -> String {
        match self {
            ConstraintFailure::Message(message) => format!("constraint failed: {message}"),
            ConstraintFailure::Violated(constraint) => violated_constraint_reason(constraint),
            ConstraintFailure::Unproven(constraint) => {
                format!("{LACKING_EVIDENCE}cannot prove constraint '{constraint}'")
            }
        }
    }
}

/// Upstream's wording for a failed message-less `where` clause: the error
/// line's `violated constraint` joined with its note naming the clause.
pub(super) fn violated_constraint_reason(constraint: &impl std::fmt::Display) -> String {
    format!(
        "violated constraint; constraint declared here evaluated to False, expected '{constraint}'"
    )
}

/// The `Origin[mut=…]` type whose `mut` the binder `binder` decides, as
/// upstream spells it: an implicit binder without its `$`, and an origin
/// binder's implicit `mut` binder (`$mut_o` of `o: Origin`) by the field
/// it fills, `mut`.
fn spelled_origin_type(binder: &mojito_types::param_expr::ParamRef, lit: bool) -> String {
    let name = match binder.name.strip_prefix('$') {
        Some(implicit) if implicit.starts_with("mut_") => std::sync::Arc::from("mut"),
        Some(implicit) => std::sync::Arc::from(implicit),
        None => binder.name.clone(),
    };
    OriginMutability::Binder(mojito_types::param_expr::ParamRef {
        id: binder.id.clone(),
        name,
    })
    .binder_type(lit)
}

/// Whether `ty` is a function value's type whose calls may leave an
/// argument out, and which does not say yet whose defaults they take.
fn takes_defaults(ty: &Ty) -> bool {
    !super::is_unbound_parametric_function(ty)
        && ty
            .kind()
            .callable()
            .is_some_and(|func| func.defaults.is_none() && func.required.contains(&false))
}

/// `ty`, a function type, with its defaults those `function` declares.
fn holding_defaults(mut ty: Ty, function: FuncSymbolRef) -> Ty {
    ty.update_callable(|func| func.defaults = Some(Box::new(function)));
    ty
}

/// The function values a callable read selects among, as
/// [`Checker::callable_value_candidates`] resolves them.
struct CallableValueCandidates {
    /// The spelling diagnostics and parameter binding name the value by.
    name: String,
    callable: Ty,
    /// Per candidate (one for a callable that is no `Overload`), the
    /// symbol it lowers to; `None` for a candidate that names none.
    targets: Vec<Option<String>>,
}

/// The value type of the method `sig` read through its struct, the
/// instance `owner`: a thin function, since the read captures nothing,
/// generic over the method's own parameters. An initializer returns the
/// struct its `out self` initializes, and an instance method takes its
/// receiver as its first parameter, as upstream's method is a function
/// whose `self` is an ordinary argument.
/// The `Bool` literal a `mut=` argument of `name`'s mutability binder
/// `binder` spells, `None` for a value spelling one (`Self.mut`, `_`), and
/// a mismatch for any other literal or a type.
pub(super) fn origin_mutability_literal(
    name: &str,
    binder: &str,
    argument: &mojito_ast::ast::ParamArg,
) -> Result<Option<bool>, TypeError> {
    use mojito_ast::ast::ParamArg;
    let mut value = argument;
    while let ParamArg::Named { value: inner, .. } = value {
        value = inner;
    }
    let mismatch = |found: &str| TypeError::TypeMismatch {
        expected: ScalarKind::Bool.name().to_string(),
        found: found.to_string(),
        context: format!("parameter '{binder}' of '{name}'"),
    };
    match value {
        ParamArg::Value(expression) => match &expression.kind {
            ExprKind::Bool(literal) => Ok(Some(*literal)),
            ExprKind::Int(_) => Err(mismatch(ScalarKind::IntLiteral.name())),
            ExprKind::Float(_) => Err(mismatch(ScalarKind::FloatLiteral.name())),
            ExprKind::Str(_) => Err(mismatch(ScalarKind::StringLiteral.name())),
            _ => Ok(None),
        },
        ParamArg::Named { .. } => Ok(None),
    }
}

fn method_value_ty(sig: &MethodSig, owner: &Ty) -> Ty {
    let mut func = method_func_ty(sig, mojito_types::origin::CallableEnvironment::Thin);
    if is_initializer_sig(sig) {
        func.ret = sig
            .refined_self
            .as_ref()
            .map_or(owner, TableType::ty)
            .clone();
    } else if sig.has_self {
        func = with_receiver_parameter(func, sig.self_convention, sig.self_ref.as_ref(), owner);
    }
    if sig.declared.decls().is_empty() {
        return TyKind::Func(Box::new(func)).into();
    }
    Ty::func_generator(GenericFuncTy {
        decls: sig.declared.decls().to_vec(),
        func,
    })
}

/// `func`, a method's call surface, with its `self` receiver of type
/// `owner` passed under `convention` and `ref` contract `self_ref` as the
/// leading positional parameter: each reference contract naming the
/// receiver names that parameter, and every other parameter's index moves
/// past it.
fn with_receiver_parameter(
    mut func: FuncTy,
    convention: Option<mojito_ast::ast::ArgConvention>,
    self_ref: Option<&RefSig>,
    owner: &Ty,
) -> FuncTy {
    let shift = |sig: &RefSig| RefSig {
        origin: receiver_shifted_origin(&sig.origin),
        mutability: sig.mutability.clone(),
        address_space: sig.address_space.clone(),
    };
    func.ref_params = std::iter::once(self_ref.map(shift))
        .chain(func.ref_params.iter().map(|sig| sig.as_ref().map(shift)))
        .collect();
    func.ref_return = func.ref_return.as_deref().map(|sig| Box::new(shift(sig)));
    func.params.insert(0, owner.clone());
    func.names.insert(0, "self".to_string());
    func.required.insert(0, true);
    func.conventions.insert(0, convention);
    func.positional_only = Some(func.positional_only.map_or(1, |count| count + 1));
    func.keyword_only = func.keyword_only.map(|index| index + 1);
    func
}

/// `origin`, a reference contract of a method's call surface, read on the
/// function whose first parameter is the receiver.
fn receiver_shifted_origin(origin: &SigOrigin) -> SigOrigin {
    match origin {
        SigOrigin::Self_ => SigOrigin::Param(0),
        SigOrigin::Param(index) => SigOrigin::Param(index + 1),
        SigOrigin::Projected(base, segments) => {
            SigOrigin::Projected(Box::new(receiver_shifted_origin(base)), segments.clone())
        }
        SigOrigin::Union(members) => {
            SigOrigin::Union(members.iter().map(receiver_shifted_origin).collect())
        }
        other => other.clone(),
    }
}

/// Whether `sig` is an initializer, whose `out self` receiver is its result.
fn is_initializer_sig(sig: &MethodSig) -> bool {
    sig.has_self && sig.self_convention == Some(mojito_ast::ast::ArgConvention::Out)
}

/// Whether a struct symbol names the bundled `Span` view (bare or
/// module-qualified).
fn is_span_struct_name(name: &str) -> bool {
    name == LangItem::Span.linked() || name.ends_with("$Span")
}

/// The declaration-order compile-time arguments a generic method call
/// resolved, materialized for its specialization identity, when the
/// signature declares any parameter, origins included: upstream's method
/// with only origin binders is a generator too.
pub(super) fn method_instantiation_arguments(
    signature: &MethodSig,
    arguments: &[TyArg],
) -> Option<Vec<TyArg>> {
    (!signature.declared.decls().is_empty() && arguments.len() == signature.decls().len())
        .then(|| arguments.to_vec())
}

/// [`method_instantiation_arguments`] over the whole declared list: the
/// call's `declared` arguments ([`Checker::declared_call_arguments`]) when
/// it resolved its argument view's.
pub(super) fn method_declared_arguments(
    signature: &MethodSig,
    arguments: &[TyArg],
    declared: &[TyArg],
) -> Option<Vec<TyArg>> {
    method_instantiation_arguments(signature, arguments)
        .map(|_| declared.to_vec())
        .filter(|declared| declared.len() == signature.declared.decls().len())
}

/// `callable` with each `ref` contract over a bound origin binder rebound to
/// the origin `tails` binds it to.
fn bind_callable_ref_origins(
    mut callable: Ty,
    tails: &HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
) -> Ty {
    callable.update_callable(|func| {
        let FuncTy {
            ref_params,
            ref_return,
            ..
        } = func;
        for signature in ref_params
            .iter_mut()
            .flatten()
            .chain(ref_return.as_deref_mut())
        {
            signature.origin = bind_sig_origin(&signature.origin, tails);
        }
    });
    callable
}

/// A generic function value's bracket bound
/// ([`Checker::bind_generic_callable_value`]).
struct BoundCallableValue {
    /// The function type at what the bracket bound.
    contract: Ty,
    /// The bracket's arguments over the callee's argument view.
    view: Vec<TyArg>,
    /// The bracket's arguments over the callee's whole declared list.
    declared: Vec<TyArg>,
    /// The origin binders the bracket left open.
    open: Vec<ParamDecl>,
}

/// The binding of each raw `_mlir_origin` binder of `decls` (the implicit
/// `$_mlir_origin_o` ahead of `o: Origin[mut=True]`) whose sibling
/// `origins` binds and itself does not: it holds that sibling's origin, as
/// upstream infers `o._mlir_origin` from the `o` a symbol reference binds.
fn raw_origin_bindings(decls: &[ParamDecl], origins: &[BoundOrigin]) -> Vec<BoundOrigin> {
    decls
        .iter()
        .enumerate()
        .filter_map(|(slot, decl)| {
            let ParamDecl::Origin { origin: id, .. } = decl else {
                return None;
            };
            if !decl.is_raw_origin_binder(decls) || origins.iter().any(|bound| bound.id == *id) {
                return None;
            }
            let source = ParamDecl::raw_origin_source(decls, *id)?;
            origins
                .iter()
                .find(|bound| bound.id == source)
                .map(|bound| BoundOrigin {
                    slot,
                    id: *id,
                    attribute: None,
                    ..bound.clone()
                })
        })
        .collect()
}

/// Reject a function value's bracket `arguments` over `decls` that left an
/// origin binder of `open` unbound without spelling `_` or `...` for it, as
/// upstream fails to infer a symbol reference's parameter (`first[n=6]` over
/// `def first[o: ImmOrigin, n: Int]`). An infer-only binder stays open for
/// each call to infer, and so does every binder of a reference spelling no
/// argument (`call_it[read]` over `def read[o: ImmOrigin]`), as the pin
/// infers them at each call.
fn reject_unspelled_origins(
    name: &str,
    (decls, arguments): (&[ParamDecl], &[mojito_ast::ast::ParamArg]),
    open: &[ParamDecl],
) -> Result<(), TypeError> {
    if arguments.is_empty() {
        return Ok(());
    }
    let Ok(slots) = mojito_ast::call::bracket_unbound_slots(decls, arguments) else {
        return Ok(());
    };
    let unspelled = decls.iter().zip(&slots.open).find(|(decl, marker)| {
        marker.is_none() && !CompileTimeParam::infer_only(*decl) && open.contains(decl)
    });
    unspelled.map_or(Ok(()), |(decl, _)| {
        Err(TypeError::CannotInferParam {
            name: name.to_string(),
            param: decl.name().to_string(),
        })
    })
}

/// `callable` with every struct origin tail of its parameter, collector,
/// and result types that names an explicitly bound origin binder rebound to
/// that origin (`g[origin_of(xs)]` over `-> Pointer[Span[Int, o], …]`), and
/// every pointer nested in them (`-> Pointer[Pointer[Int, o], …]`) too.
fn bind_callable_origins(
    mut callable: Ty,
    tails: &HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
    binder_mutability: super::origins::BinderMutability<'_>,
) -> Ty {
    if tails.is_empty() {
        return callable;
    }
    if callable.callable().is_none() {
        return callable;
    }
    callable.update_callable(|func| {
        let FuncTy {
            params,
            variadic,
            kw_variadic,
            ret,
            ..
        } = func;
        let bind = |ty: &mut Ty| *ty = bind_struct_origins(ty, tails, binder_mutability);
        params.iter_mut().for_each(bind);
        variadic
            .iter_mut()
            .chain(kw_variadic.iter_mut())
            .for_each(&bind);
        bind(ret);
    });
    callable
}

/// The struct value binders `decls` bound to the receiver's arguments
/// `targs`, by identity, for replacing them inside a member's parameter
/// expressions.
fn owner_value_bindings(
    decls: &[ParamDecl],
    targs: &[TyArg],
) -> mojito_types::param_expr::ParamBindings {
    let mut bindings = mojito_types::param_expr::ParamBindings::new();
    bindings.bind_value_arguments(decls, targs);
    bindings
}

/// Whether the origin binder declared at `slot` among `decls` names
/// `binder` as its mutability (`o: Origin[mut=mut]`).
fn governs_origin(decls: &[ParamDecl], binder: &ParamDecl, slot: usize) -> bool {
    matches!(decls.get(slot), Some(ParamDecl::Origin {
        mutability: mojito_types::types::OriginMutability::Binder(mutability),
        ..
    }) if mutability.id == *binder.id())
}

/// Check a `mut=` argument binding the mutability binder `binder` of
/// `name`: a `Bool`, or a value spelling one (`Self.mut`, `_`), and `True`
/// only when the origin `origins` bind the slot it governs to may be
/// mutable.
fn check_origin_mutability_argument(
    name: &str,
    decls: &[ParamDecl],
    binder: &ParamDecl,
    argument: &mojito_ast::ast::ParamArg,
    origins: &[BoundOrigin],
) -> Result<(), TypeError> {
    let literal = origin_mutability_literal(name, binder.name(), argument)?;
    let immutable_slot = origins.iter().find(|bound| {
        bound.mutability == Some(mojito_types::origin::Mutability::Immutable)
            && governs_origin(decls, binder, bound.slot)
    });
    if literal == Some(true)
        && let Some(bound) = immutable_slot
    {
        return Err(TypeError::TypeMismatch {
            expected: format!(
                "a mutable origin for parameter '{}' of '{name}'",
                decls[bound.slot].name()
            ),
            found: "an immutable origin".to_string(),
            context: "explicit origin argument".to_string(),
        });
    }
    Ok(())
}
