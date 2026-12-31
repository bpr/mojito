//! What an origin is asked, and how one is built.
//!
//! An origin is a parameter expression ([`crate::kgen::param`]) of the type
//! `!lit.origin<m>`, or `!lit.origin.set` for a set of them. Its classes are
//! upstream's ([`super::origin_attrs`], from `LITAttrs.td`), the reference to
//! an origin parameter (`#kgen.param.decl.ref`), and the hole of one a use
//! leaves to infer (`#kgen.unknown`), beside four `mojito` classes for what
//! upstream spells another way ([`crate::mojito::origin`]).
//!
//! A root's type is its declaration's, which the constructor of the root is
//! given. A projection's is its base's, a union's the `and` of its members'
//! mutabilities, and a cast's the one it casts to.
//!
//! A reference is as mutable as its origin, so an origin a reference holds at
//! another mutability than its own is a `#lit.origin.mutcast` of it
//! ([`mut_cast`]). A rule that means the place the origin names reads below the
//! cast ([`ParamKey::uncast`]). An argument is its origin too, cast to the type
//! its parameter has ([`cast_to`]).
//!
//! The order of two origins ([`order::same_origin`]) reads a root's type and a
//! cast's, so one place at two mutabilities is two origins.

use std::cmp::Ordering;

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;
/// A binding owner's number, the id a node names a local by.
pub use mojito_common::owner::OwnerId;

pub use super::origin_attrs::{
    AnyOriginAttr, ImplicitOriginRefAttr, InteriorOriginAttr, OriginElementAttr, OriginFieldAttr,
    OriginMutCastAttr, OriginSetAttr, OriginSubtreeAttr, OriginUnionAttr, StaticOriginAttr,
};
use super::types::{OriginMutSlot, OriginSetType, OriginType};
use crate::display::source;
use crate::kgen::attr_interfaces::SubElementReplacer;
use crate::kgen::param::attrs::{ParamDeclRefAttr, UnknownAttr};
use crate::kgen::param::binder::{ParamRef, signature_depth};
use crate::kgen::param::boolean::{
    as_bool, bool_constant, connective, domain_type, mutability_read, nested, read_binder, truth,
};
use crate::kgen::param::domain::{BoolDomain, bool_domain};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::param_op::ParamOp;
use crate::kgen::param::value::{PayloadValue, int_literal, spelled_constant};
use crate::kgen::param::{ParamKey, PayloadBinder, PayloadNode, order};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::types::{FuncType, GeneratorType};
pub use crate::mojito::origin::{
    AnyIndexOriginAttr, LocalOriginAttr, OriginOfAttr, SelfOriginAttr,
};
use crate::types::{dyn_cast, isa};

/// `StaticConstantOrigin`'s field of `#lit.static.origin`.
pub const STATIC_CONSTANTS: &str = "__constants__";

/// What an origin is asked.
///
/// A reader asks for the class of an origin with [`ParamKey::dyn_cast`]. The
/// methods here answer for a group of classes, or for a field most readers ask
/// of one.
impl ParamKey {
    /// Whether the key is an origin or a set of them.
    pub fn is_origin(self, ctx: &Context) -> bool {
        is_origin_type(ctx, self.ty(ctx))
    }

    /// The mutability the origin's type holds; `None` for a set's.
    pub fn mutability(self, ctx: &Context) -> Option<OriginMutSlot> {
        type_mutability(ctx, self.ty(ctx))
    }

    /// Whether the origin's type is known to be mutable.
    pub fn is_mutable(self, ctx: &Context) -> bool {
        self.mutability(ctx).and_then(|slot| slot.known()) == Some(true)
    }

    /// The mutability the origin's type holds once something solves it.
    pub fn solved_mutability(self, ctx: &Context) -> Option<OriginMutSlot> {
        self.mutability(ctx).filter(|slot| !slot.is_unsolved(ctx))
    }

    /// The owner of the local value whose storage the origin is.
    pub fn local_owner(self, ctx: &Context) -> Option<OwnerId> {
        self.dyn_cast::<LocalOriginAttr>(ctx)
            .map(|local| OwnerId(local.owner))
    }

    /// The members of a union. The untracked origin, the union of none, is no
    /// union to a reader ([`Self::is_empty_union`]).
    pub fn union_members(self, ctx: &Context) -> Option<&[Self]> {
        self.dyn_cast::<OriginUnionAttr>(ctx)
            .map(|union| union.operands.as_slice())
            .filter(|members| !members.is_empty())
    }

    /// Whether the origin is the union of none, upstream's `UntrackedOrigin`.
    pub fn is_empty_union(self, ctx: &Context) -> bool {
        self.dyn_cast::<OriginUnionAttr>(ctx)
            .is_some_and(|union| union.operands.is_empty())
    }

    /// The origin a mutability cast casts.
    pub fn cast_operand(self, ctx: &Context) -> Option<Self> {
        self.dyn_cast::<OriginMutCastAttr>(ctx)
            .map(|cast| cast.operand)
    }

    /// The index of the implicit origin of its own signature, `*[0,k]`, the
    /// origin is.
    pub fn implicit_index(self, ctx: &Context) -> Option<u32> {
        self.dyn_cast::<ImplicitOriginRefAttr>(ctx)
            .filter(|implicit| implicit.depth == 0)
            .map(|implicit| implicit.index)
    }

    /// The origin a projection projects, whatever its step.
    pub fn projection_base(self, ctx: &Context) -> Option<Self> {
        if let Some(field) = self.dyn_cast::<OriginFieldAttr>(ctx) {
            Some(field.base)
        } else if let Some(element) = self.dyn_cast::<OriginElementAttr>(ctx) {
            Some(element.base)
        } else if let Some(interior) = self.dyn_cast::<InteriorOriginAttr>(ctx) {
            Some(interior.base)
        } else if let Some(subtree) = self.dyn_cast::<OriginSubtreeAttr>(ctx) {
            Some(subtree.base)
        } else {
            self.dyn_cast::<AnyIndexOriginAttr>(ctx)
                .map(|element| element.base)
        }
    }

    /// The origin a projection projects, and its step.
    pub fn projection(self, ctx: &Context) -> Option<(Self, PayloadSeg)> {
        let segment = if let Some(field) = self.dyn_cast::<OriginFieldAttr>(ctx) {
            PayloadSeg::Field(field.field.clone())
        } else if let Some(element) = self.dyn_cast::<OriginElementAttr>(ctx) {
            PayloadSeg::Element(element.index.clone())
        } else if let Some(interior) = self.dyn_cast::<InteriorOriginAttr>(ctx) {
            PayloadSeg::Interior(interior.user_name.clone())
        } else if self.isa::<OriginSubtreeAttr>(ctx) {
            PayloadSeg::Subtree
        } else {
            PayloadSeg::AnyIndex
        };
        self.projection_base(ctx).map(|base| (base, segment))
    }

    /// The origins directly below the origin. The other parameters it reads, an
    /// element's index and an interior's name, are none.
    pub fn origin_parts(self, ctx: &Context) -> impl Iterator<Item = Self> + '_ {
        (self.operands(ctx).into_iter()).filter(|part| part.is_origin(ctx))
    }

    /// Whether no other origin is part of the origin, whose type its
    /// declaration then gives.
    pub fn is_origin_root(self, ctx: &Context) -> bool {
        self.origin_parts(ctx).next().is_none()
    }

    /// The origin below its mutability cast, and a union's over its members
    /// below theirs: what a rule that means the place reads, as upstream's
    /// `OriginType::stripMutCastAndRebind`.
    #[must_use]
    pub fn uncast(self, ctx: &Context) -> Self {
        if let Some(operand) = self.cast_operand(ctx) {
            return operand;
        }
        match self.union_members(ctx) {
            Some(members) if members.iter().any(|m| m.isa::<OriginMutCastAttr>(ctx)) => {
                union(ctx, members.iter().map(|member| member.uncast(ctx)))
            }
            _ => self,
        }
    }

    /// The root `self` is, typed `ty`, whose own type a substitution rewrote.
    /// Any other origin's type is its parts', and stays.
    #[must_use]
    pub fn root_retyped(self, ctx: &Context, ty: TypeHandle) -> Self {
        if self.ty(ctx) == ty || !self.is_origin_root(ctx) {
            return self;
        }
        self.retyped(ctx, ty)
    }

    /// The signature's own implicit origin `self` is, under the index `index`.
    /// Any other origin stays.
    #[must_use]
    pub fn renumbered(self, ctx: &Context, index: u32) -> Self {
        let Some(held) = self.dyn_cast::<ImplicitOriginRefAttr>(ctx) else {
            return self;
        };
        Self::new(
            ctx,
            ImplicitOriginRefAttr {
                index,
                ..held.clone()
            },
        )
    }
}

