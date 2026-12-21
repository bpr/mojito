//! The move/init lattice the ownership check carries per slot.
//!
//! Upstream's `CheckLifetimes` tracks each value's initialized and moved
//! parts, and this is that state over slot indices and key paths (`Own`,
//! `Key`, `Node`), with nothing of the IR it is read from beyond
//! `place_path`. The dialects' check (`mojito-dialect`'s
//! `check_lifetimes`) reads it.

use std::collections::BTreeMap;

use mojito_types::types::{Ty, TyKind, copy_is_identity};

use crate::place::{MirPlace, Proj};
use crate::slots::{CALL_RESULT_SLOT, binding_slot_spelling};

/// A place's move/init state. A three-point lattice ordered by how "moved" a
/// place might be; the merge of disagreeing paths is `MaybeMoved`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Own {
    /// Initialized and not transferred — safe to use.
    Owned,
    /// Transferred (`^`) on every path to here — using it is a use-after-move.
    Moved,
    /// Transferred on some paths but not others — using it is a conditional move.
    MaybeMoved,
}

/// The dataflow join (least upper bound): equal states are preserved; any
/// disagreement between `Owned` and `Moved`, or anything involving `MaybeMoved`,
/// becomes `MaybeMoved`.
pub const fn join(a: Own, b: Own) -> Own {
    match (a, b) {
        (Own::Owned, Own::Owned) => Own::Owned,
        (Own::Moved, Own::Moved) => Own::Moved,
        _ => Own::MaybeMoved,
    }
}

/// A total order on the lattice: `Moved(2) > MaybeMoved(1) > Owned(0)`.
pub const fn severity(o: Own) -> u8 {
    match o {
        Own::Owned => 0,
        Own::MaybeMoved => 1,
        Own::Moved => 2,
    }
}

// --- Place-tree ownership lattice (field-sensitive partial moves) -----------

/// One projection step in a place path.
///
/// Dynamic indices collapse to a wildcard (`Index`) and overlap every constant index. Constant indices exist only for
/// compiler-private heterogeneous Tuple storage, where they let independently
/// owned elements retain distinct move state.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Key {
    Field(String),
    Index,
    ConstIndex(usize),
    /// A variant payload, by its known alternative; `None` is a template's
    /// symbolic alternative, which may fold to any position.
    Variant(Option<usize>),
    /// A template's field at a symbolic index ([`Proj::FieldAt`]), which
    /// may fold to any field.
    FieldAt,
}

pub fn keys_overlap(left: &Key, right: &Key) -> bool {
    left == right
        || matches!(
            (left, right),
            (Key::Index, Key::ConstIndex(_))
                | (Key::ConstIndex(_), Key::Index)
                | (Key::Variant(None), Key::Variant(_))
                | (Key::Variant(_), Key::Variant(None))
                | (Key::FieldAt, Key::Field(_))
                | (Key::Field(_), Key::FieldAt)
        )
}

/// Map a MIR place's projection chain to a path of lattice keys.
pub fn place_path(place: &MirPlace) -> Vec<Key> {
    place
        .proj
        .iter()
        .filter_map(|p| match p {
            Proj::Field(f) => Some(Key::Field(f.clone())),
            Proj::Index(_) => Some(Key::Index),
            Proj::ConstIndex(index) => Some(Key::ConstIndex(*index)),
            Proj::Variant(index) => Some(Key::Variant(index.known())),
            Proj::FieldAt(_) => Some(Key::FieldAt),
            Proj::Rebind => None,
        })
        .collect()
}

