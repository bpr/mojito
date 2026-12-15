//! A declared body's copy of its signature, which upstream's body reads
//! from its generator.
//!
//! A `kgen.generator` holds its signature once, in `funcTypeGenerator`
//! and `functionType`, and its region types each entry argument by the
//! latter's inputs. A [`MirFunction`] keeps its own copy (`param_types`,
//! the convention flags, the result, and the raising contract), which must
//! be its declaration's: a regular parameter's type and every flag come
//! from the declaration, and the receiver and collectors, whose declared
//! types the declaration does not spell per body, are typed by their entry
//! registers (or, before `lower-memory`, their slots). The verifier
//! (`verify/signature.rs`), the dialect's import (which refuses a copy
//! that disagrees), and its export (which derives the copy) all read this
//! one derivation, so the rule and the round trip cannot drift.

use super::{MirFunction, MirFunctionDeclaration, SlotParameter, is_deinit, is_owned, is_ref};
use mojito_ast::ast::ArgConvention;
use mojito_hir::hir::VarId;
use mojito_types::types::Ty;

/// A body's copy of its signature: one entry per parameter slot, receiver
/// and collectors included, then the result and raising contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureCopy {
    pub param_types: Vec<Ty>,
    pub owned_params: Vec<bool>,
    pub deinit_params: Vec<bool>,
    pub ref_params: Vec<bool>,
    pub returns_reference: bool,
    pub ret_ty: Option<Ty>,
    pub raises: bool,
    pub error_ty: Option<Ty>,
}

impl SignatureCopy {
    /// The copy `function` keeps.
    pub fn of(function: &MirFunction) -> Self {
        Self {
            param_types: function.param_types.clone(),
            owned_params: function.owned_params.clone(),
            deinit_params: function.deinit_params.clone(),
            ref_params: function.ref_params.clone(),
            returns_reference: function.returns_reference,
            ret_ty: function.ret_ty.clone(),
            raises: function.raises,
            error_ty: function.error_ty.clone(),
        }
    }

    /// The copy a body of `declaration` must keep, its receiver and
    /// collectors typed by `slot_ty` (the body's own, [`body_slot_ty`]);
    /// `None` when `slot_ty` types one of them by nothing.
    pub fn declared(
        declaration: &MirFunctionDeclaration,
        slot_ty: impl Fn(usize) -> Option<Ty>,
    ) -> Option<Self> {
        let slots = (0..declared_slot_count(declaration))
            .map(|slot| declared_slot(declaration, slot, &slot_ty))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            owned_params: slots.iter().map(|(_, c)| is_owned(c)).collect(),
            deinit_params: slots.iter().map(|(_, c)| is_deinit(c)).collect(),
            ref_params: slots.iter().map(|(_, c)| is_ref(c)).collect(),
            param_types: slots.into_iter().map(|(ty, _)| ty).collect(),
            returns_reference: declaration.returns_reference,
            ret_ty: Some(declaration.ret_ty.clone()),
            raises: declaration.raises,
            error_ty: declaration.error_ty.clone(),
        })
    }

    /// The copy of an undeclared body (the module initializer), which
    /// takes no parameters and returns no reference; its result is its
    /// generator's to give.
    pub const fn undeclared(raises: bool, error_ty: Option<Ty>) -> Self {
        Self {
            param_types: Vec::new(),
            owned_params: Vec::new(),
            deinit_params: Vec::new(),
            ref_params: Vec::new(),
            returns_reference: false,
            ret_ty: None,
            raises,
            error_ty,
        }
    }

    /// Write the copy into `function`.
    pub fn apply(self, function: &mut MirFunction) {
        function.param_types = self.param_types;
        function.owned_params = self.owned_params;
        function.deinit_params = self.deinit_params;
        function.ref_params = self.ref_params;
        function.returns_reference = self.returns_reference;
        function.ret_ty = self.ret_ty;
        function.raises = self.raises;
        function.error_ty = self.error_ty;
    }
}

