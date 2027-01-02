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
//! which [`read_artifact`] refuses by name.

use std::fmt;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::common_traits::Named as _;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::printable::Printable;
use pliron::verify_err;

use crate::kgen::call::verify_symbol_uses;
use crate::kgen::module::links_package;
use crate::kgen::ops::{ExternGeneratorOp, FuncOp, GeneratorOp};
use crate::lit::structs::StructDeclOp;
use crate::lit::traits::TraitDeclOp;
use crate::mojito::slot::is_place_step;
use crate::op_attributes::set_op_attr;
use crate::print::{named_text, parse_module};
use crate::rewriter::{nested_ops, region_blocks};
use crate::transforms::lower_lit_types::module_functions;
use crate::transforms::verify_parameters::verify_parameters;

pliron::dict_key!(
    /// The key of an artifact module's [`ArtifactVersionAttr`].
    ATTR_KEY_MOJITO_ARTIFACT_VERSION,
    "mojito_artifact_version"
);

/// What an artifact of format 1, MIR text, begins with.
const MIR_TEXT_MAGIC: &str = "mojito-mir";

/// The artifact format's version, `(major, minor)`. Major 1 is MIR text.
pub const ARTIFACT_VERSION: (u64, u64) = (35, 0);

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

/// Why an artifact was not written or read: the module did not parse,
/// carries no version or one this reader does not read, links a package, or
/// was refused by a verifier.
#[derive(Debug)]
pub struct ArtifactError(pub String);

impl fmt::Display for ArtifactError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl std::error::Error for ArtifactError {}

/// A module artifact as it was read: the module an elaboration clones its
/// generators from, which holds its declarations as ops.
pub struct ModuleArtifact {
    /// What holds the module.
    pub ctx: Context,
    pub module: ModuleOp,
}

impl fmt::Debug for ModuleArtifact {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ModuleArtifact")
            .finish_non_exhaustive()
    }
}

/// The artifact of the program `module` holds, as text: the module, linking
/// no package ([`crate::link::link_package`]), carrying [`ARTIFACT_VERSION`]
/// from here on, verified, and printed.
///
/// # Errors
///
/// A module a verifier rejects, one still linking a package among them, and
/// a failure of the print.
pub fn write_artifact(ctx: &Context, module: ModuleOp) -> Result<String, ArtifactError> {
    if links_package(ctx, module) {
        return Err(ArtifactError(
            "an artifact links no package, and its module still names one".to_string(),
        ));
    }
    let (major, minor) = ARTIFACT_VERSION;
    set_op_attr(
        ctx,
        module.get_operation(),
        &ATTR_KEY_MOJITO_ARTIFACT_VERSION,
        ArtifactVersionAttr { major, minor },
    );
    verify_operation(module.get_operation(), ctx)
        .and_then(|()| verify_symbol_uses(ctx, module))
        .map_err(|error| refused(ctx, "the artifact does not verify", &error))?;
    named_text(ctx, module).map_err(|error| refused(ctx, "the artifact's print failed", &error))
}

