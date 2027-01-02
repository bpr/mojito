//! Pliron dialects shaped like upstream Mojo's `hlcf`, `kgen`, `lit`, `pop`,
//! and `interp`, with MLIR's `index`, plus a `mojito` dialect for the forms no
//! upstream op names. The emitter builds a program's module in them, the
//! passes up to the elaborator run on it in place, and the VM and the native
//! lowering read the elaborator's output (`docs/architecture.md`). Their
//! decisions: `docs/notes/hlcf-dialect.md`.
//!
//! Parameter expressions cross as uniqued attributes, each a
//! `ParameterAttr` ([`kgen::attr_interfaces`]) under one handle
//! ([`kgen::param`]), and origins as uniqued `lit` origin attributes
//! ([`lit::origin`]). Types cross as their upstream-named `kgen`, `lit`,
//! `pop`, and builtin types, or as a `mojito` gap type ([`types`]); a callable
//! type is a `kgen.func` or a `kgen.generator` ([`kgen::func`]).
//!
//! A program is a `builtin.module` ([`import::GeneratorModule`]): each body a
//! `kgen.generator` carrying its declaration ([`kgen::decl`]), or in the
//! concrete program a `kgen.func` ([`kgen::ops`]), its structured regions
//! `hlcf` and `lit` region ops ([`hlcf`], [`lit::ops`]), its constants
//! `kgen.param_constant` and its kin ([`kgen::constant`],
//! [`mojito::constant`]), and its memory instructions `pop`, `kgen`, and `lit`
//! memory ops ([`pop::memory`], [`kgen::memory`], [`lit::pointer`],
//! [`mojito::memory`]) declaring their effects ([`effects`]), its aggregate
//! instructions `kgen` struct ops ([`kgen::aggregate`],
//! [`mojito::aggregate`]), and its scalar instructions `pop` and `index` ops
//! ([`pop::scalar`], [`index`], [`mojito::scalar`]), its copies, moves, and
//! drops `mojito` gaps ([`mojito::lifecycle`]), its array instructions `pop`
//! array ops ([`pop::array`]), its rebinds and assertions `kgen` compile-time
//! ops ([`kgen::comptime`]), and its SIMD instructions `pop` vector ops
//! ([`pop::simd`]), with source spans as locations ([`location`]). [`export`]
//! holds the queries of an op that a pass or a backend reads. [`inventory`] lists every op with the
//! tests of its rules, and [`print`] prints a module and reads one back.
//! [`artifact`] writes and reads a program's serialized artifact, a module
//! [`link`] has joined the package it names to. [`fold`] is what an op folds
//! to, as upstream's ops declare it. [`package`] holds an imported package's
//! bodies in a context of its own, which its importer emits from the package's
//! units, and [`package_declarations`] the records of its declarations.
//! [`declaration`] and [`declarations`] are the program's own, which the ops of
//! one are built from. [`transforms`] holds the passes that run
//! over the concrete program's module before it lowers. [`mojito::cast`] and
//! [`reconcile_unrealized_casts`] are MLIR's `unrealized_conversion_cast` and
//! the pass that removes it, which the lowering through the dialects
//! (`docs/notes/dialect-lowering.md`) needs between its passes,
//! [`mojito::trap`] the run-time check they write, and [`dialect_legality`]
//! the legality check it runs after them, Pliron's own until a release carries
//! it.
//!
//! Beside the ops sit the values they hold: registers, constants, and a call's
//! compile-time arguments ([`value`]), and places, use modes, loans, and labels
//! ([`place`]). So do the rules the emitter and the passes read, as upstream's
//! sit in its dialect libraries: the slots a body names by convention
//! ([`slots`]), how a call binds its operands and parameters
//! ([`call_bindings`], [`call_contract`], [`callable_contract`],
//! [`binder_scopes`], [`variadic_list`]), the lattices of moves, loans,
//! interior origins, and owned values ([`move_lattice`], [`loan_lattice`],
//! [`register_loan_lattice`], [`interior_lattice`], [`value_set`]), where a
//! value dies, copies, and moves ([`destructor_rules`], [`pack_deaths`],
//! [`lifecycle_rules`], [`consumes`], [`construction`], [`storage_parts`]),
//! what a type or a struct is ([`type_facts`], [`struct_reads`],
//! [`aggregate_parts`]), and what inlining, instantiating, and folding a call
//! read ([`inline_cost`], [`splice`], [`instantiation`], [`parameter_rules`],
//! [`parameter_reads`], [`symbol_table`], [`call_order`], [`fold::rules`]).
//! [`display`] is what a type or an attribute reads as in source,
//! [`source_expr`] the syntax it reads back as, [`named_types`] the types a
//! rule names, [`library_names`] what it names of the bundled library's declarations,
//! [`mangling`] the symbols a type
//! names, and [`reflected_names`] the name
//! `reflect` answers; [`conformance`] is what a type's shape decides of its
//! traits. [`mlir`], [`llvm_intrinsic`], and [`ffi`] are the tables of the
//! raw ops, the LLVM intrinsics, and the C functions a library body may
//! call. [`layout`] is the native layout each type answers for,
//! [`materialize`] the bytes a constant holds at one, and [`bytecode`] how a
//! package holds a type or an attribute.
//! Those that classify a type ([`type_facts`], [`lifecycle_rules`],
//! [`storage_parts`], [`aggregate_parts`], [`effects`], [`kgen::utils`]), read a
//! struct's fields and deaths ([`struct_reads`], [`destructor_rules`],
//! [`consumes`], [`construction`]), bind a call's operands ([`call_bindings`],
//! [`call_contract`], [`callable_contract`], [`memory_rules`]), instantiate and
//! inline a call ([`instantiation`], [`splice`], [`inline_cost`],
//! [`symbol_table`]), or say which parameters a callee reads
//! ([`parameter_rules`], [`parameter_reads`]) are asked of a type handle.
//! The private `registration` holds the tables that register what implements an
//! interface, and `op_attributes` the reading and writing of one attribute of
//! an op.
//!
//! The crate never depends on LLVM, so the default build holds it: the VM
//! runs the elaborator's `kgen.func` ops.

