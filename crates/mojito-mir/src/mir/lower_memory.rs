//! `lower-memory`: concrete MIR's variable slots, places, and references
//! lowered to upstream's memory ops, as upstream's `LowerLIT` rewrites
//! `lit.var.decl`, the `lit.ref` ops, and `lit.ref.struct.ger` in its type
//! phase (`docs/memory-lowering-plan.md`, M2).
//!
//! Each slot becomes a `pop.stack_allocation` whose register holds its
//! address: at its one `var.declare` when every use of the slot follows
//! it in that block, else at the function's entry. A parameter is an
//! entry register: a by-address one (and an initializer's `out self`) is
//! the address of the storage the call binds, which the slot's uses then
//! address; a by-value one holds the operand, which the entry stores into
//! an allocation of its own. A place becomes a chain of `kgen.struct.gep`,
//! `array.gep`, `pop.offset`, and `pop.variant.bitcast` ops from its
//! root's address, a load of a stored pointer where it reads through one;
//! a slot or place access becomes a `pop.load` or a `pop.store`, and
//! `ref.read` and `ref.write` are those ops. A move is a plain load, as at
//! the pin. A raise edge, a `try`, and the function name the address of
//! their error slot's allocation, and a closure the addresses of the
//! places it captures.
//!
//! It runs first in the concrete pipelines, over the elaborator's output,
//! and again before each backend, which admits what those pipelines
//! lowered and lowers each compile-time application's fragment. An access the lowering
//! cannot address becomes an `unsupported` op, which traps only when
//! reached.

use crate::mir::{
    ConcreteMir, Const, ErrorSlot, FuncRef, LoweredMir, MirBlock, MirDeclarations, MirFunction,
    MirInstr, MirPlace, MirProgram, ParameterBinding, Proj, Reg, UseMode, instruction_regions,
    instruction_regions_mut, instruction_slots, parameter_bindings, place_holds_reference,
};
use mojito_hir::hir::VarId;
use mojito_types::mlir::PopOp;
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, lit_lowered_type};
use std::collections::HashMap;

/// Lower every function of the concrete `program` and admit the result as
/// lowered MIR, or return the lowered verifier's findings.
///
/// # Errors
///
/// The findings of [`crate::mir::verify::verify_lowered`].
pub fn lower_memory(program: ConcreteMir) -> Result<LoweredMir, Vec<String>> {
    let mut program = program.into_program();
    let MirProgram {
        functions,
        declarations,
        ..
    } = &mut program;
    lower_functions_memory(functions, declarations);
    LoweredMir::verified(program)
}

/// Lower each of `functions` that is not lowered already
/// ([`MirFunction::is_lowered_only`]), and return the index of each
/// function lowered, ascending.
///
/// It reads every function's parameter bindings first. It is the
/// `lower-memory` pass at the head of the concrete pipelines. A lowered
/// body is left alone, so the lowering before each backend admits what
/// those pipelines already lowered.
pub fn lower_functions_memory(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
) -> Vec<usize> {
    let bindings: HashMap<String, Vec<ParameterBinding>> = functions
        .iter()
        .map(|(name, function)| {
            (
                name.clone(),
                parameter_bindings(name, function, declarations),
            )
        })
        .collect();
    functions
        .iter_mut()
        .enumerate()
        .filter(|(_, (_, function))| !function.is_lowered_only())
        .map(|(at, (name, function))| {
            lower_function(name, function, declarations, &bindings);
            at
        })
        .collect()
}

/// Lower `function`, named `name`, whose callees bind their parameters as
/// `bindings` records by name.
fn lower_function(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    bindings: &HashMap<String, Vec<ParameterBinding>>,
) {
    let declared = declared_here(function);
    let int_consts = int_constants(&function.body);
    let mut body = std::mem::take(&mut function.body);
    let reg_types = std::mem::take(&mut function.reg_types);
    let (entry_regs, error_slot, n_regs, reg_types) = {
        let mut lowering = Lowering {
            function: &*function,
            declarations,
            bindings,
            own: bindings.get(name).cloned().unwrap_or_default(),
            declared,
            addresses: Vec::new(),
            made: HashMap::new(),
            bound: HashMap::new(),
            int_consts,
            n_regs: function.n_regs,
            reg_types,
        };
        let mut prologue = Vec::new();
        let entry_regs = lowering.bind_slots(&mut prologue);
        lowering.lower_block(&mut body);
        prologue.append(&mut body.instrs);
        body.instrs = prologue;
        let error_slot = match function.error_slot {
            Some(ErrorSlot::Var(var)) => lowering.address_of(var).map(ErrorSlot::Address),
            other => other,
        };
        (entry_regs, error_slot, lowering.n_regs, lowering.reg_types)
    };
    function.body = body;
    function.n_regs = n_regs;
    function.reg_types = reg_types;
    function.entry_regs = entry_regs;
    function.error_slot = error_slot;
    function.n_vars = 0;
    function.var_names.clear();
    function.var_tys.clear();
    function.ref_bindings.clear();
    // A concrete instance removes no argument; a generator's removals name
    // the slots the lowering retires.
    function.removed_args.clear();
    function.callee_removed_args.clear();
    for (_, origin) in function.spans.0.values_mut() {
        *origin = None;
    }
}

