//! The compiled package container, one file per package.
//!
//! It holds its one module table, which holds the record its importer's
//! link reads for each of its source modules, one record per library
//! declaration ([`mojito_dialect::package_declarations`]), and each of its
//! bodies as the check left it: one record per emission unit
//! ([`CheckedUnit`]), a declaration's checked syntax and the facts the check
//! recorded for it. An importer maps the
//! file and decodes its header eagerly; it reads the declaration directory
//! in place, a declaration's record the first time one of its phases looks
//! one of its names up (as upstream's importer resolves a declaration from
//! bytecode on first lookup), a module's link record when its link reaches
//! the module, and a unit only when the elaborator first reaches one of its
//! functions, which its importer then emits (`mojito_dialect::package`).
//! Upstream's precompiled package likewise holds each body's IR as its
//! parser wrote it and its semantic checks validated it
//! (`docs/notes/upstream-package-contents.md`).
//!
//! The container is a header followed by records:
//!
//! ```text
//! <PACKAGE_FORMAT, the line "mojito-package N">
//! <the header's length, 8 bytes little-endian>
//! <the header, as bytecode>
//! <the payload: every record, as bytecode, then its two type sections>
//! ```
//!
//! A type section holds every type the records hold once, and a record
//! refers to a type by its index there, as MLIR bytecode's attribute and
//! type section holds each type once per file; an importer decodes an
//! entry the first time a record refers to it. There are two until the
//! check holds the dialects' types (`docs/pliron-backend-pivot-plan.md`,
//! stage W7): the dialects' own, which what each declaration's ops hold
//! reads into a context ([`mojito_dialect::bytecode`]), and the one of the
//! `Ty`s the check and the emitter read (`mojito_types::type_section`).
//!
//! The header names the package and the compiler that built it, and holds
//! the payload ranges of the type sections and of the declaration directory
//! ([`mojito_dialect::package_declarations::DeclarationDirectory`]). That
//! directory holds every name once, in one string section, and places every module's link
//! record, every declaration's record, and every function's unit: one row
//! per function names it once and holds its declaration, its runtime
//! parameter count, and the range of the unit it lowers from, as an MLIR
//! function op names its symbol once and holds its region. Every record is postcard bytecode; a link module
//! record and a declaration's checker residue are opaque here, since the
//! linker and the checker that read them sit above this crate. No part of a
//! package is an emitted op.

use super::{PackageScope, ProgramConstants, ProgramOverloads};
use crate::ast_type::TableParams;
use crate::unit::{CheckedUnit, UnitProgram};
use mojito_common::timing;
use mojito_dialect::bytecode::{SectionWriter, decoding, encoding};
use mojito_dialect::declarations::Declarations;
use mojito_dialect::package_declarations::{
    DeclarationRecords, InterfaceTable, LibraryRoot, LoweredDeclaration, PackageBytes,
    PackageDeclarations, PackagedBody, Payload, ReachedFailures,
};
use mojito_types::type_section::encoding_types;
use pliron::context::Context;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

/// The container format this compiler writes and reads.
pub const PACKAGE_FORMAT: &str = "mojito-package 383";

/// Who built a package from what: an importer refuses a package another
/// compiler built, whose identity covers the library's sources.
///
/// It names no library root: a package names each file relative to its
/// library's root ([`LibraryRoot`]), and its importer joins its own.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PackageHeader {
    /// The package's name (`std`).
    pub package: String,
    /// The identity of the compiler build that wrote it.
    pub compiler: String,
}

/// A read package: its header, and its modules, declarations, and units,
/// each decoded on demand.
#[derive(Debug)]
pub struct Package {
    pub header: PackageHeader,
    /// Its module table and declaration records, whose function table
    /// places each function's unit.
    pub declarations: Arc<PackageDeclarations>,
    payload: Payload,
    /// The library root its importer reads its units' files under.
    root: LibraryRoot,
    /// Every module of the package, which a unit's emission reaches, as
    /// its build's did.
    modules: Arc<[bool]>,
}

impl Package {
    /// The unit placing the function at `row` of the package's function
    /// table, decoded into `ctx` through a view of the package of its own and
    /// not emitted.
    ///
    /// # Errors
    ///
    /// The package holds no unit for the row, or its record does not
    /// decode.
    pub fn unit(&self, ctx: &mut Context, row: usize) -> Result<PackageUnit, String> {
        let range = self
            .declarations
            .body_range(row)
            .ok_or_else(|| "the package holds no unit for it".to_string())?;
        let unit = {
            let _decode = timing::span("package.unit.decode");
            let decode = || CheckedUnit::decode(self.payload.get(&range), &self.root);
            self.payload
                .decoding(|| match self.payload.dialect_types() {
                    Some(section) => {
                        section.attach(ctx);
                        decoding(ctx, section, decode)
                    }
                    None => decode(),
                })?
        };
        let reached = ReachedFailures::default();
        let declarations =
            Declarations::of_package_noting(Arc::clone(&self.declarations), reached.clone());
        let scope = PackageScope::new(
            Arc::clone(&self.declarations),
            Arc::clone(&self.modules),
            reached.clone(),
        );
        let program = unit.program(
            Arc::new(ProgramOverloads::importing(Some(scope.clone()))),
            Arc::new(ProgramConstants::importing(Some(scope))),
            &|name| {
                declarations
                    .structure(name)
                    .map(|declaration| TableParams::new(ctx, &declaration.param_decls))
                    .transpose()
                    .map(|list| list.map(|list| list.handle()))
            },
        )?;
        Ok(PackageUnit {
            program,
            declarations,
            reached,
        })
    }
}

