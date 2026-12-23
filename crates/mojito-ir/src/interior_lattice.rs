//! The interior-origin state the lifetime scan carries beside each slot's
//! move/init tree, and the rules that stale and check it.
//!
//! Upstream's `TrackedAndInteriorLiveness` carries, beside each tracked
//! value's liveness, the invalidations of the interior origins its
//! variables hold. Here a reference slot carries the generations its
//! `loans.establish` markers installed ([`InteriorState`]), each naming
//! the interior origins it designates ([`InteriorGeneration`]); a
//! container mutation, a move of the origin's root, or its destruction
//! stales the generations it reaches, and a use through a stale one is
//! rejected. References are slot indices, generations are marker
//! registers, and spans are source spans, with nothing of the IR they are
//! read from. The dialects' check (`mojito-dialect`'s `check_lifetimes`)
//! reads them.

use std::collections::{BTreeMap, BTreeSet};

use mojito_common::error::OwnershipError;
use mojito_common::token::SourceSpan;
use mojito_types::origin::OriginSeg;

use crate::place::MirInteriorOrigin;
use crate::slots::{ARG_LOAN_SLOT, CALL_REF_SLOT, CALL_RESULT_SLOT};
use mojito_hir::hir::VarId;

/// One `loans.establish` generation holding a reference into
/// container-owned storage.
///
/// Its marker register is its stable identity; a reference slot can name
/// several possible markers after a join.
#[derive(Clone, Debug)]
pub struct InteriorGeneration {
    origins: Vec<MirInteriorOrigin>,
}

impl InteriorGeneration {
    /// The generation designating `origins`, sorted and deduplicated;
    /// `None` when there are none.
    pub fn of(origins: impl IntoIterator<Item = MirInteriorOrigin>) -> Option<Self> {
        let mut origins: Vec<_> = origins.into_iter().collect();
        origins.sort();
        origins.dedup();
        (!origins.is_empty()).then_some(Self { origins })
    }
}

/// Every interior generation of one body, by its marker register.
pub type InteriorGenerations = BTreeMap<u32, InteriorGeneration>;

/// Forward may-state for interior origins.
///
/// `active[reference]` is the set of generations the reference slot may
/// carry on paths reaching this point. Invalidations are retained only
/// while their generation remains carried; this preserves path correlation when one branch refreshes a
/// reference after invalidating it and another branch keeps the old,
/// still-valid one. Mojo interior origins are invalidation generations,
/// not exclusive loans: ordinary reads and element writes may coexist with
/// references into a container, while a structural mutation makes every
/// matching old generation stale. A store replaces the generations its
/// destination carries, as upstream's `TrackedAndInteriorLiveness` tracks
/// the value a variable holds: a view reassigned after its container grew
/// carries only the fresh generation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InteriorState {
    active: BTreeMap<VarId, BTreeSet<u32>>,
    invalidated: BTreeMap<u32, InteriorInvalidation>,
}

impl InteriorState {
    /// `reference` now holds the generation `marker` alone, or none when
    /// `marker` designates no interior origin.
    pub fn establish(&mut self, reference: VarId, marker: u32, generations: &InteriorGenerations) {
        self.end(reference);
        if generations.contains_key(&marker) {
            self.active.insert(reference, BTreeSet::from([marker]));
        }
    }

    /// `reference`'s value ends: it carries no generation, and the
    /// invalidations of those no slot carries any more are forgotten.
    pub fn end(&mut self, reference: VarId) {
        let released = self.active.remove(&reference).unwrap_or_default();
        for generation in released {
            if !self.carries(generation) {
                self.invalidated.remove(&generation);
            }
        }
    }

    /// The storage of `root` was moved away or destroyed: every carried
    /// generation whose origin roots at it is stale, and a use through it
    /// is a use of the uninitialized root. `at` is the move's span.
    pub fn invalidate_rooted_at(
        &mut self,
        root: VarId,
        generations: &InteriorGenerations,
        at: impl Fn() -> SourceSpan,
    ) {
        let rooted: Vec<_> = self
            .active
            .values()
            .flatten()
            .filter(|generation| !self.invalidated.contains_key(generation))
            .filter_map(|generation| {
                let origin = generations
                    .get(generation)?
                    .origins
                    .iter()
                    .find(|origin| origin.root == root)?;
                Some((*generation, origin.clone()))
            })
            .collect();
        for (generation, origin) in rooted {
            self.invalidated
                .entry(generation)
                .or_insert_with(|| InteriorInvalidation {
                    at: at(),
                    origin,
                    root_moved: true,
                });
        }
    }