/// The lowering of one function.
struct Lowering<'a> {
    function: &'a MirFunction,
    declarations: &'a MirDeclarations,
    bindings: &'a HashMap<String, Vec<ParameterBinding>>,
    /// How a call binds each of this function's parameters.
    own: Vec<ParameterBinding>,
    /// Whether each slot is allocated at its declaration
    /// ([`declared_here`]).
    declared: Vec<bool>,
    /// The register holding each slot's address, `None` for a slot of no
    /// type.
    addresses: Vec<Option<Reg>>,
    /// The place each `ref.make` made, by its register, and the type it
    /// designates.
    made: HashMap<u32, (MirPlace, Ty)>,
    /// The place each reference binding binds, by its slot, when it
    /// binds a made reference.
    bound: HashMap<VarId, (MirPlace, Ty)>,
    /// The `Int` constants of the function's registers.
    int_consts: HashMap<u32, i64>,
    n_regs: u32,
    reg_types: HashMap<u32, Ty>,
}

impl Lowering<'_> {
    /// Give each slot its address register, the parameters' entry
    /// registers in order, and the entry ops that bind them: a by-value
    /// parameter's allocation and store, and the allocation of each slot
    /// not allocated at its declaration.
    fn bind_slots(&mut self, prologue: &mut Vec<MirInstr>) -> Vec<Reg> {
        let function = self.function;
        let mut entry_regs = Vec::with_capacity(function.n_params);
        for var in 0..function.n_vars {
            let slot = var as VarId;
            let Some(storage) = self.storage_ty(slot) else {
                self.addresses.push(None);
                if var < function.n_params {
                    let param = function
                        .param_types
                        .get(var)
                        .cloned()
                        .unwrap_or_else(Ty::none);
                    entry_regs.push(self.fresh(param));
                }
                continue;
            };
            let pointer = kgen_pointer(storage.clone());
            if var < function.n_params {
                match self
                    .own
                    .get(var)
                    .copied()
                    .unwrap_or(ParameterBinding::Value)
                {
                    ParameterBinding::Address | ParameterBinding::Out => {
                        let entry = self.fresh(pointer);
                        entry_regs.push(entry);
                        self.addresses.push(Some(entry));
                    }
                    ParameterBinding::Value => {
                        let entry = self.fresh(storage);
                        let allocation = self.fresh(pointer);
                        entry_regs.push(entry);
                        prologue.push(MirInstr::StackAllocation {
                            dest: allocation,
                            name: self.source_name(slot),
                        });
                        prologue.push(MirInstr::PopStore {
                            value: entry,
                            pointer: allocation,
                        });
                        self.addresses.push(Some(allocation));
                    }
                }
                continue;
            }
            let allocation = self.fresh(pointer);
            self.addresses.push(Some(allocation));
            if !self.declared.get(var).copied().unwrap_or(false) {
                prologue.push(MirInstr::StackAllocation {
                    dest: allocation,
                    name: self.source_name(slot),
                });
            }
        }
        entry_regs
    }

    /// Lower `block` and its regions in program order.
    fn lower_block(&mut self, block: &mut MirBlock) {
        let instructions = std::mem::take(&mut block.instrs);
        let mut out = Vec::with_capacity(instructions.len());
        for instruction in instructions {
            let mnemonic = crate::mir::text::instruction_mnemonic(&instruction);
            let mut lowered = Vec::new();
            match self
                .lower_instruction(instruction, &mut lowered)
                .and_then(|()| self.typed_accesses(lowered))
            {
                Ok(mut lowered) => out.append(&mut lowered),
                Err(what) => out.push(MirInstr::Unsupported(format!(
                    "lower-memory: {mnemonic}{what}"
                ))),
            }
        }
        block.instrs = out;
    }

    /// Append the lowering of `instruction` to `out`, or say why there is
    /// none.
    fn lower_instruction(
        &mut self,
        mut instruction: MirInstr,
        out: &mut Vec<MirInstr>,
    ) -> Result<(), String> {
        match instruction {
            MirInstr::DeclareVar { var } => {
                if self.declared_here(var) {
                    out.push(MirInstr::StackAllocation {
                        dest: self.address(var)?,
                        name: self.source_name(var),
                    });
                }
                return Ok(());
            }
            MirInstr::DefVar { var, src, .. } => {
                self.record_binding(var, src);
                out.push(MirInstr::PopStore {
                    value: src,
                    pointer: self.address(var)?,
                });
                return Ok(());
            }
            MirInstr::UseVar {
                dest,
                var,
                mode,
                constructor,
            } => return self.lower_use_var(dest, var, mode, constructor, out),
            MirInstr::LoadPlace { dest, ref place } => {
                let (mut address, ty) = self.place_address(place, out)?;
                // A load of a whole slot holding an address, into a
                // register typed as its referent, reads through it.
                if let TyKind::Ref(reference) = ty.kind()
                    && self.holds_reference(place)
                    && self
                        .reg_type(dest)
                        .is_some_and(|loaded| !matches!(loaded.kind(), TyKind::Ref(_)))
                {
                    let handle = self.fresh(ty.clone());
                    out.push(MirInstr::PopLoad {
                        dest: handle,
                        pointer: address,
                    });
                    address = self.pointer_to(handle, &reference.referent, out)?;
                }
                out.push(MirInstr::PopLoad {
                    dest,
                    pointer: address,
                });
                return Ok(());
            }
            MirInstr::MovePlace { dest, ref place } => {
                let (address, _) = self.place_address(place, out)?;
                out.push(MirInstr::PopLoad {
                    dest,
                    pointer: address,
                });
                return Ok(());
            }
            MirInstr::Store { ref place, src } => {
                let (address, _) = self.place_address(place, out)?;
                out.push(MirInstr::PopStore {
                    value: src,
                    pointer: address,
                });
                return Ok(());
            }
            MirInstr::StoreRef {
                ref place,
                reference,
            } => {
                let (address, _) = self.place_address(place, out)?;
                out.push(MirInstr::PopStore {
                    value: reference,
                    pointer: address,
                });
                return Ok(());
            }
            MirInstr::MakeRef { dest, ref place } => {
                let (address, ty) = self.place_address(place, out)?;
                // A whole slot holding an address re-borrows: the made
                // reference is the address the slot stores.
                let (address, designated) = match ty.kind() {
                    TyKind::Ref(reference) if self.holds_reference(place) => {
                        let referent = reference.referent.clone();
                        let handle = self.fresh(ty.clone());
                        out.push(MirInstr::PopLoad {
                            dest: handle,
                            pointer: address,
                        });
                        (handle, referent)
                    }
                    _ => (address, ty),
                };
                self.made.insert(dest.0, (place.clone(), designated));
                self.retype(address, dest, out)?;
                return Ok(());
            }
            MirInstr::ReadRef { dest, reference } => {
                let pointer = self.accessible(reference, out)?;
                out.push(MirInstr::PopLoad { dest, pointer });
                return Ok(());
            }
            MirInstr::WriteRef { reference, value } => {
                let pointer = self.accessible(reference, out)?;
                out.push(MirInstr::PopStore { value, pointer });
                return Ok(());
            }
            MirInstr::PopLoad { dest, pointer } => {
                let pointer = self.accessible(pointer, out)?;
                out.push(MirInstr::PopLoad { dest, pointer });
                return Ok(());
            }
            MirInstr::PopStore { value, pointer } => {
                let pointer = self.accessible(pointer, out)?;
                out.push(MirInstr::PopStore { value, pointer });
                return Ok(());
            }
            MirInstr::MakeClosure {
                ref mut captures,
                ref mut captured,
                ..
            } => {
                for capture in std::mem::take(captures) {
                    let (address, ty) = self.place_address(&capture.place, out)?;
                    let address = match ty.kind() {
                        TyKind::Ref(reference) if self.holds_reference(&capture.place) => {
                            let referent = reference.referent.clone();
                            let handle = self.fresh(ty.clone());
                            out.push(MirInstr::PopLoad {
                                dest: handle,
                                pointer: address,
                            });
                            self.pointer_to(handle, &referent, out)?
                        }
                        _ => address,
                    };
                    captured.push(address);
                }
            }
            MirInstr::DropVar { .. }
            | MirInstr::ConsumeVar { .. }
            | MirInstr::DropPlace { .. }
            | MirInstr::MarkInitialized { .. }
            | MirInstr::MarkDestroyed { .. }
            | MirInstr::KeepAlive { .. }
            | MirInstr::EstablishLoans { .. }
            | MirInstr::InvalidateInteriors { .. } => {
                return Err(", which concrete MIR holds none of".to_string());
            }
            MirInstr::Try {
                error: Some(ErrorSlot::Var(var)),
                ..
            } => {
                let address = self.address(var)?;
                if let MirInstr::Try { error, .. } = &mut instruction {
                    *error = Some(ErrorSlot::Address(address));
                }
            }
            _ => {}
        }
        if let Some(raises) = instruction.raise_edge_mut()
            && let ErrorSlot::Var(var) = raises.error
        {
            raises.error = ErrorSlot::Address(self.address(var)?);
        }
        clear_capture_accesses(&mut instruction);
        for region in instruction_regions_mut(&mut instruction) {
            self.lower_block(region);
        }
        out.push(instruction);
        Ok(())
    }

    /// `var.use`: a load of the slot, its address for a borrow the
    /// register holds as a reference, or a call of the `__copyinit__` or
    /// `__moveinit__` the use names, binding `out self` and the slot.
    fn lower_use_var(
        &mut self,
        dest: Reg,
        var: VarId,
        mode: UseMode,
        constructor: Option<mojito_types::symbol_ref::SymbolRef>,
        out: &mut Vec<MirInstr>,
    ) -> Result<(), String> {
        let address = self.address(var)?;
        if let Some(constructor) = constructor {
            let source = match self.bindings.get(constructor.as_str()).map(Vec::as_slice) {
                Some([ParameterBinding::Out, ParameterBinding::Address]) => address,
                Some([ParameterBinding::Out, ParameterBinding::Value]) => {
                    let storage = self
                        .storage_ty(var)
                        .ok_or_else(|| format!(" of the untyped slot ${var}"))?;
                    let value = self.fresh(storage);
                    out.push(MirInstr::PopLoad {
                        dest: value,
                        pointer: address,
                    });
                    value
                }
                _ => return Err(format!(" through `{constructor}`, which is no constructor")),
            };
            out.push(MirInstr::Call {
                dest,
                func: FuncRef(constructor),
                raises: None,
                args: vec![source],
                capture_accesses: Vec::new(),
                param_arg_regs: Vec::new(),
                receiver: None,
                instantiated_args: Vec::new(),
                spread: None,
            });
            return Ok(());
        }
        let dest_ty = self.reg_type(dest).cloned();
        let borrow = matches!(mode, UseMode::BorrowShared | UseMode::BorrowMut)
            && dest_ty
                .as_ref()
                .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)));
        // A by-address parameter typed as a reference to its value binds
        // the value's storage: the reference it holds is that address.
        let aliased = self.aliases_reference(var)
            && dest_ty
                .as_ref()
                .is_some_and(|ty| ty.kind().address_parts().is_some());
        if borrow || aliased {
            return self.retype(address, dest, out);
        }
        out.push(MirInstr::PopLoad {
            dest,
            pointer: address,
        });
        Ok(())
    }

    /// The address `place` designates, a `!kgen.pointer`, beside the type
    /// of the storage there, with the ops computing it appended to `out`:
    /// upstream's `LowerLIT` making a `lit.ref.struct.ger` chain into GEPs.
    fn place_address(
        &mut self,
        place: &MirPlace,
        out: &mut Vec<MirInstr>,
    ) -> Result<(Reg, Ty), String> {
        let function = self.function;
        let root_ty = function
            .var_tys
            .get(&place.root)
            .or(place.root_ty.as_ref())
            .cloned()
            .ok_or_else(|| format!(" of the untyped place root ${}", place.root))?;
        let through = place.through.unwrap_or(place.root);
        let through_ty = function
            .var_tys
            .get(&through)
            .cloned()
            .unwrap_or_else(|| root_ty.clone());
        // A reference binding's place, when the binding's own place
        // prefixes this one: its handle already addresses that prefix.
        let recorded = place
            .through
            .filter(|through| *through != place.root)
            .and_then(|through| {
                let (recorded, ty) = self.bound.get(&through)?;
                (recorded.root == place.root
                    && recorded.proj.len() <= place.proj.len()
                    && recorded
                        .proj
                        .iter()
                        .zip(&place.proj)
                        .all(|(a, b)| projections_agree(a, b)))
                .then(|| (ty.clone(), recorded.proj.len()))
            });
        // A pointer local read through itself designates its pointee.
        let designated = match root_ty.kind() {
            TyKind::Ref(reference) if function.binds_reference(place.root) => {
                reference.referent.clone()
            }
            pointer
                if place.through == Some(place.root)
                    && !self.binds_caller_storage(place.root)
                    && let Some((element, _)) = pointer.pointer_layout() =>
            {
                element.clone()
            }
            _ => root_ty.clone(),
        };
        let (mut ty, mut address, projected) = if let Some((ty, projected)) = recorded {
            let handle = self.handle(through, &ty, out)?;
            (ty, handle, projected)
        } else if place.through.is_some() || function.binds_reference(place.root) {
            if self.binds_caller_storage(through) {
                (designated, self.address(through)?, 0)
            } else if through_ty.kind().is_pointer_layout() || function.binds_reference(through) {
                let handle = self.handle(through, &designated, out)?;
                (designated, handle, 0)
            } else {
                return Err(format!(" through the non-reference handle `{through_ty}`"));
            }
        } else {
            (root_ty, self.address(place.root)?, 0)
        };
        for (step, projection) in place.proj.iter().enumerate().skip(projected) {
            address = self.pointer_to(address, &ty, out)?;
            match projection {
                Proj::Field(field) => {
                    let (index, field_ty) = self.field_index(&ty, field)?;
                    address = self.struct_gep(address, index, field_ty.clone(), out);
                    // An instance erasing an argument declares a pointer
                    // field's pointee as `None`; the place records the
                    // pointee a subscript through the field strides by.
                    ty = match (field_ty.kind(), place.projection_tys.get(step)) {
                        (field_kind, Some(recorded))
                            if field_kind.is_pointer_layout() && recorded.is_pointer_layout() =>
                        {
                            recorded.clone()
                        }
                        _ => field_ty,
                    };
                }
                Proj::ConstIndex(index) => {
                    (address, ty) = self.element_address(address, &ty, *index, out)?;
                }
                Proj::Index(reg) => {
                    if let TyKind::Tuple(elements) | TyKind::RuntimePack(elements) = ty.kind() {
                        let elements = elements.clone();
                        if let Some(element) = self.constant_index(*reg, elements.len()) {
                            (address, ty) = self.element_address(address, &ty, element, out)?;
                            continue;
                        }
                        // An empty pack's projection is never reached; it
                        // keeps the type the place records.
                        let element = match elements.first() {
                            Some(first) => first.clone(),
                            None => place
                                .projection_tys
                                .get(step)
                                .cloned()
                                .ok_or_else(|| " into an empty pack, untyped".to_string())?,
                        };
                        if elements.iter().any(|other| *other != element) {
                            return Err(" of a heterogeneous pack's element by a run-time index"
                                .to_string());
                        }
                        let first = self.pointer_to(address, &element, out)?;
                        address = self.offset(first, *reg, out)?;
                        ty = element;
                        continue;
                    }
                    let Some((element, _)) = ty.pointer_layout() else {
                        return Err(format!(" subscripting `{ty}`"));
                    };
                    let element = element.clone();
                    let stored = self.fresh(ty.clone());
                    out.push(MirInstr::PopLoad {
                        dest: stored,
                        pointer: address,
                    });
                    let first = self.pointer_to(stored, &element, out)?;
                    address = self.offset(first, *reg, out)?;
                    ty = element;
                }
                Proj::Variant(index) => {
                    let TyKind::Variant(alternatives) = ty.kind() else {
                        return Err(format!(" of a Variant payload of `{ty}`"));
                    };
                    let tag = index
                        .known()
                        .ok_or_else(|| format!(" of the symbolic Variant alternative `{index}`"))?;
                    let selected = alternatives
                        .get(tag)
                        .cloned()
                        .ok_or_else(|| format!(" of the absent Variant alternative {tag}"))?;
                    let dest = self.fresh(kgen_pointer(selected.clone()));
                    out.push(MirInstr::VariantBitcast {
                        dest,
                        variant: address,
                        index: index.clone(),
                    });
                    address = dest;
                    ty = selected;
                }
                Proj::Rebind | Proj::FieldAt(_) => {
                    return Err(" of a place step the elaborator erases".to_string());
                }
            }
        }
        let address = self.pointer_to(address, &ty, out)?;
        Ok((address, ty))
    }

    /// The address `var`'s storage holds, a reference binding's or a
    /// pointer's, as a `!kgen.pointer` to `designated`.
    fn handle(
        &mut self,
        var: VarId,
        designated: &Ty,
        out: &mut Vec<MirInstr>,
    ) -> Result<Reg, String> {
        let storage = self
            .storage_ty(var)
            .ok_or_else(|| format!(" through the untyped slot ${var}"))?;
        let handle = self.fresh(storage);
        out.push(MirInstr::PopLoad {
            dest: handle,
            pointer: self.address(var)?,
        });
        self.pointer_to(handle, designated, out)
    }

    /// The address of element `index` of the `!pop.array`, tuple, or pack
    /// of `ty` at `address`, beside the element's type.
    fn element_address(
        &mut self,
        address: Reg,
        ty: &Ty,
        index: usize,
        out: &mut Vec<MirInstr>,
    ) -> Result<(Reg, Ty), String> {
        match ty.kind() {
            TyKind::PopArray { size, element } => {
                if size
                    .known()
                    .is_none_or(|size| u64::try_from(index).is_ok_and(|index| index >= size))
                {
                    return Err(format!(" of the element {index} of `{ty}`"));
                }
                let element = element.clone();
                let constant = self.fresh(Ty::index());
                out.push(MirInstr::Const {
                    dest: constant,
                    k: Const::Int(i64::try_from(index).unwrap_or(i64::MAX)),
                });
                let dest = self.fresh(kgen_pointer(element.clone()));
                out.push(MirInstr::ArrayGep {
                    dest,
                    array: address,
                    index: constant,
                });
                Ok((dest, element))
            }
            TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => {
                let element = elements
                    .get(index)
                    .cloned()
                    .ok_or_else(|| format!(" of the element {index} of `{ty}`"))?;
                Ok((
                    self.struct_gep(address, index, element.clone(), out),
                    element,
                ))
            }
            _ => Err(format!(" of an element of `{ty}`")),
        }
    }

    /// `kgen.struct.gep` of field `index`, of type `field`, of the struct
    /// `container` addresses.
    fn struct_gep(
        &mut self,
        container: Reg,
        index: usize,
        field: Ty,
        out: &mut Vec<MirInstr>,
    ) -> Reg {
        let dest = self.fresh(kgen_pointer(field));
        out.push(MirInstr::StructGep {
            dest,
            container,
            index,
        });
        dest
    }

    /// `pop.offset` of the element pointer `first` by the signed index
    /// `index` holds.
    fn offset(&mut self, first: Reg, index: Reg, out: &mut Vec<MirInstr>) -> Result<Reg, String> {
        let storage = mojito_types::types::storage_ty(&Ty::int());
        let delta = match self.reg_type(index).cloned() {
            Some(ty) if ty == storage => index,
            Some(ty) if matches!(ty.kind(), TyKind::Index) => {
                let dest = self.fresh(storage);
                out.push(MirInstr::BuiltinCast { dest, value: index });
                dest
            }
            Some(ty) if mojito_types::types::storage_ty(&ty) == storage => {
                let dest = self.fresh(storage);
                out.push(MirInstr::GetField {
                    dest,
                    base: index,
                    field: mojito_types::ct::MLIR_VALUE_FIELD.to_string(),
                });
                dest
            }
            _ => return Err(format!(" indexed by the register %r{}", index.0)),
        };
        let pointer = self
            .reg_type(first)
            .cloned()
            .ok_or_else(|| " of an untyped element pointer".to_string())?;
        let dest = self.fresh(pointer);
        out.push(MirInstr::Pop {
            dest,
            op: PopOp::Offset,
            operands: vec![first, delta],
            fastmath: None,
        });
        Ok(dest)
    }

    /// `lowered` with each `pop.load` and `pop.store` whose value is not
    /// of its address's element type (a view at another origin parameter,
    /// a reference pack read as its pointers) reading through its address
    /// bitcast to the value's type, which has the same layout.
    fn typed_accesses(&mut self, lowered: Vec<MirInstr>) -> Result<Vec<MirInstr>, String> {
        let mut out = Vec::with_capacity(lowered.len());
        for mut instruction in lowered {
            if let MirInstr::PopLoad {
                dest: value,
                pointer,
            }
            | MirInstr::PopStore { value, pointer } = &mut instruction
            {
                let element = self
                    .reg_type(*pointer)
                    .and_then(|ty| ty.kind().address_parts())
                    .map(|(element, _)| element.clone());
                if let (Some(element), Some(ty)) = (element, self.reg_type(*value).cloned())
                    && element != ty
                {
                    *pointer = self.pointer_to(*pointer, &ty, &mut out)?;
                }
            }
            out.push(instruction);
        }
        Ok(out)
    }

    /// `address` as a `!kgen.pointer` to `element`: itself when it is
    /// one, else retyped from the `!lit.ref` or `Pointer` it is, and
    /// bitcast when it addresses another type than `LowerLIT` makes of
    /// `element` ([`lit_lowered_type`]).
    fn pointer_to(
        &mut self,
        address: Reg,
        element: &Ty,
        out: &mut Vec<MirInstr>,
    ) -> Result<Reg, String> {
        self.pointer_in(address, element, None, out)
    }

    /// [`Self::pointer_to`] in the address space `space`, when given,
    /// bitcast there from the address's own.
    fn pointer_in(
        &mut self,
        address: Reg,
        element: &Ty,
        space: Option<AddressSpaceSlot>,
        out: &mut Vec<MirInstr>,
    ) -> Result<Reg, String> {
        let ty = self
            .reg_type(address)
            .cloned()
            .ok_or_else(|| format!(" through the untyped address %r{}", address.0))?;
        let (found, space_of) = ty
            .kind()
            .address_parts()
            .map(|(found, space)| (found.clone(), space))
            .ok_or_else(|| format!(" through `{ty}`, which is no address"))?;
        let pointer = if matches!(ty.kind(), TyKind::KgenPointer { .. }) {
            address
        } else {
            let dest = self.fresh(Ty::kgen_pointer(found.clone(), space_of.clone()));
            out.push(MirInstr::PointerConvert {
                dest,
                value: address,
            });
            dest
        };
        let target = space.unwrap_or_else(|| space_of.clone());
        if target == space_of
            && (found == *element || lit_lowered_type(&found) == lit_lowered_type(element))
        {
            return Ok(pointer);
        }
        let dest = self.fresh(Ty::kgen_pointer(element.clone(), target));
        out.push(MirInstr::PointerBitcast {
            dest,
            value: pointer,
        });
        Ok(dest)
    }

    /// The address operand of a `pop.load` or `pop.store`: a
    /// `!kgen.pointer` or a `!lit.ref` as it is, any other address
    /// retyped to a `!kgen.pointer`.
    fn accessible(&mut self, address: Reg, out: &mut Vec<MirInstr>) -> Result<Reg, String> {
        let ty = self
            .reg_type(address)
            .cloned()
            .ok_or_else(|| format!(" through the untyped address %r{}", address.0))?;
        match ty.kind() {
            TyKind::KgenPointer { .. } | TyKind::Ref(_) => Ok(address),
            kind => {
                let element = kind
                    .address_parts()
                    .map(|(element, _)| element.clone())
                    .ok_or_else(|| format!(" through `{ty}`, which is no address"))?;
                self.pointer_to(address, &element, out)
            }
        }
    }

    /// Define `dest`, an address register, as the address `address`
    /// holds, retyped to `dest`'s type.
    fn retype(&mut self, address: Reg, dest: Reg, out: &mut Vec<MirInstr>) -> Result<(), String> {
        let ty = self
            .reg_type(dest)
            .cloned()
            .ok_or_else(|| format!(" into the untyped register %r{}", dest.0))?;
        let (element, space) = ty
            .kind()
            .address_parts()
            .map(|(element, space)| (element.clone(), space))
            .ok_or_else(|| format!(" into `{ty}`, which is no address"))?;
        let source = self.pointer_in(address, &element, Some(space), out)?;
        if matches!(ty.kind(), TyKind::KgenPointer { .. }) {
            out.push(MirInstr::PointerBitcast {
                dest,
                value: source,
            });
        } else {
            out.push(MirInstr::PointerConvert {
                dest,
                value: source,
            });
        }
        Ok(())
    }

    /// Record the reference binding `var`'s place, when `src` is a made
    /// reference's register.
    fn record_binding(&mut self, var: VarId, src: Reg) {
        if !self.function.binds_reference(var) {
            return;
        }
        if let Some(place) = self.made.get(&src.0).cloned() {
            self.bound.insert(var, place);
        }
    }

    /// The position and type of field `field` of a value of `ty`.
    fn field_index(&self, ty: &Ty, field: &str) -> Result<(usize, Ty), String> {
        if let Some(storage) = mojito_types::types::simd_storage(ty) {
            return (field == mojito_types::ct::MLIR_VALUE_FIELD)
                .then_some((0, storage))
                .ok_or_else(|| format!(" of the field `{field}` of `{ty}`"));
        }
        let fields = self
            .declarations
            .field_types(ty)
            .ok_or_else(|| format!(" of a field of `{ty}`, which declares none"))?;
        fields
            .iter()
            .position(|(name, _)| name == field)
            .map(|position| (position, fields[position].1.clone()))
            .ok_or_else(|| format!(" of `{ty}`'s absent field `{field}`"))
    }

    /// The element of a `len`-element pack the constant `index` names.
    fn constant_index(&self, index: Reg, len: usize) -> Option<usize> {
        let value = self.int_consts.get(&index.0).copied()?;
        usize::try_from(value).ok().filter(|value| *value < len)
    }

    /// Whether `place` is a whole slot holding an address by declaration.
    fn holds_reference(&self, place: &MirPlace) -> bool {
        place_holds_reference(place, self.function.binds_address(place.root))
    }

    /// Whether `var` is a parameter bound to its caller's storage.
    fn binds_caller_storage(&self, var: VarId) -> bool {
        self.own.get(var as usize) == Some(&ParameterBinding::Address)
    }

    /// Whether `var` is a by-address parameter typed as a reference to
    /// the value it binds, whose storage is that value's.
    fn aliases_reference(&self, var: VarId) -> bool {
        self.binds_caller_storage(var)
            && self
                .function
                .var_tys
                .get(&var)
                .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)))
    }

    /// The type of the storage `var`'s address register addresses: its
    /// slot's type, or the referent of a by-address parameter typed as a
    /// reference to it.
    fn storage_ty(&self, var: VarId) -> Option<Ty> {
        let ty = self.function.var_tys.get(&var)?;
        match ty.kind() {
            TyKind::Ref(reference) if self.aliases_reference(var) => {
                Some(reference.referent.clone())
            }
            _ => Some(ty.clone()),
        }
    }

    /// The register holding `var`'s address.
    fn address(&self, var: VarId) -> Result<Reg, String> {
        self.address_of(var)
            .ok_or_else(|| format!(" of the untyped slot ${var}"))
    }

    fn address_of(&self, var: VarId) -> Option<Reg> {
        self.addresses.get(var as usize).copied().flatten()
    }

    /// Whether `var`'s allocation sits at its declaration.
    fn declared_here(&self, var: VarId) -> bool {
        self.declared.get(var as usize).copied().unwrap_or(false) && self.address_of(var).is_some()
    }

    /// The source name an allocation of `var` carries: none for a
    /// compiler temporary.
    fn source_name(&self, var: VarId) -> Option<String> {
        self.function
            .var_names
            .get(var as usize)
            .filter(|name| !name.starts_with('$'))
            .cloned()
    }

    fn reg_type(&self, reg: Reg) -> Option<&Ty> {
        self.reg_types.get(&reg.0)
    }

    /// A fresh register of type `ty`.
    fn fresh(&mut self, ty: Ty) -> Reg {
        let reg = Reg(self.n_regs);
        self.n_regs += 1;
        self.reg_types.insert(reg.0, ty);
        reg
    }
}

