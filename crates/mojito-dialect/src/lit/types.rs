//! Upstream LIT's types, each holding every field its
//! [`TyKind`](mojito_types::types::TyKind) holds.
//!
//! [`crate::types`] maps them to and from `TyKind`. A Pliron type's name
//! is an identifier, so an upstream mnemonic's inner `.` is spelled `_`
//! (`!lit.origin.set` is `lit.origin_set`).
//!
//! An origin is a `lit` origin attribute ([`super::origin`]); a reference's
//! is typed by `!lit.origin<m>`, which holds the reference's mutability as
//! upstream's does.

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, CloneTypeIntoContext, StableHash, format, pliron_type};
use pliron::r#type::TypeHandle;

use super::origin::{OriginKey, OriginPayload, TypedOrigin, untracked};
use crate::kgen::param::ParamKey;
use crate::types::{PayloadAddressSpace, PayloadTyArg};

/// `!lit.struct<@symbol, …>`: a nominal struct applied to its parameter
/// arguments, its origin tail included.
#[pliron_type(
    name = "lit.struct",
    format = "`<` $symbol ` [` vec($args, CharSpace(`,`)) `]>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct StructType {
    pub symbol: String,
    pub args: Vec<PayloadTyArg>,
}

/// `!lit.trait<@A, @B>`: a trait, or a `&` composition, as a type.
#[pliron_type(
    name = "lit.trait",
    format = "`<` vec($0, CharSpace(`,`)) `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct TraitType(pub Vec<String>);

/// `!lit.meta<T>`: the metatype of `T`, a trait's (`AnyTrait`) when `T`
/// is a `!lit.trait` and a struct's (`AnyStruct`) otherwise.
#[pliron_type(
    name = "lit.meta",
    format = "`<` $0 `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct MetaType(pub TypeHandle);

/// `!lit.origin<mut>`: an origin attribute's type.
#[pliron_type(
    name = "lit.origin",
    format = "`<` $0 `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct OriginType(pub OriginMutSlot);

/// A `!lit.origin`'s mutability: closed, or the `Bool`-valued expression
/// whose storage it reads.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OriginMutSlot {
    Known(bool),
    Expr(ParamKey),
}

/// `!lit.origin.set`: a set of origins' type.
#[pliron_type(
    name = "lit.origin_set",
    format,
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct OriginSetType;

/// `!lit.ref<referent, origin : !lit.origin<m>, address_space>`.
#[pliron_type(
    name = "lit.ref",
    format = "`<` $referent `, ` $origin `, ` $address_space `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct RefType {
    pub referent: TypeHandle,
    pub origin: TypedOrigin,
    pub address_space: PayloadAddressSpace,
}

impl RefType {
    /// The reference to a `referent` in the generic address space, as mutable
    /// as `mutability`, whose origin is the untracked one: mutable unless
    /// `mutability` is closed and immutable.
    pub fn untracked(ctx: &Context, referent: TypeHandle, mutability: OriginMutSlot) -> TypeHandle {
        Self::untracked_in(ctx, referent, mutability, PayloadAddressSpace::Known(0))
    }

    /// [`Self::untracked`] in `address_space`.
    pub fn untracked_in(
        ctx: &Context,
        referent: TypeHandle,
        mutability: OriginMutSlot,
        address_space: PayloadAddressSpace,
    ) -> TypeHandle {
        let origin = untracked(ctx, mutability != OriginMutSlot::Known(false));
        let origin = TypedOrigin::new(ctx, origin, mutability);
        Self::get(ctx, referent, origin, address_space).into()
    }

    /// The reference to a `referent` in the generic address space, mutable or
    /// not, over the signature's own implicit origin `index`, which upstream
    /// types an argument passed by address by.
    pub fn implicit(ctx: &Context, referent: TypeHandle, index: u32, mutable: bool) -> TypeHandle {
        let origin = OriginKey::new(ctx, OriginPayload::Implicit { depth: 0, index });
        let origin = TypedOrigin::new(ctx, origin, OriginMutSlot::Known(mutable));
        Self::get(ctx, referent, origin, PayloadAddressSpace::Known(0)).into()
    }

    /// The type this reference is.
    pub fn handle(&self, ctx: &Context) -> TypeHandle {
        Self::get(
            ctx,
            self.referent,
            self.origin.clone(),
            self.address_space.clone(),
        )
        .into()
    }

    /// Whether the reference is known to be mutable.
    pub fn is_mutable(&self, ctx: &Context) -> bool {
        self.origin.mutability(ctx) == Some(OriginMutSlot::Known(true))
    }

    /// Whether it is the type a declaration gives an argument it takes by
    /// address without a `ref` clause: a reference over the argument's own
    /// implicit origin ([`Self::implicit`]).
    pub fn over_implicit_origin(&self, ctx: &Context) -> bool {
        matches!(self.origin.origin.get(ctx), OriginPayload::Implicit { .. })
    }

    /// The reference with its permission immutable, its origin and address
    /// space kept.
    pub fn immutable(&self, ctx: &Context) -> TypeHandle {
        let origin = TypedOrigin {
            origin: self.origin.origin,
            ty: OriginType::get(ctx, OriginMutSlot::Known(false)).into(),
        };
        Self::get(ctx, self.referent, origin, self.address_space.clone()).into()
    }
}

/// `!lit.ref.pack<elements, origin : !lit.origin<m>>`: one reference to
/// each element, all under one origin, in the generic address space.
#[pliron_type(
    name = "lit.ref_pack",
    format = "`<[` vec($elements, CharSpace(`,`)) `], ` $origin `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct RefPackType {
    pub elements: Vec<TypeHandle>,
    pub origin: TypedOrigin,
}

impl RefPackType {
    /// The reference the pack holds to each element.
    pub fn references(&self, ctx: &Context) -> Vec<TypeHandle> {
        let space = PayloadAddressSpace::Known(0);
        let reference = |&held| RefType::get(ctx, held, self.origin.clone(), space.clone()).into();
        self.elements.iter().map(reference).collect()
    }
}
