//! Type/field equivalence, constant-register scans, and callable
//! canonicalization.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::FuncTy;
use mojito_types::types::TyKind;

/// Field-list equivalence for name-colliding struct instances: strict
/// structural equality except that pointer types collapse (one opaque
/// target word, drop-inert) and origins erase, recursing through nested
/// aggregate shapes and reference referents.
pub(super) fn fields_equivalent(a: &[(String, Ty)], b: &[(String, Ty)]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((a_name, a_ty), (b_name, b_ty))| a_name == b_name && ty_equivalent(a_ty, b_ty))
}

pub(super) fn ty_equivalent(a: &Ty, b: &Ty) -> bool {
    match (a.kind(), b.kind()) {
        (a, b) if a.is_pointer_layout() && b.is_pointer_layout() => true,
        (TyKind::KgenPointer { .. }, TyKind::KgenPointer { .. }) => true,
        (TyKind::LitRefPack { elements: a, .. }, TyKind::LitRefPack { elements: b, .. }) => {
            a.len() == b.len()
        }
        // A reference is one target word whatever its origin.
        (TyKind::Ref(a), TyKind::Ref(b)) => {
            a.mutability == b.mutability && ty_equivalent(&a.referent, &b.referent)
        }
        (a, b)
            if let (Some((a_name, a_args)), Some((b_name, b_args))) =
                (a.as_non_simd_struct(), b.as_non_simd_struct()) =>
        {
            a_name == b_name
                && a_args.len() == b_args.len()
                && a_args.iter().zip(b_args).all(|(a, b)| match (a, b) {
                    (TyArg::Ty(a), TyArg::Ty(b)) => ty_equivalent(a, b),
                    // The origin tail erases from the runtime ABI.
                    (TyArg::Origin(..), TyArg::Origin(..)) => true,
                    _ => a == b,
                })
        }
        (TyKind::Tuple(a), TyKind::Tuple(b)) | (TyKind::RuntimePack(a), TyKind::RuntimePack(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| ty_equivalent(a, b))
        }
        (TyKind::VariadicPack(a), TyKind::VariadicPack(b)) => ty_equivalent(a, b),
        (
            TyKind::PopArray {
                size: a_size,
                element: a,
            },
            TyKind::PopArray {
                size: b_size,
                element: b,
            },
        ) => a_size == b_size && ty_equivalent(a, b),
        _ => a == b,
    }
}

/// How many leading method `param_decls` restate the owner struct's own
/// parameters: `__init__` declarations prepend them (`src/mir.rs`), and the
/// owner-bound instance identity already carries their solutions.
pub(super) fn owner_covered_prefix(
    struct_params: &[ParamDecl],
    method_params: &[ParamDecl],
) -> usize {
    if struct_params.is_empty() || method_params.len() < struct_params.len() {
        return 0;
    }
    if struct_params
        .iter()
        .zip(method_params)
        .all(|(s, m)| s.id() == m.id())
    {
        struct_params.len()
    } else {
        0
    }
}

