//! Upstream LIT's origin attributes (`LITAttrs.td`): an [`Origin`]
//! re-homed as a payload uniqued in a Pliron context, as the parameter
//! expression is ([`crate::kgen::param`]).
//!
//! Each [`OriginPayload`] variant names the upstream attribute class it stands
//! for, and every child origin is a key, so equal sub-origins share one
//! payload. Upstream types every origin attribute by `!lit.origin<m>`; an
//! [`Origin`] holds its mutability only where its form does (a cast, an
//! untracked or unsafe-any origin), so those nodes hold their
//! `!lit.origin<m>`, and a site that knows the rest gives the root its type: a
//! reference's mutability is its origin's (`!lit.ref`), and an origin set's
//! arguments are `!lit.origin.set`. Mojito keeps no mutability for any other
//! node, nor for an origin argument of a struct type (R3068).
//!
//! Import refuses an origin whose shape export would not give back (a
//! projection with no step, or over a place, a projection, or the static
//! origin), so a round trip is exact: export rebuilds each node raw and
//! canonicalizes nothing.

use std::cmp::Ordering;

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;
use pliron::{input_err_noloc, input_error_noloc};

use mojito_types::origin::{
    ElementIndex, InteriorTag, Mutability, Origin, OriginParamId, OriginPlace, OriginSeg, OwnerId,
    ProjectionOperand,
};
use mojito_types::types::LitOriginMut;

use super::types::{OriginMutSlot, OriginType};
use crate::kgen::param::boolean::{as_bool, mutability_read, read_binder, truth};
use crate::kgen::param::{ParamKey, export_key, import_key, order};
use crate::types::{ExportContext, dyn_cast};

/// One origin's node in a Pliron context. Equal keys of one context are
/// one payload; a clone into another context re-interns.
pub type OriginKey = Uniqued<OriginPayload>;

/// The origin attributes, one variant per form Mojito keeps apart, each
/// documented with the upstream class it stands for.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OriginPayload {
    /// `#kgen.param.decl.ref` to an origin binder (`Origin::Param`), by its
    /// number: an origin binder is named by index, not by spelling.
    Binder(u32),
    /// `#kgen.param.decl.ref<"self">` in an abstract signature with no
    /// bound receiver (`Origin::SelfParam`).
    SelfRef,
    /// `#kgen.param.decl.ref` to a local value (an `OriginPlace`'s root), by
    /// its binding owner, spelled `$v<n>`.
    Local(u32),
    /// No upstream attribute: `origin_of(o)` over the origin binder `o`
    /// (`Origin::Of`), which an abstract associated application compares
    /// apart from `o` itself.
    OriginOf(u32),
    /// `#lit.static.origin` at `!lit.origin<false>`: the root of
    /// `StaticConstantOrigin`, never an origin by itself.
    StaticRoot,
    /// `#lit.origin.field<base, "name">`.
    #[format("`<` $base `, ` $name `>`")]
    Field { base: OriginKey, name: String },
    /// `#lit.origin.element<base, index>`.
    #[format("`<` $base `, ` $index `>`")]
    Element {
        base: OriginKey,
        index: PayloadIndex,
    },
    /// `#lit.interior.origin<base, userName>`.
    #[format("`<` $base `, ` $tag `>`")]
    Interior { base: OriginKey, tag: PayloadTag },
    /// `#lit.origin.subtree<base>`.
    Subtree(OriginKey),
    /// No upstream attribute: an index projection whose value is not part
    /// of the origin's identity (`OriginSeg::AnyIndex`).
    AnyIndex(OriginKey),
    /// `#lit.origin.union<…>` (`Origin::Union`), kept as it was built.
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Union(Vec<OriginKey>),
    /// `#lit.origin.union<> : !lit.origin<m>`, the empty union upstream's
    /// `UntrackedOrigin` is (`Origin::Untracked`).
    Untracked(TypeHandle),
    /// `#lit.any.origin : !lit.origin<m>` (`Origin::UnsafeAny`).
    Any(TypeHandle),
    /// `#lit.origin.mutcast<operand> : !lit.origin<m>` (`Origin::MutCast`).
    #[format("`<` $operand ` : ` $ty `>`")]
    MutCast { operand: OriginKey, ty: TypeHandle },
    /// `#kgen.unknown`: a struct origin slot the use site infers
    /// (`Origin::Unbound`).
    Unbound,
}

/// An element projection's index ([`ElementIndex`]): upstream's typed
/// `index` operand.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadIndex {
    Known(i64),
    Expr(ParamKey),
    /// A callable contract's declared binder at this index.
    Binder(u64),
}

/// An interior projection's tag ([`InteriorTag`]): upstream's `userName`
/// operand, a `!kgen.string`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadTag {
    Known(String),
    Expr(ParamKey),
    /// A callable contract's declared binder at this index.
    Binder(u64),
}

