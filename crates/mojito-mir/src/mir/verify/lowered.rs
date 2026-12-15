//! The verifier of lowered MIR: concrete MIR after `lower-memory`, which
//! holds no variable slot and no place, as upstream's IR holds none after
//! `LowerLIT`. Each function binds its parameters to entry registers, and
//! every access to memory is a `pop.stack_allocation`, a GEP, a
//! `pop.load`, or a `pop.store`, typed as [`verify_lowered_memory`]
//! checks.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use crate::mir::{ErrorSlot, instruction_regions, instruction_slots};

/// Every finding of `program` as lowered MIR.
///
/// A finding is a function that keeps a slot table, binds no entry register per parameter, or holds an op that
/// names a slot or a place, and each lowered memory op or pointer retype
/// that is mistyped.
pub fn verify_lowered(program: &MirProgram) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, function) in &program.functions {
        verify_lowered_function(name, function, &program.declarations, &mut errors);
    }
    errors
}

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
                    crate::mir::text::instruction_mnemonic(instruction),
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

/// [`verify_lowered`] for one function `name` of a program whose
/// declarations are `declarations`.
fn verify_lowered_function(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    errors: &mut Vec<String>,
) {
    let prefix = format!("MIR function '{name}'");
    if function.n_vars != 0 || !function.var_tys.is_empty() || !function.ref_bindings.is_empty() {
        errors.push(format!("{prefix} keeps {} variable slots", function.n_vars));
    }
    if function.entry_regs.len() != function.n_params {
        errors.push(format!(
            "{prefix} binds {} entry registers for {} parameters",
            function.entry_regs.len(),
            function.n_params
        ));
    }
    if matches!(function.error_slot, Some(ErrorSlot::Var(_))) {
        errors.push(format!("{prefix} raises out through a variable slot"));
    }
    let context = RegionContext {
        signature: declarations.signature(name),
        regions: vec![RegionKind::Function],
        protected: false,
        asserted: false,
    };
    let cx = InstrCx {
        name,
        prefix: &prefix,
        function,
        declarations,
        context: &context,
    };
    verify_lowered_block(&cx, &function.body, errors);
}

/// The findings of `block` and its regions.
fn verify_lowered_block(cx: &InstrCx<'_>, block: &MirBlock, errors: &mut Vec<String>) {
    for instruction in &block.instrs {
        let op = crate::mir::text::instruction_mnemonic(instruction);
        if slot_op(instruction) || !instruction_places(instruction).is_empty() {
            errors.push(format!(
                "{}: {op} names a variable slot or a place, which lowered MIR holds none of",
                cx.prefix
            ));
        } else if !instruction_slots(instruction).is_empty() {
            errors.push(format!(
                "{}: {op} names a variable slot, which lowered MIR holds none of",
                cx.prefix
            ));
        }
        match &**instruction {
            MirInstr::StackAllocation { .. }
            | MirInstr::GlobalConstant { .. }
            | MirInstr::StructGep { .. }
            | MirInstr::PopLoad { .. }
            | MirInstr::PopStore { .. }
            | MirInstr::VariantBitcast { .. }
            | MirInstr::VariantDiscrGep { .. } => verify_lowered_memory(cx, instruction, errors),
            MirInstr::PointerConvert { dest, value } => {
                verify_pointer_convert(cx, *dest, *value, errors);
            }
            MirInstr::PointerBitcast { dest, value } => {
                verify_pointer_bitcast(cx, *dest, *value, errors);
            }
            _ => {}
        }
        for region in instruction_regions(instruction) {
            verify_lowered_block(cx, region, errors);
        }
    }
}

/// Whether `instruction` is an op on a variable slot or a reference,
/// which `lower-memory` lowers to loads and stores.
const fn slot_op(instruction: &MirInstr) -> bool {
    matches!(
        instruction,
        MirInstr::DeclareVar { .. }
            | MirInstr::DefVar { .. }
            | MirInstr::UseVar { .. }
            | MirInstr::DropVar { .. }
            | MirInstr::ConsumeVar { .. }
            | MirInstr::KeepAlive { .. }
            | MirInstr::MakeRef { .. }
            | MirInstr::ReadRef { .. }
            | MirInstr::WriteRef { .. }
            | MirInstr::EstablishLoans { .. }
            | MirInstr::InvalidateInteriors { .. }
    ) || matches!(instruction, MirInstr::MakeClosure { captures, .. } if !captures.is_empty())
}
