//! A body's parameter slots are its signature's, which its declaration
//! holds, as upstream's body reads its signature from its generator
//! ([`crate::mir::Signature`]): a declared body binds one slot per declared
//! parameter and types its receiver and collectors by its entry, and an
//! undeclared body (`__toplevel__`) binds none.

use crate::mir::{MirFunction, Signature, signature_findings};

/// Report each way `function`'s parameter slots disagree with its
/// signature.
pub(super) fn verify_signature(
    name: &str,
    function: &MirFunction,
    signature: Signature,
    errors: &mut Vec<String>,
) {
    errors.extend(signature_findings(name, function, signature));
}
