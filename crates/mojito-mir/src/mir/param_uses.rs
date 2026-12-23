//! Parameter uses: which of a generic function's compile-time parameters,
//! its own and, for a method, its struct's, its body and signature read,
//! the analysis upstream's `RemoveUnusedParams` runs before it drops a
//! parameter from a generator.
//!
//! MIR names a binder by its identity wherever it refers to one: a type
//! parameter, a dependent type, a parameter expression, a call's parameter
//! arguments. So the walk is structural, after MLIR's walk over every
//! attribute and type an operation holds: it visits the value's serialized
//! form, and a `(owner, slot)` pair spelling one of the function's binders
//! is a read of it. A pair that only happens to spell one counts too, which
//! keeps a parameter and never drops one. A method's struct spelled with
//! no arguments is its `Self` (a receiver, `out self`, a `Self` result),
//! which reads the struct's parameters as the struct spelled with them
//! does.
//!
//! Upstream's walk runs over the structural types `LowerLIT` left, so a
//! struct type in a signature, a slot, a register, or a place reads only
//! the arguments its lowered layout reads ([`StructReads`]). A struct type
//! is read whole where upstream's IR keeps it nominal: a type value (a
//! call's parameter arguments, a compile-time constant or condition), and
//! the lifecycle member a copy, a move, or a drop runs: upstream's
//! destructor and copy/move insertion leaves a call of it, so a declared
//! member reads the value's arguments at the struct parameters it kept,
//! when its removals are at hand, and all of them otherwise, while a
//! synthesized one reads what its fields' members read. A call of a member of the struct (a method call, a
//! subscript, a resolved operator, an iteration step) passes the member's
//! parameters as values, so it reads the receiver's arguments at the
//! struct parameters the member kept, when the member's removals are at
//! hand; otherwise, and for an undeclared callee that may run a member (a
//! constructor, a builtin such as `len`), every type the instruction names
//! is read whole (of a method call's place, only the type it designates,
//! the root and projections addressing it reading their layout).
//!
//! Two further reads are not identities: a callable value parameter's or
//! a pack's runtime reads go through the slot its name binds, and a body nested in the function
//! (named `f$…`) reads the binders of its enclosing scope its own analysis
//! kept, as upstream's `RemoveUnusedParams` reads a lifted closure's
//! generator after removing its unused parameters. A body lifted from the
//! function (named `$comptime$f$…`, `$default$f$…`) reads the binders it
//! declares that its own analysis kept, as upstream's lifted function is an
//! ordinary generator, and an application of it reads nothing in its
//! arguments for the binders it removed, as upstream rewrote the
//! application without them. A nested or lifted body whose analysis is not
//! at hand reads every parameter. A body nested in a `comptime for` is a
//! generator over the loop's binder as well, which it removes when it
//! never reads it. A nested body declared beside the function, in a
//! declaration enclosing it, reads the binders of its scope its own
//! analysis kept, and all of them when that is not at hand.

use crate::mir::has_no_destructor;
use crate::mir::verify::{
    instruction_operand_regs, instruction_places_mut, instruction_result_regs,
};
use crate::mir::{
    ErrorSlot, MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr, MirPlace,
    MirSubscriptArg, MirTerm, Reg, UseMode, destroyed_structs, function_register_reads,
    instruction_regions, instruction_regions_mut, instruction_slots, instruction_subscript_call,
    loop_breaks_mut, receiver_value_ty, retire_unnamed_registers, supplied_parameter_arguments,
};
use mojito_hir::hir::VarId;
use mojito_ir::parameter_reads::{ParameterReads, drop_arguments, drop_receiver_arguments};
use mojito_ir::parameter_rules::{Removals, UnreadParameters, is_view_cast};
use mojito_ir::struct_reads::StructReads;
use mojito_types::param_expr::ParamId;
use mojito_types::types::{ParamDecl, Ty};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The parameters upstream's `RemoveUnusedParams` removes from `name`, so
/// declared.
///
/// For a top-level function they are its own compile-time parameters and,
/// for a method, its struct's, as upstream's method generator lists them
/// before its own; for a nested one the parameters of the declarations it is
/// nested in, the binders of the `comptime for` regions each is declared
/// in, and the struct's when the outermost is a method, beside its own, as
/// upstream's lifted closure inherits them; for a lifted one (`$comptime$f$…`,
/// `$default$f$…`) every binder it declares; each that nothing in its body
/// `function` or its declaration's signature reads, sorted by owner and
/// slot. A nested body `function` names reads the candidates its own
/// removals `nested` keep, and a lifted body the binders it declares that
/// they keep; one `nested` does not answer reads them all.
///
/// A runtime default is not a read, since every call omitting it evaluates
/// it at the call ([`crate::mir::fill_omitted_arguments`]), as upstream's
/// callee names none. `__toplevel__` has no candidates. A callable value
/// parameter is a candidate like any other: a call through it reads it, and
/// the elaborator binds no runtime closure or environment for one it
/// removed.
///
/// A call of a member whose removals `callees` answers reads only the
/// receiver's arguments at the struct parameters that member kept, as a
/// drop, copy, or move running a declared lifecycle member it answers reads
/// only the value's arguments at the parameters that member kept.
///
/// The signature read is `declaration`'s, as the generator with its unused
/// arguments removed declares it ([`crate::mir::without_removed_arguments`]).
pub fn unread_parameters_of<'a>(
    name: &str,
    function: &MirFunction,
    declaration: &MirFunctionDeclaration,
    declarations: &MirDeclarations,
    nested: &Removals<'a>,
    callees: &Removals<'a>,
) -> UnreadParameters {
    let structs = StructReads::with_members(declarations, callees);
    let Some(mut reads) =
        ParameterReads::new(name, declaration, declarations, &structs, nested, callees)
    else {
        return UnreadParameters::default();
    };
    let mut body = BodyReads {
        reads: &mut reads,
        function,
        declarations,
    };
    body.body();
    body.nominal_reads();
    let read_by_slot = slot_reads(function, &reads);
    reads.finish(&read_by_slot)
}

