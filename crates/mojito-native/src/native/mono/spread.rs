//! Whole-pack spreads in an instance: a call, a method call, or a nested
//! `def`'s call that spreads the caller's collector (`show(*args)`,
//! `Sink().take(*args)`, `count(*args^)`) passes that pack itself once the
//! bindings close it, as upstream's call passes the `VariadicPack`; an LLVM
//! intrinsic call (upstream's loaded `!kgen.pack` operand) takes the bound
//! pack's elements instead. A `kgen.struct.concat` (a collector a call
//! concatenates from plain operands and unpacked packs) is expanded into
//! its operands' elements once their lengths are bound. A value pack
//! spread into a bracket (`f[*vs]()`) retires once the call names its
//! instance. The collector a call builds (a `VariadicPack`, or a
//! homogeneous collector's `VariadicList`) stays the one operand it passes.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_mir::mir::Proj;
use mojito_types::types::TyKind;

/// Check every whole-pack spread of the instance: the spread argument's
/// register, the caller's collector read in place or moved, must be typed
/// the bound pack's tuple, and the call passes it unchanged. A spread whose
/// pack the bindings leave open is the instance's unsupported boundary. A
/// spread into an LLVM intrinsic call is expanded: each element is read from
/// the collector's element place (or moved out of it, when the caller
/// transferred the pack) and passed as one of its arguments, the call's
/// `spread` cleared and the collector's own read gone.
pub(super) fn expand_pack_spreads(
    template: &str,
    function: &mut MirFunction,
) -> Result<(), MonoError> {
    let MirFunction {
        body,
        n_regs,
        var_tys,
        reg_types,
        spans,
        ..
    } = function;
    let mut tables = SpreadTables {
        template,
        n_regs,
        var_tys,
        reg_types,
        spans,
    };
    expand_struct_concat(body, &mut tables);
    expand_load_indirect(body, &mut tables);
    expand_in_block(body, &mut tables)
}

/// Retire the bound list of a value pack spread into a bracket
/// (`f[*vs]()`, `PL[*vs]()`): the call it fed names its instance, whose key
/// holds the list, and no register reads it.
pub(super) fn retire_forwarded_packs(function: &mut MirFunction) {
    let forwarded: HashSet<u32> = function
        .reg_types
        .iter()
        .filter(|(_, ty)| matches!(ty.kind(), TyKind::VariadicPack(_)))
        .map(|(register, _)| *register)
        .collect();
    if forwarded.is_empty() {
        return;
    }
    let mut retired = HashSet::new();
    retire_in_blocks(&mut function.body, &forwarded, &mut retired);
    function
        .reg_types
        .retain(|register, _| !retired.contains(register));
}

struct SpreadTables<'a> {
    template: &'a str,
    n_regs: &'a mut u32,
    var_tys: &'a HashMap<mojito_hir::hir::VarId, Ty>,
    reg_types: &'a mut HashMap<u32, Ty>,
    spans: &'a mut mojito_mir::mir::SpanTable,
}

/// The collector a spread register reads: its place and whether the read
/// moved the pack out of its slot.
struct Collector {
    place: MirPlace,
    moved: bool,
}

