//! The bytecode of `pop`'s types and attributes, upstream's `POPDialect.cpp`: each one's
//! fields, in the order they are written.

use super::attrs::{
    CastAttr, DTypeFromUI8Attr, DTypeToUI8Attr, FloatLiteralConvertAttr, FloatLiteralIsaAttr,
    FloatLiteralSpecialValues, IntLiteralConvertAttr, SIMDReduceAndAttr, SIMDReduceOrAttr,
    StringConcatAttr, StringSizeAttr, VariadicToArrayAttr,
};
use super::types::{ArraySizeSlot, ArrayType, FloatLiteralType, IntLiteralType};
use crate::bytecode::{bytecode, expressions, types};

types! {
    0 ArrayType { size: size, element: element },
    1 IntLiteralType {},
    2 FloatLiteralType {},
}

expressions! {
    0x80 StringSizeAttr { string },
    0x81 StringConcatAttr { lhs, rhs },
    0x82 DTypeToUI8Attr { value },
    0x83 DTypeFromUI8Attr { value },
    0x84 FloatLiteralIsaAttr { kind, input },
    0x85 CastAttr { arg, ty },
    0x86 IntLiteralConvertAttr { ty, input },
    0x87 FloatLiteralConvertAttr { ty, input },
    0x88 SIMDReduceAndAttr { vector, ty },
    0x89 SIMDReduceOrAttr { vector, ty },
    0x8a VariadicToArrayAttr { variadic, ty },
}

bytecode! {
    enum ArraySizeSlot { 0 Known(size), 1 Expr(size) }
    enum FloatLiteralSpecialValues { 0 Normal, 1 NegZero, 4 Nan }
}
