//! The bundled standard library as a compiled package.
//!
//! The library's bodies are checked, emitted, and ownership-verified once
//! per compiler build, and kept as checked in one `std` package file
//! ([`crate::checked_package`]), one record per emission unit. Every compilation
//! after that imports it instead of reading the library again, as upstream
//! imports its precompiled `std.mojoc`: its link reads each library
//! module's record (`module::package`), and it emits a body's unit and
//! inserts the body's drops when its elaboration first reaches it, as
//! upstream's importer lowers and runs its lifetime pass on each body it
//! materializes from a package that holds each body as checked.
//!
//! Like upstream's, the package names each library file relative to the
//! library's root, so it reads the same wherever it is installed, and is
//! keyed by the build's identity alone, which covers the library's source.
//! An installed compiler reads the package its bundle ships at
//! `<prefix>/lib/mojito/std.mojoc`, which `mojito precompile` writes, as
//! upstream's toolchain ships `lib/mojo/std.mojoc` built by `mojo
//! precompile`, and refuses to compile without it. A development build
//! writes the package to `target/mojito-cache` the first time it needs it.

use crate::checked_package::{Package, PackageHeader, read_package, write_package};
use crate::compiler::{Compiler, CompilerError, debug_verified_parameters};
use crate::dialect::header::body_size;
use crate::dialect::kgen::call::verify_symbol_uses;
use crate::dialect::kgen::ops::{GeneratorOp, Signature};
use crate::dialect::package::{EmittedUnit, PackageBodies, UnitEmission, UnitFunctions};
use crate::dialect::package_declarations::{
    LibraryRoot, PackageBytes, PackageDeclarations, PackagedModule,
};
use crate::dialect::pliron::builtin::op_interfaces::{
    SingleBlockRegionInterface, SymbolOpInterface,
};
use crate::dialect::pliron::builtin::ops::ModuleOp;
use crate::dialect::pliron::context::{Context, Ptr};
use crate::dialect::pliron::irbuild::cloning::IrMapping;
use crate::dialect::pliron::irbuild::equivalence::{EqResult, IgnoreConfig, operation_eq};
use crate::dialect::pliron::linked_list::ContainsLinkedList;
use crate::dialect::pliron::op::Op;
use crate::dialect::pliron::operation::{Operation, verify_operation};
use crate::dialect::pliron::printable::Printable;
use crate::dialect::transforms::pre_elaboration::{finish_package_body, lower_package_body};
use crate::emission::{emit_declared_program, emit_package_unit};
use crate::emit::declare_signatures;
use crate::lang_items::{LangItem, LangMethod};
use crate::locations::package_locate;
use crate::module::{
    LinkOptions, ModuleError, bundled_root, installed_prefix, link_source_recording,
};
use crate::module_package::{ModuleIdentity, PackageModules};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// An imported package, read once per process.
///
/// It holds the module records its importer's link reads, the declarations
/// every phase of its importer reads (the check through its index of them),
/// and its bodies.
#[derive(Debug)]
pub struct ImportedPackage {
    pub modules: PackageModules,
    /// The check's index of its declarations, each declaration's residue
    /// decoded on first lookup by each compilation.
    pub checked: Arc<crate::checker::DeclarationInterfaces>,
    pub declarations: Arc<PackageDeclarations>,
    pub bodies: PackageBodies,
    /// Its file, whose units its bodies are emitted from.
    pub units: Arc<Package>,
}

/// Why an installed compiler neither compiles nor packages the library from
/// source: its bundle ships the package alone, as upstream's toolchain
/// ships `std.mojoc` and no `std` source.
pub const NO_LIBRARY_SOURCE: &str =
    "an installed compiler has no standard library source; it imports its package";

/// The identity of this compiler build, which a package it reads must
/// carry.
pub const BUILD_ID: &str = env!("MOJITO_BUILD_ID");

/// The bundled library's package for this build, read once per process.
///
/// `pre_elaboration` picks the finishing hook its bodies get: each setting
/// imports the package once, since a finished body is cached with the hook
/// that finished it. The cache file is the same for both, since it holds
/// bodies before drop elaboration.
///
/// An installed compiler maps the package its bundle ships
/// (`<prefix>/lib/mojito/std.mojoc`). A development build's comes from
/// the cache when this build already wrote it, else it is built and cached
/// now.
///
/// `Ok(None)` when there is no bundled library, or a development build
/// failed to package it (then the library compiles from source, after one
/// warning).
///
/// # Errors
///
/// An installed compiler whose package is missing, unreadable, or another
/// build's, as upstream's refuses a missing or mismatched `std.mojoc`.
pub fn bundled_std_package(
    pre_elaboration: bool,
) -> Result<Option<Arc<ImportedPackage>>, ModuleError> {
    static PACKAGE: [OnceLock<BundledPackage>; 2] = [OnceLock::new(), OnceLock::new()];
    PACKAGE[usize::from(pre_elaboration)]
        .get_or_init(|| {
            let Some(root) = bundled_root().map(|root| root.join("stdlib")) else {
                return Ok(None);
            };
            let header = std_header();
            if let Some(prefix) = installed_prefix() {
                let path = installed_package(&prefix);
                return std::fs::File::open(&path)
                    .and_then(|file| PackageBytes::map(&file))
                    .map_err(|error| error.to_string())
                    .and_then(|bytes| {
                        import(bytes, &header, &LibraryRoot::new(&root), pre_elaboration)
                    })
                    .map(|package| Some(Arc::new(package)))
                    .map_err(|reason| (path, reason));
            }
            match load_or_build(&root, &header, pre_elaboration) {
                Ok(package) => Ok(Some(Arc::new(package))),
                Err(error) => {
                    eprintln!(
                        "warning: the bundled standard library could not be packaged ({error}); \
                         it is compiled from source"
                    );
                    Ok(None)
                }
            }
        })
        .clone()
        .map_err(|(path, reason)| ModuleError::InstalledPackage { path, reason })
}