/// `function`, the body of `name`, with every call dropping the arguments of the callee's
/// removed parameters, `removed(callee)`; `None` when no call drops one.
///
/// It is the body upstream's `RemoveUnusedParams` reads once it has
/// rewritten each call of a callee it processed before. Returns the view and the callees whose calls dropped an argument. The
/// view drops each such argument's register and expression, its entry in
/// the call's `instantiated_args` (when they align with the callee's
/// declarations), and then the instructions that only computed a dropped
/// argument: an unread copy of a slot whose type has no destructor, a
/// built-in operator that cannot trap or that only fed dropped arguments,
/// and anything trivially dead. A removed parameter that the default of a kept parameter the call
/// omits reads keeps its argument, which that default takes its value from.
pub fn without_removed_forwards<'a>(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
) -> Option<(MirFunction, Vec<String>)> {
    removed_forwards_view(name, function, declarations, removed)
}

/// Erase from `function` every instruction that only computes a value
/// nothing reads and that may go without a trace: one
/// [`MirInstr::would_be_trivially_dead`] allows, a copy of a slot whose
/// type has no destructor or of a `callables` slot, a `value.copy` that is
/// the identity ([`MirDeclarations::copy_is_identity`]), as `mem-2-reg`
/// leaves a promoted slot's read, or a built-in operator over such
/// operands, a division included: a possible trap is no memory effect, as
/// [`MirInstr::would_be_trivially_dead`] holds. Repeats until nothing
/// changes, drops the erased registers' types, and returns them.
///
/// A move of a parameter slot whose drop runs no code
/// ([`MirDeclarations::drop_runs_no_code`]) goes when every read of it
/// was a dropped argument's: the argument it handed a call is no longer
/// passed, and nothing is left to destroy. A copy of any other slot stays,
/// since the copy is a call of its own. A slot only stored to goes too,
/// and so does an allocation only stored to, with its stores
/// ([`erase_store_only_allocations`]), but in a `module_scope` body, whose
/// slots are the module's bindings.
pub fn erase_forward_chains(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    callables: &HashSet<VarId>,
    original: &[u32],
    module_scope: bool,
) -> HashSet<u32> {
    let mut erased = HashSet::new();
    let mut forwarded: Vec<u32> = original
        .iter()
        .zip(function_register_reads(function))
        .map(|(before, after)| before.saturating_sub(after))
        .collect();
    loop {
        let reads = function_register_reads(function);
        let before = erased.len();
        let MirFunction {
            body: blocks,
            var_tys,
            reg_types,
            n_params,
            ..
        } = &mut *function;
        let trivial = |reg: &crate::mir::Reg| reg_types.get(&reg.0).is_some_and(has_no_destructor);
        let mut pruned = Vec::new();
        erase_unread(
            blocks,
            &mut |instruction| {
                let mut results = Vec::new();
                instruction_result_regs(instruction, &mut results);
                let forward_only = results.iter().all(|reg| {
                    let index = reg.0 as usize;
                    original.get(index).is_some_and(|reads| *reads > 0)
                        && forwarded.get(index) == original.get(index)
                });
                let erasable = match instruction {
                    MirInstr::UseVar { var, mode, .. } => {
                        callables.contains(var)
                            || var_tys.get(var).is_some_and(has_no_destructor)
                            || (forward_only
                                && matches!(mode, UseMode::Forward | UseMode::Move)
                                && (*var as usize) < *n_params
                                && var_tys
                                    .get(var)
                                    .is_some_and(|ty| declarations.drop_runs_no_code(ty)))
                    }
                    MirInstr::CopyValue { value, .. } => reg_types
                        .get(&value.0)
                        .is_some_and(|ty| declarations.copy_is_identity(ty)),
                    MirInstr::UnOp {
                        a, raises: None, ..
                    } => trivial(a),
                    MirInstr::BinOp {
                        a,
                        b,
                        resolved: None,
                        raises: None,
                        ..
                    } => trivial(a) && trivial(b),
                    _ => instruction.would_be_trivially_dead(reg_types),
                };
                if erasable && forward_only {
                    let mut operands = Vec::new();
                    instruction_operand_regs(instruction, &mut operands);
                    for reg in operands {
                        if let Some(count) = forwarded.get_mut(reg.0 as usize) {
                            *count += 1;
                        }
                    }
                }
                erasable
            },
            &reads,
            &mut erased,
            &mut pruned,
        );
        for (result, values) in pruned {
            let index = result.0 as usize;
            let forward_only = original.get(index).is_some_and(|reads| *reads > 0)
                && forwarded.get(index) == original.get(index);
            if forward_only {
                for value in values {
                    if let Some(count) = forwarded.get_mut(value.0 as usize) {
                        *count += 1;
                    }
                }
            }
        }
        // A module initializer's slots are the module's bindings, which
        // stay observable after it returns.
        if erased.len() == before
            && (module_scope
                || !(erase_store_only_slots(function, declarations)
                    | erase_store_only_allocations(function, &mut erased)))
        {
            break;
        }
    }
    function.reg_types.retain(|reg, _| !erased.contains(reg));
    retire_unnamed_storage(function);
    erased
}

