//! What a fold asks of the type of a parameter, over type handles.
//!
//! The type a
//! parameter names ([`named_type`]) is the first operand of an operator
//! whose result the operands do not type.

use std::cell::{Cell, Ref};

use pliron::builtin::types::IntegerType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::IntLiteral;
use mojito_symbol::symbol::{is_stdlib_string_struct, struct_template};

use super::error::ParamError;
use super::param_op::ParamOp;
use super::value::{PayloadValue, PayloadValueField};
use super::{ParamKey, PayloadNode};
use crate::display::{ParameterType, laneless_simd_message, source};
use crate::kgen::types::{
    DTypeType, FuncType, GeneratorType, ParamListType, ParamType, ParamTypeBody, SimdDtypeSlot,
    SimdType, SimdWidthSlot, StringType, TypeType,
};
use crate::kgen::utils::mentions;
use crate::library_names::{ADDRESS_SPACE_VALUE_FIELD, MLIR_VALUE_FIELD};
use crate::lit::types::{MetaType, StructType, TraitType};
use crate::mojito::{IndexType, MetaListType, MetaTupleType};
use crate::pop::types::{FloatLiteralType, IntLiteralType};
use crate::types::{PayloadDtype, PayloadTyArg, dyn_cast, isa};

/// The integer domains the canonical polynomial ranges over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntDomain {
    Int,
    UInt,
    /// `Int`'s `!kgen.scalar<index>` storage, its `_mlir_value`.
    IntStorage,
    /// `UInt`'s `!kgen.scalar<ui64>` storage.
    UIntStorage,
    /// The MLIR builtin `index` of the 64-bit host target.
    Index,
    Literal,
}

impl IntDomain {
    /// The storage domain of a scalar domain, its `_mlir_value`'s.
    pub const fn storage(self) -> Option<Self> {
        match self {
            Self::Int => Some(Self::IntStorage),
            Self::UInt => Some(Self::UIntStorage),
            _ => None,
        }
    }

    /// Reduce a coefficient into the domain: machine domains wrap at 64 bits,
    /// the literal domain is exact.
    pub fn reduce(self, value: &IntLiteral) -> IntLiteral {
        match self {
            Self::Int | Self::IntStorage | Self::Index => value
                .wrapping_signed(64)
                .map_or_else(|| value.clone(), IntLiteral::from),
            Self::UInt | Self::UIntStorage => value
                .wrapping_unsigned(64)
                .map_or_else(|| value.clone(), IntLiteral::from),
            Self::Literal => value.clone(),
        }
    }
}

/// A `Bool` or its `!kgen.scalar<bool>` storage: the two domains of
/// `Bool`'s operators.
///
/// The operators' builtin bodies apply `pop.simd.and`, `or`, and `xor` to
/// the storages and create the `Bool` back. One canonical form serves both,
/// and `struct.extract` and `struct.create` map it node by node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoolDomain {
    Bool,
    Storage,
}

impl BoolDomain {
    /// The other domain: a `Bool`'s storage, or the `Bool` a storage creates.
    #[must_use]
    pub const fn image(self) -> Self {
        match self {
            Self::Bool => Self::Storage,
            Self::Storage => Self::Bool,
        }
    }
}

/// The kinds of literal whose type carries its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiteralKind {
    String,
    Int,
    Float,
}

/// `ty` as a diagnostic spells it.
pub fn spelled(ctx: &Context, ty: TypeHandle) -> String {
    source(ctx, ParameterType(ty)).to_string()
}

/// The type `ty` as a diagnostic spells it, where [`spelled`] spells the
/// meta-type of its values.
pub fn spelled_type(ctx: &Context, ty: TypeHandle) -> String {
    source(ctx, ty).to_string()
}

/// The type `result`, an operand of `op`, names.
pub fn named_type(ctx: &Context, op: ParamOp, result: ParamKey) -> Result<TypeHandle, ParamError> {
    match result.node(ctx) {
        Some(PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty))) => Ok(*ty),
        _ => Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: "a type".to_string(),
            found: spelled(ctx, result.ty(ctx)),
        }),
    }
}

/// The type `result` names, whose lanes `op` gives a value: one with a dtype
/// no lane exists for is unsupported.
pub fn lane_type(ctx: &Context, op: ParamOp, result: ParamKey) -> Result<TypeHandle, ParamError> {
    let ty = named_type(ctx, op, result)?;
    match laneless_dtype(ctx, ty) {
        Some(dtype) => Err(ParamError::Unsupported(format!(
            "{} are not supported yet",
            laneless_simd_message(dtype)
        ))),
        None => Ok(ty),
    }
}

