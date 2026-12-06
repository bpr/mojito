//! The lowered form of the inliner's splice: upstream's
//! `inlineGeneratorCall` over a body `lower-memory` lowered
//! (`docs/memory-lowering-plan.md`, M5), where a parameter is an entry
//! register and every variable a `pop.stack_allocation`.
//!
//! A call binds each entry register of its callee as
//! [`parameter_bindings`] says the call passes the parameter, as MLIR's
//! inliner substitutes each call operand for its block argument:
//!
//! - a by-value parameter's entry register is the operand itself, which the
//!   callee's own entry stores into the allocation it reads the parameter
//!   from;
//! - a by-address one's is the address the operand holds, converted to the
//!   parameter's pointer type where the two types differ;
//! - an owned operand bound to a by-address parameter (a memory-only
//!   value, a `deinit` one) is stored into a fresh allocation of the
//!   caller's, whose address the body takes, as the call copies it into
//!   the callee's storage;
//! - an initializer's `out self` is the caller's allocation for the
//!   result, upstream's `lit.var.decl` of it, which the call's register
//!   loads past the body, on the normal path alone.
//!
//! A concrete call's spread operand is the variadic pack its collector
//! parameter takes, bound positionally like any other operand, as both
//! backends bind it.
//!
//! The callee's error slot is the storage the call's raise edge writes, or
//! the caller's own when the call has none, as the callee's raises write
//! the error argument the call passes it; the allocation the callee made
//! for it goes. The body is placed as the slot form places it
//! ([`splice_region`]): in a loop labelled `INLINED_CF_SCOPE`, whose
//! returns, and raises when the call has an edge, break it.
//!
//! An operand whose type is not the parameter's as a load or store sees
//! it ([`accessible_as`]) keeps the call.
//!
//! The callee's compile-time parameters, its own and its struct's, are
//! bound first, as upstream's `inlineGeneratorCall` substitutes the call's
//! parameter application: [`super::instantiated`] binds its own to the
//! call's compile-time arguments, a callable one to the capture-free
//! function its register holds ([`callable_targets`]), and its struct's to
//! the type of the receiver the call passes, or of the value an
//! initializer constructs, as the slot form binds them. The entry
//! registers bind as the generator's parameters do, since the call passes
//! its operands as the generator takes them; their types are the
//! instance's.
//!
//! A callee that is both forms at once (no parameter, slot, or
//! allocation: [`MirFunction::is_lowered`]) is spliced as a lowered one.
//! A caller of both forms binds no compile-time parameter here: the slot
//! form splices its generic callees.
//! A call of any other shape stays a call: one naming a slot-form callee;
//! one whose compile-time binding keeps the call in the slot form too, or
//! binds a callable parameter to a closure, whose captures only the slot
//! form binds; one passing a reference where the callee takes the
//! parameter by value, which `lower-arg-conventions` loads first; and one
//! whose callee raises where the caller has no error storage to bind it to.

use super::{
    Admission, Arguments, CallableArgument, Callees, Instantiated, LOOP_COST, Owner, RAISES_COST,
    ReturnExit, Returned, TRY_COST, carried_values, extend_source_locations, instantiated,
    merge_callee_removals, owner_instance, peel_refs, record_lowered_callees,
    references_and_returns, result_of, scoped_declaration, splice_region, structured_back_edges,
};
use mojito_ast::ast::ArgConvention;
use mojito_mir::mir::verify::accessible_as;
use mojito_mir::mir::{
    ErrorSlot, MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr,
    MirParamArg, ParameterBinding, Reg, callable_targets, fresh_register, instruction_regions,
    instruction_regions_mut, instruction_regs_mut, parameter_bindings, passes_receiver,
    terminator_regs_mut,
};
use mojito_types::param_expr::ParamId;
use mojito_types::types::{Ty, TyArg, TyKind, erase_origins};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};

/// Inline into the lowered `function` every direct call [`Callees::body`]
/// answers a lowered body for whose callee `admission` admits, in its
/// regions too; returns whether it inlined one.
pub(super) fn inline_calls(
    caller: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    callees: &Callees<'_>,
    admission: Admission,
) -> bool {
    let mut body = std::mem::take(&mut function.body);
    let changed = inline_in_block(
        function,
        &mut body,
        (declarations, callees, admission),
        (caller, &mut Vec::new()),
    );
    function.body = body;
    if changed {
        record_lowered_callees(function, callees);
    }
    changed
}

