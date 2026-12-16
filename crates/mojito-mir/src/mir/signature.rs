//! A body's signature, which upstream's body reads from its generator.
//!
//! A `kgen.generator` holds its signature once, in `funcTypeGenerator`
//! and `functionType`, and its region types each entry argument by the
//! latter's inputs; a pass reads a function's result, an argument's
//! convention, or its raising effect from the generator, never from its
//! body. A [`MirFunction`] keeps no signature either: [`Signature`] reads
//! it from the body's declaration ([`MirDeclarations::signature`]), and
//! types the receiver and collectors, whose declared types the
//! declaration does not spell per body, by their entry registers (or,
//! before `lower-memory`, their slots), as upstream types its entry block
//! arguments. An undeclared body is the module initializer's: it takes no
//! parameters, returns nothing, and never raises.

use super::{
    MirDeclarations, MirFunction, MirFunctionDeclaration, SlotParameter, is_deinit, is_owned,
    is_ref,
};
use mojito_ast::ast::ArgConvention;
use mojito_hir::hir::VarId;
use mojito_types::types::{Ty, TyKind};

/// A body's signature, read from its declaration: upstream's
/// `getFunctionType()` on the body's generator.
#[derive(Debug, Clone, Copy)]
pub struct Signature<'d> {
    declaration: Option<&'d MirFunctionDeclaration>,
}

impl<'d> Signature<'d> {
    /// The signature `declaration` gives its body; an undeclared body's
    /// ([`Self::undeclared`]) for `None`.
    pub const fn of(declaration: Option<&'d MirFunctionDeclaration>) -> Self {
        Self { declaration }
    }

    /// The module initializer's signature: no parameters, a `None`
    /// result, and no raise.
    pub const fn undeclared() -> Self {
        Self { declaration: None }
    }

    /// The declaration the signature reads, `None` for an undeclared body.
    pub const fn declaration(&self) -> Option<&'d MirFunctionDeclaration> {
        self.declaration
    }

    /// The parameter slots a body binds: its receiver, its regular
    /// parameters, its collectors, and its `byref_result`.
    pub fn slot_count(&self) -> usize {
        self.declaration.map_or(0, |declaration| {
            usize::from(declaration.has_receiver)
                + declaration.param_types.len()
                + usize::from(declaration.variadic.is_some())
                + usize::from(declaration.kw_variadic.is_some())
                + usize::from(declaration.byref_result())
        })
    }

    /// The slot of the `byref_result` the result initializes, the last
    /// parameter slot ([`MirFunctionDeclaration::byref_result`]); `None`
    /// when the function returns its result as its value.
    pub fn result_slot(&self) -> Option<usize> {
        self.declaration
            .filter(|declaration| declaration.byref_result())
            .map(|_| self.slot_count() - 1)
    }

    /// Whether the result is passed in memory
    /// ([`MirFunctionDeclaration::byref_result`]).
    pub fn byref_result(&self) -> bool {
        self.declaration
            .is_some_and(MirFunctionDeclaration::byref_result)
    }

    /// The convention slot `slot` binds by.
    pub fn convention(&self, slot: usize) -> Option<ArgConvention> {
        let declaration = self.declaration.filter(|_| slot < self.slot_count())?;
        match declaration.slot_parameter(slot) {
            SlotParameter::Receiver => declaration.receiver_convention,
            SlotParameter::Position(index) => {
                declaration.param_conventions.get(index).copied().flatten()
            }
            SlotParameter::Variadic => declaration.variadic_convention,
            SlotParameter::KwVariadic => declaration.kw_variadic_convention,
            SlotParameter::Result => Some(ArgConvention::Out),
        }
    }

    /// Whether slot `slot` is consuming (`var`): the callee owns, and
    /// drops, the value.
    pub fn is_owned(&self, slot: usize) -> bool {
        is_owned(&self.convention(slot))
    }

    /// Whether slot `slot` is a `deinit` parameter, consumed at its drop
    /// point without its whole-value `__deinit__`.
    pub fn is_deinit(&self, slot: usize) -> bool {
        is_deinit(&self.convention(slot))
    }

    /// Whether slot `slot` is a written-back reference (`mut`/`ref`).
    pub fn is_ref(&self, slot: usize) -> bool {
        is_ref(&self.convention(slot))
    }

    /// The type slot `slot` binds: a regular parameter's value type (a
    /// `ref` argument's referent, [`MirFunctionDeclaration::value_ty`]), and
    /// the receiver's or a collector's as `function` types its entry
    /// ([`body_slot_ty`]).
    pub fn param_ty(&self, slot: usize, function: &MirFunction) -> Option<Ty> {
        self.param_ty_with(slot, |slot| body_slot_ty(function, slot))
    }

    /// The type slot `slot` binds, as [`Self::param_ty`] gives it, with
    /// `entry` typing the receiver and collectors in place of a body: a
    /// function op whose entry block's arguments type them.
    pub fn param_ty_with(
        &self,
        slot: usize,
        entry: impl FnOnce(usize) -> Option<Ty>,
    ) -> Option<Ty> {
        let declaration = self.declaration.filter(|_| slot < self.slot_count())?;
        match declaration.slot_parameter(slot) {
            SlotParameter::Position(index) => declaration.value_ty(index).cloned(),
            SlotParameter::Result => Some(declaration.ret_ty.clone()),
            SlotParameter::Receiver | SlotParameter::Variadic | SlotParameter::KwVariadic => {
                entry(slot)
            }
        }
    }

    /// The type of every parameter slot of `function`, in slot order; a
    /// slot its entry types by nothing is left out.
    pub fn param_tys(&self, function: &MirFunction) -> Vec<Ty> {
        (0..self.slot_count())
            .filter_map(|slot| self.param_ty(slot, function))
            .collect()
    }

    /// What the body returns: the declared result, or the `None` type
    /// when the result is passed in memory, as upstream's full result type
    /// is `None` beside a `byref_result`, and for an undeclared body.
    pub fn ret_ty(&self) -> Ty {
        self.declaration
            .filter(|declaration| !declaration.byref_result())
            .map_or_else(Ty::none, |declaration| declaration.ret_ty.clone())
    }

    /// Whether the result is a reference.
    pub fn returns_reference(&self) -> bool {
        self.declaration
            .is_some_and(|declaration| declaration.returns_reference)
    }

    /// Whether the function raises.
    pub fn raises(&self) -> bool {
        self.declaration
            .is_some_and(|declaration| declaration.raises)
    }

    /// The declared error type of a typed `raises`.
    pub fn error_ty(&self) -> Option<&'d Ty> {
        self.declaration?.error_ty.as_ref()
    }

    /// Whether a call of the function can leave by a raise: it raises,
    /// and its error type is not `Never`, which elaborating a `raises E`
    /// at `E = Never` leaves and which no raise produces.
    pub fn can_raise(&self) -> bool {
        self.raises() && self.error_ty().is_none_or(|ty| *ty != TyKind::Never)
    }

    /// The reference mask of every slot, the receiver included.
    pub fn ref_mask(&self) -> Vec<bool> {
        (0..self.slot_count())
            .map(|slot| self.is_ref(slot))
            .collect()
    }
}

impl MirDeclarations {
    /// The signature of the body lowered as `name`, read from its
    /// declaration ([`Signature`]).
    pub fn signature(&self, name: &str) -> Signature<'_> {
        Signature::of(self.function(name))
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
