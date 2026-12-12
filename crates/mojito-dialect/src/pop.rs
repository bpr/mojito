//! Upstream's POP dialect: its types, memory ops, array ops, and scalar
//! ops.
//!
//! - [`types`] (`POPTypes.td`): arrays and the literal types.
//! - [`array`]: an array's creation, repetition, element read, and element
//!   replacement.
//! - [`memory`]: the stack allocation, the load and store, the array
//!   element's address, and the pointer bitcast.
//! - [`scalar`]: the lane arithmetic, the compare, the select, the builtin
//!   casts, and the string, dtype, and pointer reads.

pub mod array;
pub mod memory;
pub mod scalar;
pub mod types;
