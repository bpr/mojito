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
//! Import saves each node as it is and canonicalizes nothing. It refuses an
//! origin spelled a second way: a projection with no step, or over a place, a
//! projection, or the static origin.

use std::cmp::Ordering;

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::lang_items::LangItem;
use mojito_types::origin::{
    ElementIndex, InteriorTag, Mutability, Origin, OriginSeg, ProjectionOperand,
};
/// An origin binder's number, and a binding owner's: the ids a node names a
/// parameter or a local by.
pub use mojito_types::origin::{OriginParamId, OwnerId};
use mojito_types::param_expr::domain::BoolDomain;
use mojito_types::param_expr::{ParamError, ParamOp};
use mojito_types::types::LitOriginMut;

use super::types::{OriginMutSlot, OriginType};
use crate::display::source;
use crate::kgen::param::boolean::{
    as_bool, bool_constant, connective, domain_type, mutability_read, nested, read_binder, truth,
};
use crate::kgen::param::domain::bool_domain;
use crate::kgen::param::value::{PayloadValue, int_literal, spelled_value};
use crate::kgen::param::{ParamKey, ParamPayload, PayloadNode, import_key, order};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::types::{FuncType, GeneratorType};
use crate::types::{dyn_cast, isa};

/// `StaticConstantOrigin`'s field of `#lit.static.origin`.
pub const STATIC_CONSTANTS: &str = "__constants__";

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
    /// `#lit.implicit.origin.ref<depth, index>`: the implicit origin of an
    /// argument a signature takes by address (`Origin::Implicit`).
    #[format("`<` $depth `, ` $index `>`")]
    Implicit { depth: u32, index: u32 },
}

/// An element projection's index ([`ElementIndex`]): upstream's typed
/// `index` operand.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadIndex {
    Known(i64),
    Expr(ParamKey),
}

/// An interior projection's tag ([`InteriorTag`]): upstream's `userName`
/// operand, a `!kgen.string`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadTag {
    Known(String),
    Expr(ParamKey),
}

impl PayloadIndex {
    /// `index` saved in `ctx`.
    pub fn import(ctx: &Context, index: &ElementIndex) -> Result<Self> {
        Ok(match index {
            ElementIndex::Known(index) => Self::Known(*index),
            ElementIndex::Expr(expr) => Self::Expr(import_key(ctx, expr)?),
        })
    }

    /// The index the value `index` is, known once it is a constant.
    ///
    /// # Errors
    ///
    /// A constant that is no `Int`.
    pub fn of(ctx: &Context, index: ParamKey) -> std::result::Result<Self, ParamError> {
        let Some(value) = index.get(ctx).node.as_constant() else {
            return Ok(Self::Expr(index));
        };
        element_index(value)
            .map(Self::Known)
            .ok_or_else(|| operand_mismatch(ctx, "_get_element", LangItem::Int, value))
    }
}

impl PayloadTag {
    /// `tag` saved in `ctx`.
    pub fn import(ctx: &Context, tag: &InteriorTag) -> Result<Self> {
        Ok(match tag {
            ProjectionOperand::Known(tag) => Self::Known(tag.clone()),
            ProjectionOperand::Expr(expr) => Self::Expr(import_key(ctx, expr)?),
        })
    }