/// An element projection's index: upstream's typed
/// `index` operand.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadIndex {
    Known(i64),
    Expr(ParamKey),
}

/// An interior projection's tag: upstream's `userName`
/// operand, a `!kgen.string`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadTag {
    Known(String),
    Expr(ParamKey),
}

impl PayloadIndex {
    /// The index the value `index` is, known once it is a constant.
    ///
    /// # Errors
    ///
    /// A constant that is no `Int`.
    pub fn of(ctx: &Context, index: ParamKey) -> std::result::Result<Self, ParamError> {
        if !index.is_constant(ctx) {
            return Ok(Self::Expr(index));
        }
        element_index(ctx, index)
            .map(Self::Known)
            .ok_or_else(|| operand_mismatch(ctx, "_get_element", LangItem::Int, index))
    }
}

impl PayloadTag {
    /// The tag the value `tag` is, known once it is a constant.
    ///
    /// # Errors
    ///
    /// A constant that is no string.
    pub fn of(ctx: &Context, tag: ParamKey) -> std::result::Result<Self, ParamError> {
        match tag.value(ctx) {
            None => Ok(Self::Expr(tag)),
            Some(PayloadValue::Str(tag)) => Ok(Self::Known(tag.clone())),
            Some(_) => Err(operand_mismatch(
                ctx,
                "_get_owned_interior",
                LangItem::StringLiteral,
                tag,
            )),
        }
    }
}

/// One projection step, held apart from its base.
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

impl OriginMutSlot {
    /// The mutability of a closed slot.
    pub const fn known(&self) -> Option<bool> {
        match self {
            Self::Known(mutable) => Some(*mutable),
            Self::Expr(_) => None,
        }
    }

    /// The mutability a call's argument decides, `!lit.origin<?>`.
    pub fn unsolved(ctx: &Context) -> Self {
        Self::Expr(UnknownAttr::get(ctx, domain_type(ctx, BoolDomain::Bool)))
    }

    /// Whether a call's argument decides it ([`Self::unsolved`]).
    pub fn is_unsolved(&self, ctx: &Context) -> bool {
        matches!(self, Self::Expr(read) if read.isa::<UnknownAttr>(ctx))
    }

    /// The mutability the `mut=` parameter `binder` decides.
    pub fn of_binder(ctx: &Context, binder: &PayloadBinder) -> Self {
        Self::Expr(mutability_read(ctx, binder))
    }

    /// The one declared parameter the slot reads, the `mut=` binder that
    /// decides it.
    pub fn binder<'c>(&self, ctx: &'c Context) -> Option<&'c PayloadBinder> {
        match self {
            Self::Expr(read) => read_binder(ctx, *read),
            Self::Known(_) => None,
        }
    }

    /// Whether the slot reads one declared parameter ([`Self::binder`]).
    pub fn reads_binder(&self, ctx: &Context) -> bool {
        self.binder(ctx).is_some()
    }

    /// The `Bool` the slot is, as a `Pointer`'s `mut` argument holds it.
    pub fn argument(&self, ctx: &Context) -> ParamKey {
        match self {
            Self::Known(mutable) => bool_constant(ctx, BoolDomain::Bool, *mutable),
            Self::Expr(read) => *read,
        }
    }

    /// The slot the `Bool` `argument` decides, a `!kgen.scalar<bool>` storage
    /// read as the `Bool` it creates. `None` for a value of another type.
    pub fn of_argument(ctx: &Context, argument: ParamKey) -> Option<Self> {
        reference_mutability(ctx, argument).or_else(|| {
            let read = as_bool(ctx, argument);
            let open = !matches!(read.node(ctx), Some(PayloadNode::Constant(_)));
            (open && bool_domain(ctx, read.ty(ctx)) == Some(BoolDomain::Bool))
                .then_some(Self::Expr(read))
        })
    }

    /// Whether two slots are one mutability, whatever spells the parameters
    /// they read.
    pub fn is_same(&self, ctx: &Context, other: &Self) -> bool {
        match (self, other) {
            (Self::Known(left), Self::Known(right)) => left == right,
            (Self::Expr(left), Self::Expr(right)) => order::same(ctx, *left, *right),
            _ => false,
        }
    }

    /// The mutability of a union of an origin as mutable as this slot and one
    /// as mutable as `other`: the `and` of the two, as upstream's
    /// `OriginUnionAttr::get` computes it. `None` when either is no `Bool`.
    pub fn and(&self, ctx: &Context, other: &Self) -> Option<Self> {
        if self.is_same(ctx, other) {
            return Some(self.clone());
        }
        let operands = [self.argument(ctx), other.argument(ctx)];
        connective(ctx, ParamOp::BoolAnd, &operands)
            .ok()
            .and_then(|both| Self::of_argument(ctx, both))
    }
}

/// The slot a reference as mutable as `mutability` holds.
///
/// `mutability` is a `Bool`, or the `!kgen.scalar<bool>` storage of one. The
/// slot is a known one, a binder's read in the one form a reference holds it
/// ([`mutability_read`]), or the `and` of a union's members' ([`union`]). `None`
/// for any other parameter.
pub fn reference_mutability(ctx: &Context, mutability: ParamKey) -> Option<OriginMutSlot> {
    let read = as_bool(ctx, mutability);
    if let Some(known) = truth(ctx, read) {
        return Some(OriginMutSlot::Known(known));
    }
    match read_binder(ctx, read) {
        Some(binder) => Some(OriginMutSlot::of_binder(ctx, binder)),
        None => nested(ctx, ParamOp::BoolAnd, read).map(|_| OriginMutSlot::Expr(read)),
    }
}

/// The origin of the storage `owner` holds, as mutable as its declaration.
pub fn owner_origin(ctx: &Context, owner: OwnerId, mutability: OriginMutSlot) -> ParamKey {
    let ty = OriginType::get(ctx, mutability).into();
    ParamKey::new(ctx, LocalOriginAttr { owner: owner.0, ty })
}

/// The origin the origin parameter `binder` stands for, whose declaration gives
/// it the type `ty`.
pub fn binder_origin(ctx: &Context, binder: &ParamRef, ty: TypeHandle) -> ParamKey {
    ParamDeclRefAttr::get(ctx, PayloadBinder::from_ref(binder), ty)
}

/// The origin of an abstract signature's receiver, as mutable as its convention
/// makes it.
pub fn self_origin(ctx: &Context, mutability: OriginMutSlot) -> ParamKey {
    let ty = OriginType::get(ctx, mutability).into();
    ParamKey::new(ctx, SelfOriginAttr { ty })
}

/// The implicit origin `*[depth,index]` of an argument as mutable as
/// `mutability`.
pub fn implicit_origin(
    ctx: &Context,
    depth: u32,
    index: u32,
    mutability: OriginMutSlot,
) -> ParamKey {
    let ty = OriginType::get(ctx, mutability).into();
    ParamKey::new(ctx, ImplicitOriginRefAttr { depth, index, ty })
}

/// The origin a use leaves to infer, of a parameter of the type `ty`.
pub fn unbound_origin(ctx: &Context, ty: TypeHandle) -> ParamKey {
    UnknownAttr::get(ctx, ty)
}

/// The unsafe-any origin, upstream's `AnyOrigin`, as mutable as `mutability`.
pub fn any_origin(ctx: &Context, mutability: OriginMutSlot) -> ParamKey {
    let ty = OriginType::get(ctx, mutability).into();
    ParamKey::new(ctx, AnyOriginAttr { ty })
}

/// The origin of storage the check does not track, upstream's
/// `UntrackedOrigin`, as mutable as `mutability`.
pub fn untracked_at(ctx: &Context, mutability: OriginMutSlot) -> ParamKey {
    let ty = OriginType::get(ctx, mutability).into();
    ParamKey::new(
        ctx,
        OriginUnionAttr {
            operands: Vec::new(),
            ty,
        },
    )
}

