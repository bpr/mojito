//! The per-instance judgement of a generator's `rebind`s.
//!
//! A template reads a `rebind[Dest](x)` operand at `Dest` through a value
//! rebind, a place's [`Proj::Rebind`] step, or the `kgen.rebind` of the
//! address `lower-memory` lowers such a step to. Once an instance's bindings
//! close both types and its compile-time branches are decided, the
//! elaborator asserts each surviving rebind's two types equal as LLVM
//! translation sees them (`NoneType` is its `!kgen.none` field) and erases
//! it, as upstream's `processRebindOp` does: an untaken arm's rebind is never
//! judged, and a mismatch fails the instance. A rebind of two `!lit.ref`s
//! is judged by their referents, the pointees of the `!kgen.pointer`s
//! `LowerLIT` lowers them to, so their origins and `mut=` erase. The rebind
//! of an address or a reference whose pointees `LowerLIT` still types apart
//! becomes a `pop.pointer.bitcast`, since the loads and stores through it
//! read the storage at the rebind's type. A rebind of a constant that
//! other instructions read too becomes that constant at the rebind's type,
//! as `kgen.rebind` folds over a constant attribute: the folder keeps one
//! constant per value, so the constant is not the rebind's alone to retype.
//! A re-typed root that is a receiver's or collector's entry register
//! re-types that parameter's signature copy, since the instance reads it at
//! that type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_mir::mir::verify::{instruction_places_mut, place_base_ty, rebound_types, types_agree};
use mojito_mir::mir::{Proj, SlotParameter, entry_parameter_ty};
use mojito_mir::mir::{
    count_register_reads, instruction_regions_mut, instruction_regs_mut, terminator_regs_mut,
};
use mojito_types::param_expr::ParamOp;
use mojito_types::types::TyKind;