/// Erase the mentions of each typed local slot of `function` nothing reads:
/// every mention of it a whole store (`var.store`), a declaration, or a drop
/// or consumption of a type whose drop runs no code ([`slot_marker`]), as
/// upstream erases an allocation that is only stored to. The stored
/// registers become unread, and [`retire_unnamed_storage`] retires the
/// slot. The function's error slot is read by its `error_return` exits,
/// which hand the stored error to the caller. Returns whether any slot had
/// a mention.
fn erase_store_only_slots(function: &mut MirFunction, declarations: &MirDeclarations) -> bool {
    fn census(block: &MirBlock, read: &mut HashSet<VarId>) {
        for instruction in &block.instrs {
            match &**instruction {
                MirInstr::DefVar { .. }
                | MirInstr::DeclareVar { .. }
                | MirInstr::DropVar { .. }
                | MirInstr::ConsumeVar { .. } => {}
                MirInstr::DropPlace { place, .. } if place.through.is_none() => {}
                _ => read.extend(instruction_slots(instruction)),
            }
            for region in instruction_regions(instruction) {
                census(region, read);
            }
        }
    }
    fn erase(block: &mut MirBlock, dead: &HashSet<VarId>) {
        block
            .instrs
            .retain(|instruction| slot_marker(instruction).is_none_or(|var| !dead.contains(&var)));
        for instruction in &mut block.instrs {
            for region in instruction_regions_mut(instruction) {
                erase(region, dead);
            }
        }
    }
    let mut read: HashSet<VarId> = function
        .error_slot
        .and_then(ErrorSlot::var)
        .into_iter()
        .collect();
    census(&function.body, &mut read);
    let dead: HashSet<VarId> = (function.n_params..function.var_names.len())
        .filter_map(|slot| VarId::try_from(slot).ok())
        .filter(|slot| {
            !read.contains(slot)
                && function
                    .var_tys
                    .get(slot)
                    .is_some_and(|ty| declarations.drop_runs_no_code(ty))
        })
        .collect();
    let mut marked = false;
    for_each_slot_marker(&function.body, &mut |var| marked |= dead.contains(&var));
    if !marked {
        return false;
    }
    erase(&mut function.body, &dead);
    true
}

/// Erase from the lowered body `function` each allocation that only
/// `pop.store`s write through, with those stores and its lifetime markers,
/// as `mem-2-reg` erases an allocation only stored to, adding its register to `erased`. A destroy
/// of its value reads its address, so only one whose value nothing
/// destroys goes; the function's error allocation stays, which its
/// `error_return` exits read. Returns whether any went.
fn erase_store_only_allocations(function: &mut MirFunction, erased: &mut HashSet<u32>) -> bool {
    fn census(
        block: &MirBlock,
        allocations: &mut BTreeSet<u32>,
        read: &mut HashSet<u32>,
        operands: &mut Vec<crate::mir::Reg>,
    ) {
        for instruction in &block.instrs {
            operands.clear();
            match &**instruction {
                MirInstr::StackAllocation { dest, .. } => {
                    allocations.insert(dest.0);
                }
                MirInstr::PopStore { value, .. } => operands.push(*value),
                MirInstr::StackAllocLifetimeStart { .. }
                | MirInstr::StackAllocLifetimeEnd { .. } => {}
                _ => instruction_operand_regs(instruction, operands),
            }
            read.extend(operands.iter().map(|reg| reg.0));
            for region in instruction_regions(instruction) {
                census(region, allocations, read, operands);
            }
        }
        read.extend(
            crate::mir::terminator_regs(&block.term)
                .into_iter()
                .map(|reg| reg.0),
        );
    }
    fn erase(block: &mut MirBlock, dead: &BTreeSet<u32>) {
        crate::mir::erase_lifetime_markers(block, &|value| dead.contains(&value.0));
        block.instrs.retain(|instruction| match &**instruction {
            MirInstr::StackAllocation { dest, .. } => !dead.contains(&dest.0),
            MirInstr::PopStore { pointer, .. } => !dead.contains(&pointer.0),
            _ => true,
        });
        for instruction in &mut block.instrs {
            for region in instruction_regions_mut(instruction) {
                erase(region, dead);
            }
        }
    }
    let mut allocations = BTreeSet::new();
    let mut read: HashSet<u32> = function
        .error_slot
        .and_then(ErrorSlot::address)
        .map(|reg| reg.0)
        .into_iter()
        .collect();
    census(&function.body, &mut allocations, &mut read, &mut Vec::new());
    allocations.retain(|allocation| !read.contains(allocation));
    if allocations.is_empty() {
        return false;
    }
    erase(&mut function.body, &allocations);
    erased.extend(allocations);
    true
}

/// Call `visit` with the slot of every store, declaration, drop, and
/// consumption in `block` and their regions ([`slot_marker`]).
fn for_each_slot_marker(block: &MirBlock, visit: &mut dyn FnMut(VarId)) {
    for instruction in &block.instrs {
        if let Some(var) = slot_marker(instruction) {
            visit(var);
        }
        for region in instruction_regions(instruction) {
            for_each_slot_marker(region, visit);
        }
    }
}

/// The slots `block` and their regions name, a `try`'s error slot
/// included.
fn named_slots(block: &MirBlock, named: &mut HashSet<VarId>) {
    for instruction in &block.instrs {
        named.extend(instruction_slots(instruction));
        for region in instruction_regions(instruction) {
            named_slots(region, named);
        }
    }
}

/// The type of the receiver a call of a struct member runs on.
///
/// That is the value a method call's receiver operand passes (the
/// referent of a reference), a witness call's type value, a resolved
/// operator's left operand, or a subscript's object; `None` for any other
/// instruction.
pub fn member_receiver_ty<'f>(
    function: &'f MirFunction,
    instruction: &'f MirInstr,
) -> Option<&'f Ty> {
    let register = match instruction {
        MirInstr::CallParam { callee, .. } => return Some(&callee.ty),
        MirInstr::MethodCall { recv, .. } => recv,
        MirInstr::BinOp { a, .. } => a,
        MirInstr::Index { base, .. } => base,
        MirInstr::MultiIndex { object, .. } => object,
        MirInstr::MultiSet { receiver, .. } => receiver,
        _ => return None,
    };
    function.reg_types.get(&register.0).map(receiver_value_ty)
}

/// Retire the storage no instruction of `function` names any more, which an
/// erasure left behind: its registers' spans and types go as
/// [`retire_unnamed_registers`] drops them (an entry register's never, as
/// the entry defines it), and a local slot takes the `Int` placeholder
/// erased callable storage takes and binds no reference. None then names a
/// parameter an instance removed.
fn retire_unnamed_storage(function: &mut MirFunction) {
    retire_unnamed_registers(function);
    let mut named = HashSet::new();
    named_slots(&function.body, &mut named);
    let n_params = function.n_params;
    let unnamed = |slot: &VarId| (*slot as usize) >= n_params && !named.contains(slot);
    for (slot, ty) in &mut function.var_tys {
        if unnamed(slot) {
            *ty = Ty::int();
        }
    }
    function.ref_bindings.retain(|slot| !unnamed(slot));
}

