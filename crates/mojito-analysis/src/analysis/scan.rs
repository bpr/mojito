//! Shared MIR scans: per-instruction variable uses/defs/moves and deep
//! instruction walks.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
pub(super) use mojito_mir::mir::value_set::{DenseSet, droppable_root};
use mojito_mir::mir::{
    OperandAddresses, call_operands, capture_accesses, instruction_regions, instruction_regions_mut,
};

/// The variables a MIR instruction reads, each paired with a nearby result
/// register (for a diagnostic span). Covers direct reads (`UseVar`), place roots
/// (`Store`/`LoadPlace`/a `mut self` receiver — so a write *through* a moved value
/// is caught too), and the `for` iterator variable.
pub(super) fn var_uses(i: &MirInstr, addresses: &OperandAddresses) -> Vec<(VarId, Reg)> {
    instruction_uses(i, addresses)
        .into_iter()
        .flat_map(|(used, reg)| match used {
            Used::Var(var) => vec![(var, reg)],
            Used::Place(place) => place_loan_uses(place, reg),
        })
        .collect()
}

/// One read of an instruction: a variable, or a place, which reads its root
/// and the reference it is reached through.
pub(super) enum Used<'a> {
    Var(VarId),
    Place(&'a MirPlace),
}

/// What a MIR instruction reads ([`var_uses`]), each place whole, each
/// paired with a nearby result register. A call operand's place is the
/// storage `addresses` says it addresses.
pub(super) fn instruction_uses<'a>(
    i: &'a MirInstr,
    addresses: &'a OperandAddresses,
) -> Vec<(Used<'a>, Reg)> {
    match i {
        MirInstr::EstablishLoans { loans, marker, .. } => loans
            .iter()
            .map(|loan| (Used::Place(&loan.place), *marker))
            .collect(),
        MirInstr::MakeRef { dest, place } => vec![(Used::Place(place), *dest)],
        MirInstr::MakeClosure { dest, captures, .. } => captures
            .iter()
            .map(|capture| (Used::Place(&capture.place), *dest))
            .collect(),
        MirInstr::UseVar { dest, var, .. } => vec![(Used::Var(*var), *dest)],
        MirInstr::KeepAlive { var } => vec![(Used::Var(*var), Reg(0))],
        MirInstr::MovePlace { dest, place } => vec![(Used::Place(place), *dest)],
        MirInstr::Store { place, src } => vec![(Used::Place(place), *src)],
        MirInstr::StoreRef { place, reference } => vec![(Used::Place(place), *reference)],
        MirInstr::LoadPlace { dest, place } => vec![(Used::Place(place), *dest)],
        MirInstr::DropPlace { place, .. }
        | MirInstr::MarkInitialized { place }
        | MirInstr::MarkDestroyed { place } => vec![(Used::Place(place), Reg(0))],
        // A call reads the storage each by-address operand addresses, as
        // upstream's `lit.call` uses its `!lit.ref` operands, so those slots
        // stay alive through the call. (Interior stale-use checking
        // deliberately does not count this as a second value read.)
        MirInstr::Call { dest, .. }
        | MirInstr::CallIndirect { dest, .. }
        | MirInstr::MethodCall { dest, .. }
        | MirInstr::CallParam { dest, .. }
        | MirInstr::Index { dest, .. }
        | MirInstr::MultiIndex { dest, .. }
        | MirInstr::MultiSet { value: dest, .. } => {
            let mut uses = call_operands(i)
                .iter()
                .filter_map(|operand| addresses.address(operand))
                .map(|place| (Used::Place(place), *dest))
                .collect::<Vec<_>>();
            uses.extend(
                capture_accesses(i)
                    .iter()
                    .map(|access| (Used::Var(access.root), *dest)),
            );
            uses
        }
        // A `try` reads every variable its sub-regions read, at any depth:
        // the outer liveness must treat it as one big use, so a value used
        // only inside the `try` is not dropped *before* it.
        MirInstr::Try { .. } => {
            let mut uses = Vec::new();
            for region in instruction_regions(i) {
                for_each_instr_deep(region, &mut |instr| {
                    if !matches!(instr, MirInstr::Try { .. }) {
                        uses.extend(
                            var_uses(instr, addresses)
                                .into_iter()
                                .map(|(var, reg)| (Used::Var(var), reg)),
                        );
                    }
                });
            }
            uses
        }
        _ => Vec::new(),
    }
}

