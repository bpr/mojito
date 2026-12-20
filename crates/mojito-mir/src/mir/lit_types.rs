//! `lower-lit`'s type phase, upstream's `LITLowerer::lowerLITTypes`, over
//! a program's bodies once its op phase ([`super::lower_lit_ops`]) has run.
//!
//! The phase lowers memory: each body's slots, places, and references
//! become stack allocations, GEPs, loads, and stores
//! ([`super::lower_parametric_functions_memory`]); the destroys that
//! lowering writes for a slot's drop are lowered as the op phase lowers a
//! `lit.load.consume` ([`super::lower_lit_consumes`]); and each copy and
//! move naming its constructor is its call, each that runs no code the
//! value itself ([`forward_trivial_copies_and_moves`]).
//!
//! The dialects' copy of the phase is `mojito_dialect`'s
//! `transforms::lower_lit_types`, which this one is the oracle of.

use super::{
    MirBlock, MirDeclarations, MirFunction, MirInstr, forward_trivial_lifecycles,
    instruction_regions, lower_copies_and_moves, lower_lit_consumes,
    lower_parametric_function_memory, lower_parametric_functions_memory, pass_result_slots,
    retire_unnamed_registers,
};

/// Upstream's `lowerLITTypes` over `functions`, whose op phase has run.
///
/// Each body's memory is lowered ([`lower_parametric_functions_memory`]),
/// the destroys that lowering writes called, and each copy and move
/// naming its constructor called ([`forward_trivial_copies_and_moves`]).
/// Returns the index of each body changed, ascending.
pub fn lower_lit_types(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
) -> Vec<usize> {
    let mut changed = lower_parametric_functions_memory(functions, declarations);
    for &at in &changed {
        lower_memory_destroys(&mut functions[at].1, declarations);
    }
    changed.extend(
        functions
            .iter_mut()
            .enumerate()
            .filter_map(|(at, (_, function))| {
                forward_trivial_copies_and_moves(function, declarations).then_some(at)
            }),
    );
    changed.sort_unstable();
    changed.dedup();
    for &at in &changed {
        retire_unnamed_registers(&mut functions[at].1);
    }
    changed
}

/// [`lower_lit_types`] for the one body `function`, named `name`, of an
/// imported package, as the package seam finishes it.
pub fn lower_lit_function_types(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) {
    if lower_parametric_function_memory(name, function, declarations) {
        lower_memory_destroys(function, declarations);
    }
    _ = forward_trivial_copies_and_moves(function, declarations);
    retire_unnamed_registers(function);
}

/// Call or forward each copy and move of `function`, returning whether any
/// changed.
///
/// Each naming its constructor becomes the constructor's call
/// ([`lower_copies_and_moves`]), and each that runs no code in any instance
/// the value itself ([`forward_trivial_lifecycles`]), as upstream's copy
/// and move insertion leaves the call, or a trivially copyable or movable
/// value. It runs after the memory lowering, which makes a use drop elaboration
/// kept (a moved collector a call spreads, `TString(*args^)`) a
/// `value.move`; before it, a copy follows the `ref.read` the ownership
/// analysis and drop elaboration read it by.
pub fn forward_trivial_copies_and_moves(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) -> bool {
    let named = named_lifecycle_sites(&function.body);
    lower_copies_and_moves(function, &|name| declarations.function(name), true);
    pass_result_slots(function, declarations);
    let called = named != named_lifecycle_sites(&function.body);
    forward_trivial_lifecycles(function, declarations) > 0 || called
}

/// Lower each storage destroy the memory lowering wrote into `function`
/// for a slot's drop ([`lower_lit_consumes`]), so a lowered body holds
/// its destructor's call or the `Deinitable` witness's.
fn lower_memory_destroys(function: &mut MirFunction, declarations: &MirDeclarations) {
    _ = lower_lit_consumes(function, declarations, true);
}

/// How many `value.copy` and `value.move` of `block` and its regions name
/// their constructor.
fn named_lifecycle_sites(block: &MirBlock) -> usize {
    block
        .instrs
        .iter()
        .map(|instruction| {
            usize::from(matches!(
                &**instruction,
                MirInstr::CopyValue {
                    constructor: Some(_),
                    ..
                } | MirInstr::MoveValue {
                    constructor: Some(_),
                    ..
                }
            )) + instruction_regions(instruction)
                .into_iter()
                .map(named_lifecycle_sites)
                .sum::<usize>()
        })
        .sum()
}
