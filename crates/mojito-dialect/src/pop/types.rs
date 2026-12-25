//! Upstream POP's types, each holding every field its
//! [`TyKind`](mojito_types::types::TyKind) holds. [`crate::types`] maps them
//! to and from `TyKind`.

use pliron::derive::{CloneIntoContext, CloneTypeIntoContext, StableHash, format, pliron_type};
use pliron::r#type::TypeHandle;

use crate::kgen::param::ParamKey;

/// `!pop.array<size, element>`.
#[pliron_type(
    name = "pop.array",
    format = "`<` $size `, ` $element `>`",
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct ArrayType {
    pub size: ArraySizeSlot,
    pub element: TypeHandle,
}

/// A `!pop.array`'s size: an element count, or the `index`-valued
/// expression a symbolic declaration holds.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum ArraySizeSlot {
    Known(u64),
    Expr(ParamKey),
}

/// `!pop.int_literal`: an `IntLiteral`'s value.
#[pliron_type(
    name = "pop.int_literal",
    format,
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct IntLiteralType;

/// `!pop.float_literal`: a `FloatLiteral`'s value.
#[pliron_type(
    name = "pop.float_literal",
    format,
    generate_get = true,
    verifier = "succ"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneTypeIntoContext, StableHash)]
pub struct FloatLiteralType;
