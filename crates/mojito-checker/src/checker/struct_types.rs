//! A struct's compile-time members and typed fields, which record a demand
//! for the member, or for the fields, when read before they register.
//!
//! Upstream emits a struct's field layout with its type, and each `comptime`
//! member alone when a use first needs it (`Signatures.cpp`), whatever the
//! source order. A struct of the module has each declared member *pending*
//! from the moment its shell registers until that member does, and its
//! fields until they do; a read that misses a pending member records a
//! demand for it, and any read of pending fields one for the fields, so the
//! declaration item that read it can have it registered first and be typed
//! again ([`super::demand::DemandDriver`]).

use mojito_checked::ast_type::TableType;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// One of a struct's compile-time member tables, by member name. A lookup
/// missing a member the struct declares while it is pending records a
/// demand for that member. The demands sit behind a lock since an
/// installed package's tables are shared across threads.
pub(super) struct MemberMap<V> {
    entries: HashMap<String, V>,
    pending: HashSet<String>,
    demanded: Mutex<BTreeSet<String>>,
}

impl<V> MemberMap<V> {
    /// Member `name`'s entry, recording a demand when `name` is pending.
    pub(super) fn get(&self, name: &str) -> Option<&V> {
        let found = self.entries.get(name);
        if found.is_none() && self.pending.contains(name) {
            self.demanded_names().insert(name.to_string());
        }
        found
    }

    /// Whether member `name` has an entry, recording a demand when `name`
    /// is pending.
    pub(super) fn contains_key(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Whether member `name` has an entry, recording no demand.
    pub(super) fn registered(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    fn begin_pending(&mut self, names: &[String]) {
        self.pending.extend(names.iter().cloned());
    }

    fn settle(&mut self) {
        self.pending.clear();
        self.demanded_names().clear();
    }

    fn settle_member(&mut self, name: &str) {
        self.pending.remove(name);
        self.demanded_names().remove(name);
    }

    fn take_demands(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.demanded_names())
    }

    fn demanded_names(&self) -> std::sync::MutexGuard<'_, BTreeSet<String>> {
        self.demanded
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl<V> Default for MemberMap<V> {
    fn default() -> Self {
        Self::from(HashMap::new())
    }
}

impl<V> From<HashMap<String, V>> for MemberMap<V> {
    fn from(entries: HashMap<String, V>) -> Self {
        Self {
            entries,
            pending: HashSet::new(),
            demanded: Mutex::default(),
        }
    }
}

impl<V: Clone> Clone for MemberMap<V> {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            pending: self.pending.clone(),
            demanded: Mutex::new(self.demanded_names().clone()),
        }
    }
}

impl<V> Deref for MemberMap<V> {
    type Target = HashMap<String, V>;

    fn deref(&self) -> &HashMap<String, V> {
        &self.entries
    }
}

impl<V> DerefMut for MemberMap<V> {
    fn deref_mut(&mut self) -> &mut HashMap<String, V> {
        &mut self.entries
    }
}

impl<V: serde::Serialize> serde::Serialize for MemberMap<V> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        super::interface::sorted(&self.entries, serializer)
    }
}

impl<'de, V: serde::Deserialize<'de>> serde::Deserialize<'de> for MemberMap<V> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        HashMap::deserialize(deserializer).map(Self::from)
    }
}

/// A struct's typed fields, in declared order. Any read while they are
/// pending records a demand for them: an empty list read early would
/// answer for a struct whose fields have not registered.
#[derive(Default)]
pub(super) struct FieldList {
    fields: Vec<(String, TableType)>,
    pending: bool,
    demanded: AtomicBool,
}

impl FieldList {
    /// Replaces the fields, keeping the pending state.
    pub(super) fn replace(&mut self, fields: Vec<(String, TableType)>) {
        self.fields = fields;
    }

    /// The fields, recording no demand.
    pub(super) fn registered(&self) -> &[(String, TableType)] {
        &self.fields
    }

