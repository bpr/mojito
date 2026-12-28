//! An imported package as the check and its importer read it: the file that
//! holds it, and what of its declarations a compilation's link reached.
//!
//! The declarations themselves, and the directory that places them, are
//! [`mojito_dialect::package_declarations`]'s.

use mojito_ast::ast::Stmt;
use mojito_common::literal::IntLiteral;
use mojito_dialect::declaration::StructDeclaration;
use mojito_dialect::package_declarations::{
    LoweredDeclaration, PackageDeclarations, ReachedFailures,
};
use mojito_symbol::symbol::{OverloadFamily, OverloadLookup, OverloadSets, split_method_symbol};
use std::collections::HashMap;
use std::sync::Arc;

pub use file::{
    PACKAGE_FORMAT, Package, PackageError, PackageHeader, PackageUnit, read_package, write_package,
};

mod file;

/// The part of a package an importer's link reached, which its lookups
/// answer from.
#[derive(Debug, Clone)]
pub struct PackageScope {
    package: Arc<PackageDeclarations>,
    /// Per module, whether the link reached it.
    reached: Arc<[bool]>,
    /// The records its lookups reached that do not decode.
    failures: ReachedFailures,
}

impl PackageScope {
    /// The declarations of `package` in the modules `reached` marks, each
    /// record a lookup reaches that does not decode noted in `failures`.
    pub const fn new(
        package: Arc<PackageDeclarations>,
        reached: Arc<[bool]>,
        failures: ReachedFailures,
    ) -> Self {
        Self {
            package,
            reached,
            failures,
        }
    }

    /// The value of the reached library integer constant `name`, held once
    /// in its declaration's lowered part.
    pub fn constant(&self, name: &str) -> Option<IntLiteral> {
        let entry = self.package.owning(name)?;
        if !self.reaches(entry) {
            return None;
        }
        self.lowered(entry)?.constant(name).cloned()
    }

    /// The reached library struct declaration `name`, decoded on first
    /// use, noting a record that does not decode.
    pub fn structure(&self, name: &str) -> Option<&StructDeclaration> {
        let entry = self.package.struct_entry(name)?;
        if !self.reaches(entry) {
            return None;
        }
        let declaration = self.package.structure(name);
        if declaration.is_none() {
            self.failures.note(&self.package, Some(entry));
        }
        declaration
    }

    /// The lowered part of the declaration at `entry`, noting a record
    /// that does not decode.
    fn lowered(&self, entry: usize) -> Option<&LoweredDeclaration> {
        let lowered = self.package.lowered(entry);
        if lowered.is_none() {
            self.failures.note(&self.package, Some(entry));
        }
        lowered
    }

    /// Whether the link reached the module of the declaration at `entry`.
    fn reaches(&self, entry: usize) -> bool {
        self.package
            .directory()
            .declaration(entry)
            .is_some_and(|declaration| {
                self.reached
                    .get(declaration.module as usize)
                    .copied()
                    .unwrap_or(false)
            })
    }

    /// The source arity of every reached declaration of the overload set
    /// `family`, decoded on first use: a reached trait's requirements under
    /// a `Trait.method` name, as its declaration declares each; otherwise
    /// the functions a lookup finds under the name, the plain one and each
    /// signature-qualified one.
    fn arities(&self, family: OverloadFamily<'_>) -> Vec<usize> {
        let (OverloadFamily::Free(name) | OverloadFamily::Method(name)) = family;
        if let OverloadFamily::Method(name) = family
            && let Some((owner, method)) = split_method_symbol(name)
            && let Some(entry) = self.package.trait_entry(owner)
        {
            if !self.reaches(entry) {
                return Vec::new();
            }
            return self
                .lowered(entry)
                .and_then(|lowered| {
                    lowered
                        .traits
                        .iter()
                        .find(|declaration| declaration.name == owner)
                })
                .map_or_default(|declaration| {
                    declaration
                        .requirements
                        .iter()
                        .filter(|requirement| requirement.name == method)
                        .map(|requirement| requirement.arity)
                        .collect()
                });
        }
        self.package
            .overloads(name)
            .filter(|(entry, _)| self.reaches(*entry))
            .filter_map(|(entry, index)| {
                self.lowered(entry)?.functions.get(index)?.overload_member()
            })
            .filter(|(member, _)| *member == family)
            .map(|(_, arity)| arity)
            .collect()
    }