impl PayloadIndex {
    /// `index` saved in `ctx`.
    pub fn import(ctx: &Context, index: &ElementIndex) -> Result<Self> {
        Ok(match index {
            ElementIndex::Known(index) => Self::Known(*index),
            ElementIndex::Expr(expr) => Self::Expr(import_key(ctx, expr)?),
            ElementIndex::Binder(slot) => Self::Binder(*slot as u64),
        })
    }

    /// The index this payload holds, its expression rebuilt into `params`.
    pub fn export(&self, ctx: &Context, params: &ExportContext) -> Result<ElementIndex> {
        Ok(match self {
            Self::Known(index) => ElementIndex::Known(*index),
            Self::Expr(key) => ElementIndex::Expr(export_key(ctx, params, *key)?),
            Self::Binder(slot) => ElementIndex::Binder(binder_slot(*slot)?),
        })
    }
}

impl PayloadTag {
    /// `tag` saved in `ctx`.
    pub fn import(ctx: &Context, tag: &InteriorTag) -> Result<Self> {
        Ok(match tag {
            ProjectionOperand::Known(tag) => Self::Known(tag.clone()),
            ProjectionOperand::Expr(expr) => Self::Expr(import_key(ctx, expr)?),
            ProjectionOperand::Binder(slot) => Self::Binder(*slot as u64),
        })
    }

    /// The tag this payload holds, its expression rebuilt into `params`.
    pub fn export(&self, ctx: &Context, params: &ExportContext) -> Result<InteriorTag> {
        Ok(match self {
            Self::Known(tag) => InteriorTag::Known(tag.clone()),
            Self::Expr(key) => InteriorTag::Expr(export_key(ctx, params, *key)?),
            Self::Binder(slot) => InteriorTag::Binder(binder_slot(*slot)?),
        })
    }
}

/// One projection step ([`OriginSeg`]), held apart from its base.
///
/// It is the step a projection attribute (`#lit.origin.field`,
/// `#lit.origin.element`, `#lit.interior.origin`, `#lit.origin.subtree`)
/// applies, as [`crate::lit::signature`]'s projected contract origin lists
/// them.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadSeg {
    Field(String),
    AnyIndex,
    Element(PayloadIndex),
    Interior(PayloadTag),
    Subtree,
}

impl PayloadSeg {
    /// `segment` saved in `ctx`.
    pub fn import(ctx: &Context, segment: &OriginSeg) -> Result<Self> {
        Ok(match segment {
            OriginSeg::Field(name) => Self::Field(name.clone()),
            OriginSeg::AnyIndex => Self::AnyIndex,
            OriginSeg::Element(index) => Self::Element(PayloadIndex::import(ctx, index)?),
            OriginSeg::Interior(tag) => Self::Interior(PayloadTag::import(ctx, tag)?),
            OriginSeg::Subtree => Self::Subtree,
        })
    }

    /// The step this payload holds, its expressions rebuilt into `params`.
    pub fn export(&self, ctx: &Context, params: &ExportContext) -> Result<OriginSeg> {
        Ok(match self {
            Self::Field(name) => OriginSeg::Field(name.clone()),
            Self::AnyIndex => OriginSeg::AnyIndex,
            Self::Element(index) => OriginSeg::Element(index.export(ctx, params)?),
            Self::Interior(tag) => OriginSeg::Interior(tag.export(ctx, params)?),
            Self::Subtree => OriginSeg::Subtree,
        })
    }
}

/// An origin with the type its site gives it, `!lit.origin<m>`: a
/// reference's origin, which holds the reference's mutability as upstream's
/// `!lit.ref` does.
#[format("$origin ` : ` $ty")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct TypedOrigin {
    pub origin: OriginKey,
    pub ty: TypeHandle,
}

impl TypedOrigin {
    /// `origin` typed by the reference permission `mutability`.
    pub fn import(ctx: &Context, origin: &Origin, mutability: &Mutability) -> Result<Self> {
        Ok(Self {
            origin: import_origin(ctx, origin)?,
            ty: OriginType::get(ctx, OriginMutSlot::import(ctx, mutability)?).into(),
        })
    }

    /// The reference permission the origin's type holds; `None` for a type
    /// that is no `!lit.origin<m>`.
    pub fn mutability(&self, ctx: &Context) -> Option<OriginMutSlot> {
        dyn_cast::<OriginType>(ctx, self.ty).map(|ty| ty.0.clone())
    }

    /// The origin and the reference permission its type holds. A symbolic
    /// type must read a `Bool` binder as [`Mutability::mut_argument`] does.
    pub fn export(&self, ctx: &Context, params: &ExportContext) -> Result<(Origin, Mutability)> {
        let mutability = match export_origin_type(ctx, params, self.ty)? {
            LitOriginMut::Known(mutable) => Mutability::of(mutable),
            LitOriginMut::Expr(read) => match Mutability::of_mut_argument(&read) {
                Some(mutability @ Mutability::Param(_)) if mutability.mut_argument() == read => {
                    mutability
                }
                _ => {
                    return input_err_noloc!(
                        "a reference's origin type `!lit.origin<{read}>` reads no `Bool` binder"
                    );
                }
            },
        };
        Ok((export_origin(ctx, params, self.origin)?, mutability))
    }
}

