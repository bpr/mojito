//! The types the rules of the dialects name: the library's `Int`, `Bool`, and
//! `DType`, the literals' own, and MLIR's `i1` and `ui8`.
//!
//! A type of a dialect without arguments is its own constructor
//! (`IndexType::get`), a `!kgen.scalar` is [`SimdType::scalar`], and a `SIMD`
//! of any other dtype is [`simd`](crate::lit::application::simd). The check
//! asks the same types of `mojito_checked::ast_type::AstType`, over these.
//!
//! [`SimdType::scalar`]: crate::kgen::types::SimdType::scalar

use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::IntLiteral;

use crate::kgen::param::ParamKey;
use crate::kgen::param::value::{PayloadValue, constant};
use crate::kgen::types::StringType;
use crate::lit::application::scalar;
use crate::lit::types::StructType;
use crate::pop::types::{FloatLiteralType, IntLiteralType};
use crate::types::PayloadTyArg;

/// `Int`, `Scalar[DType.int]`.
pub fn int(ctx: &Context) -> TypeHandle {
    scalar(ctx, Dtype::Int)
}

/// `UInt`, `Scalar[DType.uint]`.
pub fn uint(ctx: &Context) -> TypeHandle {
    scalar(ctx, Dtype::UInt)
}

/// `Float64`, `Scalar[DType.float64]`.
pub fn float64(ctx: &Context) -> TypeHandle {
    scalar(ctx, Dtype::Float64)
}

/// `Bool`.
pub fn bool(ctx: &Context) -> TypeHandle {
    item(ctx, LangItem::Bool)
}

/// `DType`.
pub fn dtype(ctx: &Context) -> TypeHandle {
    item(ctx, LangItem::DType)
}

/// `SIMDLength`, the type of a `SIMD`'s width.
pub fn simd_length(ctx: &Context) -> TypeHandle {
    item(ctx, LangItem::SimdLength)
}

/// `AddressSpace`, the type of a pointer's address space.
pub fn address_space(ctx: &Context) -> TypeHandle {
    item(ctx, LangItem::AddressSpace)
}

/// The library's `NoneType`, where `None` is `!kgen.none`.
pub fn none_type(ctx: &Context) -> TypeHandle {
    item(ctx, LangItem::NoneType)
}

/// The type of the integer literal `value`, `IntLiteral[value]`.
pub fn int_literal(ctx: &Context, value: &IntLiteral) -> TypeHandle {
    int_literal_of(ctx, value.to_string())
}

/// The type of the integer literal of the decimal `digits`.
pub fn int_literal_of(ctx: &Context, digits: String) -> TypeHandle {
    let slot = PayloadValue::PopIntLiteral(digits);
    let slot = constant(ctx, IntLiteralType::get(ctx).into(), slot);
    literal(ctx, LangItem::IntLiteral, slot)
}

/// The type of the float literal of the exact `text`.
pub fn float_literal_of(ctx: &Context, text: String) -> TypeHandle {
    let slot = PayloadValue::PopFloatLiteral(text);
    let slot = constant(ctx, FloatLiteralType::get(ctx).into(), slot);
    literal(ctx, LangItem::FloatLiteral, slot)
}

/// The type of the string literal `text`.
pub fn string_literal_of(ctx: &Context, text: String) -> TypeHandle {
    let slot = PayloadValue::KgenString(text);
    let slot = constant(ctx, StringType::get(ctx).into(), slot);
    literal(ctx, LangItem::StringLiteral, slot)
}

/// MLIR's `i1`.
pub fn i1(ctx: &Context) -> TypeHandle {
    IntegerType::get(ctx, 1, Signedness::Signless).into()
}

/// MLIR's `ui8`.
pub fn ui8(ctx: &Context) -> TypeHandle {
    IntegerType::get(ctx, 8, Signedness::Unsigned).into()
}

/// The struct `item` applied to nothing.
fn item(ctx: &Context, item: LangItem) -> TypeHandle {
    StructType::get(ctx, item.linked().to_string(), Vec::new()).into()
}

/// The struct `item` of the literal `slot`.
fn literal(ctx: &Context, item: LangItem, slot: ParamKey) -> TypeHandle {
    let symbol = item.linked().to_string();
    StructType::get(ctx, symbol, vec![PayloadTyArg::Val(slot)]).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kgen::param::domain::{is_struct, literal_slot, spelled_type};
    use crate::kgen::param::value::type_of;

    /// Each type reads as source spells it, and the ones a value alone types
    /// are what [`type_of`] answers.
    #[test]
    fn a_named_type_is_the_one_its_value_has() {
        let mut ctx = Context::new();
        crate::register(&mut ctx).expect("registers");
        let ctx = &ctx;
        for (ty, spelling) in [
            (int(ctx), "Int"),
            (uint(ctx), "UInt"),
            (float64(ctx), "Float64"),
            (bool(ctx), "Bool"),
            (i1(ctx), "__mlir_type.i1"),
            (ui8(ctx), "__mlir_type.ui8"),
        ] {
            assert_eq!(spelled_type(ctx, ty), spelling);
        }
        for (ty, item) in [
            (dtype(ctx), LangItem::DType),
            (simd_length(ctx), LangItem::SimdLength),
            (address_space(ctx), LangItem::AddressSpace),
            (none_type(ctx), LangItem::NoneType),
        ] {
            assert!(is_struct(ctx, ty, item));
        }
        for (ty, value) in [
            (int(ctx), PayloadValue::Int(3)),
            (uint(ctx), PayloadValue::UInt(3)),
            (float64(ctx), PayloadValue::Float(0)),
            (bool(ctx), PayloadValue::Bool(true)),
        ] {
            assert_eq!(type_of(ctx, &value).expect("has a type"), ty);
        }
        for ty in [
            int_literal(ctx, &IntLiteral::from(3_i64)),
            float_literal_of(ctx, "0.5".to_string()),
            string_literal_of(ctx, "text".to_string()),
        ] {
            assert!(literal_slot(ctx, ty).is_some());
        }
    }
}
