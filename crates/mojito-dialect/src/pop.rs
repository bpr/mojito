//! Upstream's POP dialect: its types, memory ops, array ops, scalar ops,
//! and SIMD vector ops.
//!
//! - [`types`] (`POPTypes.td`): arrays and the literal types.
//! - [`array`]: an array's creation, repetition, element read, and element
//!   replacement.
//! - [`memory`]: the stack allocation, the load and store, the array
//!   element's address, and the pointer bitcast.
//! - [`scalar`]: the lane arithmetic, the compare, the select, the builtin
//!   casts, and the string, dtype, and pointer reads.
//! - [`simd`]: the splat, the lane casts, the shuffle, the lane select,
//!   the lane read and write, and the reductions.

pub mod array;
pub mod memory;
pub mod scalar;
pub mod simd;
pub mod types;