/// Inline the call at `index` of `block`, a block of the lowered
/// `function`, when its callee has a lowered body `admission` admits and
/// the call a shape the splice binds; returns the position of the body's
/// wrapper loop in `block`. `caller` names `function`, and
/// `loop_binders` are the binders of the `comptime for` loops enclosing
/// `block`, outermost first, in whose scope a callee declared in such a
/// loop inlines ([`scoped_declaration`]).
pub(super) fn inline_call(
    function: &mut MirFunction,
    block: &mut MirBlock,
    index: usize,
    (declarations, callees, admission): (&MirDeclarations, &Callees<'_>, Admission),
    (caller, loop_binders): (&str, &[ParamId]),
) -> Option<usize> {
    let MirInstr::Call {
        dest,
        func,
        raises,
        args,
        capture_accesses,
        param_arg_regs,
        receiver: None,
        instantiated_args,
        spread: _,
    } = &block.instrs[index]
    else {
        return None;
    };
    if !capture_accesses.is_empty() {
        return None;
    }
    let name = func.0.as_str();
    let generator = callees.body(name).filter(|callee| callee.is_lowered())?;
    let declaration = scoped_declaration(declarations, caller, loop_binders, name)?;
    if !admission.admits(declaration, generator, declarations) {
        return None;
    }
    let callee = instance(
        function,
        (name, generator, declaration),
        (*dest, args, param_arg_regs, instantiated_args),
        (declarations, admission, caller),
    )?;
    let callee = callee.as_ref();
    let (dest, raises, args) = (*dest, raises.clone(), args.clone());
    // The callee's error slot, and the storage it binds: the call's raise
    // edge's, or the caller's own when the call has none.
    let error = match callee.error_slot {
        None => None,
        Some(ErrorSlot::Address(slot)) => {
            let (ty, storage) = raises.as_ref().map_or_else(
                || {
                    (
                        function.error_ty.as_ref(),
                        function.error_slot.and_then(ErrorSlot::address),
                    )
                },
                |raises| (Some(&raises.ty), raises.error.address()),
            );
            if callee.error_ty.as_ref() != ty {
                return None;
            }
            Some((slot, storage?))
        }
        Some(ErrorSlot::Var(_)) => return None,
    };
    // The call passes its operands as the generator takes them, which an
    // instance may take otherwise (an `Int` for a `T` read by address).
    let bindings = parameter_bindings(name, generator, declarations);
    let bound = entry_bindings(function, callee, &bindings, &args)?;
    let result_ty = function.reg_types.get(&dest.0).cloned();
    if bindings.first() == Some(&ParameterBinding::Out) && result_ty.is_none() {
        return None;
    }
    let call_span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
    let base = function.n_regs;
    function.n_regs += callee.n_regs;
    let mut map: Vec<Reg> = (0..callee.n_regs).map(|reg| Reg(reg + base)).collect();
    let mut prologue = Vec::new();
    let mut out = None;
    for (bound, &entry) in bound.into_iter().zip(&callee.entry_regs) {
        let inlined = map[entry.0 as usize];
        let entry_ty = callee
            .reg_types
            .get(&entry.0)
            .cloned()
            .unwrap_or_else(Ty::none);
        match bound {
            EntryBinding::Out => {
                prologue.push(MirInstr::StackAllocation {
                    dest: inlined,
                    name: None,
                });
                out = Some((inlined, entry_ty));
            }
            EntryBinding::Operand(operand) => map[entry.0 as usize] = operand,
            EntryBinding::Converted(operand) => prologue.push(MirInstr::PointerConvert {
                dest: inlined,
                value: operand,
            }),
            EntryBinding::Stored(operand) => {
                let operand_ty = function
                    .reg_types
                    .get(&operand.0)
                    .cloned()
                    .unwrap_or_else(Ty::none);
                prologue.push(MirInstr::StackAllocation {
                    dest: inlined,
                    name: None,
                });
                let pointer = viewed_as(function, inlined, &entry_ty, &operand_ty, &mut prologue);
                prologue.push(MirInstr::PopStore {
                    value: operand,
                    pointer,
                });
            }
        }
    }
    let mut blocks = callee.body.clone();
    if let Some((slot, storage)) = error {
        remove_allocation(&mut blocks, slot);
        map[slot.0 as usize] = storage;
    }
    renumber(&mut blocks, &map);
    extend_source_locations(&mut blocks, declaration.inline, call_span.as_ref());
    for reg in 0..callee.n_regs {
        let inlined = map[reg as usize];
        if inlined.0 < base {
            continue;
        }
        if let Some(ty) = callee.reg_types.get(&reg) {
            function.reg_types.insert(inlined.0, ty.clone());
        }
        if let Some(span) = &call_span {
            function.spans.0.insert(inlined.0, (span.clone(), None));
        }
    }
    let result = if out.is_some() {
        Returned::Out
    } else {
        result_of(callee)
    };
    if result == Returned::Value
        && let Some(ty) = function.reg_types.get(&dest.0).cloned()
    {
        retype_returned(function, &mut blocks, &ty, callee.returns_reference);
    }
    merge_callee_removals(
        &mut function.callee_removed_params,
        &callee.callee_removed_params,
    );
    let exit = ReturnExit {
        result,
        dest,
        raises: raises.clone(),
    };
    let mut after = block.instrs.split_off(index + 1);
    block.instrs.truncate(index);
    block.instrs.append(&mut prologue);
    let mut resumed = Vec::new();
    match (result, out) {
        (Returned::None, _) => resumed.push(MirInstr::Const {
            dest,
            k: mojito_mir::mir::Const::None,
        }),
        // The initialized result is the call's on the normal path alone:
        // past the call's error region.
        (Returned::Out, Some((allocation, allocation_ty))) => {
            let mut load = Vec::new();
            let result_ty = result_ty.unwrap_or_else(Ty::none);
            let pointer = viewed_as(function, allocation, &allocation_ty, &result_ty, &mut load);
            load.push(MirInstr::PopLoad { dest, pointer });
            let edge = raises.as_ref().and_then(|raises| {
                after.iter().position(
                    |instruction| matches!(instruction, MirInstr::If { cond, .. } if *cond == raises.flag),
                )
            });
            match edge {
                Some(edge) => {
                    let tail = after.split_off(edge + 1);
                    after.append(&mut load);
                    after.extend(tail);
                }
                None => resumed.append(&mut load),
            }
        }
        _ => {}
    }
    resumed.append(&mut after);
    Some(splice_region(function, block, blocks, resumed, &exit))
}

/// The cost of the lowered `callee`, as [`super::inline_cost`] prices a
/// slot-form body: upstream's `getNumOperations` over the body its nested
/// pipeline cleaned, but for the three operations every body holds there.
///
/// Each operation costs one, an allocation, a GEP, a load, and a store
/// included, as upstream counts them, and each constant once by its
/// value. A pointer conversion or bitcast costs nothing, as `LowerLIT`
/// makes a reference cast the operand itself, and neither does a region
/// op but an `if`, one more per `elif`, and a `try`. Each reached
/// `continue` and a raising body cost what the slot form's walk adds.
pub(super) fn inline_cost(callee: &MirFunction) -> usize {
    let mut constants = BTreeSet::new();
    block_cost(&callee.body, &mut constants)
        + LOOP_COST * structured_back_edges(&callee.body)
        + if callee.raises { RAISES_COST } else { 0 }
}

/// How the splice binds one entry register of a callee.
enum EntryBinding {
    /// The caller's allocation for an initializer's result.
    Out,
    /// The operand itself.
    Operand(Reg),
    /// The address the operand holds, converted to the parameter's type.
    Converted(Reg),
    /// A fresh allocation of the caller's, which the owned operand is
    /// stored into.
    Stored(Reg),
}

/// How a call passing `args` binds each entry register of `callee`, whose
/// parameters it passes as `bindings` says; `None` when an operand is
/// missing, untyped, or left over, or a reference reaches a parameter the
/// callee takes by value.
fn entry_bindings(
    function: &MirFunction,
    callee: &MirFunction,
    bindings: &[ParameterBinding],
    args: &[Reg],
) -> Option<Vec<EntryBinding>> {
    let mut operands = args.iter();
    let bound = bindings
        .iter()
        .zip(&callee.entry_regs)
        .map(|(binding, entry)| {
            let entry_ty = callee.reg_types.get(&entry.0)?;
            if *binding == ParameterBinding::Out {
                return Some(EntryBinding::Out);
            }
            let operand = *operands.next()?;
            let operand_ty = function.reg_types.get(&operand.0)?;
            Some(match binding {
                ParameterBinding::Value if is_address(operand_ty) && !is_address(entry_ty) => {
                    return None;
                }
                ParameterBinding::Value => {
                    accessible_as(operand_ty, entry_ty).then_some(EntryBinding::Operand(operand))?
                }
                _ if !is_address(operand_ty) => {
                    let storage = entry_ty.kind().address_parts()?.0;
                    accessible_as(operand_ty, storage).then_some(EntryBinding::Stored(operand))?
                }
                _ if operand_ty == entry_ty => EntryBinding::Operand(operand),
                _ => EntryBinding::Converted(operand),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (bound.len() == callee.entry_regs.len() && operands.next().is_none()).then_some(bound)
}

/// `generator`, the lowered body of `name` so declared, with its
/// compile-time parameters bound at the call defining `dest` and passing
/// `args`, `param_arg_regs`, and `compile_time` in `function`, made in
/// `caller` by a pass admitting callees by `admission`, as the slot form
/// binds them ([`instantiated`]): its own to the call's arguments, and its
/// struct's to the type of the receiver or of the constructed value. The
/// generator itself when it declares none; `None` when the binding keeps
/// the call, binds a callable parameter to a closure, or binds any
/// parameter for a caller of both forms, which the slot form binds.
fn instance<'c>(
    function: &MirFunction,
    (name, generator, declaration): (&str, &'c MirFunction, &MirFunctionDeclaration),
    (dest, args, param_arg_regs, compile_time): (Reg, &[Reg], &[MirParamArg], &[TyArg]),
    (declarations, admission, caller): (&MirDeclarations, Admission, &str),
) -> Option<Cow<'c, MirFunction>> {
    let owner_ty = if passes_receiver(declaration) {
        let receiver = function.reg_types.get(&args.first()?.0)?;
        Some(match receiver.kind() {
            TyKind::KgenPointer { element, .. } => element,
            _ => peel_refs(receiver),
        })
    } else if mojito_symbol::symbol::is_initializer_symbol(name) {
        Some(
            (declaration.receiver_convention == Some(ArgConvention::Out))
                .then(|| function.reg_types.get(&dest.0))
                .flatten()?,
        )
    } else {
        None
    };
    let owner =
        match owner_ty.map(|ty| owner_instance(admission, caller, generator, ty, declarations)) {
            Some(Some(Owner::Applied(owner))) => Some(owner),
            Some(Some(Owner::Unbound)) | None => None,
            Some(None) => return None,
        };
    let targets = param_arg_regs
        .iter()
        .any(|argument| argument.value.is_some())
        .then(|| callable_targets(function));
    let callables: Vec<Option<CallableArgument>> = declaration
        .argument_binders()
        .map(|decl| {
            let keyword = mojito_ast::call::CompileTimeParam::keyword(decl);
            let value = param_arg_regs
                .iter()
                .find(|argument| argument.name.as_deref() == Some(keyword))?
                .value?;
            match targets.as_ref()?.get(&value.0)? {
                (target, true) => Some(CallableArgument::Function(target.to_string())),
                (_, false) => None,
            }
        })
        .collect();
    let Instantiated { body, closures } = instantiated(
        generator,
        declaration,
        owner.as_ref(),
        &Arguments {
            compile_time,
            callables: &callables,
        },
        declarations,
    )?;
    // A caller of both forms is a slot-form body to the pipeline, whose
    // splice binds a generic callee against the parameters the caller's
    // `remove-unused-params` removed.
    (closures.is_empty() && (function.is_lowered_only() || matches!(body, Cow::Borrowed(_))))
        .then_some(body)
}

/// [`inline_call`] over every call of `block` and its regions, the regions
/// of an instruction before the instruction itself, `loop_binders` holding
/// the binders of the `comptime for` loops enclosing `block`; returns
/// whether it inlined one.
fn inline_in_block(
    function: &mut MirFunction,
    block: &mut MirBlock,
    pass: (&MirDeclarations, &Callees<'_>, Admission),
    (caller, loop_binders): (&str, &mut Vec<ParamId>),
) -> bool {
    let mut changed = false;
    let mut index = 0;
    // After elaboration the spliced body is skipped, as the slot form skips
    // it: the callee's own calls were decided when it was processed.
    let resumed = usize::from(matches!(pass.2, Admission::Automatic { .. }));
    while index < block.instrs.len() {
        if let MirInstr::ComptimeFor {
            binder,
            body,
            orelse,
            ..
        } = &mut block.instrs[index]
        {
            loop_binders.push(binder.id.clone());
            changed |= inline_in_block(function, body, pass, (caller, loop_binders));
            loop_binders.pop();
            changed |= inline_in_block(function, orelse, pass, (caller, loop_binders));
        } else {
            for region in instruction_regions_mut(&mut block.instrs[index]) {
                changed |= inline_in_block(function, region, pass, (caller, loop_binders));
            }
        }
        match inline_call(function, block, index, pass, (caller, loop_binders)) {
            Some(at) => {
                changed = true;
                index = at + resumed;
            }
            None => index += 1,
        }
    }
    changed
}

/// Give each value `block`, an inlined body, returns, and each region
/// result carrying one, `ty`, the call's own type: every one when the
/// callee returns a reference, whose origin and mutability it spells as
/// parameters of its own that the call binds, and otherwise each whose
/// type is `ty` with its origins erased, as an instance spells the types
/// its bindings carry. Origins mean nothing past `lower-lit`, as
/// upstream's `LowerLIT` lowers every `!lit.ref` to an untracked
/// `!kgen.pointer`.
fn retype_returned(function: &mut MirFunction, block: &mut MirBlock, ty: &Ty, reference: bool) {
    let erased = erase_origins(ty);
    let mut returned = Vec::new();
    references_and_returns(block, &mut HashMap::new(), &mut returned);
    carried_values(block, &mut returned);
    for reg in returned {
        if let Some(own) = function.reg_types.get_mut(&reg.0)
            && own != ty
            && (reference || erase_origins(own) == erased)
        {
            *own = ty.clone();
        }
    }
}

/// The address `pointer`, a `!kgen.pointer` of type `pointer_ty`, viewed
/// as a pointer to `element`: itself when it points to one, else a
/// `pop.pointer.bitcast` of it appended to `out`, as `lower-memory`
/// addresses a value whose type spells the storage's another way.
fn viewed_as(
    function: &mut MirFunction,
    pointer: Reg,
    pointer_ty: &Ty,
    element: &Ty,
    out: &mut Vec<MirInstr>,
) -> Reg {
    match pointer_ty.kind() {
        TyKind::KgenPointer {
            element: pointee,
            address_space,
        } if pointee != element => {
            let viewed = Ty::kgen_pointer(element.clone(), address_space.clone());
            let span = function
                .spans
                .0
                .get(&pointer.0)
                .map(|(span, _)| span.clone());
            let dest = fresh_register(function, viewed, span.as_ref());
            out.push(MirInstr::PointerBitcast {
                dest,
                value: pointer,
            });
            dest
        }
        _ => pointer,
    }
}

/// Whether a value of `ty` is an address: a `!kgen.pointer` or a
/// `!lit.ref`, which a call passes as the address it holds.
fn is_address(ty: &Ty) -> bool {
    matches!(ty.kind(), TyKind::KgenPointer { .. } | TyKind::Ref(_))
}

/// Remove the allocation defining `slot` from `block` and its regions.
fn remove_allocation(block: &mut MirBlock, slot: Reg) {
    block.instrs.retain(
        |instruction| !matches!(instruction, MirInstr::StackAllocation { dest, .. } if *dest == slot),
    );
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            remove_allocation(region, slot);
        }
    }
}

/// Renumber every register of `block` and its regions by `map`, indexed by
/// the callee's register: each register an instruction defines or reads,
/// an error address included, and each a terminator reads.
fn renumber(block: &mut MirBlock, map: &[Reg]) {
    let of = |reg: Reg| map.get(reg.0 as usize).copied().unwrap_or(reg);
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            renumber(region, map);
        }
        for reg in instruction_regs_mut(instruction) {
            *reg = of(*reg);
        }
    }
    for reg in terminator_regs_mut(&mut block.term) {
        *reg = of(*reg);
    }
}

/// What the instructions of `block` and its regions cost
/// ([`inline_cost`]), beside `constants`, the constant values counted so
/// far.
fn block_cost(block: &MirBlock, constants: &mut BTreeSet<String>) -> usize {
    block
        .instrs
        .iter()
        .map(|instruction| {
            let own = match instruction {
                MirInstr::Const { k, .. } => usize::from(constants.insert(format!("{k:?}"))),
                MirInstr::PointerConvert { .. }
                | MirInstr::PointerBitcast { .. }
                | MirInstr::ComptimeAssert { .. }
                | MirInstr::Loop { .. }
                | MirInstr::ComptimeIf { .. }
                | MirInstr::ComptimeFor { .. }
                | MirInstr::Match { .. } => 0,
                MirInstr::Try { .. } => TRY_COST,
                MirInstr::If { elifs, .. } => 1 + elifs.len(),
                _ => 1,
            };
            own + instruction_regions(instruction)
                .into_iter()
                .map(|region| block_cost(region, constants))
                .sum::<usize>()
        })
        .sum()
}
