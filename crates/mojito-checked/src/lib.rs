//! The semantic handoff: `CheckedProgram` and the checked declaration/effect
//! vocabulary later phases consume instead of re-checking (pipeline
//! invariant 4). It sits above the dialects, whose types a fact may name, and
//! below the checker and the emitter, with which it is upstream's `MojoParser`.

pub mod checked;
pub mod closure_uses;
pub mod emitted;
pub mod fact_store;
pub mod package;
pub mod unit;
