//! The canonical application of a struct to its parameter arguments.
//!
//! Upstream reads a closed slot of a type's attribute as its constant, so
//! `Int`, `Scalar[DType.int]`, and `SIMD[DType.int, SIMDLength(1)]` are one
//! type. [`application`] folds the slots of a `SIMD`, a `Pointer`, and a
//! literal's type so, and [`dtype_slot`], [`width_slot`], and
//! [`address_space_slot`] fold those of the storage types.
//! [`declared_application`] is an application's from an argument for each
//! declared parameter.
//!
//! `mojito_types::types::Ty::new` is the check's copy, and a change to one
//! goes in both.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_types::ct::CtValue;
use mojito_types::param_expr::ParamError;
use mojito_types::param_expr::domain::BoolDomain;
use mojito_types::types::{
    ADDRESS_SPACE_VALUE_FIELD, address_space_ty, address_space_value, binds_pack_elementwise,
    dtype_value, simd_length_ty, simd_length_value,
};

use super::origin::{OriginKey, OriginPayload};
use super::types::{OriginMutSlot, OriginType, RefType, StructType};
use crate::kgen::param::boolean::bool_constant;
use crate::kgen::param::domain::{
    closed_type, dtype_value as dtype_of_value, is_simd_length, is_struct, spelled,
};
use crate::kgen::param::list::{known_types, lane_count};
use crate::kgen::param::operator::closed_value;
use crate::kgen::param::scalar::integer_value;
use crate::kgen::param::struct_value::field;
use crate::kgen::param::value::{PayloadValue, constant_of, hole, import_value, spelled_value};
use crate::kgen::param::{ParamKey, PayloadHole, PayloadNode};
use crate::kgen::parameter_replacer::is_pack_value;
use crate::kgen::types::{SimdDtypeSlot, SimdWidthSlot};
use crate::pop::memory::PointerStruct;
use crate::types::{PayloadAddressSpace, PayloadDtype, PayloadOriginKind, PayloadTyArg, dyn_cast};

/// The struct `symbol` applied to `args`.
///
/// A `SIMD`'s known dtype and width, a literal's known value, and a
/// `Pointer`'s mutability, origin, and address space are the ones its values
/// alone spell. Any other application, one with a slot of another shape among
/// them, holds its arguments as they are.
pub fn application(ctx: &Context, symbol: &str, args: Vec<PayloadTyArg>) -> TypeHandle {
    let canonical = if symbol == LangItem::Simd.linked() {
        vector_arguments(ctx, &args)
    } else if symbol == LangItem::Pointer.linked() {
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
        let ty = closed_type(ctx, &address_space_ty());
        Self::Expr(hole(ctx, PayloadHole::Unbound, ty))
    }

    /// Whether this is the [`Self::inferred`] wildcard.
    pub fn is_inferred(&self, ctx: &Context) -> bool {
        matches!(self, Self::Expr(space)
            if matches!(space.get(ctx).node, PayloadNode::Hole { .. }))
    }
}

/// `Scalar[dtype]`, the vector of one lane.
///
/// # Panics
///
/// When a known dtype or lane count is no constant, which each is.
pub fn scalar(ctx: &Context, dtype: Dtype) -> TypeHandle {
    let slots = [dtype_value(dtype), simd_length_value(1)].map(|slot| {
        PayloadTyArg::Val(closed(ctx, &slot).expect("a known slot of a vector is a constant"))
    });
    StructType::get(ctx, LangItem::Simd.linked().to_string(), slots.to_vec()).into()
}

/// The `Pointer` to `element` at the untracked, mutable origin, in
/// `address_space`.
///
/// # Panics
///
/// When a known address space is no constant, which each is.
pub fn untracked_pointer(
    ctx: &Context,
    element: TypeHandle,
    address_space: &PayloadAddressSpace,
) -> TypeHandle {
    let slot = OriginMutSlot::Known(true);
    let origin = OriginPayload::Untracked(OriginType::get(ctx, slot).into());
    let space = match address_space {
        PayloadAddressSpace::Known(known) => {
            closed(ctx, &address_space_value(*known)).expect("a known address space is a constant")
        }
        PayloadAddressSpace::Expr(space) => *space,
    };
    let args = vec![
        PayloadTyArg::Val(bool_constant(ctx, BoolDomain::Bool, true)),
        PayloadTyArg::Ty(element),
        PayloadTyArg::Origin {
            origin: OriginKey::new(ctx, origin),
            kind: PayloadOriginKind::Origin,
        },
        PayloadTyArg::Val(space),
    ];
    application(ctx, LangItem::Pointer.linked(), args)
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
        PayloadTyArg::Val(width_key(ctx, width)?),
    ];
    Some(application(ctx, LangItem::Simd.linked(), args))
}

/// The `DType` value the slot `dtype` holds, the inverse of [`dtype_slot`].
/// `None` for KGEN's `address`, which no `DType` is.
pub fn dtype_key(ctx: &Context, dtype: &SimdDtypeSlot) -> Option<ParamKey> {
    match dtype {
        SimdDtypeSlot::Known(PayloadDtype(known)) => dtype_constant(ctx, *known),
        SimdDtypeSlot::Expr(dtype) => Some(*dtype),
        SimdDtypeSlot::Address => None,
    }
}

