//! The loans a value takes on the storage the origins its type names.
//!
//! Upstream keeps an origin's memory live while a value whose type names it
//! is. These rules find the places an origin names, the loan a pointer's place
//! induces, and the interior loans a view takes, over the owner-to-slot and
//! slot-type tables the emitter passes.

use std::collections::HashMap;
use std::hash::BuildHasher;

use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedExpr, CheckedOp, CheckedTransferDest,
};
use mojito_common::owner::OwnerId;
use mojito_common::slot::VarId;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::order::compare_paths;
use mojito_dialect::lit::origin::{
    ImplicitOriginRefAttr, PayloadSeg, PayloadTag, StaticOriginAttr, compare_members,
    is_static_storage, is_untracked, place_owner, place_parts, places, static_mutability,
};
use mojito_dialect::lit::types::OriginMutSlot;
use mojito_dialect::place::{InteriorOrigin, Place, PlaceLoan, Proj};
use mojito_dialect::type_facts::named_origins;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use crate::places::slot_root;
use mojito_dialect::kgen::param::attrs::UnknownAttr;

/// The places a construction's result type names, and whether it names a
/// binder.
///
/// Each place carries the mutability a cast over it gives. An origin
/// binder or the receiver names the storage the `ref` arguments bound to
/// it reach.
pub type ConstructionPlaces = (Vec<(ParamKey, Option<bool>)>, bool);

/// The loans a call's transfers gave each interior destination domain,
/// keyed by its root slot and its path below that root.
///
/// A whole destination's loans are its aggregate loans instead. Sibling
/// domains of one root keep independent generations.
pub type TransferDomains = HashMap<(VarId, Vec<PayloadSeg>), Vec<PlaceLoan>>;

/// The slots the loans are placed on: each owner's, and each slot's type.
pub struct LoanSlots<'t> {
    pub ctx: &'t Context,
    pub owners: &'t mut HashMap<OwnerId, VarId>,
    pub types: &'t HashMap<VarId, TypeHandle>,
}