/// Whether `ty` is the type of an origin or of a set of them.
pub fn is_origin_type(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<OriginType>(ctx, ty) || isa::<OriginSetType>(ctx, ty)
}

/// The mutability the origin type `ty` holds; `None` for a type that is no
/// `!lit.origin<m>`.
pub fn type_mutability(ctx: &Context, ty: TypeHandle) -> Option<OriginMutSlot> {
    dyn_cast::<OriginType>(ctx, ty).map(|ty| ty.0.clone())
}

/// The origin parameter `origin` is; `None` for any other origin, a
/// projection of one included ([`projected_binder`]).
pub fn origin_parameter(ctx: &Context, origin: ParamKey) -> Option<ParamRef> {
    origin.decl_ref(ctx)?.reference().ok()
}

/// The declared parameter `key` names: the one it is a reference to, or the
/// origin parameter it is `origin_of`.
pub fn named_parameter(ctx: &Context, key: ParamKey) -> Option<&PayloadBinder> {
    key.decl_ref(ctx)
        .or_else(|| key.dyn_cast::<OriginOfAttr>(ctx).map(|named| &named.binder))
}

/// `key`, which names a declared parameter ([`named_parameter`]), naming
/// `binder` at the type `ty`.
pub fn naming(ctx: &Context, key: ParamKey, binder: PayloadBinder, ty: TypeHandle) -> ParamKey {
    if key.isa::<OriginOfAttr>(ctx) {
        ParamKey::new(ctx, OriginOfAttr { binder, ty })
    } else {
        ParamDeclRefAttr::get(ctx, binder, ty)
    }
}

/// `origin_of` a place whose reference is at `origin`: an [`OriginOfAttr`] over
/// an origin binder, and any other origin itself.
pub fn origin_of(ctx: &Context, origin: ParamKey) -> ParamKey {
    origin.decl_ref(ctx).map_or(origin, |binder| {
        let (binder, ty) = (binder.clone(), origin.ty(ctx));
        ParamKey::new(ctx, OriginOfAttr { binder, ty })
    })
}

/// The origin parameter `origin` is `origin_of`: [`origin_of`]'s inverse, and
/// any other origin itself.
pub fn storage_of(ctx: &Context, origin: ParamKey) -> ParamKey {
    origin
        .dyn_cast::<OriginOfAttr>(ctx)
        .map_or(origin, |named| {
            ParamDeclRefAttr::get(ctx, named.binder.clone(), named.ty)
        })
}

/// `origin` cast to `mutability`, upstream's `OriginMutCastAttr::get`.
///
/// - An origin already as mutable is itself, and a cast of a cast is one of the
///   origin below it.
/// - An untracked or unsafe-any origin takes the mutability.
/// - A union takes the cast on each member.
/// - An unbound slot stays unbound.
pub fn mut_cast(ctx: &Context, origin: ParamKey, mutability: OriginMutSlot) -> ParamKey {
    let operand = origin.uncast(ctx);
    if (operand.mutability(ctx)).is_some_and(|own| own.is_same(ctx, &mutability)) {
        return operand;
    }
    let ty = OriginType::get(ctx, mutability).into();
    if operand.isa::<UnknownAttr>(ctx) || is_untracked(ctx, operand) {
        return operand.retyped(ctx, ty);
    }
    if let Some(members) = operand.union_members(ctx) {
        let cast = |member: &ParamKey| cast_to(ctx, *member, ty);
        let operands = members.iter().map(cast).collect();
        return ParamKey::new(ctx, OriginUnionAttr { operands, ty });
    }
    ParamKey::new(ctx, OriginMutCastAttr { operand, ty })
}

/// `origin` cast to the mutability the origin type `ty` holds ([`mut_cast`]),
/// and `origin` itself for a type that is no `!lit.origin<m>`.
pub fn cast_to(ctx: &Context, origin: ParamKey, ty: TypeHandle) -> ParamKey {
    if isa::<OriginSetType>(ctx, ty) {
        return origin_set(ctx, [origin]);
    }
    type_mutability(ctx, ty).map_or(origin, |mutability| mut_cast(ctx, origin, mutability))
}

/// The set of `origins`, upstream's `OriginSetAttr::get`.
///
/// Each member is held without its cast, a union by its members. They sort by
/// mutability, then as a union's do, and lose their duplicates. A set of one
/// set is that set.
pub fn origin_set(ctx: &Context, origins: impl IntoIterator<Item = ParamKey>) -> ParamKey {
    let set: TypeHandle = OriginSetType::get(ctx).into();
    let mut members = Vec::new();
    for origin in origins {
        let origin = origin.uncast(ctx);
        if origin.isa::<UnknownAttr>(ctx) {
            return unbound_origin(ctx, set);
        }
        match origin.union_members(ctx) {
            Some(inner) => members.extend(inner.iter().map(|member| member.uncast(ctx))),
            None => members.push(origin),
        }
    }
    members.sort_by(|left, right| compare_in_set(ctx, *left, *right));
    members.dedup_by(|left, right| compare_in_set(ctx, *left, *right).is_eq());
    match members[..] {
        [member] if member.ty(ctx) == set => member,
        _ => ParamKey::new(
            ctx,
            OriginSetAttr {
                operands: members,
                ty: set,
            },
        ),
    }
}

/// The union of `origins`, upstream's `OriginUnionAttr::get`.
///
/// Nested unions flatten, and the union is as mutable as the `and` of its
/// members, which casts each to it. The members sort and lose their duplicates,
/// and a member absorbs the elements projected from it, whatever each is cast
/// to. One member is that member.
pub fn union(ctx: &Context, origins: impl IntoIterator<Item = ParamKey>) -> ParamKey {
    let mut members = Vec::new();
    for origin in origins {
        match origin.union_members(ctx) {
            Some(inner) => members.extend(inner),
            None => members.push(origin),
        }
    }
    if let [member] = members[..] {
        return member;
    }
    let ty = union_type(ctx, &members);
    // Each member below its cast, and the member of the union.
    let mut members: Vec<(ParamKey, ParamKey)> = (members.into_iter())
        .map(|member| (member.uncast(ctx), cast_to(ctx, member, ty)))
        .collect();
    members.sort_by(|(left, _), (right, _)| compare_members(ctx, *left, *right));
    members.dedup_by(|(left, _), (right, _)| compare_members(ctx, *left, *right).is_eq());
    let element_base = |place: &ParamKey| {
        place
            .dyn_cast::<OriginElementAttr>(ctx)
            .map(|element| element.base)
    };
    let is_member = |base: ParamKey| {
        (members.iter()).any(|(place, _)| compare_members(ctx, *place, base).is_eq())
    };
    let kept: Vec<ParamKey> = (members.iter())
        .filter(|(place, _)| {
            !std::iter::successors(element_base(place), element_base).any(is_member)
        })
        .map(|(_, member)| *member)
        .collect();
    match kept[..] {
        [member] => member,
        _ => ParamKey::new(ctx, OriginUnionAttr { operands: kept, ty }),
    }
}

/// The origin `origin` over its replaced parts, MLIR's `replaceSubElements`.
///
/// A root's type is replaced as any other type is. A projection whose base
/// became an origin naming no tracked storage is that origin, which has no
/// region to project.
pub(crate) fn replace_origin_parts(
    ctx: &Context,
    origin: ParamKey,
    walk: &mut dyn SubElementReplacer,
) -> std::result::Result<ParamKey, ParamError> {
    let each = |walk: &mut dyn SubElementReplacer, members: &[ParamKey]| {
        (members.iter())
            .map(|member| walk.param(*member))
            .collect::<std::result::Result<Vec<_>, _>>()
    };
    if let Some(members) = origin.union_members(ctx) {
        let members = union_operands(ctx, origin, members);
        let replaced = each(walk, &members)?;
        return Ok(if replaced == members {
            origin
        } else {
            union(ctx, replaced)
        });
    }
    if let Some(OriginSetAttr { operands, .. }) = origin.dyn_cast(ctx) {
        let replaced = each(walk, operands)?;
        return Ok(if replaced == *operands {
            origin
        } else {
            origin_set(ctx, replaced)
        });
    }
    if let Some(OriginMutCastAttr { operand, ty }) = origin.dyn_cast(ctx) {
        let (replaced, cast) = (walk.param(*operand)?, walk.ty(*ty)?);
        return Ok(if (replaced, cast) == (*operand, *ty) {
            origin
        } else {
            cast_to(ctx, replaced, cast)
        });
    }
    let Some((base, segment)) = origin.projection(ctx) else {
        let ty = walk.ty(origin.ty(ctx))?;
        return Ok(origin.root_retyped(ctx, ty));
    };
    let replaced = walk.param(base)?;
    let step = match &segment {
        PayloadSeg::Element(PayloadIndex::Expr(key)) => {
            PayloadSeg::Element(PayloadIndex::of(ctx, walk.param(*key)?)?)
        }
        PayloadSeg::Interior(PayloadTag::Expr(key)) => {
            PayloadSeg::Interior(PayloadTag::of(ctx, walk.param(*key)?)?)
        }
        closed => closed.clone(),
    };
    Ok(if replaced == base && step == segment {
        origin
    } else {
        projected(ctx, replaced, &step).unwrap_or(replaced)
    })
}