/// The integer domain of a value of the type `ty`.
pub fn int_domain(ctx: &Context, ty: TypeHandle) -> Option<IntDomain> {
    if isa::<IndexType>(ctx, ty) {
        return Some(IntDomain::Index);
    }
    if let Some(storage) = storage(ctx, ty) {
        return match known(ctx, &storage)? {
            (Dtype::Int, 1) => Some(IntDomain::IntStorage),
            (Dtype::UInt, 1) => Some(IntDomain::UIntStorage),
            _ => None,
        };
    }
    if let Some(vector) = vector(ctx, ty) {
        return match known(ctx, &vector)? {
            (Dtype::Int, 1) => Some(IntDomain::Int),
            (Dtype::UInt, 1) => Some(IntDomain::UInt),
            _ => None,
        };
    }
    int_literal_slot(ctx, ty).map(|_| IntDomain::Literal)
}

/// The `Bool` domain of a value of the type `ty`.
pub fn bool_domain(ctx: &Context, ty: TypeHandle) -> Option<BoolDomain> {
    if is_struct(ctx, ty, LangItem::Bool) {
        return Some(BoolDomain::Bool);
    }
    let storage = storage(ctx, ty)?;
    (known(ctx, &storage)? == (Dtype::Bool, 1)).then_some(BoolDomain::Storage)
}

/// The `value` argument of a `StringLiteral[value]`, `IntLiteral[value]`,
/// or `FloatLiteral[value]` application, a known literal or an expression
/// of its `!kgen.string` or `!pop` type.
pub fn literal_slot(ctx: &Context, ty: TypeHandle) -> Option<(LiteralKind, ParamKey)> {
    let applied = dyn_cast::<StructType>(ctx, ty)?;
    let [PayloadTyArg::Val(slot)] = applied.args.as_slice() else {
        return None;
    };
    let kind = [
        (LangItem::StringLiteral, LiteralKind::String),
        (LangItem::IntLiteral, LiteralKind::Int),
        (LangItem::FloatLiteral, LiteralKind::Float),
    ]
    .into_iter()
    .find_map(|(item, kind)| (applied.symbol == item.linked()).then_some(kind))?;
    let literal = match (kind, slot.value(ctx)) {
        (LiteralKind::String, Some(value)) => matches!(value, PayloadValue::KgenString(_)),
        (LiteralKind::Int, Some(value)) => matches!(value, PayloadValue::PopIntLiteral(_)),
        (LiteralKind::Float, Some(value)) => matches!(value, PayloadValue::PopFloatLiteral(_)),
        (LiteralKind::String, None) => isa::<StringType>(ctx, slot.ty(ctx)),
        (LiteralKind::Int, None) => isa::<IntLiteralType>(ctx, slot.ty(ctx)),
        (LiteralKind::Float, None) => isa::<FloatLiteralType>(ctx, slot.ty(ctx)),
    };
    literal.then_some((kind, *slot))
}

/// The `value` argument of an `IntLiteral[value]` application.
pub fn int_literal_slot(ctx: &Context, ty: TypeHandle) -> Option<ParamKey> {
    match literal_slot(ctx, ty)? {
        (LiteralKind::Int, slot) => Some(slot),
        _ => None,
    }
}

/// Whether `ty` is a numeric literal's type.
pub fn is_numeric_literal(ctx: &Context, ty: TypeHandle) -> bool {
    matches!(
        literal_slot(ctx, ty),
        Some((LiteralKind::Int | LiteralKind::Float, _))
    )
}

/// The `!kgen.simd` storage `ty` is. A pointer's, of the `address` dtype,
/// is none: no operator reads its lanes.
pub fn storage(ctx: &Context, ty: TypeHandle) -> Option<SimdType> {
    dyn_cast::<SimdType>(ctx, ty)
        .filter(|storage| storage.dtype != SimdDtypeSlot::Address)
        .map(|storage| storage.clone())
}

/// The storage of the `SIMD[dtype, length]` type `ty`, its `_mlir_value`'s
/// type.
pub fn vector(ctx: &Context, ty: TypeHandle) -> Option<SimdType> {
    let applied = dyn_cast::<StructType>(ctx, ty)?;
    if applied.symbol != LangItem::Simd.linked() {
        return None;
    }
    let [PayloadTyArg::Val(dtype), PayloadTyArg::Val(length)] = applied.args.as_slice() else {
        return None;
    };
    let width = match length.value(ctx) {
        Some(length) => SimdWidthSlot::Known(length_value(length)?),
        None => SimdWidthSlot::Expr(*length),
    };
    let dtype = match dtype.value(ctx) {
        Some(value) => SimdDtypeSlot::Known(crate::types::PayloadDtype(dtype_value(value)?)),
        None if is_struct(ctx, dtype.ty(ctx), LangItem::DType) => SimdDtypeSlot::Expr(*dtype),
        None => return None,
    };
    Some(SimdType { width, dtype })
}

