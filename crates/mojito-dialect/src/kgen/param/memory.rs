//! The operators over compile-time memory: upstream's `StoreToMemAttr` and
//! the `simplifyLoadFromMem` of its `ParamOperatorAttr::get`.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_types::origin::{Mutability, Origin};
use mojito_types::param_expr::{ParamError, ParamOp};
use mojito_types::types::AddressSpaceSlot;

use super::ParamKey;
use super::domain::{holds_value, spelled, value_type};
use super::operator::{cast_operand, node};
use super::value::{PayloadValue, constant_of};
use crate::lit::origin::TypedOrigin;
use crate::lit::types::RefType;
use crate::types::{PayloadAddressSpace, dyn_cast};

/// `store_to_mem` over a value: the frozen reference once the value is
/// constant, and otherwise the node, an immutable reference into
/// compile-time memory, whose origin is the static one.
pub fn store_to_mem(ctx: &Context, operand: ParamKey) -> Result<ParamKey, ParamError> {
    let op = ParamOp::StoreToMem;
    let payload = operand.get(ctx);
    if let Some(referent) = payload.node.as_constant() {
        return constant_of(ctx, PayloadValue::StoreToMem(vec![referent.clone()]));
    }
    if !holds_value(ctx, payload.ty) {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: "a compile-time value".to_string(),
            found: spelled(ctx, payload.ty),
        });
    }
    let ty = static_reference(ctx, payload.ty)
        .map_err(|error| ParamError::Unsupported(error.to_string()))?;
    Ok(node(ctx, ty, op, vec![operand]))
}

/// `load_from_mem` over a reference: the value a frozen reference holds, the
/// operand of a `store_to_mem` it reads back, and otherwise the node, typed
/// by the reference's referent.
pub fn load_from_mem(ctx: &Context, operand: ParamKey) -> Result<ParamKey, ParamError> {
    let op = ParamOp::LoadFromMem;
    let payload = operand.get(ctx);
    if let Some(PayloadValue::StoreToMem(referent)) = payload.node.as_constant()
        && let [referent] = referent.as_slice()
    {
        return constant_of(ctx, referent.clone());
    }
    if let Some(stored) = cast_operand(ctx, ParamOp::StoreToMem, operand) {
        return Ok(stored);
    }
    let Some(reference) = dyn_cast::<RefType>(ctx, payload.ty) else {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: "a compile-time reference".to_string(),
            found: spelled(ctx, payload.ty),
        });
    };
    let ty = value_type(ctx, reference.referent);
    Ok(node(ctx, ty, op, vec![operand]))
}

/// The value the compile-time reference `key` holds: the operand of a
/// `store_to_mem`, the constant a frozen reference stores, and any other
/// parameter itself.
pub fn referent(ctx: &Context, key: ParamKey) -> Result<ParamKey, ParamError> {
    if let Some(PayloadValue::StoreToMem(stored)) = key.get(ctx).node.as_constant()
        && let [stored] = stored.as_slice()
    {
        return constant_of(ctx, stored.clone());
    }
    Ok(cast_operand(ctx, ParamOp::StoreToMem, key).unwrap_or(key))
}

/// The immutable reference to a `referent` in static memory.
fn static_reference(ctx: &Context, referent: TypeHandle) -> pliron::result::Result<TypeHandle> {
    let origin = TypedOrigin::import(ctx, &Origin::Static, &Mutability::Immutable)?;
    let space = PayloadAddressSpace::import(ctx, &AddressSpaceSlot::GENERIC)?;
    Ok(RefType::get(ctx, referent, origin, space).into())
}
