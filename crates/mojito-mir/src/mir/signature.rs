//! A MIR body's signature: the declaration's [`Signature`], typing the
//! receiver and collectors by the body's entry registers (or, before
//! `lower-memory`, its slots), as upstream types its entry block
//! arguments. A [`MirFunction`] keeps no signature of its own.

use super::{MirFunction, entry_parameter_ty};
use mojito_checked::declarations::Signature;
use mojito_hir::hir::VarId;
use mojito_types::types::Ty;

/// The parameter types a [`Signature`] gives a MIR body.
pub trait BodySignature {
    /// The type slot `slot` binds, the receiver and collectors as
    /// `function` types its entry ([`body_slot_ty`]).
    fn param_ty(&self, slot: usize, function: &MirFunction) -> Option<Ty>;

    /// The type of every parameter slot of `function`, in slot order; a
    /// slot its entry types by nothing is left out.
    fn param_tys(&self, function: &MirFunction) -> Vec<Ty>;
}

impl BodySignature for Signature<'_> {
    fn param_ty(&self, slot: usize, function: &MirFunction) -> Option<Ty> {
        self.param_ty_with(slot, |slot| body_slot_ty(function, slot))
    }

    fn param_tys(&self, function: &MirFunction) -> Vec<Ty> {
        self.param_tys_with(|slot| body_slot_ty(function, slot))
    }
}

/// The type `function` gives parameter slot `slot`: once `lower-memory`
/// has lowered the slots, its entry register's ([`entry_parameter_ty`]),
/// and before that its slot's.
pub fn body_slot_ty(function: &MirFunction, slot: usize) -> Option<Ty> {
    if function.entry_regs.is_empty() {
        return VarId::try_from(slot)
            .ok()
            .and_then(|var| function.var_tys.get(&var))
            .cloned();
    }
    let entry = function.entry_regs.get(slot)?;
    function
        .reg_types
        .get(&entry.0)
        .map(|ty| entry_parameter_ty(ty).clone())
}

/// Each way `function`'s parameter slots disagree with its signature.
///
/// A declared body binds one slot per declared parameter, and types its
/// receiver and collectors by its entry; an undeclared body binds none.
pub fn signature_findings(name: &str, function: &MirFunction, signature: Signature) -> Vec<String> {
    let declared = signature.slot_count();
    if signature.declaration().is_none() {
        return if function.n_params == 0 {
            Vec::new()
        } else {
            vec![format!(
                "MIR function '{name}' takes parameters no declaration declares"
            )]
        };
    }
    if function.n_params != declared {
        return vec![format!(
            "MIR function '{name}' has {} parameter slots, where its declaration declares \
             {declared}",
            function.n_params
        )];
    }
    (0..declared)
        .filter(|&slot| signature.param_ty(slot, function).is_none())
        .map(|slot| format!("MIR function '{name}' types its parameter {slot} by nothing"))
        .collect()
}
