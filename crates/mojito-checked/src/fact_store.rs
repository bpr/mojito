//! Fact stores that undo writes.
//!
//! Between `open_probe` and `roll_back` every write journals what it
//! overwrote, and rolling back restores it, so a speculative check (an
//! overload candidate) leaves no fact behind. Probes nest: a mark is a
//! position, and rolling back pops only what was written after it. A check
//! that succeeded keeps its writes instead (`keep_probed`). A list that
//! only grows needs no journal: its mark is its length. Reads go
//! through `Deref` to the inner collection; every writer is a method here,
//! so nothing escapes the journal.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::ops::Deref;

/// A store's journal position when a probe opened.
#[derive(Debug, Clone, Copy)]
pub struct ProbeMark {
    undo: usize,
}

/// A `HashMap` whose writes a probe undoes.
#[derive(Debug, Clone)]
pub struct FactMap<K, V> {
    map: HashMap<K, V>,
    /// Each probed write's key and the value it displaced, oldest first.
    undo: Vec<(K, Option<V>)>,
    probes: u32,
}

impl<K, V> Default for FactMap<K, V> {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
            undo: Vec::new(),
            probes: 0,
        }
    }
}

impl<K, V> Deref for FactMap<K, V> {
    type Target = HashMap<K, V>;

    fn deref(&self) -> &HashMap<K, V> {
        &self.map
    }
}

impl<K, V> FactMap<K, V> {
    pub fn into_inner(self) -> HashMap<K, V> {
        self.map
    }

    /// The map itself, outside any probe.
    pub fn settled_mut(&mut self) -> &mut HashMap<K, V> {
        debug_assert_eq!(self.probes, 0, "a probe is open");
        &mut self.map
    }
}

impl<K: Eq + Hash + Clone, V: Clone> FactMap<K, V> {
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if self.probes == 0 {
            return self.map.insert(key, value);
        }
        let previous = self.map.insert(key.clone(), value);
        self.undo.push((key, previous.clone()));
        previous
    }

    pub fn entry(&mut self, key: K) -> std::collections::hash_map::Entry<'_, K, V> {
        self.journal(&key);
        self.map.entry(key)
    }

    /// A value handed out for mutation counts as written.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        if !self.map.contains_key(key) {
            return None;
        }
        self.journal(key);
        self.map.get_mut(key)
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        let removed = self.map.remove(key);
        if self.probes > 0
            && let Some(value) = &removed
        {
            self.undo.push((key.clone(), Some(value.clone())));
        }
        removed
    }

    pub fn extend(&mut self, entries: impl IntoIterator<Item = (K, V)>) {
        for (key, value) in entries {
            self.insert(key, value);
        }
    }

    /// Under a probe every entry is journaled first, since `keep` may
    /// mutate the entries it keeps.
    pub fn retain(&mut self, keep: impl FnMut(&K, &mut V) -> bool) {
        if self.probes > 0 {
            self.undo.extend(
                self.map
                    .iter()
                    .map(|(key, value)| (key.clone(), Some(value.clone()))),
            );
        }
        self.map.retain(keep);
    }

    pub fn clear(&mut self) {
        if self.probes > 0 {
            self.undo
                .extend(self.map.drain().map(|(key, value)| (key, Some(value))));
        } else {
            self.map.clear();
        }
    }

    /// Start journaling writes; `roll_back(mark)` undoes them.
    pub const fn open_probe(&mut self) -> ProbeMark {
        self.probes += 1;
        ProbeMark {
            undo: self.undo.len(),
        }
    }

    /// Undo every write since `mark` was opened, newest first.
    pub fn roll_back(&mut self, mark: ProbeMark) {
        for (key, previous) in self.undo.drain(mark.undo..).rev() {
            match previous {
                Some(value) => self.map.insert(key, value),
                None => self.map.remove(&key),
            };
        }
        self.probes -= 1;
    }

    /// End the innermost probe, keeping its writes: a probe around it still
    /// undoes them.
    pub fn keep_probed(&mut self) {
        self.probes -= 1;
        if self.probes == 0 {
            self.undo.clear();
        }
    }

    fn journal(&mut self, key: &K) {
        if self.probes > 0 {
            self.undo.push((key.clone(), self.map.get(key).cloned()));
        }
    }
}