/// The slot `instruction` stores whole, declares, drops, or consumes in
/// place, if it is one of those.
const fn slot_marker(instruction: &MirInstr) -> Option<VarId> {
    match instruction {
        MirInstr::DefVar { var, .. }
        | MirInstr::DeclareVar { var }
        | MirInstr::DropVar { var, .. }
        | MirInstr::ConsumeVar { var } => Some(*var),
        MirInstr::DropPlace { place, .. } if place.through.is_none() => Some(place.root),
        _ => None,
    }
}

/// The slots of `function` that a callable value parameter among `decls`
/// binds. Its value is a compile-time one, so copying or dropping the slot
/// runs no code.
fn callable_parameter_slots<'d>(
    function: &MirFunction,
    decls: impl IntoIterator<Item = &'d ParamDecl>,
) -> HashSet<VarId> {
    let names: HashSet<&str> = decls
        .into_iter()
        .filter(|decl| {
            matches!(
                decl,
                ParamDecl::Value { callable_default, .. }
                    if callable_default.is_some() || decl.binds_callables()
            )
        })
        .map(ParamDecl::name)
        .collect();
    function
        .var_names
        .iter()
        .enumerate()
        .filter(|(_, name)| names.contains(name.as_str()))
        .map(|(slot, _)| slot as VarId)
        .collect()
}

/// The view of `function` that [`without_removed_forwards`] describes,
/// beside the callees whose calls dropped an argument.
fn removed_forwards_view<'a>(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
) -> Option<(MirFunction, Vec<String>)> {
    if !calls_with_removed(&function.body, removed) {
        return None;
    }
    let mut view = function.clone();
    let original = function_register_reads(&mut view);
    let mut discounted = BTreeSet::new();
    drop_removed_arguments(&mut view.body, declarations, removed, &mut discounted);
    if discounted.is_empty() {
        return None;
    }
    let callables = declarations.function(name).map_or_default(|declaration| {
        callable_parameter_slots(function, declaration.argument_binders())
    });
    erase_forward_chains(
        &mut view,
        declarations,
        &callables,
        &original,
        name == crate::mir::MODULE_INITIALIZER,
    );
    Some((view, discounted.into_iter().collect()))
}

/// Whether `block` or their regions call a callee `removed` names
/// parameters of, by a call, a resolved method call, or a subscript call.
fn calls_with_removed<'a>(
    block: &MirBlock,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
) -> bool {
    block.instrs.iter().any(|instruction| {
        let target = match &**instruction {
            MirInstr::Call { func, .. } => Some(func.0.as_str()),
            MirInstr::MethodCall { resolved, .. } => resolved.as_deref(),
            _ => instruction_subscript_call(instruction).map(|call| call.target.as_str()),
        };
        target.and_then(removed).is_some_and(|ids| !ids.is_empty())
            || instruction_regions(instruction)
                .into_iter()
                .any(|region| calls_with_removed(region, removed))
    })
}

/// Drop from each call in `block` and their regions the arguments of the
/// callee's removed parameters, their `instantiated_args` entries and
/// static receiver arguments, adding each callee that lost one to
/// `discounted`.
fn drop_removed_arguments<'a>(
    block: &mut MirBlock,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
    discounted: &mut BTreeSet<String>,
) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            drop_removed_arguments(region, declarations, removed, discounted);
        }
        if let Some(target) =
            drop_instruction_arguments(&mut instruction.instr, declarations, removed)
        {
            discounted.insert(target);
        }
    }
}

/// [`drop_removed_arguments`] of the one `instruction`, its regions aside:
/// the callee when it lost an argument.
fn drop_instruction_arguments<'a>(
    instruction: &mut MirInstr,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
) -> Option<String> {
    if let Some(target) = drop_subscript_arguments(instruction, removed) {
        return Some(target);
    }
    match instruction {
        MirInstr::Call {
            func,
            param_arg_regs,
            instantiated_args,
            receiver,
            ..
        } => {
            let callee = declarations.function(&func.0)?;
            let ids = removed(&func.0)?;
            let receiver = drop_receiver_arguments(receiver, declarations, ids);
            let arguments = drop_arguments(
                &func.0,
                &callee.param_decls,
                ids,
                param_arg_regs,
                instantiated_args,
            );
            (receiver || arguments.is_some()).then(|| func.0.to_string())
        }
        MirInstr::MethodCall {
            resolved: Some(target),
            param_arg_regs,
            param_decls,
            instantiated_args,
            ..
        } => {
            let ids = removed(target)?;
            let dropped =
                drop_arguments(target, param_decls, ids, param_arg_regs, instantiated_args)?;
            // The rewritten call declares no removed parameter either: a
            // self-recursive call's own declarations name the caller's
            // binders.
            for index in dropped.into_iter().rev() {
                param_decls.remove(index);
            }
            Some(target.to_string())
        }
        _ => None,
    }
}