impl Specializer<'_> {
    /// Judge every rebind of the instance `function` of
    /// `template`: a value rebind's `dest` register becomes its operand's,
    /// and a rebound place loses its step, whose type now names the
    /// storage's own. A chain's root takes the type of its outermost rebind,
    /// the one the program reads the value at, when only chains read it and
    /// all at one type ([`read_at_one_type`]):
    /// a `SIMD` built from its storage (`Self(mlir_value=...)`), built from
    /// a `SIMD`, is the `SIMD`; a root a `copy` defines passes that type on
    /// to the copied register when only the copy reads it
    /// ([`collect_copies`]), a root a load defines reads through its
    /// address bitcast to that type ([`retype_loaded_roots`]), and a root a
    /// `struct.create` or `lit.ref.pack.create` defines passes each element
    /// reference as its `!kgen.pointer`, as `LowerLIT` lowers
    /// `lit.ref.pack.create` ([`retype_created_roots`]). A rebind of
    /// a constant others read too
    /// ([`shared_constants`]) becomes the constant at its own type instead,
    /// and one of a reference whose referent `LowerLIT` types apart the
    /// bitcast of its address ([`bitcast_references`]).
    pub(super) fn discharge_rebinds(
        &self,
        template: &str,
        function: &mut MirFunction,
    ) -> Result<(), MonoError> {
        let mut aliases = HashMap::new();
        let shared = shared_constants(function);
        let agree = |input: &Ty, result: &Ty| {
            types_agree(input, result)
                || types_agree(&self.translated_type(input), &self.translated_type(result))
        };
        judge_blocks(
            &mut function.body,
            &function.reg_types,
            &shared,
            &agree,
            &mut aliases,
        )
        .map_err(|mismatch| self.rebind_mismatch(template, &mismatch.0, &mismatch.1))?;
        let mut body = std::mem::take(&mut function.body);
        bitcast_references(&mut body, function);
        function.body = body;
        if !aliases.is_empty() {
            let mut reads = vec![0; function.n_regs as usize];
            count_register_reads(&mut function.body, &mut reads);
            for value in aliases.values() {
                if let Some(count) = reads.get_mut(value.0 as usize) {
                    *count += 1;
                }
            }
            let sole_reader: HashMap<u32, u32> = aliases
                .iter()
                .filter(|(_, value)| reads.get(value.0 as usize) == Some(&1))
                .map(|(dest, value)| (value.0, *dest))
                .collect();
            let outermost = |mut reg: u32| {
                while let Some(dest) = sole_reader.get(&reg) {
                    reg = *dest;
                }
                reg
            };
            let mut copies = HashMap::new();
            collect_copies(&function.body, &mut copies);
            let sole_copy = |reg: u32| {
                copies
                    .get(&reg)
                    .copied()
                    .filter(|value| reads.get(*value as usize) == Some(&1))
            };
            let mut readers: HashMap<u32, Vec<u32>> = HashMap::new();
            for (dest, root) in &aliases {
                readers.entry(root.0).or_default().push(*dest);
            }
            let retyped: Vec<(u32, Ty)> = aliases
                .iter()
                .filter(|(_, root)| !aliases.contains_key(&root.0))
                .filter(|(_, root)| {
                    let count = reads.get(root.0 as usize).copied().unwrap_or_default();
                    read_at_one_type(&readers[&root.0], count, |dest| {
                        function.reg_types.get(&outermost(dest))
                    })
                })
                .filter_map(|(dest, root)| {
                    let read_at = function.reg_types.get(&outermost(*dest))?;
                    Some(
                        std::iter::successors(Some(root.0), |reg| sole_copy(*reg))
                            .map(|reg| (reg, read_at.clone()))
                            .collect::<Vec<_>>(),
                    )
                })
                .flatten()
                .collect();
            let roots: HashSet<u32> = retyped.iter().map(|(reg, _)| *reg).collect();
            self.retype_entry_copies(template, function, &retyped);
            function.reg_types.extend(retyped);
            let mut body = std::mem::take(&mut function.body);
            retype_loaded_roots(&mut body, function, &roots);
            retype_created_roots(&mut body, function, &roots);
            function.body = body;
            rename_blocks(&mut function.body, &aliases);
        }
        Ok(())
    }

    /// Judge every `kgen.rebind` attribute ([`ParamOp::Rebind`]) the
    /// instance closes in the parameter constant `value` of `template`, as
    /// [`Self::discharge_rebinds`] judges a value rebind: a rebind whose
    /// types the instance closes apart fails the instance, as upstream's
    /// `#kgen.param.expr<rebind, x>` does where its types disagree. One whose
    /// types agree folds to its operand once they are equal, which
    /// [`ParamContext::replace`] already did.
    pub(super) fn judge_param_rebinds(
        &self,
        template: &str,
        value: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let mut rebinds = false;
        value.visit(&mut |node| {
            rebinds |= matches!(
                node.kind(),
                ParamKind::Op {
                    op: ParamOp::Rebind,
                    ..
                }
            );
        });
        if !rebinds {
            return Ok(());
        }
        let closed = ParamContext::detached()
            .replace(value, &symbolic::ct_bindings(bindings))
            .unwrap_or_else(|_| value.clone());
        let mut mismatch = None;
        closed.visit(&mut |node| {
            if mismatch.is_none()
                && let ParamKind::Op {
                    op: ParamOp::Rebind,
                    operands,
                } = node.kind()
                && let [_, operand] = operands.as_slice()
                && node.free_parameters().is_empty()
                && let (Some(input), Some(result)) =
                    (operand.meta().value_ty(), node.meta().value_ty())
                && !(types_agree(&input, &result)
                    || types_agree(
                        &self.translated_type(&input),
                        &self.translated_type(&result),
                    ))
            {
                mismatch = Some((input, result));
            }
        });
        mismatch.map_or(Ok(()), |(input, result)| {
            Err(self.rebind_mismatch(template, &input, &result))
        })
    }

    fn rebind_mismatch(&self, template: &str, input: &Ty, result: &Ty) -> MonoError {
        MonoError {
            kind: MonoErrorKind::Instantiation,
            ..self.error(
                Some(template),
                format!("rebind input type '{input}' does not match result type '{result}'"),
            )
        }
    }

    /// Re-type the signature copy of each receiver or collector of the
    /// instance `function` of `template` whose entry register `retyped`
    /// re-types, since the instance reads it at that type: the copy names
    /// the entry's type, or a `!kgen.pointer` entry's pointee
    /// ([`entry_parameter_ty`]). A regular parameter's copy is its
    /// declaration's.
    fn retype_entry_copies(
        &self,
        template: &str,
        function: &mut MirFunction,
        retyped: &[(u32, Ty)],
    ) {
        let Some(declaration) = self.declarations.get(template) else {
            return;
        };
        for (reg, ty) in retyped {
            let Some(slot) = function.entry_regs.iter().position(|entry| entry.0 == *reg) else {
                continue;
            };
            if matches!(declaration.slot_parameter(slot), SlotParameter::Position(_)) {
                continue;
            }
            let (Some(old), Some(copy)) =
                (function.reg_types.get(reg), function.param_types.get(slot))
            else {
                continue;
            };
            let retyped_copy = if copy == old {
                ty.clone()
            } else if copy == entry_parameter_ty(old) {
                entry_parameter_ty(ty).clone()
            } else {
                continue;
            };
            function.param_types[slot] = retyped_copy;
        }
    }
}

