//! The shared native target and runtime-ABI owner: the target model and its
//! data layout, the vocabulary a layout is stated in, and the contract of the
//! runtime's functions. Every native backend consumes these instead of
//! inventing its own; the normative specification is `docs/native-abi.md`.
//!
//! Pure Rust with no LLVM dependency, below the dialects, whose types answer
//! for their own layout on a target (`mojito_dialect::layout`).
//! Monomorphization and mangling remain above, in `mojito-native`.

pub mod kgen_target;
pub mod layout;
pub mod rt_abi;
pub mod target;
