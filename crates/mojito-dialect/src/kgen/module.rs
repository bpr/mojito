//! A program's module: the `builtin.module` its generators live in, and
//! upstream's `#kgen<link.dependencies[...]>`, which names the packages
//! whose declarations the program imports by reference.
//!
//! A linked name resolves through the packages a context has loaded.

use std::collections::HashMap;
use std::sync::Arc;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::{input_err, input_err_noloc};

use mojito_checked::declarations::{Declarations, ImportedDeclarations};
use mojito_checked::package::PackageDeclarations;

use super::ops::Signature;
use crate::export::Packages;
use crate::lit::structs::{StructDeclOp, import_struct};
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
/// Each struct the package declares becomes a `lit.struct_decl` in a module
/// of the package's own, once: loading the same package again keeps those ops
/// and answers through the new view. A record that does not decode is left
/// out, for the lookup that reaches it to note ([`KgenModule::lookup_struct`]).
///
/// A module linking `name` resolves through it ([`linked_package`]), so a
/// pass reads an imported struct as it reads the module's own.
///
/// # Errors
///
/// A struct declaration that does not import.
pub fn load_package(
    ctx: &mut Context,
    name: &str,
    declarations: ImportedDeclarations,
) -> Result<()> {
    let held = packages(ctx)
        .and_then(|loaded| loaded.get(name))
        .filter(|held| Arc::ptr_eq(held.view.package(), declarations.package()))
        .map(|held| Arc::clone(&held.structs));
    let structs = match held {
        Some(structs) => structs,
        None => Arc::new(import_structs(ctx, name, declarations.package())?),
    };
    let index = if let Some(&index) = ctx.aux_data_map.get(&AUX_KEY_LOADED_PACKAGES) {
        index
    } else {
        let index = ctx.aux_data.insert(Box::new(LoadedPackages::default()));
        ctx.aux_data_map
            .insert(AUX_KEY_LOADED_PACKAGES.clone(), index);
        index
    };
    if let Some(LoadedPackages(loaded)) = ctx.aux_data[index].downcast_mut() {
        loaded.insert(
            name.to_string(),
            LoadedPackage {
                view: declarations,
                structs,
            },
        );
    }
    Ok(())
}

/// Answer for the package `name`, which the context has loaded
/// ([`load_package`]), through `view`, another view of the same package.
///
/// Returns the view it replaces; `None`, changing nothing, when the context
/// has not loaded the package.
pub fn view_package(
    ctx: &mut Context,
    name: &str,
    view: ImportedDeclarations,
) -> Option<ImportedDeclarations> {
    let index = *ctx.aux_data_map.get(&AUX_KEY_LOADED_PACKAGES)?;
    let LoadedPackages(loaded) = ctx.aux_data[index].downcast_mut()?;
    Some(std::mem::replace(&mut loaded.get_mut(name)?.view, view))
}

/// The declarations of the package `name` the context has loaded
/// ([`load_package`]).
pub fn loaded_package(ctx: &Context, name: &str) -> Option<ImportedDeclarations> {
    Some(packages(ctx)?.get(name)?.view.clone())
}

/// A program's module and the structs its symbols name: upstream's
/// `KGENModule`, whose lookups go through a `SymbolTableCollection`.
///
/// A struct the module does not declare is one of the package it links, as
/// the context has loaded it ([`load_package`]).
#[derive(Default)]
pub struct KgenModule {
    structs: HashMap<String, StructDeclOp>,
    package: Option<LoadedPackage>,
}

impl KgenModule {
    /// The structs `module` declares, with those of the package it links.
    ///
    /// # Errors
    ///
    /// A `lit.struct_decl` without its symbol, more than one linked package,
    /// or a linked package the context has not loaded.
    pub fn of(ctx: &Context, module: ModuleOp) -> Result<Self> {
        let structs = struct_decls(ctx, module)?.into_iter().collect();
        let package = match link_dependencies(ctx, module).as_slice() {
            [] => None,
            [name] => match packages(ctx).and_then(|loaded| loaded.get(name)) {
                Some(package) => Some(package.clone()),
                None => return input_err_noloc!("package `{name}` does not resolve"),
            },
            _ => return input_err_noloc!("a program imports one package"),
        };
        Ok(Self { structs, package })
    }

