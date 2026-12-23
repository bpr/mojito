//! The values an op holds, below both MIR and the dialects: registers,
//! constants, and a call's compile-time arguments and contracts
//! ([`value`]), places, use modes, loans, and labels ([`place`]), source
//! locations ([`location`]), and the core ops' effects ([`effects`]).
//!
//! Beside them sit the ownership rules MIR's lifetime passes and the
//! dialects' `check-lifetimes` and `lower-lit` both read: the slots a
//! lowering names by convention ([`slots`]), the parameters a call binds
//! ([`call_contract`]) and what it binds its written arguments against
//! and where each goes ([`call_shape`]), what each argument it leaves out
//! takes ([`call_defaults`]), the contract a call of a generic callable
//! value binds ([`callable_contract`]), the lattices of moves, loans, interior origins,
//! and owned values ([`move_lattice`], [`loan_lattice`],
//! [`register_loan_lattice`], [`interior_lattice`], [`value_set`]), the
//! loans an origin a type names keeps live ([`origin_loans`]),
//! destructor insertion's rules ([`destructor_rules`], [`pack_deaths`]),
//! copy and move insertion's ([`lifecycle_rules`]), and a consuming
//! load's lowering ([`consumes`]). The passes on both read here too what
//! an initializer witness call constructs ([`construction`]) and which
//! compile-time parameters a value or a type reads ([`parameter_reads`]).
//!
//! A body's nested declarations, their captures, and the registry a body
//! resolves a closure through ([`closures`]) are analyzed here, since
//! both MIR's lowering and the emitter read them, and so are the move of
//! a closure storage's enclosing binders to its own ([`storage_binders`]),
//! which each applies to what it built under the storage, and what its
//! local `comptime` bindings denote and the functions lifted for its
//! compile-time expressions ([`comptime_thunks`]).
//!
//! A program's declarations are built here too, from its checked program
//! before any body is lowered ([`declare`]), since both MIR's lowering and
//! the emitter read them.
//!
//! MIR's instructions and the dialects' ops hold the same values and read
//! the same rules, so neither crate needs the other to name one.
//! `mojito_mir::mir` re-exports each at its historical path.

pub mod aggregate_parts;
pub mod binders;
pub mod call_bindings;
pub mod call_contract;
pub mod call_defaults;
pub mod call_order;
pub mod call_shape;
pub mod callable_contract;
pub mod closures;
pub mod collectors;
pub mod comptime_thunks;
pub mod construction;
pub mod consumes;
pub mod declare;
pub mod destructor_rules;
pub mod effects;
pub mod fold;
pub mod inline_cost;
pub mod instantiation;
pub mod interior_lattice;
pub mod lifecycle_rules;
pub mod loan_lattice;
pub mod location;
pub mod memory_rules;
pub mod move_lattice;
pub mod origin_loans;
pub mod pack_deaths;
pub mod pack_spreads;
pub mod parameter_reads;
pub mod parameter_rules;
pub mod place;
pub mod read_only_memory;
pub mod register_loan_lattice;
pub mod scalar_truth;
pub mod slots;
pub mod splice;
pub mod storage_binders;
pub mod struct_reads;
pub mod symbol_table;
pub mod type_facts;
pub mod value;
pub mod value_set;

pub use location::{
    InlinedAt, MirLoc, PARAMETER_CONTEXT_FILE, SourcePoint, SpanTable, UNKNOWN_LOCATION_FILE,
    inline_frames, unknown_source_location,
};
pub use place::{
    LoopLabel, MirCaptureAccess, MirClosureCapture, MirInteriorOrigin, MirLoan, MirPlace,
    OwnedStep, Proj, StoredHandle, TryLabel, UseMode, consumed_place_handle, mir_place_handle_ty,
    place_holds_reference, place_value_ty, stored_handle,
};
pub use value::{
    Const, ErrorSlot, FuncRef, MirIntrinsicSubscript, MirParamArg, MirRefinedBound,
    MirResultAdapter, MirWitness, Raises, Reg, witness_arguments,
};