/// Structural type equality that ignores `ref` and struct origin components
/// (which erase from the runtime ABI and vary per call site), while still
/// requiring mutability agreement. A `Pointer` is the struct upstream
/// declares, so its `mut` and address-space value arguments compare as any
/// struct's value arguments do.
pub(super) fn ty_equal_modulo_origins(a: &Ty, b: &Ty) -> bool {
    match (a.kind(), b.kind()) {
        (TyKind::Ref(a), TyKind::Ref(b)) => {
            a.mutability == b.mutability
                && a.address_space == b.address_space
                && ty_equal_modulo_origins(&a.referent, &b.referent)
        }
        (
            TyKind::KgenPointer {
                element: a,
                address_space: a_space,
            },
            TyKind::KgenPointer {
                element: b,
                address_space: b_space,
            },
        ) => a_space == b_space && ty_equal_modulo_origins(a, b),
        (TyKind::LitRefPack { elements: a, .. }, TyKind::LitRefPack { elements: b, .. }) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| ty_equal_modulo_origins(a, b))
        }
        (a, b)
            if let (Some((a_name, a_args)), Some((b_name, b_args))) =
                (a.as_non_simd_struct(), b.as_non_simd_struct()) =>
        {
            a_name == b_name
                && a_args.len() == b_args.len()
                && a_args.iter().zip(b_args).all(|(a, b)| match (a, b) {
                    (TyArg::Ty(a), TyArg::Ty(b)) => ty_equal_modulo_origins(a, b),
                    (TyArg::Origin(..), TyArg::Origin(..)) => true,
                    _ => a == b,
                })
        }
        (TyKind::Tuple(a), TyKind::Tuple(b))
        | (TyKind::RuntimePack(a), TyKind::RuntimePack(b))
        | (TyKind::Variant(a), TyKind::Variant(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| ty_equal_modulo_origins(a, b))
        }
        (TyKind::ComptimeList(a), TyKind::ComptimeList(b))
        | (TyKind::ParamList(a), TyKind::ParamList(b))
        | (TyKind::VariadicPack(a), TyKind::VariadicPack(b)) => ty_equal_modulo_origins(a, b),
        // Callable environments (`thin` vs `capturing[origin@N]`) and
        // parameter-name/convention spellings erase from the runtime ABI:
        // one two-word value shape serves every `def(...)` contract with the
        // same parameter/return/raising structure.
        (TyKind::Func(a_func), TyKind::Func(b_func)) => {
            let FuncTy {
                params: a_params,
                ret: a_ret,
                required: a_required,
                variadic: a_variadic,
                kw_variadic: a_kw_variadic,
                positional_only: a_positional_only,
                keyword_only: a_keyword_only,
                raises: a_raises,
                error: a_error,
                ..
            } = &**a_func;
            let FuncTy {
                params: b_params,
                ret: b_ret,
                required: b_required,
                variadic: b_variadic,
                kw_variadic: b_kw_variadic,
                positional_only: b_positional_only,
                keyword_only: b_keyword_only,
                raises: b_raises,
                error: b_error,
                ..
            } = &**b_func;
            let option_eq = |a: &Option<Ty>, b: &Option<Ty>| match (a, b) {
                (Some(a), Some(b)) => ty_equal_modulo_origins(a, b),
                (None, None) => true,
                _ => false,
            };
            a_raises == b_raises
                && a_required == b_required
                && a_positional_only == b_positional_only
                && a_keyword_only == b_keyword_only
                && a_params.len() == b_params.len()
                && a_params
                    .iter()
                    .zip(b_params)
                    .all(|(a, b)| ty_equal_modulo_origins(a, b))
                && ty_equal_modulo_origins(a_ret, b_ret)
                && option_eq(a_variadic, b_variadic)
                && option_eq(a_kw_variadic, b_kw_variadic)
                && option_eq(a_error, b_error)
        }
        _ => a == b,
    }
}

/// Materialize literal types nested inside a solution (`Tuple[IntLiteral,
/// IntLiteral]` → `[Int, Int]`): instance symbols spell them materialized, so
/// two solutions differing only there are one instance, not a symbol
/// collision. A top-level literal is the record's own spelling and stays.
pub(super) fn materialize_nested_literals(ty: &Ty) -> Ty {
    fn leaf(ty: &Ty) -> Ty {
        match ty.kind() {
            kind if kind.is_int_literal() => Ty::int(),
            kind if kind.is_float_literal() => Ty::float64(),
            _ => materialize_nested_literals(ty),
        }
    }
    match ty.kind() {
        struct_ty
            if let Some(_) = struct_ty.as_non_simd_struct()
                && ty.is_closed() =>
        {
            ty.clone()
        }
        struct_ty if let Some((name, arguments)) = struct_ty.as_non_simd_struct() => {
            ty.reusing(TyKind::Struct(
                name.clone(),
                arguments
                    .iter()
                    .map(|argument| match argument {
                        TyArg::Ty(ty) => TyArg::Ty(leaf(ty)),
                        other => other.clone(),
                    })
                    .collect(),
            ))
        }
        TyKind::Tuple(elements) => TyKind::Tuple(elements.iter().map(leaf).collect()).into(),
        TyKind::RuntimePack(elements) => {
            TyKind::RuntimePack(elements.iter().map(leaf).collect()).into()
        }
        TyKind::Variant(elements) => TyKind::Variant(elements.iter().map(leaf).collect()).into(),
        _ => ty.clone(),
    }
}