/// The artifact `input` spells, `source_name` naming it: a module, parsed
/// into a fresh context and read by [`read_module`].
///
/// # Errors
///
/// MIR text (format 1), which an older build's `opt` upgrades, and every
/// refusal of [`parse_module`] and [`read_module`].
pub fn read_artifact(
    input: &[u8],
    source_name: impl Into<String>,
) -> Result<ModuleArtifact, ArtifactError> {
    if input
        .trim_ascii_start()
        .starts_with(MIR_TEXT_MAGIC.as_bytes())
    {
        return Err(ArtifactError(format!(
            "{}: the artifact is MIR text (format 1), which is no longer read; emit it again \
             with `mojito emit-mir`",
            source_name.into()
        )));
    }
    let text = std::str::from_utf8(input).map_err(|error| {
        ArtifactError(format!(
            "{}: the artifact is not UTF-8: {error}",
            source_name.into()
        ))
    })?;
    let mut ctx = context()?;
    let module = parse_module(&mut ctx, text)
        .map_err(|error| refused(&ctx, "the artifact does not parse", &error))?;
    read_module(&ctx, module)?;
    Ok(ModuleArtifact { ctx, module })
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

/// Check that `module` is an artifact this reader reads.
///
/// Its version is checked, then the module, its declarations among its ops,
/// and the parameters and symbols it names are verified
/// ([`verify_parameters`]): the verifiers are the artifact's semantic gate.
///
/// # Errors
///
/// A module carrying no version, another major, or a newer minor; a module
/// linking a package; an op no program's module holds; a module a verifier
/// rejects; and a value whose given name was erased.
pub fn read_module(ctx: &Context, module: ModuleOp) -> Result<(), ArtifactError> {
    let (major, minor) = ARTIFACT_VERSION;
    match artifact_version(ctx, module) {
        None => {
            return Err(ArtifactError(
                "the module is not an artifact: it carries no `mojito_artifact_version`"
                    .to_string(),
            ));
        }
        Some((read_major, read_minor)) if read_major != major || read_minor > minor => {
            return Err(ArtifactError(format!(
                "the artifact's version {read_major}.{read_minor} is not one this reader \
                 reads ({major}.0 to {major}.{minor})"
            )));
        }
        Some(_) => {}
    }
    if links_package(ctx, module) {
        return Err(ArtifactError(
            "the artifact links a package, which an artifact does not".to_string(),
        ));
    }
    verify_operation(module.get_operation(), ctx)
        .and_then(|()| verify_items(ctx, module))
        .and_then(|()| verify_parameters(ctx, module))
        .and_then(|()| verify_named(ctx, module))
        .map_err(|error| refused(ctx, "the artifact does not verify", &error))
}

/// A fresh context with every dialect registered.
fn context() -> Result<Context, ArtifactError> {
    let mut ctx = Context::new();
    crate::register(&mut ctx)
        .map_err(|error| refused(&ctx, "the dialects do not register", &error))?;
    Ok(ctx)
}

/// Check that `module` holds functions, traits, and structs alone.
fn verify_items(ctx: &Context, module: ModuleOp) -> pliron::result::Result<()> {
    let item = |op| {
        Operation::is_op::<GeneratorOp>(op, ctx)
            || Operation::is_op::<ExternGeneratorOp>(op, ctx)
            || Operation::is_op::<FuncOp>(op, ctx)
            || Operation::is_op::<TraitDeclOp>(op, ctx)
            || Operation::is_op::<StructDeclOp>(op, ctx)
    };
    let mut items = module.get_body(ctx, 0).deref(ctx).iter(ctx);
    items.find(|op| !item(*op)).map_or(Ok(()), |op| {
        verify_err!(
            op.deref(ctx).loc(),
            "a program's module holds generators, concrete functions, traits, and structs alone"
        )
    })
}

/// Check that each argument of a generator of `module` and each value an op
/// of one makes has a given name, which names its register or its slot; the
/// address a step into a place makes has none.
fn verify_named(ctx: &Context, module: ModuleOp) -> pliron::result::Result<()> {
    for function in module_functions(ctx, module) {
        let arguments = region_blocks(ctx, function)
            .into_iter()
            .flat_map(|entry| entry.deref(ctx).arguments().collect::<Vec<_>>());
        let results = nested_ops(ctx, function)
            .into_iter()
            .filter(|op| !is_place_step(ctx, *op))
            .flat_map(|op| op.deref(ctx).results().collect::<Vec<_>>());
        if let Some(value) = arguments
            .chain(results)
            .find(|value| value.given_name(ctx).is_none())
        {
            return verify_err!(
                value.loc(ctx),
                "a value is named after its register, `r<N>`"
            );
        }
    }
    Ok(())
}

/// `error`, displayed in `ctx`, after `what`.
fn refused(ctx: &Context, what: &str, error: &pliron::result::Error) -> ArtifactError {
    ArtifactError(format!("{what}: {}", error.disp(ctx)))
}
