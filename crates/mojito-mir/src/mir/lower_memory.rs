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
//! root's address, a load of a stored pointer where it reads through one,
//! and a `rebind` step a `kgen.rebind` (`value.rebind`) of the address; a
//! template's field, `Variant`, or pack element step at a parameter index
//! keeps that parameter as its GEP's index, which the elaborator closes,
//! as does an element of a pack still open (`Tuple[*Ts]`). A slot or
//! place access becomes a `pop.load` or a `pop.store`, and
//! `ref.read` and `ref.write` are those ops. A move is a plain load, as at
//! the pin. A raise edge, a `try`, and the function name the address of
//! their error slot's allocation, and a closure the addresses of the
//! places it captures.
//!
//! It runs before the pre-elaboration pipeline, over a program's bodies and
//! each imported package body as it is finished
//! ([`lower_parametric_functions_memory`]); first in the concrete
//! pipelines, over the elaborator's output,
//! and again before each backend, which admits what those pipelines
//! lowered and lowers each compile-time application's fragment. An access the lowering
//! cannot address becomes an `unsupported` op, which traps only when
//! reached.

use crate::mir::{
    ConcreteMir, Const, ErrorSlot, FuncRef, LoweredMir, MirBlock, MirDeclarations, MirFunction,
    MirInstr, MirLoc, MirOp, MirPlace, MirProgram, OperandAddresses, ParameterBinding, Proj, Reg,
    Signature, UseMode, entry_parameter_ty, instruction_regions, instruction_regions_mut,
    instruction_slots, operand_addresses, parameter_bindings, parameter_bindings_of,
    passes_result_slot, place_holds_reference, trim_registers,
};
use mojito_hir::hir::VarId;
use mojito_types::mlir::PopOp;
use mojito_types::types::{AddressSpaceSlot, FieldIndex, Ty, TyKind, lit_lowered_type};
use std::collections::{HashMap, HashSet};

/// Lower every function of the concrete `program` and admit the result as
/// lowered MIR, or return the lowered verifier's findings. Each body then
/// counts the registers it names and no more ([`trim_registers`]).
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
    for (_, function) in functions.iter_mut() {
        trim_registers(function);
    }
    LoweredMir::verified(program)
}

/// Lower each of `functions` that is not lowered already
/// ([`MirFunction::is_lowered_only`]), and return the index of each
/// function lowered, ascending.
///
/// It reads every function's parameter bindings first. It is the
/// `lower-memory` pass at the head of the concrete pipelines. A lowered
/// body keeps its ops but for the result slots its calls pass
/// ([`pass_result_slots`]), so the lowering before each backend admits
/// what those pipelines already lowered. One lowered before the elaborator
/// instantiated it keeps its generator's entry registers, which
/// `lower-arg-conventions` rebinds as the instance binds them
/// ([`rebind_entry_registers`]).
pub fn lower_functions_memory(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
) -> Vec<usize> {
    let bindings = function_bindings(functions, declarations);
    functions
        .iter_mut()
        .enumerate()
        .filter_map(|(at, (name, function))| {
            if !function.is_lowered_only() {
                lower_function(name, function, declarations, &bindings, false);
                return Some(at);
            }
            pass_result_slots(function, declarations).then_some(at)
        })
        .collect()
}

/// Lower each of `functions`, a parametric program's bodies before the
/// elaborator reads them, that lowers whole, and return the index of each
/// function lowered, ascending.
///
/// A drop becomes the destroy of its storage the elaborator names per
/// instance ([`MirInstr::Drop`] of a register-passable value loaded from
/// it, a `pointer.destroy` of any other, which `lower-lit` lowers next),
/// and a copy or move of a symbolic
/// type a `value.copy` or `value.move` of the loaded value. A body some op
/// of which the lowering cannot address keeps its slots, which the concrete pipelines lower in
/// each instance. A body's `remove-unused-params` removals stay: each
/// removed argument names a parameter, which its entry register binds in
/// the same position, and the elaborator erases a call's forwards to one
/// through the loads and allocations that carry them.
pub fn lower_parametric_functions_memory(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
) -> Vec<usize> {
    let bindings = function_bindings(functions, declarations);
    functions
        .iter_mut()
        .enumerate()
        .filter(|(_, (_, function))| !function.is_lowered_only())
        .filter_map(|(at, (name, function))| {
            let unsupported = count_unsupported(&function.body);
            let mut lowered = function.clone();
            lower_function(name, &mut lowered, declarations, &bindings, true);
            (count_unsupported(&lowered.body) == unsupported).then(|| {
                *function = lowered;
                at
            })
        })
        .collect()
}

/// [`lower_parametric_functions_memory`] for the one body `function`, named
/// `name`, of an imported package, as it is materialized: whether it
/// lowered whole.
pub fn lower_parametric_function_memory(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) -> bool {
    let mut functions = [(name.to_owned(), std::mem::take(function))];
    let lowered = !lower_parametric_functions_memory(&mut functions, declarations).is_empty();
    let [(_, body)] = functions;
    *function = body;
    lowered
}

/// The callee half of upstream's `LowerArgConventions` (`lowerFuncOp`)
/// over `function`, named `name`; returns whether an entry register
/// changed.
///
/// It rebinds each entry register of a lowered body that does not hold
/// its parameter as the instance binds it ([`parameter_bindings`],
/// [`entry_rebinding`]).
///
/// A body lowered before the elaborator instantiated it binds each
/// parameter as its generator does, which an instance's concrete types may
/// change. A parameter the generator took by address and the instance by
/// value gets a value entry register, which the entry stores into storage
/// the old entry register now allocates; one the generator took by value
/// and the instance by address gets an address entry register, which the
/// entry loads the old one from. Each prologue op sits at the location of
/// the first op using a register it defines. A body in slot form binds no
/// entry register and is left alone.
pub fn rebind_entry_registers(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) -> bool {
    if !function.is_lowered() {
        return false;
    }
    let signature = declarations.signature(name);
    let bindings = parameter_bindings(name, function, declarations);
    let params: Vec<Option<Ty>> = (0..bindings.len())
        .map(|parameter| signature.param_ty(parameter, function))
        .collect();
    let mut prologue = Vec::new();
    for (parameter, &binding) in bindings.iter().enumerate() {
        let (Some(&entry), Some(param)) = (
            function.entry_regs.get(parameter),
            params[parameter].as_ref(),
        ) else {
            continue;
        };
        let Some(rebinding) = function
            .reg_types
            .get(&entry.0)
            .and_then(|entry_ty| entry_rebinding(entry_ty, param, binding))
        else {
            continue;
        };
        let fresh = Reg(function.n_regs);
        match rebinding {
            EntryRebinding::Store { value } => {
                function.reg_types.insert(fresh.0, value);
                prologue.push(MirInstr::StackAllocation {
                    dest: entry,
                    name: None,
                });
                prologue.push(MirInstr::PopStore {
                    value: fresh,
                    pointer: entry,
                });
            }
            EntryRebinding::Load { pointer } => {
                function.reg_types.insert(fresh.0, pointer);
                prologue.push(MirInstr::PopLoad {
                    dest: entry,
                    pointer: fresh,
                });
            }
        }
        function.n_regs += 1;
        function.entry_regs[parameter] = fresh;
    }
    let changed = !prologue.is_empty();
    if changed {
        let prologue = allocation_ops(prologue, &function.body);
        function.body.instrs.splice(0..0, prologue);
    }
    changed
}

