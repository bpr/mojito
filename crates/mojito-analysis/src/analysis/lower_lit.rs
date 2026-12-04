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
//! `var.declare` stays. It is `lit.var.decl`, which upstream lowers to a
//! stack allocation rather than erasing, and `mem-2-reg` reads it as the
//! point where a slot declared in a loop is uninitialized again.
//!
//! `pointer.take` and `pointer.destroy` are upstream's `lit.load.consume`,
//! which `LowerLIT` makes a plain load: this pass lowers each to a
//! `ref.read` through an untracked `!lit.ref`, and a destroy's destructor
//! to its call ([`mojito_mir::mir::lower_pointer_consumes`]), once the
//! ownership analysis and drop elaboration have read them. A destroy of a
//! symbolic element stays for the elaborator, which names its destructor
//! per instance and lowers it then; concrete verification refuses either
//! op, and neither backend runs one.
//!
//! A `scalar.cast` to `Bool`, the truthiness test of a scalar, is the
//! `@always_inline("builtin")` `__bool__` upstream inlines as it emits the
//! call: this pass writes that body ([`mojito_mir::mir::lower_scalar_truth`]),
//! a compare against zero, a literal's folded constant, or a `Bool` itself.
//! A test of a symbolic `Scalar[dtype]` stays for the elaborator, which
//! lowers it per instance; concrete verification refuses the op.

use super::pre_elaboration::BodyPass;
use mojito_common::timing;
use mojito_mir::mir::{
    ConsumeJudge, MirBlock, MirDeclarations, MirFunction, MirInstr, instruction_regions_mut,
    lower_pointer_consumes, lower_scalar_truth,
};
use std::collections::HashSet;

/// The pass, under upstream's name for the lowering it is part of.
pub const LOWER_LIT: BodyPass = BodyPass {
    name: "lower-lit",
    run: lower_lit,
};

/// Erase the lifetime-only markers of `function` and lower its consuming
/// pointer loads, its regions included.
///
/// The markers are `lifetime.keep_alive`, `loans.establish`,
/// `interiors.invalidate`, `ownership.mark_initialized`,
/// `ownership.mark_destroyed`, and `consume.var`; each `pointer.take` and `pointer.destroy`
/// becomes the load upstream's `LowerLIT` leaves
/// ([`lower_pointer_consumes`]), and each scalar's truth test the
/// `__bool__` body it stands for ([`lower_scalar_truth`]). The erased loan and interior markers' registers lose their types and
/// spans, and registers are not renumbered. Returns whether any
/// instruction was erased or lowered.
pub fn lower_lit(_name: &str, function: &mut MirFunction, declarations: &MirDeclarations) -> bool {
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
    let lowered = lower_pointer_consumes(
        function,
        &ConsumeJudge {
            unconditional: &|destructor| {
                declarations
                    .function(destructor)
                    .is_none_or(|declaration| declaration.availability.is_empty())
            },
            register_passable: &|ty| declarations.register_passable(ty),
            runs_no_code: &|ty| declarations.drop_runs_no_code(ty),
            instance: false,
        },
    );
    let tested = lower_scalar_truth(function);
    erased > 0 || lowered > 0 || tested > 0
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