/// Expand the spreads of `block` and its regions. A spread's collector is
/// read once, before the call in its block.
fn expand_in_block(block: &mut MirBlock, tables: &mut SpreadTables<'_>) -> Result<(), MonoError> {
    let mut index = 0;
    while index < block.instrs.len() {
        let regions = mojito_mir::mir::instruction_regions_mut(&mut block.instrs[index]);
        if !regions.is_empty() {
            for region in regions {
                expand_in_block(region, tables)?;
            }
            index += 1;
            continue;
        }
        let Some((position, pack)) = spread_operands(&mut block.instrs[index])
            .and_then(|call| call.spread.map(|position| (position, call.args[position])))
        else {
            index += 1;
            continue;
        };
        let read = block.instrs[..index]
            .iter()
            .rposition(|instruction| defines(instruction, pack));
        // An LLVM intrinsic call over a loaded struct no collector slot
        // holds (a call's result passed directly) passes its elements, read
        // out of the register, as `pop.call_llvm_intrinsic` takes a
        // `!kgen.struct`'s elements.
        let register_elements = match tables.reg_types.get(&pack.0).map(Ty::kind) {
            Some(TyKind::Tuple(elements))
                if matches!(&block.instrs[index], MirInstr::CallLlvmIntrinsic { .. })
                    && read.is_none_or(|read| {
                        literal_tuple(&block.instrs[read], tables.reg_types).is_none()
                            && collector_read(&block.instrs[read], pack, tables.var_tys).is_none()
                    }) =>
            {
                Some(elements.clone())
            }
            _ => None,
        };
        if let Some(elements) = register_elements {
            index += spread_register_elements(block, index, position, pack, &elements, tables);
            continue;
        }
        // A collector the callee no longer takes (an unused argument whose
        // read the removal erased) is dropped with the call's rewrite.
        let Some(read) = read else {
            index += 1;
            continue;
        };
        // An LLVM intrinsic call over the loaded elements a tuple holds
        // (`VariadicPack`'s expanded `kgen.struct.load_indirect`)
        // passes them.
        if matches!(&block.instrs[index], MirInstr::CallLlvmIntrinsic { .. })
            && let Some(elems) = literal_tuple(&block.instrs[read], tables.reg_types)
        {
            let elems = elems.to_vec();
            let call = spread_operands(&mut block.instrs[index])
                .expect("the spread call was matched above");
            call.args.splice(position..=position, elems);
            *call.spread = None;
            index += 1;
            continue;
        }
        // The collector the call builds is the one operand it passes, as
        // is a homogeneous collector's `VariadicList` and a forwarded
        // `VariadicPack`.
        if literal_tuple(&block.instrs[read], tables.reg_types).is_some()
            || tables.reg_types.get(&pack.0).is_some_and(|ty| {
                mojito_types::types::variadic_list_element(ty).is_some()
                    || mojito_types::types::variadic_pack_owned(ty).is_some()
            })
        {
            index += 1;
            continue;
        }
        let elements = match tables.reg_types.get(&pack.0).map(Ty::kind) {
            Some(TyKind::Tuple(elements)) => elements.clone(),
            _ => return Err(tables.error("a spread's pack is still a parameter")),
        };
        // Any callee takes the caller's pack itself; an LLVM intrinsic call
        // passes the loaded pack's elements.
        if !matches!(&block.instrs[index], MirInstr::CallLlvmIntrinsic { .. }) {
            index += 1;
            continue;
        }
        let collector = collector_read(&block.instrs[read], pack, tables.var_tys)
            .ok_or_else(|| tables.error("a spread reads no collector"))?;
        let span = tables.spans.0.get(&pack.0).cloned();
        let mut loads = Vec::with_capacity(elements.len());
        let mut registers = Vec::with_capacity(elements.len());
        for (element_index, element) in elements.into_iter().enumerate() {
            let dest = Reg(*tables.n_regs);
            *tables.n_regs += 1;
            tables.reg_types.insert(dest.0, element.clone());
            if let Some(span) = &span {
                tables.spans.0.insert(dest.0, span.clone());
            }
            let mut place = collector.place.clone();
            place.project(Proj::ConstIndex(element_index), element);
            loads.push(if collector.moved {
                MirInstr::MovePlace { dest, place }
            } else {
                MirInstr::LoadPlace { dest, place }
            });
            registers.push(dest);
        }
        let call =
            spread_operands(&mut block.instrs[index]).expect("the spread call was matched above");
        call.args
            .splice(position..=position, registers.iter().copied());
        *call.spread = None;
        tables.reg_types.remove(&pack.0);
        tables.spans.0.remove(&pack.0);
        // A moved pack's drop once the call returns becomes its elements',
        // first to last, as a `Tuple`'s destroys them.
        if collector.moved
            && let Some(drop) = block.instrs[index..].iter().position(
                |instruction| matches!(instruction, MirInstr::Drop { reg, .. } if *reg == pack),
            )
        {
            block.instrs.splice(
                index + drop..=index + drop,
                registers.into_iter().map(|reg| MirInstr::Drop {
                    reg,
                    destructor: None,
                }),
            );
        }
        let inserted = loads.len();
        block.instrs.splice(index..index, loads);
        // The collector's whole read is dead once the elements are read.
        block.instrs.remove(read);
        index = index + inserted - 1;
    }
    Ok(())
}