    /// A mutation of `base` stales every carried generation one of whose
    /// origins it invalidates ([`interior_origin_invalidated_by`]), at
    /// `at`. A mutation through the slot `except` preserves that slot's own
    /// generation, unless it is a subtree generation, which a write
    /// anywhere below its base stales, its own included.
    pub fn invalidate(
        &mut self,
        (base, include_base_generation): (&MirInteriorOrigin, bool),
        except: Option<VarId>,
        at: &SourceSpan,
        generations: &InteriorGenerations,
    ) {
        let mut invalidated = Vec::new();
        for (reference, active) in &self.active {
            let excepted = Some(*reference) == except;
            for marker in active {
                let Some(generation) = generations.get(marker) else {
                    continue;
                };
                let Some(origin) = generation.origins.iter().find(|origin| {
                    if excepted && !matches!(origin.path.last(), Some(OriginSeg::Subtree)) {
                        return false;
                    }
                    interior_origin_invalidated_by(origin, base, include_base_generation)
                }) else {
                    continue;
                };
                invalidated.push((*marker, stale_interior(origin, base)));
            }
        }
        for (marker, origin) in invalidated {
            self.invalidated
                .entry(marker)
                .or_insert_with(|| InteriorInvalidation {
                    at: at.clone(),
                    origin,
                    root_moved: false,
                });
        }
    }

    /// Check one op's uses, each a reference slot read with what `span`
    /// reads its span from, against this state: the first through a stale
    /// generation is an error. A slot is named by `name`; a call operand's
    /// hidden handle or temporary slot is named by its origin, as the pin
    /// names it.
    ///
    /// # Errors
    ///
    /// A use of an uninitialized root through a generation its move or
    /// destruction staled, or a use of an invalidated interior reference.
    pub fn check_uses<M>(
        &self,
        uses: &[(VarId, M)],
        span: impl Fn(&M) -> SourceSpan,
        name: impl Fn(VarId) -> String,
    ) -> Result<(), OwnershipError> {
        for (reference, at) in uses {
            let Some(invalidation) = self.active.get(reference).and_then(|active| {
                active
                    .iter()
                    .find_map(|generation| self.invalidated.get(generation))
            }) else {
                continue;
            };
            if invalidation.root_moved {
                return Err(OwnershipError::UseAfterMove {
                    var: name(invalidation.origin.root),
                    span: span(at),
                });
            }
            let origin =
                interior_origin_display(&name(invalidation.origin.root), &invalidation.origin);
            let reference = name(*reference);
            let hidden = [CALL_REF_SLOT, CALL_RESULT_SLOT, ARG_LOAN_SLOT]
                .iter()
                .any(|prefix| reference.starts_with(prefix));
            return Err(OwnershipError::InvalidatedInteriorReference {
                reference: if hidden { origin.clone() } else { reference },
                origin,
                span: span(at),
                invalidated_at: Box::new(invalidation.at.clone()),
            });
        }
        Ok(())
    }

    /// The state where two paths meet: a slot carries the generations it
    /// carries on either, and a generation stale on either is stale, at the
    /// earlier invalidation.
    #[must_use]
    pub fn join(mut self, other: &Self) -> Self {
        for (reference, generations) in &other.active {
            self.active
                .entry(*reference)
                .or_default()
                .extend(generations);
        }
        for (generation, invalidation) in &other.invalidated {
            match self.invalidated.entry(*generation) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(invalidation.clone());
                }
                std::collections::btree_map::Entry::Occupied(mut entry) => {
                    if invalidation.precedes(entry.get()) {
                        entry.insert(invalidation.clone());
                    }
                }
            }
        }
        self
    }

    fn carries(&self, generation: u32) -> bool {
        self.active
            .values()
            .any(|generations| generations.contains(&generation))
    }
}

/// Whether a mutation of `base` invalidates the interior origin `origin`:
/// it must share its root, and reach an interior segment of it below
/// `base` (or `origin`'s own generation, with `include_base_generation`).
pub fn interior_origin_invalidated_by(
    origin: &MirInteriorOrigin,
    base: &MirInteriorOrigin,
    include_base_generation: bool,
) -> bool {
    if origin.root != base.root {
        return false;
    }
    // A subtree generation designates its base or any descendant, so a
    // mutation anywhere at, above, or below that base stales it, including
    // a write through the subtree reference itself (the base then carries
    // the subtree tail), which is the first-write self-invalidation rule.
    let subtree = matches!(origin.path.last(), Some(OriginSeg::Subtree));
    if !subtree && base.path.len() > origin.path.len() {
        return false;
    }
    // An element projection is an access to its whole base, as upstream's
    // `CheckLifetimes` treats one, so it matches any segment.
    let wildcard = |segment: &OriginSeg| {
        matches!(
            segment,
            OriginSeg::AnyIndex | OriginSeg::Element(_) | OriginSeg::Subtree
        )
    };
    let prefix_matches = base
        .path
        .iter()
        .zip(&origin.path)
        .all(|(left, right)| left == right || wildcard(left) || wildcard(right));
    if !prefix_matches {
        return false;
    }
    subtree
        || include_base_generation
        || origin.path[base.path.len()..]
            .iter()
            .any(|segment| matches!(segment, OriginSeg::Interior(_)))
}

