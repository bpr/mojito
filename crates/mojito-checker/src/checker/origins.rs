//! Origin and reference-handle machinery for the checker: origin-place
//! derivation, interior/aggregate-origin tracking and invalidation, reference
//! parameter handles, capture-origin collection, per-call origin solving, and
//! origin-signature lowering. Extracted from `checker.rs`; see `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

/// One call's `ref` contracts: per argument slot, the result's, and which
/// of the callee's origin binders the call binds from its arguments.
pub(in crate::checker) type CallRefContracts<'a> = (
    &'a [Option<mojito_types::origin::RefSig>],
    Option<&'a mojito_types::origin::RefSig>,
    &'a dyn Fn(mojito_types::origin::OriginParamId) -> bool,
);

type SolvedCallOrigins = (
    Vec<Option<ArgConvention>>,
    Option<mojito_types::origin::RefTy>,
    HashMap<usize, bool>,
);

mod accesses;
mod actuals;
mod binders;
mod construct;
mod contracts;
mod exclusivity;
mod interior;
mod ref_params;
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
pub(in crate::checker) use contracts::{
    CallableContracts, bind_reference_operands, infer_bare_references,
};
pub(in crate::checker) use exclusivity::{
    CollectedArguments, CollectedElements, ExclusivityCallee, ExclusivityReceiver, RefContracts,
};
pub(in crate::checker) use interior::validate_origin_signature;
pub(in crate::checker) use result_alias::ResultSlot;
pub(in crate::checker) use sig::*;
pub(in crate::checker) use solve::{CalleeArguments, CalleeReceiver};
pub(in crate::checker) use subst::*;
