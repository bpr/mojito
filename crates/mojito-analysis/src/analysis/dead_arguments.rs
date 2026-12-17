//! `dead-argument-elimination`: upstream's `DeadArgumentElimination`, which
//! its optimizing pipeline runs over the concrete functions once they are
//! inlined and folded, before its last `EliminateDeadSymbols`.
//!
//! A function no root names, and that nothing but its direct calls names,
//! loses each argument nothing uses and keeps its name, and every call of
//! it passes no operand for one. A function a value, a member table, a
//! declaration, or the module initializer names keeps its signature, as
//! does the `byref_result` parameter, which a call passes apart from its
//! arguments.
//!
//! One survey of the call graph decides every argument at once (upstream's
//! `surveyFunction`):
//!
//! - an op that is not pure ([`Effects::speculatable`]), or a terminator,
//!   uses what it reads, so the spill of a by-value argument does;
//! - a pure op uses nothing: what reads its results decides;
//! - a direct call uses an operand when its callee's argument is live.
//!
//! An argument is live when some use of it is, so one that functions on a
//! cycle only pass to each other is dead. Upstream skips an op it has
//! visited, and may follow a call's results, as its worklist stands; the
//! survey here reads each operand of a call for itself and never its
//! results, and gives the least set of live arguments, whatever order it
//! visits them in.
//!
//! The pure ops computed from a dead argument go with it. A caller keeps
//! what computed an operand it no longer passes, for LLVM to remove.
//!
//! [`Effects::speculatable`]: mojito_mir::mir::core::Effects::speculatable

use super::pre_elaboration::ProgramPass;
use mojito_common::timing;
use mojito_hir::hir::VarId;
use mojito_mir::mir::core::effects;
use mojito_mir::mir::verify::{instruction_operand_regs, instruction_result_regs};
use mojito_mir::mir::{
    CallOperands, MODULE_INITIALIZER, MirBlock, MirFunction, MirInstr, MirProgram, Reg, Signature,
    SymbolTable, entry_roots, instruction_regions, instruction_regions_mut,
    retire_unnamed_registers, terminator_regs, trim_registers, without_removed_arguments,
};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The pass, under upstream's name.
pub const DEAD_ARGUMENT_ELIMINATION: ProgramPass = ProgramPass {
    name: "dead-argument-elimination",
    run: eliminate_dead_arguments,
};

/// Remove the dead arguments of each function of the concrete `program`
/// that only direct calls name ([the module docs](self)).
///
/// No entry root and no symbol in `exports` loses one, and every call of
/// a reduced function passes no operand for them. A method's dead receiver
/// goes too, as its `call` passes it as operand 0.
pub fn eliminate_dead_arguments(program: &mut MirProgram, exports: &[String]) {
    let dead = survey(program, &only_called(program, exports));
    if dead.is_empty() {
        return timing::count("dead_arguments", 0);
    }
    let declarations: HashMap<String, usize> = program
        .declarations
        .functions
        .iter()
        .enumerate()
        .filter(|(_, declaration)| dead.contains_key(&declaration.lowered_name))
        .map(|(row, declaration)| (declaration.lowered_name.clone(), row))
        .collect();
    for (name, function) in &mut program.functions {
        let calls_reduced = drop_dead_operands(&mut function.body, &dead);
        let own = dead.get(name).zip(declarations.get(name));
        if let Some((arguments, &row)) = own {
            erase_computed(&mut function.body, &arguments.computed);
            let declaration = &mut program.declarations.functions[row];
            let slots: Vec<VarId> = arguments
                .positions
                .iter()
                .map(|&position| position as VarId)
                .collect();
            (*function, *declaration) = without_removed_arguments(function, declaration, &slots);
        }
        if calls_reduced || own.is_some() {
            retire_unnamed_registers(function);
            trim_registers(function);
        }
    }
    let removed: usize = dead
        .values()
        .map(|arguments| arguments.positions.len())
        .sum();
    timing::count("dead_arguments", removed as u64);
}

