//! The values an op holds, below both MIR and the dialects: registers,
//! constants, and a call's compile-time arguments and contracts
//! ([`value`]), places, use modes, loans, and labels ([`place`]), source
//! locations ([`location`]), and the core ops' effects ([`effects`]).
//!
//! Beside them sit the ownership rules MIR's lifetime passes and the
//! dialects' `check-lifetimes` and `lower-lit` both read: the slots a
//! lowering names by convention ([`slots`]), the parameters a call binds
//! ([`call_contract`]), the lattices of moves, loans, interior origins,
//! and owned values ([`move_lattice`], [`loan_lattice`],
//! [`register_loan_lattice`], [`interior_lattice`], [`value_set`]),
//! destructor insertion's rules ([`destructor_rules`], [`pack_deaths`]),
//! copy and move insertion's ([`lifecycle_rules`]), and a consuming
//! load's lowering ([`consumes`]).
//!
//! MIR's instructions and the dialects' ops hold the same values and read
//! the same rules, so neither crate needs the other to name one.
//! `mojito_mir::mir` re-exports each at its historical path.

pub mod call_contract;
pub mod consumes;
pub mod destructor_rules;
pub mod effects;
pub mod interior_lattice;
pub mod lifecycle_rules;
pub mod loan_lattice;
pub mod location;
pub mod move_lattice;
pub mod pack_deaths;
pub mod place;
pub mod register_loan_lattice;
pub mod slots;
pub mod value;
pub mod value_set;

pub use location::{
    InlinedAt, MirLoc, PARAMETER_CONTEXT_FILE, SourcePoint, SpanTable, UNKNOWN_LOCATION_FILE,
    inline_frames, unknown_source_location,
};
pub use place::{
    LoopLabel, MirCaptureAccess, MirClosureCapture, MirInteriorOrigin, MirLoan, MirPlace,
    OwnedStep, Proj, TryLabel, UseMode, consumed_place_handle, mir_place_handle_ty,
    place_holds_reference, place_value_ty,
};
pub use value::{
    Const, ErrorSlot, FuncRef, MirIntrinsicSubscript, MirParamArg, MirRefinedBound,
    MirResultAdapter, MirWitness, Raises, Reg, witness_arguments,
};