/// A human-readable place name (`p`, `p.a`, `p.items[…]`) for diagnostics.
///
/// A binding's slot is named by the binding's source spelling. A slot holding
/// an expression's temporary (a call result, a materialized register value)
/// is named as upstream names it, `(expression temporary)`.
pub fn place_display(root: &str, path: &[Key]) -> String {
    let mut s = if root.starts_with(CALL_RESULT_SLOT)
        || root.starts_with(crate::slots::MATERIALIZED_SLOT)
    {
        "(expression temporary)".to_string()
    } else {
        binding_slot_spelling(root).to_string()
    };
    for k in path {
        match k {
            Key::Field(f) => {
                s.push('.');
                s.push_str(f);
            }
            Key::Index => s.push_str("[…]"),
            Key::ConstIndex(index) => {
                s.push('[');
                s.push_str(&index.to_string());
                s.push(']');
            }
            Key::Variant(index) => {
                s.push_str("[alternative#");
                s.push_str(&index.map_or_else(|| "?".to_string(), |index| index.to_string()));
                s.push(']');
            }
            Key::FieldAt => s.push_str(".<field#?>"),
        }
    }
    s
}

/// The move/init state of a place *and everything under it*, as a tree.
///
/// `base` is the state of this node's own value and of any child not present in
/// `children`; `children` refine specific sub-places (fields / the wildcard
/// index). A partial move is `base = Owned` with a `Moved` child. Invariant: a
/// `base == Moved` node has no children (moving the whole clears sub-state); a
/// control-flow join may produce `base == MaybeMoved` with children.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Node {
    base: Own,
    children: BTreeMap<Key, Self>,
}

impl Node {
    pub const fn owned() -> Self {
        Self {
            base: Own::Owned,
            children: BTreeMap::new(),
        }
    }

    /// An uninitialized place: one not yet defined, or wholly moved out.
    pub const fn moved() -> Self {
        Self {
            base: Own::Moved,
            children: BTreeMap::new(),
        }
    }

    /// A value whose storage exists but whose named fields are all
    /// uninitialized, as an initializer's `out self` receiver enters its body.
    pub fn with_uninitialized_fields(fields: impl IntoIterator<Item = String>) -> Self {
        Self {
            base: Own::Owned,
            children: fields
                .into_iter()
                .map(|field| (Key::Field(field), Self::moved()))
                .collect(),
        }
    }

    /// Severity of *reading the whole subtree* at this node, paired with the
    /// relative path of the worst offender (for a precise diagnostic): the worst
    /// of its own base (path `[]`) and every descendant's whole severity — a
    /// moved child taints a whole read of the parent, and is named as the blame.
    pub fn whole(&self) -> (Own, Vec<Key>) {
        let mut worst = (self.base, Vec::new());
        for (k, c) in &self.children {
            let (sev, sub) = c.whole();
            if severity(sev) > severity(worst.0) {
                let mut full = vec![k.clone()];
                full.extend(sub);
                worst = (sev, full);
            }
        }
        worst
    }

    /// The state of *reading* the place reached by `path` (its whole subtree),
    /// combined with any moved ancestor passed through along the way. Returns the
    /// severity and the blamed sub-path: a moved *ancestor* blames the ancestor,
    /// a moved *descendant* of a whole read blames the descendant.
    pub fn read(&self, path: &[Key]) -> (Own, Vec<Key>) {
        match path.split_first() {
            None => self.whole(),
            // A moved ancestor on the way down blames the ancestor itself.
            Some(_) if self.base != Own::Owned => (self.base, Vec::new()),
            Some((key, rest)) => {
                let mut worst = (Own::Owned, Vec::new());
                for (candidate, child) in self
                    .children
                    .iter()
                    .filter(|(candidate, _)| keys_overlap(key, candidate))
                {
                    let (sev, subpath) = child.read(rest);
                    if severity(sev) > severity(worst.0) {
                        let mut full = vec![candidate.clone()];
                        full.extend(subpath);
                        worst = (sev, full);
                    }
                }
                worst
            }
        }
    }