/// Pass the elements of the literal struct `pack` to the LLVM intrinsic
/// call at `index` in its spread `position`, each its `struct.extract`
/// of the register; returns how many instructions the call moved by,
/// itself included.
fn spread_register_elements(
    block: &mut MirBlock,
    index: usize,
    position: usize,
    pack: Reg,
    elements: &[Ty],
    tables: &mut SpreadTables<'_>,
) -> usize {
    let span = tables.spans.0.get(&pack.0).cloned();
    let mut fresh = |ty: Ty| {
        let register = Reg(*tables.n_regs);
        *tables.n_regs += 1;
        tables.reg_types.insert(register.0, ty);
        if let Some(span) = &span {
            tables.spans.0.insert(register.0, span.clone());
        }
        register
    };
    let mut reads = Vec::with_capacity(elements.len() * 2);
    let mut values = Vec::with_capacity(elements.len());
    for (element_index, element) in elements.iter().enumerate() {
        let value = fresh(element.clone());
        reads.push(MirInstr::StructExtract {
            dest: value,
            base: pack,
            index: element_constant(element_index),
        });
        values.push(value);
    }
    let call = spread_operands(&mut block.instrs[index]).expect("the spread call was matched");
    call.args.splice(position..=position, values);
    *call.spread = None;
    let inserted = reads.len();
    block.instrs.splice(index..index, reads);
    inserted + 1
}

/// The operands a whole-pack spread rewrites on a direct call, a method
/// call, an indirect call of a nested `def`, or an LLVM intrinsic call: its
/// position and the positional arguments.
struct SpreadOperands<'a> {
    spread: &'a mut Option<usize>,
    args: &'a mut Vec<Reg>,
}

const fn spread_operands(instruction: &mut MirInstr) -> Option<SpreadOperands<'_>> {
    match instruction {
        MirInstr::Call { spread, args, .. }
        | MirInstr::MethodCall { spread, args, .. }
        | MirInstr::CallIndirect { spread, args, .. }
        | MirInstr::CallLlvmIntrinsic { spread, args, .. } => Some(SpreadOperands { spread, args }),
        _ => None,
    }
}

/// Expand each `kgen.struct.concat` of `block` whose operands are closed
/// literal structs into the `struct.extract` of every element of each, in
/// order, and the `struct.create` of them, as upstream's
/// `LowerCallingConventions` expands it once the lists are concrete.
fn expand_struct_concat(block: &mut MirBlock, tables: &mut SpreadTables<'_>) {
    let mut index = 0;
    while index < block.instrs.len() {
        for region in mojito_mir::mir::instruction_regions_mut(&mut block.instrs[index]) {
            expand_struct_concat(region, tables);
        }
        let MirInstr::StructConcat { dest, structs } = &block.instrs[index] else {
            index += 1;
            continue;
        };
        let dest = *dest;
        let operands: Option<Vec<(Reg, Vec<Ty>)>> = structs
            .iter()
            .map(|operand| {
                let elements = tables
                    .reg_types
                    .get(&operand.0)
                    .and_then(mojito_types::types::literal_struct_elements)?;
                let open = elements.iter().any(|element| {
                    let element = match element.kind() {
                        TyKind::KgenPointer { element, .. } => element,
                        TyKind::Ref(reference) => &reference.referent,
                        _ => element,
                    };
                    mojito_types::types::pack_spread(std::slice::from_ref(element)).is_some()
                        || mojito_types::types::list_spread(element).is_some()
                });
                (!open).then_some((*operand, elements))
            })
            .collect();
        let Some(operands) = operands else {
            index += 1;
            continue;
        };
        let span = tables.spans.0.get(&dest.0).cloned();
        let mut extracts = Vec::new();
        let mut fields = Vec::new();
        for (operand, elements) in operands {
            for (element_index, element) in elements.into_iter().enumerate() {
                let register = Reg(*tables.n_regs);
                *tables.n_regs += 1;
                tables.reg_types.insert(register.0, element);
                if let Some(span) = &span {
                    tables.spans.0.insert(register.0, span.clone());
                }
                extracts.push(MirInstr::StructExtract {
                    dest: register,
                    base: operand,
                    index: element_constant(element_index),
                });
                fields.push(register);
            }
        }
        extracts.push(MirInstr::MakeStruct { dest, fields });
        let inserted = extracts.len();
        block.instrs.splice(index..=index, extracts);
        index += inserted;
    }
}