impl OriginMutSlot {
    /// The slot a reference as mutable as `mutability` holds.
    pub fn import(ctx: &Context, mutability: &Mutability) -> Result<Self> {
        Ok(match mutability.known() {
            Some(mutable) => Self::Known(mutable),
            None => Self::Expr(import_key(ctx, &mutability.mut_argument())?),
        })
    }

    /// The mutability of a closed slot.
    pub const fn known(&self) -> Option<bool> {
        match self {
            Self::Known(mutable) => Some(*mutable),
            Self::Expr(_) => None,
        }
    }
}

/// The segments of `path` saved in `ctx`.
pub fn import_path(ctx: &Context, path: &[OriginSeg]) -> Result<Vec<PayloadSeg>> {
    path.iter()
        .map(|segment| PayloadSeg::import(ctx, segment))
        .collect()
}

/// The slot a reference as mutable as `mutability` holds.
///
/// `mutability` is a `Bool`, or the `!kgen.scalar<bool>` storage of one. The
/// slot is a known one, or a binder's read in the one form a reference holds it
/// ([`mutability_read`]). `None` for any other parameter.
pub fn reference_mutability(ctx: &Context, mutability: ParamKey) -> Option<OriginMutSlot> {
    let read = as_bool(ctx, mutability);
    truth(ctx, read).map(OriginMutSlot::Known).or_else(|| {
        let binder = read_binder(ctx, read)?;
        Some(OriginMutSlot::Expr(mutability_read(ctx, binder)))
    })
}

/// `origin_of` a place whose reference is at `origin`: [`OriginPayload::OriginOf`]
/// over an origin binder, and any other origin itself.
pub fn origin_of(ctx: &Context, origin: OriginKey) -> OriginKey {
    match origin.get(ctx) {
        OriginPayload::Binder(id) => Uniqued::new(ctx, OriginPayload::OriginOf(*id)),
        _ => origin,
    }
}

/// `origin` cast to `mutability`, upstream's `MutCastOriginAttr::get`.
///
/// A cast of a cast is the outer cast of the base, a known cast to the
/// mutability the origin already has is the origin itself, an untracked or
/// unsafe-any origin takes the mutability, and an unbound slot stays unbound.
pub fn mut_cast(ctx: &Context, origin: OriginKey, mutability: OriginMutSlot) -> OriginKey {
    let operand = uncast(ctx, origin);
    let known = mutability.known();
    let ty = OriginType::get(ctx, mutability).into();
    let node = match operand.get(ctx) {
        OriginPayload::Unbound => return operand,
        OriginPayload::Untracked(_) if known.is_some() => OriginPayload::Untracked(ty),
        OriginPayload::Any(_) if known.is_some() => OriginPayload::Any(ty),
        _ if known.is_some() && static_mutability(ctx, operand) == known => return operand,
        _ => OriginPayload::MutCast { operand, ty },
    };
    Uniqued::new(ctx, node)
}

/// The union of `origins`, upstream's `OriginUnionAttr::get`.
///
/// Nested unions flatten, the members sort and lose their duplicates, and a
/// member absorbs the elements projected from it. One member is that member.
pub fn union(ctx: &Context, origins: impl IntoIterator<Item = OriginKey>) -> OriginKey {
    let mut members = Vec::new();
    for origin in origins {
        match origin.get(ctx) {
            OriginPayload::Union(inner) => members.extend(inner.iter().copied()),
            _ => members.push(origin),
        }
    }
    members.sort_by(|left, right| compare_members(ctx, *left, *right));
    members.dedup_by(|left, right| compare_members(ctx, *left, *right).is_eq());
    let element_base = |member: &OriginKey| match member.get(ctx) {
        OriginPayload::Element { base, .. } => Some(*base),
        _ => None,
    };
    let mut kept: Vec<OriginKey> = members
        .iter()
        .copied()
        .filter(|member| {
            !std::iter::successors(element_base(member), element_base).any(|base| {
                members
                    .iter()
                    .any(|member| compare_members(ctx, *member, base).is_eq())
            })
        })
        .collect();
    if kept.len() == 1 {
        kept.remove(0)
    } else {
        Uniqued::new(ctx, OriginPayload::Union(kept))
    }
}