/// The dead arguments of one function.
#[derive(Default)]
struct DeadArguments {
    /// Their positions among its parameters and its calls' operands.
    positions: BTreeSet<usize>,
    /// The registers pure ops compute from one.
    computed: HashSet<u32>,
}

/// An argument: its function's row, and its position among that function's
/// parameters and its calls' operands.
type Argument = (usize, usize);

/// What one reading of a register makes of it.
enum Use {
    Live,
    /// A pure op computes these registers from it.
    Computes(Vec<u32>),
    /// A direct call passes it as this argument.
    Passed(Argument),
}

/// What an argument no op certainly uses reaches.
#[derive(Default)]
struct Reached {
    passed: Vec<Argument>,
    computed: HashSet<u32>,
}

/// The dead arguments of the functions `reducible` names, by function: the
/// rest of `program`'s arguments are live.
fn survey(program: &MirProgram, reducible: &HashSet<String>) -> HashMap<String, DeadArguments> {
    let arguments: HashMap<&str, (usize, usize)> = program
        .functions
        .iter()
        .enumerate()
        .filter(|(_, (name, _))| reducible.contains(name))
        .map(|(row, (name, function))| {
            let signature = Signature::of(program.declarations.function(name));
            let result = usize::from(signature.result_slot().is_some());
            let count = function.entry_regs.len().saturating_sub(result);
            (name.as_str(), (row, count))
        })
        .collect();
    let mut maybe_live: HashMap<Argument, Reached> = HashMap::new();
    let mut live = Vec::new();
    for (name, function) in &program.functions {
        let Some(&(row, count)) = arguments.get(name.as_str()) else {
            continue;
        };
        let mut uses = HashMap::new();
        collect_uses(&function.body, function, &arguments, &mut uses);
        for (position, entry) in function.entry_regs.iter().enumerate().take(count) {
            match reached(*entry, &uses) {
                Some(reached) => {
                    maybe_live.insert((row, position), reached);
                }
                None => live.push((row, position)),
            }
        }
    }
    let mut passers: HashMap<Argument, Vec<Argument>> = HashMap::new();
    for (&passer, reached) in &maybe_live {
        for &argument in &reached.passed {
            passers.entry(argument).or_default().push(passer);
        }
    }
    while let Some(argument) = live.pop() {
        for passer in passers.remove(&argument).unwrap_or_default() {
            if maybe_live.remove(&passer).is_some() {
                live.push(passer);
            }
        }
    }
    let mut dead: HashMap<String, DeadArguments> = HashMap::new();
    for ((row, position), reached) in maybe_live {
        let function = dead.entry(program.functions[row].0.clone()).or_default();
        function.positions.insert(position);
        function.computed.extend(reached.computed);
    }
    dead
}

/// What `entry` reaches through pure ops, by each register's `uses`; `None`
/// when one of its uses is live.
fn reached(entry: Reg, uses: &HashMap<u32, Vec<Use>>) -> Option<Reached> {
    let mut reached = Reached::default();
    let mut pending = vec![entry.0];
    while let Some(reg) = pending.pop() {
        for using in uses.get(&reg).into_iter().flatten() {
            match using {
                Use::Live => return None,
                Use::Computes(results) => pending.extend(
                    results
                        .iter()
                        .filter(|result| reached.computed.insert(**result)),
                ),
                Use::Passed(argument) => reached.passed.push(*argument),
            }
        }
    }
    Some(reached)
}

