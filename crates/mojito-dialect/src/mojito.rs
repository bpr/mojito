//! Gaps: MIR types, parameter meta-types, and body and declaration facts
//! no upstream type or attribute names.
//!
//! Each is a gap `docs/notes/hlcf-dialect.md` §Gaps lists. [`crate::types`]
//! maps the MIR types to and from `TyKind`, and [`crate::kgen::param`] the
//! meta-types to and from `MetaTy`. The attributes ([`BodyAttr`],
//! [`FnDeclAttr`], [`SpanAttr`]) are what a `kgen.generator` and a
//! location carry beyond upstream's slots ([`crate::import`]).

use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, CloneTypeIntoContext, StableHash, format,
    pliron_attr, pliron_type,
};
use pliron::location::Location;
use pliron::r#type::TypeHandle;

use crate::kgen::pog::{OptionalNumber, OptionalType};

pliron::dict_key!(
    /// The key of a `kgen.generator`'s or `kgen.extern.generator`'s MIR
    /// symbol ([`pliron::builtin::attributes::StringAttr`]): Pliron's symbol
    /// names are identifiers, MLIR's and MIR's are strings.
    ATTR_KEY_MOJITO_SYMBOL,
    "mojito_symbol"
);
pliron::dict_key!(
    /// The key of a `kgen.generator`'s [`BodyAttr`].
    ATTR_KEY_MOJITO_BODY,
    "mojito_body"
);
pliron::dict_key!(
    /// The key of a generator's [`FnDeclAttr`], present exactly when MIR
    /// declares the function.
    ATTR_KEY_MOJITO_FN_DECL,
    "mojito_fn_decl"
);

pliron::dict_key!(
    /// The key of an `hlcf.comptime_for`'s loop-variable value over its
    /// binder (a [`crate::kgen::param::ParamAttr`]),
    /// `ComptimeSequence::next_value`, which no upstream slot holds.
    ATTR_KEY_MOJITO_NEXT_VALUE,
    "mojito_next_value"
);
pliron::dict_key!(
    /// The key of a `lit.try`'s [`TryErrorSlotsAttr`].
    ATTR_KEY_MOJITO_TRY_ERROR_SLOTS,
    "mojito_try_error_slots"
);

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

/// `mojito.span<start, end, origin>`: a MIR span's offsets and origin.
///
/// It holds the byte offsets and the variable the span originates in, the
/// metadata of the fused location that carries it ([`crate::location`]).
/// Upstream's locations hold a file, line, and column alone.
#[pliron_attr(
    name = "mojito.span",
    format = "`<` $start `, ` $end `, ` $origin `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SpanAttr {
    pub start: u64,
    pub end: u64,
    pub origin: OptionalNumber,
}

/// `mojito.try_error_slots<[…]>`: per `except` region of a `lit.try`, the
/// register holding the address of the error slot its raises fill.
///
/// It names them as [`BodyAttr`]'s `error_slot` names the function's.
/// Upstream's raise path names the handler's `__try_error__` declaration,
/// which the op does not hold.
#[pliron_attr(
    name = "mojito.try_error_slots",
    format = "`<[` vec($0, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct TryErrorSlotsAttr(pub Vec<OptionalNumber>);

