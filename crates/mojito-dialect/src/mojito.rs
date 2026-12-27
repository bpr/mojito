//! Gaps: types, parameter meta-types, and body and declaration facts no
//! upstream type or attribute names.
//!
//! Each is a gap `docs/notes/hlcf-dialect.md` §Gaps lists. [`crate::types`]
//! maps the [`Ty`]s to and from `TyKind`, and [`crate::kgen::param`] the
//! meta-types to and from `MetaTy`. The attributes ([`BodyAttr`],
//! [`FnDeclAttr`], [`SpanAttr`]) are what a `kgen.generator` and a location
//! carry beyond upstream's slots ([`crate::import`]), and [`StructDeclAttr`]
//! and [`ConditionsAttr`] what a `lit.struct_decl` and its `kgen.conformance`
//! tables carry beyond theirs ([`crate::lit::structs`]), and [`TraitFnAttr`]
//! what a trait requirement's `lit.fn` carries beyond its own
//! ([`crate::lit::traits`]). The calls' gaps are in [`call`], and the
//! constants' in [`constant`], the memory ops' in [`memory`], the aggregate
//! ops' in [`aggregate`], the scalar ops' in [`scalar`], the lifecycle ops' in
//! [`lifecycle`], the variant reads' in [`variant`], the variable slots' and
//! places' in [`slot`], the loan markers' in [`loan`], the atomic,
//! external-call, and LLVM-intrinsic ops' in [`foreign`], and the lowering
//! passes' conversion cast in [`cast`] and run-time check in [`trap`].

use pliron::context::{Context, Ptr};
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, CloneTypeIntoContext, StableHash, format,
    pliron_attr, pliron_type,
};
use pliron::location::Location;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use crate::kgen::param::{ParamKey, PayloadBinder};
use crate::kgen::pog::{ConstraintKey, OptionalNumber};
use crate::value::{ErrorSlot, Reg};

pub mod aggregate;
pub mod call;
pub mod cast;
pub mod constant;
pub mod foreign;
pub mod lifecycle;
pub mod loan;
pub mod memory;
pub mod scalar;
pub mod slot;
pub mod trap;
pub mod variant;

pliron::dict_key!(
    /// The key of a `kgen.generator`'s, `kgen.extern_generator`'s, or
    /// `kgen.func`'s symbol ([`pliron::builtin::attributes::StringAttr`]):
    /// Pliron's symbol names are identifiers, MLIR's and Mojito's are strings.
    ATTR_KEY_MOJITO_SYMBOL,
    "mojito_symbol"
);
pliron::dict_key!(
    /// The key of a `kgen.generator`'s or `kgen.func`'s [`BodyAttr`].
    ATTR_KEY_MOJITO_BODY,
    "mojito_body"
);
pliron::dict_key!(
    /// The key of a generator's [`FnDeclAttr`], present exactly when the
    /// program declares the function.
    ATTR_KEY_MOJITO_FN_DECL,
    "mojito_fn_decl"
);

pliron::dict_key!(
    /// The key of a declared `kgen.func`'s source declaration signature
    /// ([`pliron::builtin::attributes::TypeAttr`] of the `!kgen.generator`
    /// a `kgen.generator` would carry as its `funcTypeGenerator`), which
    /// upstream's concrete function does not keep: its own
    /// `funcTypeGenerator` is the concrete signature at its entry.
    ATTR_KEY_MOJITO_DECLARATION,
    "mojito_declaration"
);
pliron::dict_key!(
    /// The key of a `lit.struct_decl`'s [`StructDeclAttr`].
    ATTR_KEY_MOJITO_STRUCT_DECL,
    "mojito_struct_decl"
);

