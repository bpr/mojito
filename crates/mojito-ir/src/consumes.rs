//! The rules of a consuming load's lowering: what a `pointer.destroy` of
//! an element calls, and the reference a consuming load reads through.
//!
//! `pointer.take` and `pointer.destroy` are upstream's `lit.load.consume`
//! of `__get_address_as_owned_value(k)`, the second discarding what it
//! loads. `LowerLIT` makes the consuming load a plain load through an
//! untracked `!lit.ref` ([`untracked_reference_ty`]), a destroy then
//! calling its destructor ([`destroy_lowering`]), or, where only an
//! instance names one, `Deinitable.__deinit__`'s witness
//! ([`destroy_witness`]). MIR's `lower_pointer_consumes` and the
//! dialects' `lower-lit` both lower by these rules.

use crate::value::MirWitness;
use mojito_checked::declaration::TraitDeclaration;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};

/// What MIR's `lower_pointer_consumes` judges a destroy's element and
/// destructor by.
pub struct ConsumeJudge<'p> {
    /// Whether a value of the type is passed in registers.
    pub register_passable: &'p dyn Fn(&Ty) -> bool,
    /// Whether destroying a value of the type runs no code.
    pub runs_no_code: &'p dyn Fn(&Ty) -> bool,
    /// Whether the body is an instance, whose destroy naming no destructor
    /// destroys a concrete element by its type rather than waiting to be
    /// named.
    pub instance: bool,
    /// Whether the body is lowered MIR, an instance of a lowered body,
    /// whose read through the reference is the `pop.load` `lower-memory`
    /// makes of a `ref.read`.
    pub lowered: bool,
}

/// What a destroy of an element naming a destructor, or none, lowers to
/// under a [`ConsumeJudge`] ([`destroy_lowering`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestroyLowering {
    /// The destructor's call on the element read through the reference: a
    /// register-passable element is passed as the owned value.
    CallReading,
    /// The destructor's call on the reference, which consumes a
    /// memory-only element in place.
    CallThroughReference,
    /// `none`: destroying the element runs no code.
    Nothing,
    /// An instance's register-passable element read and dropped by its
    /// type, then `none`.
    ReadAndDrop,
    /// An instance's element naming no destructor whose destroy runs code,
    /// left in place for the elaborator to destroy by its parts
    /// (MIR's `destroy_storage_by_parts`).
    Stays,
    /// The call of `Deinitable.__deinit__`'s witness, outside an instance
    /// (MIR's `destroy_witness_call`).
    WitnessCall,
}

/// What a destroy of `element` naming `destructor`, or none, lowers to
/// under `judge`, as MIR's `lower_pointer_consumes` lowers it.
pub fn destroy_lowering(
    judge: &ConsumeJudge<'_>,
    element: &Ty,
    destructor: Option<&str>,
) -> DestroyLowering {
    let register_passable = (judge.register_passable)(element);
    match destructor {
        Some(_) if register_passable => DestroyLowering::CallReading,
        Some(_) => DestroyLowering::CallThroughReference,
        None if (judge.runs_no_code)(element) => DestroyLowering::Nothing,
        None if judge.instance && register_passable => DestroyLowering::ReadAndDrop,
        None if judge.instance => DestroyLowering::Stays,
        None => DestroyLowering::WitnessCall,
    }
}

/// `Deinitable.__deinit__`'s witness at `element`, the one a destroy
/// calls (MIR's `destroy_witness_call`).
pub fn destroy_witness(element: Ty) -> MirWitness {
    MirWitness {
        ty: element,
        trait_name: DEINITABLE.to_string(),
        requirement: SymbolRef::new(TraitDeclaration::deinitializer().dispatch.as_str()),
    }
}

/// The untracked mutable `!lit.ref` to the `element` an address of type
/// `pointer` addresses, which a consuming load reads through; `None`
/// when `pointer` is no address.
pub fn untracked_reference_ty(pointer: &Ty, element: &Ty) -> Option<Ty> {
    let (_, address_space) = pointer.kind().address_parts()?;
    Some(
        TyKind::Ref(RefTy {
            referent: element.clone(),
            origin: Origin::Untracked { mutable: true },
            mutability: Mutability::Mutable,
            address_space,
        })
        .into(),
    )
}

/// Whether `witness` names `Deinitable.__deinit__`, the destroy
/// MIR's `destroy_witness_call` writes.
pub fn is_destroy_witness(witness: &MirWitness) -> bool {
    is_destroy_requirement(witness.requirement.as_str())
}

/// Whether a witness's `requirement` is `Deinitable.__deinit__`'s, the one
/// a destroy calls (MIR's `destroy_witness_call`).
pub fn is_destroy_requirement(requirement: &str) -> bool {
    requirement == TraitDeclaration::deinitializer().dispatch
}

/// The trait whose requirement a destroy witness names.
const DEINITABLE: &str = "Deinitable";
