//! Method-call type inference: `infer_method_call` dispatch by receiver
//! family, signature resolution and overload scoring, call-boundary
//! snapshots/adjustments, receiver and argument effects, the checked call
//! contract, static- and pointer-method inference, struct dunder resolution,
//! and List/Tuple method inference. See `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

mod atomic_ops;
mod builtin_types;
mod call_contract;
mod intrinsic_receivers;
mod llvm_intrinsic;
mod mc_infer;
pub(super) mod mlir_op;
mod pointer_ops;
mod pop_array_ops;
mod pop_ops;
mod receiver_effects;
mod resolution;
mod selection;
mod statics;
mod type_receivers;

use call_contract::SelectedMethodCall;
pub(in crate::checker) use call_contract::{BoundCall, call_of_its_own};
pub(super) use pop_ops::mlir_attribute;
pub(in crate::checker) use selection::call_value_adjustments;

/// One value-receiver method call as the receiver families see it: the call
/// expression's span, the receiver and its inferred type, and the arguments.
#[derive(Clone, Copy)]
struct MethodCallSite<'a> {
    span: &'a SourceSpan,
    object: &'a Expr,
    method: &'a str,
    call: MethodCallArguments<'a>,
    obj_ty: AstType,
}

/// A receiver family's answer: the selected signature, `None` when the
/// receiver declares no method of that name, or why selection failed.
type MethodSelection = Result<Option<MethodCallResolution>, OverloadSelect>;