/// The `SIMDLength` value the slot `width` holds, the inverse of
/// [`width_slot`].
pub fn width_key(ctx: &Context, width: &SimdWidthSlot) -> Option<ParamKey> {
    match width {
        SimdWidthSlot::Known(lanes) => closed(ctx, &simd_length_value(*lanes)),
        SimdWidthSlot::Expr(length) => Some(*length),
    }
}

/// The `AddressSpace` value the slot `space` holds, the inverse of
/// [`address_space_slot`].
pub fn address_space_key(ctx: &Context, space: &PayloadAddressSpace) -> Option<ParamKey> {
    match space {
        PayloadAddressSpace::Known(known) => closed(ctx, &address_space_value(*known)),
        PayloadAddressSpace::Expr(space) => Some(*space),
    }
}

/// The slot holding the `DType` value `dtype`, known once it is constant.
pub fn dtype_slot(ctx: &Context, dtype: ParamKey) -> Result<SimdDtypeSlot, ParamError> {
    let payload = dtype.get(ctx);
    let mismatch = |found| ParamError::TypeMismatch {
        operation: format!("{} element type", LangItem::Simd.name()),
        expected: LangItem::DType.name().to_string(),
        found,
    };
    match payload.node.as_constant() {
        Some(value) => dtype_of_value(value)
            .map(|dtype| SimdDtypeSlot::Known(PayloadDtype(dtype)))
            .ok_or_else(|| mismatch(spelled_value(ctx, value))),
        None => Ok(SimdDtypeSlot::Expr(dtype)),
    }
}

/// The slot holding the `SIMDLength` value `length`, known once its lane
/// count is closed.
pub fn width_slot(ctx: &Context, length: ParamKey) -> Result<SimdWidthSlot, ParamError> {
    let ty = length.get(ctx).ty;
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
    let ty = space.get(ctx).ty;
    if !is_struct(ctx, ty, LangItem::AddressSpace) {
        return Err(ParamError::TypeMismatch {
            operation: "pointer address space".to_string(),
            expected: LangItem::AddressSpace.name().to_string(),
            found: spelled(ctx, ty),
        });
    }
    let length_ty = closed_type(ctx, &simd_length_ty());
    let known = field(ctx, space, ADDRESS_SPACE_VALUE_FIELD, length_ty)
        .and_then(|index| match known_count(ctx, index) {
            Some(_) => Ok(index),
            None => lane_count(ctx, index),
        })
        .ok()
        .and_then(|index| u32::try_from(known_count(ctx, index)?).ok());
    Ok(known.map_or(PayloadAddressSpace::Expr(space), PayloadAddressSpace::Known))
}

/// The integer a closed count is, that of an operator kept unfolded
/// (`4 // 2`) among them.
pub(crate) fn known_count(ctx: &Context, count: ParamKey) -> Option<i64> {
    let closed = closed_value(ctx, count)?;
    integer_value(closed.get(ctx).node.as_constant()?)?.to_i64()
}

/// The arguments of `SIMD[dtype, length]`, each known slot the constant its
/// value alone types.
fn vector_arguments(ctx: &Context, args: &[PayloadTyArg]) -> Option<Vec<PayloadTyArg>> {
    let [PayloadTyArg::Val(dtype), PayloadTyArg::Val(length)] = args else {
        return None;
    };
    let symbolic = dtype.get(ctx).node.as_constant().is_none();
    if symbolic && !is_struct(ctx, dtype.get(ctx).ty, LangItem::DType) {
        return None;
    }
    let dtype = match dtype_slot(ctx, *dtype).ok()? {
        SimdDtypeSlot::Known(PayloadDtype(known)) => dtype_constant(ctx, known)?,
        _ => *dtype,
    };
    let length = width_key(ctx, &width_slot(ctx, *length).ok()?)?;
    Some(vec![PayloadTyArg::Val(dtype), PayloadTyArg::Val(length)])
}

/// The arguments of `Pointer[mut, element, origin, address_space]` in the form
/// every pointer to `element` with its provenance has; `None` where it decodes
/// to no reference ([`PointerStruct::reference`]).
fn pointer_arguments(ctx: &Context, args: &[PayloadTyArg]) -> Option<Vec<PayloadTyArg>> {
    let held = PointerStruct::of_arguments(args)?.reference(ctx)?;
    reference_arguments(ctx, &held)
}

/// The arguments of the `Pointer` over the reference `held`.
fn reference_arguments(ctx: &Context, held: &RefType) -> Option<Vec<PayloadTyArg>> {
    let space = address_space_key(ctx, &held.address_space)?;
    let mutability = match dyn_cast::<OriginType>(ctx, held.origin.ty)?.0 {
        OriginMutSlot::Known(mutable) => bool_constant(ctx, BoolDomain::Bool, mutable),
        OriginMutSlot::Expr(read) => read,
    };
    Some(vec![
        PayloadTyArg::Val(mutability),
        PayloadTyArg::Ty(held.referent),
        PayloadTyArg::Origin {
            origin: held.origin.origin,
            kind: PayloadOriginKind::Origin,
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
    let PayloadNode::Constant(value) = &slot.get(ctx).node else {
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

fn dtype_constant(ctx: &Context, dtype: Dtype) -> Option<ParamKey> {
    closed(ctx, &dtype_value(dtype))
}

/// The constant the closed `value` is, typed by itself.
fn closed(ctx: &Context, value: &CtValue) -> Option<ParamKey> {
    constant_of(ctx, import_value(ctx, value).ok()?).ok()
}

#[cfg(test)]
mod tests;