    /// The base state of the *node itself* reached by `path` — only ancestor
    /// bases matter, not sibling/descendant moves. Used to check a field write,
    /// whose parent must merely be initialized (not wholly moved), so writing
    /// `p.a` is legal even when the sibling `p.b` has been moved out. Blames the
    /// nearest moved ancestor.
    pub fn base_at(&self, path: &[Key]) -> (Own, Vec<Key>) {
        match path.split_first() {
            None => (self.base, Vec::new()),
            Some((_, _)) if self.base != Own::Owned => (self.base, Vec::new()),
            Some((key, rest)) => {
                let mut worst = (Own::Owned, Vec::new());
                for (candidate, child) in self
                    .children
                    .iter()
                    .filter(|(candidate, _)| keys_overlap(key, candidate))
                {
                    let (sev, subpath) = child.base_at(rest);
                    if severity(sev) > severity(worst.0) {
                        let mut full = vec![candidate.clone()];
                        full.extend(subpath);
                        worst = (sev, full);
                    }
                }
                worst
            }
        }
    }

    /// The first field-only sub-place below this node whose value is moved
    /// (or maybe moved) while the node's own value is not: the hole that a
    /// whole destruction or redefinition of this value would trip over.
    /// Sub-places below an index, alternative, or payload key are
    /// compiler-private storage and are not holes.
    pub fn field_hole(&self) -> Option<Vec<Key>> {
        self.moved_below(self.base, None)
    }

    /// The first hole below one of this node's direct fields: what a whole
    /// destruction of a `deinit` parameter trips over, whose direct fields
    /// are independent values each destroyed on its own.
    pub fn direct_field_hole(&self) -> Option<Vec<Key>> {
        self.children.iter().find_map(|(key, child)| {
            child.field_hole().map(|sub| {
                let mut full = vec![key.clone()];
                full.extend(sub);
                full
            })
        })
    }

    /// A moved field-only sub-place disjoint from the place at `path`: at
    /// every node along the path, a field child off the path that is more
    /// moved than that node. `skip_root` leaves the node itself out, for a
    /// `deinit` receiver whose direct fields are independent values.
    pub fn disjoint_moved(&self, path: &[Key], skip_root: bool) -> Option<Vec<Key>> {
        let (next, rest) = path.split_first()?;
        if !skip_root && let Some(hole) = self.moved_below(self.base, Some(next)) {
            return Some(hole);
        }
        let child = self.children.get(next)?;
        child.disjoint_moved(rest, false).map(|sub| {
            let mut full = vec![next.clone()];
            full.extend(sub);
            full
        })
    }

    /// Mark the place at `path` as wholly moved (clearing its sub-state).
    pub fn do_move(&mut self, path: &[Key]) {
        match path.split_first() {
            None => {
                *self = Self {
                    base: Own::Moved,
                    children: BTreeMap::new(),
                }
            }
            Some((k, rest)) => {
                let base = self.base;
                self.children
                    .entry(k.clone())
                    .or_insert_with(|| Self {
                        base,
                        children: BTreeMap::new(),
                    })
                    .do_move(rest);
            }
        }
    }

    /// Re-initialize the place at `path` to `Owned` (a def / field store).
    pub fn do_def(&mut self, path: &[Key]) {
        match path.split_first() {
            None => *self = Self::owned(),
            Some((k, rest)) => {
                // Reinitializing a field of a wholly-moved value is itself invalid
                // (caught as a write through a moved parent); don't corrupt state.
                if self.base == Own::Moved {
                    return;
                }
                let base = self.base;
                self.children
                    .entry(k.clone())
                    .or_insert_with(|| Self {
                        base,
                        children: BTreeMap::new(),
                    })
                    .do_def(rest);
            }
        }
    }

    /// The first field child (other than one overlapping `skip`) moved beyond
    /// `base`, or such a hole deeper under an intact field child.
    fn moved_below(&self, base: Own, skip: Option<&Key>) -> Option<Vec<Key>> {
        self.children
            .iter()
            .filter(|(key, _)| {
                matches!(key, Key::Field(_)) && !skip.is_some_and(|skip| keys_overlap(key, skip))
            })
            .find_map(|(key, child)| {
                let sub = if severity(child.base) > severity(base) {
                    Vec::new()
                } else {
                    child.moved_below(child.base, None)?
                };
                let mut full = vec![key.clone()];
                full.extend(sub);
                Some(full)
            })
    }
}

