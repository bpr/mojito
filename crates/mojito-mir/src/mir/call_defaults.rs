//! Omitted arguments of a removed parameter.
//!
//! A call writes the default of every argument it leaves out
//! ([`mojito_ir::call_defaults`]). A call of a generator without the
//! argument passes none, so the view of a body with its calls so rewritten
//! evaluates no default for it.

use crate::mir::verify::instruction_result_regs;
use crate::mir::{
    CALL_RESULT_SLOT, Const, MirBlock, MirDeclarations, MirFunction, MirInstr, instruction_regions,
    instruction_regions_mut, instruction_slots, terminator_regs_mut,
};
use mojito_hir::hir::VarId;
use mojito_symbol::symbol::{LiftedOwner, lifted_owner};
use mojito_types::param_expr::ParamKind;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Erase from `function` the evaluation of each default a call no longer
/// passes, and return the registers it defined.
///
/// `dropped` are the operands a rewrite of the body's calls took for their
/// callees' removed arguments, and `original` how many times the body read
/// each register before it. Upstream's `RemoveUnusedParams` rewrites such a
/// call to pass nothing for a removed argument, so the caller evaluates no
/// default for it. An operand only the call read goes with the lifted
/// default's application (`$default$f$x`) that defines it; one loaded from
/// the read temporary that value was bound to goes with the temporary:
/// its binding, its loads, and its destruction, every instruction that
/// only served it. A temporary whose destruction runs code stays, with its
/// default, as upstream's caller still destroys the value it evaluated, and
/// so does one whose destruction reaches a terminator, a region, or a slot
/// the inliner did not introduce.
pub fn erase_unpassed_defaults(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    dropped: &BTreeSet<u32>,
    original: &[u32],
) -> HashSet<u32> {
    let mut producers = HashMap::new();
    let mut bindings: HashMap<VarId, Vec<u32>> = HashMap::new();
    collect_producers(&function.body, function, &mut producers, &mut bindings);
    let once = |reg: u32| original.get(reg as usize) == Some(&1);
    let mut calls = HashSet::new();
    let mut slots = BTreeSet::new();
    let mut regs = HashSet::new();
    for &operand in dropped.iter().filter(|&&operand| once(operand)) {
        match producers.get(&operand) {
            Some(Producer::Default) => {
                calls.insert(operand);
            }
            Some(&Producer::Temporary(slot)) => {
                let Some(&[source]) = bindings.get(&slot).map(Vec::as_slice) else {
                    continue;
                };
                // A temporary whose destruction runs code keeps its value,
                // which the call's caller still destroys.
                let destroyed = function
                    .var_tys
                    .get(&slot)
                    .is_none_or(|ty| !declarations.drop_runs_no_code(ty));
                if destroyed
                    || !once(source)
                    || !matches!(producers.get(&source), Some(Producer::Default))
                {
                    continue;
                }
                if let Some((slice_slots, slice_regs)) = temporary_slice(function, slot, dropped) {
                    calls.insert(source);
                    slots.extend(slice_slots);
                    regs.extend(slice_regs);
                }
            }
            _ => {}
        }
    }
    let mut erased = HashSet::new();
    if calls.is_empty() {
        return erased;
    }
    erase_slice(&mut function.body, &slots, &regs, &calls, &mut erased);
    erased
}

/// What defines a register [`erase_unpassed_defaults`] may erase.
enum Producer {
    /// The compile-time application of a lifted default (`$default$f$x`).
    Default,
    /// A whole load, or the address, of a read temporary.
    Temporary(VarId),
}

/// Record in `producers` each register `block` and their regions define by
/// a [`Producer`], and in `bindings` each register a slot is bound to.
fn collect_producers(
    block: &MirBlock,
    function: &MirFunction,
    producers: &mut HashMap<u32, Producer>,
    bindings: &mut HashMap<VarId, Vec<u32>>,
) {
    for instruction in &block.instrs {
        match &**instruction {
            MirInstr::Const {
                dest,
                k: Const::Param(application),
            } if matches!(
                application.kind(),
                ParamKind::Apply { function, .. }
                    if matches!(lifted_owner(function), Some(LiftedOwner::Default { .. }))
            ) =>
            {
                producers.insert(dest.0, Producer::Default);
            }
            MirInstr::LoadPlace { dest, place } | MirInstr::MakeRef { dest, place }
                if place.proj.is_empty()
                    && place.through.is_none()
                    && function
                        .var_names
                        .get(place.root as usize)
                        .is_some_and(|name| name.starts_with(CALL_RESULT_SLOT)) =>
            {
                producers.insert(dest.0, Producer::Temporary(place.root));
            }
            MirInstr::DefVar { var, src, .. } => bindings.entry(*var).or_default().push(src.0),
            _ => {}
        }
        for region in instruction_regions(instruction) {
            collect_producers(region, function, producers, bindings);
        }
    }
}