    /// The tag the value `tag` is, known once it is a constant.
    ///
    /// # Errors
    ///
    /// A constant that is no string.
    pub fn of(ctx: &Context, tag: ParamKey) -> std::result::Result<Self, ParamError> {
        match tag.get(ctx).node.as_constant() {
            None => Ok(Self::Expr(tag)),
            Some(PayloadValue::Str(tag)) => Ok(Self::Known(tag.clone())),
            Some(value) => Err(operand_mismatch(
                ctx,
                "_get_owned_interior",
                LangItem::StringLiteral,
                value,
            )),
        }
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
    /// Whether the two are one origin at one mutability, whatever spells the
    /// parameters they read.
    pub fn is_same(&self, ctx: &Context, other: &Self) -> bool {
        order::same_origin(ctx, self.origin, other.origin)
            && order::same_type(ctx, self.ty, other.ty)
    }

    /// `origin` typed by `mutability`.
    pub fn new(ctx: &Context, origin: OriginKey, mutability: OriginMutSlot) -> Self {
        Self {
            origin,
            ty: OriginType::get(ctx, mutability).into(),
        }
    }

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

    /// Whether the origin's type is known to be mutable.
    pub fn is_mutable(&self, ctx: &Context) -> bool {
        self.mutability(ctx).and_then(|slot| slot.known()) == Some(true)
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

    /// The mutability a call's argument decides, `!lit.origin<?>`.
    pub fn unsolved(ctx: &Context) -> Self {
        Self::Expr(Uniqued::new(
            ctx,
            ParamPayload {
                ty: domain_type(ctx, BoolDomain::Bool),
                node: PayloadNode::Unsolved,
            },
        ))
    }

    /// Whether a call's argument decides it ([`Self::unsolved`]).
    pub fn is_unsolved(&self, ctx: &Context) -> bool {
        matches!(self, Self::Expr(read) if matches!(read.get(ctx).node, PayloadNode::Unsolved))
    }

    /// Whether the slot reads one declared parameter, the `mut=` binder that
    /// decides it.
    pub fn reads_binder(&self, ctx: &Context) -> bool {
        matches!(self, Self::Expr(read) if read_binder(ctx, *read).is_some())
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
            let open = !matches!(read.get(ctx).node, PayloadNode::Constant(_));
            (open && bool_domain(ctx, read.get(ctx).ty) == Some(BoolDomain::Bool))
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

/// The slot a reference to a union of origins holds when no single binder
/// decides it: the `and` of its members' mutabilities, upstream's
/// `OriginUnionAttr::get`. `None` for any other parameter.
pub fn union_mutability(ctx: &Context, mutability: ParamKey) -> Option<OriginMutSlot> {
    nested(ctx, ParamOp::BoolAnd, as_bool(ctx, mutability))
        .map(|_| OriginMutSlot::Expr(as_bool(ctx, mutability)))
}

/// The origin of the storage `owner` holds.
pub fn owner_origin(ctx: &Context, owner: OwnerId) -> OriginKey {
    Uniqued::new(ctx, OriginPayload::Local(owner.0))
}

/// The origin the binder `id` stands for.
pub fn binder_origin(ctx: &Context, id: OriginParamId) -> OriginKey {
    Uniqued::new(ctx, OriginPayload::Binder(id.0))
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

/// `origin` with each part `rule` answers for replaced, a union that holds one
/// canonical again and a projection re-applied below its new base.
///
/// A projection whose base became an origin naming no tracked storage is that
/// origin. The parameters a part reads stay.
pub fn replace_origins(
    ctx: &Context,
    origin: OriginKey,
    rule: &dyn Fn(OriginKey) -> Option<OriginKey>,
) -> OriginKey {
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
    origin: OriginKey,
    rule: &dyn Fn(OriginKey) -> std::result::Result<Option<OriginKey>, String>,
) -> std::result::Result<OriginKey, String> {
    Replacing::new(ctx, &OriginParts(rule))
        .origin(origin)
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
    origin: OriginKey,
    value: &dyn Fn(u32) -> Option<OriginKey>,
) -> OriginKey {
    replace_origins(ctx, origin, &|part| match part.get(ctx) {
        OriginPayload::Implicit { depth: 0, index } => value(*index),
        _ => None,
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
pub fn reprojected(ctx: &Context, base: OriginKey, path: &[PayloadSeg]) -> OriginKey {
    path.iter()
        .try_fold(base, |base, segment| projected(ctx, base, segment))
        .unwrap_or(base)
}

/// Whether two origins may designate overlapping storage, upstream's
/// `originsOverlap`.
///
/// An untracked or unsafe-any origin may designate any.
pub fn overlaps(ctx: &Context, left: OriginKey, right: OriginKey) -> bool {
    match (left.get(ctx), right.get(ctx)) {
        (OriginPayload::MutCast { operand, .. }, _) => return overlaps(ctx, *operand, right),
        (_, OriginPayload::MutCast { operand, .. }) => return overlaps(ctx, left, *operand),
        (OriginPayload::Union(members), _) => {
            return members.iter().any(|member| overlaps(ctx, *member, right));
        }
        (_, OriginPayload::Union(members)) => {
            return members.iter().any(|member| overlaps(ctx, left, *member));
        }
        _ => {}
    }
    if let Some(((owner, path), (other, beside))) =
        place_parts(ctx, left).zip(place_parts(ctx, right))
    {
        return owner == other && paths_overlap(ctx, &path, &beside);
    }
    let (left, right) = (root_and_path(ctx, left).0, root_and_path(ctx, right).0);
    match (left.get(ctx), right.get(ctx)) {
        (OriginPayload::Binder(left), OriginPayload::Binder(right)) => left == right,
        (OriginPayload::SelfRef, OriginPayload::SelfRef) => true,
        _ => {
            (is_static(ctx, left) && is_static(ctx, right))
                || is_untracked(ctx, left)
                || is_untracked(ctx, right)
        }
    }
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
    left: OriginKey,
    right: OriginKey,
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
pub fn has_parametric_interior(ctx: &Context, origin: OriginKey) -> bool {
    let (root, path) = root_and_path(ctx, origin);
    let parametric = |step: &PayloadSeg| matches!(step, PayloadSeg::Interior(PayloadTag::Expr(_)));
    path.iter().any(parametric)
        || match root.get(ctx) {
            OriginPayload::MutCast { operand, .. } => has_parametric_interior(ctx, *operand),
            OriginPayload::Union(members) => members
                .iter()
                .any(|member| has_parametric_interior(ctx, *member)),
            _ => false,
        }
}

/// Append each of `values` to `origins` that is not among them.
pub fn append_origins(
    ctx: &Context,
    origins: &mut Vec<OriginKey>,
    values: impl IntoIterator<Item = OriginKey>,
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
pub fn is_untracked(ctx: &Context, origin: OriginKey) -> bool {
    matches!(
        origin.get(ctx),
        OriginPayload::Untracked(_) | OriginPayload::Any(_)
    )
}

/// `origin` without its trailing subtree projection: the storage identity the
/// projection refines rather than changes.
pub fn without_subtree(ctx: &Context, origin: OriginKey) -> OriginKey {
    match origin.get(ctx) {
        OriginPayload::Subtree(base) => *base,
        _ => origin,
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

/// Whether `origin` is `root` or a field or element projection of it at any
/// depth, upstream's `isSpecializedOriginWithin`.
///
/// An interior, a subtree, or an index no identity holds is within only
/// itself, on either side. A union's members and a mutability cast's operand
/// are the callers' to pair.
///
/// `mojito_types::origin::Origin::is_specialized_within` is the check's copy.
pub fn is_specialized_within(ctx: &Context, origin: OriginKey, root: OriginKey) -> bool {
    if order::same_origin(ctx, origin, root) {
        return true;
    }
    let opaque = |origin: OriginKey| {
        matches!(
            origin.get(ctx),
            OriginPayload::Interior { .. }
                | OriginPayload::Subtree(_)
                | OriginPayload::AnyIndex(_)
                | OriginPayload::Any(_)
        )
    };
    if opaque(origin) || opaque(root) {
        return false;
    }
    let base = |origin: &OriginKey| match origin.get(ctx) {
        OriginPayload::Element { base, .. } => Some(*base),
        OriginPayload::Field { base, .. } if !is_static(ctx, *origin) => Some(*base),
        _ => None,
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
///   a union what one of its members takes.
/// - A mutability cast is an origin of its own, which only a cast to the same
///   mutability satisfies.
///
/// `mojito_types::origin::Origin::coerces_to` is the check's copy.
pub fn coerces_to(ctx: &Context, origin: OriginKey, expected: OriginKey) -> bool {
    if matches!(expected.get(ctx), OriginPayload::Unbound)
        || is_specialized_within(ctx, origin, expected)
    {
        return true;
    }
    let (storage, slot) = (reduced(ctx, origin), reduced(ctx, expected));
    if (storage, slot) != (origin, expected) {
        return coerces_to(ctx, storage, slot);
    }
    match (origin.get(ctx), expected.get(ctx)) {
        (
            OriginPayload::MutCast { operand, ty },
            OriginPayload::MutCast {
                operand: slot,
                ty: expected,
            },
        ) => order::same_type(ctx, *ty, *expected) && coerces_to(ctx, *operand, *slot),
        (_, OriginPayload::MutCast { .. }) => false,
        (held, OriginPayload::Untracked(_) | OriginPayload::Any(_)) => {
            !matches!(held, OriginPayload::Unbound)
        }
        (OriginPayload::Unbound, OriginPayload::Union(_)) => false,
        (OriginPayload::Union(held), OriginPayload::Union(_)) => {
            held.iter().all(|member| coerces_to(ctx, *member, expected))
        }
        (_, OriginPayload::Union(members)) => members
            .iter()
            .any(|member| coerces_to(ctx, origin, *member)),
        (held, OriginPayload::Subtree(base)) => {
            !matches!(held, OriginPayload::Subtree(_)) && order::same_origin(ctx, origin, *base)
        }
        _ => false,
    }
}

/// Whether a pointer or a reference under `held` converts to one under
/// `expected`, each typed by its mutability.
///
/// - A union of closed origins takes any origin within it that is at least as
///   mutable.
/// - An unsafe-any origin takes any origin at least as mutable.
/// - An immutable origin takes its own storage at any mutability, and the
///   immutable untracked one any untracked origin.
/// - Any other takes its own storage, or a field or an element of it, at its
///   own mutability ([`pointer_parts`]).
///
/// `mojito_types::origin::provenance_coerces` is the check's copy.
pub fn provenance_coerces(ctx: &Context, held: &TypedOrigin, expected: &TypedOrigin) -> bool {
    let same = || {
        order::same_origin(ctx, held.origin, expected.origin)
            && order::same_type(ctx, held.ty, expected.ty)
    };
    let parts = |origin: &TypedOrigin| pointer_parts(ctx, origin.origin, origin.mutability(ctx)?);
    let Some((origin, own)) = parts(held) else {
        return same();
    };
    let as_mutable = |slot: &OriginMutSlot| {
        let ty = |slot: &OriginMutSlot| OriginType::get(ctx, slot.clone()).into();
        order::same_type(ctx, ty(&own), ty(slot))
    };
    let storage = uncast(ctx, expected.origin);
    if let OriginPayload::Union(members) = storage.get(ctx)
        && members.iter().all(|member| is_closed(ctx, *member))
    {
        return coerces_to(ctx, uncast(ctx, origin), storage)
            && expected
                .mutability(ctx)
                .is_some_and(|slot| slot == OriginMutSlot::Known(false) || as_mutable(&slot));
    }
    match parts(expected) {
        Some((slot, _)) if matches!(slot.get(ctx), OriginPayload::Any(_)) => {
            static_mutability(ctx, slot) == Some(false) || own.known() == Some(true)
        }
        Some((slot, mutability)) if !matches!(origin.get(ctx), OriginPayload::Union(_)) => {
            let untracked =
                |origin: OriginKey| matches!(origin.get(ctx), OriginPayload::Untracked(_));
            let within = is_specialized_within(ctx, origin, slot)
                && (mutability == OriginMutSlot::Known(false) || as_mutable(&mutability));
            within
                || untracked(origin)
                    && untracked(slot)
                    && static_mutability(ctx, slot) == Some(false)
        }
        _ => same(),
    }
}

/// `origin` with each `origin_of(o)` the binder `o` it is the storage of,
/// through unions, casts, and projections: what a conversion compares.
///
/// `mojito_types::origin::Origin::reduced` is the check's copy.
pub fn reduced(ctx: &Context, origin: OriginKey) -> OriginKey {
    let rebuilt = |base: OriginKey, node: &dyn Fn(OriginKey) -> OriginPayload| {
        let storage = reduced(ctx, base);
        if storage == base {
            origin
        } else {
            Uniqued::new(ctx, node(storage))
        }
    };
    match origin.get(ctx) {
        OriginPayload::OriginOf(id) => Uniqued::new(ctx, OriginPayload::Binder(*id)),
        OriginPayload::Union(members) => {
            let storage: Vec<OriginKey> =
                members.iter().map(|member| reduced(ctx, *member)).collect();
            if storage == *members {
                origin
            } else {
                union(ctx, storage)
            }
        }
        OriginPayload::MutCast { operand, ty } => {
            let storage = reduced(ctx, *operand);
            match dyn_cast::<OriginType>(ctx, *ty) {
                Some(ty) if storage != *operand => mut_cast(ctx, storage, ty.0.clone()),
                _ => origin,
            }
        }
        OriginPayload::Field { base, name } => rebuilt(*base, &|base| OriginPayload::Field {
            base,
            name: name.clone(),
        }),
        OriginPayload::Element { base, index } => rebuilt(*base, &|base| OriginPayload::Element {
            base,
            index: index.clone(),
        }),
        OriginPayload::Interior { base, tag } => rebuilt(*base, &|base| OriginPayload::Interior {
            base,
            tag: tag.clone(),
        }),
        OriginPayload::Subtree(base) => rebuilt(*base, &OriginPayload::Subtree),
        OriginPayload::AnyIndex(base) => rebuilt(*base, &OriginPayload::AnyIndex),
        _ => origin,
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
            OriginPayload::Binder(_) | OriginPayload::SelfRef | OriginPayload::Implicit { .. } => {
                return held;
            }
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

/// The origin of storage the check does not track, at `mutable`: upstream's
/// `UntrackedOrigin`.
pub fn untracked(ctx: &Context, mutable: bool) -> OriginKey {
    let ty = OriginType::get(ctx, OriginMutSlot::Known(mutable)).into();
    Uniqued::new(ctx, OriginPayload::Untracked(ty))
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

/// `base` with each step of `path` applied in turn ([`step`]).
pub fn stepped(
    ctx: &Context,
    base: OriginKey,
    path: impl IntoIterator<Item = PayloadSeg>,
) -> OriginKey {
    path.into_iter()
        .fold(base, |base, segment| step(ctx, base, segment))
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

/// The index of each implicit origin of its own signature `origin` names,
/// `*[0,k]`, below unions, casts, and projections.
pub fn implicit_origins(ctx: &Context, origin: OriginKey) -> Vec<u32> {
    match root_and_path(ctx, origin).0.get(ctx) {
        OriginPayload::Implicit { depth: 0, index } => vec![*index],
        OriginPayload::MutCast { operand, .. } => implicit_origins(ctx, *operand),
        OriginPayload::Union(members) => members
            .iter()
            .flat_map(|member| implicit_origins(ctx, *member))
            .collect(),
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

/// Whether `origin` designates one place, a local or the receiver or a
/// projection of one, rather than the elements an interior holds.
pub fn single_place(ctx: &Context, origin: OriginKey) -> bool {
    let (root, path) = root_and_path(ctx, uncast(ctx, origin));
    let place = matches!(
        root.get(ctx),
        OriginPayload::Local(_) | OriginPayload::SelfRef
    );
    place && !matches!(path.last(), Some(PayloadSeg::Interior(_)))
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
        OriginPayload::Binder(_) | OriginPayload::SelfRef | OriginPayload::Implicit { .. } => {
            Some(root)
        }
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
        OriginPayload::Implicit { .. } => 11,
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
            OriginPayload::Implicit { depth, index },
            OriginPayload::Implicit {
                depth: right,
                index: other,
            },
        ) => (depth, index).cmp(&(right, other)),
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

/// Whether two projection steps are one, whatever spells the parameters they
/// read.
pub fn same_step(ctx: &Context, left: &PayloadSeg, right: &PayloadSeg) -> bool {
    order::compare_paths(ctx, std::slice::from_ref(left), std::slice::from_ref(right)).is_eq()
}

/// The origin below the mutability cast `origin` is, and the mutability it
/// casts it to. `None` for any other origin.
pub fn cast_parts(ctx: &Context, origin: OriginKey) -> Option<(OriginKey, OriginMutSlot)> {
    let OriginPayload::MutCast { operand, ty } = origin.get(ctx) else {
        return None;
    };
    dyn_cast::<OriginType>(ctx, *ty).map(|ty| (*operand, ty.0.clone()))
}

/// Whether `origin` is cast to a binder's mutability.
pub fn is_symbolic_cast(ctx: &Context, origin: OriginKey) -> bool {
    symbolic_cast(ctx, origin).is_some()
}

/// The `Bool` a cast to a binder's mutability casts `origin` to
/// (`o.unsafe_mut_cast[m]()`). `None` for any other origin.
pub fn symbolic_cast(ctx: &Context, origin: OriginKey) -> Option<ParamKey> {
    match cast_parts(ctx, origin)?.1 {
        OriginMutSlot::Expr(read) => Some(read),
        OriginMutSlot::Known(_) => None,
    }
}

/// Whether `origin` is `StaticConstantOrigin`, the one field of the static
/// root.
pub fn is_static(ctx: &Context, origin: OriginKey) -> bool {
    matches!(origin.get(ctx), OriginPayload::Field { base, .. }
        if matches!(base.get(ctx), OriginPayload::StaticRoot))
}

/// `origin` as its root and the steps below it, the static origin being a
/// root.
pub fn root_and_path(ctx: &Context, origin: OriginKey) -> (OriginKey, Vec<PayloadSeg>) {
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

/// Whether `origin` is an origin binder, or a projection of one.
pub fn is_binder_projection(ctx: &Context, origin: OriginKey) -> bool {
    projected_binder(ctx, origin).is_some()
}

/// The origin binder `origin` is, or is a projection of.
pub fn projected_binder(ctx: &Context, origin: OriginKey) -> Option<OriginParamId> {
    match root_and_path(ctx, origin).0.get(ctx) {
        OriginPayload::Binder(id) => Some(OriginParamId(*id)),
        _ => None,
    }
}

/// The origin binder `origin` is or projects below a mutability cast, and the
/// projection: `o` and `o._get_owned_interior["tag"]._subtree` both name `o`.
pub fn binder_projection(
    ctx: &Context,
    origin: OriginKey,
) -> Option<(OriginParamId, Vec<PayloadSeg>)> {
    let (root, path) = root_and_path(ctx, uncast(ctx, origin));
    match root.get(ctx) {
        OriginPayload::Binder(id) => Some((OriginParamId(*id), path)),
        _ => None,
    }
}

/// The origin that, projected by `tail`, is `origin`: what a pointer over a
/// binder projected by `tail` binds the binder to.
///
/// `None` for one that does not end in `tail`. Only a place and a binder's
/// projection end in any.
pub fn without_projection(
    ctx: &Context,
    origin: OriginKey,
    tail: &[PayloadSeg],
) -> Option<OriginKey> {
    if tail.is_empty() {
        return Some(origin);
    }
    let (root, path) = root_and_path(ctx, origin);
    let kept = path.len().checked_sub(tail.len())?;
    let rooted = matches!(
        root.get(ctx),
        OriginPayload::Local(_) | OriginPayload::Binder(_)
    );
    let ends = (path[kept..].iter().zip(tail)).all(|(left, right)| same_step(ctx, left, right));
    (rooted && ends).then(|| stepped(ctx, root, path.into_iter().take(kept)))
}

/// Whether `origin` is a subtree below a mutability cast: its root or any
/// descendant of it, which nothing projects further.
pub fn ends_in_subtree(ctx: &Context, origin: OriginKey) -> bool {
    matches!(uncast(ctx, origin).get(ctx), OriginPayload::Subtree(_))
}

/// Whether every origin `origin` names below its mutability casts is a place,
/// or storage no caller tracks: none is an origin binder's, the receiver's, or
/// unbound.
pub fn names_no_binder(ctx: &Context, origin: OriginKey) -> bool {
    let origin = uncast(ctx, origin);
    match origin.get(ctx) {
        OriginPayload::Union(members) => {
            !members.is_empty() && members.iter().all(|member| names_no_binder(ctx, *member))
        }
        _ => {
            place_owner(ctx, origin).is_some()
                || is_static(ctx, origin)
                || is_untracked(ctx, origin)
        }
    }
}

/// The origin a raw `!lit.origin` attribute names, and its mutability.
///
/// `shape` is the attribute's whitespace-free spelling, its one `{}` hole the
/// `i1` mutability `operand` holds. Upstream's named origins are these
/// attributes: `#lit.any.origin` (`AnyOrigin`, `UnsafeAnyOrigin`), the empty
/// `#lit.origin.union<>` (`UntrackedOrigin`), and the static constants' field of
/// `#lit.static.origin` (`ImmStaticOrigin`). `None` for any other attribute.
pub fn of_attribute(
    ctx: &Context,
    shape: &str,
    operand: Option<bool>,
) -> Option<(OriginKey, bool)> {
    let (head, mutable) = match operand {
        Some(mutable) => (shape.strip_suffix(":!lit.origin<{}>")?, mutable),
        None => [true, false].into_iter().find_map(|mutable| {
            let head = shape.strip_suffix(&format!(":!lit.origin<{mutable}>"))?;
            Some((head, mutable))
        })?,
    };
    let ty = || OriginType::get(ctx, OriginMutSlot::Known(mutable)).into();
    let origin = match head {
        "#lit.any.origin" => Uniqued::new(ctx, OriginPayload::Any(ty())),
        "#lit.origin.union<>" => untracked(ctx, mutable),
        head if !mutable
            && head.chars().eq(STATIC_CONSTANTS_ATTRIBUTE
                .chars()
                .filter(|c| !c.is_whitespace())) =>
        {
            static_at(ctx, false).origin
        }
        _ => return None,
    };
    Some((origin, mutable))
}

/// The raw `!lit.origin` attribute `origin` is at mutability `mutable`, as
/// [`of_attribute`] reads it. `None` for an origin no named origin is.
pub fn attribute(ctx: &Context, origin: OriginKey, mutable: bool) -> Option<String> {
    let (head, mutable) = match origin.get(ctx) {
        OriginPayload::Any(_) => ("#lit.any.origin", mutable),
        OriginPayload::Untracked(_) => ("#lit.origin.union<>", mutable),
        _ if is_static(ctx, origin) => (STATIC_CONSTANTS_ATTRIBUTE, false),
        _ => return None,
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

/// Save `origin` in `ctx`, children first, as it is. A projection
/// that spells another origin's node is refused by name.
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
        Origin::Implicit { depth, index } => OriginPayload::Implicit {
            depth: *depth,
            index: *index,
        },
    };
    Ok(Uniqued::new(ctx, node))
}

/// The `!lit.origin<m>` type of the mutability slot `mutability`.
pub(crate) fn origin_type(ctx: &Context, mutability: &LitOriginMut) -> Result<TypeHandle> {
    let slot = match mutability {
        LitOriginMut::Known(mutable) => OriginMutSlot::Known(*mutable),
        LitOriginMut::Expr(expr) => OriginMutSlot::Expr(import_key(ctx, expr)?),
    };
    Ok(OriginType::get(ctx, slot).into())
}

/// Upstream's `ImmStaticOrigin` attribute, the static constants' field of the
/// static origin.
const STATIC_CONSTANTS_ATTRIBUTE: &str =
    "#lit.origin.field<#lit.static.origin : !lit.origin<false>, \"__constants__\">";

/// The `index` an element projection's constant operand is.
fn element_index(value: &PayloadValue) -> Option<i64> {
    match value {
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
    found: &PayloadValue,
) -> ParamError {
    ParamError::TypeMismatch {
        operation: format!("'{member}' operand"),
        expected: expected.name().to_string(),
        found: spelled_value(ctx, found),
    }
}

/// Whether `origin` is a place, a binder, or the receiver, or a projection of
/// a binder or the receiver through interiors and elements alone, a subtree
/// its last step.
fn is_pointer_place(ctx: &Context, origin: OriginKey) -> bool {
    let (root, path) = root_and_path(ctx, origin);
    match root.get(ctx) {
        OriginPayload::Local(_) => true,
        OriginPayload::Binder(_) | OriginPayload::SelfRef | OriginPayload::Implicit { .. } => path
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

/// [`behind_implicit`]'s replacement. A parameter stays.
struct BehindImplicit(u32);

impl ParameterReplacer for BehindImplicit {
    fn try_replace_param(
        &self,
        _walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        Ok(Some(key))
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        Ok((isa::<FuncType>(ctx, ty) || isa::<GeneratorType>(ctx, ty)).then_some(ty))
    }

    fn try_replace_origin(
        &self,
        walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        let ctx = walk.context();
        Ok(match origin.get(ctx) {
            OriginPayload::Implicit { depth: 0, index } => Some(OriginKey::new(
                ctx,
                OriginPayload::Implicit {
                    depth: 0,
                    index: index + self.0,
                },
            )),
            _ => None,
        })
    }
}

/// [`try_replace_origins`]'s replacement. A parameter and a type an origin
/// reads stay.
struct OriginParts<'r>(&'r dyn Fn(OriginKey) -> std::result::Result<Option<OriginKey>, String>);

impl ParameterReplacer for OriginParts<'_> {
    fn try_replace_param(
        &self,
        _walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        Ok(Some(key))
    }

    fn try_replace_type(
        &self,
        _walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        Ok(Some(ty))
    }

    fn try_replace_origin(
        &self,
        walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        let ctx = walk.context();
        if let Some(replaced) = (self.0)(origin).map_err(ParamError::Unsupported)? {
            return Ok(Some(replaced));
        }
        let OriginPayload::Union(members) = origin.get(ctx) else {
            return Ok(None);
        };
        let members = (members.iter())
            .map(|member| walk.origin(*member))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(Some(union(ctx, members)))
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

/// `base` with `path`'s steps applied in order, each a projection node.
fn project(ctx: &Context, base: OriginKey, path: &[OriginSeg]) -> Result<OriginKey> {
    path.iter().try_fold(base, |base, segment| {
        Ok(step(ctx, base, PayloadSeg::import(ctx, segment)?))
    })
}

#[cfg(test)]
pub(crate) mod tests;