pliron::dict_key!(
    /// The key of a trait requirement's `lit.fn`'s [`TraitFnAttr`].
    ATTR_KEY_MOJITO_TRAIT_FN,
    "mojito_trait_fn"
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

/// `mojito.index`: MLIR's builtin `index`, which Pliron's builtin dialect
/// does not yet provide.
#[pliron_type(name = "mojito.index", format, generate_get = true, verifier = "succ")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct IndexType;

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

/// `mojito.span<start, end, origin>`: a span's offsets and origin.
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

/// `mojito.uniqued_loc<L>`: the location `L`, which its context holds once.
///
/// MLIR uniques every location in its context, so an op's is one pointer.
/// A Pliron op owns its location, so an op the lowering to LLVM reads
/// carries this as the metadata of a fused location of nothing else
/// ([`crate::location::uniqued`]).
#[pliron_attr(name = "mojito.uniqued_loc", format = "`<` $0 `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct UniquedLocAttr(pub Uniqued<Location>);

/// `mojito.try_error_slots<[…]>`: per `except` region of a `lit.try`, the
/// error slot its raises fill ([`PayloadErrorSlot`]).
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
pub struct TryErrorSlotsAttr(pub Vec<PayloadErrorSlot>);

/// `mojito.body`: what a body keeps beyond its `kgen.generator`'s region and
/// `functionType`.
///
/// - `error_slot`: the function's error slot ([`PayloadErrorSlot`]),
///   which upstream passes as the `byref_error` argument.
/// - the removed parameters and arguments: upstream's
///   `RemoveUnusedParams` result, which upstream applies rather than keeps.
///
/// The body reads its signature from the generator, as upstream's does. The
/// register count is not kept: a body counts one past the highest register it
/// names ([`crate::rewriter::named_register_bound`]), and only a value carries
/// a register's type and span, as in MLIR.
#[pliron_attr(
    name = "mojito.body",
    format = "`<` $error_slot `, [` vec($removed_params, CharSpace(`,`)) `], [` vec($callee_removed_params, CharSpace(`,`)) `], [` vec($removed_args, CharSpace(`,`)) `], [` vec($callee_removed_args, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct BodyAttr {
    pub error_slot: PayloadErrorSlot,
    pub removed_params: Vec<PayloadParamId>,
    pub callee_removed_params: Vec<CalleeParams>,
    pub removed_args: Vec<u32>,
    pub callee_removed_args: Vec<CalleeArgs>,
}

/// The error slot a body or a `lit.try` handler names.
///
/// `Some(N)` is the register holding its address after `lower-memory`,
/// and `Var(N)` the variable slot `vN` before it, as upstream's
/// `findNearestErrorSlot` returns a `lit.var.decl`. A register prints as
/// an `OptionalNumber` does.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadErrorSlot {
    Absent,
    Some(u32),
    Var(u32),
}

impl PayloadErrorSlot {
    pub const fn import(slot: Option<ErrorSlot>) -> Self {
        match slot {
            None => Self::Absent,
            Some(ErrorSlot::Address(reg)) => Self::Some(reg.0),
            Some(ErrorSlot::Var(var)) => Self::Var(var),
        }
    }

    pub const fn export(self) -> Option<ErrorSlot> {
        match self {
            Self::Absent => None,
            Self::Some(reg) => Some(ErrorSlot::Address(Reg(reg))),
            Self::Var(var) => Some(ErrorSlot::Var(var)),
        }
    }

    /// The register holding the slot's address, after `lower-memory`.
    pub const fn register(self) -> Option<u32> {
        match self {
            Self::Some(reg) => Some(reg),
            Self::Absent | Self::Var(_) => None,
        }
    }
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

/// `mojito.fn_decl`: what a function declaration keeps beyond its generator's
/// `funcTypeGenerator` and `inlineLevel`.
///
/// - `method`: the signature's first input is the receiver, typed
///   `kgen.param<Self>` (a `ref` one `!lit.ref<kgen.param<Self>, o>`), as
///   upstream's method signature holds `self`; it tells the receiver from
///   a parameter spelled `self`.
/// - `synthesized`: the compiler synthesized the function. Upstream's
///   `lit.fn` has `synthetic`; `kgen.generator` has no such slot.
/// - `enclosing`: the declaration a nested function is declared in, which
///   upstream nests the `lit.fn` in.
/// - `region_binders`: the enclosing `comptime for` indices, as the input
///   list of a `!kgen.generator` over `kgen.none`.
#[pliron_attr(
    name = "mojito.fn_decl",
    format = "`<` $method `, ` $synthesized `, ` $enclosing `, ` $region_binders `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct FnDeclAttr {
    pub method: bool,
    pub synthesized: bool,
    pub enclosing: OptionalName,
    pub region_binders: TypeHandle,
}

impl FnDeclAttr {
    /// The one the function op `op` carries; `None` for a function nothing
    /// declares, such as the module initializer.
    pub fn of(ctx: &Context, op: Ptr<Operation>) -> Option<Self> {
        op.deref(ctx)
            .attributes
            .get::<Self>(&ATTR_KEY_MOJITO_FN_DECL)
            .cloned()
    }
}