/// A `!kgen.pointer` to `element` in the generic address space.
fn kgen_pointer(element: Ty) -> Ty {
    Ty::kgen_pointer(element, AddressSpaceSlot::GENERIC)
}

/// Whether each slot of `function` is allocated at its declaration: it
/// is no parameter, it is declared once, and every other use of it
/// follows that declaration in its block, in that block's later ops or
/// their regions.
fn declared_here(function: &MirFunction) -> Vec<bool> {
    let mut census = Census::default();
    census.block(&function.body);
    // The function names its error slot, which it allocates at entry.
    if let Some(var) = function.error_slot.and_then(ErrorSlot::var) {
        *census.total.entry(var).or_default() += 1;
    }
    let mut here = vec![false; function.n_vars];
    for (var, after) in census.declarations {
        // The declaration's own use and every use after it are all the
        // slot's uses.
        if var as usize >= function.n_params
            && census.declares.get(&var) == Some(&1)
            && census.total.get(&var) == Some(&(after + 1))
            && let Some(slot) = here.get_mut(var as usize)
        {
            *slot = true;
        }
    }
    here
}

/// The slot uses of a body ([`declared_here`]).
#[derive(Default)]
struct Census {
    /// Each slot's uses in the body.
    total: HashMap<VarId, usize>,
    /// Each slot's declarations.
    declares: HashMap<VarId, usize>,
    /// Each declaration, with the slot's uses after it in its block.
    declarations: Vec<(VarId, usize)>,
}

