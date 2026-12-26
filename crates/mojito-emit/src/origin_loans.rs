//! The loans a value takes on the storage the origins its type names.
//!
//! Upstream keeps an origin's memory live while a value whose type names it
//! is. These rules find the places an origin names, the loan a pointer's place
//! induces, and the interior loans a view takes, over the owner-to-slot and
//! slot-type tables the emitter passes.

use std::collections::HashMap;
use std::hash::BuildHasher;

use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallTransfer, CheckedExpr, CheckedOp, CheckedTransferDest,
};
use mojito_common::slot::VarId;
use mojito_dialect::kgen::param::order::compare_paths;
use mojito_dialect::lit::origin::{PayloadSeg, PayloadTag, import_path};
use mojito_dialect::place::{InteriorOrigin, Place, PlaceLoan, Proj};
use mojito_types::origin::{Mutability, Origin, OriginPlace, OriginSeg, OwnerId, RefTy};
use mojito_types::types::{Ty, named_origins};
use pliron::context::Context;
use pliron::result::Result;

use crate::places::slot_root;

/// The places a construction's result type names, and whether it names a
/// binder.
///
/// Each place carries the mutability a cast over it gives. An origin
/// binder or the receiver names the storage the `ref` arguments bound to
/// it reach.
pub type ConstructionPlaces = (Vec<(OriginPlace, Option<bool>)>, bool);

/// The loans a call's transfers gave each interior destination domain,
/// keyed by its root slot and its path below that root.
///
/// A whole destination's loans are its aggregate loans instead. Sibling
/// domains of one root keep independent generations.
pub type TransferDomains = HashMap<(VarId, Vec<OriginSeg>), Vec<PlaceLoan>>;

/// The slots the loans are placed on: each owner's, and each slot's type.
pub struct LoanSlots<'t> {
    pub ctx: &'t Context,
    pub owners: &'t mut HashMap<OwnerId, VarId>,
    pub types: &'t HashMap<VarId, Ty>,
}

impl LoanSlots<'_> {
    /// The interior origin `origin` names, rooted at its owner's slot.
    ///
    /// The slot is the owner's, else `fallback`, which the owner then names.
    /// `None` when neither holds it.
    ///
    /// # Errors
    ///
    /// A path the dialects do not import.
    pub fn interior_origin(
        &mut self,
        origin: &OriginPlace,
        fallback: Option<VarId>,
    ) -> Result<Option<InteriorOrigin>> {
        let Some(root) = self.owners.get(&origin.root).copied().or(fallback) else {
            return Ok(None);
        };
        self.owners.entry(origin.root).or_insert(root);
        let path = import_path(self.ctx, &origin.path)?;
        Ok(Some(InteriorOrigin { root, path }))
    }

    /// The whole of slot `slot`, typed as its slot is.
    fn whole(&self, slot: VarId) -> Result<Place> {
        slot_root(self.ctx, self.types, slot)
    }
}

/// The `ref [origin]` arguments the check recorded the call `op` lending.
///
/// Each comes with its mutability.
#[must_use]
pub fn borrowed_ref_arguments(op: &CheckedOp) -> Option<&[(CheckedCallArgumentSource, bool)]> {
    op.callee()?.borrowed_arguments.as_deref()
}

/// Whether call `node`'s argument list may anchor the loan-carrying
/// temporaries its arguments build.
///
/// It may unless another channel already carries their loans: the call's
/// recorded loan transfers, or a checker-selected `ref` argument it lends,
/// either of which would make the anchor a conflicting duplicate borrow.
#[must_use]
pub fn anchors_call_arguments(node: &CheckedExpr) -> bool {
    node.call_transfers.is_empty() && borrowed_ref_arguments(&node.op).is_none()
}

/// The slots a call's transfer into `dest` installs its loans on.
///
/// The receiver's or argument's roots among `roots` (the call's receiver
/// roots and its arguments' roots), several when it is a reference to one
/// of several places, or a captured owner's slot in `owners`.
/// None when no slot of this frame holds the destination: a captured
/// owner of an ancestor frame, whose verbatim-propagated effect installs
/// it where the storage lives. None too for a root among the frame's
/// first `params` slots, its parameters: the enclosing callable's own
/// effect installs the loan at its caller, where the storage lives, and
/// installing here would read source slots the callee may have moved.
#[must_use]
pub fn transfer_destinations<S: BuildHasher>(
    dest: CheckedTransferDest,
    (receiver, arguments): (&[VarId], &[Vec<VarId>]),
    owners: &HashMap<OwnerId, VarId, S>,
    params: usize,
) -> Vec<VarId> {
    let mut roots = match dest {
        CheckedTransferDest::Receiver => receiver.to_vec(),
        CheckedTransferDest::Argument(index) => arguments.get(index).cloned().unwrap_or_default(),
        CheckedTransferDest::Owner(owner) => owners.get(&owner).copied().into_iter().collect(),
    };
    roots.retain(|root| (*root as usize) >= params);
    roots
}