/// `base` one projection step further down, through unions and casts, the
/// projection of `origin_of(o)` being `o`'s. `None` below a subtree and
/// below an origin that names no tracked storage.
pub fn projected(ctx: &Context, base: OriginKey, segment: &PayloadSeg) -> Option<OriginKey> {
    match base.get(ctx) {
        OriginPayload::OriginOf(id) => {
            let binder = Uniqued::new(ctx, OriginPayload::Binder(*id));
            projected(ctx, binder, segment)
        }
        OriginPayload::Union(members) => members
            .iter()
            .map(|member| projected(ctx, *member, segment))
            .collect::<Option<Vec<_>>>()
            .map(|members| union(ctx, members)),
        OriginPayload::MutCast { operand, ty } => {
            let mutability = dyn_cast::<OriginType>(ctx, *ty)?.0.clone();
            projected(ctx, *operand, segment).map(|origin| mut_cast(ctx, origin, mutability))
        }
        OriginPayload::Subtree(_)
        | OriginPayload::StaticRoot
        | OriginPayload::Untracked(_)
        | OriginPayload::Any(_)
        | OriginPayload::Unbound => None,
        _ if is_static(ctx, base) => None,
        _ => Some(step(ctx, base, segment.clone())),
    }
}

/// `origin` where a pointer or a reference at `mutability` held the origin it
/// replaces.
///
/// The canonical spelling of either drops a known cast ([`pointer_parts`]), so
/// an origin that alone decides another mutability is cast to the known one:
/// `Pointer[True, T, o]` is over `o.unsafe_mut_cast[True]()`.
pub fn recast(ctx: &Context, origin: OriginKey, mutability: &OriginMutSlot) -> OriginKey {
    match (mutability.known(), static_mutability(ctx, origin)) {
        (Some(known), Some(own)) if known != own => {
            mut_cast(ctx, origin, OriginMutSlot::Known(known))
        }
        _ => origin,
    }
}

/// The mutability `origin` alone decides: a known cast's, `false` for the
/// static origin, and an untracked or unsafe-any origin's. `None` where the
/// storage it names, or a binder, decides it.
pub fn static_mutability(ctx: &Context, origin: OriginKey) -> Option<bool> {
    let ty = match origin.get(ctx) {
        OriginPayload::MutCast { ty, .. }
        | OriginPayload::Untracked(ty)
        | OriginPayload::Any(ty) => *ty,
        _ => return is_static(ctx, origin).then_some(false),
    };
    dyn_cast::<OriginType>(ctx, ty)?.0.known()
}

/// The origin and the mutability a pointer holding `origin` at `mutability`
/// is spelled with.
///
/// A known cast is its operand at the cast's mutability, but for the static
/// origin's, and a symbolic one its operand at `mutability`.
///
/// `None` for an origin no pointer holds, and for a mutability its origin
/// contradicts ([`mojito_types::origin::Origin::canonical_pointer_parts`]).
pub fn pointer_parts(
    ctx: &Context,
    origin: OriginKey,
    mutability: OriginMutSlot,
) -> Option<(OriginKey, OriginMutSlot)> {
    if let OriginPayload::MutCast { operand, ty } = origin.get(ctx) {
        let cast = dyn_cast::<OriginType>(ctx, *ty)?.0.clone();
        return match cast {
            OriginMutSlot::Known(_) if is_static(ctx, *operand) => Some((origin, cast)),
            OriginMutSlot::Known(_) => pointer_parts(ctx, *operand, cast),
            OriginMutSlot::Expr(_) => pointer_parts(ctx, *operand, mutability),
        };
    }
    let own = static_mutability(ctx, origin);
    match origin.get(ctx) {
        OriginPayload::Unbound | OriginPayload::StaticRoot => None,
        OriginPayload::OriginOf(id) => {
            Some((Uniqued::new(ctx, OriginPayload::Binder(*id)), mutability))
        }
        _ if own.is_some() => (own == mutability.known()).then_some((origin, mutability)),
        OriginPayload::Union(members) => members
            .iter()
            .all(|member| is_closed(ctx, *member))
            .then_some((origin, mutability)),
        _ => is_pointer_place(ctx, origin).then_some((origin, mutability)),
    }
}

/// Whether a pointer under `origin` holds a loan on the storage it names,
/// below a mutability cast.
///
/// A place, a binder, the receiver, and a union of closed origins do, and so
/// does an interior or element projection of a binder or the receiver, a
/// subtree its last step alone. The static, untracked, and unsafe-any origins
/// hold none, and no pointer holds any other form.
pub fn holds_loan(ctx: &Context, origin: OriginKey) -> bool {
    let mut at = uncast(ctx, origin);
    let mut projected = false;
    let mut held = true;
    loop {
        match at.get(ctx) {
            OriginPayload::Local(_) => return true,
            OriginPayload::Binder(_) | OriginPayload::SelfRef => return held,
            OriginPayload::OriginOf(_) => return !projected,
            OriginPayload::Union(members) => {
                return !projected && members.iter().all(|member| is_closed(ctx, *member));
            }
            OriginPayload::Interior { base, .. } | OriginPayload::Element { base, .. } => {
                at = *base;
            }
            OriginPayload::Subtree(base) => {
                held &= !projected;
                at = *base;
            }
            OriginPayload::Field { base, .. } | OriginPayload::AnyIndex(base) => {
                held = false;
                at = *base;
            }
            OriginPayload::StaticRoot
            | OriginPayload::Untracked(_)
            | OriginPayload::Any(_)
            | OriginPayload::MutCast { .. }
            | OriginPayload::Unbound => return false,
        }
        projected = true;
    }
}

