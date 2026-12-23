//! A program's serialized artifact: what `mojito emit-mir` writes and
//! `mojito exec` and `mojito opt` read (`docs/artifact-format.md`).
//!
//! An artifact is the dialects' module of the program's `kgen.generator`s
//! and declarations, as text: the program linking no package, each body a
//! generator, each bodiless declaration a `kgen.extern_generator`, and the
//! module's [`ArtifactVersionAttr`] naming the format. It is printed once,
//! cloned into a fresh context ([`named_text`]), so the text depends only
//! on the module. A value keeps its given name `r<N>`, which names its
//! register; a text with given names erased does not read back.
//!
//! The format's major version continues MIR text's (`mojito-mir 1.<minor>`),
//! which [`read_artifact`] still reads.

use std::fmt;

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::op::Op;
use pliron::operation::verify_operation;
use pliron::printable::Printable;

use mojito_mir::mir::text::{ArtifactReport, MAGIC, ParsedArtifact, load_artifact};
use mojito_mir::mir::{MirProgram, trim_registers};

use crate::export::export_program;
use crate::import::import_parametric_program;
use crate::kgen::call::verify_symbol_uses;
use crate::location::Locate;
use crate::print::{named_text, parse_module};
use crate::types::ExportContext;

pliron::dict_key!(
    /// The key of an artifact module's [`ArtifactVersionAttr`].
    ATTR_KEY_MOJITO_ARTIFACT_VERSION,
    "mojito_artifact_version"
);

/// The artifact format's version, `(major, minor)`. Major 1 is MIR text.
pub const ARTIFACT_VERSION: (u64, u64) = (2, 0);

/// `mojito.artifact_version<major, minor>`: the format an artifact module
/// is written in. A reader refuses another major or a newer minor.
#[pliron_attr(
    name = "mojito.artifact_version",
    format = "`<` $major `, ` $minor `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ArtifactVersionAttr {
    pub major: u64,
    pub minor: u64,
}

/// Why an artifact was not written or read.
#[derive(Debug)]
pub enum ArtifactError {
    /// A MIR text artifact's syntax, structure, or verifier findings, at
    /// spans of its text.
    Load(ArtifactReport),
    /// The module did not parse, carries no version or one this reader
    /// does not read, or the import, a verifier, or the export refused it.
    Refused(String),
}

impl fmt::Display for ArtifactError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(report) => write!(formatter, "{report}"),
            Self::Refused(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for ArtifactError {}

/// An artifact read: MIR text, or the dialects' module.
#[derive(Debug)]
pub enum ReadArtifact {
    /// A MIR text artifact (major 1), with its source map.
    MirText(Box<ParsedArtifact>),
    /// A module artifact.
    Module(Box<ModuleArtifact>),
}

impl ReadArtifact {
    /// The program the artifact holds.
    #[must_use]
    pub fn program(self) -> MirProgram {
        match self {
            Self::MirText(parsed) => parsed.program,
            Self::Module(artifact) => artifact.program,
        }
    }
}

/// A module artifact as it was read: the module an elaboration clones its
/// generators from, and the program it stands for.
pub struct ModuleArtifact {
    /// What holds the module.
    pub ctx: Context,
    pub module: ModuleOp,
    /// The module exported, which the MIR verifier accepts
    /// ([`read_module`]): its declarations and its functions' names are the
    /// module's.
    pub program: MirProgram,
}

impl fmt::Debug for ModuleArtifact {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ModuleArtifact")
            .field("program", &self.program)
            .finish_non_exhaustive()
    }
}

/// `program`'s artifact module in `ctx`: its module ([`program_module`]),
/// carrying [`ARTIFACT_VERSION`].
///
/// # Errors
///
/// Every refusal of [`program_module`].
pub fn artifact_module(
    ctx: &mut Context,
    program: &MirProgram,
    locate: Locate<'_>,
) -> Result<ModuleOp, ArtifactError> {
    let module = program_module(ctx, program, locate)?;
    let (major, minor) = ARTIFACT_VERSION;
    module.get_operation().deref_mut(ctx).attributes.set(
        ATTR_KEY_MOJITO_ARTIFACT_VERSION.clone(),
        ArtifactVersionAttr { major, minor },
    );
    Ok(module)
}

/// `program`'s artifact ([`artifact_module`]) as text, printed once in a
/// fresh context.
///
/// # Errors
///
/// Every refusal of [`artifact_module`], and a failure of the print.
pub fn write_artifact(program: &MirProgram, locate: Locate<'_>) -> Result<String, ArtifactError> {
    let mut ctx = context()?;
    let module = artifact_module(&mut ctx, program, locate)?;
    named_text(&ctx, module).map_err(|error| refused(&ctx, "the artifact's print failed", &error))
}

/// `program`'s module ([`program_module`]) as text, printed once in a
/// fresh context.
///
/// It carries no artifact version, so `exec` refuses it: an artifact's
/// bodies come with their drops elaborated, which `program`'s need not be.
///
/// # Errors
///
/// Every refusal of [`program_module`], and a failure of the print.
pub fn write_module(program: &MirProgram, locate: Locate<'_>) -> Result<String, ArtifactError> {
    let mut ctx = context()?;
    let module = program_module(&mut ctx, program, locate)?;
    named_text(&ctx, module).map_err(|error| refused(&ctx, "the module's print failed", &error))
}