/// The loans `held`, a destination domain's loans, with the loans
/// `transfer` adds.
///
/// Each place its sources name ([`origin_places`]) resolves to its owner's
/// slot in `slots` ([`LoanSlots::interior_origin`]) and adds one loan unless the domain already lends that root whole or on the same
/// path: a second transfer (a loop iteration, another append) extends the
/// domain's generation rather than replacing it. A path reaching into an
/// owned interior becomes the loan's interior domain ([`interior_path`]).
/// `None` when the transfer adds no loan.
///
/// # Errors
///
/// A type or a path the dialects do not import.
pub fn transferred_loans(
    slots: &mut LoanSlots<'_>,
    transfer: &CheckedCallTransfer,
    held: Vec<PlaceLoan>,
) -> Result<Option<Vec<PlaceLoan>>> {
    let mut places = Vec::new();
    for origin in &transfer.sources {
        origin_places(origin, &mut places);
    }
    let mut loans = held;
    let before = loans.len();
    for place in places {
        let Some(canonical) = slots.interior_origin(&place, None)? else {
            continue;
        };
        if loans.iter().any(|loan| {
            loan.place.root == canonical.root
                && loan
                    .interior
                    .as_ref()
                    .is_none_or(|interior| same_path(slots.ctx, interior, &canonical))
        }) {
            continue;
        }
        loans.push(PlaceLoan {
            place: slots.whole(canonical.root)?,
            mutable: transfer.mutable,
            interior: interior_path(&canonical),
            shared: false,
            setup: false,
        });
    }
    Ok((loans.len() > before).then_some(loans))
}

/// Whether the call `op` builds a value.
///
/// Its callable target is a `T.__init__*` method, or the check recorded
/// the `ref [origin]` arguments it lends ([`borrowed_ref_arguments`]).
#[must_use]
pub fn is_construction(op: &CheckedOp) -> bool {
    borrowed_ref_arguments(op).is_some()
        || op.callable_target().is_some_and(|target| {
            mojito_symbol::symbol::split_method_symbol(target)
                .is_some_and(|(_, member)| member.starts_with("__init__"))
        })
}

/// The field steps of `place` from its root.
///
/// `None` once a step is not a field.
#[must_use]
pub fn place_fields(place: &Place) -> Option<Vec<&str>> {
    place
        .proj
        .iter()
        .map(|proj| match proj {
            Proj::Field(name) => Some(name.as_str()),
            _ => None,
        })
        .collect()
}

/// Whether an argument place of field steps `fields` lends the storage an
/// origin of place path `path` names.
///
/// Its field steps are a prefix of the origin's leading field steps, so it
/// does not name narrower or sibling storage. A place with a subscript
/// step (`None`) is taken as it stands.
#[must_use]
pub fn source_within(fields: Option<&[&str]>, path: &[OriginSeg]) -> bool {
    let Some(fields) = fields else {
        return true;
    };
    let origin_fields = path.iter().map_while(|segment| match segment {
        OriginSeg::Field(name) => Some(name.as_str()),
        _ => None,
    });
    fields.len() <= origin_fields.clone().count()
        && fields
            .iter()
            .zip(origin_fields)
            .all(|(field, origin)| *field == origin)
}

/// The places `origin` names.
///
/// They are itself, a union's members, or a mutability cast's operand.
pub fn origin_places(origin: &Origin, places: &mut Vec<OriginPlace>) {
    match origin {
        Origin::Place(place) => places.push(place.clone()),
        Origin::Union(members) => {
            for member in members {
                origin_places(member, places);
            }
        }
        Origin::MutCast(inner, _) => origin_places(inner, places),
        _ => {}
    }
}

/// The owners the places `origin` names are rooted at ([`origin_places`]),
/// in order.
#[must_use]
pub fn origin_place_roots(origin: &Origin) -> Vec<OwnerId> {
    let mut places = Vec::new();
    origin_places(origin, &mut places);
    places.into_iter().map(|place| place.root).collect()
}

