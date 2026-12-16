//! A program's module: the `builtin.module` its generators live in, and
//! upstream's `#kgen<link.dependencies[...]>`, which names the packages
//! whose declarations the program imports by reference.

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::result::Result;

use mojito_mir::mir::link::ImportedDeclarations;

use crate::export::Packages;

pliron::dict_key!(
    /// The key of a module's [`LinkDependenciesAttr`]. Upstream hangs it on
    /// `lit.package` as `dependencies`.
    ATTR_KEY_DEPENDENCIES,
    "dependencies"
);

/// `kgen.link_dependencies<[...]>`: the packages a program imports.
///
/// It is upstream's `KGEN_LinkDependencyArrayAttr`
/// (`#kgen<link.dependencies[@std]>`). An imported package's declarations
/// stay in its own module; the program's names it.
#[pliron_attr(
    name = "kgen.link_dependencies",
    format = "`<[` vec($0, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct LinkDependenciesAttr(pub Vec<String>);

/// The package `module`'s link dependencies name, resolved through
/// `packages`; `None` when it names none.
pub fn linked_package(
    ctx: &Context,
    module: ModuleOp,
    packages: Packages<'_>,
) -> Result<Option<ImportedDeclarations>> {
    let module = module.get_operation().deref(ctx);
    let Some(LinkDependenciesAttr(dependencies)) = module
        .attributes
        .get::<LinkDependenciesAttr>(&ATTR_KEY_DEPENDENCIES)
    else {
        return Ok(None);
    };
    match dependencies.as_slice() {
        [] => Ok(None),
        [package] => packages(package).map_or_else(
            || input_err_noloc!("package `{package}` does not resolve"),
            |imported| Ok(Some(imported)),
        ),
        _ => input_err_noloc!("a program imports one package"),
    }
}
