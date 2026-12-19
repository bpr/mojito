//! The contract ABI check of a call through a function value.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

/// Why the physical shape an indirect caller derives from its contract
/// `abi` disagrees with the compiled target `name` the thunk forwards to,
/// over `captures` leading captures, or `None` when it agrees: out-pointer
/// kind, result form, and parameter classification and reference-ness must
/// match slot for slot after the capture prefix, or the call would pass
/// values where pointers are expected. Checked programs agree.
pub fn contract_target_disagreement(
    abi: &ContractAbi,
    target: &FnSignature,
    captures: usize,
    name: &str,
) -> Option<String> {
    let disagree = Some(format!(
        "indirect-call contract disagreeing with compiled `{name}`"
    ));
    if target.byref_result && target.outcome.is_some() && captures == 0 {
        return Some(format!(
            "a function value of the raising initializer `{name}` (roadmap R2032)"
        ));
    }
    // A `byref_result`, the target's last parameter, is the value's
    // result: its sret slot, its scalar result, or nothing when it is
    // zero-sized.
    let receiver = usize::from(target.byref_result && captures == 0);
    let agrees = match (receiver, target.params.last()) {
        (0, _) => true,
        (_, Some(LowerTy::Aggregate { .. })) => abi.sret.is_some(),
        (_, Some(LowerTy::Scalar(_))) => abi.sret.is_none() && abi.returns_value,
        (_, Some(LowerTy::ZeroSized)) => abi.sret.is_none() && !abi.returns_value,
        (_, None) => false,
    };
    if !agrees {
        return disagree;
    }
    let target_sret = target.sret.is_some()
        || matches!(target.params.last(), Some(LowerTy::Aggregate { .. })) && receiver == 1;
    if abi.outcome.is_some() != target.outcome.is_some()
        || abi.returns_reference != (target.result_form == ResultForm::Reference)
        || abi.outcome.as_ref().is_some_and(|o| o.ok_is_reference)
            != target.outcome.as_ref().is_some_and(|o| o.ok_is_reference)
        || abi.sret.is_some() != target_sret
        || abi.params.len() + captures + receiver != target.params.len()
    {
        return disagree;
    }
    let agree = abi.params.iter().enumerate().all(|(index, param)| {
        let target_index = captures + index;
        let target_param = &target.params[target_index];
        let contract_ref = abi.ref_params.get(index).copied().unwrap_or(false);
        let target_ref = target
            .ref_params
            .get(target_index)
            .copied()
            .unwrap_or(false);
        contract_ref == target_ref
            && match (param, target_param) {
                (LowerTy::Scalar(a), LowerTy::Scalar(b)) => a == b,
                (LowerTy::Aggregate { .. }, LowerTy::Aggregate { .. })
                | (LowerTy::ZeroSized, LowerTy::ZeroSized) => true,
                _ => false,
            }
    });
    if agree { None } else { disagree }
}