/// The places the origins construction result type `ty` names.
///
/// They are its [`named_origins`], each union member included, with a
/// cast's mutability ([`ConstructionPlaces`]).
#[must_use]
pub fn construction_origin_places(ty: &Ty) -> Option<ConstructionPlaces> {
    let mut named = Vec::new();
    for origin in named_origins(ty) {
        construction_places(&origin, None, &mut named);
    }
    let binders = named.iter().any(|(place, _)| place.is_none());
    let named: Vec<(OriginPlace, Option<bool>)> = named
        .into_iter()
        .filter_map(|(place, cast)| place.map(|place| (place, cast)))
        .collect();
    (!named.is_empty() || binders).then_some((named, binders))
}

/// The interior domain a view lends from a place receiver.
///
/// `s.strip()` lends `s["bytes"]`, and `h.name.strip()` lends
/// `h.name["bytes"]`: the receiver's field path followed by the callee's
/// named interior. A store over the place
/// invalidates that domain, so the view's next use is rejected as
/// invalidated, while reads of the place coexist.
pub fn field_interior(place: &Place, named: &[String]) -> Option<InteriorOrigin> {
    if named.is_empty() {
        return None;
    }
    let fields = place
        .steps()
        .map(|step| match step {
            Proj::Field(name) => Some(PayloadSeg::Field(name.clone())),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(InteriorOrigin {
        root: place.root,
        path: fields
            .into_iter()
            .chain(
                named
                    .iter()
                    .cloned()
                    .map(|tag| PayloadSeg::Interior(PayloadTag::Known(tag))),
            )
            .collect(),
    })
}

/// The loan an origin-bearing pointer's concrete place `place` induces.
///
/// It is rooted at the owner's slot in `slots`, with a path into an
/// owned interior or a subtree becoming the loan's interior domain
/// ([`interior_path`]: container mutation stales it without ordinary reads
/// conflicting). A `source`
/// place rooted at that owner (the `ref` binding the pointer was taken
/// through) is the executable loan place, `through` link included. An
/// owner no slot holds loans nothing.
///
/// # Errors
///
/// A type or a path the dialects do not import.
pub fn pointer_place_loan(
    slots: &mut LoanSlots<'_>,
    place: &OriginPlace,
    mutable: bool,
    source: Option<Place>,
    shared: bool,
) -> Result<Option<PlaceLoan>> {
    let Some(root) = slots.owners.get(&place.root).copied() else {
        return Ok(None);
    };
    let loan_place = match source.filter(|source| source.root == root) {
        Some(source) => source,
        None => slots.whole(root)?,
    };
    let interior = slots
        .interior_origin(place, Some(root))?
        .as_ref()
        .and_then(interior_path);
    Ok(Some(PlaceLoan {
        place: loan_place,
        mutable,
        interior,
        shared,
        setup: false,
    }))
}

/// The shared loans a pointer under the origin argument `origin` holds on
/// the places it names.
///
/// Each is a [`pointer_place_loan`] of its place, or of each place member
/// of its union. `None` for an origin naming neither.
///
/// # Errors
///
/// A type or a path the dialects do not import.
pub fn pointer_origin_loans(
    slots: &mut LoanSlots<'_>,
    origin: &Origin,
    mutable: bool,
) -> Result<Option<Vec<PlaceLoan>>> {
    matches!(origin.uncast(), Origin::Place(_) | Origin::Union(_))
        .then(|| {
            origin
                .places()
                .filter_map(|place| {
                    pointer_place_loan(slots, place, mutable, None, true).transpose()
                })
                .collect()
        })
        .transpose()
}

/// The interior loans a value of type `ty` takes on the owned interiors
/// its type's origins name.
///
/// Upstream's value carries every origin its type names. An origin whose
/// owner no slot holds resolves to `receiver` (and takes no loan without
/// one), and each interior is lent once.
///
/// # Errors
///
/// A type or a path the dialects do not import.
pub fn view_type_interior_loans(
    slots: &mut LoanSlots<'_>,
    ty: &Ty,
    receiver: Option<VarId>,
) -> Result<Vec<PlaceLoan>> {
    let mut places = Vec::new();
    for origin in named_origins(ty) {
        origin_places(&origin, &mut places);
    }
    places.retain(|place| {
        place
            .path
            .iter()
            .any(|segment| matches!(segment, OriginSeg::Interior(_) | OriginSeg::Subtree))
    });
    let mut interiors: Vec<InteriorOrigin> = Vec::new();
    for place in &places {
        let Some(interior) = slots.interior_origin(place, receiver)? else {
            continue;
        };
        if !interiors
            .iter()
            .any(|lent| lent.root == interior.root && same_path(slots.ctx, lent, &interior))
        {
            interiors.push(interior);
        }
    }
    interiors
        .into_iter()
        .map(|interior| {
            Ok(PlaceLoan {
                place: slots.whole(interior.root)?,
                mutable: false,
                interior: Some(interior),
                shared: false,
                setup: false,
            })
        })
        .collect()
}

/// The places a reference result `reference` may point into.
///
/// They are `checked`, the places its node's interior references and read
/// reference name, then each place its own origin names (itself, or a
/// union's place members) that `checked` lacks: the reference's origin
/// names the storage it designates even where the node's type is the
/// call's result rather than the reference.
#[must_use]
pub fn reference_origin_places(reference: &RefTy, checked: Vec<OriginPlace>) -> Vec<OriginPlace> {
    let mut places = checked;
    let own: Vec<&OriginPlace> = match &reference.origin {
        Origin::Place(place) => vec![place],
        Origin::Union(members) => members
            .iter()
            .filter_map(|member| match member {
                Origin::Place(place) => Some(place),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    for place in own {
        if !places.contains(place) {
            places.push(place.clone());
        }
    }
    places
}

/// `canonical` as a loan's interior domain, when its path reaches into an
/// owned interior or a subtree.
#[must_use]
pub fn interior_path(canonical: &InteriorOrigin) -> Option<InteriorOrigin> {
    canonical
        .path
        .iter()
        .any(|segment| matches!(segment, PayloadSeg::Interior(_) | PayloadSeg::Subtree))
        .then(|| canonical.clone())
}

/// Whether a reference of `mutability` lends its storage mutably.
///
/// A parametric one (`Origin[mut=m]`) is the instance's to judge, as the
/// checker left it: it lends mutably when its caller writes through it
/// (`written`).
#[must_use]
pub const fn reference_loan_mutable(mutability: &Mutability, written: bool) -> bool {
    match mutability {
        Mutability::Mutable => true,
        Mutability::Param(_) => written,
        Mutability::Immutable => false,
    }
}

/// `loans` as a `ref` binding's declaration establishes them: each a
/// setup loan, which the binding's reads keep live.
#[must_use]
pub fn reference_binding_loans(loans: &[PlaceLoan]) -> Vec<PlaceLoan> {
    loans
        .iter()
        .cloned()
        .map(|loan| PlaceLoan {
            setup: true,
            ..loan
        })
        .collect()
}

/// Whether two interior origins of one root name the same path.
fn same_path(ctx: &Context, left: &InteriorOrigin, right: &InteriorOrigin) -> bool {
    compare_paths(ctx, &left.path, &right.path).is_eq()
}

/// Each place `origin` names, with a cast's mutability; `None` for an
/// origin binder or the receiver.
fn construction_places(
    origin: &Origin,
    cast: Option<bool>,
    out: &mut Vec<(Option<OriginPlace>, Option<bool>)>,
) {
    match origin {
        Origin::Place(place) => out.push((Some(place.clone()), cast)),
        Origin::Param(_) | Origin::Of(_) | Origin::SelfParam | Origin::Projected(..) => {
            out.push((None, cast));
        }
        Origin::Union(members) => {
            for member in members {
                construction_places(member, cast, out);
            }
        }
        Origin::MutCast(inner, _) => {
            construction_places(inner, origin.static_mutability().or(cast), out);
        }
        Origin::Static | Origin::Untracked { .. } | Origin::UnsafeAny { .. } | Origin::Unbound => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(root: u32) -> Origin {
        Origin::Place(OriginPlace {
            root: OwnerId(root),
            path: Vec::new(),
        })
    }

    #[test]
    fn an_origins_place_roots_are_its_places_owners_in_order() {
        let origin = Origin::Union(vec![place(3), Origin::Static, place(1)]);
        assert_eq!(origin_place_roots(&origin), vec![OwnerId(3), OwnerId(1)]);
        assert_eq!(
            origin_place_roots(&Origin::Static),
            [] as [mojito_types::origin::OwnerId; 0]
        );
    }
}
