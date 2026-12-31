//! The operators over compile-time memory: upstream's `StoreToMemAttr` and
//! the `simplifyLoadFromMem` of its `ParamOperatorAttr::get`.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::ParamKey;
use super::domain::{holds_value, spelled, value_type};
use super::error::ParamError;
use super::operator::node;
use super::param_op::ParamOp;
use super::value::{PayloadValue, constant, is_symbolic, nested_key, spelled_constant};
use crate::interp::StoreToMemAttr;
use crate::lit::origin::static_at;
use crate::lit::types::RefType;
use crate::types::{PayloadAddressSpace, dyn_cast};

impl StoreToMemAttr {
    /// The immutable reference to `value` into compile-time memory, whose origin
    /// is the static one: a constant once `value` is, and otherwise the node.
    ///
    /// # Errors
    ///
    /// A `value` that is a type or a compile-time aggregate.
    pub fn get(ctx: &Context, value: ParamKey) -> Result<ParamKey, ParamError> {
        let ty = static_reference(ctx, value.ty(ctx));
        if let Some(referent) = nested_key(ctx, value) {
            return if is_symbolic(ctx, referent, false) {
                Err(ParamError::NotConstant(spelled_constant(ctx, referent)))
            } else {
                Ok(constant(ctx, ty, PayloadValue::StoreToMem(referent)))
            };
        }
        if !holds_value(ctx, value.ty(ctx)) {
            return Err(ParamError::TypeMismatch {
                operation: "store_to_mem".to_string(),
                expected: "a compile-time value".to_string(),
                found: spelled(ctx, value.ty(ctx)),
            });
        }
        Ok(ParamKey::new(ctx, Self { value, ty }))
    }
}

/// `load_from_mem` over a reference: the value a frozen reference holds, the
/// operand of a `store_to_mem` it reads back, and otherwise the node, typed
/// by the reference's referent.
pub fn load_from_mem(ctx: &Context, operand: ParamKey) -> Result<ParamKey, ParamError> {
    let op = ParamOp::LoadFromMem;
    if let Some(PayloadValue::StoreToMem(referent)) = operand.value(ctx) {
        return Ok(*referent);
    }
    if let Some(stored) = operand.dyn_cast::<StoreToMemAttr>(ctx) {
        return Ok(stored.value);
    }
    let Some(reference) = dyn_cast::<RefType>(ctx, operand.ty(ctx)) else {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: "a compile-time reference".to_string(),
            found: spelled(ctx, operand.ty(ctx)),
        });
    };
    let ty = value_type(ctx, reference.referent);
    Ok(node(ctx, ty, op, vec![operand]))
}

/// The value the compile-time reference `key` holds: the operand of a
/// `store_to_mem`, the constant a frozen reference stores, and any other
/// parameter itself.
pub fn referent(ctx: &Context, key: ParamKey) -> ParamKey {
    if let Some(PayloadValue::StoreToMem(stored)) = key.value(ctx) {
        return *stored;
    }
    (key.dyn_cast::<StoreToMemAttr>(ctx)).map_or(key, |stored| stored.value)
}

/// The type of an immutable reference to a `referent` in static memory.
pub fn static_reference(ctx: &Context, referent: TypeHandle) -> TypeHandle {
    RefType::get(
        ctx,
        referent,
        static_at(ctx, false),
        PayloadAddressSpace::GENERIC,
    )
    .into()
}
