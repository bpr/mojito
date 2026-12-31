//! Upstream's POP dialect: its types, memory ops, array ops, scalar ops,
//! SIMD vector ops, atomic ops, and foreign calls.
//!
//! - [`types`] (`POPTypes.td`): arrays and the literal types.
//! - [`attrs`] (`POPAttrs.td`): the parameter expressions over strings, dtypes,
//!   literals, and lanes.
//! - [`enums`] (`POPEnums.td`): the kinds the literal attributes are of.
//! - [`array`]: an array's creation, repetition, element read, and element
//!   replacement.
//! - [`memory`]: the stack allocation, the load and store, the array
//!   element's address, the pointer bitcast, and the global constant.
//! - [`scalar`]: the lane arithmetic, the compare, the select, the builtin
//!   casts, and the string, dtype, and pointer reads.
//! - [`simd`]: the splat, the lane casts, the shuffle, the lane select,
//!   the lane read and write, and the reductions.
//! - [`atomic`]: the atomic read-modify-write, the compare-exchange, the
//!   fence, and the orderings an atomic load or store carries.
//! - [`call`]: the external call and the LLVM intrinsic call.
//! - [`variant`]: a variant's payload address and discriminant address.

pub mod array;
pub mod atomic;
pub mod attrs;
pub(crate) mod bytecode;
pub mod call;
pub mod enums;
pub mod literal;
pub mod memory;
pub mod scalar;
pub mod simd;
pub mod types;
pub mod variant;