pub mod aggregate_parts;
pub mod artifact;
pub mod binder_scopes;
pub mod bytecode;
pub mod call_bindings;
pub mod call_contract;
pub mod call_order;
pub mod callable_contract;
pub mod conformance;
pub mod construction;
pub mod consumes;
pub mod declaration;
pub mod declarations;
pub mod destructor_rules;
pub mod dialect_legality;
pub mod display;
pub mod effects;
pub mod export;
pub mod ffi;
pub mod fold;
pub mod header;
pub mod hlcf;
pub mod import;
pub mod index;
pub mod inline_cost;
pub mod instantiation;
pub mod interior_lattice;
pub mod interp;
pub mod inventory;
pub mod kgen;
pub mod layout;
pub mod library_names;
pub mod lifecycle_rules;
pub mod link;
pub mod lit;
pub mod llvm_intrinsic;
pub mod loan_lattice;
pub mod location;
pub mod lowering_detail;
pub mod materialize;
pub mod memory_rules;
pub mod mlir;
pub mod mojito;
pub mod move_lattice;
pub mod named_types;
pub mod pack_deaths;
pub mod pack_spreads;
pub mod package;
pub mod package_declarations;
pub mod parameter_reads;
pub mod parameter_rules;
pub mod place;
pub mod pop;
pub mod print;
pub mod read_only_memory;
pub mod reconcile_unrealized_casts;
pub mod reflected_names;
pub mod register_loan_lattice;
pub mod scalar_truth;
pub mod slots;
pub mod source_expr;
pub mod splice;
pub mod storage_parts;
pub mod struct_reads;
pub mod symbol_table;
pub mod transforms;
pub mod type_facts;
pub mod types;
pub mod value;
pub mod value_set;
pub mod variadic_list;

pub use pliron;
pub use rewriter::{
    PatternRewriter, named_register_bound, ops_after, rename_error_slots, replace_with_region,
};

pub mod attr_type_replacer;
mod attr_type_walker;
pub mod mangling;
mod op_attributes;
mod registration;
mod rewriter;
#[cfg(test)]
mod samples;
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
/// Forms with no upstream op. Each one is a gap the census in
/// `docs/notes/hlcf-dialect.md` lists.
pub const MOJITO: &str = "mojito";

/// Every dialect `register` adds, in registration order.
pub const DIALECTS: [&str; 7] = [HLCF, KGEN, LIT, POP, INDEX, INTERP, MOJITO];

/// A new Pliron context with every dialect in `DIALECTS` registered: the one
/// a compilation checks, emits, and elaborates its program in, as upstream's
/// tools make the `MLIRContext` they parse into.
///
/// # Panics
///
/// When a name in `DIALECTS` is no dialect name.
#[must_use]
pub fn registered_context() -> Context {
    let mut ctx = Context::new();
    register(&mut ctx).expect("each name in `DIALECTS` is a dialect name");
    ctx
}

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
