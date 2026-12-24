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
use mojito_ir::instantiation::peel_refs;
use mojito_symbol::symbol::is_callable_contract_dispatch;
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
/// on a function's inflated type: the type's [`INFLATED_CALLEE`] signature,
/// as its declaration records it, at the receiver's application.
///
/// Upstream's `#__CALL__#` is the inflated type's `__call__` witness, so
/// the requirement call binds its callee's signature. The arguments of a
/// callee nested in another body lead with the binders in scope where it
/// is declared ([`super::nested_application_scope`]), which the signature
/// names by identity and the application replaces. `None` for any other
/// call, or a receiver whose signature the application does not close.
///
/// [`INFLATED_CALLEE`]: mojito_symbol::symbol::INFLATED_CALLEE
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
    if method != "__call__" || !is_callable_contract_dispatch(target) {
        return None;
    }
    let receiver = peel_refs(function.reg_types.get(&recv.0)?);
    let callee = mojito_symbol::symbol::inflated_callee(receiver)?;
    let (name, _) = receiver.kind().as_non_pointer_struct()?;
    let mojito_types::types::ParamDecl::Value { ty: signature, .. } =
        declarations.structure(name)?.param_decls.first()?
    else {
        return None;
    };
    let scope = super::nested_application_scope(
        &callee.symbol,
        |name| declarations.function(name),
        |name| declarations.structure(name),
        |name| declarations.trait_declaration(name),
    );
    let arguments = callee.arguments.get(..scope.len())?;
    mojito_types::types::struct_instance_types(&scope, arguments, std::slice::from_ref(signature))?
        .pop()
}