/// One unit of a package, decoded: the checked program its emission reads,
/// and the package's declarations it is read against.
#[derive(Debug)]
pub struct PackageUnit {
    pub program: UnitProgram,
    pub declarations: Declarations,
    /// The declarations either lookup reached that do not decode.
    pub reached: ReachedFailures,
}

/// Why a package could not be written or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageError(pub String);

impl fmt::Display for PackageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid package: {}", self.0)
    }
}

impl std::error::Error for PackageError {}

/// Write a package of a library as the checked `units` it was emitted from.
///
/// The library declares `declarations`, and `functions` counts the run-time
/// parameters of each function it emits. Every file is named relative to the
/// library `root`.
///
/// The package holds the declaration records `records` gives, which hold
/// its module table and every struct and function declaration of
/// `declarations`, and each of `units` with the names of the functions it
/// places: every one of `functions`, each once. It holds every type
/// those records hold once, in its type section, which the records refer
/// to by index ([`mojito_types::type_section`]); `records` runs inside that
/// encoding, so the checker residues it encodes refer to the section too.
/// What each declaration's ops hold it holds as the dialects do, its types
/// and attributes nodes of `ctx` and entries of the dialects' section
/// ([`mojito_dialect::bytecode`]), and `records` runs inside that encoding
/// too, for the handles a checker residue holds.
///
/// # Errors
///
/// Records that hold other declarations than the library, a unit placing a
/// function the library lacks, a function no unit places or two do, and a
/// record that does not encode. An error never leaves a partial package.
pub fn write_package(
    ctx: &Context,
    header: &PackageHeader,
    root: &LibraryRoot,
    (declarations, functions): (&Declarations, &BTreeMap<String, usize>),
    units: &[(CheckedUnit, Vec<String>)],
    records: impl FnOnce() -> Result<DeclarationRecords, String>,
) -> Result<Vec<u8>, PackageError> {
    let mut dialect_types = SectionWriter::new(Some(root));
    let (written, types) = encoding_types(|| {
        let records = encoding(ctx, &mut dialect_types, records).map_err(PackageError)?;
        let findings = declaration_findings(declarations, &records);
        if !findings.is_empty() {
            return Err(PackageError(findings.join("; ")));
        }
        let mut payload = Vec::new();
        let mut record = |bytes: &[u8]| {
            let start = payload.len();
            payload.extend_from_slice(bytes);
            start..payload.len()
        };
        let mut placed = BTreeSet::new();
        let mut bodies = Vec::with_capacity(functions.len());
        for (unit, names) in units {
            if names.is_empty() {
                continue;
            }
            let encoded = encoding(ctx, &mut dialect_types, || unit.encode(root));
            let range = record(&encoded.map_err(|error| {
                PackageError(format!(
                    "the unit of `{}` does not encode: {error}",
                    names[0]
                ))
            })?);
            for name in names {
                let n_params = *functions.get(name).ok_or_else(|| {
                    PackageError(format!("a unit places `{name}`, which the library lacks"))
                })?;
                if !placed.insert(name) {
                    return Err(PackageError(format!("two units place `{name}`")));
                }
                bodies.push(PackagedBody {
                    name: name.clone(),
                    n_params,
                    range: range.clone(),
                });
            }
        }
        if placed.len() != functions.len() {
            return Err(PackageError(format!(
                "the units place {} functions, the library has {}",
                placed.len(),
                functions.len()
            )));
        }
        let directory = records
            .encode(
                ctx,
                &mut dialect_types,
                Some(bodies),
                Some(root),
                &mut record,
            )
            .map_err(PackageError)?;
        Ok((payload, directory))
    });
    let (mut payload, declarations) = written?;
    let mut section = |bytes: &[u8]| {
        let start = payload.len();
        payload.extend_from_slice(bytes);
        start..payload.len()
    };
    let types = section(&types);
    let dialect_types = section(&dialect_types.finish());
    let directory = bytecode(&PackageDirectory {
        header: header.clone(),
        declarations,
        types,
        dialect_types,
        payload: payload.len(),
    })?;
    let mut output = format!("{PACKAGE_FORMAT}\n").into_bytes();
    output.extend_from_slice(&(directory.len() as u64).to_le_bytes());
    output.extend_from_slice(&directory);
    output.extend_from_slice(&payload);
    Ok(output)
}

