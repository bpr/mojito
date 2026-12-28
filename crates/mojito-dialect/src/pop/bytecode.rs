//! The bytecode of `pop`'s types, upstream's `POPDialect.cpp`: each one's
//! fields, in the order they are written.

use super::types::{ArraySizeSlot, ArrayType, FloatLiteralType, IntLiteralType};
use crate::bytecode::{bytecode, types};

types! {
    0 ArrayType { size: size, element: element },
    1 IntLiteralType {},
    2 FloatLiteralType {},
}

bytecode! {
    enum ArraySizeSlot { 0 Known(size), 1 Expr(size) }
}
