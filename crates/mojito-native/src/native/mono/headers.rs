//! The generators an elaboration clones, each by its header
//! ([`GeneratorHeader`]): the module's own, and an imported package's,
//! each read the first time the elaboration looks it up, and both looked up
//! by name or name prefix, as upstream's symbol table finds a callee's
//! overload set.

use mojito_dialect::header::GeneratorHeader;
use mojito_dialect::package::PackageBodies;
use mojito_symbol::symbol::{CallableCandidate, CallableLookup, OV_SEP};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::ops::Bound;

/// The header of every generator an elaboration may clone, by name: the
/// module's own, shadowing the package's.
pub(super) struct Headers<'a> {
    resident: BTreeMap<String, GeneratorHeader>,
    package: Option<&'a PackageBodies>,
    /// Each package generator's header, once read.
    imported: RefCell<HashMap<String, GeneratorHeader>>,
    /// Every package function a lookup found, by its row in package order,
    /// then how far its name extends its generator's: a `_REMOVED_ARG`
    /// clone a body's finish made shares its generator's row
    /// ([`PackageBodies::row`]) and follows it.
    reached: RefCell<BTreeMap<(usize, usize), String>>,
}

impl<'a> Headers<'a> {
    /// The headers of a module's generators, `resident`, with `package`'s
    /// behind them: a callee the module does not define is the package's.
    pub(super) fn new(
        resident: BTreeMap<String, GeneratorHeader>,
        package: Option<&'a PackageBodies>,
    ) -> Self {
        Self {
            resident,
            package,
            imported: RefCell::default(),
            reached: RefCell::default(),
        }
    }

    /// Every package function a lookup found, in package order: the bodies
    /// an artifact of the program carries beside its own.
    pub(super) fn imported(&self) -> Vec<String> {
        self.reached.borrow().values().cloned().collect()
    }

    /// The header of `name`'s generator.
    pub(super) fn get(&self, name: &str) -> Option<GeneratorHeader> {
        if let Some(header) = self.resident.get(name) {
            return Some(header.clone());
        }
        if !self.note(name) {
            return None;
        }
        if let Some(header) = self.imported.borrow().get(name) {
            return Some(header.clone());
        }
        let header = self.package?.header(name)?;
        self.imported
            .borrow_mut()
            .insert(name.to_string(), header.clone());
        Some(header)
    }

    pub(super) fn contains_key(&self, name: &str) -> bool {
        self.resident.contains_key(name) || self.note(name)
    }

    /// Every function whose name starts with `prefix`, by its name and
    /// runtime parameter count, the program's own first, decoding no
    /// package body and reaching none.
    pub(super) fn declared(&self, prefix: String) -> impl Iterator<Item = CallableCandidate<'_>> {
        let package = self
            .package
            .map(|package| package.functions_prefixed(&prefix))
            .into_iter()
            .flatten()
            .filter(|(name, _)| !self.resident.contains_key(*name))
            .map(|(name, n_params)| CallableCandidate { name, n_params });
        self.resident
            .range::<str, _>((Bound::Included(prefix.as_str()), Bound::Unbounded))
            .take_while(move |(name, _)| name.starts_with(prefix.as_str()))
            .map(|(name, header)| CallableCandidate {
                name,
                n_params: header.n_params,
            })
            .chain(package)
    }

    /// The function `base` itself, when there is one, then its
    /// `base$ov$…` overloads.
    pub(super) fn family(&self, base: &str) -> Vec<String> {
        self.contains_key(base)
            .then(|| base.to_string())
            .into_iter()
            .chain(
                self.overloads(base)
                    .map(|candidate| candidate.name.to_string()),
            )
            .collect()
    }
}

impl Headers<'_> {
    /// Record `name` as reached when it is a package function, answering
    /// whether it is one.
    fn note(&self, name: &str) -> bool {
        let Some(row) = self.package.and_then(|package| package.row(name)) else {
            return false;
        };
        let depth = name.len() - mojito_symbol::symbol::removed_argument_generator(name).len();
        self.reached
            .borrow_mut()
            .entry((row, depth))
            .or_insert_with(|| name.to_string());
        true
    }
}

impl CallableLookup for Headers<'_> {
    fn contains(&self, name: &str) -> bool {
        self.contains_key(name)
    }

    fn overloads(&self, base: &str) -> impl Iterator<Item = CallableCandidate<'_>> {
        self.declared(format!("{base}{OV_SEP}"))
            .inspect(|candidate| {
                if !self.resident.contains_key(candidate.name) {
                    self.note(candidate.name);
                }
            })
    }
}