impl LoanSlots<'_> {
    /// The interior origin the place `origin` names, rooted at its owner's
    /// slot.
    ///
    /// The slot is the owner's, else `fallback`, which the owner then names.
    /// `None` when neither holds it, and for an origin that is no place.
    pub fn interior_origin(
        &mut self,
        origin: ParamKey,
        fallback: Option<VarId>,
    ) -> Option<InteriorOrigin> {
        let (owner, path) = place_parts(self.ctx, origin)?;
        let root = self.owners.get(&owner).copied().or(fallback)?;
        self.owners.entry(owner).or_insert(root);
        Some(InteriorOrigin { root, path })
    }

    /// The whole of slot `slot`, typed as its slot is.
    fn whole(&self, slot: VarId) -> Place {
        slot_root(self.types, slot)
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

/// The loans `held`, a destination domain's loans, with the ones a transfer
/// of `sources`, lent mutably or not, adds.
///
/// Each place the sources name ([`places`]) resolves to its owner's
/// slot in `slots` ([`LoanSlots::interior_origin`]) and adds one loan unless the domain already lends that root whole or on the same
/// path: a second transfer (a loop iteration, another append) extends the
/// domain's generation rather than replacing it. A path reaching into an
/// owned interior becomes the loan's interior domain ([`interior_path`]).
/// `None` when the transfer adds no loan.
pub fn transferred_loans(
    slots: &mut LoanSlots<'_>,
    (sources, mutable): (&[ParamKey], bool),
    held: Vec<PlaceLoan>,
) -> Option<Vec<PlaceLoan>> {
    let ctx = slots.ctx;
    let mut loans = held;
    let before = loans.len();
    for place in sources.iter().flat_map(|origin| places(ctx, *origin)) {
        let Some(canonical) = slots.interior_origin(place, None) else {
            continue;
        };
        if loans.iter().any(|loan| {
            loan.place.root == canonical.root
                && loan
                    .interior
                    .as_ref()
                    .is_none_or(|interior| same_path(ctx, interior, &canonical))
        }) {
            continue;
        }
        loans.push(PlaceLoan {
            place: slots.whole(canonical.root),
            mutable,
            interior: interior_path(&canonical),
            shared: false,
            setup: false,
        });
    }
    (loans.len() > before).then_some(loans)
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
pub fn source_within(fields: Option<&[&str]>, path: &[PayloadSeg]) -> bool {
    let Some(fields) = fields else {
        return true;
    };
    let origin_fields = path.iter().map_while(|segment| match segment {
        PayloadSeg::Field(name) => Some(name.as_str()),
        _ => None,
    });
    fields.len() <= origin_fields.clone().count()
        && fields
            .iter()
            .zip(origin_fields)
            .all(|(field, origin)| *field == origin)
}

/// The owners the places `origin` names are rooted at ([`places`]), in
/// order.
#[must_use]
pub fn origin_place_roots(ctx: &Context, origin: ParamKey) -> Vec<OwnerId> {
    places(ctx, origin)
        .into_iter()
        .filter_map(|place| place_owner(ctx, place))
        .collect()
}

/// The place a check recorded as `interior` and those the origin `read`
/// names, in canonical order, each once.
pub fn named_places(
    ctx: &Context,
    interior: Option<ParamKey>,
    read: Option<ParamKey>,
) -> Vec<ParamKey> {
    let mut named: Vec<ParamKey> = interior
        .into_iter()
        .chain(read.map_or_default(|origin| places(ctx, origin)))
        .collect();
    named.sort_by(|left, right| compare_members(ctx, *left, *right));
    named.dedup();
    named
}

/// The places the origins construction result type `ty` names.
///
/// They are its [`named_origins`], each union member included, with a
/// cast's mutability ([`ConstructionPlaces`]).
#[must_use]
pub fn construction_origin_places(ctx: &Context, ty: TypeHandle) -> Option<ConstructionPlaces> {
    let mut named = Vec::new();
    for origin in named_origins(ctx, ty) {
        construction_places(ctx, origin, None, &mut named);
    }
    let binders = named.iter().any(|(place, _)| place.is_none());
    let named: Vec<(ParamKey, Option<bool>)> = named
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
pub fn pointer_place_loan(
    slots: &mut LoanSlots<'_>,
    place: ParamKey,
    mutable: bool,
    source: Option<Place>,
    shared: bool,
) -> Option<PlaceLoan> {
    let root = *slots.owners.get(&place_owner(slots.ctx, place)?)?;
    let loan_place = match source.filter(|source| source.root == root) {
        Some(source) => source,
        None => slots.whole(root),
    };
    let interior = slots
        .interior_origin(place, Some(root))
        .as_ref()
        .and_then(interior_path);
    Some(PlaceLoan {
        place: loan_place,
        mutable,
        interior,
        shared,
        setup: false,
    })
}

/// The shared loans a pointer under the origin argument `origin` holds on
/// the places it names.
///
/// Each is a [`pointer_place_loan`] of its place, or of each place member
/// of its union. `None` for an origin naming neither.
pub fn pointer_origin_loans(
    slots: &mut LoanSlots<'_>,
    origin: ParamKey,
    mutable: bool,
) -> Option<Vec<PlaceLoan>> {
    let storage = origin.uncast(slots.ctx);
    (place_owner(slots.ctx, storage).is_some() || is_union(slots.ctx, storage)).then(|| {
        places(slots.ctx, storage)
            .into_iter()
            .filter_map(|place| pointer_place_loan(slots, place, mutable, None, true))
            .collect()
    })
}

/// Whether `origin` is a union.
pub fn is_union(ctx: &Context, origin: ParamKey) -> bool {
    origin.union_members(ctx).is_some()
}

/// The interior loans a value of type `ty` takes on the owned interiors
/// its type's origins name.
///
/// Upstream's value carries every origin its type names. An origin whose
/// owner no slot holds resolves to `receiver` (and takes no loan without
/// one), and each interior is lent once.
pub fn view_type_interior_loans(
    slots: &mut LoanSlots<'_>,
    ty: TypeHandle,
    receiver: Option<VarId>,
) -> Vec<PlaceLoan> {
    let ctx = slots.ctx;
    let mut interiors: Vec<InteriorOrigin> = Vec::new();
    for place in named_origins(ctx, ty)
        .into_iter()
        .flat_map(|origin| places(ctx, origin))
        .filter(|place| lies_in_interior(ctx, *place))
    {
        let Some(interior) = slots.interior_origin(place, receiver) else {
            continue;
        };
        if !interiors
            .iter()
            .any(|lent| lent.root == interior.root && same_path(ctx, lent, &interior))
        {
            interiors.push(interior);
        }
    }
    interiors
        .into_iter()
        .map(|interior| PlaceLoan {
            place: slots.whole(interior.root),
            mutable: false,
            interior: Some(interior),
            shared: false,
            setup: false,
        })
        .collect()
}

/// Whether the place `origin` lies in an owned interior or a subtree of its
/// owner.
#[must_use]
pub fn lies_in_interior(ctx: &Context, origin: ParamKey) -> bool {
    place_parts(ctx, origin).is_some_and(|(_, path)| {
        path.iter()
            .any(|segment| matches!(segment, PayloadSeg::Interior(_) | PayloadSeg::Subtree))
    })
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
pub const fn reference_loan_mutable(mutability: &OriginMutSlot, written: bool) -> bool {
    match mutability {
        OriginMutSlot::Known(mutable) => *mutable,
        OriginMutSlot::Expr(_) => written,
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
    ctx: &Context,
    origin: ParamKey,
    cast: Option<bool>,
    out: &mut Vec<(Option<ParamKey>, Option<bool>)>,
) {
    if let Some(members) = origin.union_members(ctx) {
        for member in members {
            construction_places(ctx, *member, cast, out);
        }
        return;
    }
    if let Some(operand) = origin.cast_operand(ctx) {
        return construction_places(ctx, operand, static_mutability(ctx, origin).or(cast), out);
    }
    let names_nothing = origin.isa::<StaticOriginAttr>(ctx)
        || is_untracked(ctx, origin)
        || origin.isa::<UnknownAttr>(ctx)
        || origin.isa::<ImplicitOriginRefAttr>(ctx)
        || is_static_storage(ctx, origin);
    if !names_nothing {
        out.push((place_owner(ctx, origin).map(|_| origin), cast));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_dialect::lit::origin::{owner_origin, static_at, union};

    #[test]
    fn an_origins_place_roots_are_its_places_owners_in_order() {
        let ctx = Context::new();
        let place = |root| owner_origin(&ctx, OwnerId(root), OriginMutSlot::Known(true));
        let fixed = static_at(&ctx, false);
        let origin = union(&ctx, [place(3), fixed, place(1)]);
        assert_eq!(
            origin_place_roots(&ctx, origin),
            vec![OwnerId(1), OwnerId(3)]
        );
        assert_eq!(origin_place_roots(&ctx, fixed), [] as [OwnerId; 0]);
    }
}