/// The origin of a pointer or a reference into static storage at `mutable`,
/// with the type its site gives it.
///
/// It is upstream's `StaticConstantOrigin`, and at `mutable` its
/// `unsafe_mut_cast[True]()`.
pub fn static_at(ctx: &Context, mutable: bool) -> TypedOrigin {
    let mutability = OriginMutSlot::Known(mutable);
    let root = Uniqued::new(ctx, OriginPayload::StaticRoot);
    let storage = step(ctx, root, PayloadSeg::Field(STATIC_CONSTANTS.to_string()));
    TypedOrigin {
        origin: mut_cast(ctx, storage, mutability.clone()),
        ty: OriginType::get(ctx, mutability).into(),
    }
}

/// The origin below a mutability cast.
pub fn uncast(ctx: &Context, origin: OriginKey) -> OriginKey {
    match origin.get(ctx) {
        OriginPayload::MutCast { operand, .. } => *operand,
        _ => origin,
    }
}

/// `base` with the step `segment` applied, whatever it names.
///
/// [`projected`] is the projection a program spells.
pub fn step(ctx: &Context, base: OriginKey, segment: PayloadSeg) -> OriginKey {
    let node = match segment {
        PayloadSeg::Field(name) => OriginPayload::Field { base, name },
        PayloadSeg::AnyIndex => OriginPayload::AnyIndex(base),
        PayloadSeg::Element(index) => OriginPayload::Element { base, index },
        PayloadSeg::Interior(tag) => OriginPayload::Interior { base, tag },
        PayloadSeg::Subtree => OriginPayload::Subtree(base),
    };
    Uniqued::new(ctx, node)
}

/// The storage places `origin` names, in order: itself, or a union's
/// members, below their mutability casts.
pub fn places(ctx: &Context, origin: OriginKey) -> Vec<OriginKey> {
    match origin.get(ctx) {
        OriginPayload::MutCast { operand, .. } => places(ctx, *operand),
        OriginPayload::Union(members) => members
            .iter()
            .flat_map(|member| places(ctx, *member))
            .collect(),
        _ if place_owner(ctx, origin).is_some() => vec![origin],
        _ => Vec::new(),
    }
}

/// The owner of the storage place `origin` is, and its steps below it.
///
/// `None` for an origin that is no place: a union, a cast, a binder's, or one
/// no owner roots.
pub fn place_parts(ctx: &Context, origin: OriginKey) -> Option<(OwnerId, Vec<PayloadSeg>)> {
    let (root, path) = root_and_path(ctx, origin);
    match root.get(ctx) {
        OriginPayload::Local(owner) => Some((OwnerId(*owner), path)),
        _ => None,
    }
}

/// The owner of the storage place `origin` is ([`place_parts`]).
pub fn place_owner(ctx: &Context, origin: OriginKey) -> Option<OwnerId> {
    let mut at = origin;
    loop {
        at = match at.get(ctx) {
            OriginPayload::Local(owner) => return Some(OwnerId(*owner)),
            OriginPayload::Field { base, .. }
            | OriginPayload::Element { base, .. }
            | OriginPayload::Interior { base, .. }
            | OriginPayload::Subtree(base)
            | OriginPayload::AnyIndex(base) => *base,
            _ => return None,
        };
    }
}

/// The origin a pointer under `origin` keeps a loan on: the storage below a
/// mutability cast, a binder's or the receiver's projection dropped.
///
/// `None` for the static, untracked, and unsafe-any origins, which hold no
/// loan, and for an unbound slot.
pub fn loan_origin(ctx: &Context, origin: OriginKey) -> Option<OriginKey> {
    let storage = uncast(ctx, origin);
    let (root, path) = root_and_path(ctx, storage);
    match root.get(ctx) {
        OriginPayload::Local(_) => Some(storage),
        OriginPayload::Binder(_) | OriginPayload::SelfRef => Some(root),
        OriginPayload::OriginOf(id) if path.is_empty() => {
            Some(Uniqued::new(ctx, OriginPayload::Binder(*id)))
        }
        OriginPayload::Union(_) if path.is_empty() => Some(root),
        _ => None,
    }
}