/// The members of the union `origin`, as a rewrite of the union reads them:
/// below the casts the union gave them, since it casts what replaces them.
///
/// A union something else cast keeps its members' casts.
pub fn union_operands(ctx: &Context, origin: ParamKey, members: &[ParamKey]) -> Vec<ParamKey> {
    let bare: Vec<_> = members.iter().map(|member| member.uncast(ctx)).collect();
    if union_type(ctx, &bare) == origin.ty(ctx) {
        bare
    } else {
        members.to_vec()
    }
}

/// `origin` with each part `rule` answers for replaced, a union that holds one
/// canonical again and a projection re-applied below its new base.
///
/// A projection whose base became an origin naming no tracked storage is that
/// origin. The parameters a part reads stay.
pub fn replace_origins(
    ctx: &Context,
    origin: ParamKey,
    rule: &dyn Fn(ParamKey) -> Option<ParamKey>,
) -> ParamKey {
    // The walk refuses nothing the rule does not.
    try_replace_origins(ctx, origin, &|part| Ok(rule(part))).unwrap_or(origin)
}

/// [`replace_origins`] by a rule that may refuse a part.
///
/// # Errors
///
/// What `rule` refuses.
pub fn try_replace_origins(
    ctx: &Context,
    origin: ParamKey,
    rule: &dyn Fn(ParamKey) -> std::result::Result<Option<ParamKey>, String>,
) -> std::result::Result<ParamKey, String> {
    Replacing::new(ctx, &OriginParts(rule))
        .param(origin)
        .map_err(|error| match error {
            ParamError::Unsupported(refused) => refused,
            error => error.to_string(),
        })
}

/// `origin` with each implicit origin `*[0,k]` it names replaced by the operand
/// `value` gives for `k`.
///
/// Upstream's `substituteImplicitOriginsIntoValues` replaces it in a callee's
/// signature. One `value` leaves open keeps naming its argument, and an implicit
/// origin of an enclosing signature is not this one's.
pub fn substitute_implicit(
    ctx: &Context,
    origin: ParamKey,
    value: &dyn Fn(u32) -> Option<ParamKey>,
) -> ParamKey {
    replace_origins(ctx, origin, &|part| {
        part.implicit_index(ctx).and_then(value)
    })
}

/// `ty`, an input or the result of a signature, in the same signature behind
/// `leading` more implicit origins: each implicit origin `*[0,k]` it names is
/// `*[0,k + leading]`. A function type's are its own.
///
/// # Errors
///
/// As [`Replacing::ty`].
pub fn behind_implicit(
    ctx: &Context,
    ty: TypeHandle,
    leading: u32,
) -> std::result::Result<TypeHandle, ParamError> {
    Replacing::new(ctx, &BehindImplicit(leading)).ty(ty)
}

/// `base` with each step of `path` projected in turn ([`projected`]), and
/// `base` itself where it names no storage to project.
pub fn reprojected(ctx: &Context, base: ParamKey, path: &[PayloadSeg]) -> ParamKey {
    path.iter()
        .try_fold(base, |base, segment| projected(ctx, base, segment))
        .unwrap_or(base)
}

/// Whether two origins may designate overlapping storage, upstream's
/// `originsOverlap`.
///
/// An untracked or unsafe-any origin may designate any.
pub fn overlaps(ctx: &Context, left: ParamKey, right: ParamKey) -> bool {
    if let Some(operand) = left.cast_operand(ctx) {
        return overlaps(ctx, operand, right);
    }
    if let Some(operand) = right.cast_operand(ctx) {
        return overlaps(ctx, left, operand);
    }
    if let Some(members) = left.union_members(ctx) {
        return members.iter().any(|member| overlaps(ctx, *member, right));
    }
    if let Some(members) = right.union_members(ctx) {
        return members.iter().any(|member| overlaps(ctx, left, *member));
    }
    if let Some(((owner, path), (other, beside))) =
        place_parts(ctx, left).zip(place_parts(ctx, right))
    {
        return owner == other && paths_overlap(ctx, &path, &beside);
    }
    let (left, right) = (root_and_path(ctx, left).0, root_and_path(ctx, right).0);
    if let (Some(left), Some(right)) = (left.decl_ref(ctx), right.decl_ref(ctx)) {
        return left.is_same(right);
    }
    let both = |is: &dyn Fn(ParamKey) -> bool| is(left) && is(right);
    both(&|origin| origin.isa::<SelfOriginAttr>(ctx))
        || both(&|origin| is_static(ctx, origin))
        || is_untracked(ctx, left)
        || is_untracked(ctx, right)
}

/// What would make two storage places disjoint, as upstream's
/// `OriginPath::mayOverlap` compares accesses.
///
/// `None` when they are disjoint, or either is no place. Otherwise the pairs
/// of element indices any one of which being unequal makes them disjoint
/// (`t[i][j]` and `t[k][l]` when `i != k` or `j != l`), empty when no such
/// condition would. The comparison stops where either path ends: an access to
/// a place covers all below it.
pub fn may_overlap(
    ctx: &Context,
    left: ParamKey,
    right: ParamKey,
) -> Option<Vec<(PayloadIndex, PayloadIndex)>> {
    let ((owner, path), (other, beside)) = place_parts(ctx, left).zip(place_parts(ctx, right))?;
    (owner == other)
        .then(|| unequal_indices(ctx, &path, &beside))
        .flatten()
}

/// Whether `origin` projects an owned interior whose tag an instantiation
/// decides, through unions and casts: upstream's
/// `#lit.interior.origin<o, name.value>`, which it rejects where a call result
/// names it.
pub fn has_parametric_interior(ctx: &Context, origin: ParamKey) -> bool {
    let (root, path) = root_and_path(ctx, origin);
    let parametric = |step: &PayloadSeg| matches!(step, PayloadSeg::Interior(PayloadTag::Expr(_)));
    path.iter().any(parametric)
        || (root.cast_operand(ctx).as_slice().iter())
            .chain(root.union_members(ctx).unwrap_or_default())
            .any(|part| has_parametric_interior(ctx, *part))
}

/// Append each of `values` to `origins` that is not among them.
pub fn append_origins(
    ctx: &Context,
    origins: &mut Vec<ParamKey>,
    values: impl IntoIterator<Item = ParamKey>,
) {
    for value in values {
        if !origins
            .iter()
            .any(|present| order::same_origin(ctx, *present, value))
        {
            origins.push(value);
        }
    }
}

/// Whether `origin` names no storage the check tracks: the untracked empty
/// union, or the unsafe-any origin.
pub fn is_untracked(ctx: &Context, origin: ParamKey) -> bool {
    origin.is_empty_union(ctx) || origin.isa::<AnyOriginAttr>(ctx)
}

/// `origin` without its trailing subtree projection: the storage identity the
/// projection refines rather than changes.
pub fn without_subtree(ctx: &Context, origin: ParamKey) -> ParamKey {
    origin
        .dyn_cast::<OriginSubtreeAttr>(ctx)
        .map_or(origin, |subtree| subtree.base)
}

