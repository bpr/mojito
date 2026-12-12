//! Upstream KGEN's attributes and types.
//!
//! The parameter expression ([`param`]) is upstream's family of
//! `KGEN_ExprAttr` classes (`#kgen.param.expr`, `#kgen.param.decl.ref`,
//! `#kgen.param_list`, …), carried as one uniqued attribute over one
//! payload. The types ([`types`]) are `KGENTypes.td`'s.

pub mod param;
pub mod types;
