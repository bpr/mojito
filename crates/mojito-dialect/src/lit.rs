//! Upstream LIT's attributes and types.
//!
//! The origin attributes ([`origin`]) and a function type's origin metadata
//! ([`signature`]) are `LITAttrs.td`'s. Nominal structs, traits, metatypes,
//! origins, and references ([`types`]) are `LITTypes.td`'s.

pub mod origin;
pub mod signature;
pub mod types;