/// The slots of the vector a value of the type `ty` holds: a `!kgen.simd`
/// storage's ([`storage`]) or a `SIMD`'s ([`vector`]), whose constants and
/// lanes are the same.
pub fn held_vector(ctx: &Context, ty: TypeHandle) -> Option<SimdType> {
    storage(ctx, ty).or_else(|| vector(ctx, ty))
}

/// The struct application `ty` is, any but a `SIMD`'s, whose copies and lanes
/// are the compiler's own rules.
pub fn declared_struct(ctx: &Context, ty: TypeHandle) -> Option<Ref<'_, StructType>> {
    dyn_cast::<StructType>(ctx, ty).filter(|_| vector(ctx, ty).is_none())
}

/// The dtype and lane count of a vector whose slots are both known.
pub fn known(ctx: &Context, vector: &SimdType) -> Option<(Dtype, i64)> {
    known_dtype(ctx, vector).zip(known_width(ctx, vector))
}

/// The dtype of a vector, when it is known.
pub fn known_dtype(ctx: &Context, vector: &SimdType) -> Option<Dtype> {
    match &vector.dtype {
        SimdDtypeSlot::Known(dtype) => Some(dtype.0),
        SimdDtypeSlot::Address => None,
        SimdDtypeSlot::Expr(key) => key.value(ctx).and_then(dtype_value),
    }
}

/// The dtype a closed `DType` value is.
pub fn dtype_value(value: &PayloadValue) -> Option<Dtype> {
    match struct_field(value, LangItem::DType)? {
        PayloadValue::Dtype(dtype) => Some(dtype.0),
        _ => None,
    }
}

/// The `DType` value `dtype` is, whose one field is upstream's
/// `#kgen.dtype.constant`.
pub fn dtype_constant(dtype: Dtype) -> PayloadValue {
    struct_of(
        LangItem::DType,
        MLIR_VALUE_FIELD,
        PayloadValue::Dtype(PayloadDtype(dtype)),
    )
}

/// The dtype of a vector or storage in `ty`, itself or nested, that no lane
/// exists for ([`Dtype::has_lane`]).
pub fn laneless_dtype(ctx: &Context, ty: TypeHandle) -> Option<Dtype> {
    let found = Cell::new(None);
    mentions(ctx, ty, &|held| {
        let laneless = held_vector(ctx, held)
            .and_then(|storage| known_dtype(ctx, &storage))
            .filter(|dtype| !dtype.has_lane());
        found.set(found.get().or(laneless));
        laneless.is_some()
    });
    found.get()
}

/// Whether a value of the type `ty` is a type: `ty` is `!kgen.type`, a
/// trait, or a parameter that is one.
pub fn is_type(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<TypeType>(ctx, ty) || is_trait(ctx, ty)
}

/// Whether a value of the type `ty` is no type and no compile-time
/// aggregate.
pub fn holds_value(ctx: &Context, ty: TypeHandle) -> bool {
    !(is_type(ctx, ty)
        || isa::<ParamListType>(ctx, ty)
        || isa::<MetaTupleType>(ctx, ty)
        || isa::<MetaListType>(ctx, ty))
}

/// The type a declaration spells for a value of the type `ty`. `None` for a
/// type, a compile-time tuple or list, and a list of `!kgen.type`s, whose types
/// no source spells.
pub fn spellable_type(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    let spelled = match dyn_cast::<ParamListType>(ctx, ty) {
        Some(list) => is_trait(ctx, list.0) || spellable_type(ctx, list.0).is_some(),
        None => holds_value(ctx, ty),
    };
    spelled.then_some(ty)
}

/// Whether `ty` is a list of types, typed by a trait or not.
pub fn is_type_list(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<ParamListType>(ctx, ty).is_some_and(|list| is_type(ctx, list.0))
}

/// Whether `ty` is a parameter list's: a list of one element type, or the
/// tuple of its elements' types a constant list has.
pub fn is_list(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<ParamListType>(ctx, ty) || isa::<MetaTupleType>(ctx, ty) || isa::<MetaListType>(ctx, ty)
}

