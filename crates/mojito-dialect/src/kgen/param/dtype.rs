//! The conversions between a dtype and its code, upstream's
//! `DTypeToUI8Attr::get` and `DTypeFromUI8Attr::get`.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;

use super::ParamKey;
use super::domain::spelled;
use super::error::ParamError;
use super::lane::CtLane;
use super::scalar::unsupported;
use super::value::{PayloadValue, constant, typed_constant};
use crate::display::{KGEN_DTYPE_TYPE_SPELLING, MLIR_UI8_TYPE_SPELLING};
use crate::kgen::types::DTypeType;
use crate::named_types;
use crate::pop::attrs::{DTypeFromUI8Attr, DTypeToUI8Attr};
use crate::types::PayloadDtype;

impl DTypeToUI8Attr {
    /// The code of the `!kgen.dtype` `value` once it is constant, the code a
    /// `value` read from one is, and otherwise the node.
    ///
    /// # Errors
    ///
    /// A `value` of another type.
    pub fn get(ctx: &Context, value: ParamKey) -> Result<ParamKey, ParamError> {
        if value.is_constant(ctx) {
            return typed_constant(ctx, code_of(ctx, value)?, named_types::ui8(ctx));
        }
        let dtype = DTypeType::get(ctx).into();
        require_type(
            ctx,
            "dtype_to_ui8",
            value,
            (dtype, KGEN_DTYPE_TYPE_SPELLING),
        )?;
        Ok(match value.dyn_cast::<DTypeFromUI8Attr>(ctx) {
            Some(named) => named.value,
            None => ParamKey::new(ctx, Self { value }),
        })
    }
}

impl DTypeFromUI8Attr {
    /// The `!kgen.dtype` the builtin `ui8` `value` names once it is constant,
    /// the dtype a `value` is the code of, and otherwise the node.
    ///
    /// # Errors
    ///
    /// A `value` of another type, or a code no member has.
    pub fn get(ctx: &Context, value: ParamKey) -> Result<ParamKey, ParamError> {
        if value.is_constant(ctx) {
            return dtype_of_code(ctx, value);
        }
        let code = named_types::ui8(ctx);
        require_type(ctx, "dtype_from_ui8", value, (code, MLIR_UI8_TYPE_SPELLING))?;
        Ok(match value.dyn_cast::<DTypeToUI8Attr>(ctx) {
            Some(coded) => coded.value,
            None => ParamKey::new(ctx, Self { value }),
        })
    }
}

/// The byte a closed `ui8` is; `None` for any other value.
pub(super) fn byte_value(ctx: &Context, key: ParamKey) -> Option<u8> {
    let (Dtype::UInt8, lanes) = key.as_vector(ctx)? else {
        return None;
    };
    match lanes.as_slice() {
        [CtLane::Int(byte)] => u8::try_from(*byte).ok(),
        _ => None,
    }
}

/// Refuse an operand of `operation` whose type is not `expected`, spelled so.
fn require_type(
    ctx: &Context,
    operation: &str,
    operand: ParamKey,
    (expected, spelling): (TypeHandle, &str),
) -> Result<(), ParamError> {
    if operand.ty(ctx) == expected {
        return Ok(());
    }
    Err(ParamError::TypeMismatch {
        operation: operation.to_string(),
        expected: spelling.to_string(),
        found: spelled(ctx, operand.ty(ctx)),
    })
}

/// The code of a closed `!kgen.dtype`, a `ui8`.
fn code_of(ctx: &Context, dtype: ParamKey) -> Result<ParamKey, ParamError> {
    match dtype.value(ctx) {
        Some(PayloadValue::Dtype(dtype)) => {
            let code = CtLane::Int(i128::from(dtype.0.code()));
            Ok(ParamKey::vector(ctx, Dtype::UInt8, &[code]))
        }
        _ => Err(unsupported(
            "'pop.dtype.to_ui8' expects a compile-time '!kgen.dtype'",
        )),
    }
}

/// The dtype a closed `ui8` code names. A code no `DType` member has is
/// unsupported, since a `!kgen.dtype` value holds a member.
fn dtype_of_code(ctx: &Context, code: ParamKey) -> Result<ParamKey, ParamError> {
    let lane = byte_value(ctx, code)
        .ok_or_else(|| unsupported("'pop.dtype.from_ui8' expects a compile-time 'ui8'"))?;
    Dtype::from_code(lane)
        .map(|dtype| {
            let dtype = PayloadValue::Dtype(PayloadDtype(dtype));
            constant(ctx, DTypeType::get(ctx).into(), dtype)
        })
        .ok_or_else(|| unsupported(&format!("DType code {lane} is not supported yet")))
}
