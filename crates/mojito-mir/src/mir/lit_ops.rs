//! `lower-lit`'s op phase, upstream's `LITLowerer::lowerLITOps`, over one
//! body right after drop elaboration.
//!
//! Upstream's op phase erases the ownership ops "used internally by the
//! frontend and ownership lowering, but … not needed after that", and
//! lowers the LIT ops that need no type lowering. Here that is:
//!
//! - the lifetime-only markers erased: `lifetime.keep_alive`
//!   (`lit.ownership.use`), `loans.establish`, `interiors.invalidate`,
//!   `ownership.mark_initialized`, `ownership.mark_destroyed`, and
//!   `consume.var`;
//! - each drop still naming its destructor called ([`super::lower_drops`]);
//! - each `pointer.take` and `pointer.destroy`, upstream's
//!   `lit.load.consume`, the load `LowerLIT` leaves
//!   ([`super::lower_pointer_consumes`]);
//! - each scalar's truth test the `__bool__` body it stands for
//!   ([`super::lower_scalar_truth`]);
//! - each `lit.ref.pack.create` a `struct.create`, and each
//!   `lit.ref.pack.concat` a `kgen.struct.concat` ([`lower_ref_packs`]).
//!
//! The dialects' copy of the phase is `mojito_dialect`'s
//! `transforms::lower_lit_ops`, which this one is the oracle of.

use super::{
    ConsumeJudge, MirBlock, MirDeclarations, MirFunction, MirInstr, instruction_regions,
    instruction_regions_mut, lower_drops, lower_pointer_consumes, lower_scalar_truth,
};
use mojito_common::timing;

/// Upstream's `lowerLITOps` over `function`: erase its lifetime-only
/// markers and lower its LIT ops, its regions included.
///
/// Registers are not renumbered, and the erased ones keep their types and
/// spans until `retire_unnamed_registers` retires them. Returns whether
/// any instruction was erased or lowered.
pub fn lower_lit_ops(function: &mut MirFunction, declarations: &MirDeclarations) -> bool {
    let erased = erase_markers(&mut function.body);
    timing::count("erased_lifetime_markers", erased as u64);
    // Drop elaboration called each drop naming its destructor; one a
    // body read from text still names is called here, so the memory
    // lowering makes no named death.
    let called = named_drops(&function.body);
    if called > 0 {
        lower_drops(function, &|ty| declarations.register_passable(ty));
    }
    let lowered = lower_lit_consumes(function, declarations, false);
    let tested = lower_scalar_truth(function);
    let packs = lower_ref_packs(&mut function.body);
    erased > 0 || called > 0 || lowered > 0 || tested > 0 || packs > 0
}

/// [`lower_pointer_consumes`] over `function`, a body `lower-lit` lowers,
/// its memory already `lowered` or not, outside any instance: how many
/// went.
pub fn lower_lit_consumes(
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
                &**instruction,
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

/// Erase the lifetime-only markers of `block` and its regions, and return
/// how many instructions went.
fn erase_markers(block: &mut MirBlock) -> usize {
    let before = block.instrs.len();
    block.instrs.retain(|instruction| {
        !matches!(
            &**instruction,
            MirInstr::KeepAlive { .. }
                | MirInstr::MarkInitialized { .. }
                | MirInstr::MarkDestroyed { .. }
                | MirInstr::ConsumeVar { .. }
                | MirInstr::EstablishLoans { .. }
                | MirInstr::InvalidateInteriors { .. }
        )
    });
    let nested: usize = block
        .instrs
        .iter_mut()
        .flat_map(|op| instruction_regions_mut(op))
        .map(erase_markers)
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
        match &mut **instruction {
            MirInstr::MakeRefPack { dest, elems } => {
                **instruction = MirInstr::MakeStruct {
                    dest: *dest,
                    fields: std::mem::take(elems),
                };
                lowered += 1;
            }
            MirInstr::ConcatRefPack { dest, packs } => {
                **instruction = MirInstr::StructConcat {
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
