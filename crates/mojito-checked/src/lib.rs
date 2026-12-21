//! The semantic handoff: `CheckedProgram` and the checked declaration/effect
//! vocabulary later phases consume instead of re-checking (pipeline
//! invariant 4).

pub mod checked;
pub mod closure_uses;
pub mod declaration;
pub mod declarations;
pub mod emitted;
pub mod fact_store;
pub mod package;
pub mod unit;