/// Whether every element of a list of the type `ty` is a type.
pub fn lists_types(ctx: &Context, ty: TypeHandle) -> bool {
    is_type_list(ctx, ty)
        || dyn_cast::<MetaTupleType>(ctx, ty)
            .is_some_and(|list| list.0.iter().all(|member| is_type(ctx, *member)))
}

/// Whether a list of the type `ty` stands among lists of the type `declared`:
/// a constant one by its elements, and a list of types bound by another trait.
pub fn is_list_among(ctx: &Context, ty: TypeHandle, declared: TypeHandle) -> bool {
    is_list_of(ctx, ty, declared) || (is_type_list(ctx, declared) && lists_types(ctx, ty))
}

/// Whether `ty`, an aggregate's, binds to the parameter list type
/// `declared`: each member has the list's element type, a frozen struct by
/// its template's name.
pub fn is_list_of(ctx: &Context, ty: TypeHandle, declared: TypeHandle) -> bool {
    let (Some(members), Some(list)) = (
        dyn_cast::<MetaTupleType>(ctx, ty),
        dyn_cast::<ParamListType>(ctx, declared),
    ) else {
        return false;
    };
    members
        .0
        .iter()
        .all(|member| same_kind(ctx, *member, list.0) || is_unresolved_struct(ctx, *member, list.0))
}

/// Whether `found`, a frozen struct's type, names the template `declared`
/// applies.
pub fn is_unresolved_struct(ctx: &Context, found: TypeHandle, declared: TypeHandle) -> bool {
    dyn_cast::<StructType>(ctx, found)
        .zip(dyn_cast::<StructType>(ctx, declared))
        .is_some_and(|(found, declared)| {
            let pointer = found.symbol == LangItem::Pointer.linked() && !found.args.is_empty();
            !pointer && struct_template(&found.symbol) == struct_template(&declared.symbol)
        })
}

/// Whether `ty` is a trait composition, or a parameter whose value is one.
pub fn is_trait(ctx: &Context, ty: TypeHandle) -> bool {
    if isa::<TraitType>(ctx, ty) {
        return true;
    }
    let Some(parameter) = dyn_cast::<ParamType>(ctx, ty) else {
        return false;
    };
    let ParamTypeBody::Expr(key) = &parameter.0 else {
        return false;
    };
    is_trait_metatype(ctx, key.ty(ctx))
}

/// Whether `ty` is the metatype of a trait, the type of a trait read as a
/// value.
pub fn is_trait_metatype(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<MetaType>(ctx, ty).is_some_and(|meta| isa::<TraitType>(ctx, meta.0))
}

/// Whether `ty` is a function type, generic or not, whose compile-time value
/// is a function's symbol.
pub fn is_function(ctx: &Context, ty: TypeHandle) -> bool {
    let body = dyn_cast::<GeneratorType>(ctx, ty).map_or(ty, |generator| generator.body);
    isa::<FuncType>(ctx, body)
}

/// Whether `ty` is the `SIMDLength` struct.
pub fn is_simd_length(ctx: &Context, ty: TypeHandle) -> bool {
    is_struct(ctx, ty, LangItem::SimdLength)
}

/// Whether a type binder types a value of the type `ty`, at any depth: a bare
/// `T`, or one inside a callable's signature.
pub fn typed_by_binder(ctx: &Context, ty: TypeHandle) -> bool {
    let any = |held: &[TypeHandle]| held.iter().any(|ty| typed_by_binder(ctx, *ty));
    if is_trait(ctx, ty) {
        return false;
    }
    if let Some(list) = dyn_cast::<ParamListType>(ctx, ty) {
        return typed_by_binder(ctx, list.0);
    }
    if let Some(held) = dyn_cast::<MetaTupleType>(ctx, ty) {
        any(&held.0)
    } else if let Some(held) = dyn_cast::<MetaListType>(ctx, ty) {
        any(&held.0)
    } else {
        mentions(ctx, ty, &|held| {
            dyn_cast::<ParamType>(ctx, held)
                .is_some_and(|held| matches!(held.0, ParamTypeBody::Binder { .. }))
        })
    }
}

/// The type of a value `ty` types: `!kgen.type` for a trait, whose values
/// are types, and `ty` for any other type.
pub fn value_type(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    if is_trait(ctx, ty) {
        TypeType::get(ctx).into()
    } else {
        ty
    }
}

/// Whether two values of the types `left` and `right` are of one kind: one
/// type, whatever trait types a type value.
pub fn same_kind(ctx: &Context, left: TypeHandle, right: TypeHandle) -> bool {
    left == right || super::order::same_type(ctx, erased(ctx, left), erased(ctx, right))
}

