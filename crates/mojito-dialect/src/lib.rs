//! Pliron dialects shaped like upstream Mojo's `hlcf`, `kgen`, `lit`, `pop`,
//! and `interp`, with MLIR's `index`, plus a `mojito` dialect for the MIR
//! forms no upstream op names.
//! They are step 2 of `docs/pliron-future.md`: a shadow beside
//! `CompiledProgram::lit_lowered_mir`, where the pre-elaboration pipeline
//! imports a program's generators, and beside the lowered concrete
//! program step 3 lowers, checked by round trip, and the one
//! migration bridge `docs/architecture.md` admits as a second MIR operation
//! set. Decisions and exit criteria: `docs/notes/hlcf-dialect.md`.
//!
//! Parameter expressions cross as one uniqued `kgen.param_expr` attribute
//! ([`kgen::param`]), and origins as uniqued `lit` origin attributes
//! ([`lit::origin`]). MIR types cross as their upstream-named `kgen`, `lit`,
//! `pop`, and builtin types, or as a `mojito` gap type ([`types`]); a
//! callable type is a `kgen.func` or a `kgen.generator` ([`kgen::func`]).
//!
//! A program crosses as a `builtin.module` ([`import`], [`export`]): each
//! body a `kgen.generator` carrying its declaration ([`kgen::decl`]), or
//! in the concrete program a `kgen.func` ([`kgen::ops`]), its
//! structured regions `hlcf` and `lit` region ops ([`hlcf`],
//! [`lit::ops`]), its constants `kgen.param_constant` and its kin
//! ([`kgen::constant`], [`mojito::constant`]), and its memory instructions
//! `pop`, `kgen`, and `lit` memory ops ([`pop::memory`], [`kgen::memory`],
//! [`lit::pointer`], [`mojito::memory`]) declaring their core rows' effects
//! ([`effects`]), its aggregate instructions `kgen` struct ops
//! ([`kgen::aggregate`], [`mojito::aggregate`]), and its scalar
//! instructions `pop` and `index` ops ([`pop::scalar`], [`index`],
//! [`mojito::scalar`]), its copies, moves, and drops `mojito` gaps
//! ([`mojito::lifecycle`]), its array instructions `pop` array ops
//! ([`pop::array`]), its rebinds and assertions `kgen` compile-time ops
//! ([`kgen::comptime`]), and its SIMD instructions `pop` vector ops
//! ([`pop::simd`]), with MIR spans as locations ([`location`]).
//! The closed registry ([`inventory`]) refuses every form no op holds yet
//! by name, [`round_trip`] checks a program by decision 6, and [`print`]
//! prints a program's module for `mojito emit-dialect`. [`artifact`]
//! writes and reads a program's serialized artifact, a module [`link`] has
//! joined the package it names to. [`measure`]
//! times the shadow a compile would add, for exit criterion 3.
//! [`fold`] is what an op folds to, as upstream's ops declare it.
//! [`package`] holds an imported package's bodies in a context of its own.
//! [`transforms`] holds the passes that run over the concrete program's
//! module before it lowers. [`mojito::cast`] and [`reconcile_unrealized_casts`] are MLIR's
//! `unrealized_conversion_cast` and the pass that removes it, which the
//! lowering through the dialects (`docs/notes/dialect-lowering.md`) needs
//! between its passes, [`mojito::trap`] the run-time check they write, and
//! [`dialect_legality`] the legality check it runs after them, Pliron's
//! own until a release carries it.
//!
//! The crate never depends on LLVM, so the default build holds it: the VM
//! runs the elaborator's `kgen.func` ops.

pub mod artifact;
pub mod dialect_legality;
pub mod effects;
pub mod export;
pub mod fold;
pub mod header;
pub mod hlcf;
pub mod import;
pub mod index;
pub mod interp;
pub mod inventory;
pub mod kgen;
pub mod link;
pub mod lit;
pub mod location;
pub mod lowering_detail;
pub mod measure;
pub mod mojito;
pub mod package;
pub mod pop;
pub mod print;
pub mod reconcile_unrealized_casts;
pub mod round_trip;
pub mod transforms;
pub mod types;

pub use pliron;
pub use rewriter::{
    PatternRewriter, named_register_bound, ops_after, rename_error_slots, replace_with_region,
};

pub mod attr_type_replacer;
mod attr_type_walker;
mod rewriter;
mod spelled;

use pliron::context::Context;
use pliron::dialect::{Dialect, DialectName};
use pliron::result::Result;

/// Upstream's high-level control flow: structured regions (`hlcf.if`,
/// `hlcf.loop`, `hlcf.match`, `hlcf.comptime_if`, `hlcf.comptime_for`).
pub const HLCF: &str = "hlcf";
/// Upstream's parameter and generator layer (`kgen.param`, `kgen.call`,
/// `kgen.struct.gep`, parameter-expression attributes).
pub const KGEN: &str = "kgen";
/// Upstream's language layer: references, origins, and conventions
/// (`lit.ref`, `lit.try`, `lit.call`).
pub const LIT: &str = "lit";
/// Upstream's primitive operations: scalars, SIMD, memory (`pop.load`,
/// `pop.select`, `pop.stack_allocation`).
pub const POP: &str = "pop";
/// MLIR's ops over the builtin `index` type, which upstream's library
/// spells (`index.add`, `index.cmp`).
pub const INDEX: &str = "index";
/// Upstream's compile-time interpreter: the attributes of its memory model
/// (`#interp.uninitmem`).
pub const INTERP: &str = "interp";
/// MIR forms with no upstream op. Each one is a gap the census in
/// `docs/notes/hlcf-dialect.md` lists.
pub const MOJITO: &str = "mojito";

/// Every dialect `register` adds, in registration order.
pub const DIALECTS: [&str; 7] = [HLCF, KGEN, LIT, POP, INDEX, INTERP, MOJITO];

/// Register every dialect in `DIALECTS` with `ctx`. Registering again is a
/// no-op, as Pliron's `Dialect::register` is.
pub fn register(ctx: &mut Context) -> Result<()> {
    for name in DIALECTS {
        Dialect::register(ctx, &DialectName::try_new(name)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pliron::parsable::{Parsable, parse_from_str};

    fn registered(ctx: &mut Context, name: &str) -> bool {
        parse_from_str(DialectName::parser(()), ctx, name).is_ok()
    }

    /// A dialect owning a registered op, attribute, or type is in every
    /// fresh context already; `register` adds any other.
    #[test]
    fn register_adds_every_dialect() {
        let mut ctx = Context::new();
        register(&mut ctx).unwrap();
        for name in DIALECTS {
            assert!(registered(&mut ctx, name), "{name} after register");
        }
    }

    #[test]
    fn register_twice_is_a_no_op() {
        let mut ctx = Context::new();
        register(&mut ctx).unwrap();
        register(&mut ctx).unwrap();
        for name in DIALECTS {
            assert!(registered(&mut ctx, name), "{name} after a second register");
        }
        assert!(!registered(&mut ctx, "mojito_unregistered"));
    }
}