/// Write the package of the library directory `directory` to `output`, as
/// `mojo precompile <directory> -o <output>` writes upstream's.
///
/// Only a development build's bundled library precompiles: `directory`
/// must be its `std`, and `output` must name a `std.mojoc` or `std.mojopkg`, since the file's
/// stem is the package's name.
///
/// # Errors
///
/// An installed compiler, which has no library source; any other directory
/// or output name, a library that does not package, or an output that
/// cannot be written.
pub fn precompile(directory: &Path, output: &Path) -> Result<(), String> {
    const UNSUPPORTED: &str =
        "precompiling a package other than the bundled `std` is not supported";
    if installed_prefix().is_some() {
        return Err(NO_LIBRARY_SOURCE.to_string());
    }
    let root = bundled_root()
        .map(|root| root.join("stdlib"))
        .ok_or("there is no bundled standard library")?;
    let same = |left: &Path, right: &Path| {
        left.canonicalize()
            .is_ok_and(|left| right.canonicalize().is_ok_and(|right| left == right))
    };
    if !same(directory, &root.join("std")) {
        return Err(format!("{UNSUPPORTED}: `{}`", directory.display()));
    }
    let extension = output.extension().and_then(|extension| extension.to_str());
    if !matches!(extension, Some("mojoc" | "mojopkg")) {
        return Err(format!(
            "the output `{}` must end in `.mojoc` or `.mojopkg`",
            output.display()
        ));
    }
    if output.file_stem().and_then(|stem| stem.to_str()) != Some("std") {
        return Err(format!(
            "{UNSUPPORTED}: the output `{}` names another package",
            output.display()
        ));
    }
    let bytes = build(&root, &std_header()).map_err(|error| error.to_string())?;
    let partial = output.with_extension(format!("{}.partial", std::process::id()));
    std::fs::write(&partial, bytes)
        .and_then(|()| std::fs::rename(&partial, output))
        .map_err(|error| {
            let _ = std::fs::remove_file(&partial);
            format!("cannot write `{}`: {error}", output.display())
        })
}

/// Where the installation at `prefix` ships its standard library's
/// package.
pub fn installed_package(prefix: &Path) -> PathBuf {
    prefix.join("lib").join("mojito").join("std.mojoc")
}

/// The bundled library's package as [`bundled_std_package`] keeps it: an
/// installed package's failure as its file and the reason.
type BundledPackage = Result<Option<Arc<ImportedPackage>>, (PathBuf, String)>;

/// The header of this build's `std` package.
fn std_header() -> PackageHeader {
    PackageHeader {
        package: "std".to_string(),
        compiler: BUILD_ID.to_string(),
    }
}