/// The slots and registers that serve only the read temporary `slot`, once
/// the call took the loads of it among `dropped`: an instruction naming one
/// of the slots or reading one of the registers serves it, and its slots
/// and its results but the dropped ones join. `None` when a region's
/// instruction or a terminator would serve it, or a slot other than `slot`
/// the inliner did not introduce would join.
fn temporary_slice(
    function: &mut MirFunction,
    slot: VarId,
    dropped: &BTreeSet<u32>,
) -> Option<(BTreeSet<VarId>, HashSet<u32>)> {
    let mut slice = Slice {
        names: &function.var_names,
        dropped,
        slots: BTreeSet::from([slot]),
        regs: HashSet::new(),
    };
    loop {
        let before = (slice.slots.len(), slice.regs.len());
        slice.grow(&mut function.body)?;
        if (slice.slots.len(), slice.regs.len()) == before {
            return Some((slice.slots, slice.regs));
        }
    }
}

/// The slots and registers [`temporary_slice`] grows.
struct Slice<'a> {
    names: &'a [String],
    dropped: &'a BTreeSet<u32>,
    slots: BTreeSet<VarId>,
    regs: HashSet<u32>,
}

impl Slice<'_> {
    /// Add what each instruction of `blocks` serving the slice names and
    /// defines; `None` when the slice cannot be erased.
    fn grow(&mut self, block: &mut MirBlock) -> Option<()> {
        for instruction in &mut block.instrs {
            let named = instruction_slots(instruction);
            let serves = named.iter().any(|slot| self.slots.contains(slot))
                || register_operands(instruction)
                    .iter()
                    .any(|reg| self.regs.contains(reg));
            if !instruction_regions(instruction).is_empty() {
                if serves {
                    return None;
                }
                for region in instruction_regions_mut(instruction) {
                    self.grow(region)?;
                }
                continue;
            }
            if !serves {
                continue;
            }
            for slot in named {
                let introduced = self
                    .names
                    .get(slot as usize)
                    .is_some_and(|name| name.contains("$inline"));
                if !self.slots.contains(&slot) && !introduced {
                    return None;
                }
                self.slots.insert(slot);
            }
            let mut results = Vec::new();
            instruction_result_regs(instruction, &mut results);
            self.regs.extend(
                results
                    .into_iter()
                    .map(|reg| reg.0)
                    .filter(|reg| !self.dropped.contains(reg)),
            );
        }
        if terminator_regs_mut(&mut block.term)
            .iter()
            .any(|reg| self.regs.contains(&reg.0))
        {
            return None;
        }

        Some(())
    }
}

/// Remove from `blocks` and their regions each instruction serving the
/// slice `slots` and `regs` and each defining only `calls`, recording their
/// results in `erased`, and every cleanup entry of a slot in `slots`.
fn erase_slice(
    block: &mut MirBlock,
    slots: &BTreeSet<VarId>,
    regs: &HashSet<u32>,
    calls: &HashSet<u32>,
    erased: &mut HashSet<u32>,
) {
    block.instrs.retain_mut(|instruction| {
        if !instruction_regions(instruction).is_empty() {
            for region in instruction_regions_mut(instruction) {
                erase_slice(region, slots, regs, calls, erased);
            }
            return true;
        }
        let mut results = Vec::new();
        instruction_result_regs(instruction, &mut results);
        let serves = instruction_slots(instruction)
            .iter()
            .any(|slot| slots.contains(slot))
            || register_operands(instruction)
                .iter()
                .any(|reg| regs.contains(reg))
            || (!results.is_empty() && results.iter().all(|reg| calls.contains(&reg.0)));
        if serves {
            erased.extend(results.iter().map(|reg| reg.0));
        }
        !serves
    });
}

/// The registers `instruction` reads, as [`crate::mir::count_register_reads`]
/// counts them: every register it names but its own results.
fn register_operands(instruction: &mut MirInstr) -> Vec<u32> {
    crate::mir::instruction_read_regs_mut(instruction)
        .into_iter()
        .map(|reg| reg.0)
        .collect()
}