/// `base` one projection step further down, through unions and casts, the
/// projection of `origin_of(o)` being `o`'s. `None` below a subtree and
/// below an origin that names no tracked storage.
pub fn projected(ctx: &Context, base: ParamKey, segment: &PayloadSeg) -> Option<ParamKey> {
    let base = storage_of(ctx, base);
    if let Some(members) = base.union_members(ctx) {
        return members
            .iter()
            .map(|member| projected(ctx, *member, segment))
            .collect::<Option<Vec<_>>>()
            .map(|members| union(ctx, members));
    }
    if let Some(operand) = base.cast_operand(ctx) {
        let mutability = base.mutability(ctx)?;
        return projected(ctx, operand, segment).map(|origin| mut_cast(ctx, origin, mutability));
    }
    let is_whole = base.isa::<OriginSubtreeAttr>(ctx)
        || base.isa::<StaticOriginAttr>(ctx)
        || base.isa::<UnknownAttr>(ctx)
        || is_untracked(ctx, base)
        || is_static(ctx, base);
    (!is_whole).then(|| step(ctx, base, segment.clone()))
}

/// The mutability `origin` alone decides: a known cast's, `false` for the
/// static origin, and an untracked or unsafe-any origin's. `None` where the
/// storage it names, or a binder, decides it.
pub fn static_mutability(ctx: &Context, origin: ParamKey) -> Option<bool> {
    if origin.isa::<OriginMutCastAttr>(ctx) || is_untracked(ctx, origin) {
        origin.mutability(ctx)?.known()
    } else if origin.union_members(ctx).is_some() {
        cast_parts(ctx, origin)?.1.known()
    } else {
        is_static(ctx, origin).then_some(false)
    }
}

/// Whether a pointer or a reference can hold `origin`: any single origin a use
/// does not leave to infer, and so neither a set nor an unbound one.
pub fn is_held_by_pointer(ctx: &Context, origin: ParamKey) -> bool {
    origin.mutability(ctx).is_some() && !origin.isa::<UnknownAttr>(ctx)
}

/// Whether `origin` is `root` or a field or element projection of it at any
/// depth, upstream's `isSpecializedOriginWithin`.
///
/// An interior, a subtree, or an index no identity holds is within only
/// itself, on either side. A union's members and a mutability cast's operand
/// are the callers' to pair.
pub fn is_specialized_within(ctx: &Context, origin: ParamKey, root: ParamKey) -> bool {
    if order::same_origin(ctx, origin, root) {
        return true;
    }
    let opaque = |origin: ParamKey| {
        origin.isa::<InteriorOriginAttr>(ctx)
            || origin.isa::<OriginSubtreeAttr>(ctx)
            || origin.isa::<AnyIndexOriginAttr>(ctx)
            || origin.isa::<AnyOriginAttr>(ctx)
    };
    if opaque(origin) || opaque(root) {
        return false;
    }
    let base = |origin: &ParamKey| {
        let element = origin.dyn_cast::<OriginElementAttr>(ctx);
        element.map(|element| element.base).or_else(|| {
            (origin.dyn_cast::<OriginFieldAttr>(ctx))
                .filter(|_| !is_static(ctx, *origin))
                .map(|field| field.base)
        })
    };
    std::iter::successors(base(&origin), base).any(|base| order::same_origin(ctx, base, root))
}

/// Whether the origin argument `origin` satisfies the slot `expected` when a
/// struct type converts to another, upstream's `OriginType::covers`.
///
/// - An unbound slot takes any origin.
/// - A place or a binder takes itself and its field and element projections
///   ([`is_specialized_within`]), and a subtree also the storage it projects.
/// - An untracked or unsafe-any slot takes any origin but an unbound one, and
///   a union what one of its members takes, the origin cast as the union casts
///   its members among them.
/// - Any other mutability cast is an origin of its own, which only a cast to the same
///   mutability satisfies.
pub fn coerces_to(ctx: &Context, origin: ParamKey, expected: ParamKey) -> bool {
    let is_unbound = |origin: ParamKey| origin.isa::<UnknownAttr>(ctx);
    if is_unbound(expected) || is_specialized_within(ctx, origin, expected) {
        return true;
    }
    let (storage, slot) = (reduced(ctx, origin), reduced(ctx, expected));
    if (storage, slot) != (origin, expected) {
        return coerces_to(ctx, storage, slot);
    }
    if let Some(slot) = expected.cast_operand(ctx) {
        return origin.cast_operand(ctx).is_some_and(|operand| {
            order::same_type(ctx, origin.ty(ctx), expected.ty(ctx))
                && coerces_to(ctx, operand, slot)
        });
    }
    if is_untracked(ctx, expected) {
        return !is_unbound(origin);
    }
    if let Some(members) = expected.union_members(ctx) {
        if let Some(held) = origin.union_members(ctx) {
            return held.iter().all(|member| coerces_to(ctx, *member, expected));
        }
        let held = [origin, cast_to(ctx, origin, expected.ty(ctx))];
        let admits = |member: &ParamKey| held.iter().any(|held| coerces_to(ctx, *held, *member));
        return !is_unbound(origin) && members.iter().any(admits);
    }
    (expected.dyn_cast::<OriginSubtreeAttr>(ctx)).is_some_and(|subtree| {
        !origin.isa::<OriginSubtreeAttr>(ctx) && order::same_origin(ctx, origin, subtree.base)
    })
}

/// Whether a pointer or a reference under `held` converts to one under
/// `expected`, each typed by its mutability.
///
/// - A union takes any origin within it that is at least as mutable.
/// - An unsafe-any origin takes any origin at least as mutable, where its own
///   mutability is known.
/// - An immutable origin takes its own storage at any mutability, and the
///   immutable untracked one any untracked origin.
/// - Any other takes its own storage, or a field or an element of it, at its
///   own mutability.
pub fn provenance_coerces(ctx: &Context, held: ParamKey, expected: ParamKey) -> bool {
    let same = || order::same_origin(ctx, held, expected);
    let parts = |origin: ParamKey| {
        let mutability = origin.mutability(ctx)?;
        is_held_by_pointer(ctx, origin).then(|| (storage_of(ctx, origin.uncast(ctx)), mutability))
    };
    let Some((origin, own)) = parts(held) else {
        return same();
    };
    let as_mutable = |slot: &OriginMutSlot| {
        let ty = |slot: &OriginMutSlot| OriginType::get(ctx, slot.clone()).into();
        order::same_type(ctx, ty(&own), ty(slot))
    };
    let storage = expected.uncast(ctx);
    if storage.union_members(ctx).is_some() {
        return coerces_to(ctx, origin, storage)
            && expected
                .mutability(ctx)
                .is_some_and(|slot| slot == OriginMutSlot::Known(false) || as_mutable(&slot));
    }
    match parts(expected) {
        Some((slot, _)) if slot.isa::<AnyOriginAttr>(ctx) => match static_mutability(ctx, slot) {
            Some(mutable) => !mutable || own.known() == Some(true),
            None => same(),
        },
        Some((slot, mutability)) if origin.union_members(ctx).is_none() => {
            let within = is_specialized_within(ctx, origin, slot)
                && (mutability == OriginMutSlot::Known(false) || as_mutable(&mutability));
            within
                || origin.is_empty_union(ctx)
                    && slot.is_empty_union(ctx)
                    && static_mutability(ctx, slot) == Some(false)
        }
        _ => same(),
    }
}

/// `origin` with each `origin_of(o)` the binder `o` it is the storage of,
/// through unions, casts, and projections: what a conversion compares.
pub fn reduced(ctx: &Context, origin: ParamKey) -> ParamKey {
    if let Some(members) = origin.union_members(ctx) {
        let storage: Vec<ParamKey> = members.iter().map(|member| reduced(ctx, *member)).collect();
        return if storage == members {
            origin
        } else {
            union(ctx, storage)
        };
    }
    if let Some(operand) = origin.cast_operand(ctx) {
        let storage = reduced(ctx, operand);
        return match origin.mutability(ctx) {
            Some(mutability) if storage != operand => mut_cast(ctx, storage, mutability),
            _ => origin,
        };
    }
    let Some((base, segment)) = origin.projection(ctx) else {
        return storage_of(ctx, origin);
    };
    let storage = reduced(ctx, base);
    if storage == base {
        origin
    } else {
        step(ctx, storage, segment)
    }
}

