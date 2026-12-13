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
//! A call through a trait bound, of a dispatch symbol no generator
//! defines, a `def(...)` bound's `__call__`, and an unresolved call stay
//! `call.method`s.

use crate::mir::{
    FuncRef, MirBlock, MirDeclarations, MirFunction, MirInstr, Reg, instruction_regions_mut,
    passes_receiver,
};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};

/// Rewrite every `call.method` of `function`, regions included, that
/// resolves to a declared method taking its receiver into the `call` of
/// that method, its receiver operand 0.
pub fn call_resolved_methods(function: &mut MirFunction, declarations: &MirDeclarations) {
    let mut body = std::mem::take(&mut function.body);
    rewrite_block(&mut body, function, declarations);
    function.body = body;
}

/// The method a `call.method` names that [`call_resolved_methods`] calls
/// directly: its resolved symbol, when that names a declared method taking
/// its receiver and the call is not a `def(...)` bound's `__call__`.
#[must_use]
pub fn directly_called_method<'d>(
    function: &MirFunction,
    instruction: &MirInstr,
    declarations: &'d MirDeclarations,
) -> Option<&'d crate::mir::MirFunctionDeclaration> {
    let MirInstr::MethodCall {
        resolved: Some(callee),
        ..
    } = instruction
    else {
        return None;
    };
    if mojito_symbol::symbol::is_trait_dispatch_symbol(callee)
        || crate::mir::bound_call_contract(instruction, &function.reg_types).is_some()
    {
        return None;
    }
    declarations
        .function(callee)
        .filter(|declaration| passes_receiver(declaration))
}

/// Rewrite the method calls of `block` and its regions. A call's postlude
/// follows it, or, when it raises, the error region that follows it and
/// decides whether its result is defined.
fn rewrite_block(block: &mut MirBlock, function: &mut MirFunction, declarations: &MirDeclarations) {
    let mut instrs = Vec::with_capacity(block.instrs.len());
    let mut deferred = Vec::new();
    for mut instruction in std::mem::take(&mut block.instrs) {
        for region in instruction_regions_mut(&mut instruction) {
            rewrite_block(region, function, declarations);
        }
        let postlude = directly_called_method(function, &instruction, declarations)
            .map_or_default(|declaration| as_call(function, &mut instruction, declaration));
        let raises = instruction.raise_edge().is_some();
        instrs.push(instruction);
        instrs.append(&mut deferred);
        if raises {
            deferred = postlude;
        } else {
            instrs.extend(postlude);
        }
    }
    instrs.append(&mut deferred);
    block.instrs = instrs;
}

/// Rewrite `instruction`, a resolved `call.method`, into the `call` of its
/// method, so `declaration`, returning the instructions that follow it: a
/// result adapter's read and copy of the reference the method returns.
fn as_call(
    function: &mut MirFunction,
    instruction: &mut MirInstr,
    declaration: &crate::mir::MirFunctionDeclaration,
) -> Vec<MirInstr> {
    let MirInstr::MethodCall {
        dest,
        recv,
        resolved: Some(callee),
        raises,
        result_adapter,
        args,
        capture_accesses,
        param_arg_regs,
        instantiated_args,
        spread,
        recv_writes,
        ..
    } = instruction
    else {
        return Vec::new();
    };
    if !*recv_writes && declaration.receiver_convention == Some(mojito_ast::ast::ArgConvention::Ref)
    {
        lend_immutably(function, *recv);
    }
    let (result, postlude) = result_adapter
        .take()
        .filter(|_| declaration.returns_reference)
        .and_then(|adapter| read_reference_result(function, *dest, adapter.constructor))
        .unwrap_or((*dest, Vec::new()));
    *instruction = MirInstr::Call {
        dest: result,
        func: FuncRef(SymbolRef::new(callee.as_str())),
        raises: raises.take(),
        args: std::iter::once(*recv).chain(args.drain(..)).collect(),
        capture_accesses: std::mem::take(capture_accesses),
        param_arg_regs: std::mem::take(param_arg_regs),
        receiver: None,
        instantiated_args: std::mem::take(instantiated_args),
        spread: spread.map(|position| position + 1),
    };
    postlude
}

/// Type the reference `receiver`, which a call of a `ref self` method that
/// does not write through its receiver passes, as an immutable one, as
/// upstream's call of such a method on a place reached through an
/// immutable reference passes a `!lit.ref` that is not `mut`: the
/// reference is the only record of the access the call makes.
fn lend_immutably(function: &mut MirFunction, receiver: Reg) {
    if let Some(ty) = function.reg_types.get_mut(&receiver.0)
        && let TyKind::Ref(reference) = ty.kind()
        && reference.mutability == mojito_types::origin::Mutability::Mutable
    {
        let mut reference = reference.clone();
        reference.mutability = mojito_types::origin::Mutability::Immutable;
        *ty = Ty::new(TyKind::Ref(reference));
    }
}

/// A fresh reference to `dest`'s value for a call to return, and its read
/// and copy into `dest`: a method's reference result read in a value
/// context, as lowering reads one, its copy naming `constructor`. The read
/// is a `ref.read`, a `pop.load` in a body `lower-lit` lowered. `None`
/// where `dest` has no type.
fn read_reference_result(
    function: &mut MirFunction,
    dest: Reg,
    constructor: Option<SymbolRef>,
) -> Option<(Reg, Vec<MirInstr>)> {
    let value_ty = function.reg_types.get(&dest.0).cloned()?;
    let span = function.spans.0.get(&dest.0).cloned();
    let mut fresh = |ty: Ty| {
        let register = Reg(function.n_regs);
        function.n_regs += 1;
        function.reg_types.insert(register.0, ty);
        if let Some(span) = span.clone() {
            function.spans.0.insert(register.0, span);
        }
        register
    };
    let reference = fresh(Ty::new(TyKind::Ref(mojito_types::origin::RefTy {
        referent: value_ty.clone(),
        origin: mojito_types::origin::Origin::Untracked { mutable: false },
        mutability: mojito_types::origin::Mutability::Immutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    })));
    let read = fresh(value_ty);
    Some((
        reference,
        vec![
            if function.is_lowered() {
                MirInstr::PopLoad {
                    dest: read,
                    pointer: reference,
                }
            } else {
                MirInstr::ReadRef {
                    dest: read,
                    reference,
                }
            },
            MirInstr::CopyValue {
                dest,
                value: read,
                constructor,
            },
        ],
    ))
}