/// `mojito.body`: what a MIR body keeps beyond its `kgen.generator`'s
/// region and `functionType`.
///
/// - `registers`: the register count, as upstream's values are unnumbered.
/// - `param_types`, `owned_params`, `deinit_params`, `ref_params`,
///   `returns_reference`, `raises`, `error_type`: the body's own copy of
///   its signature, which upstream reads from the generator's.
/// - `error_slot`: the register holding the error slot's address, which
///   upstream passes as the `byref_error` argument.
/// - `orphans`: registers no value defines, with their types and spans.
/// - the removed parameters and arguments: upstream's
///   `RemoveUnusedParams` result, which upstream applies rather than keeps.
#[pliron_attr(
    name = "mojito.body",
    format = "`<` $registers `, [` vec($param_types, CharSpace(`,`)) `], [` vec($owned_params, CharSpace(`,`)) `], [` vec($deinit_params, CharSpace(`,`)) `], [` vec($ref_params, CharSpace(`,`)) `], ` $returns_reference `, ` $raises `, ` $error_type `, ` $error_slot `, [` vec($orphans, CharSpace(`,`)) `], [` vec($removed_params, CharSpace(`,`)) `], [` vec($callee_removed_params, CharSpace(`,`)) `], [` vec($removed_args, CharSpace(`,`)) `], [` vec($callee_removed_args, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct BodyAttr {
    pub registers: u32,
    pub param_types: Vec<TypeHandle>,
    pub owned_params: Vec<bool>,
    pub deinit_params: Vec<bool>,
    pub ref_params: Vec<bool>,
    pub returns_reference: bool,
    pub raises: bool,
    pub error_type: OptionalType,
    pub error_slot: OptionalNumber,
    pub orphans: Vec<Orphan>,
    pub removed_params: Vec<PayloadParamId>,
    pub callee_removed_params: Vec<CalleeParams>,
    pub removed_args: Vec<u32>,
    pub callee_removed_args: Vec<CalleeArgs>,
}

/// A register no value defines, kept for its type and span.
#[format("`<` $reg `, ` $ty `, ` $loc `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct Orphan {
    pub reg: u32,
    pub ty: OptionalType,
    pub loc: Location,
}

/// A compile-time parameter's identity: its owner and slot.
#[format("`<` $owner `, ` $slot `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadParamId {
    pub owner: String,
    pub slot: u64,
}

/// A callee and the parameters a body's removed parameters discounted a
/// forward to.
#[format("`<` $callee `, [` vec($params, CharSpace(`,`)) `]>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct CalleeParams {
    pub callee: String,
    pub params: Vec<PayloadParamId>,
}

/// A callee and the argument slots a body relied on dropping a forward to.
#[format("`<` $callee `, [` vec($args, CharSpace(`,`)) `]>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct CalleeArgs {
    pub callee: String,
    pub args: Vec<u32>,
}

/// `mojito.fn_decl`: what a MIR function declaration keeps beyond its
/// generator's `funcTypeGenerator` and `inlineLevel`.
///
/// - `method`: the signature's first input is the receiver, typed
///   `kgen.param<Self>`, as upstream's method signature holds `self`; it
///   tells the receiver from a parameter spelled `self`.
/// - `synthesized`: the compiler synthesized the function. Upstream's
///   `lit.fn` has `synthetic`; `kgen.generator` has no such slot.
/// - `kw_variadic_index`: where the keyword collector stands.
/// - `param_writes` and `reference_binders`: each parameter's write and
///   handle-mutability facts, which upstream types into the argument
///   (`!lit.ref<T, origin>`, R3069).
/// - `enclosing`: the declaration a nested function is declared in, which
///   upstream nests the `lit.fn` in.
/// - `region_binders`: the enclosing `comptime for` indices, as the input
///   list of a `!kgen.generator` over `kgen.none`.
#[pliron_attr(
    name = "mojito.fn_decl",
    format = "`<` $method `, ` $synthesized `, ` $kw_variadic_index `, [` vec($param_writes, CharSpace(`,`)) `], [` vec($reference_binders, CharSpace(`,`)) `], ` $enclosing `, ` $region_binders `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct FnDeclAttr {
    pub method: bool,
    pub synthesized: bool,
    pub kw_variadic_index: OptionalNumber,
    pub param_writes: Vec<bool>,
    pub reference_binders: Vec<OptionalNumber>,
    pub enclosing: OptionalName,
    pub region_binders: TypeHandle,
}

/// An optional symbol.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OptionalName {
    Absent,
    Some(String),
}
