//! Upstream LIT's types, each holding every field its MIR kind holds.
//!
//! [`crate::types`] maps them to and from `TyKind`. A Pliron type's name
//! is an identifier, so an upstream mnemonic's inner `.` is spelled `_`
//! (`!lit.origin.set` is `lit.origin_set`).
//!
//! An origin is still an encoded leaf ([`Encoded`]) until the `lit` origin
//! attributes land, and a reference keeps its mutability beside it, where
//! upstream holds it as the origin's type (`!lit.origin<m>`).

use pliron::derive::{CloneIntoContext, CloneTypeIntoContext, StableHash, format, pliron_type};
use pliron::r#type::TypeHandle;

use mojito_types::origin::Origin;

use crate::carrier::Encoded;
use crate::kgen::param::ParamKey;
use crate::types::{PayloadAddressSpace, PayloadMutability, PayloadTyArg};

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

/// `!lit.ref<referent, origin, address_space>`.
#[pliron_type(
    name = "lit.ref",
    format = "`<` $referent `, ` $origin `, ` $mutability `, ` $address_space `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct RefType {
    pub referent: TypeHandle,
    pub origin: Encoded<Origin>,
    pub mutability: PayloadMutability,
    pub address_space: PayloadAddressSpace,
}

/// `!lit.ref.pack<elements, origin>`: one reference to each element, all
/// under one origin, in the generic address space.
#[pliron_type(
    name = "lit.ref_pack",
    format = "`<[` vec($elements, CharSpace(`,`)) `], ` $origin `, ` $mutability `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct RefPackType {
    pub elements: Vec<TypeHandle>,
    pub origin: Encoded<Origin>,
    pub mutability: PayloadMutability,
}
