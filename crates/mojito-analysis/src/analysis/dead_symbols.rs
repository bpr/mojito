//! `eliminate-dead-symbols`: upstream's `EliminateDeadSymbols`, the
//! symbol DCE its pre-elaboration pipeline runs after destructor insertion,
//! over a program's own MIR, and again over the elaborator's concrete
//! output.
//!
//! Upstream roots the walk at the `export` symbols and removes every other
//! symbol no live symbol refers to. Here the roots are the program's entry
//! roots and the symbols its compilation exports by name (a native entry
//! a caller compiles, such as a scalar `compute`): every function and
//! struct nothing reachable from them names goes, its declaration with it.
//!
//! The same uses decide which functions upstream's `AutomaticInline`
//! erases once its walk ends ([`erase_dead_functions`]).

use super::pre_elaboration::ProgramPass;
use mojito_common::timing;
use mojito_mir::mir::MirProgram;
use mojito_mir::mir::symbol_liveness::{Resolution, dead_after_inlining, live_symbols};
use std::collections::HashSet;
use std::hash::BuildHasher;

/// The pass, under upstream's flag spelling.
pub const ELIMINATE_DEAD_SYMBOLS: ProgramPass = ProgramPass {
    name: "eliminate-dead-symbols",
    run: eliminate_dead_symbols,
};

/// The pass over a concrete program, under the same spelling.
pub const ELIMINATE_DEAD_CONCRETE_SYMBOLS: ProgramPass = ProgramPass {
    name: "eliminate-dead-symbols",
    run: eliminate_dead_concrete_symbols,
};

/// Remove `program`'s functions and structs that neither its entry roots
/// nor `exports` reach, with their declarations, keeping the rest in order.
///
/// A live function makes live every symbol its body or declaration names,
/// every member of its overload family, every function nested in it and
/// the one it is nested in, the
/// destructor of every struct its drops may tear down
/// ([`destroyed_structs`]), and the copy and move constructors of every
/// struct it may copy or move ([`relocated_structs`]), as upstream's
/// destructor and copy/move insertion leaves a call to each at its site. A
/// live struct makes live every symbol its declaration names and its other
/// methods: the elaborator reaches a struct's constructors, display, hash,
/// and trait-requirement methods from its type alone, as upstream nests a
/// struct's members under its symbol. A body that drops, copies, or moves a
/// value of a type only an instantiation resolves, or a program that
/// imports bodies the walk cannot see, keeps every live struct's
/// destructor, copy, and move constructors.
pub fn eliminate_dead_symbols(program: &mut MirProgram, exports: &[String]) {
    eliminate(program, exports, Resolution::Generic);
}

/// [`eliminate_dead_symbols`] over the elaborator's concrete output.
///
/// Every call there names its callee, so a method, a constructor, or an
/// overload nothing names goes, as upstream's `EliminateDeadSymbols` after
/// elaboration removes any symbol nothing references. A live struct keeps
/// only the lifecycle members its member table names that a live body's
/// drops, copies, and moves run with no call naming them, the one lookup
/// by type the backends make.
pub fn eliminate_dead_concrete_symbols(program: &mut MirProgram, exports: &[String]) {
    eliminate(program, exports, Resolution::Concrete);
}

/// Erase each function of the concrete `program` that upstream's
/// `AutomaticInline` erases once its walk ends (`isFunctionDead`).
///
/// Its declaration and its member-table entries go with it, and the rest
/// keep their order. Returns, for each function `program` held, whether it
/// stays.
///
/// A function is dead when it is no entry root and no symbol of `roots`,
/// a `call` named it when the walk began (`called`), nothing but a direct
/// call names it (`collectNonCallReferencedSymbols`), and no call reaches
/// it from a function that stays: every call of it was inlined
/// (`isAllInlined`), or only dead functions keep one. A body's drops,
/// copies, and moves name the destructor and constructors they run with
/// no call naming them, as for [`eliminate_dead_concrete_symbols`], whose
/// later run over the same program removes each function erased here.
pub fn erase_dead_functions<S: BuildHasher>(
    program: &mut MirProgram,
    called: &HashSet<String, S>,
    roots: &[String],
) -> Vec<bool> {
    let dead = dead_after_inlining(program, called, roots);
    let kept = program
        .functions
        .iter()
        .map(|(name, _)| !dead.contains(name))
        .collect();
    let instructions = remove_functions(program, &dead);
    timing::count("dead_inlined_functions", dead.len() as u64);
    timing::count("dead_inlined_instructions", instructions as u64);
    kept
}

fn eliminate(program: &mut MirProgram, exports: &[String], resolution: Resolution) {
    let (live, live_structs) = live_symbols(program, exports, resolution);
    let dead: HashSet<String> = program
        .functions
        .iter()
        .map(|(name, _)| name)
        .filter(|name| !live.contains(*name))
        .cloned()
        .collect();
    let instructions = remove_functions(program, &dead);
    let declarations = &mut program.declarations;
    let structs = declarations.structs.len();
    declarations
        .structs
        .retain(|declaration| live_structs.contains(&declaration.name));
    timing::count("dead_functions", dead.len() as u64);
    timing::count("dead_instructions", instructions as u64);
    timing::count(
        "dead_structs",
        (structs - declarations.structs.len()) as u64,
    );
}

/// Remove from `program` each function of `dead`, its declaration, and
/// each member-table entry naming it; returns how many instructions the
/// removed bodies held.
fn remove_functions(program: &mut MirProgram, dead: &HashSet<String>) -> usize {
    let mut instructions = 0;
    program.functions.retain(|(name, function)| {
        let keep = !dead.contains(name);
        if !keep {
            instructions += function.instruction_count();
        }
        keep
    });
    let declarations = &mut program.declarations;
    declarations
        .functions
        .retain(|declaration| !dead.contains(&declaration.lowered_name));
    for declaration in &mut declarations.structs {
        declaration
            .members
            .retain(|entry| !dead.contains(&entry.symbol));
    }
    instructions
}