/// How an entry register of type `entry_ty`, for a parameter of type
/// `param` an instance binds as `binding`, is rebound
/// ([`rebind_entry_registers`]); `None` when it holds the parameter as the
/// instance binds it.
#[must_use]
pub fn entry_rebinding(
    entry_ty: &Ty,
    param: &Ty,
    binding: ParameterBinding,
) -> Option<EntryRebinding> {
    let same = |a: &Ty, b: &Ty| lit_lowered_type(a) == lit_lowered_type(b);
    let addresses = matches!(binding, ParameterBinding::Address | ParameterBinding::Out);
    match entry_ty.kind() {
        TyKind::KgenPointer { element, .. }
            if !addresses && !same(entry_ty, param) && same(element, param) =>
        {
            Some(EntryRebinding::Store {
                value: element.clone(),
            })
        }
        _ if addresses && same(entry_ty, param) && !matches!(param.kind(), TyKind::Ref(_)) => {
            Some(EntryRebinding::Load {
                pointer: kgen_pointer(entry_ty.clone()),
            })
        }
        _ => None,
    }
}

/// How [`rebind_entry_registers`] rebinds one entry register: upstream's
/// `FuncTransform::applyPointerTransform` and `applyValueTransform`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryRebinding {
    /// The entry register addresses storage of the value the instance
    /// passes: the new entry register holds that value, of type `value`,
    /// which the entry stores into a fresh allocation the old one names.
    Store { value: Ty },
    /// The entry register holds the value the instance passes by address:
    /// the new entry register is that address, of type `pointer`, which the
    /// entry loads the old one from.
    Load { pointer: Ty },
}

/// How a call binds each parameter of `function`, named `name`, as its
/// entry block takes it ([`entry_parameter_bindings_of`]). A body in slot
/// form binds as the instance does ([`parameter_bindings`]).
#[must_use]
pub fn entry_parameter_bindings(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Vec<ParameterBinding> {
    if !function.is_lowered() {
        return parameter_bindings(name, function, declarations);
    }
    let entry_tys: Vec<Option<Ty>> = (0..function.n_params)
        .map(|slot| {
            function
                .entry_regs
                .get(slot)
                .and_then(|reg| function.reg_types.get(&reg.0))
                .cloned()
        })
        .collect();
    entry_parameter_bindings_of(declarations.signature(name), &entry_tys, declarations)
}

/// How a call binds each entry register, typed `entry_tys`, of a body of
/// `signature`, as the body takes it.
///
/// Upstream's interpreter binds each block argument of the callee's own
/// function type. Before `lower-arg-conventions` that is the generator's
/// form, which the pass's callee half rebinds to the instance's
/// ([`entry_rebinding`]): an entry register that addresses a parameter the
/// instance binds by value binds the caller's address, and one that holds
/// a parameter the instance binds by address binds the value. Every other
/// entry register binds as the instance does ([`parameter_bindings_of`]),
/// so a body runs alike before and after the pass.
#[must_use]
pub fn entry_parameter_bindings_of(
    signature: Signature,
    entry_tys: &[Option<Ty>],
    declarations: &MirDeclarations,
) -> Vec<ParameterBinding> {
    let params: Vec<Option<Ty>> = (0..entry_tys.len())
        .map(|slot| {
            signature.param_ty_with(slot, |slot| {
                entry_tys[slot]
                    .as_ref()
                    .map(|ty| entry_parameter_ty(ty).clone())
            })
        })
        .collect();
    parameter_bindings_of(signature, &params, declarations)
        .into_iter()
        .zip(entry_tys.iter().zip(&params))
        .map(|(binding, (entry, param))| {
            match entry
                .as_ref()
                .zip(param.as_ref())
                .and_then(|(entry, param)| entry_rebinding(entry, param, binding))
            {
                Some(EntryRebinding::Store { .. }) => ParameterBinding::Address,
                Some(EntryRebinding::Load { .. }) => ParameterBinding::Value,
                None => binding,
            }
        })
        .collect()
}

/// Give each call of `function`, a lowered body, the result slot its
/// callee takes ([`passes_result_slot`]); returns whether any call changed.
///
/// It is upstream's call emission of a `byref_result` input: the caller
/// allocates the slot, passes its address, and loads the initialized
/// value after the call, on its normal path alone, past the region that
/// decides a raising call's flag. The call's own result is then its
/// `None`. A call passing a slot to a callee that returns the value, an
/// instance its concrete type makes register-passable, stores the value
/// into the slot instead, as `LowerArgConventions` rewrites a call site.
/// A body still in slot form passes none.
pub fn pass_result_slots(function: &mut MirFunction, declarations: &MirDeclarations) -> bool {
    if !function.is_lowered() {
        return false;
    }
    let mut slots = ResultSlots {
        declarations,
        reg_types: &mut function.reg_types,
        spans: &mut function.spans,
        n_regs: &mut function.n_regs,
        changed: false,
    };
    slots.block(&mut function.body);
    slots.changed
}

/// [`pass_result_slots`]' walk.
struct ResultSlots<'a> {
    declarations: &'a MirDeclarations,
    reg_types: &'a mut HashMap<u32, Ty>,
    spans: &'a mut crate::mir::SpanTable,
    n_regs: &'a mut u32,
    changed: bool,
}

