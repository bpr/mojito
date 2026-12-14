//! `lower-lit`: the part of upstream's `LowerLIT` that MIR has, run on
//! each body right after drop elaboration.
//!
//! Upstream's `LITLowerer::lowerLITOps` erases the ownership ops "used
//! internally by the frontend and ownership lowering, but … not needed after
//! that", `lit.ownership.use` among them: a no-op use that keeps a value
//! alive, which is MIR's `lifetime.keep_alive`. Upstream has no op for a
//! loan or for interior invalidation at all, since that state lives inside
//! `CheckLifetimes`; MIR's `loans.establish` and `interiors.invalidate`
//! carry it to the ownership analysis and drop elaboration, which together
//! are MIR's lifetime check, and end here too. A `ref` binding's slot
//! already holds its handle (`ref.make` then `var.store`), as upstream's
//! `lit.ref` value does, so no loan op is left to define it.
//! `ownership.mark_initialized` and `ownership.mark_destroyed` are
//! upstream's `lit.ownership.mark_initialized` and
//! `lit.ownership.mark_destroyed`, which this pass erases too: they told the
//! lifetime check where a value began and where a value or a part ended,
//! and nothing is left to do at run time, since drop elaboration has
//! destroyed each live value statically. `consume.var` is the exit
//! `mark_destroyed` of a `deinit` parameter or pack whose parts drop
//! elaboration destroyed, and goes with them. A call's `deinit` receiver
//! needs no marker, as the call consumes it in place. Below this pass none
//! of the six markers is legal: concrete verification refuses one, and so
//! do both backends.
//!
//! `var.declare` is `lit.var.decl`, which upstream lowers to a stack
//! allocation rather than erasing: the memory lowering below allocates
//! the slot there.
//!
//! `pointer.take` and `pointer.destroy` are upstream's `lit.load.consume`,
//! which `LowerLIT` makes a plain load: this pass lowers each to a
//! `ref.read` through an untracked `!lit.ref`, and a destroy's destructor
//! to its call ([`mojito_mir::mir::lower_pointer_consumes`]), once the
//! ownership analysis and drop elaboration have read them, and again over
//! the destroys the memory lowering writes for a slot's drop. A destroy it
//! cannot call, of an element whose type only an instance decides or of
//! storage whose destroy names nothing, becomes the call of
//! `Deinitable.__deinit__`'s witness, which the elaborator folds per
//! instance. A lowered body holds neither op, which the verifier checks.
//!
//! A `scalar.cast` to `Bool`, the truthiness test of a scalar, is the
//! `@always_inline("builtin")` `__bool__` upstream inlines as it emits the
//! call: this pass writes that body ([`mojito_mir::mir::lower_scalar_truth`]),
//! a compare against zero, a literal's folded constant, or a `Bool` itself.
//! A test of a symbolic `Scalar[dtype]` stays for the elaborator, which
//! lowers it per instance; concrete verification refuses the op.
//!
//! `lit.ref.pack.create` becomes the `struct.create` of its element
//! references, as `LowerLIT` makes it a `kgen.struct.create` of the
//! elements' `!kgen.pointer`s; the register keeps its `!lit.ref.pack` type,
//! the literal struct of those references, and `lit.ref.pack.concat`
//! becomes `kgen.struct.concat` of its operands, keeping its type too, which
//! the elaborator expands once its operands' lengths are bound. A pack's
//! element read is
//! already `struct.extract`, upstream's `kgen.struct.extract`, which MIR
//! lowering emits for `lit.ref.pack.extract` too.
//!
//! The rest of upstream's `LowerLIT`, its type phase (`lowerLITTypes`),
//! lowers memory: each body's slots, places, and references become stack
//! allocations, GEPs, loads, and stores
//! ([`lower_parametric_functions_memory`]), after the ops above, as
//! upstream's `lowerLITOps` runs before `lowerLITTypes`. So every pass
//! after `lower-lit`, the elaborator, and both backends read lowered
//! memory, at the program seam and at the package seam alike.
//!
//! [`LOWER_MEMORY`] is that lowering over concrete MIR, first in the
//! post-elaboration and mandatory pipelines and again before each backend
//! ([`mojito_mir::mir::lower_memory`]): it rebinds an instance's entry
//! registers its concrete types pass otherwise, as upstream's
//! `LowerCallingConventions` does, lowers the slots the elaborator wrote
//! into an instance, and lowers each compile-time application's fragment.

