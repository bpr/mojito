//! `canonicalize`: upstream's `Canonicalizer`, MLIR's `canonicalize` pass,
//! which its pre-elaboration pipeline runs after `EliminateDeadSymbols`.
//!
//! This is its folding, region simplification, and dead-op erasure: an
//! instruction [`MirInstr::folded_constant`] folds over operands defined
//! once by a constant becomes that `const`, as MLIR's greedy driver applies
//! a `fold` that returns an attribute (through the replacement `sccp`
//! shares, `fold::replace_folded`), and every constant is materialized once
//! per value at its region's entry (`fold::materialize_constants`), as the
//! driver's `OperationFolder` leaves it; an instruction that folds to
//! one of its operands ([`MirInstr::forwarded_operand`], an identity
//! `value.copy`, or a copy of a closure, a struct of pointers), or a
//! pointer conversion of a conversion back to the first one's operand
//! type to that operand, is replaced by it in every reader, as MLIR's
//! greedy driver applies a `fold` that returns an operand, but for a
//! `!lit.ref` a call passes by address, whose type its passing is keyed
//! on, or a `ref` binding's slot holds, whose type it is, unless the
//! operand forwarded is of that very type, and for a mutable `!lit.ref` a
//! region exit carries converted from an immutable one, whose result's
//! permission it would exceed; and an instruction
//! whose results nothing reads goes when it has no effect but reading
//! ([`MirInstr::would_be_trivially_dead`]), repeated until nothing changes.
//! A `call.indirect` whose callee is defined once by a function constant
//! or a closure becomes a direct call of that
//! function, its captured places prepended to the arguments, as KGEN's
//! `CallParamOp` and `CallIndirectOp` canonicalizers fold a known callee.
//! A `drop.reg` of a register holding no owned value (a closure, or a
//! type an instantiation made one whose destruction runs no code) goes
//! first, as upstream tracks no
//! register-passable trivial value: a fold may then forward the register
//! past where it died. So does a `kgen.param.assert` whose condition is
//! the constant `True` (`ParamAssertOp::canonicalize`). A `pop.load` right
//! after a `pop.store` through the same pointer is the value stored
//! (`LoadOp::canonicalize`), checked again after each round of erasure,
//! since an erased op can leave the two adjacent. A `pop.store` of a
//! value of a recursively empty type, or of an uninitialized constant,
//! goes (`StoreOp::canonicalize`); the function's error slot counts as
//! read while a raise out of the function remains, as it is upstream's
//! error argument. The field reads of a `@__transparent_wrapper` value
//! (`Int`, `Bool`, `Pointer`) are one register, read where the value is
//! defined, as upstream's `LowerLIT` makes such a value its one field, so
//! two reads fold as one value and a read in an arm is none of the arm's.
//!
//! A structured body's region ops take upstream's `hlcf` canonicalization
//! patterns (`hlcf`): an `if` on a constant keeps the arm it selects, exits
//! every arm shares are hoisted after the `if`, arms that only yield fold
//! into the results, a register-passable trivial result both arms yield
//! from outside them, or computes by one pure op, becomes a `pop.select`
//! (the generator `Canonicalizer`'s `EmptyIfToSelect`, `IfToSelect`, and
//! `IfYieldSelect`), a loop that only breaks goes, and a `comptime if` on
//! a constant keeps its live arm. Folding and the patterns alternate until
//! the patterns stop, as the greedy driver's worklist does. An erased raise
//! point erases the destructors on its edge: each `try`'s raise-edge
//! cleanup is cut to what a remaining raise path holds.

mod hlcf;

pub(super) use hlcf::erased_results;

