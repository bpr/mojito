//! The conversions between a dtype and its code, upstream's
//! `DTypeToUI8Attr::get` and `DTypeFromUI8Attr::get`.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_types::ct::CtLane;
use mojito_types::param_expr::{ParamError, ParamOp};
use mojito_types::types::{KGEN_DTYPE_TYPE_SPELLING, MLIR_UI8_TYPE_SPELLING, Ty};

use super::ParamKey;
use super::domain::{closed_type, spelled};
use super::operator::{cast_operand, node};
use super::scalar::{unsupported, vector};
use super::value::{PayloadLane, PayloadValue, typed_constant};
use crate::kgen::types::DTypeType;
use crate::types::PayloadDtype;

/// `op`, `pop.dtype.to_ui8` over a `!kgen.dtype` or `pop.dtype.from_ui8`
/// over a builtin `ui8`.
///
/// It is the code, or the dtype the code names, once the operand is
/// constant. A conversion of the inverse one is its operand.
pub fn dtype_conversion(
    ctx: &Context,
    op: ParamOp,
    operand: ParamKey,
) -> Result<ParamKey, ParamError> {
    let dtype: TypeHandle = DTypeType::get(ctx).into();
    let code = closed_type(ctx, &Ty::ui8());
    let (from, spelling, to, inverse) = if op == ParamOp::DtypeToUi8 {
        (dtype, KGEN_DTYPE_TYPE_SPELLING, code, ParamOp::DtypeFromUi8)
    } else {
        (code, MLIR_UI8_TYPE_SPELLING, dtype, ParamOp::DtypeToUi8)
    };
    let payload = operand.get(ctx);
    if let Some(value) = payload.node.as_constant() {
        let folded = if op == ParamOp::DtypeToUi8 {
            code_of(value)
        } else {
            dtype_of_code(value)
        };
        return typed_constant(ctx, folded?, to);
    }
    if payload.ty != from {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: spelling.to_string(),
            found: spelled(ctx, payload.ty),
        });
    }
    Ok(cast_operand(ctx, inverse, operand).unwrap_or_else(|| node(ctx, to, op, vec![operand])))
}

/// The code of a closed `!kgen.dtype`, a `ui8`.
fn code_of(dtype: &PayloadValue) -> Result<PayloadValue, ParamError> {
    match dtype {
        PayloadValue::Dtype(dtype) => {
            let code = CtLane::Int(i128::from(dtype.0.code()));
            Ok(vector(Dtype::UInt8, &[code]))
        }
        _ => Err(unsupported(
            "'pop.dtype.to_ui8' expects a compile-time '!kgen.dtype'",
        )),
    }
}

/// The dtype a closed `ui8` code names. A code no `DType` member has is
/// unsupported, since a `!kgen.dtype` value holds a member.
fn dtype_of_code(code: &PayloadValue) -> Result<PayloadValue, ParamError> {
    let lane = match code {
        PayloadValue::Simd { dtype, lanes } if dtype.0 == Dtype::UInt8 => match lanes.as_slice() {
            [PayloadLane::Int(lane)] => u8::try_from(lane.0).ok(),
            _ => None,
        },
        _ => None,
    }
    .ok_or_else(|| unsupported("'pop.dtype.from_ui8' expects a compile-time 'ui8'"))?;
    Dtype::from_code(lane)
        .map(|dtype| PayloadValue::Dtype(PayloadDtype(dtype)))
        .ok_or_else(|| unsupported(&format!("DType code {lane} is not supported yet")))
}
