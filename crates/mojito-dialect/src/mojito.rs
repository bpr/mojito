//! Gap types: MIR types and parameter meta-types no upstream type names.
//!
//! Each is a gap `docs/notes/hlcf-dialect.md` §Gaps lists. [`crate::types`]
//! maps the MIR types to and from `TyKind`, and [`crate::kgen::param`] the
//! meta-types to and from `MetaTy`.

use pliron::derive::{CloneIntoContext, CloneTypeIntoContext, StableHash, format, pliron_type};
use pliron::r#type::TypeHandle;

/// `mojito.infer`: `TyKind::Infer`.
///
/// It is the meta-type `MetaTy::of_value` gives a constant whose value does
/// not carry its type (a frozen pointer, a stored reference, a function
/// symbol, a removed argument). Upstream types each of these constants.
#[pliron_type(name = "mojito.infer", format, generate_get = true, verifier = "succ")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct InferType;

/// `mojito.runtime_pack<(…)>`: a heterogeneous `*args` collector's
/// storage. Upstream passes a `VariadicPack` of references instead.
#[pliron_type(
    name = "mojito.runtime_pack",
    format = "`<(` vec($0, CharSpace(`,`)) `)>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct RuntimePackType(pub Vec<TypeHandle>);

/// `mojito.variadic_pack<T>`: a homogeneous `*args: T` collector's
/// storage. Upstream passes a `VariadicList` instead.
#[pliron_type(
    name = "mojito.variadic_pack",
    format = "`<` $0 `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct VariadicPackType(pub TypeHandle);

/// `mojito.comptime_list<T>`: a compile-time list's shape while it
/// materializes. Upstream's compile-time list is the `List` struct.
#[pliron_type(
    name = "mojito.comptime_list",
    format = "`<` $0 `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct ComptimeListType(pub TypeHandle);

/// `mojito.meta_tuple<(…)>`: `MetaTy::Tuple`, one meta-type per element.
///
/// It types a compile-time tuple or a parameter list whose elements differ
/// in meta-type. Upstream types a compile-time tuple as the `Tuple`
/// struct, and has no list of mixed meta-types.
#[pliron_type(
    name = "mojito.meta_tuple",
    format = "`<(` vec($0, CharSpace(`,`)) `)>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct MetaTupleType(pub Vec<TypeHandle>);

/// `mojito.meta_list<[…]>`: `MetaTy::List`, a compile-time list typed one
/// meta-type per element. Upstream types it as `List[T]`.
#[pliron_type(
    name = "mojito.meta_list",
    format = "`<[` vec($0, CharSpace(`,`)) `]>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct MetaListType(pub Vec<TypeHandle>);

/// `mojito.meta_set<{…}>`: `MetaTy::Set`, a compile-time set typed one
/// meta-type per element. Upstream types it as `Set[T]`.
#[pliron_type(
    name = "mojito.meta_set",
    format = "`<{` vec($0, CharSpace(`,`)) `}>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct MetaSetType(pub Vec<TypeHandle>);

/// `mojito.meta_dict<{k: v, …}>`: `MetaTy::Dict`, a compile-time dictionary
/// typed one meta-type per key and per value. Upstream types it as
/// `Dict[K, V]`.
#[pliron_type(
    name = "mojito.meta_dict",
    format = "`<{` vec($0, CharSpace(`,`)) `}>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct MetaDictType(pub Vec<MetaDictEntry>);

/// A `mojito.meta_dict` entry's key and value meta-types.
#[format("$key `: ` $value")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct MetaDictEntry {
    pub key: TypeHandle,
    pub value: TypeHandle,
}