use super::cse::{defined_results, region_arguments};
use super::fold;
use super::pre_elaboration::BodyPass;
use mojito_ast::ast::InfixOp;
use mojito_common::timing;
use mojito_common::token::SourceSpan;
use mojito_mir::mir::verify::instruction_result_regs;
use mojito_mir::mir::{
    Const, FuncRef, MirBlock, MirCaptureAccess, MirDeclarations, MirFunction,
    MirFunctionDeclaration, MirInstr, MirOp, MirPlace, MirTerm, Proj, Reg, count_register_reads,
    fresh_register, function_register_reads, instruction_regions, instruction_regions_mut,
    instruction_regs_mut, terminator_regs_mut,
};
use mojito_types::origin::{CaptureAccess, Mutability, OriginSeg};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{ArraySize, Ty, TyKind, has_host_scalar_value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The pass, under MLIR's flag spelling.
pub const CANONICALIZE: BodyPass = BodyPass {
    name: "canonicalize",
    run: canonicalize,
};

/// Fold constants, simplify the region ops, and erase what `function` no
/// longer reaches or reads.
///
/// Each instruction over constant operands becomes a `const`, each
/// constant moves to its region's entry, one per value, and each
/// region op the `hlcf` patterns match is rewritten; identity copies are
/// forwarded, as is a load right after a store through its pointer, the
/// field reads of each `@__transparent_wrapper` value become one, a
/// call through a known callee becomes a direct call, and dead
/// instructions are erased.
/// Constants fold first, so a comparison folded to a `const bool` decides
/// its `if` in the same run. Erasure and the patterns repeat until neither
/// changes anything: an erased instruction can empty an arm, and the whole
/// repeats while erasure leaves a load right after a store. A removed
/// instruction's results lose their types and spans; registers are not
/// renumbered. Returns whether any of these rewrites applied.
pub fn canonicalize(
    _name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) -> bool {
    let mut erased = HashSet::new();
    let mut folded_constants = 0;
    let mut patterns = erase_trivial_drops(&mut function.body, &function.reg_types, declarations)
        + erase_true_asserts(&mut function.body);
    // A fold can expose another, as a struct copy whose fields were copies
    // does once they are forwarded, and a forwarded copy can expose a fold,
    // as a comparison of two copies of one value does: the greedy driver
    // folds to a fixpoint. An erased op can leave a load right after a
    // store, which forwards in turn.
    let mut forwarded_copies = 0;
    let mut folded_callees = 0;
    loop {
        loop {
            loop {
                folded_constants += fold_constants(function, declarations);
                patterns += fold::materialize_constants(function, declarations, None);
                let rewritten = hlcf::hlcf_patterns(function, declarations, &mut erased);
                if rewritten == 0 {
                    break;
                }
                patterns += rewritten;
            }
            let before = forwarded_copies;
            loop {
                let forwarded = forward_copies(function, declarations)
                    + forward_stored_loads(function)
                    + hoist_wrapper_fields(function, declarations);
                if forwarded == 0 {
                    break;
                }
                forwarded_copies += forwarded;
            }
            if forwarded_copies == before {
                break;
            }
        }
        folded_callees += fold_known_callees(function, declarations);
        patterns += erase_noop_stores(function, declarations);
        loop {
            let before = erased.len();
            erase_dead_until_none(function, declarations, &mut erased);
            let materialized = fold::materialize_constants(function, declarations, None);
            if erased.len() == before && materialized == 0 {
                break;
            }
            patterns += materialized;
            let rewritten = hlcf::hlcf_patterns(function, declarations, &mut erased);
            if rewritten == 0 {
                break;
            }
            patterns += rewritten;
        }
        let forwarded = forward_stored_loads(function);
        if forwarded == 0 {
            break;
        }
        forwarded_copies += forwarded;
    }
    timing::count("folded_constants", folded_constants as u64);
    timing::count("forwarded_copies", forwarded_copies as u64);
    timing::count("folded_callees", folded_callees as u64);
    patterns += folded_callees;
    function.reg_types.retain(|reg, _| !erased.contains(reg));
    function.spans.0.retain(|reg, _| !erased.contains(reg));
    timing::count("erased_instructions", erased.len() as u64);
    folded_constants + patterns + forwarded_copies + erased.len() > 0
}

/// Erase each `drop.reg` of `blocks`, regions included, whose register
/// holds no owned value ([`mojito_mir::mir::owned_register`]); returns how
/// many went.
fn erase_trivial_drops(
    blocks: &mut MirBlock,
    reg_types: &HashMap<u32, Ty>,
    declarations: &MirDeclarations,
) -> usize {
    let mut erased = 0;
    visit_blocks(blocks, &mut |block| {
        let before = block.instrs.len();
        block.instrs.retain(|instruction| {
            !matches!(&**instruction, MirInstr::Drop { reg, .. }
                if reg_types
                    .get(&reg.0)
                    .is_some_and(|ty| !mojito_mir::mir::owned_register(ty, declarations)))
        });
        erased += before - block.instrs.len();
    });
    erased
}

/// Erase each `kgen.param.assert` of `blocks`, regions included, whose
/// condition is the constant `True`; returns how many went: upstream's
/// `ParamAssertOp::canonicalize`. A false one stays for the elaborator to
/// diagnose.
fn erase_true_asserts(blocks: &mut MirBlock) -> usize {
    let mut erased = 0;
    visit_blocks(blocks, &mut |block| {
        let before = block.instrs.len();
        block.instrs.retain(|instruction| {
            !matches!(&**instruction, MirInstr::ComptimeAssert { value, .. }
                if matches!(value, Const::Bool(true))
                    || matches!(value, Const::Param(condition) if condition.as_bool() == Some(true)))
        });
        erased += before - block.instrs.len();
    });
    erased
}

/// Erase each `pop.store` of `function`, regions included, that writes no
/// bytes, a value of a recursively empty type ([`recursively_empty`]), or
/// that stores a value defined once by the `UninitMem` constant, which
/// the memory may be assumed to hold already; returns how many went:
/// upstream's `StoreOp::canonicalize`.
fn erase_noop_stores(function: &mut MirFunction, declarations: &MirDeclarations) -> usize {
    let definitions = definition_counts(&mut function.body, function.n_regs, &function.entry_regs);
    let mut uninit = HashSet::new();
    visit_blocks(&mut function.body, &mut |block| {
        uninit.extend(
            block
                .instrs
                .iter()
                .filter_map(|instruction| match &**instruction {
                    MirInstr::Const {
                        dest,
                        k: Const::UninitMem,
                    } if definitions.get(dest.0 as usize) == Some(&1) => Some(dest.0),
                    _ => None,
                }),
        );
    });
    let reg_types = &function.reg_types;
    let mut erased = 0;
    visit_blocks(&mut function.body, &mut |block| {
        let before = block.instrs.len();
        block.instrs.retain(|instruction| {
            !matches!(&**instruction, MirInstr::PopStore { value, .. }
                if uninit.contains(&value.0)
                    || reg_types
                        .get(&value.0)
                        .is_some_and(|ty| recursively_empty(ty, declarations)))
        });
        erased += before - block.instrs.len();
    });
    erased
}

/// Whether a value of `ty` occupies no bytes: a struct or tuple whose
/// fields are all recursively empty, or an array of none or of such
/// elements. A type whose fields are not known yet is not.
fn recursively_empty(ty: &Ty, declarations: &MirDeclarations) -> bool {
    match ty.kind() {
        TyKind::PopArray {
            size: ArraySize::Known(size),
            element,
        } => *size == 0 || recursively_empty(element, declarations),
        TyKind::PopArray { .. } => false,
        _ => declarations.struct_gep_fields(ty).is_some_and(|fields| {
            fields
                .iter()
                .all(|field| recursively_empty(field, declarations))
        }),
    }
}

/// How many times `blocks` and their regions define each of `n_regs`
/// registers, each of a lowered body's `entry` registers once, as
/// upstream's entry block defines its arguments.
pub(super) fn definition_counts(blocks: &mut MirBlock, n_regs: u32, entry: &[Reg]) -> Vec<u32> {
    let mut definitions = vec![0_u32; n_regs as usize];
    for reg in entry {
        if let Some(count) = definitions.get_mut(reg.0 as usize) {
            *count += 1;
        }
    }
    visit_blocks(blocks, &mut |block| {
        for instruction in &block.instrs {
            let mut results = Vec::new();
            instruction_result_regs(instruction, &mut results);
            for reg in &results {
                if let Some(count) = definitions.get_mut(reg.0 as usize) {
                    *count += 1;
                }
            }
        }
    });
    definitions
}

/// Replace each instruction of `function` that [`MirInstr::folded_constant`]
/// folds over operands defined once by a folded `const`
/// ([`Const::is_folded`]) by that `const`, until none folds; returns how
/// many were replaced.
///
/// One definition makes every read of an operand see its constant; a folded
/// instruction's own result may have several, as replacing one definition
/// by the constant it computes is exact. Each round folds one level of a
/// chain, the fixpoint MLIR's greedy driver reaches through its worklist.
fn fold_constants(function: &mut MirFunction, declarations: &MirDeclarations) -> usize {
    let mut folded = 0;
    loop {
        let constants = folded_constants(function);
        let constant = |reg: Reg| constants.get(&reg.0).cloned();
        let round = fold::replace_folded(
            &mut function.body,
            &constant,
            &function.reg_types,
            declarations,
        )
        .len();
        if round == 0 {
            return folded;
        }
        folded += round;
    }
}

/// The folded constant each singly defined register of `function` holds.
fn folded_constants(function: &mut MirFunction) -> HashMap<u32, Const> {
    let definitions = definition_counts(&mut function.body, function.n_regs, &function.entry_regs);
    let mut constants = HashMap::new();
    visit_blocks(&mut function.body, &mut |block| {
        for instruction in &block.instrs {
            if let MirInstr::Const { dest, k } = &**instruction
                && k.is_folded()
                && definitions.get(dest.0 as usize) == Some(&1)
            {
                constants.insert(dest.0, k.clone());
            }
        }
    });
    constants
}

/// Call `visit` on every block of `blocks`, then on the blocks of the `try`
/// regions each holds.
fn visit_blocks(block: &mut MirBlock, visit: &mut impl FnMut(&mut MirBlock)) {
    visit(block);
    for region in block
        .instrs
        .iter_mut()
        .flat_map(|op| instruction_regions_mut(op))
    {
        visit_blocks(region, visit);
    }
}

/// The registers a region exit of `block` carries to the results or
/// arguments it defines: every `yield`, `break`, `continue`, and
/// `match.next` or `match.complete` value, at any depth.
fn carried_registers(block: &MirBlock) -> HashSet<u32> {
    let mut carried = HashSet::new();
    let mut stack = vec![block];
    while let Some(block) = stack.pop() {
        if let MirTerm::Yield(values)
        | MirTerm::TryYield(values)
        | MirTerm::ComptimeYield(values)
        | MirTerm::ComptimeBreak(values)
        | MirTerm::ComptimeContinue(values)
        | MirTerm::MatchNext(values)
        | MirTerm::MatchComplete(values)
        | MirTerm::Break { values, .. }
        | MirTerm::Continue { values, .. } = &block.term
        {
            carried.extend(values.iter().map(|value| value.0));
        }
        stack.extend(block.instrs.iter().flat_map(|op| instruction_regions(op)));
    }
    carried
}

/// The mutability of the reference `reg` holds, when it holds one.
fn reference_mutability<S: std::hash::BuildHasher>(
    reg_types: &HashMap<u32, Ty, S>,
    reg: Reg,
) -> Option<&Mutability> {
    match reg_types.get(&reg.0)?.kind() {
        TyKind::Ref(reference) => Some(&reference.mutability),
        _ => None,
    }
}

/// The registers `function` stores whole into a `ref` binding's slot: the
/// handles the bindings hold.
fn bound_handles(function: &mut MirFunction) -> HashSet<u32> {
    let MirFunction {
        body, ref_bindings, ..
    } = function;
    let mut handles = HashSet::new();
    visit_blocks(body, &mut |block| {
        handles.extend(
            block
                .instrs
                .iter()
                .filter_map(|instruction| match &**instruction {
                    MirInstr::DefVar { var, src, .. } if ref_bindings.contains(var) => Some(src.0),
                    _ => None,
                }),
        );
    });
    handles
}

/// Replace each register an instruction folds to an operand
/// ([`MirInstr::forwarded_operand`]) by that operand, chains resolved to
/// their root, and remove the folding instructions; returns how many went.
///
/// Only a result with one definition whose operand has at most one is
/// forwarded, so every other occurrence of the result is a read the
/// operand's definition dominates. A forwarded register-passable trivial
/// value ([`MirDeclarations::copy_is_identity`]) gains the copy's readers,
/// which copy it where they consume it, as `cse` relies on too. Any other
/// forwarded value (a struct field read out of a `struct.create`) is
/// forwarded only when the fold is its operand's sole reader: a reader may
/// consume such a value, so it keeps exactly the fold's readers.
fn forward_copies(function: &mut MirFunction, declarations: &MirDeclarations) -> usize {
    let constants = folded_constants(function);
    let addressed = mojito_mir::mir::addressed_registers(function, declarations);
    let handles = bound_handles(function);
    let carried = carried_registers(&function.body);
    let constant = |reg: Reg| constants.get(&reg.0).cloned();
    let MirFunction {
        body: blocks,
        reg_types,
        n_regs,
        entry_regs,
        ..
    } = function;
    let definitions = definition_counts(blocks, *n_regs, entry_regs);
    let mut reads = vec![0_u32; *n_regs as usize];
    count_register_reads(blocks, &mut reads);
    let mut closures = HashSet::new();
    let mut creates = HashMap::new();
    let mut extracts = HashMap::new();
    let mut literal_creates = HashMap::new();
    let mut host_comparisons = HashSet::new();
    let mut conversions = HashMap::new();
    visit_blocks(blocks, &mut |block| {
        for instruction in &block.instrs {
            match &**instruction {
                MirInstr::PointerConvert { dest, value } => {
                    conversions.insert(dest.0, *value);
                }
                MirInstr::BinOp {
                    op:
                        InfixOp::Eq
                        | InfixOp::Ne
                        | InfixOp::Lt
                        | InfixOp::Le
                        | InfixOp::Gt
                        | InfixOp::Ge,
                    dest,
                    a,
                    resolved: None,
                    raises: None,
                    ..
                } if reg_types.get(&a.0).is_some_and(|ty| {
                    has_host_scalar_value(mojito_types::types::storage_value_ty(ty).kind())
                }) =>
                {
                    host_comparisons.insert(dest.0);
                }
                MirInstr::MakeClosure { dest, .. } => {
                    closures.insert(dest.0);
                }
                MirInstr::MakeStruct { dest, fields }
                    if reg_types.get(&dest.0).is_some_and(|ty| {
                        mojito_types::types::literal_struct_elements(ty).is_some()
                    }) =>
                {
                    literal_creates.insert(dest.0, fields.clone());
                }
                MirInstr::MakeStruct { dest, fields } => {
                    creates.insert(dest.0, fields.clone());
                }
                MirInstr::GetField { dest, base, field } => {
                    extracts.insert(dest.0, (*base, field.clone()));
                }
                // A copy of a reference pack, or of the `!kgen.struct` of
                // pointers it lowers to (`get_as_kgen_pack`), holds its
                // references.
                MirInstr::CopyValue { dest, value, .. }
                    if let Some(elems) = literal_creates.get(&value.0).cloned()
                        && reg_types.get(&value.0).is_some_and(|ty| {
                            matches!(ty.kind(), TyKind::LitRefPack { .. })
                                || mojito_types::types::pointer_struct_pointees(ty).is_some()
                        }) =>
                {
                    literal_creates.insert(dest.0, elems);
                }
                _ => {}
            }
        }
    });
    let structs = StructFolds {
        reg_types,
        declarations,
        creates,
        extracts,
    };
    // An element read out of a literal struct's `struct.create`, or out of
    // a copy of a reference pack's, at a closed index is that element's
    // operand: upstream's `StructExtractOp::fold`.
    let extracted_element = |instruction: &MirInstr| match instruction {
        MirInstr::StructExtract { base, index, .. } => {
            let at = usize::try_from(index.index_attribute()?).ok()?;
            literal_creates.get(&base.0)?.get(at).copied()
        }
        _ => None,
    };
    // A copy of a closure copies its pointers.
    let copied_closure = |instruction: &MirInstr| match instruction {
        MirInstr::CopyValue { dest, value, .. }
            if closures.contains(&value.0) && reg_types.get(&dest.0) == reg_types.get(&value.0) =>
        {
            Some(*value)
        }
        _ => None,
    };
    // A host scalar's comparison defines its `Bool` directly (an inlined
    // `__bool__` of an `Int` is the `Bool` created from its `pop.cmp ne`
    // mask): the `Bool` creation that is the comparison's sole reader goes,
    // the comparison retyped `Bool`. A creation a field read takes apart
    // stays, since that read forwards the mask itself (a `select`'s
    // condition).
    let read_once = |reg: &Reg| reads.get(reg.0 as usize) == Some(&1);
    let extracted_bases: HashSet<u32> = structs.extracts.values().map(|(base, _)| base.0).collect();
    let comparison_bool = |instruction: &MirInstr| match instruction {
        MirInstr::MakeStruct { dest, fields }
            if reg_types.get(&dest.0) == Some(&Ty::bool())
                && !extracted_bases.contains(&dest.0) =>
        {
            match fields.as_slice() {
                [comparison]
                    if host_comparisons.contains(&comparison.0) && read_once(comparison) =>
                {
                    Some(*comparison)
                }
                _ => None,
            }
        }
        _ => None,
    };
    // A conversion of a conversion back to the first one's operand type
    // is that operand, as MLIR folds a cast of a cast that
    // round-trips: an address a call takes as a `!lit.ref` and its
    // inlined callee converts back to the `!kgen.pointer` it loads
    // through. Its type is the operand's, so a call passes it alike.
    let converted_back = |instruction: &MirInstr| match instruction {
        MirInstr::PointerConvert { dest, value } => conversions
            .get(&value.0)
            .copied()
            .filter(|source| mojito_mir::mir::identity_conversion(*dest, *source, reg_types)),
        _ => None,
    };
    let mut folds = HashMap::new();
    let mut copies = HashMap::new();
    let mut retyped = Vec::new();
    visit_blocks(blocks, &mut |block| {
        for instruction in &block.instrs {
            let mut results = Vec::new();
            instruction_result_regs(instruction, &mut results);
            if let (Some(comparison), [dest]) = (comparison_bool(instruction), results.as_slice()) {
                folds.insert(dest.0, comparison);
                retyped.push((comparison, Ty::bool()));
                continue;
            }
            if let (Some(source), [dest]) = (converted_back(instruction), results.as_slice()) {
                folds.insert(dest.0, source);
                continue;
            }
            // A call's by-address operand keeps its `!lit.ref`, whose type
            // the backends key the operand's passing on
            // (`mir::addressed_registers`), and so does the handle a `ref`
            // binding's slot holds, which is of the slot's type, though a
            // `Pointer` it converts is the same address. A conversion to
            // its operand's own type changes neither.
            if matches!(&**instruction, MirInstr::PointerConvert { dest, value }
                if (addressed.contains(&dest.0) || handles.contains(&dest.0))
                    && !mojito_mir::mir::identity_conversion(*dest, *value, reg_types))
            {
                continue;
            }
            // A region exit's value is checked against the result or
            // argument it defines, at no more than the permission it
            // holds: a `!lit.ref` an exit carries keeps its conversion
            // from an immutable reference (an inlined callee's returned
            // `ref[ImmOrigin]` the call's type makes mutable).
            if matches!(&**instruction, MirInstr::PointerConvert { dest, value }
                if carried.contains(&dest.0)
                    && reference_mutability(reg_types, *dest) == Some(&Mutability::Mutable)
                    && reference_mutability(reg_types, *value) == Some(&Mutability::Immutable))
            {
                continue;
            }
            if let (Some(operand), [dest]) = (
                instruction
                    .forwarded_operand(&constant, reg_types, declarations)
                    .or_else(|| copied_closure(instruction))
                    .or_else(|| structs.extracted(instruction))
                    .or_else(|| extracted_element(instruction)),
                results.as_slice(),
            ) {
                folds.insert(dest.0, operand);
            }
            if let MirInstr::MakeStruct { dest, fields } = &**instruction
                && fields
                    .iter()
                    .all(|field| definitions.get(field.0 as usize) == Some(&1))
                && let Some(container) = structs.trivial_copy(*dest, fields, &reads)
            {
                copies.insert(dest.0, container);
            }
        }
    });
    let single = |reg: u32, most: u32| definitions.get(reg as usize).is_some_and(|n| *n <= most);
    let in_register = |reg: &Reg| {
        closures.contains(&reg.0)
            || reg_types
                .get(&reg.0)
                .is_some_and(|ty| declarations.copy_is_identity(ty))
    };
    let sole_reader = |reg: &Reg| reads.get(reg.0 as usize) == Some(&1);
    // A field read of a `struct.create` forwards the field's operand, which
    // the creation reads: an owned operand forwards only when that read is
    // the struct's last, so the creation dies with it.
    let sole_struct_reader = |dest: &u32| {
        structs
            .extracts
            .get(dest)
            .is_none_or(|(base, _)| sole_reader(base))
    };
    folds.retain(|dest: &u32, operand: &mut Reg| {
        single(*dest, 1)
            && single(operand.0, 1)
            && (in_register(operand) || (sole_reader(operand) && sole_struct_reader(dest)))
    });
    // A trivial struct copy's container gains the copy's readers: an owned
    // container keeps them alone, since the extracts that were its only
    // other readers go with the copy.
    folds.extend(
        copies
            .into_iter()
            .filter(|(dest, container)| single(*dest, 1) && single(container.0, 1)),
    );
    let roots = fold_roots(&folds);
    for (root, ty) in retyped {
        if roots.values().any(|candidate| *candidate == root) {
            reg_types.insert(root.0, ty);
        }
    }
    forward(blocks, &roots);
    reg_types.retain(|reg, _| !roots.contains_key(reg));
    function.spans.0.retain(|reg, _| !roots.contains_key(reg));
    roots.len()
}

/// Replace each `pop.load` right after a `pop.store` through the same
/// pointer by the value stored, and remove the load; returns how many
/// went: upstream's `LoadOp::canonicalize`.
///
/// The load reads back the bytes the store wrote, whatever its type owns.
/// Only a load whose result has one definition forwards a stored value
/// with one, of the load's own type, so every read of the result is one
/// the value's definition dominates.
fn forward_stored_loads(function: &mut MirFunction) -> usize {
    let MirFunction {
        body,
        reg_types,
        n_regs,
        entry_regs,
        spans,
        ..
    } = function;
    let definitions = definition_counts(body, *n_regs, entry_regs);
    let single = |reg: &Reg| definitions.get(reg.0 as usize) == Some(&1);
    let mut folds = HashMap::new();
    visit_blocks(body, &mut |block| {
        for pair in block.instrs.windows(2) {
            if let [
                MirInstr::PopStore {
                    value,
                    pointer: stored,
                },
                MirInstr::PopLoad { dest, pointer },
            ] = [&pair[0].instr, &pair[1].instr]
                && stored == pointer
                && single(dest)
                && single(value)
                && reg_types.get(&dest.0) == reg_types.get(&value.0)
            {
                folds.insert(dest.0, *value);
            }
        }
    });
    let roots = fold_roots(&folds);
    forward(body, &roots);
    reg_types.retain(|reg, _| !roots.contains_key(reg));
    spans.0.retain(|reg, _| !roots.contains_key(reg));
    roots.len()
}

/// Make the reads of each `@__transparent_wrapper` value's field one
/// register, read right where the value is defined; returns how many reads
/// moved or went.
///
/// Upstream's `LowerLIT` replaces such a value by its one field
/// ([`MirDeclarations::flattened_singleton`]), so a read of the field is
/// the value itself, available wherever the value is: two reads are one
/// value, and a read in an arm is no operation of the arm's, which the
/// `hlcf` patterns never see. The reads gathered are each a result with
/// one definition, of a register-passable trivial type, of a value with
/// one definition: an entry register, read at the body's entry; a
/// region's argument, read at that region's entry; or the result of an
/// instruction that neither raises, since a raise leaves its result unset,
/// nor is a constant, whose reads fold, read right after it. A value read
/// once, in its own block, keeps that read where it is.
fn hoist_wrapper_fields(function: &mut MirFunction, declarations: &MirDeclarations) -> usize {
    let MirFunction {
        body,
        reg_types,
        n_regs,
        entry_regs,
        spans,
        ..
    } = function;
    let definitions = definition_counts(body, *n_regs, entry_regs);
    let single = |reg: &Reg| definitions.get(reg.0 as usize) == Some(&1);
    let field_read = |instruction: &MirInstr| match instruction {
        MirInstr::GetField { dest, base, field }
            if single(dest)
                && single(base)
                && reg_types
                    .get(&base.0)
                    .is_some_and(|ty| declarations.flattened_singleton(ty))
                && reg_types
                    .get(&dest.0)
                    .is_some_and(|ty| declarations.copy_is_identity(ty)) =>
        {
            Some((*base, *dest, field.clone()))
        }
        _ => None,
    };
    let mut gathered = WrapperReads::default();
    gathered.gather(body, entry_regs, &field_read, &single);
    let WrapperReads { sites, reads, .. } = gathered;
    let hoisted: HashMap<u32, (String, Vec<Reg>)> = reads
        .into_iter()
        .filter(|(base, (_, reads))| {
            sites
                .get(base)
                .is_some_and(|site| reads.len() > 1 || reads[0].1 != *site)
        })
        .map(|(base, (field, reads))| {
            (
                base,
                (field, reads.into_iter().map(|(dest, _)| dest).collect()),
            )
        })
        .collect();
    if hoisted.is_empty() {
        return 0;
    }
    let moved: HashSet<u32> = hoisted
        .values()
        .flat_map(|(_, dests)| dests.iter().map(|dest| dest.0))
        .collect();
    let mut locations = HashMap::new();
    read_locations(body, &moved, &mut locations);
    // The read of `value`'s field, then of that field's when it is such a
    // value in turn, each at the location of the read it keeps.
    let reads_after = |value: Reg| {
        let mut out = Vec::new();
        let mut next = Some(value);
        while let Some(base) = next.take() {
            if let Some((field, dests)) = hoisted.get(&base.0) {
                out.push(MirOp::new(
                    MirInstr::GetField {
                        dest: dests[0],
                        base,
                        field: field.clone(),
                    },
                    locations.get(&dests[0].0).cloned(),
                ));
                next = Some(dests[0]);
            }
        }
        out
    };
    place_wrapper_reads(body, entry_regs, &moved, &reads_after);
    let roots: HashMap<u32, Reg> = hoisted
        .values()
        .flat_map(|(_, dests)| dests[1..].iter().map(|dest| (dest.0, dests[0])))
        .collect();
    forward(body, &roots);
    reg_types.retain(|reg, _| !roots.contains_key(reg));
    spans.0.retain(|reg, _| !roots.contains_key(reg));
    moved.len()
}

/// The `@__transparent_wrapper` field reads of a body, gathered for
/// [`hoist_wrapper_fields`].
#[derive(Default)]
struct WrapperReads {
    /// The number the next block visited takes, in visit order.
    next_block: usize,
    /// The block each value whose reads may move is defined in.
    sites: HashMap<u32, usize>,
    /// Each value's field, and each read of it with the block it is in.
    reads: BTreeMap<u32, (String, Vec<(Reg, usize)>)>,
}

impl WrapperReads {
    /// Gather the definitions and field reads of `block`, whose entry
    /// defines `arguments`, and of its regions; `field_read` answers a
    /// read's value, result, and field.
    fn gather(
        &mut self,
        block: &MirBlock,
        arguments: &[Reg],
        field_read: &impl Fn(&MirInstr) -> Option<(Reg, Reg, String)>,
        single: &impl Fn(&Reg) -> bool,
    ) {
        let id = self.next_block;
        self.next_block += 1;
        self.sites.extend(
            arguments
                .iter()
                .filter(|reg| single(reg))
                .map(|reg| (reg.0, id)),
        );
        for instruction in &block.instrs {
            if instruction.raise_edge().is_none()
                && !matches!(&**instruction, MirInstr::Const { .. })
            {
                self.sites.extend(
                    defined_results(instruction)
                        .iter()
                        .filter(|reg| single(reg))
                        .map(|reg| (reg.0, id)),
                );
            }
            if let Some((base, dest, field)) = field_read(instruction) {
                self.reads
                    .entry(base.0)
                    .or_insert_with(|| (field, Vec::new()))
                    .1
                    .push((dest, id));
            }
            for (region, arguments) in instruction_regions(instruction)
                .into_iter()
                .zip(region_arguments(instruction))
            {
                self.gather(region, arguments, field_read, single);
            }
        }
    }
}

/// Remove from `block`, whose entry defines `arguments`, and its regions
/// each field read `moved` holds, and put each read `reads_after` answers
/// for a value right where the value is defined.
fn place_wrapper_reads(
    block: &mut MirBlock,
    arguments: &[Reg],
    moved: &HashSet<u32>,
    reads_after: &impl Fn(Reg) -> Vec<MirOp>,
) {
    let instructions = std::mem::take(&mut block.instrs);
    block.instrs = arguments.iter().copied().flat_map(reads_after).collect();
    for mut instruction in instructions {
        if matches!(&*instruction, MirInstr::GetField { dest, .. } if moved.contains(&dest.0)) {
            continue;
        }
        let arguments: Vec<Vec<Reg>> = region_arguments(&instruction)
            .into_iter()
            .map(<[Reg]>::to_vec)
            .collect();
        for (region, arguments) in instruction_regions_mut(&mut instruction)
            .into_iter()
            .zip(&arguments)
        {
            place_wrapper_reads(region, arguments, moved, reads_after);
        }
        let results = defined_results(&instruction);
        block.instrs.push(instruction);
        block
            .instrs
            .extend(results.into_iter().flat_map(reads_after));
    }
}

/// The location of each field read of `block` and its regions that
/// defines a register of `reads`, by register.
fn read_locations(block: &MirBlock, reads: &HashSet<u32>, out: &mut HashMap<u32, SourceSpan>) {
    for op in &block.instrs {
        if let (MirInstr::GetField { dest, .. }, Some(loc)) = (&op.instr, &op.loc)
            && reads.contains(&dest.0)
        {
            out.insert(dest.0, loc.clone());
        }
        for region in instruction_regions(op) {
            read_locations(region, reads, out);
        }
    }
}

/// Each register `folds` replaces, mapped to the end of its chain of
/// replacements; a register on a cycle maps to none.
fn fold_roots(folds: &HashMap<u32, Reg>) -> HashMap<u32, Reg> {
    folds
        .keys()
        .filter_map(|dest| {
            let mut root = folds[dest];
            for _ in 0..folds.len() {
                match folds.get(&root.0) {
                    Some(next) => root = *next,
                    None => return Some((*dest, root)),
                }
            }
            None
        })
        .collect()
}

/// The struct values a body builds and takes apart, for upstream's
/// `kgen.struct` folds.
struct StructFolds<'a> {
    reg_types: &'a HashMap<u32, Ty>,
    declarations: &'a MirDeclarations,
    /// Each `struct.create`'s field operands, by its result.
    creates: HashMap<u32, Vec<Reg>>,
    /// Each `field.get`'s container and field, by its result.
    extracts: HashMap<u32, (Reg, String)>,
}