/// Drop from a subscript call in `instruction` the arguments of its
/// accessor's removed parameters, and with them their entries in its
/// application and parameter list, as a method call's;
/// returns the accessor when it dropped one.
///
/// An accessor that takes no runtime index (`__getitem_param__[i: Int]`)
/// gets its index only as the parameter argument, which the pin spells as
/// an attribute with no operand; so an index operand that held a dropped
/// argument names the receiver in the view, which the instruction reads
/// anyway, and the argument's register loses its last reader.
fn drop_subscript_arguments<'a>(
    instruction: &mut MirInstr,
    removed: &dyn Fn(&str) -> Option<&'a [ParamId]>,
) -> Option<String> {
    let (receiver, indexes, call) = match instruction {
        MirInstr::Index {
            base,
            index,
            call: Some(call),
            ..
        } => (*base, vec![index], &mut **call),
        MirInstr::MultiIndex {
            object,
            args,
            call: Some(call),
            ..
        } => (*object, index_operands(args), &mut **call),
        MirInstr::MultiSet {
            receiver,
            args,
            call,
            ..
        } => (*receiver, index_operands(args), &mut **call),
        _ => return None,
    };
    let ids = removed(&call.target)?;
    let carriers: Vec<Reg> = call
        .param_arg_regs
        .iter()
        .filter_map(|argument| argument.value)
        .collect();
    let dropped = drop_arguments(
        &call.target,
        &call.param_decls,
        ids,
        &mut call.param_arg_regs,
        &mut call.instantiated_args,
    )?;
    for index in dropped.into_iter().rev() {
        call.param_decls.remove(index);
    }
    if call.arguments.is_empty() {
        let kept: Vec<Reg> = call
            .param_arg_regs
            .iter()
            .filter_map(|argument| argument.value)
            .collect();
        for index in indexes {
            if carriers.contains(index) && !kept.contains(index) {
                *index = receiver;
            }
        }
    }
    Some(call.target.to_string())
}

/// The index operands among a subscript's bracket arguments, mutably.
fn index_operands(args: &mut [MirSubscriptArg]) -> Vec<&mut Reg> {
    args.iter_mut()
        .map(|argument| match argument {
            MirSubscriptArg::Index(register) => register,
        })
        .collect()
}

/// Remove each instruction of `blocks` and their regions that `erasable`
/// accepts and that defines only unread results, adding them to `erased`.
///
/// An unread result of a loop or an `if` goes first, with its value in
/// every `break` or `yield` that defines it, as the canonicalizer's
/// `RemoveUnusedLoopResults` and `RemoveUnusedResults` drop it: each result
/// goes to `erased` and, beside the values that defined it, to `pruned`.
fn erase_unread(
    block: &mut MirBlock,
    erasable: &mut dyn FnMut(&MirInstr) -> bool,
    reads: &[u32],
    erased: &mut HashSet<u32>,
    pruned: &mut Vec<(Reg, Vec<Reg>)>,
) {
    block.instrs.retain_mut(|instruction| {
        prune_unread_results(instruction, reads, erased, pruned);
        for region in instruction_regions_mut(instruction) {
            erase_unread(region, erasable, reads, erased, pruned);
        }
        let mut results = Vec::new();
        instruction_result_regs(instruction, &mut results);
        let dead = !results.is_empty()
            && results
                .iter()
                .all(|reg| reads.get(reg.0 as usize) == Some(&0))
            && erasable(instruction);
        if dead {
            erased.extend(results.iter().map(|reg| reg.0));
        }
        !dead
    });
}

/// Drop each result of the loop or `if` `instruction` that nothing
/// `reads`, with its value in every `break` that leaves the loop or every
/// arm's `yield`, as [`erase_unread`] describes.
fn prune_unread_results(
    instruction: &mut MirInstr,
    reads: &[u32],
    erased: &mut HashSet<u32>,
    pruned: &mut Vec<(Reg, Vec<Reg>)>,
) {
    let unread = |results: &[Reg]| -> Vec<bool> {
        results
            .iter()
            .map(|reg| reads.get(reg.0 as usize) == Some(&0))
            .collect()
    };
    let mut defined: Vec<Vec<Reg>> = Vec::new();
    let mut take = |values: &mut Vec<Reg>, unused: &[bool]| {
        if values.len() != unused.len() {
            return;
        }
        defined.resize(unused.len(), Vec::new());
        let mut at = 0;
        values.retain(|value| {
            at += 1;
            if unused[at - 1] {
                defined[at - 1].push(*value);
            }
            !unused[at - 1]
        });
    };
    let (results, unused) = match instruction {
        MirInstr::Loop {
            label,
            results,
            body,
            ..
        } => {
            let unused = unread(results);
            if !unused.contains(&true) {
                return;
            }
            loop_breaks_mut(body, *label, &mut |values, _| take(values, &unused));
            (results, unused)
        }
        MirInstr::If {
            results,
            then,
            elifs,
            orelse,
            ..
        } => {
            let unused = unread(results);
            if !unused.contains(&true) {
                return;
            }
            let arms = std::iter::once(&mut **then)
                .chain(elifs.iter_mut().map(|elif| &mut elif.then))
                .chain(std::iter::once(&mut **orelse));
            for arm in arms {
                if let MirTerm::Yield(values) = &mut arm.term {
                    take(values, &unused);
                }
            }
            (results, unused)
        }
        _ => return,
    };
    defined.resize(unused.len(), Vec::new());
    let mut at = 0;
    results.retain(|result| {
        at += 1;
        if unused[at - 1] {
            erased.insert(result.0);
            pruned.push((*result, std::mem::take(&mut defined[at - 1])));
        }
        !unused[at - 1]
    });
}

/// The names of the value parameters among `candidates` whose slot the body
/// reads: any instruction naming the slot, but a drop or a declaration of a
/// slot whose type has no destructor to run or that a callable parameter
/// binds. A lowered body's slot is the allocation carrying its name, which
/// an instruction taking its address reads ([`allocation_reads`]).
///
/// Only a binder whose read takes a slot
/// ([`mojito_types::types::binder_read_takes_slot`]) has one; every other
/// value binder's read, a pack's included, is its parameter constant,
/// which the structural walk sees, so a slot that only shares its name is
/// no read.
fn slot_reads(function: &MirFunction, census: &ParameterReads<'_, '_>) -> HashSet<String> {
    let names = census.slot_binders();
    let slots: HashMap<VarId, &str> = function
        .var_names
        .iter()
        .enumerate()
        .filter_map(|(slot, name)| names.get(name.as_str()).map(|name| (slot as VarId, *name)))
        .collect();
    let mut reads = HashSet::new();
    if !names.is_empty() {
        allocation_reads(&function.body, &names, &mut HashMap::new(), &mut reads);
    }
    if !slots.is_empty() {
        let mut cx = SlotReads {
            function,
            slots: &slots,
            callables: callable_parameter_slots(function, census.candidates().iter().copied()),
            reads: &mut reads,
        };
        cx.block(&function.body);
    }
    reads
}

