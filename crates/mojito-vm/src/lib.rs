//! The register VM: the sole runtime and executable semantic oracle, plus the
//! statically dispatched `Backend` enum. It runs the elaborator's verified
//! concrete output, its finished `kgen.func` ops, as its loader lays them
//! out.

pub mod backend;
pub mod crossing;
pub mod runtime;

mod machine;