/// Whether a pointer under `origin` holds a loan on the storage it names,
/// below a mutability cast.
///
/// A place, a binder, the receiver, and a union of closed origins do, and so
/// does an interior or element projection of a binder or the receiver, a
/// subtree its last step alone. The static, untracked, and unsafe-any origins
/// hold none, and no pointer holds any other form.
pub fn holds_loan(ctx: &Context, origin: ParamKey) -> bool {
    let mut at = origin.uncast(ctx);
    let mut projected = false;
    let mut held = true;
    while let Some(base) = at.projection_base(ctx) {
        if at.isa::<OriginSubtreeAttr>(ctx) {
            held &= !projected;
        } else if at.isa::<OriginFieldAttr>(ctx) || at.isa::<AnyIndexOriginAttr>(ctx) {
            held = false;
        }
        projected = true;
        at = base;
    }
    let is_closed_union = || {
        (at.union_members(ctx))
            .is_some_and(|members| members.iter().all(|member| is_closed(ctx, *member)))
    };
    at.isa::<LocalOriginAttr>(ctx)
        || held && is_signature_root(ctx, at)
        || !projected && (at.isa::<OriginOfAttr>(ctx) || is_closed_union())
}

/// The origin of a pointer or a reference into static storage at `mutable`:
/// upstream's `StaticConstantOrigin`, which is immutable, and at `mutable` its
/// `unsafe_mut_cast[True]()`.
pub fn static_at(ctx: &Context, mutable: bool) -> ParamKey {
    let immutable = OriginType::get(ctx, OriginMutSlot::Known(false)).into();
    let root = ParamKey::new(ctx, StaticOriginAttr { ty: immutable });
    let storage = step(ctx, root, PayloadSeg::Field(STATIC_CONSTANTS.to_string()));
    mut_cast(ctx, storage, OriginMutSlot::Known(mutable))
}

/// The origin of storage the check does not track, at `mutable`: upstream's
/// `UntrackedOrigin`.
pub fn untracked(ctx: &Context, mutable: bool) -> ParamKey {
    untracked_at(ctx, OriginMutSlot::Known(mutable))
}

/// `base` with the step `segment` applied, whatever it names, of `base`'s type.
///
/// [`projected`] is the projection a program spells.
pub fn step(ctx: &Context, base: ParamKey, segment: PayloadSeg) -> ParamKey {
    let ty = base.ty(ctx);
    match segment {
        PayloadSeg::Field(field) => ParamKey::new(ctx, OriginFieldAttr { base, field, ty }),
        PayloadSeg::AnyIndex => ParamKey::new(ctx, AnyIndexOriginAttr { base, ty }),
        PayloadSeg::Element(index) => ParamKey::new(ctx, OriginElementAttr { base, index, ty }),
        PayloadSeg::Interior(user_name) => ParamKey::new(
            ctx,
            InteriorOriginAttr {
                base,
                user_name,
                ty,
            },
        ),
        PayloadSeg::Subtree => ParamKey::new(ctx, OriginSubtreeAttr { base, ty }),
    }
}

/// `base` with each step of `path` applied in turn ([`step`]).
pub fn stepped(
    ctx: &Context,
    base: ParamKey,
    path: impl IntoIterator<Item = PayloadSeg>,
) -> ParamKey {
    path.into_iter()
        .fold(base, |base, segment| step(ctx, base, segment))
}

/// The storage places `origin` names, in order: itself, or a union's
/// members, below their mutability casts.
pub fn places(ctx: &Context, origin: ParamKey) -> Vec<ParamKey> {
    if let Some(operand) = origin.cast_operand(ctx) {
        return places(ctx, operand);
    }
    match origin.union_members(ctx) {
        Some(members) => (members.iter())
            .flat_map(|member| places(ctx, *member))
            .collect(),
        None if place_owner(ctx, origin).is_some() => vec![origin],
        None => Vec::new(),
    }
}

/// The index of each implicit origin of its own signature `origin` names,
/// `*[0,k]`, below unions, casts, and projections.
pub fn implicit_origins(ctx: &Context, origin: ParamKey) -> Vec<u32> {
    let (root, _) = root_and_path(ctx, origin);
    if let Some(operand) = root.cast_operand(ctx) {
        return implicit_origins(ctx, operand);
    }
    match root.union_members(ctx) {
        Some(members) => (members.iter())
            .flat_map(|member| implicit_origins(ctx, *member))
            .collect(),
        None => root.implicit_index(ctx).into_iter().collect(),
    }
}

/// The owner of the storage place `origin` is, and its steps below it.
///
/// `None` for an origin that is no place: a union, a cast, a binder's, or one
/// no owner roots.
pub fn place_parts(ctx: &Context, origin: ParamKey) -> Option<(OwnerId, Vec<PayloadSeg>)> {
    let (root, path) = root_and_path(ctx, origin);
    root.local_owner(ctx).map(|owner| (owner, path))
}

/// Whether `origin` designates one place, a local or the receiver or a
/// projection of one, rather than the elements an interior holds.
pub fn single_place(ctx: &Context, origin: ParamKey) -> bool {
    let (root, path) = root_and_path(ctx, origin.uncast(ctx));
    let place = root.isa::<LocalOriginAttr>(ctx) || root.isa::<SelfOriginAttr>(ctx);
    place && !matches!(path.last(), Some(PayloadSeg::Interior(_)))
}

/// The owner of the storage place `origin` is ([`place_parts`]).
pub fn place_owner(ctx: &Context, origin: ParamKey) -> Option<OwnerId> {
    projected_root(ctx, origin).local_owner(ctx)
}

/// The origin a pointer under `origin` keeps a loan on: the storage below a
/// mutability cast, a binder's or the receiver's projection dropped.
///
/// `None` for the static, untracked, and unsafe-any origins, which hold no
/// loan, and for an unbound slot.
pub fn loan_origin(ctx: &Context, origin: ParamKey) -> Option<ParamKey> {
    let storage = origin.uncast(ctx);
    let (root, path) = root_and_path(ctx, storage);
    if root.isa::<LocalOriginAttr>(ctx) {
        return Some(storage);
    }
    let is_whole = || root.isa::<OriginOfAttr>(ctx) || root.union_members(ctx).is_some();
    (is_signature_root(ctx, root) || path.is_empty() && is_whole()).then(|| storage_of(ctx, root))
}

/// The order [`union`] sorts its members by.
pub fn compare_members(ctx: &Context, left: ParamKey, right: ParamKey) -> Ordering {
    if left == right {
        return Ordering::Equal;
    }
    let (left, left_path) = root_and_path(ctx, left);
    let (right, right_path) = root_and_path(ctx, right);
    let rank = |root: ParamKey, path: &[PayloadSeg]| {
        if !path.is_empty() && !root.isa::<LocalOriginAttr>(ctx) {
            8
        } else {
            member_rank(ctx, root)
        }
    };
    rank(left, &left_path)
        .cmp(&rank(right, &right_path))
        .then_with(|| member_rank(ctx, left).cmp(&member_rank(ctx, right)))
        .then_with(|| compare_roots(ctx, left, right))
        .then_with(|| order::compare_paths(ctx, &left_path, &right_path))
}

/// The order [`origin_set`] sorts its members by: by mutability, then as a
/// union's do.
pub fn compare_in_set(ctx: &Context, left: ParamKey, right: ParamKey) -> Ordering {
    compare_mutability(ctx, left.ty(ctx), right.ty(ctx))
        .then_with(|| compare_members(ctx, left, right))
}

/// Whether `origin` names static storage, under any mutability cast.
pub fn is_static_storage(ctx: &Context, origin: ParamKey) -> bool {
    is_static(ctx, origin.uncast(ctx))
}

/// Whether two projection steps are one, whatever spells the parameters they
/// read.
pub fn same_step(ctx: &Context, left: &PayloadSeg, right: &PayloadSeg) -> bool {
    order::compare_paths(ctx, std::slice::from_ref(left), std::slice::from_ref(right)).is_eq()
}

/// The origin below the mutability cast `origin` is, and the mutability it
/// casts it to.
///
/// A cast pushed into a union's members is one. `None` for any other origin, and
/// for a union as mutable as its members make it.
pub fn cast_parts(ctx: &Context, origin: ParamKey) -> Option<(ParamKey, OriginMutSlot)> {
    let bare = origin.uncast(ctx);
    if bare.ty(ctx) == origin.ty(ctx) {
        return None;
    }
    Some((bare, origin.mutability(ctx)?))
}

/// Whether `origin` is cast to a binder's mutability.
pub fn is_symbolic_cast(ctx: &Context, origin: ParamKey) -> bool {
    symbolic_cast(ctx, origin).is_some()
}