/// The order of two union members, as
/// [`Origin::union`](mojito_types::origin::Origin::union) sorts them.
pub fn compare_members(ctx: &Context, left: OriginKey, right: OriginKey) -> Ordering {
    if left == right {
        return Ordering::Equal;
    }
    let (left, left_path) = root_and_path(ctx, left);
    let (right, right_path) = root_and_path(ctx, right);
    let rank = |root: OriginKey, path: &[PayloadSeg]| match root.get(ctx) {
        OriginPayload::Local(_) => 1,
        _ if !path.is_empty() => 8,
        OriginPayload::Binder(_) => 0,
        OriginPayload::Untracked(_) => 3,
        OriginPayload::Union(_) => 4,
        OriginPayload::SelfRef => 5,
        OriginPayload::Unbound => 6,
        OriginPayload::MutCast { .. } => 7,
        OriginPayload::Any(_) => 9,
        OriginPayload::OriginOf(_) => 10,
        _ => 2,
    };
    let roots = || match (left.get(ctx), right.get(ctx)) {
        (OriginPayload::Binder(left), OriginPayload::Binder(right))
        | (OriginPayload::OriginOf(left), OriginPayload::OriginOf(right))
        | (OriginPayload::Local(left), OriginPayload::Local(right)) => left.cmp(right),
        (OriginPayload::Untracked(left), OriginPayload::Untracked(right))
        | (OriginPayload::Any(left), OriginPayload::Any(right)) => {
            compare_mutability(ctx, *left, *right)
        }
        (
            OriginPayload::MutCast { operand: left, ty },
            OriginPayload::MutCast {
                operand: right,
                ty: other,
            },
        ) => compare_members(ctx, *left, *right).then_with(|| compare_mutability(ctx, *ty, *other)),
        (OriginPayload::Union(left), OriginPayload::Union(right)) => {
            left.len().cmp(&right.len()).then_with(|| {
                left.iter()
                    .zip(right)
                    .map(|(left, right)| compare_members(ctx, *left, *right))
                    .find(|ordering| ordering.is_ne())
                    .unwrap_or(Ordering::Equal)
            })
        }
        _ => rank(left, &[]).cmp(&rank(right, &[])),
    };
    rank(left, &left_path)
        .cmp(&rank(right, &right_path))
        .then_with(roots)
        .then_with(|| order::compare_paths(ctx, &left_path, &right_path))
}

/// Whether `origin` names static storage, under any mutability cast.
pub fn is_static_storage(ctx: &Context, origin: OriginKey) -> bool {
    is_static(ctx, uncast(ctx, origin))
}

/// Whether `origin` is cast to a binder's mutability.
pub fn is_symbolic_cast(ctx: &Context, origin: OriginKey) -> bool {
    let OriginPayload::MutCast { ty, .. } = origin.get(ctx) else {
        return false;
    };
    dyn_cast::<OriginType>(ctx, *ty).is_some_and(|ty| matches!(ty.0, OriginMutSlot::Expr(_)))
}

/// Whether `origin` is an origin binder, or a projection of one.
pub fn is_binder_projection(ctx: &Context, origin: OriginKey) -> bool {
    matches!(
        root_and_path(ctx, origin).0.get(ctx),
        OriginPayload::Binder(_)
    )
}

/// `path` as a diagnostic names the storage below `root`:
/// `values["element"]`, `p.items[…]`, `origin_of(t).subtree`.
pub fn path_display(ctx: &Context, root: &str, path: &[PayloadSeg]) -> String {
    let mut display = root.to_string();
    for segment in path {
        match segment {
            PayloadSeg::Field(field) => {
                display.push('.');
                display.push_str(field);
            }
            PayloadSeg::AnyIndex => display.push_str("[…]"),
            PayloadSeg::Interior(_) => {
                display.push('[');
                display.push_str(&subscript(ctx, segment));
                display.push(']');
            }
            PayloadSeg::Element(_) => {
                display.push_str(".[");
                display.push_str(&subscript(ctx, segment));
                display.push(']');
            }
            // Upstream names a subtree origin `origin_of(base).subtree`.
            PayloadSeg::Subtree => {
                display = format!("origin_of({display}).subtree");
            }
        }
    }
    display
}

/// Save `origin` in `ctx`, children first, as it is. A projection export
/// would not give back is refused by name.
pub fn import_origin(ctx: &Context, origin: &Origin) -> Result<OriginKey> {
    let node = match origin {
        Origin::Param(id) => OriginPayload::Binder(id.0),
        Origin::SelfParam => OriginPayload::SelfRef,
        Origin::Of(id) => OriginPayload::OriginOf(id.0),
        Origin::Place(place) => {
            let root = Uniqued::new(ctx, OriginPayload::Local(place.root.0));
            return project(ctx, root, &place.path);
        }
        Origin::Static => OriginPayload::Field {
            base: Uniqued::new(ctx, OriginPayload::StaticRoot),
            name: STATIC_CONSTANTS.to_string(),
        },
        Origin::Projected(base, path) => {
            if path.is_empty()
                || matches!(
                    **base,
                    Origin::Place(_) | Origin::Projected(..) | Origin::Static
                )
            {
                return input_err_noloc!(
                    "`{origin}` is no canonical projection: one holds a step, over a binder"
                );
            }
            return project(ctx, import_origin(ctx, base)?, path);
        }
        Origin::Union(members) => OriginPayload::Union(
            members
                .iter()
                .map(|member| import_origin(ctx, member))
                .collect::<Result<_>>()?,
        ),
        Origin::Untracked { mutable } => {
            OriginPayload::Untracked(origin_type(ctx, &LitOriginMut::Known(*mutable))?)
        }
        Origin::UnsafeAny { mutable } => {
            OriginPayload::Any(origin_type(ctx, &LitOriginMut::Known(*mutable))?)
        }
        Origin::MutCast(operand, mutability) => OriginPayload::MutCast {
            operand: import_origin(ctx, operand)?,
            ty: origin_type(ctx, mutability)?,
        },
        Origin::Unbound => OriginPayload::Unbound,
    };
    Ok(Uniqued::new(ctx, node))
}