pub(super) fn place_loan_uses(place: &MirPlace, reg: Reg) -> Vec<(VarId, Reg)> {
    let mut uses = vec![(place.root, reg)];
    if let Some(reference) = place.through {
        uses.push((reference, reg));
    }
    uses
}

/// The variable a MIR instruction writes (a `DefVar`), if any.
pub(super) const fn var_def(i: &MirInstr) -> Option<VarId> {
    match i {
        MirInstr::DefVar { var, .. } => Some(*var),
        _ => None,
    }
}

/// `EstablishLoans` starts the reference's analytical live range, but it does not
/// overwrite the runtime handle already stored by `DefVar`.
pub(super) const fn loan_liveness_def(i: &MirInstr) -> Option<VarId> {
    match i {
        MirInstr::EstablishLoans { reference, .. } => Some(*reference),
        _ => var_def(i),
    }
}

/// The variable transferred out by this instruction (a `^` move), if any — such a
/// variable is *not* dropped here (its value has moved to a new owner).
pub(super) fn vars_moved(i: &MirInstr, addresses: &OperandAddresses) -> Vec<VarId> {
    match i {
        MirInstr::UseVar { var, mode, .. } if mode.moves() => vec![*var],
        // A `deinit` parameter's or pack's end before the exit.
        MirInstr::ConsumeVar { var } => vec![*var],
        // A `deinit`-receiver call consumes its receiver slot (its fields
        // destroyed by the callee, whole-value `__deinit__` skipped), as
        // upstream's call consumes its `DeinitMem` operand; splicing an
        // ordinary drop as well would run the destructor the named
        // destructor replaced.
        MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } | MirInstr::Call { .. } => {
            i.consumed_receiver_slot(addresses).into_iter().collect()
        }
        // A whole slot marked destroyed has handed its value on through a
        // pointer (an owned `VariadicList`'s element).
        MirInstr::MarkDestroyed { place } if place.is_whole_root() => vec![place.root],
        // A move of a slot's whole value, through `Rebind` steps that
        // name the same storage at another type (an argument of a
        // conditional type moved as its arm's), moves the slot.
        MirInstr::MovePlace { place, .. } if place.is_whole_root() && place.through.is_none() => {
            vec![place.root]
        }
        _ => Vec::new(),
    }
}

/// Whether this instruction is a nested `try`, whose regions may raise
/// outward: a walk that does not enter it seeds the raise channel here. A
/// raising call raises through its error region's `raise` terminator.
pub(super) const fn raises_to_handler(instr: &MirInstr) -> bool {
    matches!(instr, MirInstr::Try { .. })
}

/// The values a block's terminator hands on: those an arm yields.
pub(super) fn handed_values(term: &MirTerm) -> &[Reg] {
    match term {
        MirTerm::Yield(values) | MirTerm::ComptimeYield(values) => values,
        _ => &[],
    }
}

/// Visit every instruction under `blocks`, recursing into every region op's
/// regions.
pub(super) fn for_each_instr_deep(block: &MirBlock, visit: &mut impl FnMut(&MirInstr)) {
    for instr in &block.instrs {
        visit(instr);
        for region in instruction_regions(instr) {
            for_each_instr_deep(region, visit);
        }
    }
}

/// Visit `block` and every block of every region under it.
pub(super) fn for_each_block_deep<'a>(block: &'a MirBlock, visit: &mut impl FnMut(&'a MirBlock)) {
    visit(block);
    for instr in &block.instrs {
        for region in instruction_regions(instr) {
            for_each_block_deep(region, visit);
        }
    }
}

/// Visit every instruction under `blocks` outside any `try`: a `try` is
/// visited, its regions are not.
pub(super) fn for_each_instr_outside_try(block: &MirBlock, visit: &mut impl FnMut(&MirInstr)) {
    for instr in &block.instrs {
        visit(instr);
        if !matches!(&**instr, MirInstr::Try { .. }) {
            for region in instruction_regions(instr) {
                for_each_instr_outside_try(region, visit);
            }
        }
    }
}

/// Mutable counterpart of [`for_each_instr_deep`].
pub(super) fn for_each_instr_deep_mut(block: &mut MirBlock, visit: &mut impl FnMut(&mut MirInstr)) {
    for instr in &mut block.instrs {
        visit(instr);
        for region in instruction_regions_mut(instr) {
            for_each_instr_deep_mut(region, visit);
        }
    }
}