impl StructFolds<'_> {
    /// The operand an extract of a created struct's field reads: upstream's
    /// `StructExtractOp::fold`.
    fn extracted(&self, instruction: &MirInstr) -> Option<Reg> {
        let MirInstr::GetField { base, field, .. } = instruction else {
            return None;
        };
        let position = self.position(*base, field)?;
        self.creates.get(&base.0)?.get(position).copied()
    }

    /// The container a `struct.create` of every field extracted from it in
    /// order copies: upstream's `foldTrivialStructCopy`.
    ///
    /// A register-passable trivial container
    /// ([`MirDeclarations::copy_is_identity`]) is one SSA value however
    /// often it is read, so every such copy folds, as upstream's does. Any
    /// other container folds only when the extracts, each read once, are
    /// its only readers, since a reader may consume it.
    fn trivial_copy(&self, dest: Reg, fields: &[Reg], reads: &[u32]) -> Option<Reg> {
        let (container, _) = self.extracts.get(&fields.first()?.0)?;
        let container_ty = self.reg_types.get(&container.0)?;
        let identity = self.declarations.copy_is_identity(container_ty);
        let read_exactly =
            |reg: &Reg, times: usize| reads.get(reg.0 as usize).map(|&n| n as usize) == Some(times);
        (Some(container_ty) == self.reg_types.get(&dest.0)
            && (identity || read_exactly(container, fields.len()))
            && fields.iter().enumerate().all(|(index, field)| {
                (identity || read_exactly(field, 1))
                    && self.extracts.get(&field.0).is_some_and(|(base, name)| {
                        base.0 == container.0 && self.position(*base, name) == Some(index)
                    })
            }))
        .then_some(*container)
    }

    /// The declaration position of the field `field` of the struct `base`
    /// holds ([`MirDeclarations::struct_instance`]).
    fn position(&self, base: Reg, field: &str) -> Option<usize> {
        let (declaration, _) = self
            .declarations
            .struct_instance(self.reg_types.get(&base.0)?)?;
        declaration
            .fields
            .iter()
            .position(|(candidate, _)| candidate == field)
    }
}