use super::pre_elaboration::BodiesPass;
use mojito_common::timing;
use mojito_mir::mir::{
    ConsumeJudge, MirBlock, MirDeclarations, MirFunction, MirInstr, forward_trivial_lifecycles,
    instruction_regions, instruction_regions_mut, lower_copies_and_moves, lower_drops,
    lower_functions_memory, lower_parametric_function_memory, lower_parametric_functions_memory,
    lower_pointer_consumes, lower_scalar_truth,
};
use std::collections::HashSet;

/// The pass, under upstream's name: [`lower_lit`] over a program's bodies.
pub const LOWER_LIT: BodiesPass = BodiesPass {
    name: "lower-lit",
    run: lower_lit,
};

/// `lower-memory` as a named pass, the first of the concrete pipelines.
///
/// It lowers the slots the elaborator wrote into an instance, and rebinds
/// each entry register its instance passes otherwise
/// ([`lower_functions_memory`]).
pub const LOWER_MEMORY: BodiesPass = BodiesPass {
    name: "lower-memory",
    run: lower_functions_memory,
};

/// Upstream's `LowerLIT` over `functions`, a program's bodies.
///
/// It runs right after drop elaboration: each body's lifetime-only ops are
/// erased and its LIT ops lowered ([`lower_lit_ops`]), then its memory lowered
/// ([`lower_parametric_functions_memory`]). Returns the index of each body
/// changed, ascending.
pub fn lower_lit(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
) -> Vec<usize> {
    let mut changed: Vec<usize> = functions
        .iter_mut()
        .enumerate()
        .filter_map(|(at, (_, function))| lower_lit_ops(function, declarations).then_some(at))
        .collect();
    let lowered = lower_parametric_functions_memory(functions, declarations);
    for &at in &lowered {
        lower_memory_destroys(&mut functions[at].1, declarations);
    }
    changed.extend(lowered);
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
    changed
}

/// [`lower_lit`] for the one body `function`, named `name`, of an imported
/// package, as the package seam finishes it.
pub fn lower_lit_function(name: &str, function: &mut MirFunction, declarations: &MirDeclarations) {
    lower_lit_ops(function, declarations);
    if lower_parametric_function_memory(name, function, declarations) {
        lower_memory_destroys(function, declarations);
    }
    _ = forward_trivial_copies_and_moves(function, declarations);
}

/// Upstream's `lowerLITOps` over `function`: erase its lifetime-only
/// markers and lower its consuming pointer loads, its regions included.
///
/// The markers are `lifetime.keep_alive`, `loans.establish`,
/// `interiors.invalidate`, `ownership.mark_initialized`,
/// `ownership.mark_destroyed`, and `consume.var`; each `pointer.take` and `pointer.destroy`
/// becomes the load upstream's `LowerLIT` leaves
/// ([`lower_pointer_consumes`]), and each scalar's truth test the
/// `__bool__` body it stands for ([`lower_scalar_truth`]), and each
/// `lit.ref.pack.create` a `struct.create` ([`lower_ref_packs`]). The
/// erased loan and interior markers' registers lose their types and spans,
/// and registers are not renumbered. Returns whether any instruction was
/// erased or lowered.
fn lower_lit_ops(function: &mut MirFunction, declarations: &MirDeclarations) -> bool {
    let mut erased_markers = HashSet::new();
    let erased = erase_markers(&mut function.body, &mut erased_markers);
    function
        .reg_types
        .retain(|reg, _| !erased_markers.contains(reg));
    function
        .spans
        .0
        .retain(|reg, _| !erased_markers.contains(reg));
    timing::count("erased_lifetime_markers", erased as u64);
    // Drop elaboration called each drop naming its destructor; one a
    // body read from text still names is called here, so the memory
    // lowering below makes no named death.
    let called = named_drops(&function.body);
    if called > 0 {
        lower_drops(function, &|ty| declarations.register_passable(ty));
    }
    let lowered = consume_loads(function, declarations, false);
    let tested = lower_scalar_truth(function);
    let packs = lower_ref_packs(&mut function.body);
    erased > 0 || called > 0 || lowered > 0 || tested > 0 || packs > 0
}