/// The artifact `input` spells, `source_name` naming it: MIR text, loaded
/// and verified as MIR ([`load_artifact`]), or a module, parsed into a
/// fresh context and read by [`read_module`].
///
/// # Errors
///
/// MIR text that does not load, and every refusal of [`parse_module`] and
/// [`read_module`].
pub fn read_artifact(
    input: &[u8],
    source_name: impl Into<String>,
) -> Result<ReadArtifact, ArtifactError> {
    if input.trim_ascii_start().starts_with(MAGIC.as_bytes()) {
        return load_artifact(input, source_name)
            .map(|parsed| ReadArtifact::MirText(Box::new(parsed)))
            .map_err(ArtifactError::Load);
    }
    let text = std::str::from_utf8(input).map_err(|error| {
        ArtifactError::Refused(format!(
            "{}: the artifact is not UTF-8: {error}",
            source_name.into()
        ))
    })?;
    let mut ctx = context()?;
    let module = parse_module(&mut ctx, text)
        .map_err(|error| refused(&ctx, "the artifact does not parse", &error))?;
    let program = read_module(&ctx, module)?;
    Ok(ReadArtifact::Module(Box::new(ModuleArtifact {
        ctx,
        module,
        program,
    })))
}

/// The version `module` carries, when it is an artifact.
pub fn artifact_version(ctx: &Context, module: ModuleOp) -> Option<(u64, u64)> {
    module
        .get_operation()
        .deref(ctx)
        .attributes
        .get::<ArtifactVersionAttr>(&ATTR_KEY_MOJITO_ARTIFACT_VERSION)
        .map(|version| (version.major, version.minor))
}

/// Take the version off the artifact `module`, leaving plain dialect text's
/// module.
pub fn clear_artifact_version(ctx: &Context, module: ModuleOp) {
    module
        .get_operation()
        .deref_mut(ctx)
        .attributes
        .0
        .remove(&ATTR_KEY_MOJITO_ARTIFACT_VERSION);
}

/// The program the artifact `module` stands for: its version checked, the
/// module verified, and exported, linking no package. The export is
/// verified as MIR, whose verifier holds rules no op's verifier does.
///
/// # Errors
///
/// A module carrying no version, another major, or a newer minor; a
/// module a verifier rejects; a refusal of the export; and an export the
/// MIR verifier rejects.
pub fn read_module(ctx: &Context, module: ModuleOp) -> Result<MirProgram, ArtifactError> {
    let (major, minor) = ARTIFACT_VERSION;
    match artifact_version(ctx, module) {
        None => {
            return Err(ArtifactError::Refused(
                "the module is not an artifact: it carries no `mojito_artifact_version`"
                    .to_string(),
            ));
        }
        Some((read_major, read_minor)) if read_major != major || read_minor > minor => {
            return Err(ArtifactError::Refused(format!(
                "the artifact's version {read_major}.{read_minor} is not one this reader \
                 reads ({major}.0 to {major}.{minor})"
            )));
        }
        Some(_) => {}
    }
    verify_module(ctx, module)?;
    let program = export_program(ctx, &ExportContext::default(), module, &|_| None)
        .map_err(|error| refused(ctx, "the artifact's export refused", &error))?;
    let mut findings = mojito_mir::mir::verify::verify(&program);
    if program
        .functions
        .iter()
        .all(|(_, function)| function.is_lowered())
    {
        findings.extend(mojito_mir::mir::verify::verify_lowered(&program));
    }
    if findings.is_empty() {
        Ok(program)
    } else {
        Err(ArtifactError::Refused(format!(
            "the artifact's program does not verify: {}",
            findings.join("; ")
        )))
    }
}

/// `program`'s module in `ctx`, verified.
///
/// Its locations are placed by `locate`, and its declarations
/// materialized, so it links no package. Each body counts the registers it
/// names and no more: a lowered body is a `kgen.generator`, and a body
/// keeping its slots one holding them ([`import_parametric_program`]).
///
/// # Errors
///
/// A program with an invariant error, a refusal of the import, and a
/// module a verifier rejects.
fn program_module(
    ctx: &mut Context,
    program: &MirProgram,
    locate: Locate<'_>,
) -> Result<ModuleOp, ArtifactError> {
    let mut materialized = MirProgram {
        functions: program.functions.clone(),
        declarations: program.declarations.materialized(),
        invariant_errors: program.invariant_errors.clone(),
    };
    for (_, function) in &mut materialized.functions {
        trim_registers(function);
    }
    let module = import_parametric_program(ctx, &materialized, locate)
        .map_err(|error| refused(ctx, "the artifact's import refused", &error))?;
    verify_module(ctx, module)?;
    Ok(module)
}

/// A fresh context with every dialect registered.
fn context() -> Result<Context, ArtifactError> {
    let mut ctx = Context::new();
    crate::register(&mut ctx)
        .map_err(|error| refused(&ctx, "the dialects do not register", &error))?;
    Ok(ctx)
}

/// Verify each op of `module`, then each call's callee against its
/// symbols, with no package linked.
fn verify_module(ctx: &Context, module: ModuleOp) -> Result<(), ArtifactError> {
    verify_operation(module.get_operation(), ctx)
        .and_then(|()| verify_symbol_uses(ctx, module, &|_| None))
        .map_err(|error| refused(ctx, "the artifact does not verify", &error))
}

/// `error`, displayed in `ctx`, after `what`.
fn refused(ctx: &Context, what: &str, error: &pliron::result::Error) -> ArtifactError {
    ArtifactError::Refused(format!("{what}: {}", error.disp(ctx)))
}
