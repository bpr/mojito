//! The values an op holds, below both MIR and the dialects: registers,
//! constants, and a call's compile-time arguments and contracts
//! ([`value`]), places, use modes, loans, and labels ([`place`]), source
//! locations ([`location`]), and the core ops' effects ([`effects`]).
//!
//! MIR's instructions and the dialects' ops hold the same values, so
//! neither crate needs the other to name one. `mojito_mir::mir`
//! re-exports each at its historical path.

pub mod effects;
pub mod location;
pub mod place;
pub mod value;

pub use location::{
    InlinedAt, MirLoc, PARAMETER_CONTEXT_FILE, SourcePoint, SpanTable, UNKNOWN_LOCATION_FILE,
    inline_frames, unknown_source_location,
};
pub use place::{
    LoopLabel, MirCaptureAccess, MirClosureCapture, MirInteriorOrigin, MirLoan, MirPlace,
    OwnedStep, Proj, TryLabel, UseMode,
};
pub use value::{
    Const, ErrorSlot, FuncRef, MirIntrinsicSubscript, MirParamArg, MirRefinedBound,
    MirResultAdapter, MirWitness, Raises, Reg, witness_arguments,
};