/// The `Bool` a cast to a binder's mutability casts `origin` to
/// (`o.unsafe_mut_cast[m]()`). `None` for any other origin.
pub fn symbolic_cast(ctx: &Context, origin: ParamKey) -> Option<ParamKey> {
    match cast_parts(ctx, origin)?.1 {
        OriginMutSlot::Expr(read) => Some(read),
        OriginMutSlot::Known(_) => None,
    }
}

/// Whether `origin` is `StaticConstantOrigin`, the one field of the static
/// root.
pub fn is_static(ctx: &Context, origin: ParamKey) -> bool {
    (origin.dyn_cast::<OriginFieldAttr>(ctx))
        .is_some_and(|field| field.base.isa::<StaticOriginAttr>(ctx))
}

/// `origin` as its root and the steps below it, the static origin being a
/// root.
pub fn root_and_path(ctx: &Context, origin: ParamKey) -> (ParamKey, Vec<PayloadSeg>) {
    let mut path = Vec::new();
    let mut root = origin;
    while !is_static(ctx, root)
        && let Some((base, segment)) = root.projection(ctx)
    {
        path.push(segment);
        root = base;
    }
    path.reverse();
    (root, path)
}

/// Whether `origin` is an origin binder, or a projection of one.
pub fn is_binder_projection(ctx: &Context, origin: ParamKey) -> bool {
    projected_binder(ctx, origin).is_some()
}

/// The origin binder `origin` is, or is a projection of.
pub fn projected_binder(ctx: &Context, origin: ParamKey) -> Option<ParamRef> {
    origin_parameter(ctx, root_and_path(ctx, origin).0)
}

/// The origin binder `origin` is or projects below a mutability cast, and the
/// projection: `o` and `o._get_owned_interior["tag"]._subtree` both name `o`.
pub fn binder_projection(ctx: &Context, origin: ParamKey) -> Option<(ParamRef, Vec<PayloadSeg>)> {
    let (root, path) = root_and_path(ctx, origin.uncast(ctx));
    origin_parameter(ctx, root).map(|binder| (binder, path))
}

/// The origin that, projected by `tail`, is `origin`: what a pointer over a
/// binder projected by `tail` binds the binder to.
///
/// `None` for one that does not end in `tail`. Only a place and a binder's
/// projection end in any.
pub fn without_projection(
    ctx: &Context,
    origin: ParamKey,
    tail: &[PayloadSeg],
) -> Option<ParamKey> {
    if tail.is_empty() {
        return Some(origin);
    }
    let (root, path) = root_and_path(ctx, origin);
    let kept = path.len().checked_sub(tail.len())?;
    let rooted = root.isa::<LocalOriginAttr>(ctx) || root.decl_ref(ctx).is_some();
    let ends = (path[kept..].iter().zip(tail)).all(|(left, right)| same_step(ctx, left, right));
    (rooted && ends).then(|| stepped(ctx, root, path.into_iter().take(kept)))
}

/// Whether `origin` is a subtree below a mutability cast: its root or any
/// descendant of it, which nothing projects further.
pub fn ends_in_subtree(ctx: &Context, origin: ParamKey) -> bool {
    origin.uncast(ctx).isa::<OriginSubtreeAttr>(ctx)
}

/// Whether every origin `origin` names below its mutability casts is a place,
/// or storage no caller tracks: none is an origin binder's, the receiver's, or
/// unbound.
pub fn names_no_binder(ctx: &Context, origin: ParamKey) -> bool {
    let origin = origin.uncast(ctx);
    if let Some(members) = origin.union_members(ctx) {
        return members.iter().all(|member| names_no_binder(ctx, *member));
    }
    place_owner(ctx, origin).is_some() || is_static(ctx, origin) || is_untracked(ctx, origin)
}

/// The origin a raw `!lit.origin` attribute names, and its mutability.
///
/// `shape` is the attribute's whitespace-free spelling, its one `{}` hole the
/// `i1` mutability `operand` holds. Upstream's named origins are these
/// attributes: `#lit.any.origin` (`AnyOrigin`, `UnsafeAnyOrigin`), the empty
/// `#lit.origin.union<>` (`UntrackedOrigin`), and the static constants' field of
/// `#lit.static.origin` (`ImmStaticOrigin`). `None` for any other attribute.
pub fn of_attribute(ctx: &Context, shape: &str, operand: Option<bool>) -> Option<(ParamKey, bool)> {
    let (head, mutable) = match operand {
        Some(mutable) => (shape.strip_suffix(":!lit.origin<{}>")?, mutable),
        None => [true, false].into_iter().find_map(|mutable| {
            let head = shape.strip_suffix(&format!(":!lit.origin<{mutable}>"))?;
            Some((head, mutable))
        })?,
    };
    let origin = match head {
        "#lit.any.origin" => any_origin(ctx, OriginMutSlot::Known(mutable)),
        "#lit.origin.union<>" => untracked(ctx, mutable),
        head if !mutable
            && head.chars().eq(STATIC_CONSTANTS_ATTRIBUTE
                .chars()
                .filter(|c| !c.is_whitespace())) =>
        {
            static_at(ctx, false)
        }
        _ => return None,
    };
    Some((origin, mutable))
}

/// The raw `!lit.origin` attribute `origin` is at mutability `mutable`, as
/// [`of_attribute`] reads it. `None` for an origin no named origin is.
pub fn attribute(ctx: &Context, origin: ParamKey, mutable: bool) -> Option<String> {
    let (head, mutable) = if origin.isa::<AnyOriginAttr>(ctx) {
        ("#lit.any.origin", mutable)
    } else if origin.is_empty_union(ctx) {
        ("#lit.origin.union<>", mutable)
    } else if is_static(ctx, origin) {
        (STATIC_CONSTANTS_ATTRIBUTE, false)
    } else {
        return None;
    };
    Some(format!("{head} : !lit.origin<{mutable}>"))
}

/// `path` as a diagnostic names the storage below `root`:
/// `values["element"]`, `p.items[…]`, `origin_of(t).subtree`.
pub fn path_display(ctx: &Context, root: &str, path: &[PayloadSeg]) -> String {
    path.iter()
        .fold(root.to_string(), |base, segment| match segment {
            PayloadSeg::Field(field) => format!("{base}.{field}"),
            PayloadSeg::AnyIndex => format!("{base}[…]"),
            PayloadSeg::Interior(PayloadTag::Known(tag)) => format!("{base}[\"{tag}\"]"),
            PayloadSeg::Interior(tag) => format!("{base}[{}]", source(ctx, tag)),
            PayloadSeg::Element(index) => format!("{base}.[{}]", source(ctx, index)),
            // Upstream names a subtree origin `origin_of(base).subtree`.
            PayloadSeg::Subtree => format!("origin_of({base}).subtree"),
        })
}

/// Upstream's `ImmStaticOrigin` attribute, the static constants' field of the
/// static origin.
const STATIC_CONSTANTS_ATTRIBUTE: &str =
    "#lit.origin.field<#lit.static.origin : !lit.origin<false>, \"__constants__\">";

/// The `index` an element projection's constant operand is.
fn element_index(ctx: &Context, index: ParamKey) -> Option<i64> {
    match index.value(ctx)? {
        PayloadValue::Int(index) | PayloadValue::Index(index) => Some(*index),
        PayloadValue::IntLiteral(digits) => int_literal(digits).ok()?.to_i64(),
        _ => None,
    }
}

/// The refusal of `found`, a constant that is no operand of the projection
/// `member`.
fn operand_mismatch(
    ctx: &Context,
    member: &str,
    expected: LangItem,
    found: ParamKey,
) -> ParamError {
    ParamError::TypeMismatch {
        operation: format!("'{member}' operand"),
        expected: expected.name().to_string(),
        found: spelled_constant(ctx, found),
    }
}