impl ResultSlots<'_> {
    fn block(&mut self, block: &mut MirBlock) {
        let mut at = 0;
        while at < block.instrs.len() {
            for region in instruction_regions_mut(&mut block.instrs[at].instr) {
                self.block(region);
            }
            at = self.call(block, at).unwrap_or(at) + 1;
        }
    }

    /// Rewrite the call at `at` of `block` when it passes a result slot
    /// where its callee keeps its result in memory or the other way round;
    /// returns the index of the last op the rewrite placed before the ops
    /// that follow the call.
    fn call(&mut self, block: &mut MirBlock, at: usize) -> Option<usize> {
        let MirInstr::Call { func, result, .. } = &block.instrs[at].instr else {
            return None;
        };
        let passes = self
            .declarations
            .function(&func.0)
            .is_some_and(passes_result_slot);
        match (passes, *result) {
            (true, None) => self.pass_slot(block, at),
            (false, Some(slot)) => self.return_value(block, at, slot),
            _ => None,
        }
    }

    /// The call at `at` passing a fresh result slot, its value loaded
    /// after it.
    fn pass_slot(&mut self, block: &mut MirBlock, at: usize) -> Option<usize> {
        let MirInstr::Call {
            dest,
            raises,
            result,
            ..
        } = &mut block.instrs[at].instr
        else {
            return None;
        };
        let value = *dest;
        let ty = self.reg_types.get(&value.0).cloned()?;
        if ty.kind().is_none_or_none_type() {
            return None;
        }
        let span = self.spans.0.get(&value.0).cloned();
        let mut fresh = |ty: Ty| {
            let reg = Reg(*self.n_regs);
            *self.n_regs += 1;
            self.reg_types.insert(reg.0, ty);
            if let Some(span) = &span {
                self.spans.0.insert(reg.0, span.clone());
            }
            reg
        };
        let slot = fresh(kgen_pointer(ty));
        let none = fresh(Ty::none());
        *dest = none;
        *result = Some(slot);
        let flag = raises.as_ref().map(|raises| raises.flag);
        let loc = block.instrs[at].loc.clone();
        let located = |instr| MirOp::located(instr, loc.as_ref());
        block.instrs.splice(
            at..at,
            [
                located(MirInstr::StackAllocation {
                    dest: slot,
                    name: None,
                }),
                located(MirInstr::StackAllocLifetimeStart { values: vec![slot] }),
            ],
        );
        let call = at + 2;
        let decided = flag
            .and_then(|flag| {
                block.instrs[call + 1..]
                    .iter()
                    .position(|op| matches!(&op.instr, MirInstr::If { cond, .. } if *cond == flag))
            })
            .map_or(call, |offset| call + 1 + offset);
        let resumed = decided + 1;
        block.instrs.splice(
            resumed..resumed,
            [
                located(MirInstr::PopLoad {
                    dest: value,
                    pointer: slot,
                }),
                located(MirInstr::StackAllocLifetimeEnd { values: vec![slot] }),
            ],
        );
        self.changed = true;
        Some(if decided == call { call + 2 } else { call })
    }

    /// The call at `at`, which passes `slot` to a callee returning its
    /// result as a value, defining the value and storing it into `slot`,
    /// as upstream's `LowerArgConventions` promotes a result slot an
    /// instance makes register-passable.
    fn return_value(&mut self, block: &mut MirBlock, at: usize, slot: Reg) -> Option<usize> {
        let element = self
            .reg_types
            .get(&slot.0)
            .and_then(|ty| ty.kind().address_parts())
            .map(|(element, _)| element.clone())?;
        let MirInstr::Call {
            dest,
            raises,
            result,
            ..
        } = &mut block.instrs[at].instr
        else {
            return None;
        };
        let none = *dest;
        let value = Reg(*self.n_regs);
        *self.n_regs += 1;
        self.reg_types.remove(&none.0);
        self.reg_types.insert(value.0, element);
        if let Some(span) = self.spans.0.remove(&none.0) {
            self.spans.0.insert(value.0, span);
        }
        *dest = value;
        *result = None;
        let flag = raises.as_ref().map(|raises| raises.flag);
        let decided = flag
            .and_then(|flag| {
                block.instrs[at + 1..]
                    .iter()
                    .position(|op| matches!(&op.instr, MirInstr::If { cond, .. } if *cond == flag))
            })
            .map_or(at, |offset| at + 1 + offset);
        let loc = block.instrs[at].loc.clone();
        block.instrs.insert(
            decided + 1,
            MirOp::located(
                MirInstr::PopStore {
                    value,
                    pointer: slot,
                },
                loc.as_ref(),
            ),
        );
        self.changed = true;
        Some(if decided == at { at + 1 } else { at })
    }
}

/// The lowered ops that spill `value`, of type `ty`, to fresh storage of
/// a lowered body, addressed as `reference`, a `!lit.ref` to `ty`, beside
/// that storage's address.
///
/// They are the storage's `pop.stack_allocation`, the start of the
/// value's lifetime there, the `pop.store` of `value`, and the
/// `pointer.convert` of its address, as `lower-memory` lowers a temporary
/// slot's `var.store` and `ref.make`. The caller ends the lifetime where
/// the value dies. `fresh` mints a register of a type.
pub fn spill_to_allocation(
    value: Reg,
    ty: &Ty,
    reference: Reg,
    fresh: &mut impl FnMut(Ty) -> Reg,
) -> (Reg, [MirInstr; 4]) {
    let allocation = fresh(kgen_pointer(ty.clone()));
    (
        allocation,
        [
            MirInstr::StackAllocation {
                dest: allocation,
                name: None,
            },
            MirInstr::StackAllocLifetimeStart {
                values: vec![allocation],
            },
            MirInstr::PopStore {
                value,
                pointer: allocation,
            },
            MirInstr::PointerConvert {
                dest: reference,
                value: allocation,
            },
        ],
    )
}