/// A judged rebind's operand and target types where they disagree.
type Mismatch = Box<(Ty, Ty)>;

/// Judge the rebinds of one block list and the regions below it, recording
/// each value rebind's `dest → value` and removing the instruction or place
/// step; the first mismatch is returned as its `(input, result)` types.
fn judge_blocks(
    block: &mut MirBlock,
    reg_types: &HashMap<u32, Ty>,
    shared: &HashMap<u32, Const>,
    agree: &dyn Fn(&Ty, &Ty) -> bool,
    aliases: &mut HashMap<u32, Reg>,
) -> Result<(), Mismatch> {
    let mut judged = OpBuilder::with_capacity(block.instrs.len());
    for mut instruction in std::mem::take(&mut block.instrs) {
        judged.at(&instruction);
        for region in instruction_regions_mut(&mut instruction) {
            judge_blocks(region, reg_types, shared, agree, aliases)?;
        }
        for place in instruction_places_mut(&mut instruction) {
            discharge_place(place, agree)?;
        }
        if let MirInstr::Rebind { dest, value } = instruction.instr {
            if let (Some(input), Some(result)) = (reg_types.get(&value.0), reg_types.get(&dest.0))
                && let (input, result) = rebound_types(input, result)
                && !agree(input, result)
            {
                return Err(Box::new((input.clone(), result.clone())));
            }
            match shared.get(&value.0) {
                Some(k) if reg_types.get(&value.0) != reg_types.get(&dest.0) => {
                    judged.push(MirInstr::Const { dest, k: k.clone() });
                }
                _ if retypes_address(reg_types, value, dest) => {
                    judged.push(MirInstr::PointerBitcast { dest, value });
                }
                _ if retypes_reference(reg_types, value, dest) => {
                    judged.push(MirInstr::Rebind { dest, value });
                }
                _ => {
                    aliases.insert(dest.0, value);
                }
            }
            continue;
        }
        judged.push_op(instruction);
    }
    block.instrs = judged.finish();
    Ok(())
}

/// Bitcast the address of each `pop.load` of `block` and its regions
/// that defines one of the `roots` a chain of rebinds retyped, when the
/// root's type is no longer its address's pointee as `LowerLIT` types it:
/// the load reads the storage at the type the program reads it at.
fn retype_loaded_roots(block: &mut MirBlock, function: &mut MirFunction, roots: &HashSet<u32>) {
    let mut out = OpBuilder::with_capacity(block.instrs.len());
    for mut instruction in std::mem::take(&mut block.instrs) {
        out.at(&instruction);
        for region in instruction_regions_mut(&mut instruction) {
            retype_loaded_roots(region, function, roots);
        }
        if let MirInstr::PopLoad { dest, pointer } = &mut *instruction
            && roots.contains(&dest.0)
            && let (Some(value_ty), Some(pointer_ty)) = (
                function.reg_types.get(&dest.0).cloned(),
                function.reg_types.get(&pointer.0).cloned(),
            )
            && let Some((element, space)) = pointer_ty
                .kind()
                .address_parts()
                .map(|(element, space)| (element.clone(), space))
            && !mojito_mir::mir::verify::accessible_as(&value_ty, &element)
        {
            let span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
            let mut address = *pointer;
            if !matches!(
                pointer_ty.kind(),
                mojito_types::types::TyKind::KgenPointer { .. }
            ) {
                let converted = mojito_mir::mir::fresh_register(
                    function,
                    Ty::kgen_pointer(element, space.clone()),
                    span.as_ref(),
                );
                out.push(MirInstr::PointerConvert {
                    dest: converted,
                    value: address,
                });
                address = converted;
            }
            let viewed = mojito_mir::mir::fresh_register(
                function,
                Ty::kgen_pointer(value_ty, space),
                span.as_ref(),
            );
            out.push(MirInstr::PointerBitcast {
                dest: viewed,
                value: address,
            });
            *pointer = viewed;
        }
        out.push_op(instruction);
    }
    block.instrs = out.finish();
}

