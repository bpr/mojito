//! The register VM: the sole runtime and executable semantic oracle, plus the
//! statically dispatched `Backend` enum. It runs the elaborator's verified
//! concrete output as its loader lays it out: concrete MIR, or, behind the
//! `dialect` feature, the elaborator's finished `kgen.func` ops.

pub mod backend;
pub mod crossing;
pub mod runtime;

mod machine;

/// The VM's loader of `kgen.func` ops, beside its loader of MIR.
#[cfg(feature = "dialect")]
pub mod dialect {
    pub use crate::machine::dialect::{LoadComparison, compare_loads};
}