    /// Whether `arities`, one overload set's, are an overloaded name's
    /// that defines `arity`.
    fn overloaded(arities: &[usize], arity: usize) -> bool {
        arities.len() > 1 && arities.contains(&arity)
    }
}

impl OverloadLookup for PackageScope {
    fn function_is_overloaded(&self, name: &str, arity: usize) -> bool {
        Self::overloaded(&self.arities(OverloadFamily::Free(name)), arity)
    }

    fn is_function(&self, name: &str) -> bool {
        !self.arities(OverloadFamily::Free(name)).is_empty()
    }

    fn method_is_overloaded(&self, source_name: &str, arity: usize) -> bool {
        Self::overloaded(&self.arities(OverloadFamily::Method(source_name)), arity)
    }
}

/// A program's overload sets: its own, and the package it imports, whose
/// declarations answer a name the own sets miss.
///
/// An importer declares none of its package's names, so the two never
/// answer the same name.
#[derive(Debug, Clone, Default)]
pub struct ProgramOverloads {
    own: OverloadSets,
    package: Option<PackageScope>,
}

impl ProgramOverloads {
    /// The sets of a program importing `package`, before its own
    /// statements are scanned.
    pub fn importing(package: Option<PackageScope>) -> Self {
        Self {
            own: OverloadSets::default(),
            package,
        }
    }

    /// The imported package's reached struct declaration `name`
    /// ([`PackageScope::structure`]); `None` for a program importing no
    /// package, or a name the package does not declare.
    pub fn package_structure(&self, name: &str) -> Option<&StructDeclaration> {
        self.package.as_ref()?.structure(name)
    }

    /// The program's own sets.
    pub const fn own(&self) -> &OverloadSets {
        &self.own
    }

    /// Add the declarations of `program`, the program's own.
    pub fn scan_more(&mut self, program: &[Stmt]) {
        self.own.scan_more(program);
    }

    /// Record the own method `source_name`'s declarations by arity
    /// ([`OverloadSets::declare_method`]).
    pub fn declare_method(&mut self, source_name: &str, arities: Vec<usize>) {
        self.own.declare_method(source_name, arities);
    }
}

impl OverloadLookup for ProgramOverloads {
    fn function_is_overloaded(&self, name: &str, arity: usize) -> bool {
        self.own.function_is_overloaded(name, arity)
            || self
                .package
                .as_ref()
                .is_some_and(|package| package.function_is_overloaded(name, arity))
    }

    fn is_function(&self, name: &str) -> bool {
        self.own.is_function(name)
            || self
                .package
                .as_ref()
                .is_some_and(|package| package.is_function(name))
    }

    fn method_is_overloaded(&self, source_name: &str, arity: usize) -> bool {
        self.own.method_is_overloaded(source_name, arity)
            || self
                .package
                .as_ref()
                .is_some_and(|package| package.method_is_overloaded(source_name, arity))
    }
}

/// A program's module integer constants, each its declaration's one value:
/// its own, as its check folded them, and the package it imports, whose
/// declarations answer a name the own constants miss.
///
/// Every phase that spells a declaration's symbol reads a constant here.
#[derive(Debug, Clone, Default)]
pub struct ProgramConstants {
    own: HashMap<String, IntLiteral>,
    package: Option<PackageScope>,
}

impl ProgramConstants {
    /// The constants of a program importing `package`, before its own are
    /// folded.
    pub fn importing(package: Option<PackageScope>) -> Self {
        Self {
            own: HashMap::new(),
            package,
        }
    }

    /// Record the own constant `name`'s folded value.
    pub fn declare(&mut self, name: String, value: IntLiteral) {
        self.own.insert(name, value);
    }

    /// Withdraw the own constant `name`, whose annotation converts its
    /// folded literal to a value of another type (`comptime W: L = 4`).
    pub fn withdraw(&mut self, name: &str) {
        self.own.remove(name);
    }

    /// The own constant `name`'s value.
    pub fn own(&self, name: &str) -> Option<&IntLiteral> {
        self.own.get(name)
    }

    /// The value of constant `name`: the program's own, else the
    /// package's.
    pub fn get(&self, name: &str) -> Option<IntLiteral> {
        self.own
            .get(name)
            .cloned()
            .or_else(|| self.package.as_ref()?.constant(name))
    }
}
