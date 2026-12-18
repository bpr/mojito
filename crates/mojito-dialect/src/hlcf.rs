//! Upstream HLCF: its control-flow interfaces, ops, and analyses.
//!
//! The interfaces are [`interfaces`], the ops [`ops`] with their
//! canonicalization patterns (`canonicalizers`), and the analyses the
//! control-flow tree ([`control_flow_tree`]) and its edges ([`cfg`]).
//!
//! `hlcf.return` ends a generator's body; `hlcf.if`,
//! `hlcf.loop`, `hlcf.match`, `hlcf.comptime_if`, and `hlcf.comptime_for`
//! hold MIR's structured regions, each ended by one of their terminators.

pub(crate) mod canonicalizers;
pub mod cfg;
pub mod control_flow_tree;
pub mod interfaces;
pub mod ops;

pub use ops::ReturnOp;

#[cfg(test)]
pub(crate) mod tests;
