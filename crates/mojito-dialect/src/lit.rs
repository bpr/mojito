//! Upstream LIT's attributes, types, and `try` ops.
//!
//! The origin attributes ([`origin`]) and a function type's origin metadata
//! ([`signature`]) are `LITAttrs.td`'s. Nominal structs, traits, metatypes,
//! origins, and references ([`types`]) are `LITTypes.td`'s. `lit.try` and
//! its terminators ([`ops`]) and the struct declaration ([`structs`]) are
//! `LITOps.td`'s.

pub mod ops;
pub mod origin;
pub mod signature;
pub mod structs;
pub mod types;
