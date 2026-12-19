//! The register VM: the sole runtime and executable semantic oracle, plus the
//! statically dispatched `Backend` enum. Its one executable input is concrete
//! MIR, the elaborator's verified output.

pub mod backend;
pub mod crossing;
pub mod runtime;

mod machine;
mod regions;

/// The VM's loader of `kgen.func` ops, beside its loader of MIR.
#[cfg(feature = "dialect")]
pub mod dialect {
    pub use crate::machine::dialect::{LoadComparison, compare_loads};
}
