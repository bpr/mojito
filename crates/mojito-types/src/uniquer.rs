//! The storage that keeps one node for each distinct type or parameter.
//!
//! MLIR's context uniques types and attributes, so two of them are equal when
//! they are one pointer. A [`Uniquer`] does the same: [`Unique::new`] gives
//! back the live node that holds the value, or makes that node.
//!
//! Two parameters may be equal and still show the reader different source (a
//! folded construction's call, a binder's spelling), as an upstream type and
//! its sugared form are. Each is a node of its own, and every node keeps the
//! canonical node of its class, as upstream's `!lit.struct` caches its
//! canonical type. `==` is upstream's `isEqualCanon`: it compares the
//! canonical nodes' addresses and never what they hold.
//!
//! A table's entries are weak. A process that compiles many programs keeps
//! the nodes something still holds and no others.

use std::cell::Cell;
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use hashbrown::HashTable;

/// What a [`Unique`] node holds. Two values are `==` when their nodes are of
/// one class, and hash alike then.
pub trait Interned: Eq + Hash + Sized + 'static {
    /// The one table that holds this kind of node.
    fn uniquer() -> &'static Uniquer<Self>;
}

/// A handle to the one node that holds a value.
pub struct Unique<T: Interned>(Arc<Node<T>>);

impl<T: Interned> Unique<T> {
    /// The node holding `value`.
    pub fn new(value: T) -> Self {
        T::uniquer().unique(value)
    }

    /// What the node holds.
    pub fn value(&self) -> &T {
        &self.0.value
    }

    /// The hash of what the node holds, equal for every node of one class.
    pub fn digest(&self) -> u64 {
        self.0.digest
    }

    /// The address of the node, which no other live node has.
    pub fn address(&self) -> usize {
        Arc::as_ptr(&self.0).addr()
    }

    /// The node every node of this one's class shares.
    fn canonical(&self) -> &Self {
        self.0.canonical.as_ref().unwrap_or(self)
    }
}

impl<T: Interned> Clone for Unique<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Interned> PartialEq for Unique<T> {
    fn eq(&self, other: &Self) -> bool {
        self.address() == other.address()
            || ((self.0.canonical.is_some() || other.0.canonical.is_some())
                && !comparing_nodes()
                && self.canonical().address() == other.canonical().address())
    }
}

impl<T: Interned> Eq for Unique<T> {}

impl<T: Interned> Hash for Unique<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.0.digest);
    }
}

/// The table of one kind of node, by digest.
pub struct Uniquer<T: Interned> {
    shards: [Mutex<Shard<T>>; SHARDS],
    created: AtomicU64,
    requested: AtomicU64,
}

impl<T: Interned> Uniquer<T> {
    pub const fn new() -> Self {
        Self {
            shards: [const { Mutex::new(HashTable::new()) }; SHARDS],
            created: AtomicU64::new(0),
            requested: AtomicU64::new(0),
        }
    }

    /// How many nodes the table has made.
    pub fn created(&self) -> u64 {
        self.created.load(Ordering::Relaxed)
    }

    /// How many times a value's node was already there.
    pub fn hits(&self) -> u64 {
        let created = self.created();
        self.requested
            .load(Ordering::Relaxed)
            .saturating_sub(created)
    }

    /// The node holding `value`: the one already there, or a new one.
    pub fn unique(&self, value: T) -> Unique<T> {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        let digest = hasher.finish();
        self.requested.fetch_add(1, Ordering::Relaxed);
        let mut shard = self.shard(digest);
        let live: Vec<Unique<T>> = shard
            .iter_hash(digest)
            .filter(|entry| entry.0 == digest)
            .filter_map(|entry| entry.1.upgrade().map(Unique))
            .collect();
        let found = live
            .iter()
            .find(|node| is_one_node(node.value(), &value))
            .cloned();
        let node = found.unwrap_or_else(|| {
            let node = Arc::new(Node {
                canonical: live
                    .iter()
                    .find(|node| *node.value() == value)
                    .map(|node| node.canonical().clone()),
                value,
                digest,
            });
            shard.insert_unique(digest, (digest, Arc::downgrade(&node)), |entry| entry.0);
            self.created.fetch_add(1, Ordering::Relaxed);
            Unique(node)
        });
        // Another thread may have let go of a node in `live`, whose last
        // handle locks the shard as it drops.
        drop(shard);
        node
    }

