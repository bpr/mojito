//! The emitter: a body's ops built straight from the checked program, as
//! upstream's `IREmitter` (`lib/MojoParser/IREmitter.cpp`, with
//! `ParserStmts.cpp` and `ParserExprs.cpp`) builds `lit`, `hlcf`, and
//! `kgen` ops as it parses.
//!
//! It walks a body's HIR region tree ([`mojito_hir::hir::Cfg`]) and builds
//! the `kgen.generator` the import makes of the MIR lowering's body
//! ([`mojito_dialect::import::import_parametric_program`]), op for op:
//! each slot a `lit.var.decl` or an entry argument, each value named
//! `r<N>` in the lowering's register order, and each op at the lowering's
//! location. The frame is a top-level `def`'s ([`emit_function`]) or the
//! module initializer's ([`emit_module_initializer`]).
//!
//! It builds the statements and the structured control flow
//! ([`stmts`]) and two leaf expressions, a `Bool` literal and a copy of a
//! whole slot ([`exprs`]). Every other construct is refused by a stable
//! label ([`EmitError::Refused`]), and no production pipeline reads its
//! ops yet: the MIR lowering stays the program's, imported, and the
//! emitter's ops are checked against the import's by exporting both
//! (`tests/emit_test.rs`).

mod emitter;
mod exprs;
mod stmts;

pub use emitter::{EmitError, EmitInput, emit_function, emit_module_initializer, top_level_defs};