/// The place of the root `origin` in the order [`union`] sorts its members by.
fn member_rank(ctx: &Context, origin: ParamKey) -> u8 {
    if origin.decl_ref(ctx).is_some() {
        0
    } else if origin.isa::<LocalOriginAttr>(ctx) {
        1
    } else if origin.is_empty_union(ctx) {
        3
    } else if origin.isa::<OriginUnionAttr>(ctx) {
        4
    } else if origin.isa::<SelfOriginAttr>(ctx) {
        5
    } else if origin.isa::<UnknownAttr>(ctx) {
        6
    } else if origin.isa::<OriginMutCastAttr>(ctx) {
        7
    } else if origin.isa::<AnyOriginAttr>(ctx) {
        9
    } else if origin.isa::<OriginOfAttr>(ctx) {
        10
    } else if origin.isa::<ImplicitOriginRefAttr>(ctx) {
        11
    } else if origin.isa::<OriginSetAttr>(ctx) {
        12
    } else {
        2
    }
}

/// The order of two roots of one rank ([`member_rank`]).
fn compare_roots(ctx: &Context, left: ParamKey, right: ParamKey) -> Ordering {
    let named = |origin| named_parameter(ctx, origin);
    if let (Some(left), Some(right)) = (named(left), named(right)) {
        return compare_binders(left, right);
    }
    if let (Some(left), Some(right)) = (left.local_owner(ctx), right.local_owner(ctx)) {
        return left.0.cmp(&right.0);
    }
    if is_untracked(ctx, left) && is_untracked(ctx, right) {
        return compare_mutability(ctx, left.ty(ctx), right.ty(ctx));
    }
    let implicit = |origin: ParamKey| {
        (origin.dyn_cast::<ImplicitOriginRefAttr>(ctx)).map(|held| (held.depth, held.index))
    };
    if let (Some(left), Some(right)) = (implicit(left), implicit(right)) {
        return left.cmp(&right);
    }
    if let (Some(operand), Some(other)) = (left.cast_operand(ctx), right.cast_operand(ctx)) {
        return compare_members(ctx, operand, other)
            .then_with(|| compare_mutability(ctx, left.ty(ctx), right.ty(ctx)));
    }
    let (left, right): (Vec<_>, Vec<_>) = (
        left.origin_parts(ctx).collect(),
        right.origin_parts(ctx).collect(),
    );
    (left.len().cmp(&right.len())).then_with(|| {
        (left.iter().zip(&right))
            .map(|(left, right)| compare_members(ctx, *left, *right))
            .find(|ordering| ordering.is_ne())
            .unwrap_or(Ordering::Equal)
    })
}

/// The origin below every projection step of `origin`.
fn projected_root(ctx: &Context, origin: ParamKey) -> ParamKey {
    std::iter::successors(Some(origin), |at| at.projection_base(ctx))
        .last()
        .unwrap_or(origin)
}

/// Whether `origin` is one a call site substitutes: an origin parameter, the
/// receiver's, or an argument's implicit one.
fn is_signature_root(ctx: &Context, origin: ParamKey) -> bool {
    origin.decl_ref(ctx).is_some()
        || origin.isa::<SelfOriginAttr>(ctx)
        || origin.isa::<ImplicitOriginRefAttr>(ctx)
}

/// The order of two origin parameters, upstream's of the references to them: by
/// name (`ParamDeclRefAttr::isLessThan`), two that one name spells by their
/// declarations, and a signature's own by depth and position, whatever spells
/// them.
fn compare_binders(left: &PayloadBinder, right: &PayloadBinder) -> Ordering {
    fn place(binder: &PayloadBinder) -> (Option<u32>, &str, &str, u64) {
        let depth = signature_depth(&binder.owner);
        let name = if depth.is_some() { "" } else { &binder.name };
        (depth, name, &binder.owner, binder.slot)
    }
    if left.is_same(right) {
        return Ordering::Equal;
    }
    place(left).cmp(&place(right))
}

/// The order of the mutabilities two `!lit.origin<m>` types hold, a known one
/// first.
fn compare_mutability(ctx: &Context, left: TypeHandle, right: TypeHandle) -> Ordering {
    match (type_mutability(ctx, left), type_mutability(ctx, right)) {
        (Some(OriginMutSlot::Known(left)), Some(OriginMutSlot::Known(right))) => left.cmp(&right),
        (Some(OriginMutSlot::Known(_)), _) => Ordering::Less,
        (_, Some(OriginMutSlot::Known(_))) => Ordering::Greater,
        (Some(OriginMutSlot::Expr(left)), Some(OriginMutSlot::Expr(right))) => {
            order::compare(ctx, left, right)
        }
        _ => Ordering::Equal,
    }
}

/// The type of a union of `members`, upstream's `OriginUnionAttr::get`:
/// `!lit.origin<m>` of the `and` of their mutabilities, unsolved where one
/// member's is, and `!lit.origin.set` where one is a set.
fn union_type(ctx: &Context, members: &[ParamKey]) -> TypeHandle {
    let Some(mutabilities) = (members.iter())
        .map(|member| member.mutability(ctx))
        .collect::<Option<Vec<_>>>()
    else {
        return OriginSetType::get(ctx).into();
    };
    let unsolved = OriginMutSlot::unsolved(ctx);
    let both = |left: OriginMutSlot, right: OriginMutSlot| {
        if left.is_unsolved(ctx) || right.is_unsolved(ctx) {
            return unsolved.clone();
        }
        left.and(ctx, &right).unwrap_or_else(|| unsolved.clone())
    };
    let mutability = (mutabilities.into_iter())
        .reduce(both)
        .unwrap_or(OriginMutSlot::Known(true));
    OriginType::get(ctx, mutability).into()
}

/// [`behind_implicit`]'s replacement. A parameter that is no origin stays.
struct BehindImplicit(u32);

impl ParameterReplacer for BehindImplicit {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        if !key.is_origin(ctx) {
            return Ok(Some(key));
        }
        let index = key.implicit_index(ctx);
        Ok(index.map(|index| key.renumbered(ctx, index + self.0)))
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        Ok((isa::<FuncType>(ctx, ty) || isa::<GeneratorType>(ctx, ty)).then_some(ty))
    }
}

/// [`try_replace_origins`]'s replacement. A parameter and a type an origin
/// reads stay.
struct OriginParts<'r>(&'r dyn Fn(ParamKey) -> std::result::Result<Option<ParamKey>, String>);

impl ParameterReplacer for OriginParts<'_> {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        if !key.is_origin(ctx) {
            return Ok(Some(key));
        }
        if let Some(replaced) = (self.0)(key).map_err(ParamError::Unsupported)? {
            return Ok(Some(replaced));
        }
        let Some(members) = key.union_members(ctx) else {
            return Ok(None);
        };
        let members = (union_operands(ctx, key, members).iter())
            .map(|member| walk.param(*member))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(Some(union(ctx, members)))
    }

    fn try_replace_type(
        &self,
        _walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        Ok(Some(ty))
    }
}

/// Whether two paths below one owner may meet, as upstream's
/// `OriginPath::mayOverlap` compares accesses: the comparison stops where
/// either ends, since an access to a place covers all below it, and an index
/// only an instance decides may be any other.
fn paths_overlap(ctx: &Context, left: &[PayloadSeg], right: &[PayloadSeg]) -> bool {
    unequal_indices(ctx, left, right).is_some()
}

/// The element indices two paths below one owner differ at, as
/// [`may_overlap`] reports them.
fn unequal_indices(
    ctx: &Context,
    left: &[PayloadSeg],
    right: &[PayloadSeg],
) -> Option<Vec<(PayloadIndex, PayloadIndex)>> {
    let mut unequal = Vec::new();
    for steps in left.iter().zip(right) {
        match steps {
            (PayloadSeg::AnyIndex | PayloadSeg::Subtree, _)
            | (_, PayloadSeg::AnyIndex | PayloadSeg::Subtree) => {}
            (left, right) if same_step(ctx, left, right) => {}
            (PayloadSeg::Element(left), PayloadSeg::Element(right))
                if matches!(left, PayloadIndex::Expr(_))
                    || matches!(right, PayloadIndex::Expr(_)) =>
            {
                unequal.push((left.clone(), right.clone()));
            }
            _ => return None,
        }
    }
    Some(unequal)
}

/// Whether a union member designates storage no call site substitutes: a
/// place, or the static, an untracked, or an unsafe-any origin, under any
/// cast.
fn is_closed(ctx: &Context, member: ParamKey) -> bool {
    let root = projected_root(ctx, member.uncast(ctx));
    root.isa::<LocalOriginAttr>(ctx) || root.isa::<StaticOriginAttr>(ctx) || is_untracked(ctx, root)
}

#[cfg(test)]
pub(crate) mod tests;