impl Census {
    /// Count `block`'s slot uses, its regions' included, returning them.
    fn block(&mut self, block: &MirBlock) -> HashMap<VarId, usize> {
        let mut per_instruction = Vec::with_capacity(block.instrs.len());
        for instruction in &block.instrs {
            let mut counts: HashMap<VarId, usize> = HashMap::new();
            for var in instruction_slots(instruction) {
                *counts.entry(var).or_default() += 1;
                *self.total.entry(var).or_default() += 1;
            }
            if let MirInstr::DeclareVar { var } = instruction {
                *self.declares.entry(*var).or_default() += 1;
            }
            for region in instruction_regions(instruction) {
                for (var, count) in self.block(region) {
                    *counts.entry(var).or_default() += count;
                }
            }
            per_instruction.push(counts);
        }
        let mut suffix: HashMap<VarId, usize> = HashMap::new();
        for (instruction, counts) in block.instrs.iter().zip(per_instruction).rev() {
            if let MirInstr::DeclareVar { var } = instruction {
                self.declarations
                    .push((*var, suffix.get(var).copied().unwrap_or(0)));
            }
            for (var, count) in counts {
                *suffix.entry(var).or_default() += count;
            }
        }
        suffix
    }
}

/// The `Int` constants `block`'s registers hold, its regions' included.
fn int_constants(block: &MirBlock) -> HashMap<u32, i64> {
    let mut constants = HashMap::new();
    for instruction in &block.instrs {
        if let MirInstr::Const {
            dest,
            k: Const::Int(value) | Const::Value(mojito_types::ct::CtValue::Int(value)),
        } = instruction
        {
            constants.insert(dest.0, *value);
        }
        for region in instruction_regions(instruction) {
            constants.extend(int_constants(region));
        }
    }
    constants
}

/// Clear the static capture accesses of a call or a subscript, which name
/// slots and which execution never reads.
fn clear_capture_accesses(instruction: &mut MirInstr) {
    match instruction {
        MirInstr::Call {
            capture_accesses, ..
        }
        | MirInstr::CallIndirect {
            capture_accesses, ..
        }
        | MirInstr::MethodCall {
            capture_accesses, ..
        } => capture_accesses.clear(),
        MirInstr::Index {
            call: Some(call), ..
        }
        | MirInstr::MultiIndex {
            call: Some(call), ..
        }
        | MirInstr::MultiSet { call, .. } => call.capture_accesses.clear(),
        _ => {}
    }
}

/// Whether a reference binding's projection `recorded` is the place step
/// `used`.
fn projections_agree(recorded: &Proj, used: &Proj) -> bool {
    match (recorded, used) {
        (Proj::Field(a), Proj::Field(b)) => a == b,
        (Proj::Index(_), Proj::Index(_)) => true,
        (Proj::ConstIndex(a), Proj::ConstIndex(b)) => a == b,
        (Proj::Variant(a), Proj::Variant(b)) => a.may_equal(b),
        _ => false,
    }
}