/// Lower `function`, named `name`, whose callees bind their parameters as
/// `bindings` records by name. A `parametric` body is one the elaborator
/// has yet to instantiate.
fn lower_function(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    bindings: &HashMap<String, Vec<ParameterBinding>>,
    parametric: bool,
) {
    let addresses = operand_addresses(function, declarations);
    let Placement {
        declared,
        named,
        looped,
    } = declared_here(&function.body, function.n_params, function.error_slot);
    let in_loop = looped.values().flatten().copied().collect();
    let index_consts = index_constants(&function.body);
    let mut body = std::mem::take(&mut function.body);
    let reg_types = std::mem::take(&mut function.reg_types);
    let (entry_regs, error_slot, n_regs, reg_types) = {
        let mut lowering = Lowering {
            function,
            signature: declarations.signature(name),
            declarations,
            bindings,
            parametric,
            own: bindings.get(name).cloned().unwrap_or_default(),
            declared,
            named,
            looped,
            in_loop,
            operand_addresses: &addresses,
            marked: HashSet::new(),
            entered: 0,
            addresses: Vec::new(),
            made: HashMap::new(),
            bound: HashMap::new(),
            index_consts,
            n_regs: function.n_regs,
            reg_types,
        };
        let mut prologue = Vec::new();
        let entry_regs = lowering.bind_slots(&mut prologue);
        lowering.lower_block(&mut body);
        let prologue = allocation_ops(prologue, &body);
        body.instrs.splice(0..0, prologue);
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
    for (_, origin) in function.spans.0.values_mut() {
        *origin = None;
    }
    pass_result_slots(function, declarations);
}

/// The lowering of one function.
struct Lowering<'a> {
    function: &'a MirFunction,
    /// The function's signature.
    signature: Signature<'a>,
    declarations: &'a MirDeclarations,
    bindings: &'a HashMap<String, Vec<ParameterBinding>>,
    /// Whether the body is parametric, one the elaborator has yet to
    /// instantiate, whose drops and symbolic copies it names per instance.
    parametric: bool,
    /// How a call binds each of this function's parameters.
    own: Vec<ParameterBinding>,
    /// Whether each slot is allocated at its declaration
    /// ([`declared_here`]).
    declared: Vec<bool>,
    /// The slots the body names.
    named: HashSet<VarId>,
    /// The slots a `comptime for` body or a `comptime if` arm allocates,
    /// by its [`Scope`] ([`Placement::looped`]).
    looped: HashMap<Scope, Vec<VarId>>,
    /// Every slot of `looped`.
    in_loop: HashSet<VarId>,
    /// Which slots of the body a call consumes through its address, read
    /// for where a slot's value dies ([`slot_ended`]).
    operand_addresses: &'a OperandAddresses,
    /// The slots whose storage is an allocation of the body, which marks
    /// the lifetimes of the values it holds: every slot but a by-address
    /// parameter and the function's own error slot, which is upstream's
    /// `ByRefError` argument.
    marked: HashSet<VarId>,
    /// How many `comptime for` and `comptime if` ops the lowering has
    /// entered.
    entered: usize,
    /// The register holding each slot's address, `None` for a slot of no
    /// type.
    addresses: Vec<Option<Reg>>,
    /// The place each `ref.make` made, by its register, and the type it
    /// designates.
    made: HashMap<u32, (MirPlace, Ty)>,
    /// The place each reference binding binds, by its slot, when it
    /// binds a made reference.
    bound: HashMap<VarId, (MirPlace, Ty)>,
    /// The index attribute each register holding an `Int` constant or a
    /// compile-time parameter reads as: the index a pack element's
    /// `kgen.struct.gep` takes.
    index_consts: HashMap<u32, FieldIndex>,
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
            // A parametric body's slot it names nowhere, one an erasure
            // retired, gets no allocation, whose type would read the
            // parameters the slot's type names.
            let retired =
                self.parametric && var >= function.n_params && !self.named.contains(&slot);
            let Some(storage) = self.storage_ty(slot).filter(|_| !retired) else {
                self.addresses.push(None);
                if var < function.n_params {
                    let param = self
                        .signature
                        .param_ty(var, function)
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
                        prologue.push(MirInstr::StackAllocLifetimeStart {
                            values: vec![allocation],
                        });
                        self.marked.insert(slot);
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
            if function.error_slot.and_then(ErrorSlot::var) != Some(slot) {
                self.marked.insert(slot);
            }
            if !self.declared.get(var).copied().unwrap_or(false) && !self.in_loop.contains(&slot) {
                prologue.push(self.allocation(slot, allocation));
            }
        }
        entry_regs
    }

    /// Lower `block` and its regions in program order.
    fn lower_block(&mut self, block: &mut MirBlock) {
        let instructions = std::mem::take(&mut block.instrs);
        let mut out = Vec::with_capacity(instructions.len());
        for MirOp { instr, loc } in instructions {
            let mnemonic = crate::mir::text::instruction_mnemonic(&instr);
            let (starts, ends) = self.lifetime_markers(&instr);
            let mut lowered = starts;
            let lowered = match self
                .lower_instruction(instr, &mut lowered)
                .and_then(|()| self.typed_accesses(lowered))
            {
                Ok(mut lowered) => {
                    lowered.extend(ends);
                    lowered
                }
                Err(what) => vec![MirInstr::Unsupported(format!(
                    "lower-memory: {mnemonic}{what}"
                ))],
            };
            out.extend(
                lowered
                    .into_iter()
                    .map(|instr| MirOp::located(instr, loc.as_ref())),
            );
        }
        block.instrs = out;
    }

    /// The lifetime markers `instruction` takes, as `CheckLifetimes`
    /// places them on the slots it lowers to allocations: a start before
    /// it of each value it defines, its slot's `var.store` or a raise
    /// edge's write of the error a handler binds, and an end after it of
    /// the value it ends whole ([`slot_ended`]).
    fn lifetime_markers(&self, instruction: &MirInstr) -> (Vec<MirInstr>, Option<MirInstr>) {
        let marker = |var: VarId| {
            self.marked
                .contains(&var)
                .then(|| self.address_of(var))
                .flatten()
        };
        let defined = match instruction {
            MirInstr::DefVar { var, .. } => Some(*var),
            _ => instruction
                .raise_edge()
                .and_then(|raises| raises.error.var()),
        };
        let starts = defined
            .and_then(marker)
            .map(|value| MirInstr::StackAllocLifetimeStart {
                values: vec![value],
            })
            .into_iter()
            .collect();
        let end = slot_ended(instruction, self.operand_addresses)
            .and_then(marker)
            .map(|value| MirInstr::StackAllocLifetimeEnd {
                values: vec![value],
            });
        (starts, end)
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
                    out.push(self.allocation(var, self.address(var)?));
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
            } if self.parametric => {
                return self.lower_parametric_use(dest, var, mode, constructor, out);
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
            // A drop the elaborator names per instance destroys the value
            // its storage holds, as upstream's destructor call consumes a
            // `lit.load.consume` that `LowerLIT` makes a load.
            MirInstr::DropVar { var, destructor } if self.parametric => {
                let ty = self
                    .storage_ty(var)
                    .ok_or_else(|| format!(" of the untyped slot ${var}"))?;
                let address = self.address(var)?;
                self.lower_drop(address, ty, destructor, out);
                return Ok(());
            }
            MirInstr::DropPlace {
                ref place,
                destructor,
            } if self.parametric => {
                let (address, ty) = self.place_address(place, out)?;
                self.lower_drop(address, ty, destructor, out);
                return Ok(());
            }
            MirInstr::DropVar { .. } | MirInstr::DropPlace { .. } => {
                return Err(", which concrete MIR holds none of".to_string());
            }
            MirInstr::ConsumeVar { .. }
            | MirInstr::MarkInitialized { .. }
            | MirInstr::MarkDestroyed { .. }
            | MirInstr::KeepAlive { .. }
            | MirInstr::EstablishLoans { .. }
            | MirInstr::InvalidateInteriors { .. } => {
                return Err(", which `lower-lit` erases".to_string());
            }
            MirInstr::Try {
                ref mut handlers, ..
            } => {
                for handler in handlers {
                    if let Some(ErrorSlot::Var(var)) = handler.error {
                        handler.error = Some(ErrorSlot::Address(self.address(var)?));
                    }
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
        let entered = matches!(
            instruction,
            MirInstr::ComptimeFor { .. } | MirInstr::ComptimeIf { .. }
        )
        .then(|| {
            self.entered += 1;
            self.entered - 1
        });
        for region in instruction_regions_mut(&mut instruction) {
            self.lower_block(region);
        }
        // A `comptime if` arm's own slots open it, so an arm the instance
        // never takes allocates nothing.
        if let (Some(entered), MirInstr::ComptimeIf { .. }) = (entered, &instruction) {
            for (arm, region) in instruction_regions_mut(&mut instruction)
                .into_iter()
                .enumerate()
            {
                let allocations = allocation_ops(self.scope_allocations((entered, arm)), region);
                region.instrs.splice(0..0, allocations);
            }
        }
        if let (Some(entered), MirInstr::ComptimeFor { body, .. }) = (entered, &mut instruction) {
            let allocations = self.scope_allocations((entered, 0));
            // They open the iteration arm of the body's `has_next` test.
            let tested = matches!(
                body.instrs.first().map(|op| &op.instr),
                Some(MirInstr::ComptimeIf { arms, .. }) if !arms.is_empty()
            );
            let block = match body.instrs.first_mut().map(|op| &mut op.instr) {
                Some(MirInstr::ComptimeIf { arms, .. }) if tested => &mut arms[0],
                _ => &mut **body,
            };
            let allocations = allocation_ops(allocations, block);
            block.instrs.splice(0..0, allocations);
        }
        out.push(instruction);
        Ok(())
    }

    /// The allocations opening `scope`, one per slot it allocates.
    fn scope_allocations(&self, scope: Scope) -> Vec<MirInstr> {
        self.looped
            .get(&scope)
            .into_iter()
            .flatten()
            .filter_map(|&var| Some(self.allocation(var, self.address_of(var)?)))
            .collect()
    }

    /// `var.use`: a load of the slot, its address for a borrow the
    /// register holds as a reference, or a call of the `__copyinit__` or
    /// `__moveinit__` the use names, binding the slot, its `out self` the
    /// call's result.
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
                Some(
                    [ParameterBinding::Address]
                    | [ParameterBinding::Address, ParameterBinding::Out],
                ) => address,
                Some(
                    [ParameterBinding::Value] | [ParameterBinding::Value, ParameterBinding::Out],
                ) => {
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
                result: None,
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

    /// `var.use` in a parametric body: a load, or the address for a borrow.
    /// A copy of a symbolic type, or one naming a constructor drop
    /// elaboration left a use, is a `value.copy` of the loaded value, and a
    /// move of either kind a `value.move` of it, which the elaborator names
    /// and calls per instance, as upstream leaves each a call of the type's
    /// `__copyinit__` or `__moveinit__` through its witness.
    fn lower_parametric_use(
        &mut self,
        dest: Reg,
        var: VarId,
        mode: UseMode,
        constructor: Option<mojito_types::symbol_ref::SymbolRef>,
        out: &mut Vec<MirInstr>,
    ) -> Result<(), String> {
        let symbolic = self
            .storage_ty(var)
            .is_some_and(|ty| mojito_types::types::is_symbolic(&ty));
        match mode {
            UseMode::Move if symbolic || constructor.is_some() => {
                let ty = self
                    .storage_ty(var)
                    .ok_or_else(|| format!(" of the untyped slot ${var}"))?;
                let address = self.address(var)?;
                let value = self.fresh(ty);
                out.push(MirInstr::PopLoad {
                    dest: value,
                    pointer: address,
                });
                out.push(MirInstr::MoveValue {
                    dest,
                    value,
                    constructor,
                });
                Ok(())
            }
            UseMode::Copy if symbolic || constructor.is_some() => {
                let ty = self
                    .storage_ty(var)
                    .ok_or_else(|| format!(" of the untyped slot ${var}"))?;
                // The copy reads through a reference, which its
                // constructor's call passes as the source's address.
                let reference = self.untracked_reference(self.address(var)?, &ty, false, out);
                let value = self.fresh(ty);
                out.push(MirInstr::PopLoad {
                    dest: value,
                    pointer: reference,
                });
                out.push(MirInstr::CopyValue {
                    dest,
                    value,
                    constructor,
                });
                Ok(())
            }
            _ => self.lower_use_var(dest, var, mode, None, out),
        }
    }

    /// The destroy of the value of type `ty` at `address`, naming
    /// `destructor`: a register-passable value loaded and dropped, any
    /// other destroyed through its storage (`pointer.destroy`), as upstream
    /// destroys a memory-only value through its address, which `lower-lit`
    /// then makes its destructor's call or the call of `Deinitable`'s
    /// witness. A destroy that runs no code is nothing.
    fn lower_drop(
        &mut self,
        address: Reg,
        ty: Ty,
        destructor: Option<mojito_types::symbol_ref::SymbolRef>,
        out: &mut Vec<MirInstr>,
    ) {
        if destructor.is_none() && self.declarations.drop_runs_no_code(&ty) {
            return;
        }
        if self.declarations.register_passable(&ty) {
            let reg = self.fresh(ty);
            out.push(MirInstr::PopLoad {
                dest: reg,
                pointer: address,
            });
            out.push(MirInstr::Drop { reg, destructor });
            return;
        }
        let reference = self.untracked_reference(address, &ty, true, out);
        let index = self.fresh(Ty::int());
        out.push(MirInstr::Const {
            dest: index,
            k: Const::Int(0),
        });
        let dest = self.fresh(Ty::none());
        out.push(MirInstr::PointerStorageDestroy {
            dest,
            pointer: reference,
            index,
            element: ty,
            destructor,
        });
    }

    /// An untracked reference to the `referent` at `address`, `mutable` or
    /// not, as a `pointer.convert` of it appended to `out`.
    fn untracked_reference(
        &mut self,
        address: Reg,
        referent: &Ty,
        mutable: bool,
        out: &mut Vec<MirInstr>,
    ) -> Reg {
        let reference = self.fresh(
            TyKind::Ref(mojito_types::origin::RefTy {
                referent: referent.clone(),
                origin: mojito_types::origin::Origin::Untracked { mutable },
                mutability: if mutable {
                    mojito_types::origin::Mutability::Mutable
                } else {
                    mojito_types::origin::Mutability::Immutable
                },
                address_space: AddressSpaceSlot::GENERIC,
            })
            .into(),
        );
        out.push(MirInstr::PointerConvert {
            dest: reference,
            value: address,
        });
        reference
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
                        let open = spreads_open_pack(&elements);
                        match self.index_attr(*reg).cloned() {
                            Some(FieldIndex::Known(element))
                                if !open && element < elements.len() =>
                            {
                                (address, ty) = self.element_address(address, &ty, element, out)?;
                                continue;
                            }
                            // An element at a parameter index, or of a pack
                            // whose length is still open, is the type the
                            // place records, at the index the elaborator
                            // closes, as upstream's `lit.ref.pack.get`.
                            Some(index) if open || index.is_symbolic() => {
                                let element = recorded_step_ty(place, step)?;
                                let dest = self.fresh(kgen_pointer(element.clone()));
                                out.push(MirInstr::StructGep {
                                    dest,
                                    container: address,
                                    index,
                                });
                                address = dest;
                                ty = element;
                                continue;
                            }
                            _ if open => {
                                return Err(format!(
                                    " of an element of the open pack `{ty}` by a run-time index"
                                ));
                            }
                            _ => {}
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
                    // A symbolic alternative's payload is the type the
                    // place records, which the elaborator closes with the
                    // index.
                    let selected = match index.known() {
                        Some(tag) => alternatives
                            .get(tag)
                            .cloned()
                            .ok_or_else(|| format!(" of the absent Variant alternative {tag}"))?,
                        None => recorded_step_ty(place, step)?,
                    };
                    let dest = self.fresh(kgen_pointer(selected.clone()));
                    out.push(MirInstr::VariantBitcast {
                        dest,
                        variant: address,
                        index: index.clone(),
                    });
                    address = dest;
                    ty = selected;
                }
                Proj::Rebind => {
                    let rebound = recorded_step_ty(place, step)?;
                    if rebound != ty {
                        address = self.rebind_address(address, rebound.clone(), out)?;
                        ty = rebound;
                    }
                }
                Proj::FieldAt(index) => {
                    let field = recorded_step_ty(place, step)?;
                    let index = index
                        .as_i64()
                        .and_then(|known| usize::try_from(known).ok())
                        .map_or_else(|| FieldIndex::Expr(index.clone()), FieldIndex::Known);
                    let dest = self.fresh(kgen_pointer(field.clone()));
                    out.push(MirInstr::StructGep {
                        dest,
                        container: address,
                        index,
                    });
                    address = dest;
                    ty = field;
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
                let constant = self.fresh(mojito_types::types::storage_ty(&Ty::int()));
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
                if spreads_open_pack(elements) {
                    return Err(format!(" of an element of the open pack `{ty}`"));
                }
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

    /// `kgen.rebind` of the `!kgen.pointer` `address` to a pointer to
    /// `rebound` in its address space, which the elaborator judges per
    /// instance, as upstream's reference `rebind` applies `kgen.rebind` to
    /// the pointer it returns.
    fn rebind_address(
        &mut self,
        address: Reg,
        rebound: Ty,
        out: &mut Vec<MirInstr>,
    ) -> Result<Reg, String> {
        let space = self
            .reg_type(address)
            .and_then(|ty| ty.kind().address_parts())
            .map(|(_, space)| space)
            .ok_or_else(|| format!(" rebinding the untyped address %r{}", address.0))?;
        let dest = self.fresh(Ty::kgen_pointer(rebound, space));
        out.push(MirInstr::Rebind {
            dest,
            value: address,
        });
        Ok(dest)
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
            index: FieldIndex::Known(index),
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

    /// The index attribute the register `index` holds, a known position or
    /// a parameter the elaborator closes, as upstream's `lit.ref.pack.get`
    /// takes its index.
    fn index_attr(&self, index: Reg) -> Option<&FieldIndex> {
        self.index_consts.get(&index.0)
    }

    /// Whether `place` is a whole slot holding an address by declaration.
    fn holds_reference(&self, place: &MirPlace) -> bool {
        place_holds_reference(
            place,
            self.function.binds_address(place.root, self.signature),
        )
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

    /// The allocation of `var`, a slot other than a parameter, whose
    /// address `dest` holds, named by its source name.
    fn allocation(&self, var: VarId, dest: Reg) -> MirInstr {
        MirInstr::StackAllocation {
            dest,
            name: self.source_name(var),
        }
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

/// How each of `functions` binds its parameters, by name.
fn function_bindings(
    functions: &[(String, MirFunction)],
    declarations: &MirDeclarations,
) -> HashMap<String, Vec<ParameterBinding>> {
    functions
        .iter()
        .map(|(name, function)| {
            (
                name.clone(),
                parameter_bindings(name, function, declarations),
            )
        })
        .collect()
}

/// How many `unsupported` ops `block` and its regions hold.
fn count_unsupported(block: &MirBlock) -> usize {
    block
        .instrs
        .iter()
        .map(|instruction| {
            usize::from(matches!(&**instruction, MirInstr::Unsupported(_)))
                + instruction_regions(instruction)
                    .into_iter()
                    .map(count_unsupported)
                    .sum::<usize>()
        })
        .sum()
}

/// Whether a pack's `elements` spread a pack or list still open
/// (`[*Ts]`), so an element's position waits on its length, which only
/// elaboration closes.
fn spreads_open_pack(elements: &[Ty]) -> bool {
    elements.iter().any(|element| {
        mojito_types::types::pack_spread(std::slice::from_ref(element)).is_some()
            || mojito_types::types::list_spread(element).is_some()
    })
}

/// The type `place` records after its step `step`.
fn recorded_step_ty(place: &MirPlace, step: usize) -> Result<Ty, String> {
    place
        .projection_tys
        .get(step)
        .cloned()
        .ok_or_else(|| format!(" of the untyped place step {step}"))
}

/// A `!kgen.pointer` to `element` in the generic address space.
fn kgen_pointer(element: Ty) -> Ty {
    Ty::kgen_pointer(element, AddressSpaceSlot::GENERIC)
}

/// Whether each slot of `body`, whose first `n_params` slots are its
/// parameters, is allocated at its declaration: it is no parameter, it is
/// declared once, and every other use of it
/// follows that declaration in its block, in that block's later ops or
/// their regions; beside the slots the body names and those a `comptime
/// for` body allocates.
fn declared_here(body: &MirBlock, n_params: usize, error_slot: Option<ErrorSlot>) -> Placement {
    let mut census = Census::default();
    census.block(body);
    // The function names its error slot, which it allocates at entry.
    if let Some(var) = error_slot.and_then(ErrorSlot::var) {
        *census.total.entry(var).or_default() += 1;
        census.enclose(var);
    }
    let mut here = vec![
        false;
        census
            .total
            .keys()
            .map(|var| *var as usize + 1)
            .max()
            .unwrap_or(0)
    ];
    for (var, after) in census.declarations {
        // The declaration's own use and every use after it are all the
        // slot's uses.
        if var as usize >= n_params
            && census.declares.get(&var) == Some(&1)
            && census.total.get(&var) == Some(&(after + 1))
            && let Some(slot) = here.get_mut(var as usize)
        {
            *slot = true;
        }
    }
    let mut looped: HashMap<Scope, Vec<VarId>> = HashMap::new();
    for (var, enclosing) in &census.enclosing {
        if let Some(&innermost) = enclosing.last()
            && *var as usize >= n_params
            && !here.get(*var as usize).copied().unwrap_or(false)
        {
            looped.entry(innermost).or_default().push(*var);
        }
    }
    for vars in looped.values_mut() {
        vars.sort_unstable();
    }
    Placement {
        declared: here,
        named: census.total.into_keys().collect(),
        looped,
    }
}

/// Where a body's slots are allocated ([`declared_here`]).
struct Placement {
    /// Whether each slot is allocated at its declaration.
    declared: Vec<bool>,
    /// The slots the body names.
    named: HashSet<VarId>,
    /// The slots allocated at the start of a `comptime for` body or a
    /// `comptime if` arm, by its [`Scope`]: each undeclared one all of
    /// whose uses that region holds, so that each iteration the elaborator
    /// unrolls allocates its own, of the type the iteration gives it, and
    /// an arm the instance never takes allocates nothing.
    looped: HashMap<Scope, Vec<VarId>>,
}

/// A region a slot may be allocated at the start of: a `comptime for`
/// body (arm 0) or a `comptime if` arm, by the op's preorder index among
/// both kinds of op and the region's position.
type Scope = (usize, usize);

/// The slot uses of a body ([`declared_here`]).
#[derive(Default)]
struct Census {
    /// Each slot's uses in the body.
    total: HashMap<VarId, usize>,
    /// Each slot's declarations.
    declares: HashMap<VarId, usize>,
    /// Each declaration, with the slot's uses after it in its block.
    declarations: Vec<(VarId, usize)>,
    /// The scopes enclosing the op being counted, outermost first.
    loops: Vec<Scope>,
    /// How many `comptime for` and `comptime if` ops the walk has entered.
    entered: usize,
    /// The scopes enclosing every use of each slot.
    enclosing: HashMap<VarId, Vec<Scope>>,
}

impl Census {
    /// Narrow the scopes enclosing every use of `var` to those enclosing
    /// the op being counted.
    fn enclose(&mut self, var: VarId) {
        match self.enclosing.get_mut(&var) {
            Some(enclosing) => {
                let common = enclosing
                    .iter()
                    .zip(&self.loops)
                    .take_while(|(a, b)| a == b)
                    .count();
                enclosing.truncate(common);
            }
            None => {
                self.enclosing.insert(var, self.loops.clone());
            }
        }
    }

    /// Count `block`'s slot uses, its regions' included, returning them.
    fn block(&mut self, block: &MirBlock) -> HashMap<VarId, usize> {
        let mut per_instruction = Vec::with_capacity(block.instrs.len());
        for instruction in &block.instrs {
            let mut counts: HashMap<VarId, usize> = HashMap::new();
            let raised = instruction
                .raise_edge()
                .and_then(|raises| raises.error.var())
                .into_iter()
                .chain(match &**instruction {
                    MirInstr::Try { handlers, .. } => handlers
                        .iter()
                        .filter_map(|handler| handler.error.and_then(ErrorSlot::var))
                        .collect(),
                    _ => Vec::new(),
                });
            for var in instruction_slots(instruction).into_iter().chain(raised) {
                *counts.entry(var).or_default() += 1;
                *self.total.entry(var).or_default() += 1;
                self.enclose(var);
            }
            if let MirInstr::DeclareVar { var } = &**instruction {
                *self.declares.entry(*var).or_default() += 1;
            }
            let looping = matches!(&**instruction, MirInstr::ComptimeFor { .. });
            let entered =
                (looping || matches!(&**instruction, MirInstr::ComptimeIf { .. })).then(|| {
                    self.entered += 1;
                    self.entered - 1
                });
            for (at, region) in instruction_regions(instruction).into_iter().enumerate() {
                // A `comptime for` encloses what its body holds, not its
                // stop arm; a `comptime if` what each arm holds.
                let scope = entered.filter(|_| !looping || at == 0).map(|op| (op, at));
                self.loops.extend(scope);
                for (var, count) in self.block(region) {
                    *counts.entry(var).or_default() += count;
                }
                if scope.is_some() {
                    self.loops.pop();
                }
            }
            per_instruction.push(counts);
        }
        let mut suffix: HashMap<VarId, usize> = HashMap::new();
        for (instruction, counts) in block.instrs.iter().zip(per_instruction).rev() {
            if let MirInstr::DeclareVar { var } = &**instruction {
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

/// The slot whose value `instruction` ends whole, which `CheckLifetimes`
/// ends there: a `drop.var` or a `var.consume` of it, a move out of it
/// (`var.use` of a moving mode, a `place.move` of the whole slot), a
/// `drop.place` or a `deinit` receiver's call (as `addresses` reads it)
/// of the whole slot.
fn slot_ended(instruction: &MirInstr, addresses: &OperandAddresses) -> Option<VarId> {
    let whole =
        |place: &MirPlace| (place.is_whole_root() && place.through.is_none()).then_some(place.root);
    match instruction {
        MirInstr::DropVar { var, .. } | MirInstr::ConsumeVar { var } => Some(*var),
        MirInstr::UseVar { var, mode, .. } if mode.moves() => Some(*var),
        MirInstr::MovePlace { place, .. }
        | MirInstr::DropPlace { place, .. }
        | MirInstr::MarkDestroyed { place } => whole(place),
        _ => instruction.consumed_receiver(addresses).and_then(whole),
    }
}

/// The index attributes `block`'s registers hold, its regions' included:
/// each non-negative `Int` constant's position, and each compile-time
/// parameter's (a `comptime for` variable's) expression, or its position
/// where it folds to one.
fn index_constants(block: &MirBlock) -> HashMap<u32, FieldIndex> {
    let mut constants = HashMap::new();
    for instruction in &block.instrs {
        let index = match &**instruction {
            MirInstr::Const {
                dest,
                k: Const::Int(value) | Const::Value(mojito_types::ct::CtValue::Int(value)),
            } => usize::try_from(*value)
                .ok()
                .map(|position| (dest, FieldIndex::Known(position))),
            MirInstr::Const {
                dest,
                k: Const::Param(expr),
            } => Some((
                dest,
                expr.as_i64()
                    .and_then(|known| usize::try_from(known).ok())
                    .map_or_else(|| FieldIndex::Expr(expr.clone()), FieldIndex::Known),
            )),
            _ => None,
        };
        if let Some((dest, index)) = index {
            constants.insert(dest.0, index);
        }
        for region in instruction_regions(instruction) {
            constants.extend(index_constants(region));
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
        }
        | MirInstr::CallParam {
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
        (Proj::FieldAt(a), Proj::FieldAt(b)) => a == b,
        (Proj::Rebind, Proj::Rebind) => true,
        _ => false,
    }
}

/// `instrs`, opening `block`, as ops, each at the location of the first
/// op of `block` that uses a register it defines, else one it reads: an
/// allocation where its variable is first written, as upstream creates a
/// slot's allocation at its declaration.
fn allocation_ops(instrs: Vec<MirInstr>, block: &MirBlock) -> Vec<MirOp> {
    fn first_uses(block: &MirBlock, uses: &mut HashMap<u32, MirLoc>) {
        for op in &block.instrs {
            if let Some(loc) = &op.loc {
                let mut operands = Vec::new();
                crate::mir::verify::instruction_operand_regs(op, &mut operands);
                for operand in operands {
                    uses.entry(operand.0).or_insert_with(|| loc.clone());
                }
            }
            for region in instruction_regions(op) {
                first_uses(region, uses);
            }
        }
    }
    let mut uses = HashMap::new();
    first_uses(block, &mut uses);
    instrs
        .into_iter()
        .map(|instr| {
            let mut defined = Vec::new();
            crate::mir::verify::instruction_result_regs(&instr, &mut defined);
            let mut read = Vec::new();
            crate::mir::verify::instruction_operand_regs(&instr, &mut read);
            let loc = defined
                .iter()
                .chain(&read)
                .find_map(|reg| uses.get(&reg.0))
                .cloned();
            MirOp::new(instr, loc)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{MirFunctionDeclaration, MirTerm, register_bound};
    use mojito_ast::ast::ArgConvention;

    /// The entry-form bindings of `f(x: Int)` whose parameter takes
    /// `convention` and whose entry register is of type `entry`, beside
    /// the instance's own.
    fn bindings_at(
        param: Ty,
        convention: Option<ArgConvention>,
        entry: Ty,
    ) -> (Vec<ParameterBinding>, Vec<ParameterBinding>) {
        let mut declaration =
            MirFunctionDeclaration::positional("f", [("x".to_owned(), param)], Ty::none());
        declaration.param_conventions[0] = convention;
        let signature = Signature::of(Some(&declaration));
        let declarations = MirDeclarations::default();
        let entry_tys = [Some(entry)];
        let params = [signature.param_ty_with(0, |_| None)];
        (
            entry_parameter_bindings_of(signature, &entry_tys, &declarations),
            parameter_bindings_of(signature, &params, &declarations),
        )
    }

    fn pointer_to(element: Ty) -> Ty {
        Ty::kgen_pointer(element, AddressSpaceSlot::GENERIC)
    }

    #[test]
    fn a_generator_form_entry_binds_the_callers_address() {
        for convention in [Some(ArgConvention::Var), Some(ArgConvention::Deinit), None] {
            let (entry, instance) = bindings_at(Ty::int(), convention, pointer_to(Ty::int()));
            assert_eq!(entry, [ParameterBinding::Address], "{convention:?}");
            assert_eq!(instance, [ParameterBinding::Value], "{convention:?}");
        }
    }

    #[test]
    fn an_instance_form_entry_binds_as_the_instance_does() {
        for convention in [Some(ArgConvention::Var), Some(ArgConvention::Deinit), None] {
            let (entry, instance) = bindings_at(Ty::int(), convention, Ty::int());
            assert_eq!(entry, instance, "{convention:?}");
            assert_eq!(entry, [ParameterBinding::Value], "{convention:?}");
        }
    }

    #[test]
    fn a_raw_address_parameter_is_its_own_entry() {
        let (entry, instance) = bindings_at(pointer_to(Ty::int()), None, pointer_to(Ty::int()));
        assert_eq!(entry, instance);
        assert_eq!(entry, [ParameterBinding::Value]);
    }

    #[test]
    fn lowered_bodies_count_the_registers_they_name() {
        let function = MirFunction {
            body: MirBlock {
                instrs: Vec::new(),
                term: MirTerm::Return(None),
            },
            n_regs: 7,
            ..MirFunction::default()
        };
        let program = MirProgram {
            functions: vec![("__init__".into(), function)],
            declarations: MirDeclarations::default(),
            invariant_errors: Vec::new(),
        };
        let concrete = ConcreteMir::verified(program).unwrap();
        let lowered = lower_memory(concrete).unwrap();
        let (_, function) = &lowered.functions[0];
        assert_eq!(function.n_regs, register_bound(function));
        assert_eq!(function.n_regs, 0);
    }
}
