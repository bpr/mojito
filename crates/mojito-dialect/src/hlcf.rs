//! Upstream HLCF: its control-flow interfaces ([`interfaces`]), ops
//! ([`ops`]) and their canonicalization patterns (`canonicalizers`), and
//! control-flow tree analysis ([`control_flow_tree`]).
//!
//! `hlcf.return` ends a generator's body; `hlcf.if`,
//! `hlcf.loop`, `hlcf.match`, `hlcf.comptime_if`, and `hlcf.comptime_for`
//! hold MIR's structured regions, each ended by one of their terminators.

pub(crate) mod canonicalizers;
pub mod control_flow_tree;
pub mod interfaces;
pub mod ops;

pub use ops::ReturnOp;

#[cfg(test)]
mod tests;
