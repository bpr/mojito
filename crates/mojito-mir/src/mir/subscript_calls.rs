//! Subscripts as calls: upstream's `a[i]` and `a[i] = v` are `kgen.call`s
//! of the accessor the check selected, `__getitem__` and `__setitem__`,
//! their receiver operand 0.
//!
//! Lowering builds a subscript as `index.get`, `index.multi`, or
//! `index.multi_set`, carrying its checked call, which the argument fill
//! ([`crate::mir::fill_omitted_arguments`]) reads to place its keyword
//! operands and a store's value. Once the fill has run, each one becomes
//! the `call.method` of its accessor in the accessor's layout, which
//! [`crate::mir::call_resolved_methods`] then makes the `call` of a
//! declared accessor; one through a trait bound stays the `call.method` of
//! its dispatch symbol, as `x.__getitem__(i)` does. Its compile-time
//! arguments are the call's instantiated arguments, as `kgen.call`'s
//! callee attribute carries them, so a compile-time index keeps no
//! run-time register: an accessor taking none (`__getitem_param__`) is
//! passed no index operand, and the definition of a register only that
//! operand read goes, as upstream never materializes the index.
//!
//! A storage read (`index.get` with no call) names no accessor and stays.

use crate::mir::unused_args::count_operand_reads;
use crate::mir::verify::{instruction_operand_regs, instruction_result_regs};
use crate::mir::{
    MirBlock, MirDeclarations, MirFunction, MirInstr, MirSubscriptCall, Reg, fresh_register,
    instruction_regions_mut, subscript_read_call, subscript_store_call,
};
use mojito_types::types::Ty;
use std::collections::{HashMap, HashSet};

/// Rewrite every subscript of `function` that names an accessor, regions
/// included, into the `call.method` of that accessor.
///
/// A subscript whose operands do not fill its accessor's layout stays, and
/// is reported onto `invariant_errors`.
pub fn call_subscript_accessors(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    invariant_errors: &mut Vec<String>,
) {
    let mut body = std::mem::take(&mut function.body);
    let mut dropped = HashSet::new();
    rewrite_block(
        &mut body,
        name,
        function,
        declarations,
        (&mut dropped, invariant_errors),
    );
    function.body = body;
    retire_dropped_indexes(function, dropped);
}

/// Rewrite the subscripts of `block` and its regions, recording into
/// `dropped` each index register a call of an accessor taking no index
/// does not pass.
fn rewrite_block(
    block: &mut MirBlock,
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    (dropped, invariant_errors): (&mut HashSet<u32>, &mut Vec<String>),
) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            rewrite_block(
                region,
                name,
                function,
                declarations,
                (&mut *dropped, &mut *invariant_errors),
            );
        }
        let Some((mnemonic, receiver, call)) = subscript(instruction) else {
            continue;
        };
        if let Some(error) = attribute_arguments(name, call) {
            invariant_errors.push(error);
            continue;
        }
        let target = call.target.to_string();
        let Some(layout) = crate::mir::call_defaults::callee_layout(
            &target,
            function.reg_types.get(&receiver.0),
            call.refined_bound.as_deref(),
            declarations,
        ) else {
            invariant_errors.push(format!(
                "{name}: the subscript `{mnemonic}` of `{target}` names no declared accessor"
            ));
            continue;
        };
        let unpassed = match &**instruction {
            MirInstr::Index { index, .. } if layout.is_empty() => Some(index.0),
            _ => None,
        };
        let called = if mnemonic == "index.multi_set" {
            let span = function
                .spans
                .0
                .get(&receiver.0)
                .map(|(span, _)| span.clone());
            let dest = fresh_register(function, Ty::none(), span.as_ref());
            subscript_store_call(instruction, dest, &layout)
        } else {
            subscript_read_call(instruction, &layout)
        };
        if called {
            dropped.extend(unpassed);
        } else {
            invariant_errors.push(format!(
                "{name}: the subscript `{mnemonic}` of `{target}` passes operands that do not \
                 fill its accessor's layout"
            ));
        }
    }
}

/// The mnemonic, receiver, and checked call of a subscript naming an
/// accessor, its compile-time arguments cleared of the run-time register
/// lowering passed a compile-time index in.
fn subscript(instruction: &mut MirInstr) -> Option<(&'static str, Reg, &mut MirSubscriptCall)> {
    let (mnemonic, receiver, call) = match instruction {
        MirInstr::Index {
            base,
            call: Some(call),
            ..
        } => ("index.get", *base, &mut **call),
        MirInstr::MultiIndex {
            object,
            call: Some(call),
            ..
        } => ("index.multi", *object, &mut **call),
        MirInstr::MultiSet { receiver, call, .. } => ("index.multi_set", *receiver, &mut **call),
        _ => return None,
    };
    Some((mnemonic, receiver, call))
}

/// Clear the run-time register each of `call`'s compile-time arguments
/// holds, which its instantiated arguments carry as attributes; an error
/// naming the body and the accessor when they do not carry every one.
fn attribute_arguments(name: &str, call: &mut MirSubscriptCall) -> Option<String> {
    let held = call
        .param_arg_regs
        .iter()
        .any(|argument| argument.value.is_some());
    if held && call.instantiated_args.len() != call.param_decls.len() {
        return Some(format!(
            "{name}: a subscript of `{}` passes a compile-time argument in a register its \
             instantiated arguments do not carry",
            call.target
        ));
    }
    for argument in &mut call.param_arg_regs {
        argument.value = None;
    }
    None
}

/// Remove from `function` the definition of each register of `dropped`
/// nothing reads any more, and, in turn, of each register only such a
/// definition read, while the definition has no effect
/// ([`MirInstr::would_be_trivially_dead`]).
fn retire_dropped_indexes(function: &mut MirFunction, mut dropped: HashSet<u32>) {
    while !dropped.is_empty() {
        let mut reads = HashMap::new();
        count_operand_reads(&function.body, &mut reads);
        dropped.retain(|reg| !reads.contains_key(reg));
        let mut retired = Vec::new();
        let mut freed = HashSet::new();
        let mut body = std::mem::take(&mut function.body);
        retire_definitions(&mut body, function, &dropped, (&mut retired, &mut freed));
        function.body = body;
        for reg in &retired {
            function.reg_types.remove(reg);
        }
        dropped = freed;
    }
}

/// Remove from `block` and its regions each effect-free definition of a
/// register of `dead`, recording its register into `retired` and the
/// registers it read into `freed`.
fn retire_definitions(
    block: &mut MirBlock,
    function: &MirFunction,
    dead: &HashSet<u32>,
    (retired, freed): (&mut Vec<u32>, &mut HashSet<u32>),
) {
    block.instrs.retain_mut(|instruction| {
        for region in instruction_regions_mut(instruction) {
            retire_definitions(region, function, dead, (&mut *retired, &mut *freed));
        }
        let mut results = Vec::new();
        instruction_result_regs(instruction, &mut results);
        let defines_dead = !results.is_empty() && results.iter().all(|reg| dead.contains(&reg.0));
        if !defines_dead || !instruction.would_be_trivially_dead(&function.reg_types) {
            return true;
        }
        retired.extend(results.iter().map(|reg| reg.0));
        let mut operands = Vec::new();
        instruction_operand_regs(instruction, &mut operands);
        freed.extend(operands.iter().map(|reg| reg.0));
        false
    });
}