/// A `HashSet` whose changes a probe undoes.
#[derive(Debug, Clone)]
pub struct FactSet<K> {
    set: HashSet<K>,
    /// Each probed change's key and whether it was present before.
    undo: Vec<(K, bool)>,
    probes: u32,
}

impl<K> Default for FactSet<K> {
    fn default() -> Self {
        Self {
            set: HashSet::new(),
            undo: Vec::new(),
            probes: 0,
        }
    }
}

impl<K> Deref for FactSet<K> {
    type Target = HashSet<K>;

    fn deref(&self) -> &HashSet<K> {
        &self.set
    }
}

impl<K: Eq + Hash + Clone> FactSet<K> {
    pub fn insert(&mut self, key: K) -> bool {
        if self.probes == 0 {
            return self.set.insert(key);
        }
        let added = self.set.insert(key.clone());
        if added {
            self.undo.push((key, false));
        }
        added
    }

    pub fn remove(&mut self, key: &K) -> bool {
        let removed = self.set.remove(key);
        if removed && self.probes > 0 {
            self.undo.push((key.clone(), true));
        }
        removed
    }

    pub fn extend(&mut self, keys: impl IntoIterator<Item = K>) {
        for key in keys {
            self.insert(key);
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&K) -> bool) {
        if self.probes > 0 {
            self.undo
                .extend(self.set.extract_if(|key| !keep(key)).map(|key| (key, true)));
        } else {
            self.set.retain(keep);
        }
    }

    pub fn clear(&mut self) {
        if self.probes > 0 {
            self.undo.extend(self.set.drain().map(|key| (key, true)));
        } else {
            self.set.clear();
        }
    }

    /// Start journaling changes; `roll_back(mark)` undoes them.
    pub const fn open_probe(&mut self) -> ProbeMark {
        self.probes += 1;
        ProbeMark {
            undo: self.undo.len(),
        }
    }

    /// Undo every change since `mark` was opened.
    pub fn roll_back(&mut self, mark: ProbeMark) {
        for (key, present) in self.undo.drain(mark.undo..).rev() {
            if present {
                self.set.insert(key);
            } else {
                self.set.remove(&key);
            }
        }
        self.probes -= 1;
    }

    /// End the innermost probe, keeping its writes: a probe around it still
    /// undoes them.
    pub fn keep_probed(&mut self) {
        self.probes -= 1;
        if self.probes == 0 {
            self.undo.clear();
        }
    }

    pub fn into_inner(self) -> HashSet<K> {
        self.set
    }
}

/// A list a probe cuts back to what it held.
#[derive(Debug, Clone)]
pub struct FactLog<T> {
    entries: Vec<T>,
}

impl<T> Default for FactLog<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<T> Deref for FactLog<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.entries
    }
}

impl<T> FactLog<T> {
    pub fn push(&mut self, entry: T) {
        self.entries.push(entry);
    }

    /// Drop the entries `keep` refuses, which a probe does not restore: one
    /// open now must have opened before they were written.
    pub fn retain(&mut self, keep: impl FnMut(&T) -> bool) {
        self.entries.retain(keep);
    }

    pub const fn open_probe(&self) -> ProbeMark {
        ProbeMark {
            undo: self.entries.len(),
        }
    }

    /// Drop every entry written since `mark` was opened.
    pub fn roll_back(&mut self, mark: ProbeMark) {
        self.entries.truncate(mark.undo);
    }

    /// End the innermost probe, keeping its entries: a probe around it still
    /// drops them.
    pub const fn keep_probed(&self) {}
}