pub(super) fn canonicalize_callable(ty: &Ty) -> Ty {
    let mut canonical = ty.clone();
    erase_callable_environments(&mut canonical);
    canonical
}

/// Erase the callable-environment spelling from every `TyKind::Func` in `ty`,
/// recursively, but `thin`'s. A capture set is a semantic origin fact with
/// no runtime ABI: instance identity and binding solutions must not split
/// on it (two capture sets over different places name the same closure
/// value). `thin` is part of the type, as at the pin, which a struct
/// instance's member spells as its caller does.
pub(super) fn erase_callable_environments(ty: &mut Ty) {
    let erases = match ty.kind() {
        TyKind::Func(_)
        | TyKind::Tuple(_)
        | TyKind::RuntimePack(_)
        | TyKind::Variant(_)
        | TyKind::ComptimeList(_)
        | TyKind::VariadicPack(_)
        | TyKind::KgenPointer { .. }
        | TyKind::Ref(_)
        | TyKind::LitRefPack { .. } => true,
        pointer if pointer.is_pointer_layout() => true,
        struct_ty if let Some(_) = struct_ty.as_non_simd_struct() => !ty.is_closed(),
        _ => false,
    };
    if !erases {
        return;
    }
    if let Some(mut reference) = ty.kind().pointer_lit_ref() {
        erase_callable_environments(&mut reference.referent);
        *ty = Ty::pointer_from_lit_ref(&reference);
        return;
    }
    ty.update(|kind| match kind {
        TyKind::Func(func) => {
            let FuncTy {
                environment,
                params,
                ret,
                variadic,
                kw_variadic,
                error,
                ..
            } = &mut **func;

            if *environment != mojito_types::origin::CallableEnvironment::Thin {
                *environment = mojito_types::origin::CallableEnvironment::Default;
            }
            for param in params {
                erase_callable_environments(param);
            }
            erase_callable_environments(ret);
            if let Some(variadic) = variadic {
                erase_callable_environments(variadic);
            }
            if let Some(kw_variadic) = kw_variadic {
                erase_callable_environments(kw_variadic);
            }
            if let Some(error) = error {
                erase_callable_environments(error);
            }
        }
        TyKind::Struct(_, args) => {
            let mut erased = args.clone();
            for arg in &mut erased {
                if let TyArg::Ty(ty) = arg {
                    erase_callable_environments(ty);
                }
            }
            *args = erased;
        }
        TyKind::Tuple(elements) | TyKind::RuntimePack(elements) | TyKind::Variant(elements) => {
            for element in elements {
                erase_callable_environments(element);
            }
        }
        TyKind::ComptimeList(element)
        | TyKind::VariadicPack(element)
        | TyKind::PopArray { element, .. } => {
            erase_callable_environments(element);
        }
        TyKind::KgenPointer { element, .. }
        | TyKind::Ref(mojito_types::origin::RefTy {
            referent: element, ..
        }) => {
            erase_callable_environments(element);
        }
        TyKind::LitRefPack { elements, .. } => {
            elements.iter_mut().for_each(erase_callable_environments);
        }
        _ => {}
    });
}

/// The referent behind any number of reference layers: a reference operand
/// dispatches on its referent's nominal type.
pub(super) fn peel_refs(ty: &Ty) -> &Ty {
    let mut ty = ty;
    while let TyKind::Ref(reference) = ty.kind() {
        ty = &reference.referent;
    }
    ty
}
