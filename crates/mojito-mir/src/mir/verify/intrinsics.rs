//! Intrinsic index/slice verification and generic callable-contract
//! instantiation.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::FuncTy;
use mojito_types::types::TyKind;

pub(super) fn verify_intrinsic_index(
    prefix: &str,
    intrinsic: MirIntrinsicSubscript,
    base: Option<&Ty>,
    index: Option<&Ty>,
    dest: Option<&Ty>,
    errors: &mut Vec<String>,
) {
    if let Some(index) = index
        && index.is_int_literal()
    {
        errors.push(format!(
            "{prefix}: intrinsic index is the literal {index}, which no conversion \
             materialized at Int"
        ));
    } else if let Some(index) = index
        && !types_compatible(index, &Ty::int())
        && !index.is_uint()
    {
        errors.push(format!(
            "{prefix}: intrinsic index has non-Indexer register type {index}"
        ));
    }

    let references: Vec<Ty>;
    let result_candidates = match (intrinsic, base.map(Ty::kind)) {
        (
            MirIntrinsicSubscript::TupleStorage,
            Some(TyKind::LitRefPack {
                elements,
                origin,
                mutability,
            }),
        ) => {
            references = elements
                .iter()
                .map(|element| {
                    Ty::lit_ref(mojito_types::origin::RefTy {
                        referent: element.clone(),
                        origin: origin.clone(),
                        mutability: mutability.clone(),
                        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                    })
                })
                .collect();
            Some(references.iter().collect::<Vec<_>>())
        }
        (
            MirIntrinsicSubscript::TupleStorage,
            Some(TyKind::Tuple(elements) | TyKind::RuntimePack(elements)),
        ) => Some(elements.iter().collect::<Vec<_>>()),
        (MirIntrinsicSubscript::TupleStorage, Some(base)) => tuple_elements(base),
        (MirIntrinsicSubscript::VariadicStorage, Some(TyKind::VariadicPack(element))) => {
            Some(vec![element])
        }
        // An elaborated pack is the tuple its call site collected: the
        // elaborator rewrites the pack's type at the instance's arity and
        // keeps the subscript. An empty instance keeps no element type to
        // check against; its every read is out of range and traps.
        (
            MirIntrinsicSubscript::VariadicStorage,
            Some(TyKind::Tuple(elements) | TyKind::RuntimePack(elements)),
        ) => (!elements.is_empty()).then(|| elements.iter().collect::<Vec<_>>()),
        (MirIntrinsicSubscript::ComptimeList, Some(TyKind::ComptimeList(element))) => {
            Some(vec![element])
        }
        (_, Some(base)) => {
            errors.push(format!(
                "{prefix}: intrinsic {intrinsic:?} is incompatible with checked base type {base}"
            ));
            return;
        }
        (_, None) => return,
    };

    if let (Some(dest), Some(candidates)) = (dest, result_candidates)
        && !candidates.iter().any(|candidate| {
            types_compatible(dest, candidate)
                || matches!(candidate.kind(), TyKind::Ref(reference) if types_compatible(dest, &reference.referent))
        })
    {
        errors.push(format!(
            "{prefix}: intrinsic {intrinsic:?} result type {dest} is incompatible with its checked element type"
        ));
    }
}

/// Element types a raw MIR place projection may select. Nominal collection
/// indexing is absent by construction: it must retain a checked call contract
/// instead of becoming storage navigation. Public Tuple spellings are accepted
/// only for the narrow compiler-owned storage bridge already represented by a
/// projection place.
pub(super) fn indexed_place_element_types(base: &Ty) -> Option<Vec<Ty>> {
    match base.kind() {
        TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => Some(elements.clone()),
        TyKind::VariadicPack(element) | TyKind::ComptimeList(element) => {
            Some(vec![element.clone()])
        }
        pointer if let Some((element, _)) = pointer.pointer_layout() => Some(vec![element.clone()]),
        other => tuple_elements(other).map(|elements| elements.into_iter().cloned().collect()),
    }
}