/// Expand each `kgen.struct.load_indirect` of `blocks` over a bound
/// literal struct of `!kgen.pointer`s into a load through each pointer
/// (its `struct.extract`, then `pop.load`) and the `struct.create` of the
/// values' literal struct, as upstream's LLVM lowering loads each pointer.
fn expand_load_indirect(block: &mut MirBlock, tables: &mut SpreadTables<'_>) {
    let mut index = 0;
    while index < block.instrs.len() {
        for region in mojito_mir::mir::instruction_regions_mut(&mut block.instrs[index]) {
            expand_load_indirect(region, tables);
        }
        let MirInstr::LoadIndirect { dest, pack } = block.instrs[index] else {
            index += 1;
            continue;
        };
        let Some(elements) = tables
            .reg_types
            .get(&pack.0)
            .and_then(mojito_types::types::pointer_struct_pointees)
        else {
            index += 1;
            continue;
        };
        let span = tables.spans.0.get(&dest.0).cloned();
        let mut fresh = |ty: Ty| {
            let register = Reg(*tables.n_regs);
            *tables.n_regs += 1;
            tables.reg_types.insert(register.0, ty);
            if let Some(span) = &span {
                tables.spans.0.insert(register.0, span.clone());
            }
            register
        };
        let mut reads = Vec::with_capacity(elements.len() * 2 + 1);
        let mut values = Vec::with_capacity(elements.len());
        for (element_index, element) in elements.iter().enumerate() {
            let pointer = fresh(Ty::kgen_pointer(
                element.clone(),
                mojito_types::types::AddressSpaceSlot::GENERIC,
            ));
            reads.push(MirInstr::StructExtract {
                dest: pointer,
                base: pack,
                index: element_constant(element_index),
            });
            let value = fresh(element.clone());
            reads.push(MirInstr::PopLoad {
                dest: value,
                pointer,
            });
            values.push(value);
        }
        reads.push(MirInstr::MakeStruct {
            dest,
            fields: values,
        });
        let inserted = reads.len();
        block.instrs.splice(index..=index, reads);
        index += inserted;
    }
}

/// The collector the register `pack` was read from, among the instructions
/// before the call: a whole place load (a read pack), a whole move (a
/// transferred pack), or a variable move.
fn collector_read(
    instruction: &MirInstr,
    pack: Reg,
    var_tys: &HashMap<mojito_hir::hir::VarId, Ty>,
) -> Option<Collector> {
    match instruction {
        MirInstr::LoadPlace { dest, place } if *dest == pack => Some(Collector {
            place: place.clone(),
            moved: false,
        }),
        MirInstr::MovePlace { dest, place } if *dest == pack => Some(Collector {
            place: place.clone(),
            moved: true,
        }),
        MirInstr::UseVar {
            dest, var, mode, ..
        } if *dest == pack => Some(Collector {
            place: MirPlace::root(*var, var_tys.get(var).cloned()),
            moved: mode.moves(),
        }),
        _ => None,
    }
}

/// The `index` attribute of a pack's element `element_index`.
fn element_constant(element_index: usize) -> Const {
    Const::Int(i64::try_from(element_index).expect("a pack's arity fits an Int"))
}

/// The elements `instruction` gathers when it is the `struct.create` of a
/// literal struct of values (a `TyKind::Tuple`), upstream's
/// `kgen.struct.create`.
fn literal_tuple<'i>(instruction: &'i MirInstr, reg_types: &HashMap<u32, Ty>) -> Option<&'i [Reg]> {
    match instruction {
        MirInstr::MakeStruct { dest, fields }
            if reg_types
                .get(&dest.0)
                .is_some_and(|ty| matches!(ty.kind(), TyKind::Tuple(_))) =>
        {
            Some(fields)
        }
        _ => None,
    }
}

fn defines(instruction: &MirInstr, register: Reg) -> bool {
    matches!(
        instruction,
        MirInstr::LoadPlace { dest, .. }
            | MirInstr::MovePlace { dest, .. }
            | MirInstr::UseVar { dest, .. }
            | MirInstr::MakeStruct { dest, .. }
            if *dest == register
    )
}

impl SpreadTables<'_> {
    fn error(&self, construct: &str) -> MonoError {
        MonoError {
            kind: MonoErrorKind::Unsupported,
            function: Some(self.template.to_string()),
            construct: construct.to_string(),
        }
    }
}

fn retire_in_blocks(block: &mut MirBlock, forwarded: &HashSet<u32>, retired: &mut HashSet<u32>) {
    block.instrs.retain_mut(|instruction| match instruction {
        MirInstr::Const {
            dest,
            k: Const::Value(CtValue::Tuple(_)),
        } if forwarded.contains(&dest.0) => {
            retired.insert(dest.0);
            false
        }
        instruction => {
            for region in mojito_mir::mir::instruction_regions_mut(instruction) {
                retire_in_blocks(region, forwarded, retired);
            }
            true
        }
    });
}
