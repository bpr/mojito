//! The canonical application of a struct to its parameter arguments.
//!
//! Upstream reads a closed slot of a type's attribute as its constant, so
//! `Int`, `Scalar[DType.int]`, and `SIMD[DType.int, SIMDLength(1)]` are one
//! type. [`application`] folds the slots of a `SIMD`, a `Pointer`, and a
//! literal's type so, and [`dtype_slot`], [`width_slot`], and
//! [`address_space_slot`] fold those of the storage types.
//! [`declared_application`] is an application's from an argument for each
//! declared parameter.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;

use super::origin::{OriginKey, static_at, untracked};
use super::types::{OriginMutSlot, OriginType, RefType, StructType};
use crate::kgen::param::boolean::bool_constant;
use crate::kgen::param::domain::{
    BoolDomain, address_space_constant, dtype_constant, dtype_value as dtype_of_value,
    is_simd_length, is_struct, length_constant, spelled,
};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::list::{known_types, lane_count};
use crate::kgen::param::operator::closed_value;
use crate::kgen::param::scalar::integer_value;
use crate::kgen::param::struct_value::field;
use crate::kgen::param::value::{PayloadValue, constant, constant_of, spelled_value};
use crate::kgen::param::{ParamKey, PayloadNode};
use crate::kgen::parameter_replacer::is_pack_value;
use crate::kgen::types::{SimdDtypeSlot, SimdWidthSlot};
use crate::library_names::{ADDRESS_SPACE_VALUE_FIELD, binds_pack_elementwise};
use crate::mojito::param::{HoleAttr, PayloadHole};
use crate::named_types;
use crate::pop::memory::PointerStruct;
use crate::types::{PayloadAddressSpace, PayloadDtype, PayloadTyArg, dyn_cast};

/// The struct `symbol` applied to `args`.
///
/// A `SIMD`'s known dtype and width, a literal's known value, and a
/// `Pointer`'s mutability, origin, and address space are the ones its values
/// alone spell. Any other application, one with a slot of another shape among
/// them, holds its arguments as they are, a `Pointer`'s origin typed by its
/// mutability.
pub fn application(ctx: &Context, symbol: &str, mut args: Vec<PayloadTyArg>) -> TypeHandle {
    let canonical = if symbol == LangItem::Simd.linked() {
        vector_arguments(ctx, &args)
    } else if symbol == LangItem::Pointer.linked() {
        type_pointer_origin(ctx, &mut args);
        pointer_arguments(ctx, &args)
    } else {
        literal_argument(ctx, symbol, &args)
    };
    StructType::get(ctx, symbol.to_string(), canonical.unwrap_or(args)).into()
}

/// The struct `symbol` applied to `args`, one for each parameter it declares.
///
/// A pack bound as one list of types is spelled element by element for a
/// struct that [`binds_pack_elementwise`], so `Tuple[Int, Bool]` is one type
/// however its pack was solved. The list spells the pack's visible `TypeList`
/// beside it, which drops.
pub fn declared_application(
    ctx: &Context,
    symbol: &str,
    mut args: Vec<PayloadTyArg>,
) -> TypeHandle {
    if binds_pack_elementwise(symbol) {
        args.retain(|argument| !is_pack_value(ctx, argument));
        let bound = args
            .iter()
            .enumerate()
            .find_map(|(position, argument)| match argument {
                PayloadTyArg::Val(list) => Some((position, known_types(ctx, *list, None)?)),
                PayloadTyArg::Ty(_) | PayloadTyArg::Origin { .. } => None,
            });
        if let Some((position, elements)) = bound {
            args.splice(
                position..=position,
                elements.into_iter().map(PayloadTyArg::Ty),
            );
        }
    }
    application(ctx, symbol, args)
}

impl PayloadAddressSpace {
    /// Upstream's `AddressSpace.generic`, every pointer's default.
    pub const GENERIC: Self = Self::Known(0);

    /// The `address_space=_` wildcard of an initialized local's annotation,
    /// which the initializer's space solves.
    pub fn inferred(ctx: &Context) -> Self {
        let ty = named_types::address_space(ctx);
        Self::Expr(HoleAttr::get(ctx, PayloadHole::Unbound, ty))
    }

    /// Whether this is the [`Self::inferred`] wildcard.
    pub fn is_inferred(&self, ctx: &Context) -> bool {
        matches!(self, Self::Expr(space)
            if space.isa::<HoleAttr>(ctx))
    }
}

/// `Scalar[dtype]`, the vector of one lane.
pub fn scalar(ctx: &Context, dtype: Dtype) -> TypeHandle {
    simd(ctx, dtype, 1)
}

/// `SIMD[dtype, lanes]` of a known dtype and lane count.
pub fn simd(ctx: &Context, dtype: Dtype, lanes: i64) -> TypeHandle {
    let slots = [known_dtype(ctx, dtype), known_length(ctx, lanes)].map(PayloadTyArg::Val);
    StructType::get(ctx, LangItem::Simd.linked().to_string(), slots.to_vec()).into()
}