/// Read a package: its header now, and its directory of modules,
/// declarations, and units, which decode on demand, every file it names
/// under the library `root`.
///
/// # Errors
///
/// Bytes of another format, or that a record overruns, or whose directory
/// does not decode.
pub fn read_package(bytes: PackageBytes, root: &LibraryRoot) -> Result<Package, PackageError> {
    let rest = bytes
        .strip_prefix(format!("{PACKAGE_FORMAT}\n").as_bytes())
        .ok_or_else(|| PackageError(format!("expected `{PACKAGE_FORMAT}`")))?;
    let (length, rest) = rest
        .split_first_chunk::<8>()
        .ok_or_else(|| PackageError("truncated package".to_string()))?;
    let length = usize::try_from(u64::from_le_bytes(*length))
        .ok()
        .filter(|length| *length <= rest.len())
        .ok_or_else(|| PackageError("truncated package".to_string()))?;
    let reading = timing::span("package.directory");
    let directory: PackageDirectory = from_bytecode(&rest[..length], "directory")?;
    let start = bytes.len() - rest.len() + length;
    if bytes.len() - start != directory.payload {
        return Err(PackageError(format!(
            "the payload is {} bytes, not {}",
            bytes.len() - start,
            directory.payload
        )));
    }
    directory.validate()?;
    drop(reading);
    let payload = Payload::new(bytes, start)
        .with_types(&directory.types)
        .and_then(|payload| payload.with_dialect_types(&directory.dialect_types, Some(root)))
        .map_err(PackageError)?;
    let declarations = Arc::new(
        PackageDeclarations::read(payload.clone(), &directory.declarations, Some(root))
            .map_err(PackageError)?,
    );
    let modules = vec![true; declarations.modules().len()].into();
    Ok(Package {
        header: directory.header,
        declarations,
        payload,
        root: root.clone(),
        modules,
    })
}

/// Where every record of a package lies in its payload.
#[derive(serde::Serialize, serde::Deserialize)]
struct PackageDirectory {
    header: PackageHeader,
    /// The declaration directory, which places every declaration record and
    /// every unit.
    declarations: Range<usize>,
    /// The type section, which every record's types refer to.
    types: Range<usize>,
    /// The dialects' type section, which every record's forms refer to.
    dialect_types: Range<usize>,
    /// The payload's length.
    payload: usize,
}

impl PackageDirectory {
    /// Refuse a directory whose declaration directory or type sections
    /// leave the payload (the declaration directory's rows and the type
    /// sections' offsets are checked as they are read).
    fn validate(&self) -> Result<(), PackageError> {
        for range in [&self.declarations, &self.types, &self.dialect_types] {
            if range.start > range.end || !(..=self.payload).contains(&range.end) {
                return Err(PackageError("a record overruns the payload".to_string()));
            }
        }
        Ok(())
    }
}

fn bytecode<T: serde::Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, PackageError> {
    postcard::to_stdvec(value).map_err(|error| PackageError(error.to_string()))
}

fn from_bytecode<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    label: &str,
) -> Result<T, PackageError> {
    postcard::from_bytes(bytes)
        .map_err(|error| PackageError(format!("the {label} record does not decode: {error}")))
}

/// Each way the declarations `records` hold are not `declarations`, each of
/// which is declared once.
fn declaration_findings(declarations: &Declarations, records: &DeclarationRecords) -> Vec<String> {
    let mut findings = Vec::new();
    let recorded = |names: fn(&LoweredDeclaration) -> Vec<&String>| {
        sorted(
            records
                .declarations
                .values()
                .flat_map(|record| names(&record.lowered)),
        )
    };
    let structs = sorted(
        declarations
            .structs
            .iter()
            .map(|declared| &declared.declaration.name),
    );
    let functions = sorted(
        declarations
            .functions
            .iter()
            .map(|declared| &declared.declaration.lowered_name),
    );
    for (kind, names) in [("struct", &structs), ("function", &functions)] {
        findings.extend(
            names
                .windows(2)
                .filter(|pair| pair[0] == pair[1])
                .map(|pair| format!("duplicate {kind} declaration `{}`", pair[0])),
        );
    }
    if recorded(|lowered| {
        lowered
            .structs
            .iter()
            .map(|declaration| &declaration.name)
            .collect()
    }) != structs
        || recorded(|lowered| {
            lowered
                .functions
                .iter()
                .map(|declaration| &declaration.lowered_name)
                .collect()
        }) != functions
    {
        findings.push("the declaration records hold other declarations than the library".into());
    }
    let declared = sorted(
        records
            .declarations
            .values()
            .flat_map(|record| &record.keys)
            .filter(|(table, _)| *table == InterfaceTable::Traits)
            .map(|(_, key)| key),
    );
    let traits = sorted(
        declarations
            .traits
            .iter()
            .map(|declared| &declared.declaration.name),
    );
    if declared != traits {
        findings.push(format!(
            "the library declares the traits {traits:?}, its records {declared:?}"
        ));
    }
    findings
}

/// `names`, sorted.
fn sorted<'n>(names: impl Iterator<Item = &'n String>) -> Vec<&'n String> {
    let mut names: Vec<&String> = names.collect();
    names.sort();
    names
}
