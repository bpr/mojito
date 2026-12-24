//! Calls through a `def(...)` bound: upstream reads the bound as a trait
//! whose one requirement is `__call__`, so `f(x)` on a bound value is the
//! requirement call `f.__call__(x)`, a [`MirInstr::MethodCall`] on a read
//! receiver. A generic `def[...](...)` bound's requirement is itself
//! generic: the call carries the bound's compile-time parameter
//! declarations and the arguments it applies, as a generic method's call
//! does. Where the bound closes, the call folds as a witness lookup does: a
//! struct's to the member its `def(...)` conformance records, and a
//! function's inflated type to its callee's direct call.

use super::{MirFunction, MirInstr, callable_bound_requirement};
use mojito_ir::call_contract::inflated_bound_contract;
use mojito_types::types::{FuncTy, Ty};
use std::collections::HashMap;
use std::hash::BuildHasher;

/// The bound's signature when `instruction` calls a `def(...)` bound's
/// `__call__` requirement on a receiver still a type parameter.
pub fn bound_call_contract<'t, S: BuildHasher>(
    instruction: &MirInstr,
    reg_types: &'t HashMap<u32, Ty, S>,
) -> Option<&'t FuncTy> {
    let MirInstr::MethodCall {
        recv,
        method,
        resolved: Some(target),
        ..
    } = instruction
    else {
        return None;
    };
    (method == "__call__")
        .then(|| callable_bound_requirement(reg_types.get(&recv.0)?, target))
        .flatten()
}

/// The signature a `def(...)` bound's `__call__` requirement call binds
/// on a function's inflated type
/// ([`mojito_ir::call_contract::inflated_bound_contract`]).
pub fn inflated_bound_call_contract(
    instruction: &MirInstr,
    function: &MirFunction,
    declarations: &super::MirDeclarations,
) -> Option<Ty> {
    let MirInstr::MethodCall {
        recv,
        method,
        resolved: Some(target),
        ..
    } = instruction
    else {
        return None;
    };
    inflated_bound_contract(
        function.reg_types.get(&recv.0)?,
        method,
        target,
        declarations,
    )
}