/// `mojito.struct_decl`: what a struct declaration keeps beyond its
/// `lit.struct_decl`'s slots and body.
///
/// - `module`: the declaring module's dotted path, which upstream's
///   `lit.file_module` nesting gives.
/// - `declared`: each declared conformance's conditions, one list per
///   `canonicalTrait` symbol, where upstream's `!lit.trait` holds one
///   constraint per symbol.
/// - `members`: the member table, where upstream nests the member
///   functions in the declaration.
/// - `explicit_destructors`, `explicit_destroy_declared`, and
///   `explicit_destroy_fields`: the explicit-destroy facts beyond
///   `linearTypeErrorMsg`, each map sorted by key.
/// - `provided_defaults`: the inherited defaults an own member provides,
///   the stubs upstream declares and drops.
/// - `parameterized_associated_types` and
///   `parameterized_associated_values`: the associated members with
///   parameters of their own, which no `lit.alias_decl` holds.
#[pliron_attr(
    name = "mojito.struct_decl",
    format = "`<` $module `, [` vec($declared, CharSpace(`,`)) `], [` vec($members, CharSpace(`,`)) `], [` vec($explicit_destructors, CharSpace(`,`)) `], ` $explicit_destroy_declared `, [` vec($explicit_destroy_fields, CharSpace(`,`)) `], [` vec($provided_defaults, CharSpace(`,`)) `], [` vec($parameterized_associated_types, CharSpace(`,`)) `], [` vec($parameterized_associated_values, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StructDeclAttr {
    pub module: String,
    pub declared: Vec<Conditions>,
    pub members: Vec<PayloadMember>,
    pub explicit_destructors: Vec<PayloadDestructor>,
    pub explicit_destroy_declared: bool,
    pub explicit_destroy_fields: Vec<PayloadObligatedField>,
    pub provided_defaults: Vec<PayloadProvidedDefault>,
    pub parameterized_associated_types: Vec<PayloadAssociatedType>,
    pub parameterized_associated_values: Vec<PayloadAssociatedValue>,
}

/// `mojito.trait_fn<arity>`: what a trait requirement keeps beyond its
/// `lit.fn`'s slots: how many parameters it spells, its receiver aside,
/// as the overload scan counts them.
#[pliron_attr(name = "mojito.trait_fn", format = "`<` $arity `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct TraitFnAttr {
    pub arity: u64,
}

/// `mojito.conditions<[…]>`: a `kgen.conformance`'s conditions, any of
/// which the struct's arguments satisfy for it to conform. Upstream's
/// `constraint` is one `#kgen.constraint`.
#[pliron_attr(
    name = "mojito.conditions",
    format = "`<[` vec($0, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ConditionsAttr(pub Vec<ConstraintKey>);

/// One declared conformance's conditions.
#[format("`[` vec($conditions, CharSpace(`,`)) `]`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct Conditions {
    pub conditions: Vec<ConstraintKey>,
}

/// One member table entry: its key and the symbol of the function that
/// is it.
#[format("`<` $member `, ` $symbol `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadMember {
    pub member: String,
    pub symbol: String,
}

/// A named destructor and whether it raises.
#[format("`<` $name `, ` $raises `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadDestructor {
    pub name: String,
    pub raises: bool,
}

/// A field whose type carries its own explicit-destroy obligation, and
/// that type's struct.
#[format("`<` $field `, ` $owner `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadObligatedField {
    pub field: String,
    pub owner: String,
}

/// An inherited default an own member provides: its method name and
/// declared arity.
#[format("`<` $name `, ` $arity `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadProvidedDefault {
    pub name: String,
    pub arity: u64,
}

/// An associated type with parameters of its own: its parameters, in
/// declaration order, and its template.
#[format("`<` $name `, [` vec($params, CharSpace(`,`)) `], ` $template `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadAssociatedType {
    pub name: String,
    pub params: Vec<PayloadAssociatedParameter>,
    pub template: TypeHandle,
}

/// One parameter of a [`PayloadAssociatedType`], keyed as its template
/// names it.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadAssociatedParameter {
    Type(PayloadBinder),
    Value(PayloadBinder),
    Origin(u32),
}

/// A compile-time value member with parameters of its own: its
/// parameters, a `!kgen.generator` over `kgen.none`, and its body.
#[format("`<` $name `, ` $params `, ` $body `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadAssociatedValue {
    pub name: String,
    pub params: TypeHandle,
    pub body: ParamKey,
}

/// An optional symbol.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum OptionalName {
    Absent,
    Some(String),
}