/// Add to `uses` every reading `block` and its regions, of `function`, make
/// of each register, a call of a function `arguments` gives the row and
/// argument count of passing it on.
fn collect_uses(
    block: &MirBlock,
    function: &MirFunction,
    arguments: &HashMap<&str, (usize, usize)>,
    uses: &mut HashMap<u32, Vec<Use>>,
) {
    for instruction in &block.instrs {
        let mut operands = Vec::new();
        instruction_operand_regs(instruction, &mut operands);
        if let MirInstr::Call { func, args, .. } = &**instruction
            && let Some(&(row, count)) = arguments.get(func.0.as_str())
        {
            for (position, argument) in args.iter().enumerate().take(count) {
                let passed = operands.iter().position(|operand| operand == argument);
                if let Some(operand) = passed {
                    operands.swap_remove(operand);
                }
                uses.entry(argument.0)
                    .or_default()
                    .push(Use::Passed((row, position)));
            }
        }
        let regions = instruction_regions(instruction);
        let pure = regions.is_empty() && effects(instruction, &function.reg_types).speculatable();
        for operand in operands {
            uses.entry(operand.0).or_default().push(if pure {
                let mut results = Vec::new();
                instruction_result_regs(instruction, &mut results);
                Use::Computes(results.iter().map(|result| result.0).collect())
            } else {
                Use::Live
            });
        }
        for region in regions {
            collect_uses(region, function, arguments, uses);
        }
    }
    for operand in terminator_regs(&block.term) {
        uses.entry(operand.0).or_default().push(Use::Live);
    }
}

/// Drop from each direct call in `block` and its regions the operands of
/// its callee's `dead` arguments; returns whether one was.
fn drop_dead_operands(block: &mut MirBlock, dead: &HashMap<String, DeadArguments>) -> bool {
    let mut changed = false;
    for instruction in &mut block.instrs {
        if let MirInstr::Call {
            func, args, spread, ..
        } = &mut **instruction
            && let Some(arguments) = dead.get(func.0.as_str())
        {
            CallOperands { args, spread }.remove(&arguments.positions);
            changed = true;
        }
        for region in instruction_regions_mut(instruction) {
            changed |= drop_dead_operands(region, dead);
        }
    }
    changed
}

/// Erase from `block` and its regions each op that computes the registers
/// `computed`.
fn erase_computed(block: &mut MirBlock, computed: &HashSet<u32>) {
    block.instrs.retain_mut(|instruction| {
        for region in instruction_regions_mut(instruction) {
            erase_computed(region, computed);
        }
        let mut results = Vec::new();
        instruction_result_regs(instruction, &mut results);
        !results.iter().any(|result| computed.contains(&result.0))
    });
}

/// The functions of `program` with an own declaration that no root is and
/// whose every use is a direct call outside the module initializer.
fn only_called(program: &MirProgram, exports: &[String]) -> HashSet<String> {
    let declared: HashSet<&str> = program
        .declarations
        .functions
        .iter()
        .map(|declaration| declaration.lowered_name.as_str())
        .collect();
    let candidates: Vec<&str> = program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| declared.contains(name))
        .collect();
    let mut table = SymbolTable::new(candidates.iter().copied());
    let mut named = Vec::new();
    for (_, function) in &program.functions {
        named.extend(table.function_uses(function));
    }
    for declaration in &program.declarations.functions {
        named.extend(table.uses(declaration));
    }
    for declaration in &program.declarations.structs {
        named.extend(table.struct_uses(declaration));
    }
    named.extend(table.uses(&program.declarations.traits));
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for name in named {
        *uses.entry(name).or_default() += 1;
    }
    let mut calls: HashMap<&str, usize> = HashMap::new();
    for (name, function) in &program.functions {
        if name != MODULE_INITIALIZER {
            count_calls(&function.body, &mut calls);
        }
    }
    let roots: HashSet<String> = entry_roots(program)
        .into_iter()
        .chain(exports.iter().cloned())
        .collect();
    candidates
        .into_iter()
        .filter(|name| !roots.contains(*name) && calls.get(name) == uses.get(name))
        .map(str::to_string)
        .collect()
}

/// Count into `calls` each `call` in `block` and its regions, by callee.
fn count_calls<'p>(block: &'p MirBlock, calls: &mut HashMap<&'p str, usize>) {
    for instruction in &block.instrs {
        if let MirInstr::Call { func, .. } = &**instruction {
            *calls.entry(func.0.as_str()).or_default() += 1;
        }
        for region in instruction_regions(instruction) {
            count_calls(region, calls);
        }
    }
}
