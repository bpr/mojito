//! Upstream LIT's attributes, types, and `try` ops.
//!
//! A struct value and its field ([`attrs`]), the origin attributes
//! ([`origin`]), and a function type's origin metadata ([`signature`]) are
//! `LITAttrs.td`'s. Nominal structs, traits, metatypes, origins, and references
//! ([`types`]) are `LITTypes.td`'s, and a struct is applied to its arguments by
//! [`application`]. `lit.try` and its terminators ([`ops`]) and its
//! canonicalization patterns
//! (`canonicalizers`), the struct declaration ([`structs`]), and the
//! trait declaration with its `lit.fn` requirements ([`traits`]), what the
//! declarations say of a type ([`type_decl_info`]), and a
//! reference's conversion to its pointer ([`pointer`]), a variable slot's
//! declaration and the accesses of slots, places, and references ([`var`]),
//! the reference packs ([`pack`]), and the use that keeps a slot live
//! ([`ownership`]) are `LITOps.td`'s.

pub mod application;
pub mod assumptions;
pub mod attrs;
pub(crate) mod bytecode;
pub(crate) mod canonicalizers;
pub mod ops;
pub mod origin;
pub(crate) mod origin_attrs;
pub mod ownership;
pub mod pack;
pub mod pointer;
pub mod signature;
pub mod structs;
pub mod traits;
pub mod type_decl_info;
pub mod types;
pub mod var;
