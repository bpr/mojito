//! A struct's compile-time members and typed fields, which record a demand
//! for the struct's types when read before they register.
//!
//! Upstream emits a struct's field layout with its type, and a `comptime`
//! member when a use first needs it (`Signatures.cpp`), whatever the source
//! order. A struct of the module has its types *pending* from the moment
//! its shell registers until its members and fields do, and a read that
//! misses a declared member, or reads the fields at all, records a demand,
//! so the declaration item that read it can have the struct's types
//! registered first and be typed again ([`super::demand::DemandDriver`]).

use mojito_types::types::Ty;
use std::collections::{HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, Ordering};

/// One of a struct's compile-time member tables, by member name. A lookup
/// missing a member the struct declares while its types are pending
/// records a demand. The flag is atomic since an installed package's
/// tables are shared across threads.
pub(super) struct MemberMap<V> {
    entries: HashMap<String, V>,
    pending: HashSet<String>,
    demanded: AtomicBool,
}

impl<V> MemberMap<V> {
    /// Member `name`'s entry, recording a demand when `name` is pending.
    pub(super) fn get(&self, name: &str) -> Option<&V> {
        let found = self.entries.get(name);
        if found.is_none() && self.pending.contains(name) {
            self.demanded.store(true, Ordering::Relaxed);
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

    /// Replaces the entries, keeping the pending names.
    pub(super) fn replace(&mut self, entries: HashMap<String, V>) {
        self.entries = entries;
    }

    /// The entries, recording no demand.
    pub(super) const fn entries(&self) -> &HashMap<String, V> {
        &self.entries
    }

    fn begin_pending(&mut self, names: &[String]) {
        self.pending.extend(names.iter().cloned());
    }

    fn settle(&mut self) {
        self.pending.clear();
        self.demanded.store(false, Ordering::Relaxed);
    }

    fn take_demand(&self) -> bool {
        self.demanded.swap(false, Ordering::Relaxed)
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
            demanded: AtomicBool::new(false),
        }
    }
}

impl<V: Clone> Clone for MemberMap<V> {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            pending: self.pending.clone(),
            demanded: AtomicBool::new(self.demanded.load(Ordering::Relaxed)),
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

/// A struct's typed fields, in declared order. Any read while the
/// struct's types are pending records a demand: an empty list read early
/// would answer for a struct whose fields have not registered.
#[derive(Default)]
pub(super) struct FieldList {
    fields: Vec<(String, Ty)>,
    pending: bool,
    demanded: AtomicBool,
}

impl FieldList {
    /// Replaces the fields, keeping the pending state.
    pub(super) fn replace(&mut self, fields: Vec<(String, Ty)>) {
        self.fields = fields;
    }

    /// The fields, recording no demand.
    pub(super) fn registered(&self) -> &[(String, Ty)] {
        &self.fields
    }

    /// Records a read of the fields before they register, as a demand
    /// for the struct's member types, without reading them.
    pub(super) fn demand(&self) {
        if self.pending {
            self.demanded.store(true, Ordering::Relaxed);
        }
    }

    fn take_demand(&self) -> bool {
        self.demanded.swap(false, Ordering::Relaxed)
    }
}

impl From<Vec<(String, Ty)>> for FieldList {
    fn from(fields: Vec<(String, Ty)>) -> Self {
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
    type Target = Vec<(String, Ty)>;

    fn deref(&self) -> &Vec<(String, Ty)> {
        if self.pending {
            self.demanded.store(true, Ordering::Relaxed);
        }
        &self.fields
    }
}

impl DerefMut for FieldList {
    fn deref_mut(&mut self) -> &mut Vec<(String, Ty)> {
        &mut self.fields
    }
}

impl<'a> IntoIterator for &'a FieldList {
    type Item = &'a (String, Ty);
    type IntoIter = std::slice::Iter<'a, (String, Ty)>;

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
    /// Marks the struct's types pending: its declared members and, when it
    /// declares any, its fields.
    pub(super) fn begin_types_pending(&mut self) {
        let names = self.declared_member_names.clone();
        self.associated.begin_pending(&names);
        self.associated_value_types.begin_pending(&names);
        self.associated_spellings.begin_pending(&names);
        self.associated_constraints.begin_pending(&names);
        self.parameterized_associated.begin_pending(&names);
        self.fields.pending = !self.declared_field_names.is_empty();
    }

    /// Marks the struct's types registered: no read records a demand any
    /// more.
    pub(super) fn settle_types(&mut self) {
        self.associated.settle();
        self.associated_value_types.settle();
        self.associated_spellings.settle();
        self.associated_constraints.settle();
        self.parameterized_associated.settle();
        self.fields.pending = false;
        self.fields.demanded.store(false, Ordering::Relaxed);
    }

    /// Whether a read missed the struct's pending types since the last
    /// call.
    pub(super) fn take_types_demand(&self) -> bool {
        [
            self.associated.take_demand(),
            self.associated_value_types.take_demand(),
            self.associated_spellings.take_demand(),
            self.associated_constraints.take_demand(),
            self.parameterized_associated.take_demand(),
            self.fields.take_demand(),
        ]
        .contains(&true)
    }

    /// The struct's registered types, which a failed registration on
    /// demand restores.
    pub(super) fn types_snapshot(&self) -> StructTypesSnapshot {
        StructTypesSnapshot {
            params: self.params.clone(),
            fields: self.fields.registered().to_vec(),
            field_origin_arguments: self.field_origin_arguments.clone(),
            associated: self.associated.entries().clone(),
            associated_value_types: self.associated_value_types.entries().clone(),
            associated_spellings: self.associated_spellings.entries().clone(),
            associated_constraints: self.associated_constraints.entries().clone(),
            parameterized_associated: self.parameterized_associated.entries().clone(),
            callable_conformance: self.callable_conformance.clone(),
        }
    }

    /// Restores the types `snapshot` recorded, keeping the pending state.
    pub(super) fn restore_types(&mut self, snapshot: StructTypesSnapshot) {
        self.params = snapshot.params;
        self.fields.replace(snapshot.fields);
        self.field_origin_arguments = snapshot.field_origin_arguments;
        self.associated.replace(snapshot.associated);
        self.associated_value_types
            .replace(snapshot.associated_value_types);
        self.associated_spellings
            .replace(snapshot.associated_spellings);
        self.associated_constraints
            .replace(snapshot.associated_constraints);
        self.parameterized_associated
            .replace(snapshot.parameterized_associated);
        self.callable_conformance = snapshot.callable_conformance;
    }
}

/// A struct's registered types ([`super::StructInfo::types_snapshot`]).
pub(super) struct StructTypesSnapshot {
    params: Vec<mojito_types::types::ParamDecl>,
    fields: Vec<(String, Ty)>,
    field_origin_arguments: HashMap<String, Vec<(u32, u32)>>,
    associated: HashMap<String, mojito_types::param_expr::ParamExpr>,
    associated_value_types: HashMap<String, Ty>,
    associated_spellings: HashMap<String, mojito_ast::ast::Expr>,
    associated_constraints: HashMap<String, Vec<mojito_types::types::GenericConstraint>>,
    parameterized_associated: HashMap<String, super::ParameterizedMember>,
    callable_conformance: Option<Ty>,
}