/// Verify an indirect call whose callee register carries a checked anonymous
/// callable contract. Unlike nominal dispatch, there is no concrete MIR
/// declaration to consult: the `TyKind::Func` retained on the bounded parameter is
/// the declaration and must be checked directly.
#[allow(
    clippy::too_many_arguments,
    clippy::ref_option,
    reason = "TODO: take Option<&T>"
)]
pub(super) fn verify_callable_contract_call(
    cx: &InstrCx<'_>,
    contract: &Ty,
    call_raises: Option<&Ty>,
    dest: Reg,
    args: &[Reg],
    spread: Option<usize>,
    errors: &mut Vec<String>,
) {
    let (prefix, function) = (cx.prefix, cx.function);
    let Some(
        signature @ FuncTy {
            params,
            ret,
            required,
            conventions,
            ref_return,
            raises,
            error,
            ..
        },
    ) = contract.callable()
    else {
        return;
    };
    if *raises != call_raises.is_some() {
        errors.push(format!(
            "{prefix}: indirect-call raising metadata does not match its callable contract"
        ));
    } else if let (Some(found), Some(expected)) = (call_raises, error.as_ref())
        && !types_compatible(found, expected)
    {
        errors.push(format!(
            "{prefix}: indirect-call error type {found} does not match callable contract {expected}"
        ));
    }
    if required.len() != params.len() {
        errors.push(format!(
            "{prefix}: callable contract required-mask length does not match its parameters"
        ));
    }
    match crate::mir::signature_operand_parameters(signature, args.len(), spread) {
        Some(parameters) => {
            let operands = super::calls::bound_operands(args, &parameters);
            super::calls::verify_operand_types(
                cx,
                "indirect callable",
                params,
                conventions,
                &operands,
                errors,
            );
            let addressed = crate::mir::signature_by_address_operands(
                signature,
                args.len(),
                spread,
                cx.declarations,
            )
            .unwrap_or_default();
            for (index, (operand, by_address)) in operands.iter().zip(addressed).enumerate() {
                if by_address.is_some()
                    && let Some(found) = function.reg_types.get(&operand.register.0)
                    && operand
                        .parameter
                        .and_then(|parameter| params.get(parameter))
                        .is_none_or(|expected| {
                            crate::mir::addressed_operand(found, expected).is_none()
                        })
                {
                    errors.push(format!(
                        "{prefix}: argument {index} of indirect callable is received by address but passes a {found} value"
                    ));
                }
            }
        }
        None => errors.push(format!(
            "{prefix}: indirect call does not bind its callable contract"
        )),
    }
    if let Some(found) = function.reg_types.get(&dest.0) {
        let found_value = match (
            ref_return.is_some(),
            crate::mir::addressed_operand(found, ret),
        ) {
            (true, Some(reference)) => {
                if let Some(signature) = ref_return.as_deref() {
                    let mutability_matches = match signature.mutability {
                        mojito_types::origin::SigMutability::Immutable => {
                            reference.mutability == mojito_types::origin::Mutability::Immutable
                        }
                        mojito_types::origin::SigMutability::Mutable => {
                            reference.mutability == mojito_types::origin::Mutability::Mutable
                        }
                        mojito_types::origin::SigMutability::BoolParam(_)
                        | mojito_types::origin::SigMutability::Infer => true,
                    };
                    if !mutability_matches {
                        errors.push(format!(
                            "{prefix}: indirect-call reference result mutability does not match its callable contract"
                        ));
                    }
                    let origin_matches = match &signature.origin {
                        mojito_types::origin::SigOrigin::Bound(expected) => {
                            &reference.origin == expected
                        }
                        mojito_types::origin::SigOrigin::Static => {
                            reference.origin == mojito_types::origin::Origin::Static
                        }
                        mojito_types::origin::SigOrigin::Untracked { mutable } => {
                            reference.origin
                                == mojito_types::origin::Origin::Untracked { mutable: *mutable }
                        }
                        mojito_types::origin::SigOrigin::UnsafeAny { .. }
                        | mojito_types::origin::SigOrigin::Self_
                        | mojito_types::origin::SigOrigin::Param(_)
                        | mojito_types::origin::SigOrigin::Projected(_, _)
                        | mojito_types::origin::SigOrigin::Union(_)
                        | mojito_types::origin::SigOrigin::Infer
                        | mojito_types::origin::SigOrigin::Carried(_) => true,
                    };
                    if !origin_matches {
                        errors.push(format!(
                            "{prefix}: indirect-call reference result origin does not match its callable contract"
                        ));
                    }
                }
                &reference.referent
            }
            (true, None) => {
                errors.push(format!(
                    "{prefix}: indirect-call result has type {found}, contract returns a reference to {ret}"
                ));
                return;
            }
            (false, Some(_)) => {
                errors.push(format!(
                    "{prefix}: indirect-call result is a reference, contract returns {ret} by value"
                ));
                return;
            }
            (false, None) => found,
        };
        if !types_compatible(found_value, ret) {
            errors.push(format!(
                "{prefix}: indirect-call result has type {found}, contract returns {ret}"
            ));
        }
    }
}