/// Map the cached package `header` names, or build and cache it. One
/// process builds while any other that needs the same package waits for
/// it, under a lock file a crashed builder leaves stale after a while.
fn load_or_build(
    root: &Path,
    header: &PackageHeader,
    pre_elaboration: bool,
) -> Result<ImportedPackage, String> {
    const STALE: std::time::Duration = std::time::Duration::from_mins(5);
    let library = LibraryRoot::new(root);
    let cache = cache_dir();
    let stem = format!("std-{}", header.compiler);
    let path = cache.join(format!("{stem}.mojoc"));
    let lock = cache.join(format!(".{stem}.lock"));
    loop {
        let map = crate::timing::span("package.map");
        let bytes = std::fs::File::open(&path).and_then(|file| PackageBytes::map(&file));
        drop(map);
        if let Ok(bytes) = bytes
            && let Ok(package) = import(bytes, header, &library, pre_elaboration)
        {
            return Ok(package);
        }
        if std::fs::create_dir_all(&cache).is_err() {
            break;
        }
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock)
        {
            Ok(_) => {
                let built = build(root, header).map_err(|error| error.to_string());
                if let Ok(bytes) = &built {
                    let partial = cache.join(format!(".{stem}.{}.partial", std::process::id()));
                    if std::fs::write(&partial, bytes).is_ok()
                        && std::fs::rename(&partial, &path).is_err()
                    {
                        let _ = std::fs::remove_file(&partial);
                    }
                    prune(&cache, &path);
                }
                let _ = std::fs::remove_file(&lock);
                return import(
                    PackageBytes::Owned(built?),
                    header,
                    &library,
                    pre_elaboration,
                );
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let stale = std::fs::metadata(&lock)
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .is_some_and(|age| age > STALE);
                if stale {
                    let _ = std::fs::remove_file(&lock);
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            Err(_) => break,
        }
    }
    // No usable cache: build for this process alone.
    import(
        PackageBytes::Owned(build(root, header).map_err(|error| error.to_string())?),
        header,
        &library,
        pre_elaboration,
    )
}

/// Read `bytes` as the package `header` names, its library under `root`,
/// each body finished with drop elaboration and, with `pre_elaboration`,
/// the pre-elaboration pipeline.
fn import(
    bytes: PackageBytes,
    header: &PackageHeader,
    root: &LibraryRoot,
    pre_elaboration: bool,
) -> Result<ImportedPackage, String> {
    let package = Arc::new(read_package(bytes, root).map_err(|error| error.to_string())?);
    if package.header != *header {
        return Err(format!(
            "the package was built by compiler `{}`, not this one",
            package.header.compiler
        ));
    }
    // The link records are copied out of the mapping, since the linker that
    // reads them sits below the package's declarations.
    let declarations = &package.declarations;
    let modules = declarations
        .modules()
        .enumerate()
        .map(|(position, module)| {
            let identity = ModuleIdentity {
                name: module.name.to_string(),
                canonical: module.canonical.to_string(),
                path: module.path.to_string(),
            };
            let bytes = declarations.link_record(position).unwrap_or_default();
            (identity, bytes.to_vec())
        });
    Ok(ImportedPackage {
        modules: PackageModules::new(&root.stamped, modules),
        checked: Arc::new(crate::checker::DeclarationInterfaces::new(Arc::clone(
            &package.declarations,
        ))),
        declarations: Arc::clone(&package.declarations),
        bodies: PackageBodies::new(
            Arc::clone(&package.declarations),
            unit_emission(&package),
            if pre_elaboration {
                finish_package_body
            } else {
                lower_package_body
            },
        )?,
        units: Arc::clone(&package),
    })
}

/// How the bodies of `package` are emitted: the unit placing each decoded
/// from its file.
fn unit_emission(package: &Arc<Package>) -> UnitEmission {
    let package = Arc::clone(package);
    Box::new(move |ctx, row| emit_package_unit(ctx, &package, row))
}

/// Build the package of the library under `root`: compile a program that
/// imports every one of its modules, keep each module's link record, the
/// declarations of its declarations, and each emission unit as the check left it, and write them, every file named
/// relative to `root`.
///
/// The build refuses a package that names `root` itself anywhere, so that
/// it reads the same wherever it is installed.
fn build(root: &Path, header: &PackageHeader) -> Result<Vec<u8>, CompilerError> {
    let library = LibraryRoot::new(root);
    let modules = module_paths(&root.join("std"), "std");
    let mut source = String::new();
    for module in &modules {
        source.push_str("import ");
        source.push_str(module);
        source.push('\n');
    }
    // The entry sits where no `std` resolves beside it, so every import
    // resolves through the bundled root, as an importer's does.
    let entry = root.join(".package").join("std.mojo");
    let (linked, records) = link_source_recording(&source, &entry, LinkOptions::default())
        .map_err(CompilerError::Module)?;
    // The link resolved each lang item of every module it loaded; one whose
    // module no link loaded, or whose method the library does not emit, is
    // a library the compiler cannot name.
    if let Some(item) = LangItem::ALL.iter().find(|item| {
        !records
            .iter()
            .any(|(identity, _)| identity.name == item.module())
    }) {
        return Err(CompilerError::Verify(vec![format!(
            "the standard library has no module '{}', which declares the lang item '{}'",
            item.module(),
            item.name()
        )]));
    }
    let (compiled, interfaces) = Compiler::default().compile_for_package(&linked)?;
    if let Some(method) = LangMethod::ALL
        .iter()
        .find(|method| compiled.declarations().function(method.symbol()).is_none())
    {
        return Err(CompilerError::Verify(vec![format!(
            "the standard library lowers no `{}`, the lang method '{}.{}'",
            method.symbol(),
            method.owner().name(),
            method.member()
        )]));
    }
    // A declaration of a module the link recorded no row for is refused
    // when the records encode.
    let modules = records
        .into_iter()
        .map(|(identity, record)| {
            let link = record
                .encode()
                .map_err(|error| format!("module `{}`: {error}", identity.name))?;
            Ok(PackagedModule {
                name: identity.name,
                canonical: identity.canonical,
                path: identity.path,
                link,
            })
        })
        .collect::<Result<Vec<_>, String>>()
        .map_err(|error| CompilerError::Verify(vec![error]))?;
    let declarations = compiled.declarations();
    let mut ctx = compiled.take_context().map_err(CompilerError::Verify)?;
    let library_bodies = library_bodies(&mut ctx, &compiled).map_err(CompilerError::Verify)?;
    let functions: BTreeMap<String, usize> = library_bodies
        .iter()
        .map(|(name, body)| {
            let entry = body.body(&ctx);
            (name.clone(), entry.deref(&ctx).get_num_arguments())
        })
        .collect();
    let units =
        packaged_units(&ctx, &compiled).map_err(|error| CompilerError::Verify(vec![error]))?;
    // The checker encodes its residues inside the package's type encoding,
    // so they refer to the package's type section as its other records do.
    let records = || {
        interfaces.records(
            &ctx,
            modules,
            declarations.structs.clone(),
            declarations.functions.clone(),
            declarations.traits.clone(),
        )
    };
    let bytes = write_package(
        &ctx,
        header,
        &library,
        (declarations, &functions),
        &units,
        records,
    )
    .map_err(|error| CompilerError::Verify(vec![error.to_string()]))?;
    refuse_install_paths(&bytes, &library)?;
    refuse_unequal_units(&mut ctx, &bytes, &library_bodies, &library)?;
    Ok(bytes)
}

/// Refuse the package `bytes` if they name the library `root` it was built
/// from, in either its stamped or its canonical spelling.
fn refuse_install_paths(bytes: &[u8], root: &LibraryRoot) -> Result<(), CompilerError> {
    let named = [&root.stamped, &root.canonical]
        .into_iter()
        .find(|spelling| {
            bytes
                .windows(spelling.len())
                .any(|window| window == spelling.as_bytes())
        });
    named.map_or(Ok(()), |spelling| {
        Err(CompilerError::Verify(vec![format!(
            "the package names its library root `{spelling}`, so it reads only where it was built"
        )]))
    })
}

/// Each emission unit of the library's checked program, with the names of
/// the functions it places: every
/// function the library emits of it, unless an earlier unit emits the
/// same one.
fn packaged_units(
    ctx: &Context,
    compiled: &crate::compiler::CompiledProgram,
) -> Result<Vec<(crate::checked_unit::CheckedUnit, Vec<String>)>, String> {
    Ok(compiled
        .checked()
        .units(ctx)?
        .into_iter()
        .zip(compiled.unit_functions())
        .collect())
}

/// The library `compiled`, emitted into `ctx`: the generator of each function
/// its package holds, by name.
///
/// The dialects' verifier reads the emitted module, and in debug builds
/// `verify-parameters` does too.
///
/// # Errors
///
/// A body that is not emitted, a verifier's finding, a module initializer
/// that runs anything, and a lifted function no importer could name as the
/// package's own ([`lifted_name_is_stable`]).
fn library_bodies(
    ctx: &mut Context,
    compiled: &crate::compiler::CompiledProgram,
) -> Result<BTreeMap<String, GeneratorOp>, Vec<String>> {
    let signatures = declare_signatures(ctx, compiled.checked(), None)?;
    let emitted = emit_declared_program(ctx, compiled.checked(), signatures, &package_locate)?;
    let module: ModuleOp = emitted.module;
    verify_operation(module.get_operation(), ctx)
        .and_then(|()| verify_symbol_uses(ctx, module))
        .map_err(|error| vec![error.disp(ctx).to_string()])?;
    debug_verified_parameters(ctx, module).map_err(|finding| vec![finding])?;
    let mut bodies = BTreeMap::new();
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        let Some(generator) = Operation::get_op::<GeneratorOp>(op, ctx) else {
            continue;
        };
        let name = Signature::of(ctx, op)
            .map_err(|error| vec![error.disp(ctx).to_string()])?
            .symbol;
        if name == "__toplevel__" {
            // Mojo runs no module initializer; the library declares none.
            if body_size(ctx, op).0 != 0 {
                return Err(vec![
                    "the standard library initializes a module at run time".to_string(),
                ]);
            }
            continue;
        }
        bodies.insert(name, generator);
    }
    if let Some(name) = bodies
        .keys()
        .find(|name| !lifted_name_is_stable(name, &|function| bodies.contains_key(function)))
    {
        return Err(vec![format!(
            "the standard library lifts `{name}` from no function it packages"
        )]);
    }
    Ok(bodies)
}

