//! A declared body's copy of its signature is its declaration's, as
//! upstream's body reads its signature from its generator
//! ([`crate::mir::SignatureCopy`]). An undeclared body (`__toplevel__`) has
//! no declaration to keep; the dialect refuses one that takes parameters.

use crate::mir::{MirDeclarations, MirFunction, signature_copy_findings};

/// Report each way `function`'s signature copy differs from its
/// declaration's.
pub(super) fn verify_signature_copy(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    errors: &mut Vec<String>,
) {
    if let Some(declaration) = declarations.function(name) {
        errors.extend(signature_copy_findings(name, function, declaration));
    }
}
