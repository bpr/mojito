//! Upstream KGEN's types (`KGENTypes.td`), each holding every field its
//! [`TyKind`](mojito_types::types::TyKind) holds. [`crate::types`] maps them
//! to and from `TyKind`.

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, CloneTypeIntoContext, StableHash, format, pliron_type};
use pliron::r#type::TypeHandle;

use super::func::FnMetadata;
use super::param::{ParamKey, PayloadBinder};
use super::pog::{DeclExtra, PogList};
use crate::types::{PayloadAddressSpace, PayloadDtype, PayloadTyArg};
use mojito_ast::ast::Dtype;

/// `!kgen.none`: the type of `None`.
#[pliron_type(name = "kgen.none", format, generate_get = true, verifier = "succ")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct NoneType;

/// `!kgen.never`: the bottom type.
#[pliron_type(name = "kgen.never", format, generate_get = true, verifier = "succ")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct NeverType;

/// `!kgen.string`: a `StringLiteral`'s value.
#[pliron_type(name = "kgen.string", format, generate_get = true, verifier = "succ")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct StringType;

/// `!kgen.dtype`: a `DType`'s value.
#[pliron_type(name = "kgen.dtype", format, generate_get = true, verifier = "succ")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct DTypeType;

/// `!kgen.deferred`: an untyped `__mlir_attr`.
#[pliron_type(name = "kgen.deferred", format, generate_get = true, verifier = "succ")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct DeferredType;

/// `!kgen.target`: a compilation target's attribute.
#[pliron_type(name = "kgen.target", format, generate_get = true, verifier = "succ")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct TargetType;

/// `!kgen.type`: the type of every type and trait.
#[pliron_type(name = "kgen.type", format, generate_get = true, verifier = "succ")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct TypeType;

/// `!kgen.simd<size, dtype>`, of which `!kgen.scalar<dtype>` is the
/// width-one alias.
#[pliron_type(
    name = "kgen.simd",
    format = "`<` $width `, ` $dtype `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct SimdType {
    pub width: SimdWidthSlot,
    pub dtype: SimdDtypeSlot,
}

impl SimdType {
    /// `!kgen.scalar<dtype>`, the storage of one lane of `dtype`.
    pub fn scalar(ctx: &Context, dtype: Dtype) -> TypeHandle {
        let dtype = SimdDtypeSlot::Known(PayloadDtype(dtype));
        Self::get(ctx, SimdWidthSlot::Known(1), dtype).into()
    }
}

/// A `!kgen.simd`'s size: a lane count, or the `SIMDLength`-valued
/// expression a symbolic declaration holds (`SimdWidth::Expr`).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum SimdWidthSlot {
    Known(i64),
    Expr(ParamKey),
}

/// A `!kgen.simd`'s dtype: a `DType`, KGEN's `address` dtype, which no
/// public `DType` names, or a `DType`-valued expression.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum SimdDtypeSlot {
    Known(PayloadDtype),
    Address,
    Expr(ParamKey),
}

/// `!kgen.pointer<element, address_space>`.
#[pliron_type(
    name = "kgen.pointer",
    format = "`<` $element `, ` $address_space `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct PointerType {
    pub element: TypeHandle,
    pub address_space: PayloadAddressSpace,
}

impl PointerType {
    /// The pointer to an `element` in the generic address space.
    pub fn generic(ctx: &Context, element: TypeHandle) -> TypeHandle {
        Self::get(ctx, element, PayloadAddressSpace::Known(0)).into()
    }
}

/// `!kgen.func<values, metadata, argListAttrs>`: a function's value
/// signature (`builtin.function`, one result), its conventions, effects,
/// and origin metadata (`#kgen.fn_metadata`), and its argument list.
#[pliron_type(
    name = "kgen.func",
    format = "`<` $values `, ` $metadata `, ` $args `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct FuncType {
    pub values: TypeHandle,
    pub metadata: FnMetadata,
    pub args: PogList,
}

/// `!kgen.generator<inputParamTypes, body, paramListAttrs>`: a generator's
/// parameter types and list over the type applying them yields.
///
/// The body is a `!kgen.func` for a generic function. `decls` holds what
/// each declaration keeps beyond its input type and pog ([`DeclExtra`]).
#[pliron_type(
    name = "kgen.generator",
    format = "`<[` vec($inputs, CharSpace(`,`)) `], ` $body `, ` $params `, [` vec($decls, CharSpace(`,`)) `]>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct GeneratorType {
    pub inputs: Vec<TypeHandle>,
    pub body: TypeHandle,
    pub params: PogList,
    pub decls: Vec<DeclExtra>,
}

/// `!kgen.param_list<element>`.
#[pliron_type(
    name = "kgen.param_list",
    format = "`<` $0 `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct ParamListType(pub TypeHandle);

/// `!kgen.struct<(…)>`: a tuple's storage, as upstream's `Tuple` holds
/// its elements.
#[pliron_type(
    name = "kgen.struct",
    format = "`<(` vec($0, CharSpace(`,`)) `)>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct StructType(pub Vec<TypeHandle>);

/// `!kgen.variant<…>`: a tagged union, its alternatives in tag order.
#[pliron_type(
    name = "kgen.variant",
    format = "`<` vec($0, CharSpace(`,`)) `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct VariantType(pub Vec<TypeHandle>);

/// `!kgen.param<attr>`: the type a type-valued parameter expression denotes.
/// Upstream holds one typed attribute; [`ParamTypeBody`] names the forms
/// Mojito keeps apart.
#[pliron_type(
    name = "kgen.param",
    format = "`<` $0 `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct ParamType(pub ParamTypeBody);

/// The expression a `!kgen.param` holds, each form documented with the
/// upstream attribute it stands for.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum ParamTypeBody {
    /// `#kgen.param.decl.ref` to a type binder (`TyKind::Param`), with
    /// its trait bounds, which Mojito's decl-ref meta-type does not carry
    /// as upstream's `!lit.trait<…>` does, its callable-trait contract,
    /// and the trait-valued binder bounding it.
    #[format(
        "`<` $binder ` [` vec($bounds, CharSpace(`,`)) `]; ` opt($callable_bound) `; ` opt($trait_param) `>`"
    )]
    Binder {
        binder: PayloadBinder,
        bounds: Vec<String>,
        callable_bound: Option<TypeHandle>,
        trait_param: Option<PayloadBinder>,
    },
    /// `#kgen.param.decl.ref` to a trait's `Self` (`TyKind::SelfType`).
    SelfType,
    /// `#kgen.get_witness`: an associated type of `base`, applied to
    /// `args` when it is parameterized (`TyKind::Assoc`).
    #[format("`<` $base `, ` $name ` [` vec($args, CharSpace(`,`)) `]>`")]
    Assoc {
        base: TypeHandle,
        name: String,
        args: Vec<PayloadTyArg>,
    },
    /// Any other type-valued expression (`TyKind::Dependent`): a
    /// selection, a list element, a reflected field type.
    Expr(ParamKey),
}
