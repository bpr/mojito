//! A program's module: the `builtin.module` its generators live in, and
//! upstream's `#kgen<link.dependencies[...]>`, which names the packages
//! whose declarations the program imports by reference.

use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};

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