/// Refuse the package `bytes` unless each of its units, emitted alone as
/// an importer emits it, gives every function it places exactly as the
/// library's emission in `ctx`, `library_bodies`, holds it, so importing the
/// package changes no body.
fn refuse_unequal_units(
    ctx: &mut Context,
    bytes: &[u8],
    library_bodies: &BTreeMap<String, GeneratorOp>,
    root: &LibraryRoot,
) -> Result<(), CompilerError> {
    let package = read_package(PackageBytes::Owned(bytes.to_vec()), root)
        .map_err(|error| CompilerError::Verify(vec![error.to_string()]))?;
    // Each unit's functions, by where its record starts.
    let mut units: HashMap<Option<usize>, UnitFunctions> = HashMap::new();
    let mut findings = Vec::new();
    for (row, (name, _)) in package.declarations.bodies().enumerate() {
        let start = package
            .declarations
            .body_range(row)
            .map(|range| range.start);
        let unit = units.entry(start).or_insert_with(|| {
            let EmittedUnit { functions, reached } = emit_package_unit(ctx, &package, row);
            if reached.is_empty() {
                functions
            } else {
                Err(reached.join("; "))
            }
        });
        let finding = match unit {
            Err(error) => Some(format!("the unit of `{name}` is not emitted: {error}")),
            Ok(functions) => match (functions.get(name), library_bodies.get(name)) {
                (Some(&unit), Some(&library)) if equal_generators(ctx, unit, library) => None,
                (Some(_), Some(_)) => Some(format!(
                    "the unit of `{name}` is emitted as another body than the library's"
                )),
                _ => Some(format!("the unit of `{name}` does not place it")),
            },
        };
        findings.extend(finding);
    }
    if findings.is_empty() {
        Ok(())
    } else {
        Err(CompilerError::Verify(findings))
    }
}

/// Whether the detached generator `unit` is `library`, a generator of a
/// module, but for its name there: op for op, their locations and the
/// registers their values are named after included.
fn equal_generators(ctx: &mut Context, unit: Ptr<Operation>, library: GeneratorOp) -> bool {
    const COMPARED: IgnoreConfig = IgnoreConfig {
        ignore_loc: false,
        ignore_attr: |_, _| false,
    };
    // The module legalizes each name apart from its others.
    let symbol = library.get_symbol_name(ctx);
    let Some(generator) = Operation::get_op::<GeneratorOp>(unit, ctx) else {
        return false;
    };
    generator.set_symbol_name(ctx, symbol);
    operation_eq(
        ctx,
        &mut IrMapping::new(),
        unit,
        library.get_operation(),
        &COMPARED,
    ) == EqResult::Eq
}

/// Whether `name` stays the package's own in every importer.
///
/// A lifted function's name ([`crate::symbol::lifted_owner`]) says whose it
/// is: a module constant's (`$comptime$<constant>$module`), a parameter
/// default's (`$default$<owner>$<parameter>`), or a function's, numbered
/// within its body by the emitter (`$comptime$<function>$<k>`) or by the check
/// (`$comptime$<function>$c<k>`). A numbered one is the package's own only
/// while its owner is a function the package holds, never the module
/// initializer. A body nested in a lifted function (a lambda in a `comptime`
/// initializer, `$comptime$<function>$c<k>$$lambda$<n>`) is as stable as the
/// packaged function enclosing it. `packaged` answers whether the package
/// holds a function.
fn lifted_name_is_stable(name: &str, packaged: &dyn Fn(&str) -> bool) -> bool {
    use crate::symbol::LiftedOwner;
    match crate::symbol::lifted_owner(name) {
        None | Some(LiftedOwner::Constant(_) | LiftedOwner::Default { .. }) => true,
        Some(LiftedOwner::Numbered(owner)) => {
            owner != "__toplevel__"
                && (packaged(owner)
                    || std::iter::successors(Some(name), |inner| {
                        inner.rsplit_once('$').map(|(outer, _)| outer)
                    })
                    .skip(1)
                    .find(|outer| packaged(outer))
                    .is_some_and(|outer| lifted_name_is_stable(outer, packaged)))
        }
    }
}

/// The dotted path of every module under `directory`, which is the module
/// `prefix`, sorted.
fn module_paths(directory: &Path, prefix: &str) -> BTreeSet<String> {
    let mut modules = BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(directory) else {
        return modules;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            modules.extend(module_paths(&path, &format!("{prefix}.{name}")));
        } else if name == "__init__.mojo" {
            modules.insert(prefix.to_string());
        } else if let Some(stem) = name.strip_suffix(".mojo") {
            modules.insert(format!("{prefix}.{stem}"));
        }
    }
    modules
}

/// Where a development build caches its package: `MOJITO_CACHE_DIR`, else
/// the development tree's `target/mojito-cache`, as upstream's build
/// system builds its `std.mojoc` into its build tree.
fn cache_dir() -> PathBuf {
    std::env::var_os("MOJITO_CACHE_DIR").map_or_else(
        || {
            bundled_root()
                .unwrap_or_default()
                .join("target")
                .join("mojito-cache")
        },
        PathBuf::from,
    )
}

