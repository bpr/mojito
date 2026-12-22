//! The passes `mojito opt` runs over an artifact's program (`crate::artifact`).
//!
//! They run before the registered passes over the dialects, after MLIR's
//! `mlir-opt`: drop elaboration (`elaborate-drops`, the half of
//! `CheckLifetimes` after its check) and `lower-lit`, upstream's
//! `buildLowerLITPipeline` taken one pass at a time.
//!
//! The artifact's bodies are imported keeping their slots
//! ([`import::import_parametric_program`]), each pass rewrites the module,
//! which is verified after it, and the module is exported, each body
//! counting the registers it names, and verified as MIR, as lowered MIR
//! once every body is lowered.

use std::fmt;

use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::verify_operation;
use pliron::printable::Printable;

use mojito_mir::mir::text::{ArtifactReport, load_artifact};
use mojito_mir::mir::{MirProgram, trim_registers};

use crate::export::export_program;
use crate::import;
use crate::kgen::call::verify_symbol_uses;
use crate::transforms::check_lifetimes::elaborate_drops;
use crate::transforms::lower_lit::lower_lit;
use crate::types::ExportContext;

/// A pass over a MIR artifact's bodies, by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactPass {
    /// Drop elaboration ([`elaborate_drops`]), over bodies the MIR lowering
    /// left.
    ElaborateDrops,
    /// `lower-lit` ([`lower_lit`]), over bodies whose drops are elaborated.
    LowerLit,
}

impl ArtifactPass {
    /// The name the pass runs under.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ElaborateDrops => "elaborate-drops",
            Self::LowerLit => "lower-lit",
        }
    }
}

/// The pass registered under `name`.
pub fn artifact_pass_named(name: &str) -> Option<ArtifactPass> {
    ARTIFACT_PASSES
        .iter()
        .copied()
        .find(|pass| pass.name() == name)
}

/// Every registered pass's name.
pub fn artifact_pass_names() -> impl Iterator<Item = &'static str> {
    ARTIFACT_PASSES.iter().map(|pass| pass.name())
}

/// Why [`opt`] produced no program.
#[derive(Debug)]
pub enum OptError {
    /// The input did not parse or verify.
    Load(ArtifactReport),
    /// The import, the pass `pass`, or the export refused the program.
    Refused { pass: &'static str, message: String },
    /// The program did not verify after the pass `pass`.
    Verify {
        pass: &'static str,
        findings: Vec<String>,
    },
}

impl fmt::Display for OptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(report) => {
                write!(formatter, "{report}")?;
                report
                    .diagnostics
                    .iter()
                    .try_for_each(|diagnostic| write!(formatter, "\n  {}", diagnostic.message))
            }
            Self::Refused { pass, message } => {
                write!(formatter, "pass `{pass}` refused: {message}")
            }
            Self::Verify { pass, findings } => write!(
                formatter,
                "MIR does not verify after pass `{pass}`: {}",
                findings.join("; ")
            ),
        }
    }
}

impl std::error::Error for OptError {}

/// Load the artifact `input` and run `passes` over it in order
/// ([`run_artifact_passes`]).
///
/// # Errors
///
/// The input does not load, or the passes refuse it or leave it
/// unverified.
pub fn opt(
    input: &[u8],
    source_name: &str,
    passes: &[ArtifactPass],
) -> Result<MirProgram, OptError> {
    let program = load_artifact(input, source_name)
        .map_err(OptError::Load)?
        .program;
    run_artifact_passes(program, passes)
}

/// Run `passes` over `program` in order on the dialects, and export it.
///
/// The import is followed by `lower-semantic-cf`
/// ([`crate::transforms::lower_semantic_cf`]), which heads upstream's
/// `buildLowerLITPipeline`, so no pass reads a `try`'s `finally`.
/// The module is verified after each pass, and the export as MIR. Each body
/// counts the registers it names, before the import and after the export.
/// With no pass, `program` is returned as it came.
///
/// # Errors
///
/// A refusal of the import, a pass, or the export, or a verifier finding
/// after a pass, naming it.
pub fn run_artifact_passes(
    mut program: MirProgram,
    passes: &[ArtifactPass],
) -> Result<MirProgram, OptError> {
    let (Some(first), Some(last)) = (passes.first(), passes.last()) else {
        return Ok(program);
    };
    let refused =
        |pass: ArtifactPass, ctx: &Context, error: pliron::result::Error| OptError::Refused {
            pass: pass.name(),
            message: error.disp(ctx).to_string(),
        };
    for (_, function) in &mut program.functions {
        trim_registers(function);
    }
    let ctx = &mut Context::new();
    crate::register(ctx).map_err(|error| refused(*first, ctx, error))?;
    let module = import::import_parametric_program(ctx, &program, &|_| None)
        .map_err(|error| refused(*first, ctx, error))?;
    crate::transforms::lower_semantic_cf::lower_semantic_cf(ctx, module);
    let declarations = &program.declarations;
    for &pass in passes {
        match pass {
            ArtifactPass::ElaborateDrops => elaborate_drops(ctx, module, declarations),
            ArtifactPass::LowerLit => lower_lit(ctx, module, declarations).map(|_| ()),
        }
        .map_err(|error| refused(pass, ctx, error))?;
        verify_operation(module.get_operation(), ctx)
            .and_then(|()| verify_symbol_uses(ctx, module, &|_| None))
            .map_err(|error| OptError::Verify {
                pass: pass.name(),
                findings: vec![pass_finding(pass.name(), &error.disp(ctx).to_string())],
            })?;
    }
    let imported = declarations.imported.clone();
    let mut exported = export_program(ctx, &ExportContext::default(), module, &|_| {
        imported.clone()
    })
    .map_err(|error| refused(*last, ctx, error))?;
    for (_, function) in &mut exported.functions {
        trim_registers(function);
    }
    let mut findings = std::mem::take(&mut program.invariant_errors);
    findings.extend(verify_form(&exported));
    if findings.is_empty() {
        Ok(exported)
    } else {
        Err(OptError::Verify {
            pass: last.name(),
            findings: findings
                .iter()
                .map(|finding| pass_finding(last.name(), finding))
                .collect(),
        })
    }
}

/// Every registered pass, in the order upstream's `buildLowerLITPipeline`
/// runs them.
const ARTIFACT_PASSES: &[ArtifactPass] = &[ArtifactPass::ElaborateDrops, ArtifactPass::LowerLit];

/// A verifier finding after the pass `pass` ran, naming the pass.
fn pass_finding(pass: &str, finding: &str) -> String {
    format!("after pass `{pass}`: {finding}")
}

/// The findings of `program`: the lowered verifier's too when every body
/// is lowered.
fn verify_form(program: &MirProgram) -> Vec<String> {
    let mut findings = mojito_mir::mir::verify::verify(program);
    if program
        .functions
        .iter()
        .all(|(_, function)| function.is_lowered())
    {
        findings.extend(mojito_mir::mir::verify::verify_lowered(program));
    }
    findings
}