/// Add to `reads` the name of each allocation in `block` and its regions
/// named one of `names` that an instruction takes as an operand: a
/// lowered body's slot read, as [`slot_reads`] counts one.
fn allocation_reads(
    block: &MirBlock,
    names: &HashSet<&str>,
    allocations: &mut HashMap<u32, String>,
    reads: &mut HashSet<String>,
) {
    let mut operands = Vec::new();
    for instruction in &block.instrs {
        if let MirInstr::StackAllocation {
            dest,
            name: Some(name),
            ..
        } = &**instruction
            && names.contains(name.as_str())
        {
            allocations.insert(dest.0, name.clone());
        }
        operands.clear();
        // A lifetime marker reads nothing of its allocation.
        if crate::mir::lifetime_marker_values(instruction).is_none() {
            instruction_operand_regs(instruction, &mut operands);
        }
        reads.extend(
            operands
                .iter()
                .filter_map(|reg| allocations.get(&reg.0).cloned()),
        );
        for region in instruction_regions(instruction) {
            allocation_reads(region, names, allocations, reads);
        }
    }
}

/// A copy or move site: its value's type, the constructor it runs, and the
/// one it names, if it names one.
type LifecycleSite<'f> = (&'f Ty, &'static str, Option<&'f str>);

/// The type a copy or move `instruction` relocates, the lifecycle member
/// that runs on it, and the one it names: a copying or moving slot use, a
/// register copy or move, or a place move.
fn lifecycle_site<'f>(
    function: &'f MirFunction,
    instruction: &'f MirInstr,
) -> Option<LifecycleSite<'f>> {
    match instruction {
        MirInstr::UseVar {
            var,
            mode,
            constructor,
            ..
        } => function
            .var_tys
            .get(var)
            .zip(crate::mir::use_constructor_member(*mode))
            .map(|(ty, member)| (ty, member, constructor.as_deref())),
        MirInstr::CopyValue {
            dest, constructor, ..
        } => function
            .reg_types
            .get(&dest.0)
            .map(|ty| (ty, "__copyinit__", constructor.as_deref())),
        MirInstr::MoveValue {
            dest, constructor, ..
        } => function
            .reg_types
            .get(&dest.0)
            .map(|ty| (ty, "__moveinit__", constructor.as_deref())),
        MirInstr::MovePlace { place, .. } => {
            place_ty(function, place).map(|ty| (ty, "__moveinit__", None))
        }
        _ => None,
    }
}

/// The type of the storage `place` designates.
fn place_ty<'f>(function: &'f MirFunction, place: &'f MirPlace) -> Option<&'f Ty> {
    place.storage_ty(&function.var_tys)
}

/// The types of `function`'s registers and of its slots, but a slot no
/// instruction names, which holds nothing the body reads.
fn named_storage_types(function: &MirFunction) -> impl Iterator<Item = &Ty> {
    let mut named = HashSet::new();
    named_slots(&function.body, &mut named);
    function
        .var_tys
        .iter()
        .filter(move |(slot, _)| (**slot as usize) < function.n_params || named.contains(*slot))
        .map(|(_, ty)| ty)
        .chain(function.reg_types.values())
}

/// The walk of a body's instructions a census of it is driven by.
struct BodyReads<'r, 'd, 'a> {
    reads: &'r mut ParameterReads<'d, 'a>,
    function: &'r MirFunction,
    declarations: &'r MirDeclarations,
}

