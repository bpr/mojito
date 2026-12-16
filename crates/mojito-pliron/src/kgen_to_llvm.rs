//! The lowering through the dialects, upstream's `LowerToLLVMPipeline`.
//!
//! `Mojo/lib/Compiler/ObjectCompiler/KGENToLLVMPipeline.cpp` runs as Pliron
//! passes from the concrete program's `kgen.func` ops to Pliron's `llvm`
//! dialect, a second lowering below the MIR waist beside [`crate::lower`]
//! (`docs/notes/dialect-lowering.md`).
//!
//! Upstream runs six passes, in order; the pipeline runs those that have
//! content, and leaves each other out until the entry that gives it some:
//!
//! 1. `lower-kgen-to-llvm` ([`lower_kgen_to_llvm`]): functions, their
//!    signatures, and their returns; calls are R3188's.
//! 2. `legalize-pop-operations`: left out (R3191, R3194).
//! 3. `lower-global-pop-to-llvm`: left out (R3192).
//! 4. `lower-pop-to-llvm`: left out (R3191).
//! 5. `lower-control-flow`: left out (R3190).
//! 6. `reconcile-unrealized-casts`
//!    ([`mojito_dialect::reconcile_unrealized_casts`]).
//!
//! The legality check ([`legality`]) allows only `llvm` and `builtin` ops,
//! types, and attributes: the first other op is refused by name, as an op
//! no pass converted. Its ops are checked where the passes left out would
//! run, before `reconcile-unrealized-casts`, and the whole module after it.
//! The module verifies once, after the check, as [`crate::compile`]
//! verifies its module: the IR between the passes is mixed.

pub mod legality;
pub mod lower_kgen_to_llvm;
pub mod type_converter;

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::location::Location;
use pliron::op::Op;
use pliron::pass::{AnalysisManager, Pass, Passes};

use mojito_dialect::dialect_legality::{DialectLegalityErr, LegalityCheckPass};
use mojito_dialect::import::import_concrete_program;
use mojito_dialect::location::{Locate, location_span};
use mojito_dialect::reconcile_unrealized_casts::ReconcileUnrealizedCastsPass;
use mojito_mir::mir::LoweredMir;
use mojito_native::native::target::NativeTarget;

use crate::{PlironError, PlironErrorKind, verify_module};
use legality::{LlvmLegality, LlvmOps};
use lower_kgen_to_llvm::LowerKgenToLlvmPass;

/// Lower `module`, a concrete program's `builtin.module` of `kgen.func`
/// ops, to the `llvm` dialect for `target`.
///
/// The lowering then checks that nothing else remains and verifies the
/// module. `exported` names the MIR symbols the compile exports, which keep
/// external linkage.
///
/// # Errors
///
/// An op no pass converts, and a form a pass refuses, is
/// [`PlironErrorKind::Unsupported`], naming it; a module the verifier
/// refuses is [`PlironErrorKind::Verify`].
pub fn lower_to_llvm(
    ctx: &mut Context,
    module: ModuleOp,
    target: &NativeTarget,
    exported: &[&str],
) -> Result<(), PlironError> {
    let mut passes = Passes::default();
    passes.add_pass(LowerKgenToLlvmPass::new(
        target.clone(),
        exported.iter().map(ToString::to_string).collect(),
    ));
    passes.add_pass(LegalityCheckPass::new(legality::OPS_PASS_NAME, LlvmOps));
    passes.add_pass(ReconcileUnrealizedCastsPass);
    passes.add_pass(LegalityCheckPass::new(legality::PASS_NAME, LlvmLegality));
    passes
        .run(module.get_operation(), ctx, &mut AnalysisManager::default())
        .map_err(|error| refusal(ctx, error))?;
    verify_module(ctx, module)
}

/// Import the lowered concrete `program`, its locations placed by
/// `locate`, into a fresh context, and lower it ([`lower_to_llvm`]).
///
/// # Errors
///
/// A form the import refuses is [`PlironErrorKind::Unsupported`], as is
/// every refusal of [`lower_to_llvm`].
pub fn lower_program_to_llvm(
    program: &LoweredMir,
    locate: Locate<'_>,
    target: &NativeTarget,
    exported: &[&str],
) -> Result<(Context, ModuleOp), PlironError> {
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).map_err(|error| refusal(&ctx, error))?;
    let module =
        import_concrete_program(&mut ctx, program, locate).map_err(|error| refusal(&ctx, error))?;
    lower_to_llvm(&mut ctx, module, target, exported)?;
    Ok((ctx, module))
}

/// A [`PlironError`] carried through a Pliron pass at `loc`, which
/// [`refusal`] takes back out.
fn carried(loc: Location, error: PlironError) -> pliron::result::Error {
    pliron::input_error!(loc, error)
}

/// The [`PlironError`] a Pliron error stands for: the one a pass carried
/// ([`carried`]), the legality check's refusal of an op, a type, or an
/// attribute no pass converted, or any other refusal, each placed at the
/// error's location.
fn refusal(ctx: &Context, error: pliron::result::Error) -> PlironError {
    let location = location_span(ctx, &error.loc)
        .ok()
        .flatten()
        .map(|(span, _)| span);
    let construct = match error.err.downcast::<PlironError>() {
        Ok(carried) => {
            return PlironError {
                location: carried.location.or(location),
                ..*carried
            };
        }
        Err(other) => match other.downcast_ref::<DialectLegalityErr>() {
            Some(DialectLegalityErr::IllegalOp(op)) => {
                format!("`{op}`, which no pass of the lowering to LLVM converts")
            }
            Some(DialectLegalityErr::IllegalType { ty, .. }) => {
                format!("a value of type `{ty}`, which no pass of the lowering to LLVM converts")
            }
            Some(DialectLegalityErr::IllegalAttr { name, attr }) => format!(
                "attribute `{name}` = `{attr}`, which no pass of the lowering to LLVM converts"
            ),
            None => other.to_string(),
        },
    };
    PlironError {
        function: None,
        kind: PlironErrorKind::Unsupported { construct },
        location,
    }
}

#[cfg(test)]
mod tests;
