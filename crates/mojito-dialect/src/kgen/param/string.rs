//! The operators over `!kgen.string`s: upstream's `StringConcatAttr::get`
//! and `StringSizeAttr::get`, and the `data_to_str` and `string_address`
//! of `ParamOperatorAttr::get`.

use pliron::context::Context;

use mojito_ast::ast::Dtype;

use super::dtype::byte_value;
use super::error::ParamError;
use super::lane::CtLane;
use super::operator::node;
use super::param_op::ParamOp;
use super::scalar::unsupported;
use super::value::{
    PayloadCell, PayloadMemory, PayloadValue, ScalarValue, constant_of, spelled_constant,
    typed_constant,
};
use super::{ParamKey, spelled_param};
use crate::display::KGEN_STRING_TYPE_SPELLING;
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
        if lhs.is_constant(ctx) && rhs.is_constant(ctx) {
            constant_of(ctx, PayloadValue::KgenString(fold_concat(ctx, lhs, rhs)?))
        } else {
            Ok(ParamKey::new(ctx, Self { lhs, rhs }))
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
        if !string.is_constant(ctx) {
            return Ok(ParamKey::new(ctx, Self { string }));
        }
        let length = i64::try_from(string_text(ctx, string, "size")?.len())
            .map_err(|_| unsupported("'pop.string.size' reads a string too long for an 'Int'"))?;
        typed_constant(ctx, ParamKey::int(ctx, length), index_scalar(ctx))
    }
}

/// `data_to_str` over a string view and a list of views: the `!kgen.string` of
/// their text once both are constant, and otherwise the node.
pub fn data_to_str(ctx: &Context, left: ParamKey, right: ParamKey) -> Result<ParamKey, ParamError> {
    if left.is_constant(ctx) && right.is_constant(ctx) {
        let text = fold_data_to_str(ctx, left, right)?;
        return constant_of(ctx, PayloadValue::KgenString(text));
    }
    let ty = StringType::get(ctx).into();
    Ok(node(ctx, ty, ParamOp::DataToStr, vec![left, right]))
}

/// `pop.string.address` of a `!kgen.string`: the address of its bytes once it
/// is constant, and otherwise the node.
pub fn string_address(ctx: &Context, string: ParamKey) -> Result<ParamKey, ParamError> {
    let ty = static_pointer(ctx, scalar(ctx, Dtype::UInt8));
    if string.is_constant(ctx) {
        static_bytes(ctx, string_text(ctx, string, "address")?)
    } else {
        Ok(node(ctx, ty, ParamOp::StringAddress, vec![string]))
    }
}

/// The text of the view `string`, then of each view in the list `rest`.
///
/// # Errors
///
/// A value that is no view, or bytes that are not UTF-8.
pub fn fold_data_to_str(
    ctx: &Context,
    string: ParamKey,
    rest: ParamKey,
) -> Result<String, ParamError> {
    let Some(PayloadValue::Tuple(rest) | PayloadValue::List(rest)) = rest.value(ctx) else {
        return Err(unsupported("'data_to_str' expects a list of string views"));
    };
    let mut bytes = view_bytes(ctx, string)?;
    for view in rest {
        bytes.extend(view_bytes(ctx, *view)?);
    }
    String::from_utf8(bytes)
        .map_err(|_| unsupported("'data_to_str' reads bytes that are not UTF-8"))
}

/// The text of the constant `value`, whose `read` is asked.
fn string_text<'c>(ctx: &'c Context, value: ParamKey, read: &str) -> Result<&'c str, ParamError> {
    match value.value(ctx) {
        Some(PayloadValue::KgenString(text)) => Ok(text),
        _ => Err(unsupported(&format!(
            "'pop.string.{read}' expects a compile-time '{KGEN_STRING_TYPE_SPELLING}'"
        ))),
    }
}

/// The pointer to the bytes of `text` and their nul terminator, frozen as
/// the memory a literal's static bytes are.
fn static_bytes(ctx: &Context, text: &str) -> Result<ParamKey, ParamError> {
    let cell = |byte: u8| {
        let lane = CtLane::Int(i128::from(byte));
        PayloadCell::Written(ParamKey::vector(ctx, Dtype::UInt8, &[lane]))
    };
    let memory = PayloadMemory::Slots(text.bytes().chain([0]).map(cell).collect());
    constant_of(ctx, PayloadValue::Pointer { memory, offset: 0 })
}

fn fold_concat(ctx: &Context, left: ParamKey, right: ParamKey) -> Result<String, ParamError> {
    match (left.value(ctx), right.value(ctx)) {
        (Some(PayloadValue::KgenString(left)), Some(PayloadValue::KgenString(right))) => {
            Ok(format!("{left}{right}"))
        }
        _ => Err(unsupported(
            "'#pop.string_concat' expects two '!kgen.string' values",
        )),
    }
}

/// The bytes a frozen string view addresses: the view's leaves are a pointer
/// into compile-time memory of `UInt8` slots and a byte length.
fn view_bytes(ctx: &Context, view: ParamKey) -> Result<Vec<u8>, ParamError> {
    if !view.is_constant(ctx) {
        return Err(ParamError::NotConstant(spelled_param(ctx, view)));
    }
    let malformed = || {
        unsupported(&format!(
            "'data_to_str' expects a string view, found {}",
            spelled_constant(ctx, view)
        ))
    };
    let mut leaves = Vec::new();
    flatten_fields(ctx, view, &mut leaves);
    let [pointer, length] = leaves.as_slice() else {
        return Err(malformed());
    };
    let (
        Some(PayloadValue::Pointer {
            memory: PayloadMemory::Slots(memory),
            offset,
        }),
        Some(ScalarValue::Int(length)),
    ) = (pointer.value(ctx), length.as_scalar(ctx))
    else {
        return Err(malformed());
    };
    let start = usize::try_from(*offset).map_err(|_| malformed())?;
    let length = usize::try_from(length).map_err(|_| malformed())?;
    start
        .checked_add(length)
        .and_then(|end| memory.get(start..end))
        .and_then(|cells| {
            cells
                .iter()
                .map(|cell| byte_value(ctx, cell.written()?))
                .collect()
        })
        .ok_or_else(malformed)
}

/// The leaves of a frozen struct value, its nested fields in declaration
/// order.
fn flatten_fields(ctx: &Context, value: ParamKey, leaves: &mut Vec<ParamKey>) {
    match value.value(ctx) {
        Some(PayloadValue::Struct { fields, .. }) => {
            for field in fields {
                flatten_fields(ctx, field.value, leaves);
            }
        }
        _ => leaves.push(value),
    }
}
