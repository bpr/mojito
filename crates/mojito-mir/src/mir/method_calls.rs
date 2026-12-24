//! Resolved method calls as calls: upstream's call of a method the check
//! resolved is a `kgen.call` of the method's symbol, its receiver operand
//! 0.
//!
//! Lowering builds a method call as a `call.method` naming its member,
//! which the lowering-time rewrites (filling omitted arguments, naming
//! constructors) read; once they have run, each `call.method` whose
//! resolved symbol names a declared method that takes its receiver
//! ([`crate::mir::passes_receiver`]) becomes the `call` of that symbol. A
//! pass that resolves a call to a member later (the inliner's witness
//! fold, the rewrite of a removed argument's operator or subscript store)
//! calls it the same way.
//! What the `call.method` recorded beside its operands is the callee's
//! declaration's, as upstream's call reads its operands' conventions off
//! its callee's type: the receiver's convention, whether the call writes
//! through it (the receiver operand's own mutability where the method takes
//! `ref self`, an immutable reference where the check found the call does
//! not write), and a reference result, which the destination's type
//! holds. A result adapter, which copies the element out of the reference a
//! `__next__` returns, is that reference's read and copy after the call.
//!
//! A call through a trait bound becomes the `call.param` of its witness
//! ([`MirInstr::CallParam`]), as upstream's is a `kgen.call_param` of
//! `#kgen.get_witness`: the requirement the trait it was selected through
//! declares, looked up in the receiver type's conformance. A call of a
//! dispatch symbol no bound declares, a `def(...)` bound's `__call__`, and
//! an unresolved call stay `call.method`s.

use crate::mir::{MirBlock, MirInstr, instruction_regions_mut};

/// Rewrite every `call.param` of `block`, regions included, into the
/// `call.method` of its requirement ([`witness_method_call`]), for a pass
/// that folds each witness at an instance its receiver's type names.
pub fn witness_calls_as_method_calls(block: &mut MirBlock) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            witness_calls_as_method_calls(region);
        }
        if let Some(method_call) = witness_method_call(instruction) {
            **instruction = method_call;
        }
    }
}

/// The `call.method` a `call.param` is while its witness folds.
///
/// It is the call of the requirement's dispatch symbol, selected through
/// the witness's trait (`refined_bound`). A pass folding a witness to its
/// member names the member as the call's `resolved` and makes it the
/// member's `call`; `None` for any other
/// instruction, and for a destroy through `Deinitable`'s witness, which
/// [`crate::mir::fold_destroy_witnesses`] folds.
#[must_use]
fn witness_method_call(instruction: &MirInstr) -> Option<MirInstr> {
    let MirInstr::CallParam {
        dest,
        callee,
        recv: Some(recv),
        raises,
        reference_result,
        result_adapter,
        args,
        recv_writes,
        receiver_convention,
        capture_accesses,
        param_arg_regs,
        param_decls,
        instantiated_args,
        spread,
    } = instruction
    else {
        return None;
    };
    if crate::mir::is_destroy_witness(callee) {
        return None;
    }
    Some(MirInstr::MethodCall {
        dest: *dest,
        recv: *recv,
        method: callee.method().to_string(),
        resolved: Some(callee.requirement.clone()),
        raises: raises.clone(),
        reference_result: reference_result.clone(),
        result_adapter: result_adapter.clone(),
        args: args.clone(),
        recv_writes: *recv_writes,
        receiver_convention: *receiver_convention,
        capture_accesses: capture_accesses.clone(),
        param_arg_regs: param_arg_regs.clone(),
        param_decls: param_decls.clone(),
        instantiated_args: instantiated_args.clone(),
        spread: *spread,
        refined_bound: Some(crate::mir::MirRefinedBound::boxed(vec![
            callee.trait_name.clone(),
        ])),
    })
}
