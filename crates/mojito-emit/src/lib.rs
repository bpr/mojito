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
//! location. The frame is a lowering unit's ([`emit_unit`]): a top-level
//! `def`'s, a struct's method's or initializer's, a trait default's, or
//! the wrapper of one a struct inherits, each with its receiver and its
//! named result, an `out` parameter or an initializer's `out self`; or
//! the module initializer's ([`emit_module_initializer`]).
//!
//! It builds the statements and the structured control flow
//! ([`stmts`]): bindings, `ref` declarations over a place, stores into a
//! field place, `try` regions and raises, `comptime` value bindings, and a
//! `with`'s keep-alive; the places ([`places`]): a name's slot, the place a
//! `ref` binding aliases, and field steps, with the loans a `ref` binding
//! or a copy of one holds; and the leaf expressions ([`exprs`]): a `Bool`
//! literal, a read of a whole slot, through a reference parameter or a
//! `ref` binding included, a move or forward of one, a transfer out of a
//! reference parameter or a field, and a reference result. Every other
//! construct is refused by a stable label ([`EmitError::Refused`]),
//! and no production pipeline reads its ops yet: the MIR lowering stays
//! the program's, imported, and the emitter's ops are checked against the
//! import's by exporting both (`tests/emit_test.rs`).

mod emitter;
mod exprs;
mod places;
mod stmts;

pub use emitter::{EmitError, EmitInput, emit_module_initializer, emit_unit, unit_bodies};