/// Erase the trivially dead instructions of `function` until none is left,
/// adding their results to `erased`. A `value.copy` that runs no copy
/// constructor over a value whose copy is a bit copy (a
/// [`MirDeclarations::copy_is_identity`] type, or a `!kgen.struct` of
/// pointers) is free of effects too.
fn erase_dead_until_none(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    erased: &mut HashSet<u32>,
) {
    loop {
        let reads = function_register_reads(function);
        let reg_types = &function.reg_types;
        let dead = |instruction: &MirInstr| match instruction {
            MirInstr::CopyValue {
                value,
                constructor: None,
                ..
            } => reg_types.get(&value.0).is_some_and(|ty| {
                declarations.copy_is_identity(ty)
                    || mojito_types::types::pointer_struct_pointees(ty).is_some()
            }),
            _ => instruction.would_be_trivially_dead(reg_types),
        };
        if erase_dead(&mut function.body, &reads, &dead, erased) == 0 {
            break;
        }
    }
}

/// Remove each instruction of `block` and its regions that `dead` judges
/// free of effects and whose results are all unread, adding the results to
/// `erased`, and return how many instructions were removed. An instruction
/// with no results counts as unread, as MLIR's `isOpTriviallyDead` counts
/// it use-empty: of those, `dead` judges only an LLVM intrinsic call that
/// yields nothing and is declared free of side effects.
fn erase_dead(
    block: &mut MirBlock,
    reads: &[u32],
    dead: &dyn Fn(&MirInstr) -> bool,
    erased: &mut HashSet<u32>,
) -> usize {
    let mut removed = 0;
    block.instrs.retain_mut(|instruction| {
        for region in instruction_regions_mut(instruction) {
            removed += erase_dead(region, reads, dead, erased);
        }
        let mut results = Vec::new();
        instruction_result_regs(instruction, &mut results);
        let dead = dead(instruction)
            && results
                .iter()
                .all(|reg| reads.get(reg.0 as usize) == Some(&0));
        if dead {
            erased.extend(results.iter().map(|reg| reg.0));
            removed += 1;
        }
        !dead
    });
    removed
}