impl BodyReads<'_, '_, '_> {
    /// The body: its blocks, and the types of its slots and registers,
    /// the receiver's and collectors' among them; its declaration's
    /// [`ParameterReads::new`] walks the rest of its signature.
    fn body(&mut self) {
        let function = self.function;
        self.reads.layout(&function.body);
        for ty in named_storage_types(function) {
            self.reads.layout_ty(ty);
        }
    }

    /// The reads the layout walk leaves out of `function`: each type value
    /// and compile-time condition its instructions hold, every type an
    /// instruction that runs a member reads or names, and the parts of a
    /// copied, moved, or dropped value's type its lifecycle member reads.
    fn nominal_reads(&mut self) {
        let (function, declarations) = (self.function, self.declarations);
        self.nominal_blocks(&function.body);
        let destroyed = destroyed_structs(function, &|name| {
            declarations
                .structure(name)
                .map(|structure| structure.fields.as_slice())
        });
        let named = destroyed.named.iter().map(|(ty, _)| ty);
        for ty in destroyed.structs.iter().chain(named) {
            self.reads.member(ty, "__deinit__");
        }
    }

    fn nominal_blocks(&mut self, block: &MirBlock) {
        for instruction in &block.instrs {
            self.nominal_instruction(instruction);
            for region in instruction_regions(instruction) {
                self.nominal_blocks(region);
            }
        }
    }

    /// What `instruction` reads whole: a declared callee's parameter
    /// arguments, a constant, a compile-time condition or sequence, the
    /// lifecycle member a copy or a move runs, and, for an instruction that
    /// may run a member of a struct it names (a builtin such as `len`
    /// dispatches to its argument's `__len__`), the instruction and every
    /// type of its registers and slots. A method call's places only address
    /// the values it passes, so of each place only the type it designates
    /// (the projected receiver's, whose member runs) is read whole; its
    /// root and projections read their layout with the body. Drops are
    /// [`Self::nominal_reads`]'s. A memory op, a slot's or the stack
    /// allocation, GEP, load, store, or reference cast `lower-memory`
    /// writes, runs no member and reads its registers' layout alone.
    fn nominal_instruction(&mut self, instruction: &MirInstr) {
        let (function, declarations) = (self.function, self.declarations);
        if self.member_instruction(instruction) {
            return;
        }
        match instruction {
            MirInstr::Call {
                func,
                args,
                raises,
                receiver,
                param_arg_regs,
                instantiated_args,
                ..
            } if let Some(declaration) = declarations.function(&func.0) => {
                self.reads.whole(raises);
                self.reads.whole(receiver);
                self.reads.whole(param_arg_regs);
                self.reads.whole(instantiated_args);
                // A receiver operand 0 the call of a member its struct does
                // not declare passes (a trait's default) binds the callee's
                // `Self` whole, as upstream's call binds `_Self` to it.
                if let Some(value) = args
                    .first()
                    .filter(|_| crate::mir::passes_receiver(declaration))
                    .and_then(|recv| function.reg_types.get(&recv.0))
                {
                    self.reads.whole(crate::mir::receiver_value_ty(value));
                }
            }
            MirInstr::Const { k, .. } => self.reads.whole(k),
            MirInstr::PointerBitcast { dest, value }
                if function
                    .reg_types
                    .get(&dest.0)
                    .zip(function.reg_types.get(&value.0))
                    .is_some_and(|(to, from)| is_view_cast(to, from)) => {}
            MirInstr::ComptimeIf { values, .. } => self.reads.whole(values),
            MirInstr::ComptimeFor { binder, source, .. } => {
                self.reads.whole(binder);
                self.reads.whole(source);
            }
            MirInstr::UseVar { .. }
            | MirInstr::CopyValue { .. }
            | MirInstr::MoveValue { .. }
            | MirInstr::MovePlace { .. } => {
                if let Some((ty, member, _)) = lifecycle_site(function, instruction) {
                    self.reads.member(ty, member);
                }
            }
            MirInstr::UnOp { raises: None, .. }
            | MirInstr::BinOp {
                resolved: None,
                raises: None,
                ..
            }
            | MirInstr::EstablishLoans { .. }
            | MirInstr::InvalidateInteriors { .. }
            | MirInstr::MakeRef { .. }
            | MirInstr::ReadRef { .. }
            | MirInstr::Rebind { .. }
            | MirInstr::WriteRef { .. }
            | MirInstr::KeepAlive { .. }
            | MirInstr::DeclareVar { .. }
            | MirInstr::DefVar { .. }
            | MirInstr::GetField { .. }
            | MirInstr::Store { .. }
            | MirInstr::StoreRef { .. }
            | MirInstr::LoadPlace { .. }
            | MirInstr::MakeTuple { .. }
            | MirInstr::MakeStruct { .. }
            | MirInstr::MarkInitialized { .. }
            | MirInstr::MarkDestroyed { .. }
            | MirInstr::DropVar { .. }
            | MirInstr::DropPlace { .. }
            | MirInstr::Drop { .. }
            | MirInstr::PointerStorageDestroy { .. }
            | MirInstr::ConsumeVar { .. }
            | MirInstr::StackAllocation { .. }
            | MirInstr::StackAllocLifetimeStart { .. }
            | MirInstr::StackAllocLifetimeEnd { .. }
            | MirInstr::StructGep { .. }
            | MirInstr::PointerConvert { .. }
            | MirInstr::VariantBitcast { .. }
            | MirInstr::VariantDiscrGep { .. }
            | MirInstr::PopLoad { .. }
            | MirInstr::PopStore { .. }
            | MirInstr::If { .. }
            | MirInstr::Loop { .. }
            | MirInstr::Try { .. } => {}
            _ => self.dispatching_instruction(instruction),
        }
    }

    /// Whether `instruction` calls a member it names as upstream's call does
    /// ([`ParameterReads::member_call`]), which it then has read: a resolved method
    /// call, a subscript call, a resolved operator, or an iteration step.
    fn member_instruction(&mut self, instruction: &MirInstr) -> bool {
        let (function, declarations) = (self.function, self.declarations);
        let register = |reg: &Reg| function.reg_types.get(&reg.0);
        match instruction {
            MirInstr::Call {
                func,
                dest,
                args,
                raises,
                param_arg_regs,
                instantiated_args,
                ..
            } => {
                let parts = (raises, param_arg_regs, instantiated_args);
                let own_recorded =
                    |own: &[&ParamDecl]| own.is_empty() || instantiated_args.len() >= own.len();
                // A call of a method passes its receiver as operand 0.
                let receiver = args
                    .first()
                    .and_then(register)
                    .map(crate::mir::receiver_value_ty);
                self.reads
                    .constructor_call(&func.0, register(dest), &parts, own_recorded)
                    || self
                        .reads
                        .destructor_call(&func.0, receiver, &parts, own_recorded)
                    || (declarations
                        .function(&func.0)
                        .is_some_and(crate::mir::passes_receiver)
                        && self
                            .reads
                            .member_call(&func.0, receiver, &parts, own_recorded))
            }
            MirInstr::MethodCall {
                resolved: Some(callee),
                raises,
                param_arg_regs,
                instantiated_args,
                ..
            } => self.reads.member_call(
                callee,
                member_receiver_ty(function, instruction),
                &(raises, param_arg_regs, instantiated_args),
                |own| own.is_empty() || instantiated_args.len() >= own.len(),
            ),
            MirInstr::BinOp {
                resolved: Some(callee),
                raises,
                ..
            } => self.reads.member_call(
                callee,
                member_receiver_ty(function, instruction),
                raises,
                |own: &[&ParamDecl]| own.is_empty(),
            ),
            _ => {
                let Some(call) = instruction_subscript_call(instruction) else {
                    return false;
                };
                let receiver = member_receiver_ty(function, instruction);
                let supplied: Vec<&ParamId> =
                    supplied_parameter_arguments(&call.param_decls, &call.param_arg_regs)
                        .into_iter()
                        .map(|(decl, _)| decl.id())
                        .collect();
                self.reads.member_call(
                    &call.target,
                    receiver,
                    &(&call.raises, &call.param_arg_regs),
                    |own| own.iter().all(|decl| supplied.contains(&decl.id())),
                )
            }
        }
    }

    /// The reads of an instruction that may run a member of a struct it
    /// names: the instruction and every type of its registers and slots.
    /// A place only addresses the value it passes, so of each place only
    /// the type it designates (the projected value's, whose member runs) is
    /// read whole, and the slots it is rooted at are no read; its root and
    /// projections read their layout with the body.
    fn dispatching_instruction(&mut self, instruction: &MirInstr) {
        let function = self.function;
        let mut dispatched = instruction.clone();
        let mut addressed = Vec::new();
        for place in instruction_places_mut(&mut dispatched) {
            addressed.extend([Some(place.root), place.through]);
            let place = std::mem::replace(place, MirPlace::root(place.root, None));
            match &place.ty {
                Some(ty) => self.reads.whole_ty(ty),
                None => self.reads.whole(&place),
            }
        }
        self.reads.whole(&dispatched);
        let mut registers = Vec::new();
        instruction_operand_regs(instruction, &mut registers);
        instruction_result_regs(instruction, &mut registers);
        for register in registers {
            if let Some(ty) = function.reg_types.get(&register.0) {
                self.reads.whole_ty(ty);
            }
        }
        let mut slots = instruction_slots(instruction);
        for slot in addressed.into_iter().flatten() {
            if let Some(position) = slots.iter().position(|named| *named == slot) {
                slots.swap_remove(position);
            }
        }
        for slot in slots {
            if let Some(ty) = function.var_tys.get(&slot) {
                self.reads.whole_ty(ty);
            }
        }
    }
}

