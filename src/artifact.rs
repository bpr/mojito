//! Execute verified textual MIR artifacts.
//!
//! This module composes the artifact loading gate (`mir::text::load_artifact`,
//! which parses and runs the canonical MIR semantic verifier) with the
//! elaborator and the backend's concrete-MIR execution entry. It deliberately
//! bypasses [`crate::compiler::Compiler`]: artifacts carry no Mojo source,
//! imports, or checked AST — the serialized, drop-elaborated MIR is the
//! complete program, and it is elaborated after it is loaded.

use crate::analysis::ConcretePipeline;
use crate::backend::BackendKind;
use crate::compiler::Execution;
use crate::mir::entry_roots;
use crate::mir::text::{ArtifactReport, load_artifact};
use crate::native::mono::{MonoError, specialize};
use crate::runtime::RuntimeError;
use std::fmt;

/// Load and execute one textual MIR artifact, capturing its output and final
/// top-level bindings.
///
/// The loading gate (parse + canonical verify) is the artifact's semantic
/// gate: the loaded program is not drop-elaborated or ownership-analyzed
/// again. It is elaborated to concrete MIR from its entry roots, and the
/// post-elaboration pipeline runs over that, as for a compiled source
/// program.
pub fn run_artifact(
    input: &[u8],
    source_name: impl Into<String>,
    backend: BackendKind,
) -> Result<Execution, ArtifactRunError> {
    let parsed = load_artifact(input, source_name).map_err(ArtifactRunError::Load)?;
    let target = crate::native::target::NativeTarget::host();
    let mut backend = backend
        .instantiate(target.clone())
        .map_err(ArtifactRunError::Backend)?;
    let concrete = specialize(
        &parsed.program,
        &entry_roots(&parsed.program),
        target.as_ref(),
    )
    .and_then(|concrete| {
        concrete.rewritten(&[], |program, roots| {
            ConcretePipeline::Optimizing.run_before_final(program, roots)
        })
    })
    .and_then(|concrete| concrete.pruned(&[], crate::analysis::eliminate_elaborated_symbols))
    .and_then(|concrete| {
        let sources = crate::locations::SourceTexts::default();
        concrete.rewritten(&[], |program, roots| {
            let mut changed = ConcretePipeline::Optimizing.run_final(program, roots);
            changed.extend(sources.resolve(&mut program.functions));
            changed
        })
    })
    .and_then(|concrete| {
        concrete.pruned(&[], |program, roots| {
            ConcretePipeline::Optimizing.eliminate_symbols(program, roots);
        })
    })
    .map_err(ArtifactRunError::Elaborate)?;
    let lowered = crate::mir::lower_memory(concrete.program).map_err(ArtifactRunError::Lower)?;
    backend
        .run_lowered(lowered)
        .map_err(ArtifactRunError::Runtime)?;
    Ok(Execution {
        output: backend.output(),
        stderr: backend.stderr(),
        bindings: backend.bindings(),
        compile_time_output: concrete.compile_time_output,
        compile_time_stderr: concrete.compile_time_stderr,
    })
}

/// Why an artifact failed to load or execute.
#[derive(Debug)]
pub enum ArtifactRunError {
    /// Artifact syntax, structure, or canonical-verifier findings, located at
    /// artifact source spans. The caller holds the input bytes, so rich span
    /// rendering is its job; `Display` shows the report summary.
    Load(ArtifactReport),
    /// The selected backend refused construction (only the VM executes
    /// artifacts today).
    Backend(String),
    /// The elaborator refused to instantiate a body the artifact's entry
    /// roots reach.
    Elaborate(MonoError),
    /// `lower-memory`'s output failed the lowered-MIR verifier.
    Lower(Vec<String>),
    /// The artifact loaded but execution failed.
    Runtime(RuntimeError),
}

impl fmt::Display for ArtifactRunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(report) => write!(formatter, "{report}"),
            Self::Backend(message) => write!(formatter, "{message}"),
            Self::Elaborate(error) => write!(formatter, "Elaboration error: {error}"),
            Self::Lower(findings) => write!(formatter, "MIR error: {}", findings.join("; ")),
            Self::Runtime(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for ArtifactRunError {}