/// Rewrite each `call.indirect` of `function` whose callee register is
/// defined once by a function constant or a closure, into a direct call of that function; returns how many were
/// rewritten.
///
/// This is KGEN's `CallParamOp::canonicalize`, a call of a known callee
/// symbol, and its `CallIndirectOp::canonicalize` over a `create_closure`,
/// which prepends the closure's captures to the arguments: each captured
/// place is loaded before the call and passed as a direct call of a
/// capturing nested `def` passes it. A copied
/// callee was forwarded to its constant already; one read out of a slot
/// is not a known callee.
fn fold_known_callees(function: &mut MirFunction, declarations: &MirDeclarations) -> usize {
    let definitions = definition_counts(&mut function.body, function.n_regs, &function.entry_regs);
    let mut callees = HashMap::new();
    visit_blocks(&mut function.body, &mut |block| {
        for instruction in &block.instrs {
            let (dest, callee) = match &**instruction {
                MirInstr::Const {
                    dest,
                    k: Const::Function(name),
                } => (dest, KnownCallee::new(name, Vec::new())),
                MirInstr::MakeClosure {
                    dest,
                    function,
                    captures,
                    arguments,
                    ..
                } if arguments.is_empty() => {
                    let places = captures.iter().map(|capture| capture.place.clone());
                    (dest, KnownCallee::new(function, places.collect()))
                }
                _ => continue,
            };
            if definitions.get(dest.0 as usize) == Some(&1) {
                callees.insert(dest.0, callee);
            }
        }
    });
    if callees.is_empty() {
        return 0;
    }
    let mut blocks = std::mem::take(&mut function.body);
    let mut folded = 0;
    visit_blocks(&mut blocks, &mut |block| {
        let mut instructions = Vec::with_capacity(block.instrs.len());
        for mut instruction in std::mem::take(&mut block.instrs) {
            if let Some((callee, declaration)) =
                folded_callee(&instruction, &callees, function, declarations)
            {
                let prelude = direct_call(&mut instruction, callee, declaration, function);
                instructions.extend(instruction.replacing(prelude));
                folded += 1;
            }
            instructions.push(instruction);
        }
        block.instrs = instructions;
    });
    function.body = blocks;
    folded
}

