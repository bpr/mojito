//! The operators over `!kgen.string`s: upstream's `StringConcatAttr::get`
//! and `StringSizeAttr::get`, and the `data_to_str` and `string_address`
//! of `ParamOperatorAttr::get`.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_types::ct::CtLane;
use mojito_types::param_expr::{ParamError, ParamOp};
use mojito_types::types::{KGEN_STRING_TYPE_SPELLING, Ty, static_string_address_ty, storage_ty};

use super::ParamKey;
use super::domain::closed_type;
use super::operator::node;
use super::scalar::{unsupported, vector};
use super::value::{
    PayloadCell, PayloadLane, PayloadMemory, PayloadValue, constant_of, spelled_value,
    typed_constant,
};
use crate::kgen::types::StringType;

/// `op`, `data_to_str` over a string view and a list of views, or
/// `#pop.string_concat` over two strings: the `!kgen.string` of their text
/// once both are constant, and otherwise the node.
pub fn joined_text(
    ctx: &Context,
    op: ParamOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let constants = (
        left.get(ctx).node.as_constant(),
        right.get(ctx).node.as_constant(),
    );
    if let (Some(first), Some(second)) = constants {
        let text = if op == ParamOp::DataToStr {
            fold_data_to_str(ctx, first, second)
        } else {
            fold_concat(first, second)
        };
        return constant_of(ctx, PayloadValue::KgenString(text?));
    }
    let ty = StringType::get(ctx).into();
    Ok(node(ctx, ty, op, vec![left, right]))
}

/// `op`, `pop.string.size` or `pop.string.address` over a `!kgen.string`:
/// its byte length, a `!kgen.scalar<index>` as at the pin, or the address of
/// its bytes once the string is constant, and otherwise the node.
pub fn string_read(ctx: &Context, op: ParamOp, string: ParamKey) -> Result<ParamKey, ParamError> {
    let sizes = op == ParamOp::StringSize;
    let result = if sizes {
        storage_ty(&Ty::int())
    } else {
        static_string_address_ty()
    };
    let ty: TypeHandle = closed_type(ctx, &result);
    let Some(value) = string.get(ctx).node.as_constant() else {
        return Ok(node(ctx, ty, op, vec![string]));
    };
    let PayloadValue::KgenString(text) = value else {
        let read = if sizes { "size" } else { "address" };
        return Err(unsupported(&format!(
            "'pop.string.{read}' expects a compile-time '{KGEN_STRING_TYPE_SPELLING}'"
        )));
    };
    let read = if sizes {
        i64::try_from(text.len())
            .map(PayloadValue::Int)
            .map_err(|_| unsupported("'pop.string.size' reads a string too long for an 'Int'"))?
    } else {
        static_bytes(text)
    };
    typed_constant(ctx, read, ty)
}

/// The text of the view `string`, then of each view in the list `rest`.
///
/// # Errors
///
/// A value that is no view, or bytes that are not UTF-8.
pub fn fold_data_to_str(
    ctx: &Context,
    string: &PayloadValue,
    rest: &PayloadValue,
) -> Result<String, ParamError> {
    let (PayloadValue::Tuple(rest) | PayloadValue::List(rest)) = rest else {
        return Err(unsupported("'data_to_str' expects a list of string views"));
    };
    let mut bytes = view_bytes(ctx, string)?;
    for view in rest {
        bytes.extend(view_bytes(ctx, view)?);
    }
    String::from_utf8(bytes)
        .map_err(|_| unsupported("'data_to_str' reads bytes that are not UTF-8"))
}

/// The pointer to the bytes of `text` and their nul terminator, frozen as
/// the memory a literal's static bytes are.
fn static_bytes(text: &str) -> PayloadValue {
    let cell = |byte: u8| {
        let lane = CtLane::Int(i128::from(byte));
        PayloadCell::Written(vector(Dtype::UInt8, &[lane]))
    };
    PayloadValue::Pointer {
        memory: PayloadMemory::Slots(text.bytes().chain([0]).map(cell).collect()),
        offset: 0,
    }
}

fn fold_concat(left: &PayloadValue, right: &PayloadValue) -> Result<String, ParamError> {
    match (left, right) {
        (PayloadValue::KgenString(left), PayloadValue::KgenString(right)) => {
            Ok(format!("{left}{right}"))
        }
        _ => Err(unsupported(
            "'#pop.string_concat' expects two '!kgen.string' values",
        )),
    }
}

/// The bytes a frozen string view addresses: the view's leaves are a pointer
/// into compile-time memory of `UInt8` slots and a byte length.
fn view_bytes(ctx: &Context, view: &PayloadValue) -> Result<Vec<u8>, ParamError> {
    let malformed = || {
        unsupported(&format!(
            "'data_to_str' expects a string view, found {}",
            spelled_value(ctx, view)
        ))
    };
    let mut leaves = Vec::new();
    flatten_fields(view, &mut leaves);
    let [
        PayloadValue::Pointer {
            memory: PayloadMemory::Slots(memory),
            offset,
        },
        PayloadValue::Int(length),
    ] = leaves.as_slice()
    else {
        return Err(malformed());
    };
    let start = usize::try_from(*offset).map_err(|_| malformed())?;
    let length = usize::try_from(*length).map_err(|_| malformed())?;
    start
        .checked_add(length)
        .and_then(|end| memory.get(start..end))
        .and_then(|cells| cells.iter().map(byte).collect())
        .ok_or_else(malformed)
}

/// The byte a written `UInt8` slot holds.
fn byte(cell: &PayloadCell) -> Option<u8> {
    match cell.written()? {
        PayloadValue::Simd { dtype, lanes } if dtype.0 == Dtype::UInt8 => match lanes.as_slice() {
            [PayloadLane::Int(byte)] => u8::try_from(byte.0).ok(),
            _ => None,
        },
        _ => None,
    }
}

/// The leaves of a frozen struct value, its nested fields in declaration
/// order.
fn flatten_fields<'a>(value: &'a PayloadValue, leaves: &mut Vec<&'a PayloadValue>) {
    match value {
        PayloadValue::Struct { fields, .. } => {
            for field in fields {
                flatten_fields(&field.value, leaves);
            }
        }
        _ => leaves.push(value),
    }
}