    /// The declaration of the struct `name`: the module's own, else its
    /// package's.
    ///
    /// A package struct whose record does not decode is a miss, noted in the
    /// view the package was read through.
    pub fn lookup_struct(&self, name: &str) -> Option<StructDeclOp> {
        if let Some(own) = self.structs.get(name) {
            return Some(*own);
        }
        let package = self.package.as_ref()?;
        let found = package.structs.get(name).copied();
        if found.is_none() {
            package.view.structure(name);
        }
        found
    }
}

/// The structs `module` declares, in its order, each with its symbol.
///
/// # Errors
///
/// A `lit.struct_decl` without its symbol.
pub fn struct_decls(ctx: &Context, module: ModuleOp) -> Result<Vec<(String, StructDeclOp)>> {
    module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter_map(|op| Operation::get_op::<StructDeclOp>(op, ctx))
        .map(|structure| match structure.symbol(ctx) {
            Some(name) => Ok((name, structure)),
            None => input_err!(structure.loc(ctx), "a `lit.struct_decl` carries its symbol"),
        })
        .collect()
}

/// Whether `module`'s link dependencies name a package.
pub fn links_package(ctx: &Context, module: ModuleOp) -> bool {
    !link_dependencies(ctx, module).is_empty()
}

/// The package `module`'s link dependencies name, resolved through
/// `packages`, else through the packages the context has loaded
/// ([`loaded_package`]); `None` when it names none.
pub fn linked_package(
    ctx: &Context,
    module: ModuleOp,
    packages: Packages<'_>,
) -> Result<Option<ImportedDeclarations>> {
    match link_dependencies(ctx, module).as_slice() {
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

/// The names of the packages `module` links.
fn link_dependencies(ctx: &Context, module: ModuleOp) -> Vec<String> {
    module
        .get_operation()
        .deref(ctx)
        .attributes
        .get::<LinkDependenciesAttr>(&ATTR_KEY_DEPENDENCIES)
        .map_or_default(|LinkDependenciesAttr(dependencies)| dependencies.clone())
}

/// The packages the context has loaded, by name.
fn packages(ctx: &Context) -> Option<&HashMap<String, LoadedPackage>> {
    let index = ctx.aux_data_map.get(&AUX_KEY_LOADED_PACKAGES)?;
    let LoadedPackages(loaded) = ctx.aux_data[*index].downcast_ref()?;
    Some(loaded)
}

/// Each struct `package` declares as a `lit.struct_decl`, in package order in
/// a new module named `name`, by its symbol. A record that does not decode is
/// left out.
///
/// # Errors
///
/// A struct declaration that does not import.
fn import_structs(
    ctx: &mut Context,
    name: &str,
    package: &PackageDeclarations,
) -> Result<HashMap<String, StructDeclOp>> {
    let block = ModuleOp::new(ctx, Identifier::try_from(name)?).get_body(ctx, 0);
    let mut legalizer = Legaliser::default();
    let mut structs = HashMap::new();
    for declaration in package
        .struct_names()
        .filter_map(|name| package.structure(name))
    {
        let structure = import_struct(ctx, &mut legalizer, declaration)?;
        structure.get_operation().insert_at_back(block, ctx);
        structs.insert(declaration.name.clone(), structure);
    }
    Ok(structs)
}

/// The packages a context has loaded, by name.
#[derive(Default)]
struct LoadedPackages(HashMap<String, LoadedPackage>);

/// A package a context has loaded.
#[derive(Clone)]
struct LoadedPackage {
    /// The view its declarations are read through, which notes each record
    /// reached that does not decode.
    view: ImportedDeclarations,
    /// Each struct it declares, by its symbol.
    structs: Arc<HashMap<String, StructDeclOp>>,
}