    /// Drop the entry of a node of `digest` that nothing holds any more.
    fn forget(&self, digest: u64) {
        let dead = |entry: &(u64, Weak<Node<T>>)| entry.0 == digest && entry.1.strong_count() == 0;
        if let Ok(entry) = self.shard(digest).find_entry(digest, dead) {
            entry.remove();
        }
    }

    /// The shard `digest` falls in, by bits its [`HashTable`] does not lead
    /// with.
    fn shard(&self, digest: u64) -> MutexGuard<'_, Shard<T>> {
        self.shards[(digest >> 32) as usize % SHARDS]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T: Interned> fmt::Debug for Uniquer<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Uniquer")
            .field("created", &self.created())
            .field("hits", &self.hits())
            .finish_non_exhaustive()
    }
}

/// Whether two values are one node's: equal, with every spelling below them
/// alike too, which `==` leaves out ([`comparing_nodes`]).
pub fn is_one_node<T: PartialEq>(left: &T, right: &T) -> bool {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            COMPARING_NODES.set(self.0);
        }
    }
    let _outer = Restore(COMPARING_NODES.replace(true));
    left == right
}

/// Whether the `==` in progress is an [`is_one_node`], which compares the
/// source spellings a value keeps.
pub fn comparing_nodes() -> bool {
    COMPARING_NODES.get()
}

/// How many locks a table is split over.
const SHARDS: usize = 64;

/// Each node's digest beside it.
type Shard<T> = HashTable<(u64, Weak<Node<T>>)>;

struct Node<T: Interned> {
    value: T,
    digest: u64,
    /// The canonical node of this one's class, when it is another.
    canonical: Option<Unique<T>>,
}

impl<T: Interned> Drop for Node<T> {
    fn drop(&mut self) {
        T::uniquer().forget(self.digest);
    }
}

thread_local! {
    static COMPARING_NODES: Cell<bool> = const { Cell::new(false) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value whose note equality leaves out.
    struct Noted(u32, &'static str);

    impl PartialEq for Noted {
        fn eq(&self, other: &Self) -> bool {
            self.0 == other.0 && (!comparing_nodes() || self.1 == other.1)
        }
    }

    impl Eq for Noted {}

    impl Hash for Noted {
        fn hash<H: Hasher>(&self, state: &mut H) {
            self.0.hash(state);
        }
    }

    impl Interned for Noted {
        fn uniquer() -> &'static Uniquer<Self> {
            static TABLE: Uniquer<Noted> = Uniquer::new();
            &TABLE
        }
    }

    fn entries() -> usize {
        Noted::uniquer()
            .shards
            .iter()
            .map(|shard| shard.lock().unwrap_or_else(PoisonError::into_inner).len())
            .sum()
    }

    /// The table's whole life in one test, since the tests of a binary share
    /// the table.
    #[test]
    fn a_table_keeps_one_live_node_per_spelling_and_one_canonical_node_per_class() {
        let plain = Unique::new(Noted(1, "a"));
        assert_eq!(plain.address(), Unique::new(Noted(1, "a")).address());
        let spelled = Unique::new(Noted(1, "b"));
        assert_ne!(plain.address(), spelled.address());
        assert!(plain == spelled);
        assert!(plain != Unique::new(Noted(2, "a")));
        assert_eq!(entries(), 2);

        // The class outlives the handle that founded it.
        drop(plain);
        let third = Unique::new(Noted(1, "c"));
        assert!(third == spelled);
        assert!(Unique::new(Noted(1, "a")) == third);
        drop((third, spelled));
        assert_eq!(entries(), 0);

        // Threads that build and drop one value at once agree on its node.
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for value in (0..200).cycle().take(20_000) {
                        let left = Unique::new(Noted(value, "a"));
                        let right = Unique::new(Noted(value, "a"));
                        assert_eq!(left.address(), right.address());
                    }
                });
            }
        });
        assert_eq!(entries(), 0);
    }
}
