//! Subscript verification, which accepts only a storage read, and the
//! compile-time argument and capture checks calls share.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::TyKind;

/// Upstream's subscript is the `kgen.call` of its accessor, the receiver
/// its operand 0, which MIR lowering names it as
/// ([`crate::mir::call_subscript_accessors`]): a subscript naming an
/// accessor is rejected, and a storage read (`index.get` with no call)
/// must name its intrinsic and type its operands as that intrinsic does.
pub(super) fn verify_subscript_instruction(
    cx: &InstrCx<'_>,
    instruction: &MirInstr,
    errors: &mut Vec<String>,
) {
    let prefix = cx.prefix;
    match instruction {
        MirInstr::Index {
            dest,
            base,
            index,
            call: None,
            intrinsic,
        } => match intrinsic {
            Some(intrinsic) => verify_intrinsic_index(
                prefix,
                *intrinsic,
                cx.reg_ty(*base),
                cx.reg_ty(*index),
                cx.reg_ty(*dest),
                errors,
            ),
            None => errors.push(format!(
                "{prefix}: index operation must carry exactly one checked-call or intrinsic dispatch"
            )),
        },
        MirInstr::Index { .. } | MirInstr::MultiIndex { .. } | MirInstr::MultiSet { .. } => {
            errors.push(format!(
                "{prefix}: keeps the subscript `{}`{}, which MIR lowering names as the call of \
                 its accessor",
                crate::mir::text::instruction_mnemonic(instruction),
                crate::mir::instruction_subscript_call(instruction)
                    .map_or_else(String::new, |call| format!(" of `{}`", call.target))
            ));
        }
        _ => {}
    }
}

/// Runtime frame/slot capabilities are represented by a reference (a
/// source-level `ref T` or a `!lit.ref`, read off its record alone, with the
/// record's own mutability) or an origin-bearing `Pointer[T, origin]`. Static
/// pointer values use allocation arithmetic and are not valid operands for
/// `ReadRef`/`WriteRef`; a reference of static origin (a comptime value's
/// materialized storage) still addresses its referent.
pub(super) fn reference_capability(ty: &Ty) -> Option<ReferenceCapability<'_>> {
    if let Some(reference) = reference_record(ty) {
        return Some(ReferenceCapability {
            target: &reference.referent,
            permission: ReferencePermission::from_mutability(&reference.mutability),
        });
    }
    let element = ty.kind().pointer_element()?;
    let reference = ty.kind().pointer_lit_ref()?;
    // Static storage holds no frame/slot handle. Every other origin,
    // untracked and unsafe-any ones included (a `VariadicList`'s element
    // pointer, `Pointer[T, MutAnyOrigin](to=x)`), addresses its pointee
    // with the permission its `mut` argument declares.
    if matches!(
        reference.origin.uncast(),
        mojito_types::origin::Origin::Static
    ) {
        return None;
    }
    Some(ReferenceCapability {
        target: element,
        permission: ReferencePermission::from_mutability(&reference.mutability),
    })
}

