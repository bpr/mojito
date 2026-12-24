//! A program's module: the `builtin.module` its generators live in, and
//! upstream's `#kgen<link.dependencies[...]>`, which names the packages
//! whose declarations the program imports by reference.
//!
//! A linked name resolves through the packages a context has loaded.

use std::collections::HashMap;

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::result::Result;

use mojito_checked::declarations::{Declarations, ImportedDeclarations};

use super::ops::Signature;
use crate::export::Packages;
use crate::transforms::lower_lit_types::module_functions;
use mojito_symbol::symbol::MODULE_INITIALIZER;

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

pliron::dict_key!(
    /// The key of the context's [`LoadedPackages`] in `aux_data_map`.
    AUX_KEY_LOADED_PACKAGES,
    "mojito_loaded_packages"
);

/// Record `declarations` as the package `name` the context has loaded, as
/// upstream's context holds each package a module links once it is loaded.
///
/// A module linking `name` resolves through it ([`linked_package`]), so a
/// pass reads an imported struct as it reads the module's own.
pub fn load_package(ctx: &mut Context, name: &str, declarations: ImportedDeclarations) {
    let index = if let Some(&index) = ctx.aux_data_map.get(&AUX_KEY_LOADED_PACKAGES) {
        index
    } else {
        let index = ctx.aux_data.insert(Box::new(LoadedPackages::default()));
        ctx.aux_data_map
            .insert(AUX_KEY_LOADED_PACKAGES.clone(), index);
        index
    };
    if let Some(loaded) = ctx.aux_data[index].downcast_mut::<LoadedPackages>() {
        loaded.0.insert(name.to_string(), declarations);
    }
}

/// The declarations of the package `name` the context has loaded
/// ([`load_package`]).
pub fn loaded_package(ctx: &Context, name: &str) -> Option<ImportedDeclarations> {
    let index = ctx.aux_data_map.get(&AUX_KEY_LOADED_PACKAGES)?;
    ctx.aux_data[*index]
        .downcast_ref::<LoadedPackages>()?
        .0
        .get(name)
        .cloned()
}

/// Whether `module`'s link dependencies name a package.
pub fn links_package(ctx: &Context, module: ModuleOp) -> bool {
    module
        .get_operation()
        .deref(ctx)
        .attributes
        .get::<LinkDependenciesAttr>(&ATTR_KEY_DEPENDENCIES)
        .is_some_and(|LinkDependenciesAttr(dependencies)| !dependencies.is_empty())
}

/// The package `module`'s link dependencies name, resolved through
/// `packages`, else through the packages the context has loaded
/// ([`loaded_package`]); `None` when it names none.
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
        [package] => packages(package)
            .or_else(|| loaded_package(ctx, package))
            .map_or_else(
                || input_err_noloc!("package `{package}` does not resolve"),
                |imported| Ok(Some(imported)),
            ),
        _ => input_err_noloc!("a program imports one package"),
    }
}

/// The entry roots of the program `module` holds: `main` and the module
/// initializer `__toplevel__`, each when the module defines it.
///
/// They are what a run, an artifact, and a native executable elaborate
/// from, beside what the compilation exports ([`elaboration_roots`]).
pub fn entry_roots(ctx: &Context, module: ModuleOp) -> Vec<String> {
    let defined = defined_symbols(ctx, module);
    ["main", MODULE_INITIALIZER]
        .into_iter()
        .filter(|entry| defined.iter().any(|name| name == entry))
        .map(str::to_string)
        .collect()
}

/// The generators the elaboration of `module` starts from.
///
/// As upstream's `ElaborateGenerators` picks them, they are the entry roots
/// and each of `exports` the module defines, else, when there are none,
/// every generator it defines. A generator declaring a parameter is no root.
pub fn elaboration_roots(
    ctx: &Context,
    module: ModuleOp,
    declarations: &Declarations,
    exports: &[String],
) -> Vec<String> {
    let mut defined = defined_symbols(ctx, module);
    defined.retain(|name| {
        declarations
            .function(name)
            .is_some_and(|declaration| declaration.param_decls.is_empty())
    });
    let mut roots = entry_roots(ctx, module);
    for export in exports {
        if defined.contains(export) && !roots.contains(export) {
            roots.push(export.clone());
        }
    }
    if roots.is_empty() { defined } else { roots }
}

/// The symbols of the functions `module` defines, in its order.
fn defined_symbols(ctx: &Context, module: ModuleOp) -> Vec<String> {
    module_functions(ctx, module)
        .into_iter()
        .filter_map(|op| Signature::of(ctx, op).ok())
        .map(|signature| signature.symbol)
        .collect()
}

/// The packages a context has loaded, by name.
#[derive(Default)]
struct LoadedPackages(HashMap<String, ImportedDeclarations>);
