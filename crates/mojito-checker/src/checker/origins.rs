//! Origin and reference-handle machinery for the checker: origin-place
//! derivation, interior/aggregate-origin tracking and invalidation, reference
//! parameter handles, capture-origin collection, per-call origin solving, and
//! origin-signature lowering. Extracted from `checker.rs`; see `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

mod accesses;
mod actuals;
mod binders;
mod construct;
mod exclusivity;
mod interior;
mod ref_params;
mod references;
mod result_alias;
mod sig;
mod solve;
mod subst;
mod transfer;

pub(in crate::checker) use accesses::{AccessSignature, bind_access_contract};
pub(in crate::checker) use actuals::mentions_origin_param;
pub(in crate::checker) use binders::origin_construction;
pub(in crate::checker) use construct::{
    CallValues, CalleeBinders, ConstructorOriginBindings, StructApplication,
    bracket_mutable_binders, declared_origin_binders, is_immutable_cast_of, names_origin_binder,
    names_origin_binder_in, uninferred_origin_parameter,
};
pub(in crate::checker) use exclusivity::{
    CollectedArguments, CollectedElements, ExclusivityCallee, ExclusivityReceiver,
};
pub(in crate::checker) use interior::validate_origin_signature;
pub(in crate::checker) use references::{
    CallReferences, CalleeArgument, OriginOperand, bind_reference_operands, infer_bare_references,
};
pub(in crate::checker) use result_alias::ResultSlot;
pub(in crate::checker) use sig::*;
pub(in crate::checker) use solve::{CallArguments, CallOrigins, CalleeReceiver};
pub(in crate::checker) use subst::*;