/// Check a call's compile-time arguments against its callee's whole
/// declared list, each argument binding the declaration it names
/// ([`crate::mir::MirParamArg::declaration_index`]), so a non-pack
/// declaration named twice is rejected. An origin argument names its
/// origin binder and is erased; `instantiated`, when the call carries it,
/// holds a value for every declared parameter, origins included, as
/// upstream's call does. A
/// type argument occupies a slot but has no register. A value slot with
/// no register is one the call's `instantiated` arguments hold, as Mojo's
/// call carries every parameter as an attribute; a call's slots hold no
/// register at all (`verify_call_instruction`), and only a subscript's
/// compile-time index keeps one, which must be compatible with its
/// declared checked type. A value parameter the call leaves to inference
/// has no slot at all.
/// Each supplied value is checked against its declared type closed under
/// the call's `instantiated` arguments and the receiver struct's `owner`
/// arguments (`h: def(SIMD[d, 2])` at `d = DType.int32`), as the pin
/// substitutes the whole parameter list before converting an argument.
pub(super) fn verify_param_arguments(
    prefix: &str,
    function: &MirFunction,
    declarations: &[mojito_types::types::ParamDecl],
    arguments: &[crate::mir::MirParamArg],
    instantiated: &[mojito_types::types::TyArg],
    owner: Option<(
        &[mojito_types::types::ParamDecl],
        &[mojito_types::types::TyArg],
    )>,
    errors: &mut Vec<String>,
) {
    if declarations.is_empty() {
        // A specialized nominal constructor/method may retain erased source
        // type applications even though its selected MIR declaration is
        // monomorphic. They deliberately carry no register. A value argument,
        // however, would imply a runtime compile-time slot absent from the ABI.
        if arguments.iter().any(|argument| argument.value.is_some()) {
            errors.push(format!(
                "{prefix}: nongeneric call carries a compile-time value argument"
            ));
        }
        return;
    }
    // A type or value pack, whose arguments each bind one element.
    let pack = |index: usize| {
        matches!(
            declarations[index],
            mojito_types::types::ParamDecl::Type { variadic: true, .. }
                | mojito_types::types::ParamDecl::Value { variadic: true, .. }
        )
    };
    let context = mojito_types::param_expr::ParamContext::detached();
    let mut bindings = mojito_types::param_expr::ParamBindings::new();
    if let Some((owner_decls, owner_arguments)) = owner {
        bindings.bind_value_arguments(&context, owner_decls, owner_arguments);
    }
    bindings.bind_value_arguments(&context, declarations, instantiated);
    let instantiated_at = |index: usize| instantiated.get(index);
    let mut occupied = vec![false; declarations.len()];
    for argument in arguments {
        let Some(index) = argument.declaration_index(declarations) else {
            // An erased argument naming no declaration is an origin
            // argument the check bound by no declaration.
            if argument.value.is_some() {
                errors.push(format!(
                    "{prefix}: compile-time argument does not match a parameter declaration"
                ));
            }
            continue;
        };
        if occupied[index] && !pack(index) {
            errors.push(format!(
                "{prefix}: compile-time parameter '{}' is supplied more than once",
                declarations[index].name()
            ));
            continue;
        }
        occupied[index] = true;
        match (&declarations[index], argument.value) {
            // A type argument is compile-time data on the call: it has no
            // run-time form.
            (mojito_types::types::ParamDecl::Type { name, .. }, Some(_)) => {
                errors.push(format!(
                    "{prefix}: type parameter '{name}' carries a runtime register"
                ));
            }
            (mojito_types::types::ParamDecl::Value { name, .. }, None) => {
                if instantiated_at(index).is_none() {
                    errors.push(format!(
                        "{prefix}: value parameter '{name}' has no instantiated argument"
                    ));
                }
            }
            (
                declaration @ mojito_types::types::ParamDecl::Value { name, ty, .. },
                Some(register),
            ) => {
                // Each argument to a pack binds one value of its element; a
                // value pack spread whole binds the pack of its element.
                let ty = declaration.value_element_ty().unwrap_or(ty);
                let ty = &mojito_types::types::replace_parameters(&context, ty, &bindings, 0)
                    .unwrap_or_else(|_| ty.clone());
                let spread = pack(index)
                    && matches!(function.reg_types.get(&register.0).map(Ty::kind),
                        Some(TyKind::VariadicPack(element)) if types_compatible(element, ty));
                if let Some(found) = function.reg_types.get(&register.0)
                    && !spread
                    && !(declaration.binds_callables()
                        && mojito_types::types::callable_bound_accepts(found, ty))
                    && !types_compatible(found, ty)
                {
                    errors.push(format!(
                        "{prefix}: compile-time value parameter '{name}' has register type {found}, declared {ty}"
                    ));
                }
            }
            (
                mojito_types::types::ParamDecl::Type { .. }
                | mojito_types::types::ParamDecl::Origin { .. },
                None,
            ) => {}
            (mojito_types::types::ParamDecl::Origin { name, .. }, Some(_)) => {
                errors.push(format!(
                    "{prefix}: origin parameter '{name}' carries a runtime register"
                ));
            }
        }
    }
    for (index, declaration) in declarations.iter().enumerate() {
        if occupied[index] {
            continue;
        }
        if let mojito_types::types::ParamDecl::Value {
            name,
            default,
            callable_default,
            infer_only,
            variadic,
            ..
        } = declaration
            && default.is_none()
            && callable_default.is_none()
            && !infer_only
            && !variadic
            && declaration.is_argument_binder(declarations)
            && !instantiated_at(index).is_some_and(TyArg::is_value)
        {
            errors.push(format!(
                "{prefix}: required compile-time value parameter '{name}' is missing"
            ));
        }
    }
}

pub(super) fn verify_capture_accesses(
    prefix: &str,
    function: &MirFunction,
    accesses: &[crate::mir::MirCaptureAccess],
    errors: &mut Vec<String>,
) {
    for access in accesses {
        if access.root as usize >= function.var_names.len() {
            errors.push(format!(
                "{prefix}: callable capture access uses unknown owner slot {}",
                access.root
            ));
        }
    }
}