/// Join two place-trees at a control-flow merge (a per-node dataflow lub). A key
/// present on only one side inherits that side's `base` for the missing child.
pub fn join_node(a: &Node, b: &Node) -> Node {
    let base = join(a.base, b.base);
    let mut children = BTreeMap::new();
    let mut keys: Vec<&Key> = a.children.keys().chain(b.children.keys()).collect();
    keys.sort_unstable();
    keys.dedup();
    for k in keys {
        let ca = a.children.get(k).cloned().unwrap_or(Node {
            base: a.base,
            children: BTreeMap::new(),
        });
        let cb = b.children.get(k).cloned().unwrap_or(Node {
            base: b.base,
            children: BTreeMap::new(),
        });
        children.insert(k.clone(), join_node(&ca, &cb));
    }
    Node { base, children }
}

/// Join two per-variable place-tree states (control-flow merge).
pub fn join_states(a: &[Node], b: &[Node]) -> Vec<Node> {
    a.iter().zip(b).map(|(x, y)| join_node(x, y)).collect()
}

/// Whether destroying a field of this type can do observable work (run a
/// destructor, release storage). Scalars, pointers, and references die
/// silently, so they need no instruction.
pub fn field_needs_drop(ty: &Ty) -> bool {
    may_alias_owned_storage(ty) || ty.is_runtime_function()
}

/// Whether a shallowly read value of this type can alias heap storage owned by
/// its source place.
///
/// That is an aggregate whose fields may hold owning pointers (the
/// self-hosted `String`/`List`/`Error` shape), or any binder, a requirement's
/// abstract `Self` among them. Scalars, compile-time values, and a struct
/// whose copy is its operand (a numeric literal) own their bits; a bare
/// `Pointer` read aliases by design (the `unsafe_*` vocabulary makes its
/// lifetime the user's obligation).
pub fn may_alias_owned_storage(ty: &Ty) -> bool {
    (ty.is_non_simd_struct() && !copy_is_identity(ty.kind()))
        || matches!(
            ty.kind(),
            TyKind::Tuple(_)
                | TyKind::RuntimePack(_)
                | TyKind::Variant(_)
                | TyKind::ComptimeList(_)
                | TyKind::Param { .. }
                | TyKind::Assoc { .. }
                | TyKind::SelfType
        )
}

/// Whether a value of this type owns storage that destruction must release.
///
/// That is an aggregate (a struct with a destructor or owning fields, the
/// built-in tuple/pack storage, a variant, or a still-abstract parameter
/// type). A struct whose copy is its operand (a numeric literal, upstream's
/// `TrivialRegisterPassable` `IntLiteral[v]`/`FloatLiteral[v]`) owns none.
/// Kept textually aligned with the drop analysis'
/// `may_alias_owned_storage`, which drop elaboration refines by
/// `MirDeclarations::copy_is_identity`.
#[must_use]
pub fn owns_droppable_storage(ty: &Ty) -> bool {
    (ty.is_non_simd_struct() && !copy_is_identity(ty.kind()))
        || matches!(
            ty.kind(),
            TyKind::Tuple(_)
                | TyKind::RuntimePack(_)
                | TyKind::Variant(_)
                | TyKind::ComptimeList(_)
                | TyKind::Param { .. }
                | TyKind::Assoc { .. }
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ownership_tracks_constant_tuple_elements_independently() {
        let mut state = Node::owned();
        state.do_move(&[Key::ConstIndex(0)]);
        assert_eq!(state.read(&[Key::ConstIndex(0)]).0, Own::Moved);
        assert_eq!(state.read(&[Key::ConstIndex(1)]).0, Own::Owned);
        assert_eq!(state.read(&[Key::Index]).0, Own::Moved);
    }
}