/// The callee a `call.indirect` is known to call: the function a constant
/// names, or a closure's with the places it captures by reference.
struct KnownCallee {
    name: String,
    captures: Vec<MirPlace>,
}

impl KnownCallee {
    fn new(name: &str, captures: Vec<MirPlace>) -> Self {
        Self {
            name: name.to_owned(),
            captures,
        }
    }
}

/// The known callee a `call.indirect` through one of `callees` folds to,
/// with its declaration, when a direct call binds its operands as the
/// indirect call did: the target is no method and declares no
/// compile-time parameters or collectors, the closure's captures are its
/// leading parameters, each a reference to its captured place's type, and
/// the rest are the callee's function type (upstream's `verifyCallOp`
/// agreement), which the call's operands bind position by position.
fn folded_callee<'c, 'd>(
    instruction: &MirInstr,
    callees: &'c HashMap<u32, KnownCallee>,
    function: &MirFunction,
    declarations: &'d MirDeclarations,
) -> Option<(&'c KnownCallee, &'d MirFunctionDeclaration)> {
    let MirInstr::CallIndirect {
        callee,
        param_arg_regs,
        instantiated_args,
        spread,
        ..
    } = instruction
    else {
        return None;
    };
    let known = callees.get(&callee.0)?;
    let declaration = declarations.function(&known.name)?;
    let contract = function.reg_types.get(&callee.0)?.as_func()?;
    let leading = known.captures.len();
    let captures_bind = known.captures.iter().enumerate().all(|(index, place)| {
        declaration.ref_params.get(index) == Some(&true)
            && place
                .ty
                .as_ref()
                .is_some_and(|ty| declaration.param_types.get(index) == Some(ty))
    });
    let binds = captures_bind
        && !declaration.has_receiver
        && declaration.argument_binders().next().is_none()
        && param_arg_regs.is_empty()
        && instantiated_args.is_empty()
        && spread.is_none()
        && declaration.variadic.is_none()
        && declaration.kw_variadic.is_none()
        && declaration.param_types.get(leading..) == Some(contract.params.as_slice())
        && declaration.param_conventions.get(leading..) == Some(contract.conventions.as_slice())
        && contract.ret == declaration.ret_ty
        && contract.ref_return.is_some() == declaration.returns_reference
        && contract.raises == declaration.raises;
    binds.then_some((known, declaration))
}