/// Make each judged rebind of `block` and its regions between two
/// `!lit.ref`s whose referents `LowerLIT` types apart
/// ([`retypes_reference`]) the `pop.pointer.bitcast` of its address, as the
/// pin's rebind of the `!kgen.pointer`s `LowerLIT` lowers both to is: the
/// reference converts to its address, the address is bitcast to the
/// result's referent, and that address converts back to the result.
fn bitcast_references(block: &mut MirBlock, function: &mut MirFunction) {
    let mut out = OpBuilder::with_capacity(block.instrs.len());
    for mut instruction in std::mem::take(&mut block.instrs) {
        out.at(&instruction);
        for region in instruction_regions_mut(&mut instruction) {
            bitcast_references(region, function);
        }
        let MirInstr::Rebind { dest, value } = instruction.instr else {
            out.push_op(instruction);
            continue;
        };
        let address = |reg: Reg, function: &MirFunction| {
            function
                .reg_types
                .get(&reg.0)
                .and_then(|ty| ty.kind().address_parts())
                .map(|(referent, space)| Ty::kgen_pointer(referent.clone(), space))
        };
        let (Some(input), Some(result)) = (address(value, function), address(dest, function))
        else {
            out.push(MirInstr::Rebind { dest, value });
            continue;
        };
        let span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
        let from = mojito_mir::mir::fresh_register(function, input, span.as_ref());
        let to = mojito_mir::mir::fresh_register(function, result, span.as_ref());
        out.extend([
            MirInstr::PointerConvert { dest: from, value },
            MirInstr::PointerBitcast {
                dest: to,
                value: from,
            },
            MirInstr::PointerConvert { dest, value: to },
        ]);
    }
    block.instrs = out.finish();
}

/// Whether the rebind of the reference `value` to `dest` retypes the
/// storage it addresses: both are `!lit.ref`s whose referents agree only
/// as LLVM translation sees them, not as `LowerLIT` types them
/// (`StringSpan[True, o]` and `StringSpan[False, o]`).
fn retypes_reference(reg_types: &HashMap<u32, Ty>, value: Reg, dest: Reg) -> bool {
    let referent = |reg: Reg| match reg_types.get(&reg.0).map(Ty::kind) {
        Some(TyKind::Ref(reference)) => Some(&reference.referent),
        _ => None,
    };
    referent(value)
        .zip(referent(dest))
        .is_some_and(|(input, result)| !mojito_mir::mir::verify::accessible_as(result, input))
}

/// Make each `struct.create` or `lit.ref.pack.create` of `block` and its
/// regions that defines one of the `roots` a chain of rebinds retyped to a
/// `!kgen.struct` of `!kgen.pointer`s pass each element reference as its
/// pointer, as `LowerLIT` lowers a `lit.ref.pack.create` to the
/// `kgen.struct.create` of its elements' addresses.
fn retype_created_roots(block: &mut MirBlock, function: &mut MirFunction, roots: &HashSet<u32>) {
    let mut out = OpBuilder::with_capacity(block.instrs.len());
    for mut instruction in std::mem::take(&mut block.instrs) {
        out.at(&instruction);
        for region in instruction_regions_mut(&mut instruction) {
            retype_created_roots(region, function, roots);
        }
        if let MirInstr::MakeStruct { dest, fields }
        | MirInstr::MakeRefPack {
            dest,
            elems: fields,
        } = &mut *instruction
            && roots.contains(&dest.0)
            && let Some(TyKind::Tuple(elements)) = function.reg_types.get(&dest.0).map(Ty::kind)
        {
            let (dest, elements) = (*dest, elements.clone());
            let span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
            let mut converted = Vec::with_capacity(fields.len());
            for (field, element) in fields.iter().zip(&elements) {
                let is_reference = matches!(
                    function.reg_types.get(&field.0).map(Ty::kind),
                    Some(TyKind::Ref(_))
                );
                if is_reference && matches!(element.kind(), TyKind::KgenPointer { .. }) {
                    let pointer =
                        mojito_mir::mir::fresh_register(function, element.clone(), span.as_ref());
                    out.push(MirInstr::PointerConvert {
                        dest: pointer,
                        value: *field,
                    });
                    converted.push(pointer);
                } else {
                    converted.push(*field);
                }
            }
            *instruction = MirInstr::MakeStruct {
                dest,
                fields: converted,
            };
        }
        out.push_op(instruction);
    }
    block.instrs = out.finish();
}