/// The `Pointer` to `element` at the untracked, mutable origin, in
/// `address_space`.
pub fn untracked_pointer(
    ctx: &Context,
    element: TypeHandle,
    address_space: &PayloadAddressSpace,
) -> TypeHandle {
    pointer_at(ctx, element, (untracked(ctx, true), true), address_space)
}

/// The `Pointer` to an immutable `element` in static storage.
pub fn static_pointer(ctx: &Context, element: TypeHandle) -> TypeHandle {
    let origin = static_at(ctx, false).origin;
    pointer_at(ctx, element, (origin, false), &PayloadAddressSpace::GENERIC)
}

/// The `Pointer` over the reference `held`, in its canonical form.
pub fn pointer_over(ctx: &Context, held: &RefType) -> Option<TypeHandle> {
    reference_arguments(ctx, held).map(|args| application(ctx, LangItem::Pointer.linked(), args))
}

/// `SIMD[dtype, length]` of the slots `dtype` and `width`. `None` for a lane
/// that is no `DType` value, KGEN's `address`.
pub fn vector(ctx: &Context, dtype: &SimdDtypeSlot, width: &SimdWidthSlot) -> Option<TypeHandle> {
    let args = vec![
        PayloadTyArg::Val(dtype_key(ctx, dtype)?),
        PayloadTyArg::Val(width_key(ctx, width)),
    ];
    Some(application(ctx, LangItem::Simd.linked(), args))
}

/// The `DType` value the slot `dtype` holds, the inverse of [`dtype_slot`].
/// `None` for KGEN's `address`, which no `DType` is.
pub fn dtype_key(ctx: &Context, dtype: &SimdDtypeSlot) -> Option<ParamKey> {
    match dtype {
        SimdDtypeSlot::Known(PayloadDtype(known)) => Some(known_dtype(ctx, *known)),
        SimdDtypeSlot::Expr(dtype) => Some(*dtype),
        SimdDtypeSlot::Address => None,
    }
}

/// The `SIMDLength` value the slot `width` holds, the inverse of
/// [`width_slot`].
pub fn width_key(ctx: &Context, width: &SimdWidthSlot) -> ParamKey {
    match width {
        SimdWidthSlot::Known(lanes) => known_length(ctx, *lanes),
        SimdWidthSlot::Expr(length) => *length,
    }
}

/// The `AddressSpace` value the slot `space` holds, the inverse of
/// [`address_space_slot`].
pub fn address_space_key(ctx: &Context, space: &PayloadAddressSpace) -> ParamKey {
    match space {
        PayloadAddressSpace::Known(known) => {
            let ty = named_types::address_space(ctx);
            constant(ctx, ty, address_space_constant(*known))
        }
        PayloadAddressSpace::Expr(space) => *space,
    }
}

/// The slot holding the `DType` value `dtype`, known once it is constant.
pub fn dtype_slot(ctx: &Context, dtype: ParamKey) -> Result<SimdDtypeSlot, ParamError> {
    let mismatch = |found| ParamError::TypeMismatch {
        operation: format!("{} element type", LangItem::Simd.name()),
        expected: LangItem::DType.name().to_string(),
        found,
    };
    match dtype.value(ctx) {
        Some(value) => dtype_of_value(value)
            .map(|dtype| SimdDtypeSlot::Known(PayloadDtype(dtype)))
            .ok_or_else(|| mismatch(spelled_value(ctx, value))),
        None => Ok(SimdDtypeSlot::Expr(dtype)),
    }
}

/// The slot holding the `SIMDLength` value `length`, known once its lane
/// count is closed.
pub fn width_slot(ctx: &Context, length: ParamKey) -> Result<SimdWidthSlot, ParamError> {
    let ty = length.ty(ctx);
    if !is_simd_length(ctx, ty) {
        return Err(ParamError::TypeMismatch {
            operation: format!("{} width", LangItem::Simd.name()),
            expected: LangItem::SimdLength.name().to_string(),
            found: spelled(ctx, ty),
        });
    }
    Ok(known_count(ctx, lane_count(ctx, length)?)
        .map_or(SimdWidthSlot::Expr(length), SimdWidthSlot::Known))
}

/// The slot holding the `AddressSpace` value `space`, known once its index is
/// closed.
pub fn address_space_slot(
    ctx: &Context,
    space: ParamKey,
) -> Result<PayloadAddressSpace, ParamError> {
    let ty = space.ty(ctx);
    if !is_struct(ctx, ty, LangItem::AddressSpace) {
        return Err(ParamError::TypeMismatch {
            operation: "pointer address space".to_string(),
            expected: LangItem::AddressSpace.name().to_string(),
            found: spelled(ctx, ty),
        });
    }
    let length_ty = named_types::simd_length(ctx);
    let known = field(ctx, space, ADDRESS_SPACE_VALUE_FIELD, length_ty)
        .and_then(|index| match known_count(ctx, index) {
            Some(_) => Ok(index),
            None => lane_count(ctx, index),
        })
        .ok()
        .and_then(|index| u32::try_from(known_count(ctx, index)?).ok());
    Ok(known.map_or(PayloadAddressSpace::Expr(space), PayloadAddressSpace::Known))
}

