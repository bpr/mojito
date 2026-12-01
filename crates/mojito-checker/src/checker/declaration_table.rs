//! The checker's declaration-keyed tables: the entries the check registers
//! from the program's own statements, over an imported package's, which a
//! lookup the own entries miss resolves from the package's declaration
//! records the first time one is asked for ([`InstalledInterfaces`]), as
//! upstream's importer resolves a package declaration on first lookup.
//!
//! Only the own entries are mutable: an installed declaration is the
//! package build's, and the check never changes one.

use super::interface::{DeclarationInterface, InstalledInterfaces, Table};
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A table of values keyed by a declaration's name, or by a key belonging
/// to one (an overload's signature-qualified name, a member's
/// `Owner.member`).
///
/// A key the program declares may be *pending* until its declaration
/// registers ([`Self::begin_pending`]): a lookup that misses it records a
/// demand ([`super::demand`]).
pub struct DeclarationTable<V: 'static> {
    own: HashMap<String, V>,
    pending: HashSet<String>,
    demanded: Mutex<BTreeSet<String>>,
    /// Entries the check synthesizes while it infers an expression, where
    /// it holds the table only shared: a function's inflated type
    /// ([`Self::synthesize`]). Append-only, so a borrow of one outlives
    /// later insertions.
    synthesized: elsa::FrozenMap<String, Box<V>>,
    installed: Option<InstalledRows<V>>,
}

impl<V: 'static> DeclarationTable<V> {
    /// Resolve the keys the own entries miss from `interfaces`' `table`,
    /// whose rows a record holds at `rows`.
    pub(super) fn attach(
        &mut self,
        interfaces: &InstalledInterfaces,
        table: Table,
        rows: fn(&DeclarationInterface) -> &[(String, V)],
    ) {
        self.installed = Some(InstalledRows {
            interfaces: interfaces.clone(),
            table,
            rows,
        });
    }

    /// The entry `key`, recording a demand when `key` is pending.
    pub fn get(&self, key: &str) -> Option<&V> {
        let found = self
            .own
            .get(key)
            .or_else(|| self.synthesized.get(key))
            .or_else(|| self.installed.as_ref()?.get(key).map(|(_, value)| value));
        if found.is_none() {
            self.demand(key);
        }
        found
    }

    /// Whether an entry holds `key`, recording a demand when `key` is
    /// pending.
    pub fn contains_key(&self, key: &str) -> bool {
        let found = self.registered(key);
        if !found {
            self.demand(key);
        }
        found
    }

    /// Whether an entry holds `key`, recording no demand: a registrar's own
    /// check, or a park asking whether a declaration has registered yet.
    pub(super) fn registered(&self, key: &str) -> bool {
        self.own.contains_key(key)
            || self.synthesized.get(key).is_some()
            || self
                .installed
                .as_ref()
                .is_some_and(|installed| installed.interfaces.has_key(installed.table, key))
    }

    /// Marks `keys` declared but not yet registered.
    pub(super) fn begin_pending(&mut self, keys: impl IntoIterator<Item = String>) {
        self.pending.extend(keys);
    }

    /// Whether `key` is declared but not yet registered.
    pub(super) fn is_pending(&self, key: &str) -> bool {
        self.pending.contains(key)
    }

    /// Whether some declared key has yet to register.
    pub(super) fn any_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Marks `key`'s declaration registered, or settled without an entry
    /// (a module constant whose value is no type).
    pub(super) fn settle(&mut self, key: &str) {
        self.pending.remove(key);
    }

    /// Ends the registration: no key is pending any more.
    pub(super) fn settle_all(&mut self) {
        self.pending.clear();
        self.demands().clear();
    }

    /// The pending keys looked up since the last call, in key order.
    pub(super) fn take_demands(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.demands())
    }

    /// The own entry `key`; an installed entry is never mutated.
    pub(super) fn get_mut(&mut self, key: &str) -> Option<&mut V> {
        self.own.get_mut(key)
    }

    pub(super) fn insert(&mut self, key: String, value: V) -> Option<V> {
        self.own.insert(key, value)
    }

    /// Remove the own entry `key`.
    pub(super) fn remove(&mut self, key: &str) -> Option<V> {
        self.own.remove(key)
    }

    /// Register `value` under `key` through a shared borrow, unless an
    /// entry already holds the key: a declaration the check synthesizes
    /// mid-inference, which no statement declares, so the own entries and
    /// an interface never carry it.
    pub(super) fn synthesize(&self, key: &str, value: impl FnOnce() -> V) {
        if !self.registered(key) {
            self.synthesized.insert(key.to_string(), Box::new(value()));
        }
    }

    /// The own entry `key`, for in-place registration.
    pub(super) fn entry(&mut self, key: String) -> Entry<'_, String, V> {
        self.own.entry(key)
    }

    /// Every key, the installed ones read from the package's directory
    /// without resolving a record.
    pub(super) fn keys(&self) -> impl Iterator<Item = &str> {
        self.own.keys().map(String::as_str).chain(
            self.installed
                .iter()
                .flat_map(|installed| installed.interfaces.keys(installed.table)),
        )
    }

    /// Every entry, which resolves every installed record holding one.
    pub(super) fn iter(&self) -> impl Iterator<Item = (&String, &V)> {
        self.own
            .iter()
            .chain(self.installed.iter().flat_map(|installed| {
                installed
                    .interfaces
                    .keys(installed.table)
                    .filter_map(|key| installed.get(key))
            }))
    }

    /// Every own entry, and each installed entry under a key `select`
    /// names, resolving only those keys' records.
    pub(super) fn iter_selected<'a, I>(
        &'a self,
        select: impl FnOnce(&'a InstalledInterfaces) -> I,
    ) -> impl Iterator<Item = (&'a String, &'a V)>
    where
        I: Iterator<Item = &'a str> + 'a,
    {
        let installed = self.installed.as_ref().map(|installed| {
            select(&installed.interfaces).filter_map(move |key| installed.get(key))
        });
        self.own.iter().chain(installed.into_iter().flatten())
    }

    /// Whether the table has no entry, decoding nothing.
    pub fn is_empty(&self) -> bool {
        self.keys().next().is_none()
    }

    /// The own entries: those registered from the program's own
    /// statements.
    pub(super) const fn own(&self) -> &HashMap<String, V> {
        &self.own
    }

    fn demand(&self, key: &str) {
        if self.pending.contains(key) {
            self.demands().insert(key.to_string());
        }
    }

    fn demands(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.demanded.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<V: 'static> Default for DeclarationTable<V> {
    fn default() -> Self {
        Self {
            own: HashMap::new(),
            pending: HashSet::new(),
            demanded: Mutex::new(BTreeSet::new()),
            synthesized: elsa::FrozenMap::new(),
            installed: None,
        }
    }
}