/// Rebuild the origin `key` names, its expressions into `params`, raw.
pub fn export_origin(ctx: &Context, params: &ExportContext, key: OriginKey) -> Result<Origin> {
    let origin = |key: &OriginKey| export_origin(ctx, params, *key);
    Ok(match key.get(ctx) {
        OriginPayload::Binder(id) => Origin::Param(OriginParamId(*id)),
        OriginPayload::SelfRef => Origin::SelfParam,
        OriginPayload::OriginOf(id) => Origin::Of(OriginParamId(*id)),
        OriginPayload::Local(owner) => Origin::Place(OriginPlace {
            root: OwnerId(*owner),
            path: Vec::new(),
        }),
        OriginPayload::StaticRoot => {
            return input_err_noloc!(
                "`#lit.static.origin` is no origin but as `StaticConstantOrigin`'s root"
            );
        }
        OriginPayload::Field { base, name } => {
            if matches!(base.get(ctx), OriginPayload::StaticRoot) {
                if name == STATIC_CONSTANTS {
                    return Ok(Origin::Static);
                }
                return input_err_noloc!(
                    "the static origin's field `{name}` is no origin: only `{STATIC_CONSTANTS}` is"
                );
            }
            extend(origin(base)?, OriginSeg::Field(name.clone()))
        }
        OriginPayload::Element { base, index } => extend(
            origin(base)?,
            OriginSeg::Element(index.export(ctx, params)?),
        ),
        OriginPayload::Interior { base, tag } => {
            extend(origin(base)?, OriginSeg::Interior(tag.export(ctx, params)?))
        }
        OriginPayload::Subtree(base) => extend(origin(base)?, OriginSeg::Subtree),
        OriginPayload::AnyIndex(base) => extend(origin(base)?, OriginSeg::AnyIndex),
        OriginPayload::Union(members) => {
            Origin::Union(members.iter().map(origin).collect::<Result<_>>()?)
        }
        OriginPayload::Untracked(ty) => Origin::Untracked {
            mutable: known_mutability(ctx, params, *ty, "`#lit.origin.union<>`")?,
        },
        OriginPayload::Any(ty) => Origin::UnsafeAny {
            mutable: known_mutability(ctx, params, *ty, "`#lit.any.origin`")?,
        },
        OriginPayload::MutCast { operand, ty } => Origin::MutCast(
            Box::new(origin(operand)?),
            export_origin_type(ctx, params, *ty)?,
        ),
        OriginPayload::Unbound => Origin::Unbound,
    })
}

/// The `!lit.origin<m>` type of the mutability slot `mutability`.
pub(crate) fn origin_type(ctx: &Context, mutability: &LitOriginMut) -> Result<TypeHandle> {
    let slot = match mutability {
        LitOriginMut::Known(mutable) => OriginMutSlot::Known(*mutable),
        LitOriginMut::Expr(expr) => OriginMutSlot::Expr(import_key(ctx, expr)?),
    };
    Ok(OriginType::get(ctx, slot).into())
}

/// The mutability slot the `!lit.origin<m>` type `ty` holds; any other
/// type is refused.
pub(crate) fn export_origin_type(
    ctx: &Context,
    params: &ExportContext,
    ty: TypeHandle,
) -> Result<LitOriginMut> {
    let held = dyn_cast::<OriginType>(ctx, ty)
        .ok_or_else(|| input_error_noloc!("an origin's type is `!lit.origin<m>`"))?;
    Ok(match &held.0 {
        OriginMutSlot::Known(mutable) => LitOriginMut::Known(*mutable),
        OriginMutSlot::Expr(key) => LitOriginMut::Expr(export_key(ctx, params, *key)?),
    })
}

/// A slot or index as this host's `usize`.
pub(crate) fn binder_slot(slot: u64) -> Result<usize> {
    usize::try_from(slot)
        .map_err(|_| input_error_noloc!("index {slot} is beyond this host's usize"))
}

/// Whether `origin` is `StaticConstantOrigin`, the one field of the static
/// root.
fn is_static(ctx: &Context, origin: OriginKey) -> bool {
    matches!(origin.get(ctx), OriginPayload::Field { base, .. }
        if matches!(base.get(ctx), OriginPayload::StaticRoot))
}