/// Whether the rebinds `readers` alone read a chain's root, read `reads`
/// times, and the program reads every one of them at the same type
/// (`read_at`), so the root may take that type. One root has several
/// readers where `cse` merged the identical `struct.create`s of the
/// rebinds' operands, as MLIR's `CSE` merges the `lit.ref.pack.create`s two
/// `VariadicPack.get_as_kgen_pack` splices make of one variable.
fn read_at_one_type<'a>(
    readers: &[u32],
    reads: u32,
    read_at: impl Fn(u32) -> Option<&'a Ty>,
) -> bool {
    let mut types = readers.iter().map(|reader| read_at(*reader));
    let first = types.next();
    u32::try_from(readers.len()).is_ok_and(|count| count == reads)
        && types.all(|ty| ty == first.flatten() && ty.is_some())
}

/// Whether the rebind of the address `value` to `dest` retypes the storage
/// a load or store reads through it: both are `!kgen.pointer`s whose
/// pointees agree only as LLVM translation sees them, not as `LowerLIT`
/// types them (`View[True, o]` and `View[False, o]`).
fn retypes_address(reg_types: &HashMap<u32, Ty>, value: Reg, dest: Reg) -> bool {
    let pointee = |reg: Reg| match reg_types.get(&reg.0).map(Ty::kind) {
        Some(mojito_types::types::TyKind::KgenPointer { element, .. }) => Some(element),
        _ => None,
    };
    pointee(value)
        .zip(pointee(dest))
        .is_some_and(|(input, result)| !mojito_mir::mir::verify::accessible_as(result, input))
}

/// The constant each register of `function` defined once by a `const`
/// holds, when more than one instruction or terminator reads it.
fn shared_constants(function: &mut MirFunction) -> HashMap<u32, Const> {
    let mut reads = vec![0; function.n_regs as usize];
    count_register_reads(&mut function.body, &mut reads);
    let mut definitions = HashMap::<u32, u32>::new();
    let mut constants = HashMap::new();
    collect_constants(&function.body, &mut definitions, &mut constants);
    constants.retain(|reg, _| {
        definitions.get(reg) == Some(&1) && reads.get(*reg as usize).is_some_and(|n| *n > 1)
    });
    constants
}

/// Count every register `block` and its regions define, and record each
/// `const`'s value.
fn collect_constants(
    block: &MirBlock,
    definitions: &mut HashMap<u32, u32>,
    constants: &mut HashMap<u32, Const>,
) {
    for instruction in &block.instrs {
        let mut results = Vec::new();
        mojito_mir::mir::verify::instruction_result_regs(instruction, &mut results);
        for reg in results {
            *definitions.entry(reg.0).or_default() += 1;
        }
        if let MirInstr::Const { dest, k } = &**instruction {
            constants.insert(dest.0, k.clone());
        }
        for region in mojito_mir::mir::instruction_regions(instruction) {
            collect_constants(region, definitions, constants);
        }
    }
}

/// Record each `copy` of `block` and its regions as `dest → value`: a
/// retyped chain root a copy defines passes its type on to the copied
/// register when only the copy reads it, since a copy has its value's type.
fn collect_copies(block: &MirBlock, copies: &mut HashMap<u32, u32>) {
    for instruction in &block.instrs {
        if let MirInstr::CopyValue { dest, value, .. } = &**instruction {
            copies.insert(dest.0, value.0);
        }
        for region in mojito_mir::mir::instruction_regions(instruction) {
            collect_copies(region, copies);
        }
    }
}

/// Erase a place's rebind steps, judging each against the type it applies
/// to: the storage's own type must agree with the one the rebind names, as
/// LLVM translation sees both.
fn discharge_place(place: &mut MirPlace, agree: &dyn Fn(&Ty, &Ty) -> bool) -> Result<(), Mismatch> {
    if !place.proj.iter().any(|step| matches!(step, Proj::Rebind)) {
        return Ok(());
    }
    let mut applied = place_base_ty(place);
    for (step, ty) in place.proj.iter().zip(&place.projection_tys) {
        if let (Proj::Rebind, Some(input)) = (step, applied)
            && !agree(input, ty)
        {
            return Err(Box::new((input.clone(), ty.clone())));
        }
        applied = Some(ty);
    }
    *place = place.storage().into_owned();
    Ok(())
}

/// Read every use of a judged value rebind's `dest` as its operand.
fn rename_blocks(block: &mut MirBlock, aliases: &HashMap<u32, Reg>) {
    let resolve = |reg: &mut Reg| {
        while let Some(value) = aliases.get(&reg.0) {
            *reg = *value;
        }
    };
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            rename_blocks(region, aliases);
        }
        instruction_regs_mut(instruction)
            .into_iter()
            .for_each(resolve);
    }
    terminator_regs_mut(&mut block.term)
        .into_iter()
        .for_each(resolve);
}