impl<V: 'static> Extend<(String, V)> for DeclarationTable<V> {
    fn extend<I: IntoIterator<Item = (String, V)>>(&mut self, entries: I) {
        self.own.extend(entries);
    }
}

impl<V: 'static> std::ops::Index<&str> for DeclarationTable<V> {
    type Output = V;

    fn index(&self, key: &str) -> &V {
        self.get(key)
            .unwrap_or_else(|| panic!("no declaration table entry `{key}`"))
    }
}

/// A set of declaration names, the installed ones answered from the
/// package's directory without resolving a record.
#[derive(Default)]
pub(super) struct DeclarationSet {
    own: HashSet<String>,
    installed: Option<(InstalledInterfaces, Table)>,
}

impl DeclarationSet {
    /// Answer the names the own set misses from `interfaces`' `table`.
    pub(super) fn attach(&mut self, interfaces: &InstalledInterfaces, table: Table) {
        self.installed = Some((interfaces.clone(), table));
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.own.contains(name)
            || self
                .installed
                .as_ref()
                .is_some_and(|(interfaces, table)| interfaces.has_key(*table, name))
    }

    pub(super) fn insert(&mut self, name: String) -> bool {
        self.own.insert(name)
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &str> {
        self.own.iter().map(String::as_str).chain(
            self.installed
                .iter()
                .flat_map(|(interfaces, table)| interfaces.keys(*table)),
        )
    }
}

impl Extend<String> for DeclarationSet {
    fn extend<I: IntoIterator<Item = String>>(&mut self, names: I) {
        self.own.extend(names);
    }
}

/// Where a table's installed rows are: the interfaces, the table's
/// directory keys, and the field of a record holding its rows.
struct InstalledRows<V: 'static> {
    interfaces: InstalledInterfaces,
    table: Table,
    rows: fn(&DeclarationInterface) -> &[(String, V)],
}

impl<V: 'static> InstalledRows<V> {
    /// The row `key`, resolving the record of the declaration it belongs to.
    fn get(&self, key: &str) -> Option<(&String, &V)> {
        let rows = (self.rows)(self.interfaces.declaration(self.table, key)?);
        rows.binary_search_by(|(name, _)| name.as_str().cmp(key))
            .ok()
            .map(|position| (&rows[position].0, &rows[position].1))
    }
}