/// `ty` with every trait that types a type value as `!kgen.type`, through
/// the lists and the compile-time aggregates it holds.
pub fn erased(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    let each = |held: &[TypeHandle]| held.iter().map(|ty| erased(ctx, *ty)).collect::<Vec<_>>();
    if is_trait(ctx, ty) {
        TypeType::get(ctx).into()
    } else if let Some(list) = dyn_cast::<ParamListType>(ctx, ty) {
        ParamListType::get(ctx, erased(ctx, list.0)).into()
    } else if let Some(held) = dyn_cast::<MetaTupleType>(ctx, ty) {
        MetaTupleType::get(ctx, each(&held.0)).into()
    } else if let Some(held) = dyn_cast::<MetaListType>(ctx, ty) {
        MetaListType::get(ctx, each(&held.0)).into()
    } else {
        ty
    }
}

/// Whether an operator with no algebra takes a value of the type `ty`.
pub fn is_scalar(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<IndexType>(ctx, ty)
        || isa::<IntegerType>(ctx, ty)
        || isa::<DTypeType>(ctx, ty)
        || is_struct(ctx, ty, LangItem::DType)
        || is_struct(ctx, ty, LangItem::Bool)
        || vector(ctx, ty).is_some()
        || literal_slot(ctx, ty).is_some()
}

/// Whether `ty` is the struct `item` applied to nothing.
pub fn is_struct(ctx: &Context, ty: TypeHandle, item: LangItem) -> bool {
    dyn_cast::<StructType>(ctx, ty)
        .is_some_and(|applied| applied.symbol == item.linked() && applied.args.is_empty())
}

/// Whether `ty` is a `Bool` or the `i1` its lane is.
pub fn is_bool_or_i1(ctx: &Context, ty: TypeHandle) -> bool {
    is_struct(ctx, ty, LangItem::Bool)
        || dyn_cast::<IntegerType>(ctx, ty).is_some_and(|integer| integer.width() == 1)
}

/// Whether a value of the type `ty` is held as a host scalar: one lane of
/// `int`, `uint`, or `float64`, in its storage or not.
pub fn is_host_scalar(ctx: &Context, ty: TypeHandle) -> bool {
    matches!(
        held_vector(ctx, ty).and_then(|vector| known(ctx, &vector)),
        Some((Dtype::Int | Dtype::UInt | Dtype::Float64, 1))
    )
}

/// Whether `ty` is the nominal `String`.
pub fn is_string(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<StructType>(ctx, ty)
        .is_some_and(|applied| applied.args.is_empty() && is_stdlib_string_struct(&applied.symbol))
}

/// The lane count of a vector, when it is known.
pub fn known_width(ctx: &Context, vector: &SimdType) -> Option<i64> {
    match &vector.width {
        SimdWidthSlot::Known(width) => Some(*width),
        SimdWidthSlot::Expr(key) => key.value(ctx).and_then(length_value),
    }
}

/// The lane count a closed `SIMDLength` value is.
pub fn length_value(value: &PayloadValue) -> Option<i64> {
    match struct_field(value, LangItem::SimdLength)? {
        PayloadValue::Index(lanes) => Some(*lanes),
        _ => None,
    }
}

/// The closed `SIMDLength` value of `lanes` lanes.
pub fn length_constant(lanes: i64) -> PayloadValue {
    struct_of(
        LangItem::SimdLength,
        MLIR_VALUE_FIELD,
        PayloadValue::Index(lanes),
    )
}

/// The closed `AddressSpace(space)`, over its one `SIMDLength` field.
pub fn address_space_constant(space: u32) -> PayloadValue {
    struct_of(
        LangItem::AddressSpace,
        ADDRESS_SPACE_VALUE_FIELD,
        length_constant(space.into()),
    )
}

/// The `item` struct value whose one field, `field`, is `value`.
fn struct_of(item: LangItem, field: &str, value: PayloadValue) -> PayloadValue {
    PayloadValue::Struct {
        name: item.linked().to_string(),
        fields: vec![PayloadValueField {
            name: field.to_string(),
            value,
        }],
    }
}

/// The value of the one field of a closed `item` struct value.
fn struct_field(value: &PayloadValue, item: LangItem) -> Option<&PayloadValue> {
    match value {
        PayloadValue::Struct { name, fields } if name == item.linked() => match fields.as_slice() {
            [field] => Some(&field.value),
            _ => None,
        },
        _ => None,
    }
}