/// Lower each storage destroy the memory lowering wrote into `function`
/// for a slot's drop ([`lower_pointer_consumes`]), so a lowered body holds
/// its destructor's call or the `Deinitable` witness's.
fn lower_memory_destroys(function: &mut MirFunction, declarations: &MirDeclarations) {
    _ = consume_loads(function, declarations, true);
}

/// [`lower_pointer_consumes`] over `function`, a body `lower-lit` lowers,
/// its memory already `lowered` or not: how many went.
fn consume_loads(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    lowered: bool,
) -> usize {
    lower_pointer_consumes(
        function,
        &ConsumeJudge {
            register_passable: &|ty| declarations.register_passable(ty),
            runs_no_code: &|ty| declarations.drop_runs_no_code(ty),
            instance: false,
            lowered,
        },
    )
}

/// How many drops of `block` and its regions name their destructor.
fn named_drops(block: &MirBlock) -> usize {
    block
        .instrs
        .iter()
        .map(|instruction| {
            usize::from(matches!(
                instruction,
                MirInstr::DropVar {
                    destructor: Some(_),
                    ..
                } | MirInstr::DropPlace {
                    destructor: Some(_),
                    ..
                } | MirInstr::Drop {
                    destructor: Some(_),
                    ..
                }
            )) + instruction_regions(instruction)
                .into_iter()
                .map(named_drops)
                .sum::<usize>()
        })
        .sum()
}

/// Make each copy and move of `function` naming its constructor the
/// constructor's call ([`lower_copies_and_moves`]), and each that runs no
/// code in any instance the value itself ([`forward_trivial_lifecycles`]),
/// as upstream's copy and move insertion leaves the call, or a trivially
/// copyable or movable value. Returns whether any changed.
///
/// It runs after the memory lowering, which makes a use drop elaboration
/// kept (a moved collector a call spreads, `TString(*args^)`) a
/// `value.move`; before it, a copy follows the `ref.read` the ownership
/// analysis and drop elaboration read it by.
fn forward_trivial_copies_and_moves(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) -> bool {
    let named = named_lifecycle_sites(&function.body);
    lower_copies_and_moves(function, &|name| declarations.function(name), true);
    let called = named != named_lifecycle_sites(&function.body);
    forward_trivial_lifecycles(function, declarations) > 0 || called
}

/// How many `value.copy` and `value.move` of `block` and its regions name
/// their constructor.
fn named_lifecycle_sites(block: &MirBlock) -> usize {
    block
        .instrs
        .iter()
        .map(|instruction| {
            usize::from(matches!(
                instruction,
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

/// Erase the lifetime-only markers of `block` and its regions, adding
/// each erased marker register to `erased_markers`, and return how many
/// instructions went.
fn erase_markers(block: &mut MirBlock, erased_markers: &mut HashSet<u32>) -> usize {
    let before = block.instrs.len();
    block.instrs.retain(|instruction| match instruction {
        MirInstr::KeepAlive { .. }
        | MirInstr::MarkInitialized { .. }
        | MirInstr::MarkDestroyed { .. }
        | MirInstr::ConsumeVar { .. } => false,
        MirInstr::EstablishLoans { marker, .. } | MirInstr::InvalidateInteriors { marker, .. } => {
            erased_markers.insert(marker.0);
            false
        }
        _ => true,
    });
    let nested: usize = block
        .instrs
        .iter_mut()
        .flat_map(instruction_regions_mut)
        .map(|region| erase_markers(region, erased_markers))
        .sum();
    before - block.instrs.len() + nested
}

/// Make each `lit.ref.pack.create` of `block` and its regions the
/// `struct.create` of its element references, and each
/// `lit.ref.pack.concat` the `kgen.struct.concat` of its operands, and
/// return how many were.
fn lower_ref_packs(block: &mut MirBlock) -> usize {
    let mut lowered = 0;
    for instruction in &mut block.instrs {
        match instruction {
            MirInstr::MakeRefPack { dest, elems } => {
                *instruction = MirInstr::MakeStruct {
                    dest: *dest,
                    fields: std::mem::take(elems),
                };
                lowered += 1;
            }
            MirInstr::ConcatRefPack { dest, packs } => {
                *instruction = MirInstr::StructConcat {
                    dest: *dest,
                    structs: std::mem::take(packs),
                };
                lowered += 1;
            }
            _ => {}
        }
        lowered += instruction_regions_mut(instruction)
            .into_iter()
            .map(lower_ref_packs)
            .sum::<usize>();
    }
    lowered
}