/// `origin` as its root and the steps below it, the static origin being a
/// root.
fn root_and_path(ctx: &Context, origin: OriginKey) -> (OriginKey, Vec<PayloadSeg>) {
    let mut path = Vec::new();
    let mut root = origin;
    while !is_static(ctx, root) {
        let (base, segment) = match root.get(ctx) {
            OriginPayload::Field { base, name } => (*base, PayloadSeg::Field(name.clone())),
            OriginPayload::Element { base, index } => (*base, PayloadSeg::Element(index.clone())),
            OriginPayload::Interior { base, tag } => (*base, PayloadSeg::Interior(tag.clone())),
            OriginPayload::Subtree(base) => (*base, PayloadSeg::Subtree),
            OriginPayload::AnyIndex(base) => (*base, PayloadSeg::AnyIndex),
            _ => break,
        };
        path.push(segment);
        root = base;
    }
    path.reverse();
    (root, path)
}

/// Whether `origin` is a place, a binder, or the receiver, or a projection of
/// a binder or the receiver through interiors and elements alone, a subtree
/// its last step.
fn is_pointer_place(ctx: &Context, origin: OriginKey) -> bool {
    let (root, path) = root_and_path(ctx, origin);
    match root.get(ctx) {
        OriginPayload::Local(_) => true,
        OriginPayload::Binder(_) | OriginPayload::SelfRef => path
            .strip_suffix(&[PayloadSeg::Subtree])
            .unwrap_or(&path)
            .iter()
            .all(|segment| matches!(segment, PayloadSeg::Interior(_) | PayloadSeg::Element(_))),
        _ => false,
    }
}

/// The order of the mutabilities two `!lit.origin<m>` types hold, a known one
/// first.
fn compare_mutability(ctx: &Context, left: TypeHandle, right: TypeHandle) -> Ordering {
    let slot = |ty| dyn_cast::<OriginType>(ctx, ty).map(|ty| ty.0.clone());
    match (slot(left), slot(right)) {
        (Some(OriginMutSlot::Known(left)), Some(OriginMutSlot::Known(right))) => left.cmp(&right),
        (Some(OriginMutSlot::Known(_)), _) => Ordering::Less,
        (_, Some(OriginMutSlot::Known(_))) => Ordering::Greater,
        (Some(OriginMutSlot::Expr(left)), Some(OriginMutSlot::Expr(right))) => {
            order::compare(ctx, left, right)
        }
        _ => Ordering::Equal,
    }
}

/// Whether a union member designates storage no call site substitutes: a
/// place, or the static, an untracked, or an unsafe-any origin, under any
/// cast.
fn is_closed(ctx: &Context, member: OriginKey) -> bool {
    let mut at = uncast(ctx, member);
    loop {
        at = match at.get(ctx) {
            OriginPayload::Local(_)
            | OriginPayload::StaticRoot
            | OriginPayload::Untracked(_)
            | OriginPayload::Any(_) => return true,
            OriginPayload::Field { base, .. }
            | OriginPayload::Element { base, .. }
            | OriginPayload::Interior { base, .. }
            | OriginPayload::Subtree(base)
            | OriginPayload::AnyIndex(base) => *base,
            _ => return false,
        };
    }
}

/// The operand of the interior or element projection `segment` as its
/// member's subscript spells it; nothing for any other step.
fn subscript(ctx: &Context, segment: &PayloadSeg) -> String {
    match segment.export(ctx, &ExportContext::default()) {
        Ok(OriginSeg::Interior(tag)) => tag.subscript(),
        Ok(OriginSeg::Element(index)) => index.subscript(),
        _ => String::new(),
    }
}

/// `StaticConstantOrigin`'s field of `#lit.static.origin`.
const STATIC_CONSTANTS: &str = "__constants__";

/// `base` one step further down: a place's or a projection's path grows,
/// and any other origin becomes a projection's base.
fn extend(base: Origin, segment: OriginSeg) -> Origin {
    match base {
        Origin::Place(mut place) => {
            place.path.push(segment);
            Origin::Place(place)
        }
        Origin::Projected(base, mut path) => {
            path.push(segment);
            Origin::Projected(base, path)
        }
        base => Origin::Projected(Box::new(base), vec![segment]),
    }
}

/// `base` with `path`'s steps applied in order, each a projection node.
fn project(ctx: &Context, base: OriginKey, path: &[OriginSeg]) -> Result<OriginKey> {
    path.iter().try_fold(base, |base, segment| {
        Ok(step(ctx, base, PayloadSeg::import(ctx, segment)?))
    })
}

/// The closed mutability of a singleton's `!lit.origin<m>` type.
fn known_mutability(
    ctx: &Context,
    params: &ExportContext,
    ty: TypeHandle,
    what: &str,
) -> Result<bool> {
    match export_origin_type(ctx, params, ty)? {
        LitOriginMut::Known(mutable) => Ok(mutable),
        LitOriginMut::Expr(expr) => {
            input_err_noloc!("{what} at `!lit.origin<{expr}>` is no origin: its `mut` is closed")
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