/// The integer a closed count is.
pub fn known_count(ctx: &Context, count: ParamKey) -> Option<i64> {
    let closed = closed_value(ctx, count)?;
    integer_value(closed.value(ctx)?)?.to_i64()
}

/// The arguments of `SIMD[dtype, length]`, each known slot the constant its
/// value alone types.
fn vector_arguments(ctx: &Context, args: &[PayloadTyArg]) -> Option<Vec<PayloadTyArg>> {
    let [PayloadTyArg::Val(dtype), PayloadTyArg::Val(length)] = args else {
        return None;
    };
    let symbolic = dtype.value(ctx).is_none();
    if symbolic && !is_struct(ctx, dtype.ty(ctx), LangItem::DType) {
        return None;
    }
    let dtype = match dtype_slot(ctx, *dtype).ok()? {
        SimdDtypeSlot::Known(PayloadDtype(known)) => known_dtype(ctx, known),
        _ => *dtype,
    };
    let length = width_key(ctx, &width_slot(ctx, *length).ok()?);
    Some(vec![PayloadTyArg::Val(dtype), PayloadTyArg::Val(length)])
}

/// The arguments of `Pointer[mut, element, origin, address_space]` in the form
/// every pointer to `element` with its provenance has; `None` where it decodes
/// to no reference ([`PointerStruct::reference`]).
fn pointer_arguments(ctx: &Context, args: &[PayloadTyArg]) -> Option<Vec<PayloadTyArg>> {
    let held = PointerStruct::of_arguments(args)?.reference(ctx)?;
    reference_arguments(ctx, &held)
}

/// Type the origin among `args`, a `Pointer`'s, by the mutability they give it.
fn type_pointer_origin(ctx: &Context, args: &mut [PayloadTyArg]) {
    if let [
        PayloadTyArg::Val(mutability),
        _,
        PayloadTyArg::Origin { ty, .. },
        _,
    ] = args
    {
        let slot = OriginMutSlot::of_argument(ctx, *mutability);
        let slot = slot.unwrap_or_else(|| OriginMutSlot::unsolved(ctx));
        *ty = OriginType::get(ctx, slot).into();
    }
}

/// The arguments of the `Pointer` over the reference `held`.
fn reference_arguments(ctx: &Context, held: &RefType) -> Option<Vec<PayloadTyArg>> {
    let space = address_space_key(ctx, &held.address_space);
    let mutability = match dyn_cast::<OriginType>(ctx, held.origin.ty)?.0 {
        OriginMutSlot::Known(mutable) => bool_constant(ctx, BoolDomain::Bool, mutable),
        OriginMutSlot::Expr(read) => read,
    };
    Some(vec![
        PayloadTyArg::Val(mutability),
        PayloadTyArg::Ty(held.referent),
        PayloadTyArg::Origin {
            origin: held.origin.origin,
            ty: held.origin.ty,
        },
        PayloadTyArg::Val(space),
    ])
}

/// The known `value` argument of a string's or a number's literal type, as its
/// value alone types it.
fn literal_argument(
    ctx: &Context,
    symbol: &str,
    args: &[PayloadTyArg],
) -> Option<Vec<PayloadTyArg>> {
    let [PayloadTyArg::Val(slot)] = args else {
        return None;
    };
    let Some(PayloadNode::Constant(value)) = slot.node(ctx) else {
        return None;
    };
    let literal = match value {
        PayloadValue::KgenString(_) => LangItem::StringLiteral,
        PayloadValue::PopIntLiteral(_) => LangItem::IntLiteral,
        PayloadValue::PopFloatLiteral(_) => LangItem::FloatLiteral,
        _ => return None,
    };
    if symbol != literal.linked() {
        return None;
    }
    constant_of(ctx, value.clone())
        .ok()
        .map(|slot| vec![PayloadTyArg::Val(slot)])
}

/// The `Pointer` to `element` at `origin`, known to be mutable or not, in
/// `address_space`.
fn pointer_at(
    ctx: &Context,
    element: TypeHandle,
    (origin, mutable): (OriginKey, bool),
    address_space: &PayloadAddressSpace,
) -> TypeHandle {
    let args = vec![
        PayloadTyArg::Val(bool_constant(ctx, BoolDomain::Bool, mutable)),
        PayloadTyArg::Ty(element),
        PayloadTyArg::origin(ctx, origin, OriginMutSlot::Known(mutable)),
        PayloadTyArg::Val(address_space_key(ctx, address_space)),
    ];
    application(ctx, LangItem::Pointer.linked(), args)
}

/// The `DType` value `dtype` is.
fn known_dtype(ctx: &Context, dtype: Dtype) -> ParamKey {
    constant(ctx, named_types::dtype(ctx), dtype_constant(dtype))
}

/// The `SIMDLength` value of `lanes` lanes.
fn known_length(ctx: &Context, lanes: i64) -> ParamKey {
    constant(ctx, named_types::simd_length(ctx), length_constant(lanes))
}

#[cfg(test)]
mod tests;