    /// Records a read of the fields before they register, as a demand
    /// for them, without reading them.
    pub(super) fn demand(&self) {
        if self.pending {
            self.demanded.store(true, Ordering::Relaxed);
        }
    }

    fn take_demand(&self) -> bool {
        self.demanded.swap(false, Ordering::Relaxed)
    }
}

impl From<Vec<(String, TableType)>> for FieldList {
    fn from(fields: Vec<(String, TableType)>) -> Self {
        Self {
            fields,
            ..Self::default()
        }
    }
}

impl Clone for FieldList {
    fn clone(&self) -> Self {
        Self {
            fields: self.fields.clone(),
            pending: self.pending,
            demanded: AtomicBool::new(self.demanded.load(Ordering::Relaxed)),
        }
    }
}

impl Deref for FieldList {
    type Target = Vec<(String, TableType)>;

    fn deref(&self) -> &Vec<(String, TableType)> {
        if self.pending {
            self.demanded.store(true, Ordering::Relaxed);
        }
        &self.fields
    }
}

impl DerefMut for FieldList {
    fn deref_mut(&mut self) -> &mut Vec<(String, TableType)> {
        &mut self.fields
    }
}

impl<'a> IntoIterator for &'a FieldList {
    type Item = &'a (String, TableType);
    type IntoIter = std::slice::Iter<'a, (String, TableType)>;

    fn into_iter(self) -> Self::IntoIter {
        self.deref().iter()
    }
}

impl serde::Serialize for FieldList {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.fields.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for FieldList {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::deserialize(deserializer).map(Self::from)
    }
}

impl super::StructInfo {
    /// Marks the struct's types pending: each declared member and, when it
    /// declares any, its fields.
    pub(super) fn begin_types_pending(&mut self) {
        let names = self.declared_member_names.clone();
        self.begin_members_pending(&names);
        self.fields.pending = !self.declared_field_names.is_empty();
    }

    /// Marks members `names` pending: a lookup that misses one records a
    /// demand for it ([`super::demand::Demand::Member`]).
    pub(super) fn begin_members_pending(&mut self, names: &[String]) {
        self.associated.begin_pending(names);
        self.associated_value_types.begin_pending(names);
        self.associated_spellings.begin_pending(names);
        self.associated_constraints.begin_pending(names);
        self.parameterized_associated.begin_pending(names);
    }

    /// Whether member `name` has registered: a value or a template, and no
    /// longer pending.
    pub(super) fn member_registered(&self, name: &str) -> bool {
        !self.associated.pending.contains(name)
            && (self.associated.registered(name) || self.parameterized_associated.registered(name))
    }

    /// Marks member `name` registered: no read of it records a demand any
    /// more.
    pub(super) fn settle_member(&mut self, name: &str) {
        self.associated.settle_member(name);
        self.associated_value_types.settle_member(name);
        self.associated_spellings.settle_member(name);
        self.associated_constraints.settle_member(name);
        self.parameterized_associated.settle_member(name);
    }

    /// Marks the fields registered: no read of them records a demand any
    /// more.
    pub(super) fn settle_fields(&mut self) {
        self.fields.pending = false;
        self.fields.demanded.store(false, Ordering::Relaxed);
    }

    /// Marks the struct's types registered: no read records a demand any
    /// more.
    pub(super) fn settle_types(&mut self) {
        self.associated.settle();
        self.associated_value_types.settle();
        self.associated_spellings.settle();
        self.associated_constraints.settle();
        self.parameterized_associated.settle();
        self.settle_fields();
    }

    /// The pending members a read missed since the last call.
    pub(super) fn take_member_demands(&self) -> BTreeSet<String> {
        let mut names = self.associated.take_demands();
        names.extend(self.associated_value_types.take_demands());
        names.extend(self.associated_spellings.take_demands());
        names.extend(self.associated_constraints.take_demands());
        names.extend(self.parameterized_associated.take_demands());
        names
    }

    /// Whether a read of the pending fields happened since the last call.
    pub(super) fn take_fields_demand(&self) -> bool {
        self.fields.take_demand()
    }
}