/// Remove cached packages other builds wrote, keeping `current` and the
/// three most recent others an alternating build may still read.
fn prune(cache: &Path, current: &Path) {
    let Ok(entries) = std::fs::read_dir(cache) else {
        return;
    };
    let mut others: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path != current
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("std-"))
        })
        .filter_map(|path| Some((std::fs::metadata(&path).ok()?.modified().ok()?, path)))
        .collect();
    others.sort();
    others.reverse();
    for (_, path) in others.into_iter().skip(3) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checked_package::{PACKAGE_FORMAT, Package};
    use crate::declarations::Declarations;
    use crate::dialect::declaration::{DeclaredFunction, DeclaredStruct, DeclaredTrait};
    use crate::dialect::export::ordered_ops;
    use crate::dialect::import::STD_PACKAGE;
    use crate::dialect::kgen::aggregate::StructCreateOp;
    use crate::dialect::kgen::constant::SourceLocOp;
    use crate::dialect::kgen::decl::FunctionForm;
    use crate::dialect::kgen::module::{KgenModule, entry_roots, load_package};
    use crate::dialect::lit::structs::StructForm;
    use crate::dialect::lit::traits::TraitForm;
    use crate::dialect::mojito::aggregate::FieldGetOp;
    use crate::dialect::package::{BodyFinish, FinishedPipeline, HeldBodies};
    use crate::dialect::package_declarations::{DeclarationEntry, DeclarationRecords};
    use crate::dialect::transforms::callees::{PackageCallee, PackageGenerators};

    /// A package `header` names, of the library under `/a/stdlib`, holding
    /// one empty module.
    fn empty_package(header: &PackageHeader) -> Vec<u8> {
        let path = "/a/stdlib/std/x.mojo".to_string();
        write_package(
            &dialect_context(),
            header,
            &library("/a/stdlib"),
            (&Declarations::default(), &BTreeMap::new()),
            &[],
            || {
                Ok(DeclarationRecords {
                    modules: vec![PackagedModule {
                        name: "std.x".to_string(),
                        canonical: path.clone(),
                        path,
                        link: Vec::new(),
                    }],
                    ..Default::default()
                })
            },
        )
        .expect("write")
    }

    fn library(root: &str) -> LibraryRoot {
        LibraryRoot {
            stamped: root.to_string(),
            canonical: root.to_string(),
        }
    }

    #[test]
    fn a_package_another_build_wrote_is_refused() {
        let header = std_header();
        let text = empty_package(&header);
        let root = library("/a/stdlib");
        assert!(import(PackageBytes::Owned(text.clone()), &header, &root, true).is_ok());
        let other = PackageHeader {
            compiler: "another-build".to_string(),
            ..header
        };
        assert!(import(PackageBytes::Owned(text), &other, &root, true).is_err());
    }

    #[test]
    fn a_package_reads_under_any_root() {
        let header = std_header();
        let text = empty_package(&header);
        assert!(refuse_install_paths(&text, &library("/a/stdlib")).is_ok());
        let package = import(
            PackageBytes::Owned(text),
            &header,
            &library("/b/stdlib"),
            true,
        )
        .expect("imports under another root");
        let module = package.declarations.modules().next().expect("one module");
        assert_eq!(module.path, "/b/stdlib/std/x.mojo");
        assert_eq!(module.canonical, "/b/stdlib/std/x.mojo");
    }

    #[test]
    fn only_owner_named_lifted_functions_are_packaged() {
        let packaged = |function: &str| function == "List.f";
        assert!(lifted_name_is_stable("List.f", &packaged));
        assert!(lifted_name_is_stable(
            "$comptime$__module$std$io$stdout$module",
            &packaged
        ));
        assert!(lifted_name_is_stable("$comptime$List.f$0", &packaged));
        assert!(lifted_name_is_stable("$comptime$List.f$c0", &packaged));
        assert!(!lifted_name_is_stable("$comptime$L$12", &packaged));
        assert!(!lifted_name_is_stable(
            "$comptime$__toplevel__$0",
            &packaged
        ));
    }

    #[test]
    fn a_package_answers_overload_queries_as_its_source_does() {
        // An importer's overload sets answer a library name from the
        // record of the declaration owning it, as the whole library's
        // sets answer it when the program compiles from source.
        use crate::symbol::OverloadLookup;
        let source = "from std.io.file import O_CREAT\n\n\
                      def main():\n    print(O_CREAT, len(List[Int]()))\n";
        let compile = |package: bool| {
            Compiler::default()
                .with_std_package(package)
                .compile_source(source, Path::new("/probe/overloads.mojo"))
                .expect("compiles")
        };
        let (from_source, from_package) = (compile(false), compile(true));
        let whole = from_source.checked().overloads();
        let imported = from_package.checked().overloads();
        // A library function links under its module's name.
        let range = "__module$std$range$range";
        for (name, arity) in [
            (range, 1),
            (range, 2),
            ("__module$std$builtin$reversed$reversed", 1),
            ("__module$std$hash$hash$hash", 1),
        ] {
            assert_eq!(
                imported.function_is_overloaded(name, arity),
                whole.function_is_overloaded(name, arity),
                "`{name}` at {arity}"
            );
        }
        for name in [
            "print",
            "len",
            "range",
            "reversed",
            "main",
            "List",
            "List.append",
        ] {
            assert_eq!(
                imported.is_function(name),
                whole.is_function(name),
                "`{name}`"
            );
        }
        assert!(
            !imported.is_function("List.append"),
            "a method is no function"
        );
        for (method, arity) in [
            ("String.__init__", 1),
            ("List.__init__", 1),
            ("List.append", 1),
        ] {
            assert_eq!(
                imported.method_is_overloaded(method, arity),
                whole.method_is_overloaded(method, arity),
                "`{method}` at {arity}"
            );
        }
        // A module's own name is spelled through its module once linked.
        let constant = "__module$std$io$file$O_CREAT";
        let (imported_constants, whole_constants) = (
            from_package.checked().constants(),
            from_source.checked().constants(),
        );
        assert_eq!(
            imported_constants.get(constant),
            whole_constants.get(constant)
        );
        assert!(imported.function_is_overloaded(range, 2));
        assert_eq!(
            imported_constants.get(constant),
            Some(crate::IntLiteral::from(0x40_i64))
        );
    }

    #[test]
    fn a_package_links_what_its_source_links() {
        use crate::module::{link_source_with_options, link_source_with_package};
        let package = bundled_std_package(true)
            .expect("the installed package reads")
            .expect("the bundled library packages");
        let root = bundled_root().expect("a bundled root").join("stdlib");
        let mut source = String::new();
        for module in module_paths(&root.join("std"), "std") {
            source.push_str("import ");
            source.push_str(&module);
            source.push('\n');
        }
        source.push_str("def main():\n    print(String(\"probe\"))\n");
        let entry = Path::new("probe.mojo");
        let from_source = link_source_with_options(&source, entry, LinkOptions::default())
            .expect("links from source");
        let from_package =
            link_source_with_package(&source, entry, LinkOptions::default(), &package.modules)
                .expect("links from the package")
                .statements;
        let packaged = |statement: &&crate::ast::Stmt| {
            package
                .declarations
                .modules()
                .any(|module| Some(module.path) == statement.module.as_deref())
        };
        // The program's own statements link as their source spells them.
        assert!(
            from_source
                .iter()
                .filter(|statement| !packaged(statement))
                .eq(from_package.iter().filter(|statement| !packaged(statement)))
        );
        // An importer reads every package declaration from the interfaces,
        // so its link replays none.
        assert!(!from_package.iter().any(|statement| packaged(&statement)));
    }

    #[test]
    fn every_library_module_has_an_interface() {
        let package = bundled_std_package(true)
            .expect("the installed package reads")
            .expect("the bundled library packages");
        let directory = package.declarations.directory();
        let list = directory
            .modules()
            .position(|module| module.name == "std.collections.list")
            .expect("the library has a list module");
        assert!(
            (0..directory.declaration_count())
                .filter_map(|position| directory.declaration(position))
                .any(|entry| entry.module as usize == list)
        );
        let ctx = dialect_context();
        let installed = crate::checker::InstalledInterfaces::reaching(
            &ctx,
            &package.checked,
            0..directory.module_count() as u32,
        );
        assert_eq!(installed.decoded(), 0);
    }

    #[test]
    fn the_elaboration_refuses_a_reached_package_body_that_failed_verification() {
        let bodies = failing_bodies();
        let compiled = Compiler::default()
            .compile_source(
                "def main():\n    var xs: List[Int] = [1]\n    print(len(xs))\n",
                Path::new("main.mojo"),
            )
            .expect("compiles");
        let error = elaborate_against(&compiled, &bodies).expect_err("a reached body fails");
        assert_eq!(error.kind, crate::native::mono::MonoErrorKind::Verify);
        let function = error.function.expect("the refused body is named");
        assert!(!bodies.findings(&function).is_empty(), "{function}");
        let execution = Compiler::default()
            .compile_source(
                "def main():\n    var xs: List[Int] = [1]\n    print(len(xs))\n",
                Path::new("main.mojo"),
            )
            .and_then(|program| Compiler::default().execute(&program))
            .expect("the process package's bodies verified");
        assert_eq!(execution.output, "1\n");
    }

    #[test]
    fn the_elaboration_refuses_no_package_body_it_does_not_reach() {
        let bodies = failing_bodies();
        let compiled = Compiler::default()
            .compile_source("def main():\n    var x = 1\n", Path::new("main.mojo"))
            .expect("compiles");
        assert!(elaborate_against(&compiled, &bodies).is_ok());
    }

    #[test]
    fn a_package_body_reads_at_its_first_inline_parametric_run_as_that_run_left_it() {
        fn reads_a_made_struct(ctx: &Context, body: Ptr<Operation>) -> bool {
            ordered_ops(ctx, body).into_iter().any(|op| {
                Operation::is_op::<FieldGetOp>(op, ctx)
                    && op
                        .deref(ctx)
                        .get_operand(0)
                        .defining_op()
                        .is_some_and(|made| Operation::is_op::<StructCreateOp>(made, ctx))
            })
        }
        let bodies = bundled_bodies(finish_package_body);
        let (name, _) = bodies
            .functions_prefixed("SIMD.__eq__")
            .next()
            .expect("the package defines `SIMD.__eq__`");
        // Its first run splices `Bool.__init__`, whose made struct the
        // caller reads straight back out; the next round's cleanup folds
        // the read.
        let mut ctx = dialect_context();
        let first = at_first_inline_parametric(&mut ctx, &bodies, name);
        assert!(!first.fresh.is_empty(), "{name}");
        assert!(reads_a_made_struct(&ctx, first.op), "{name}");
        let finished = finished_body(&mut ctx, &bodies, name);
        assert!(!reads_a_made_struct(&ctx, finished), "{name}");
    }

    /// `source_location()`'s `kgen.source_loc` counts `inlineCount = 0`, and
    /// no inlining reached its own body, so upstream's fold leaves it to the
    /// `nodebug` splice that puts a caller's site in its place: the body a
    /// caller's `inline-parametric` reads still holds it, and so does the
    /// finished body.
    #[test]
    fn a_package_body_keeps_a_source_location_no_inlining_reached() {
        fn locates(ctx: &Context, body: Ptr<Operation>) -> bool {
            ordered_ops(ctx, body)
                .into_iter()
                .any(|op| Operation::is_op::<SourceLocOp>(op, ctx))
        }
        let bodies = bundled_bodies(finish_package_body);
        let (name, _) = bodies
            .functions_prefixed("__module$std$reflection$location$source_location")
            .next()
            .expect("the package defines `source_location`");
        assert!(bodies.findings(name).is_empty(), "{name}");
        let mut ctx = dialect_context();
        let staged = at_first_inline_parametric(&mut ctx, &bodies, name);
        assert!(locates(&ctx, staged.op), "{name}");
        let finished = finished_body(&mut ctx, &bodies, name);
        assert!(locates(&ctx, finished), "{name}");
    }

    #[test]
    fn a_package_declaration_that_does_not_decode_fails_only_a_program_reaching_it() {
        let (package, entry) = undecodable_declaration("List");
        let bodies = bodies_of(package, finish_package_body);
        let reaching = Compiler::default()
            .compile_source(
                "def main():\n    var xs: List[Int] = [1]\n    print(len(xs))\n",
                Path::new("main.mojo"),
            )
            .expect("compiles");
        let error = elaborate_linked(&reaching, &bodies).expect_err("a reached record fails");
        assert_eq!(error.kind, crate::native::mono::MonoErrorKind::Decode);
        assert!(error.construct.contains("`List`"), "{error}");
        assert!(matches!(bodies.package().decode(entry), Some(Err(_))));
        // The failed record stays in the shared package; a program that
        // does not reach it is not refused for it.
        let unreaching = Compiler::default()
            .compile_source("def main():\n    var x = 1\n", Path::new("main.mojo"))
            .expect("compiles");
        assert!(elaborate_linked(&unreaching, &bodies).is_ok());
        let execution = Compiler::default()
            .compile_source(
                "def main():\n    var xs: List[Int] = [1]\n    print(len(xs))\n",
                Path::new("main.mojo"),
            )
            .and_then(|program| Compiler::default().execute(&program))
            .expect("the process package's declarations decode");
        assert_eq!(execution.output, "1\n");
    }

    /// What each library declaration's record holds for its ops is what the
    /// types read from it import to, and reading it decodes no declaration.
    #[test]
    fn the_library_holds_what_its_declarations_import_to() {
        let package = bundled_std_package(true)
            .expect("the installed package reads")
            .expect("the bundled library packages");
        // A view of the file of its own, which nothing has decoded.
        let path = cache_dir().join(format!("std-{BUILD_ID}.mojoc"));
        let file = std::fs::File::open(&path).expect("the package is cached");
        let root = bundled_root().expect("a bundled library").join("stdlib");
        let bytes = PackageBytes::map(&file).expect("the package maps");
        let fresh = read_package(bytes, &LibraryRoot::new(&root)).expect("the package reads");
        let mut ctx = dialect_context();
        let section = fresh.declarations.section().expect("a section");
        section.attach(&mut ctx);
        let forms = fresh.declarations.forms(&ctx).expect("every form reads");
        assert_eq!(fresh.declarations.decoded(), 0);
        let package = &package.declarations;
        assert_eq!(forms.structs.len(), package.struct_count());
        for form in &forms.structs {
            let declared = DeclaredStruct {
                declaration: package.structure(&form.name).expect("declared").clone(),
                types: form.types(&ctx),
            };
            assert_eq!(*form, StructForm::of(&ctx, &declared).expect("imports"));
        }
        assert_eq!(forms.traits.len(), package.traits().count());
        for form in &forms.traits {
            let declaration = package.trait_declaration(&form.name).expect("declared");
            let declared = DeclaredTrait {
                declaration: declaration.clone(),
                param_list: form.params,
                requirements: form.types(&ctx, declaration).expect("reads"),
            };
            assert_eq!(*form, TraitForm::of(&ctx, &declared).expect("imports"));
        }
        assert_eq!(forms.functions.len(), package.body_count());
        for form in &forms.functions {
            let declaration = package.function(&form.signature.symbol).expect("declared");
            let declared = DeclaredFunction {
                declaration: declaration.clone(),
                types: form.types(&ctx, declaration).expect("reads"),
            };
            assert_eq!(*form, FunctionForm::of(&ctx, &declared).expect("imports"));
        }
    }

    /// A declaration that decodes where what its ops hold does not is no
    /// lookup's to miss, so loading the package names it.
    #[test]
    fn a_package_whose_ops_alone_do_not_read_does_not_load() {
        let (package, entry) =
            corrupted_declaration("List", |declaration| declaration.forms..declaration.residue);
        let declarations = Arc::clone(&package.declarations);
        assert!(matches!(declarations.decode(entry), Some(Ok(_))));
        let view = Declarations::of_package(declarations);
        let imported = view.imported.expect("a package's declarations");
        let mut ctx = dialect_context();
        let error = load_package(&mut ctx, STD_PACKAGE, imported).expect_err("`List` has no op");
        let error = error.disp(&ctx).to_string();
        assert!(
            error.contains("the ops of package declaration `List` do not read"),
            "{error}"
        );
    }

    #[test]
    fn a_package_body_whose_lowering_reaches_an_undecodable_declaration_names_it() {
        let (package, _) = undecodable_declaration("List");
        let row = package
            .declarations
            .body_row("List.__len__")
            .expect("the package holds the body");
        let EmittedUnit { reached, .. } = emit_package_unit(&mut dialect_context(), &package, row);
        assert!(reached[0].contains("`List`"), "{reached:?}");
        let bodies = bodies_of(package, finish_package_body);
        let undecodable = "package declaration `List` does not decode";
        // `List.__len__` verifies clean without its struct's parameters;
        // `List.clear` carries the symptoms too.
        for name in ["List.__len__", "List.clear"] {
            assert!(bodies.reached(name)[0].contains(undecodable), "{name}");
            assert!(bodies.findings(name)[0].contains(undecodable), "{name}");
        }
        // A body reaching no `List` is not charged with another body's
        // reach.
        let unreaching = "__module$std$algorithms$next_pow2";
        assert!(bodies.findings(unreaching).is_empty(), "{unreaching}");
        assert!(bodies.reached(unreaching).is_empty(), "{unreaching}");
    }

    #[test]
    fn the_elaboration_refuses_a_package_body_whose_materialization_reached_an_undecodable_declaration()
     {
        let (package, _) = undecodable_declaration("List");
        let bodies = bodies_of(package, finish_package_body);
        // The program's own view links the process's clean package, so only
        // a body's verdict names the record.
        let compiled = Compiler::default()
            .compile_source(
                "def main():\n    var xs: List[Int] = [1]\n    print(len(xs))\n",
                Path::new("main.mojo"),
            )
            .expect("compiles");
        let error = elaborate_against(&compiled, &bodies).expect_err("a reached body fails");
        assert_eq!(error.kind, crate::native::mono::MonoErrorKind::Decode);
        assert!(error.function.is_some(), "{error}");
        assert!(error.construct.contains("`List`"), "{error}");
    }

    /// A private copy of the bundled package whose declaration record
    /// `name` does not decode, and that record's entry.
    fn undecodable_declaration(name: &str) -> (Package, usize) {
        corrupted_declaration(name, |declaration| 0..declaration.residue)
    }

    /// A private copy of the bundled package whose declaration record
    /// `name` is overwritten where `part` places it, and that record's entry.
    fn corrupted_declaration(
        name: &str,
        part: impl FnOnce(&DeclarationEntry<'_>) -> std::ops::Range<usize>,
    ) -> (Package, usize) {
        bundled_std_package(true)
            .expect("the installed package reads")
            .expect("the bundled library packages");
        let path = cache_dir().join(format!("std-{BUILD_ID}.mojoc"));
        let mut bytes = std::fs::read(&path).expect("the package is cached");
        let root = bundled_root().expect("a bundled library").join("stdlib");
        let root = LibraryRoot::new(&root);
        let clean = read_package(PackageBytes::Owned(bytes.clone()), &root)
            .expect("the cached package reads");
        let directory = clean.declarations.directory();
        let (entry, declaration) = (0..directory.declaration_count())
            .filter_map(|entry| Some((entry, directory.declaration(entry)?)))
            .find(|(_, declaration)| declaration.name == name)
            .expect("the package declares the record");
        let header = PACKAGE_FORMAT.len() + 1;
        let length = u64::from_le_bytes(
            bytes[header..header + 8]
                .try_into()
                .expect("a directory length"),
        );
        let start = header + 8 + usize::try_from(length).expect("a length");
        let record = start + declaration.record.start;
        let corrupted = part(&declaration);
        bytes[record + corrupted.start..record + corrupted.end].fill(0xFF);
        let package =
            read_package(PackageBytes::Owned(bytes), &root).expect("the corrupted package reads");
        (package, entry)
    }

    /// Elaborate `compiled` against the package of `bodies`, its declarations
    /// and bodies alike, through a view of the package's declarations of its
    /// own.
    fn elaborate_linked(
        compiled: &crate::compiler::CompiledProgram,
        bodies: &PackageBodies,
    ) -> Result<(), crate::native::mono::MonoError> {
        elaborate_importing(compiled, bodies, |ctx| {
            let declarations = Declarations::of_package(Arc::clone(bodies.package()));
            let imported = declarations.imported.expect("a package's declarations");
            load_package(ctx, STD_PACKAGE, imported).expect("the package's structs import");
        })
    }

    /// A private copy of the bundled package whose every body, finished as
    /// the importer finishes it, carries one verifier finding.
    fn failing_bodies() -> PackageBodies {
        fn failing(
            ctx: &mut Context,
            (name, module): (&str, ModuleOp),
            bodies: HeldBodies<'_>,
            from: usize,
            findings: &mut Vec<String>,
        ) -> Option<FinishedPipeline> {
            let finished = finish_package_body(ctx, (name, module), bodies, from, findings);
            findings.push(format!("probe finding in `{name}`"));
            finished
        }
        bundled_bodies(failing)
    }

    /// A private copy of the bundled package's bodies, each finished by
    /// `finish`.
    fn bundled_bodies(finish: BodyFinish) -> PackageBodies {
        bundled_std_package(true)
            .expect("the installed package reads")
            .expect("the bundled library packages");
        let path = cache_dir().join(format!("std-{BUILD_ID}.mojoc"));
        let bytes = std::fs::File::open(&path)
            .and_then(|file| PackageBytes::map(&file))
            .expect("the package is cached");
        let root = bundled_root().expect("a bundled library").join("stdlib");
        let package =
            read_package(bytes, &LibraryRoot::new(&root)).expect("the cached package reads");
        bodies_of(package, finish)
    }

    fn bodies_of(package: Package, finish: BodyFinish) -> PackageBodies {
        PackageBodies::new(
            Arc::clone(&package.declarations),
            unit_emission(&Arc::new(package)),
            finish,
        )
        .expect("the dialects register")
    }

    fn dialect_context() -> Context {
        crate::dialect::registered_context()
    }

    /// The body of `name` as a caller's first `inline-parametric` reads it,
    /// in a module of its own in `ctx`.
    fn at_first_inline_parametric(
        ctx: &mut Context,
        bodies: &PackageBodies,
        name: &str,
    ) -> PackageCallee {
        let stage = crate::dialect::transforms::pre_elaboration::PIPELINE
            .iter()
            .position(|pass| pass.name() == "inline-parametric")
            .expect("the pipeline runs `inline-parametric`");
        let module = ModuleOp::new(ctx, "caller".try_into().expect("an identifier"));
        let declarations = Declarations::of_package(Arc::clone(bodies.package()));
        let imported = declarations.imported.expect("a package's declarations");
        load_package(ctx, STD_PACKAGE, imported).expect("the package loads");
        let symbols = KgenModule::of_package(ctx, STD_PACKAGE).expect("the package is loaded");
        bodies
            .generators_at(stage)
            .materialize(ctx, module, &symbols, name)
            .unwrap_or_else(|error| panic!("`{name}` clones: {}", error.disp(ctx)))
            .expect("the body finishes")
    }

    /// The finished body of `name`, cloned into `ctx`.
    fn finished_body(ctx: &mut Context, bodies: &PackageBodies, name: &str) -> Ptr<Operation> {
        bodies
            .clone_into(ctx, name)
            .unwrap_or_else(|error| panic!("`{name}` clones: {}", error.disp(ctx)))
            .expect("the body finishes")
    }

    fn elaborate_against(
        compiled: &crate::compiler::CompiledProgram,
        bodies: &PackageBodies,
    ) -> Result<(), crate::native::mono::MonoError> {
        elaborate_importing(compiled, bodies, |_| {})
    }

    /// Elaborate `compiled` from its entry roots against `bodies`, as the
    /// elaborator's `kgen.func` ops, once `link` has changed the package its
    /// context has loaded.
    fn elaborate_importing(
        compiled: &crate::compiler::CompiledProgram,
        bodies: &PackageBodies,
        link: impl FnOnce(&mut Context),
    ) -> Result<(), crate::native::mono::MonoError> {
        let (mut ctx, module) = compiled
            .module_at(crate::ModuleStage::Elaborable)
            .expect("the program reaches the elaborator");
        link(&mut ctx);
        let entries = entry_roots(&ctx, module);
        crate::native::elaborate::elaborate_module(
            &mut ctx,
            &|_| None,
            None,
            module,
            Some(bodies),
            &entries,
            crate::native::elaborate::ElaboratorOptions::default(),
        )
        .and_then(crate::native::elaborate::Elaborated::whole)
        .map(|_| ())
    }
}
