//! The bytecode of `pop`'s types and attributes, upstream's `POPDialect.cpp`: each one's
//! fields, in the order they are written.

use super::attrs::{
    ArrayAttr, CastAttr, DTypeFromUI8Attr, DTypeToUI8Attr, FloatLiteralBinAttr,
    FloatLiteralCmpAttr, FloatLiteralConvertAttr, FloatLiteralIsaAttr, FloatToIntLiteralAttr,
    IntLiteralBinAttr, IntLiteralCmpAttr, IntLiteralConvertAttr, IntToFloatLiteralAttr,
    SIMDNegAttr, SIMDReduceAndAttr, SIMDReduceOrAttr, SIMDSubAttr, StringConcatAttr,
    StringSizeAttr, VariadicToArrayAttr,
};
use super::enums::{
    FloatLiteralBinKind, FloatLiteralCmpPred, FloatLiteralSpecialValues, IntLiteralBinKind,
    IntLiteralCmpPred,
};
use super::literal::{FloatLiteralAttr, IPInt, IPRational, IntLiteralAttr};
use super::types::{ArraySizeSlot, ArrayType, FloatLiteralType, IntLiteralType};
use crate::bytecode::{Bytecode, Reader, Writer, bytecode, expressions, types};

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
    0x8b IntLiteralBinAttr { lhs, rhs, oper },
    0x8c IntLiteralCmpAttr { pred, lhs, rhs },
    0x8d FloatLiteralBinAttr { lhs, rhs, oper },
    0x8e FloatLiteralCmpAttr { pred, lhs, rhs },
    0x8f IntToFloatLiteralAttr { input },
    0x90 FloatToIntLiteralAttr { input },
    0x91 SIMDNegAttr { operand },
    0x92 SIMDSubAttr { lhs, rhs },
    0x93 IntLiteralAttr { value },
    0x94 FloatLiteralAttr { value },
    0x95 ArrayAttr { values, ty },
}

bytecode! {
    enum ArraySizeSlot { 0 Known(size), 1 Expr(size) }
    enum FloatLiteralSpecialValues { 0 Normal, 1 NegZero, 4 Nan }
    enum IntLiteralBinKind {
        0 Add,
        1 Sub,
        2 Mul,
        3 FloorDiv,
        4 Mod,
        5 Lshift,
        6 Rshift,
        7 And,
        8 Or,
        9 Xor,
        10 Pow,
    }
    enum IntLiteralCmpPred { 0 Eq, 1 Ne, 2 Lt, 3 Le, 4 Gt, 5 Ge }
    enum FloatLiteralBinKind { 0 Add, 1 Sub, 2 Mul, 3 TrueDiv, 4 FloorDiv }
    enum FloatLiteralCmpPred { 0 Eq, 1 Ne, 2 Lt, 3 Le, 4 Gt, 5 Ge }
}

impl Bytecode for IPInt {
    fn write(&self, writer: &mut Writer<'_>) -> Result<(), String> {
        writer.derived(&self.0)
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, String> {
        reader.derived().map(Self)
    }
}

impl Bytecode for IPRational {
    fn write(&self, writer: &mut Writer<'_>) -> Result<(), String> {
        writer.derived(&self.0)
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, String> {
        reader.derived().map(Self)
    }
}
