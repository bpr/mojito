//! The rules of a consuming load's lowering: what a `mojito.pointer_destroy`
//! of an element calls, and the reference a consuming load reads through.
//!
//! `mojito.pointer_take` and `mojito.pointer_destroy` are upstream's
//! `lit.load.consume` of `__get_address_as_owned_value(k)`, the second
//! discarding what it loads. `LowerLIT` makes the consuming load a plain load
//! through an untracked `!lit.ref` ([`untracked_reference_ty`]), a destroy
//! then calling its destructor ([`destroy_lowering`]), or, where only an
//! instance names one, `Deinitable.__deinit__`'s witness
//! ([`destroy_witness`]). `lower-lit`, `inline-parametric`, and the elaborator
//! lower by these rules.

use pliron::context::Context;
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::declaration::TraitDeclaration;
use crate::kgen::param::type_attrs::GetWitnessAttr;
use crate::kgen::param::type_value::type_expr;

use crate::kgen::module::KgenModule;
use crate::lit::types::{OriginMutSlot, RefType};
use crate::pop::memory::address_space;

/// What a destroy's element and destructor are judged by.
pub struct ConsumeJudge<'p> {
    /// Whether a value of the type is passed in registers.
    pub register_passable: &'p dyn Fn(TypeHandle) -> Result<bool>,
    /// Whether destroying a value of the type runs no code.
    pub runs_no_code: &'p dyn Fn(TypeHandle) -> Result<bool>,
    /// Whether the body is an instance, whose destroy naming no destructor
    /// destroys a concrete element by its type rather than waiting to be
    /// named.
    pub instance: bool,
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
    /// ([`crate::storage_parts::destruction`]).
    Stays,
    /// The call of `Deinitable.__deinit__`'s witness, outside an instance
    /// ([`destroy_witness`]).
    WitnessCall,
}

/// What a destroy of `element` naming `destructor`, or none, lowers to
/// under `judge`.
///
/// # Errors
///
/// As `judge`'s answers.
pub fn destroy_lowering(
    judge: &ConsumeJudge<'_>,
    element: TypeHandle,
    destructor: Option<&str>,
) -> Result<DestroyLowering> {
    let register_passable = (judge.register_passable)(element)?;
    Ok(match destructor {
        Some(_) if register_passable => DestroyLowering::CallReading,
        Some(_) => DestroyLowering::CallThroughReference,
        None if (judge.runs_no_code)(element)? => DestroyLowering::Nothing,
        None if judge.instance && register_passable => DestroyLowering::ReadAndDrop,
        None if judge.instance => DestroyLowering::Stays,
        None => DestroyLowering::WitnessCall,
    })
}

/// `Deinitable.__deinit__`'s witness at `element`, the one a destroy
/// calls, whose signature the trait `module` names declares.
///
/// # Errors
///
/// As [`KgenModule::witness_signature`], or a `Deinitable` declaring no such
/// requirement.
pub fn destroy_witness(
    ctx: &Context,
    module: &KgenModule,
    element: TypeHandle,
) -> Result<GetWitnessAttr> {
    let requirement = &TraitDeclaration::deinitializer().dispatch;
    let Some(ty) = module.witness_signature(ctx, DEINITABLE, requirement)? else {
        return input_err_noloc!(
            "a destroy calls `{requirement}` through `{DEINITABLE}`, which declares no such \
             requirement"
        );
    };
    Ok(GetWitnessAttr {
        type_value: type_expr(ctx, element),
        trait_symbol: DEINITABLE.to_string(),
        witness_name: requirement.clone(),
        ty,
    })
}

/// The untracked mutable `!lit.ref` to the `element` an address of type
/// `pointer` addresses, which a consuming load reads through; `None`
/// when `pointer` is no address.
pub fn untracked_reference_ty(
    ctx: &Context,
    pointer: TypeHandle,
    element: TypeHandle,
) -> Option<TypeHandle> {
    let space = address_space(ctx, pointer)?;
    let mutable = OriginMutSlot::Known(true);
    Some(RefType::untracked_in(ctx, element, mutable, space))
}

/// Whether a witness's `requirement` is `Deinitable.__deinit__`'s, the one a
/// destroy calls.
pub fn is_destroy_requirement(requirement: &str) -> bool {
    requirement == TraitDeclaration::deinitializer().dispatch
}

/// The trait whose requirement a destroy witness names.
const DEINITABLE: &str = "Deinitable";
