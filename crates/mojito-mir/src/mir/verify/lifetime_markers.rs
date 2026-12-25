//! The rule of the lifetime markers a lowered body holds.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use crate::mir::instruction_regions;

/// The findings of `function`, named `name`, on its lifetime markers, as
/// upstream's `verifyLifetimeMarker` checks a
/// `pop.stack_alloc.lifetime.start` or `.end`: each operand is the result
/// of a `pop.stack_allocation` of the body, and none repeats. Only a
/// lowered body holds an allocation, so only one holds a marker.
pub(super) fn verify_lifetime_markers(
    name: &str,
    function: &MirFunction,
    errors: &mut Vec<String>,
) {
    fn walk(
        block: &MirBlock,
        allocations: &mut HashSet<u32>,
        markers: &mut Vec<(&'static str, Vec<Reg>)>,
    ) {
        for instruction in &block.instrs {
            match &**instruction {
                MirInstr::StackAllocation { dest, .. } => {
                    allocations.insert(dest.0);
                }
                MirInstr::StackAllocLifetimeStart { values }
                | MirInstr::StackAllocLifetimeEnd { values } => markers.push((
                    crate::mir::instruction_mnemonic(instruction),
                    values.clone(),
                )),
                _ => {}
            }
            for region in instruction_regions(instruction) {
                walk(region, allocations, markers);
            }
        }
    }
    let mut allocations = HashSet::new();
    let mut markers = Vec::new();
    walk(&function.body, &mut allocations, &mut markers);
    for (op, values) in markers {
        let mut seen = HashSet::new();
        for value in values {
            if !allocations.contains(&value.0) {
                errors.push(format!(
                    "MIR function '{name}': {op} operand %r{} is no pop.stack_allocation",
                    value.0
                ));
            } else if !seen.insert(value.0) {
                errors.push(format!(
                    "MIR function '{name}': {op} names %r{} twice",
                    value.0
                ));
            }
        }
    }
}
