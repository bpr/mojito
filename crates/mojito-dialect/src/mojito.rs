//! Gap types: MIR types no upstream type names, each a gap
//! `docs/notes/hlcf-dialect.md` §Gaps lists. [`crate::types`] maps them
//! to and from `TyKind`.

use pliron::derive::{CloneIntoContext, CloneTypeIntoContext, StableHash, pliron_type};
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