/// The interior of `origin` a mutation of `base` made stale, as the pin
/// names it: `origin` up to the first owned interior below `base`, which a
/// reference further in (`xs["element"].name`) went stale with. A subtree
/// is named whole.
fn stale_interior(origin: &MirInteriorOrigin, base: &MirInteriorOrigin) -> MirInteriorOrigin {
    let subtree = matches!(origin.path.last(), Some(OriginSeg::Subtree));
    let interior = origin
        .path
        .iter()
        .skip(base.path.len())
        .position(|segment| matches!(segment, OriginSeg::Interior(_)))
        .filter(|_| !subtree)
        .map_or(origin.path.len(), |below| base.path.len() + below + 1);
    MirInteriorOrigin {
        root: origin.root,
        path: origin.path[..interior].to_vec(),
    }
}

/// An interior origin as a diagnostic names it, its root slot named
/// `root`: `values["element"]`, `p.items[…]`, `origin_of(t).subtree`.
pub fn interior_origin_display(root: &str, origin: &MirInteriorOrigin) -> String {
    let mut display = root.to_string();
    for segment in &origin.path {
        match segment {
            OriginSeg::Field(field) => {
                display.push('.');
                display.push_str(field);
            }
            OriginSeg::AnyIndex => display.push_str("[…]"),
            OriginSeg::Interior(tag) => {
                display.push('[');
                display.push_str(&tag.subscript());
                display.push(']');
            }
            OriginSeg::Element(index) => {
                display.push_str(".[");
                display.push_str(&index.subscript());
                display.push(']');
            }
            // Upstream names a subtree origin `origin_of(base).subtree`.
            OriginSeg::Subtree => {
                display = format!("origin_of({display}).subtree");
            }
        }
    }
    display
}

/// Keep, in slot order, the first use of each reference slot among `uses`,
/// an op's uses in its reading order.
pub fn first_use_per_reference<M>(uses: &mut Vec<(VarId, M)>) {
    uses.sort_by_key(|(reference, _)| *reference);
    uses.dedup_by_key(|(reference, _)| *reference);
}

/// Where and why a generation went stale.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InteriorInvalidation {
    at: SourceSpan,
    origin: MirInteriorOrigin,
    /// The origin's root was moved away or destroyed rather than mutated:
    /// a use through the reference is a use of the uninitialized root, as
    /// upstream reports it.
    root_moved: bool,
}

impl InteriorInvalidation {
    /// Whether `self` comes before `current` in source order, which a join
    /// keeps.
    fn precedes(&self, current: &Self) -> bool {
        self.at
            .source
            .cmp(&current.at.source)
            .then_with(|| self.at.span.cmp(&current.at.span))
            .then_with(|| self.origin.cmp(&current.origin))
            .is_lt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(path: Vec<OriginSeg>) -> MirInteriorOrigin {
        MirInteriorOrigin { root: 0, path }
    }

    fn element_origin() -> MirInteriorOrigin {
        origin(vec![OriginSeg::Interior("element".into())])
    }

    #[test]
    fn invalidation_is_field_sensitive_and_targets_nested_interiors() {
        let left = origin(vec![
            OriginSeg::Field("left".into()),
            OriginSeg::Interior("element".into()),
        ]);
        let right = origin(vec![
            OriginSeg::Field("right".into()),
            OriginSeg::Interior("element".into()),
        ]);
        let left_base = origin(vec![OriginSeg::Field("left".into())]);
        assert!(interior_origin_invalidated_by(&left, &left_base, false));
        assert!(!interior_origin_invalidated_by(&right, &left_base, false));

        let nested = origin(vec![
            OriginSeg::Interior("element".into()),
            OriginSeg::Interior("element".into()),
        ]);
        assert!(!interior_origin_invalidated_by(
            &element_origin(),
            &element_origin(),
            false,
        ));
        assert!(interior_origin_invalidated_by(
            &element_origin(),
            &element_origin(),
            true,
        ));
        let projected = origin(vec![
            OriginSeg::Interior("element".into()),
            OriginSeg::Field("value".into()),
        ]);
        assert!(interior_origin_invalidated_by(
            &projected,
            &element_origin(),
            true,
        ));
        assert!(interior_origin_invalidated_by(
            &nested,
            &element_origin(),
            false,
        ));
        let sibling = origin(vec![OriginSeg::Interior("value".into())]);
        assert!(!interior_origin_invalidated_by(
            &sibling,
            &element_origin(),
            true,
        ));
    }
}