struct SlotReads<'a> {
    function: &'a MirFunction,
    slots: &'a HashMap<VarId, &'a str>,
    callables: HashSet<VarId>,
    reads: &'a mut HashSet<String>,
}

impl SlotReads<'_> {
    fn block(&mut self, block: &MirBlock) {
        for instruction in &block.instrs {
            self.instruction(instruction);
            for region in instruction_regions(instruction) {
                self.block(region);
            }
        }
    }

    fn instruction(&mut self, instruction: &MirInstr) {
        match instruction {
            MirInstr::DropVar { var, .. }
            | MirInstr::ConsumeVar { var }
            | MirInstr::DeclareVar { var } => self.drops([*var]),
            _ => {
                for slot in instruction_slots(instruction) {
                    self.read(slot);
                }
            }
        }
    }

    /// Dropping a slot reads its value only when a destructor runs on it.
    fn drops(&mut self, slots: impl IntoIterator<Item = VarId>) {
        for slot in slots {
            if !self.callables.contains(&slot)
                && !self
                    .function
                    .var_tys
                    .get(&slot)
                    .is_some_and(has_no_destructor)
            {
                self.read(slot);
            }
        }
    }

    fn read(&mut self, slot: VarId) {
        if let Some(name) = self.slots.get(&slot) {
            self.reads.insert((*name).to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{Const, MirTerm, SpanTable};
    use mojito_common::token::SourceSpan;

    /// A lowered body storing a constant into an allocation, whose address
    /// a `pointer.convert` takes, and returning `ret`.
    fn stored_constant(ret: Option<MirInstr>) -> MirFunction {
        let pointer = Ty::kgen_pointer(Ty::int(), mojito_types::types::AddressSpaceSlot::GENERIC);
        let mut instrs = vec![
            MirInstr::Const {
                dest: Reg(0),
                k: Const::Int(11),
            },
            MirInstr::StackAllocation {
                dest: Reg(1),
                name: None,
            },
            MirInstr::PopStore {
                value: Reg(0),
                pointer: Reg(1),
            },
            MirInstr::PointerConvert {
                dest: Reg(2),
                value: Reg(1),
            },
        ];
        let term = MirTerm::Return(ret.as_ref().map(|_| Reg(3)));
        instrs.extend(ret);
        MirFunction {
            n_regs: 4,
            reg_types: HashMap::from([
                (0, Ty::int()),
                (1, pointer.clone()),
                (2, pointer),
                (3, Ty::int()),
            ]),
            spans: SpanTable(
                (0..4)
                    .map(|reg| {
                        (
                            reg,
                            (
                                SourceSpan::new(None, (reg as usize, reg as usize + 1)),
                                None,
                            ),
                        )
                    })
                    .collect(),
            ),
            body: MirBlock {
                instrs: crate::mir::unlocated(instrs),
                term,
            },
            ..MirFunction::default()
        }
    }

    fn erase(function: &mut MirFunction, module_scope: bool) -> HashSet<u32> {
        let original = function_register_reads(function);
        erase_forward_chains(
            function,
            &MirDeclarations::default(),
            &HashSet::new(),
            &original,
            module_scope,
        )
    }

    #[test]
    fn an_allocation_only_stored_to_goes_with_its_stored_value() {
        let mut function = stored_constant(None);
        let erased = erase(&mut function, false);
        assert!(function.body.instrs.is_empty());
        assert_eq!(erased, HashSet::from([0, 1, 2]));
    }

    #[test]
    fn a_loaded_allocation_and_a_module_binding_stay() {
        let mut loaded = stored_constant(Some(MirInstr::PopLoad {
            dest: Reg(3),
            pointer: Reg(1),
        }));
        erase(&mut loaded, false);
        assert_eq!(loaded.body.instrs.len(), 4);
        let mut module = stored_constant(None);
        erase(&mut module, true);
        assert_eq!(module.body.instrs.len(), 3);
    }

    #[test]
    fn an_erased_definition_takes_its_span() {
        let mut function = stored_constant(None);
        erase(&mut function, false);
        assert!(function.spans.0.is_empty());
    }

    #[test]
    fn a_defined_register_keeps_its_span() {
        let mut loaded = stored_constant(Some(MirInstr::PopLoad {
            dest: Reg(3),
            pointer: Reg(1),
        }));
        erase(&mut loaded, false);
        let kept: BTreeSet<u32> = loaded.spans.0.keys().copied().collect();
        assert_eq!(kept, BTreeSet::from([0, 1, 3]));
        let mut module = stored_constant(None);
        erase(&mut module, true);
        let kept: BTreeSet<u32> = module.spans.0.keys().copied().collect();
        assert_eq!(kept, BTreeSet::from([0, 1]));
    }
}
