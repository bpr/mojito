//! Execute a program's serialized artifact.
//!
//! This module composes the artifact reader
//! ([`crate::dialect::artifact::read_artifact`]: the dialects' module,
//! parsed and verified, or MIR text, parsed and verified as MIR) with the
//! elaborator, which clones the generators of the module that was read, and
//! the backend's execution entry. It
//! deliberately bypasses [`crate::compiler::Compiler`]: artifacts carry no
//! Mojo source, imports, or checked AST — the serialized, drop-elaborated
//! program is the complete program, and it is elaborated after it is read.

use crate::backend::BackendKind;
use crate::compiler::{Execution, finish_elaborated};
use crate::dialect::artifact::{ArtifactError, ModuleArtifact, ReadArtifact, read_artifact};
use crate::dialect::lowering_detail::PlacementFor;
use crate::dialect::pliron::context::Context;
use crate::dialect::pliron::printable::Printable;
use crate::dialect::transforms::finish::ConcretePipeline;
use crate::dialect::transforms::pre_elaboration::{lower_artifact_module, lower_lit_artifact};
use crate::mir::text::ArtifactReport;
use crate::mir::{MirFunction, entry_roots};
use crate::native::elaborate::{
    Elaborated, ElaboratorOptions, Placing, elaborate, elaborate_module,
};
use crate::native::mono::{MonoError, MonoErrorKind};
use crate::runtime::RuntimeError;
use std::fmt;

/// Read and execute one artifact, capturing its output and final
/// top-level bindings.
///
/// The reader's verifiers are the artifact's semantic gate: the program
/// read is not drop-elaborated or ownership-analyzed again, and only a
/// body not yet lowered runs the dialects' `lower-lit`
/// ([`crate::dialect::transforms::pre_elaboration::lower_artifact_module`]).
/// A module's generators are elaborated where they were read; a MIR text
/// artifact is imported as one first.
/// Its generators are elaborated from its entry roots as the elaborator's
/// `kgen.func` ops, the rest of the optimizing pipeline runs over them,
/// and the VM runs the module, as for a compiled source program.
pub fn run_artifact(
    input: &[u8],
    source_name: impl Into<String>,
    backend: BackendKind,
) -> Result<Execution, ArtifactRunError> {
    let read = read_artifact(input, source_name).map_err(|error| match error {
        ArtifactError::Load(report) => ArtifactRunError::Load(report),
        ArtifactError::Refused(message) => ArtifactRunError::Read(message),
    })?;
    let unplaced = |_: &crate::token::SourceSpan| None;
    let target = crate::native::target::NativeTarget::host();
    let mut backend = backend
        .instantiate(target.clone())
        .map_err(ArtifactRunError::Backend)?;
    let place: Option<(&Placing<'_>, _)> = Some((&unplaced, PlacementFor::Interpreter));
    let options = ElaboratorOptions {
        target: target.as_ref(),
        optimize_interpreter: false,
    };
    let (mut ctx, elaborated) = match read {
        ReadArtifact::Module(artifact) => {
            let ModuleArtifact {
                mut ctx,
                module,
                program,
            } = *artifact;
            let lowered = |(_, function): &(_, MirFunction)| function.is_lowered();
            if !program.functions.iter().all(lowered) {
                lower_artifact_module(&mut ctx, module, &program.declarations)
                    .map_err(ArtifactRunError::LowerLit)?;
            }
            let entries = entry_roots(&program);
            let generators = (module, &program.declarations);
            let elaborated =
                elaborate_module(&mut ctx, &unplaced, place, generators, &entries, options);
            (ctx, elaborated)
        }
        ReadArtifact::MirText(parsed) => {
            let mut program = parsed.program;
            lower_lit_artifact(&mut program, &unplaced).map_err(ArtifactRunError::LowerLit)?;
            let mut ctx = Context::new();
            crate::dialect::register(&mut ctx).map_err(|error| {
                ArtifactRunError::Elaborate(MonoError {
                    kind: MonoErrorKind::Unsupported,
                    function: None,
                    construct: error.disp(&ctx).to_string(),
                })
            })?;
            let entries = entry_roots(&program);
            let elaborated = elaborate(
                &mut ctx, &unplaced, place, &program, None, &entries, options,
            );
            (ctx, elaborated)
        }
    };
    let elaborated = elaborated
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

/// Why an artifact failed to read or execute.
#[derive(Debug)]
pub enum ArtifactRunError {
    /// A MIR text artifact's syntax, structure, or canonical-verifier
    /// findings, located at artifact source spans. The caller holds the input bytes, so rich span
    /// rendering is its job; `Display` shows the report summary.
    Load(ArtifactReport),
    /// A module artifact did not parse, carries no version this reader
    /// reads, or a verifier or its export refused it.
    Read(String),
    /// `lower-lit` refused a body the artifact holds unlowered, or the
    /// verifier found it ill-formed after.
    LowerLit(String),
    /// The selected backend refused construction (only the VM executes
    /// artifacts today).
    Backend(String),
    /// The elaborator refused to instantiate a body the artifact's entry
    /// roots reach.
    Elaborate(MonoError),
    /// The artifact was read but execution failed.
    Runtime(RuntimeError),
}

impl fmt::Display for ArtifactRunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(report) => write!(formatter, "{report}"),
            Self::Read(message) | Self::LowerLit(message) | Self::Backend(message) => {
                write!(formatter, "{message}")
            }
            Self::Elaborate(error) => write!(formatter, "Elaboration error: {error}"),
            Self::Runtime(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for ArtifactRunError {}
