//! The operators over `!kgen.string`s: upstream's `StringConcatAttr::get`
//! and `StringSizeAttr::get`, and the `data_to_str` and `string_address`
//! of `ParamOperatorAttr::get`.

use pliron::context::Context;

use mojito_ast::ast::Dtype;

use super::ParamKey;
use super::error::ParamError;
use super::lane::CtLane;
use super::operator::node;
use super::param_op::ParamOp;
use super::scalar::{unsupported, vector};
use super::value::{
    PayloadCell, PayloadLane, PayloadMemory, PayloadValue, constant, constant_of, spelled_value,
    typed_constant,
};
use crate::display::{KGEN_STRING_TYPE_SPELLING, source};
use crate::kgen::types::StringType;
use crate::lit::application::{scalar, static_pointer};
use crate::pop::attrs::{StringConcatAttr, StringSizeAttr};
use crate::pop::scalar::index_scalar;

impl StringConcatAttr {
    /// The `!kgen.string` of the texts of `lhs` and `rhs` once both are
    /// constant, and otherwise the node.
    ///
    /// # Errors
    ///
    /// A constant that is no `!kgen.string`.
    pub fn get(ctx: &Context, lhs: ParamKey, rhs: ParamKey) -> Result<ParamKey, ParamError> {
        match (lhs.value(ctx), rhs.value(ctx)) {
            (Some(left), Some(right)) => {
                constant_of(ctx, PayloadValue::KgenString(fold_concat(left, right)?))
            }
            _ => Ok(ParamKey::new(ctx, Self { lhs, rhs })),
        }
    }
}

impl StringSizeAttr {
    /// The byte length of `string` once it is constant, a
    /// `!kgen.scalar<index>` as at the pin, and otherwise the node.
    ///
    /// # Errors
    ///
    /// A constant that is no `!kgen.string`, or a string too long for an `Int`.
    pub fn get(ctx: &Context, string: ParamKey) -> Result<ParamKey, ParamError> {
        let Some(value) = string.value(ctx) else {
            return Ok(ParamKey::new(ctx, Self { string }));
        };
        let length = i64::try_from(string_text(value, "size")?.len())
            .map_err(|_| unsupported("'pop.string.size' reads a string too long for an 'Int'"))?;
        typed_constant(ctx, PayloadValue::Int(length), index_scalar(ctx))
    }
}

/// `data_to_str` over a string view and a list of views: the `!kgen.string` of
/// their text once both are constant, and otherwise the node.
pub fn data_to_str(ctx: &Context, left: ParamKey, right: ParamKey) -> Result<ParamKey, ParamError> {
    if let (Some(first), Some(rest)) = (left.value(ctx), right.value(ctx)) {
        let text = fold_data_to_str(ctx, first, rest)?;
        return constant_of(ctx, PayloadValue::KgenString(text));
    }
    let ty = StringType::get(ctx).into();
    Ok(node(ctx, ty, ParamOp::DataToStr, vec![left, right]))
}

/// `pop.string.address` of a `!kgen.string`: the address of its bytes once it
/// is constant, and otherwise the node.
pub fn string_address(ctx: &Context, string: ParamKey) -> Result<ParamKey, ParamError> {
    let ty = static_pointer(ctx, scalar(ctx, Dtype::UInt8));
    match string.value(ctx) {
        Some(value) => typed_constant(ctx, static_bytes(ctx, string_text(value, "address")?), ty),
        None => Ok(node(ctx, ty, ParamOp::StringAddress, vec![string])),
    }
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
        let view = (view.value(ctx))
            .ok_or_else(|| ParamError::NotConstant(source(ctx, *view).to_string()))?;
        bytes.extend(view_bytes(ctx, view)?);
    }
    String::from_utf8(bytes)
        .map_err(|_| unsupported("'data_to_str' reads bytes that are not UTF-8"))
}

/// The text of the constant `value`, whose `read` is asked.
fn string_text<'v>(value: &'v PayloadValue, read: &str) -> Result<&'v str, ParamError> {
    match value {
        PayloadValue::KgenString(text) => Ok(text),
        _ => Err(unsupported(&format!(
            "'pop.string.{read}' expects a compile-time '{KGEN_STRING_TYPE_SPELLING}'"
        ))),
    }
}

/// The pointer to the bytes of `text` and their nul terminator, frozen as
/// the memory a literal's static bytes are.
fn static_bytes(ctx: &Context, text: &str) -> PayloadValue {
    let ty = scalar(ctx, Dtype::UInt8);
    let cell = |byte: u8| {
        let lane = CtLane::Int(i128::from(byte));
        PayloadCell::Written(constant(ctx, ty, vector(Dtype::UInt8, &[lane])))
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
    flatten_fields(ctx, view, &mut leaves);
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
        .and_then(|cells| cells.iter().map(|cell| byte(ctx, cell)).collect())
        .ok_or_else(malformed)
}

/// The byte a written `UInt8` slot holds.
fn byte(ctx: &Context, cell: &PayloadCell) -> Option<u8> {
    match cell.written()?.value(ctx)? {
        PayloadValue::Simd { dtype, lanes } if dtype.0 == Dtype::UInt8 => match lanes.as_slice() {
            [PayloadLane::Int(byte)] => u8::try_from(byte.0).ok(),
            _ => None,
        },
        _ => None,
    }
}

/// The leaves of a frozen struct value, its nested fields in declaration
/// order.
fn flatten_fields<'a>(
    ctx: &'a Context,
    value: &'a PayloadValue,
    leaves: &mut Vec<&'a PayloadValue>,
) {
    match value {
        PayloadValue::Struct { fields, .. } => {
            for field in fields {
                match field.value.value(ctx) {
                    Some(value) => flatten_fields(ctx, value, leaves),
                    None => leaves.push(value),
                }
            }
        }
        _ => leaves.push(value),
    }
}
