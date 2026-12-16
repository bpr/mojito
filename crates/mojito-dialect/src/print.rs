//! A program's module as text, for `mojito emit-dialect`.
//!
//! The module is imported into a fresh context and verified as the round
//! trip verifies it, its given names are erased, and it is cloned into a
//! second fresh context and printed there, so the text depends only on the
//! IR, as `NativeModule::plir_text` prints the native module.

use pliron::builtin::given_names::erase_given_names;
use pliron::irbuild::cloning::{IrMapping, clone_operation_into_context};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::op::Op;
use pliron::printable::Printable;

use mojito_mir::mir::MirProgram;

use crate::location::Locate;
use crate::round_trip::{RoundTripError, context, import, own_package, verify};

/// The canonical text of `program`'s verified module, its locations placed
/// by `locate`. A form no op holds yet refuses; a module a verifier rejects
/// is invalid.
pub fn module_text(program: &MirProgram, locate: Locate<'_>) -> Result<String, RoundTripError> {
    let mut ctx = context()?;
    let module = import(&mut ctx, program, locate)?;
    verify(&ctx, module, &own_package(program))?;
    erase_given_names(&ctx, module.get_operation());
    let mut fresh = context()?;
    let copy = clone_operation_into_context(
        module.get_operation(),
        &ctx,
        &mut fresh,
        &mut IRRewriter::<DummyListener>::default(),
        &mut IrMapping::new(),
    )
    .map_err(|error| RoundTripError::Invalid(error.disp(&ctx).to_string()))?;
    Ok(copy.disp(&fresh).to_string())
}