/// The type of the value an entry register of type `entry` binds: a
/// by-address parameter's entry is a `!kgen.pointer` to it, any other's
/// the value itself.
pub fn entry_parameter_ty(entry: &Ty) -> &Ty {
    entry.kind().kgen_pointee().unwrap_or(entry)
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

/// Each way `function`'s copy of its signature differs from the one its
/// declaration gives ([`SignatureCopy::declared`]), one finding per field.
pub fn signature_copy_findings(
    name: &str,
    function: &MirFunction,
    declaration: &MirFunctionDeclaration,
) -> Vec<String> {
    let declared = declared_slot_count(declaration);
    let kept = SignatureCopy::of(function);
    let lengths = [
        kept.param_types.len(),
        kept.owned_params.len(),
        kept.deinit_params.len(),
        kept.ref_params.len(),
    ];
    if let Some(&found) = lengths.iter().find(|&&len| len != declared) {
        return vec![format!(
            "MIR function '{name}' has {found} parameter slots, where its declaration declares \
             {declared}"
        )];
    }
    let mut findings = Vec::new();
    let mut differs = |field: String, found: String, expected: String| {
        findings.push(format!(
            "MIR function '{name}' keeps {field} {found}, where its declaration gives {expected}"
        ));
    };
    for slot in 0..declared {
        let Some((ty, convention)) =
            declared_slot(declaration, slot, &|slot| body_slot_ty(function, slot))
        else {
            differs(
                format!("parameter {slot}'s type"),
                format!("`{}`", kept.param_types[slot]),
                "a type its entry does not".to_string(),
            );
            continue;
        };
        if kept.param_types[slot] != ty {
            differs(
                format!("parameter {slot}'s type"),
                format!("`{}`", kept.param_types[slot]),
                format!("`{ty}`"),
            );
        }
        let flags = [
            ("owned", kept.owned_params[slot], is_owned(&convention)),
            ("deinit", kept.deinit_params[slot], is_deinit(&convention)),
            ("ref", kept.ref_params[slot], is_ref(&convention)),
        ];
        for (flag, found, expected) in flags {
            if found != expected {
                differs(
                    format!("parameter {slot}'s {flag} flag"),
                    found.to_string(),
                    expected.to_string(),
                );
            }
        }
    }
    if kept.returns_reference != declaration.returns_reference {
        differs(
            "returns_reference".to_string(),
            kept.returns_reference.to_string(),
            declaration.returns_reference.to_string(),
        );
    }
    if kept.ret_ty.as_ref() != Some(&declaration.ret_ty) {
        differs(
            "the result".to_string(),
            kept.ret_ty
                .as_ref()
                .map_or_else(|| "absent".to_string(), |ty| format!("`{ty}`")),
            format!("`{}`", declaration.ret_ty),
        );
    }
    if kept.raises != declaration.raises {
        differs(
            "raises".to_string(),
            kept.raises.to_string(),
            declaration.raises.to_string(),
        );
    }
    if kept.error_ty != declaration.error_ty {
        let spelled = |ty: &Option<Ty>| {
            ty.as_ref()
                .map_or_else(|| "none".to_string(), |ty| format!("`{ty}`"))
        };
        differs(
            "the error type".to_string(),
            spelled(&kept.error_ty),
            spelled(&declaration.error_ty),
        );
    }
    findings
}

/// The parameter slots a body of `declaration` binds: its receiver, its
/// regular parameters, and its collectors.
fn declared_slot_count(declaration: &MirFunctionDeclaration) -> usize {
    usize::from(declaration.has_receiver)
        + declaration.param_types.len()
        + usize::from(declaration.variadic.is_some())
        + usize::from(declaration.kw_variadic.is_some())
}

/// Slot `slot`'s type and convention in a body of `declaration`, a
/// receiver or collector typed by `slot_ty`.
fn declared_slot(
    declaration: &MirFunctionDeclaration,
    slot: usize,
    slot_ty: &impl Fn(usize) -> Option<Ty>,
) -> Option<(Ty, Option<ArgConvention>)> {
    match declaration.slot_parameter(slot) {
        SlotParameter::Position(index) => Some((
            declaration.param_types.get(index)?.clone(),
            declaration.param_conventions.get(index).copied().flatten(),
        )),
        SlotParameter::Receiver => Some((slot_ty(slot)?, declaration.receiver_convention)),
        SlotParameter::Variadic => Some((slot_ty(slot)?, declaration.variadic_convention)),
        SlotParameter::KwVariadic => Some((slot_ty(slot)?, declaration.kw_variadic_convention)),
    }
}