/// Rewrite the `call.indirect` `instruction` into the direct call of
/// `callee`, declared as `declaration`, returning the reads of its
/// captured places' addresses the call now takes first, each a leading
/// reference argument with the access its parameter makes to it.
fn direct_call(
    instruction: &mut MirInstr,
    callee: &KnownCallee,
    declaration: &MirFunctionDeclaration,
    function: &mut MirFunction,
) -> Vec<MirInstr> {
    let MirInstr::CallIndirect {
        dest,
        raises,
        args,
        capture_accesses,
        ..
    } = instruction
    else {
        return Vec::new();
    };
    let span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
    let mut addresses = Vec::with_capacity(callee.captures.len());
    let mut operands = Vec::with_capacity(callee.captures.len());
    // Each captured place binds a reference parameter, so the call passes
    // its address, as upstream's `lit.call` takes a `!lit.ref` of it.
    for place in &callee.captures {
        let Some(ty) = place.ty.clone() else {
            continue;
        };
        let address = fresh_register(function, ty, span.as_ref());
        if let Some(handle) = mojito_mir::mir::mir_place_handle_ty(
            place,
            function.binds_reference(place.root),
            Some(mojito_types::origin::Mutability::Mutable),
        ) {
            function.reg_types.insert(address.0, handle);
        }
        addresses.push(MirInstr::MakeRef {
            dest: address,
            place: place.clone(),
        });
        operands.push((address, place));
    }
    let mut accesses = std::mem::take(capture_accesses);
    for (index, (_, place)) in operands.iter().enumerate() {
        let access = MirCaptureAccess {
            root: place.root,
            path: capture_path(place),
            access: if declaration.param_writes.get(index) == Some(&true) {
                CaptureAccess::Write
            } else {
                CaptureAccess::Read
            },
        };
        if !accesses.contains(&access) {
            accesses.push(access);
        }
    }
    *instruction = MirInstr::Call {
        dest: *dest,
        func: FuncRef(SymbolRef::new(callee.name.clone())),
        raises: raises.take(),
        args: operands
            .iter()
            .map(|(address, _)| *address)
            .chain(args.drain(..))
            .collect(),
        capture_accesses: accesses,
        param_arg_regs: Vec::new(),
        receiver: None,
        instantiated_args: Vec::new(),
        spread: None,
    };
    addresses
}

/// The origin path a capture access names for `place`: its leading field
/// projections, the narrowest path that still covers every step after
/// them.
fn capture_path(place: &MirPlace) -> Vec<OriginSeg> {
    place
        .steps()
        .map_while(|step| match step {
            Proj::Field(name) => Some(OriginSeg::Field(name.clone())),
            _ => None,
        })
        .collect()
}

/// Remove the instructions defining `roots`' keys from `blocks` and their
/// regions, and rewrite every read of a key to its root.
pub(super) fn forward(block: &mut MirBlock, roots: &HashMap<u32, Reg>) {
    let rewrite = |reg: &mut Reg| {
        if let Some(root) = roots.get(&reg.0) {
            *reg = *root;
        }
    };
    block.instrs.retain_mut(|instruction| {
        for region in instruction_regions_mut(instruction) {
            forward(region, roots);
        }
        let mut results = Vec::new();
        instruction_result_regs(instruction, &mut results);
        if results.iter().any(|reg| roots.contains_key(&reg.0)) {
            return false;
        }
        instruction_regs_mut(instruction)
            .into_iter()
            .for_each(rewrite);
        true
    });
    terminator_regs_mut(&mut block.term)
        .into_iter()
        .for_each(rewrite);
}
