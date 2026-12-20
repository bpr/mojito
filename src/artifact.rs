//! Execute verified textual MIR artifacts.
//!
//! This module composes the artifact loading gate (`mir::text::load_artifact`,
//! which parses and runs the canonical MIR semantic verifier) with the
//! elaborator and the backend's execution entry. It deliberately bypasses
//! [`crate::compiler::Compiler`]: artifacts carry no Mojo source, imports,
//! or checked AST — the serialized, drop-elaborated MIR is the complete
//! program, and it is elaborated after it is loaded.

use crate::backend::BackendKind;
use crate::compiler::{Execution, finish_elaborated};
use crate::dialect::lowering_detail::PlacementFor;
use crate::dialect::pliron::printable::Printable;
use crate::dialect::transforms::finish::ConcretePipeline;
use crate::mir::entry_roots;
use crate::mir::text::{ArtifactReport, load_artifact};
use crate::native::elaborate::{Elaborated, ElaboratorOptions, elaborate};
use crate::native::mono::{MonoError, MonoErrorKind};
use crate::runtime::RuntimeError;
use std::fmt;

/// Load and execute one textual MIR artifact, capturing its output and final
/// top-level bindings.
///
/// The loading gate (parse + canonical verify) is the artifact's semantic
/// gate: the loaded program is not drop-elaborated or ownership-analyzed
/// again, and only a body not yet lowered runs the dialects' `lower-lit`
/// ([`crate::dialect::transforms::pre_elaboration::lower_lit_artifact`]).
/// Its generators are elaborated from its entry roots as the elaborator's
/// `kgen.func` ops, the rest of the optimizing pipeline runs over them,
/// and the VM runs the module, as for a compiled source program.
pub fn run_artifact(
    input: &[u8],
    source_name: impl Into<String>,
    backend: BackendKind,
) -> Result<Execution, ArtifactRunError> {
    let mut program = load_artifact(input, source_name)
        .map_err(ArtifactRunError::Load)?
        .program;
    let unplaced = |_: &crate::token::SourceSpan| None;
    crate::dialect::transforms::pre_elaboration::lower_lit_artifact(&mut program, &unplaced)
        .map_err(ArtifactRunError::LowerLit)?;
    let target = crate::native::target::NativeTarget::host();
    let mut backend = backend
        .instantiate(target.clone())
        .map_err(ArtifactRunError::Backend)?;
    let mut ctx = crate::dialect::pliron::context::Context::new();
    crate::dialect::register(&mut ctx).map_err(|error| {
        ArtifactRunError::Elaborate(MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: error.disp(&ctx).to_string(),
        })
    })?;
    let elaborated = elaborate(
        &mut ctx,
        &unplaced,
        Some((&unplaced, PlacementFor::Interpreter)),
        &program,
        None,
        &entry_roots(&program),
        ElaboratorOptions {
            target: target.as_ref(),
            optimize_interpreter: false,
        },
    )
    .and_then(Elaborated::whole)
    .map_err(ArtifactRunError::Elaborate)?;
    let roots: Vec<String> = elaborated.entries.values().cloned().collect();
    finish_elaborated(
        &mut ctx,
        elaborated.module,
        &roots,
        ConcretePipeline::Optimizing,
        &unplaced,
    )
    .map_err(ArtifactRunError::Elaborate)?;
    backend
        .run_module(&ctx, elaborated.module, &elaborated.entries)
        .map_err(ArtifactRunError::Runtime)?;
    Ok(Execution {
        output: backend.output(),
        stderr: backend.stderr(),
        bindings: backend.bindings(),
        compile_time_output: elaborated.compile_time_output,
        compile_time_stderr: elaborated.compile_time_stderr,
    })
}

/// Why an artifact failed to load or execute.
#[derive(Debug)]
pub enum ArtifactRunError {
    /// Artifact syntax, structure, or canonical-verifier findings, located at
    /// artifact source spans. The caller holds the input bytes, so rich span
    /// rendering is its job; `Display` shows the report summary.
    Load(ArtifactReport),
    /// `lower-lit` refused a body the artifact holds unlowered, or the
    /// verifier found it ill-formed after.
    LowerLit(String),
    /// The selected backend refused construction (only the VM executes
    /// artifacts today).
    Backend(String),
    /// The elaborator refused to instantiate a body the artifact's entry
    /// roots reach.
    Elaborate(MonoError),
    /// The artifact loaded but execution failed.
    Runtime(RuntimeError),
}

impl fmt::Display for ArtifactRunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(report) => write!(formatter, "{report}"),
            Self::LowerLit(message) | Self::Backend(message) => write!(formatter, "{message}"),
            Self::Elaborate(error) => write!(formatter, "Elaboration error: {error}"),
            Self::Runtime(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for ArtifactRunError {}
