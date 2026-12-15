//! The inliner's splice: upstream's `inlineGeneratorCall` over a body
//! `lower-lit` lowered, where a parameter is an entry register and every
//! variable a `pop.stack_allocation`.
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
//! for it goes. The body is placed by [`splice_region`]: in a loop labelled `INLINED_CF_SCOPE`, whose
//! returns, and raises when the call has an edge, break it, or whose
//! raises each take the call's error region in place when that region
//! follows the call and leaves by its own raise alone ([`raised_in_place`]).
//!
//! An operand whose type is not the parameter's as a load or store sees
//! it ([`accessible_as`]) keeps the call.
//!
//! An erased instance (`Layout[_REMOVED_ARG]`) the call binds a parameter
//! or the result to an instance of the caller's (`Layout[UInt8]`) is that
//! instance throughout the body ([`caller_instances`]), as the pin's
//! `LowerLIT` makes both its fields' one `!kgen.struct`, so no binding
//! converts between them.
//!
//! The callee's compile-time parameters, its own and its struct's, are
//! bound first, as upstream's `inlineGeneratorCall` substitutes the call's
//! parameter application: [`super::instantiated`] binds its own to the
//! call's compile-time arguments, a callable one to the capture-free
//! function its register holds ([`callable_targets`]), and its struct's to
//! the type of the receiver the call passes, or of the value an
//! initializer constructs. The entry
//! registers bind as the generator's parameters do, since the call passes
//! its operands as the generator takes them; their types are the
//! instance's.
//!
//! A call of any shape is spliced as the direct `call` it is
//! ([`direct_call`]), as upstream's resolved method call, `a[i]`, and
//! `a[i] = v` are `kgen.call`s of the method with the receiver as operand
//! 0, which `inlineGeneratorCall` splices as any other: a resolved
//! `call.method`, a checked subscript read's accessor call, a subscript
//! store's setter call, and a call through a capture-free closure the
//! caller makes, the call of the function the closure names. The
//! instruction is restored when the splice keeps the call.
//!
//! A callee `remove-unused-params` removed arguments from is spliced as
//! the generator without them ([`reduced_generator`]), the call's
//! operands for them dropped, as upstream's rewritten call passes none. A
//! call of the clone of a method that removed its receiver spells the
//! receiver's type, which binds the method's struct parameters, as
//! upstream's `InlineParametric` splices `k3(q::Holder)_REMOVED_ARG()`. A
//! returned reference's defining call records the call's reference type.
//! What computed only a spliced call's compile-time argument registers goes
//! with the call, as those arguments are attributes at the pin.
//!
//! A call of any other shape stays a call: one naming a callee whose body
//! keeps its slots (`lower-lit` lowers every body the corpus spells);
//! a method call adapting the reference its method returns, which upstream
//! reads and copies past the call; a method call of a static method; a
//! call through a closure with captures, which no checked program makes
//! (a body without storage captures nothing);
//! one whose compile-time binding keeps the call, or binds a callable
//! parameter to a closure; one passing a reference where the callee takes the
//! parameter by value, which `lower-arg-conventions` loads first; and one
//! whose callee raises where the caller has no error storage to bind it to.

use super::{
    Admission, Arguments, COMPTIME_FOR_ITERATIONS, Callees, LIFETIME_END_COST, LIFETIME_START_COST,
    OWNED_TEMPORARY_COST, Owner, PACK_ELEMENTS_COST, PlacedRegion, RAISES_COST, RAISING_CALL_COST,
    ReturnExit, Returned, TRY_COST, VARIADIC_LIST_COST, VARIADIC_PACK_COST, carried_values,
    extend_source_locations, instantiated, merge_callee_removals, owner_instance, peel_refs,
    record_lowered_callees, reduced_generator, references_and_returns, result_of,
    retype_reference_results, scoped_declaration, splice_region, structured_back_edges,
};
use mojito_ast::ast::PrefixOp;
use mojito_checked::checked::ComptimeSequence;
use mojito_checked::declaration::InlineLevel;
use mojito_mir::mir::verify::{accessible_as, erased_instance_of};
use mojito_mir::mir::verify::{instruction_operand_regs, instruction_result_regs};
use mojito_mir::mir::visit::{ParamArgSite, ParamDeclSite, TySite, TypeVisitor, walk_instruction};
use mojito_mir::mir::{
    Const, ErrorSlot, FreshSplice, FuncRef, MirBlock, MirDeclarations, MirFunction,
    MirFunctionDeclaration, MirInstr, MirLoc, MirOp, MirParamArg, MirTerm, ParameterBinding, Proj,
    Reg, Signature, TryLabel, count_register_reads, erase_removed_operands, fresh_register,
    instruction_regions, instruction_regions_mut, instruction_regs_mut, owned_operands,
    parameter_bindings, passes_receiver, removed_call_operands, subscript_read_call,
    subscript_store_call, terminator_regs, terminator_regs_mut,
};
use mojito_types::param_expr::{ParamError, ParamExpr, ParamId, ParamRef};
use mojito_types::types::{
    ArraySize, FieldIndex, LaneMask, ParamDecl, Ty, TyArg, TyKind, TyRewrite, VariantIndex,
    erase_origins, is_operand_verification_message, is_symbolic, mentions, nominal_parts,
    referenced_binders, rewrite_ty, struct_template, variadic_list_element,
};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::convert::Infallible;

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
    let facts = CallerBody::of(function);
    let mut reads = vec![0; function.n_regs as usize];
    count_register_reads(&mut function.body, &mut reads);
    let mut body = std::mem::take(&mut function.body);
    let changed = inline_in_block(
        function,
        &mut body,
        (declarations, callees, admission),
        (caller, &mut Vec::new(), &facts),
    );
    function.body = body;
    if changed {
        // A spliced call's compile-time arguments are attributes at the
        // pin: what computed only their registers goes with the call.
        erase_removed_operands(function, declarations, &reads);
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
/// loop inlines ([`scoped_declaration`]); `facts` are what its whole body
/// says. A call of another shape is spliced as the direct call it is
/// ([`direct_call`]).
pub(super) fn inline_call(
    function: &mut MirFunction,
    block: &mut MirBlock,
    index: usize,
    pass: (&MirDeclarations, &Callees<'_>, Admission),
    caller: (&str, &[ParamId], &CallerBody),
) -> Option<usize> {
    if matches!(block.instrs[index].instr, MirInstr::Call { .. }) {
        return inline_direct_call(function, block, index, pass, caller);
    }
    let regs = function.n_regs;
    let call = direct_call(function, &block.instrs[index], pass.0, caller.2)?;
    let call = block.instrs[index].with(call);
    let original = std::mem::replace(&mut block.instrs[index], call);
    let spliced = inline_direct_call(function, block, index, pass, caller);
    if spliced.is_none() {
        block.instrs[index] = original;
        for reg in regs..function.n_regs {
            function.reg_types.remove(&reg);
            function.spans.0.remove(&reg);
        }
        function.n_regs = regs;
    }
    spliced
}

/// What the lowered splice reads of its caller's whole body, gathered
/// before the walk takes the body out of the function.
#[derive(Default)]
pub(super) struct CallerBody {
    /// The function each register holding a capture-free closure the
    /// caller makes calls ([`ClosureWalk`]).
    closures: HashMap<u32, String>,
    /// The address each pointer conversion or bitcast converts, by its
    /// register.
    conversions: HashMap<u32, Reg>,
}

impl CallerBody {
    /// The facts of `function`, a lowered body, its body in place.
    pub(super) fn of(function: &MirFunction) -> Self {
        let mut walk = ClosureWalk::default();
        walk.block(&function.body);
        let ClosureWalk {
            made,
            stores,
            loads,
            escaped,
            conversions,
        } = walk;
        let loaded: Vec<(u32, String)> = loads
            .into_iter()
            .filter(|(_, pointer)| !escaped.contains(pointer))
            .filter_map(|(dest, pointer)| {
                let value = (*stores.get(&pointer)?)?;
                Some((dest, made.get(&value)?.clone()))
            })
            .collect();
        let mut closures = made;
        closures.extend(loaded);
        Self {
            closures,
            conversions,
        }
    }

    /// The address `reg` converts, through every pointer conversion or
    /// bitcast of the caller's: the register a fresh splice records
    /// ([`FreshSplice`]), which outlives a conversion the splice erases.
    fn address_root(&self, mut reg: Reg) -> Reg {
        while let Some(&value) = self.conversions.get(&reg.0) {
            reg = value;
        }
        reg
    }
}

/// Inline the direct `call` at `index` of `block`, as [`inline_call`]
/// does.
fn inline_direct_call(
    function: &mut MirFunction,
    block: &mut MirBlock,
    index: usize,
    (declarations, callees, admission): (&MirDeclarations, &Callees<'_>, Admission),
    (caller, loop_binders, facts): (&str, &[ParamId], &CallerBody),
) -> Option<usize> {
    let MirInstr::Call {
        dest,
        func,
        raises,
        args,
        capture_accesses,
        param_arg_regs: _,
        receiver,
        instantiated_args,
        spread: _,
        result,
    } = &*block.instrs[index]
    else {
        return None;
    };
    if !capture_accesses.is_empty() {
        return None;
    }
    let name = func.0.as_str();
    let generator = callees.body(name).filter(|callee| callee.is_lowered())?;
    let full_declaration = scoped_declaration(declarations, caller, loop_binders, name)?;
    // A direct call names the generator without its removed arguments, as
    // upstream's `RemoveUnusedParams` rewrote it, and passes no operand
    // for them; that generator is the body inlined. An initializer's `out self` is no argument.
    let removed = if mojito_mir::mir::is_initializer(name, declarations) {
        &[][..]
    } else {
        generator.removed_args.as_slice()
    };
    let reduced = (!removed.is_empty())
        .then(|| reduced_generator(generator, full_declaration, removed, declarations));
    let (generator, declaration) = reduced
        .as_ref()
        .map_or((generator, full_declaration), |(body, declaration)| {
            (body, declaration)
        });
    if !admission.admits(declaration, generator, declarations) {
        return None;
    }
    // The value an initializer's `out self` initializes: the result slot's
    // referent when the call passes one, else the call's own value.
    let result_ty = match result {
        Some(slot) => function
            .reg_types
            .get(&slot.0)
            .and_then(|ty| ty.kind().address_parts())
            .map(|(element, _)| element.clone()),
        None => function.reg_types.get(&dest.0).cloned(),
    };
    let (callee, instance_declaration) = instance(
        function,
        (name, generator, declaration, full_declaration),
        (
            result_ty.as_ref(),
            args,
            instantiated_args,
            receiver.as_ref(),
        ),
        (declarations, admission, caller),
    )?;
    let dropped = removed_call_operands(full_declaration, removed, args.len());
    let (dest, raises, result) = (*dest, raises.clone(), *result);
    let removed_addresses: Vec<Reg> = dropped
        .iter()
        .filter_map(|&at| args.get(at).copied())
        .filter(|arg| function.reg_types.get(&arg.0).is_some_and(is_address))
        .map(|arg| facts.address_root(arg))
        .collect();
    let args: Vec<Reg> = args
        .iter()
        .enumerate()
        .filter(|(at, _)| !dropped.contains(at))
        .map(|(_, &arg)| arg)
        .collect();
    // The callee's error slot, and the storage it binds: the call's raise
    // edge's, or the caller's own when the call has none.
    let signature = Signature::of(Some(&instance_declaration));
    let error = match callee.error_slot {
        None => None,
        Some(ErrorSlot::Address(slot)) => {
            let (ty, storage) = raises.as_ref().map_or_else(
                || {
                    (
                        declarations.signature(caller).error_ty(),
                        function.error_slot.and_then(ErrorSlot::address),
                    )
                },
                |raises| (Some(&raises.ty), raises.error.address()),
            );
            if signature.error_ty() != ty {
                return None;
            }
            Some((slot, storage?))
        }
        Some(ErrorSlot::Var(_)) => return None,
    };
    // The call passes its operands as the generator takes them, which an
    // instance may take otherwise (an `Int` for a `T` read by address).
    // A result slot the call passes binds the trailing `byref_result` as
    // the caller's storage, as any by-address operand binds its parameter.
    let mut bindings = parameter_bindings(name, generator, declarations);
    let args: Vec<Reg> = match (result, bindings.last_mut()) {
        (Some(slot), Some(binding)) if *binding == ParameterBinding::Out => {
            *binding = ParameterBinding::Address;
            args.into_iter().chain(std::iter::once(slot)).collect()
        }
        (Some(_), _) => return None,
        (None, _) => args,
    };
    let result_ty = result
        .is_none()
        .then(|| function.reg_types.get(&dest.0).cloned())
        .flatten();
    let callee = caller_instances(
        function,
        (callee, signature),
        &bindings,
        &args,
        result_ty.as_ref(),
    );
    let callee = callee.as_ref();
    let bound = entry_bindings(function, callee, &bindings, &args)?;
    if bindings.last() == Some(&ParameterBinding::Out) && result_ty.is_none() {
        return None;
    }
    let call_span = function.spans.0.get(&dest.0).map(|(span, _)| span.clone());
    let call_loc = block.instrs[index].loc.clone();
    let base = function.n_regs;
    function.n_regs += callee.n_regs;
    let mut map: Vec<Reg> = (0..callee.n_regs).map(|reg| Reg(reg + base)).collect();
    let mut prologue = Vec::new();
    let mut out = None;
    let mut stored = Vec::new();
    let mut addresses = Vec::new();
    for (bound, &entry) in bound.into_iter().zip(&callee.entry_regs) {
        let inlined = map[entry.0 as usize];
        let entry_ty = callee
            .reg_types
            .get(&entry.0)
            .cloned()
            .unwrap_or_else(Ty::none);
        let held = match &bound {
            EntryBinding::Operand(operand) if is_address(&entry_ty) => {
                Some((facts.address_root(*operand), false))
            }
            EntryBinding::Converted(operand) => Some((facts.address_root(*operand), false)),
            EntryBinding::Out => Some((inlined, true)),
            EntryBinding::Stored(_) => Some((inlined, false)),
            EntryBinding::Operand(_) => None,
        };
        addresses.extend(held.map(|(held, out)| (entry, held, out)));
        match bound {
            EntryBinding::Out => {
                prologue.push(MirInstr::StackAllocation {
                    dest: inlined,
                    name: None,
                });
                prologue.push(MirInstr::StackAllocLifetimeStart {
                    values: vec![inlined],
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
                prologue.push(MirInstr::StackAllocLifetimeStart {
                    values: vec![inlined],
                });
                stored.push(inlined);
                let pointer = viewed_as(function, inlined, &entry_ty, &operand_ty, &mut prologue);
                prologue.push(MirInstr::PopStore {
                    value: operand,
                    pointer,
                });
            }
        }
    }
    // A call passing its result slot defines no value: the callee
    // initializes the slot, and the call's register is its `None`.
    let result = if out.is_some() {
        Returned::Out
    } else if result.is_some() {
        Returned::None
    } else {
        result_of(signature)
    };
    let register_result = result_ty
        .as_ref()
        .filter(|ty| out.is_some() && declarations.register_passable(ty));
    let splice = fresh_splice(
        (generator, callee, declarations),
        (&addresses, &removed_addresses),
        &map,
        (result, register_result),
    );
    let mut blocks = callee.body.clone();
    mark_spliced_asserts(&mut blocks);
    if let Some((slot, storage)) = error {
        remove_allocation(&mut blocks, slot);
        map[slot.0 as usize] = storage;
    }
    renumber(&mut blocks, &map);
    inline_locations(&mut blocks, declaration.inline, name, call_loc.as_ref());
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
    if result == Returned::Value
        && let Some(ty) = function.reg_types.get(&dest.0).cloned()
    {
        retype_returned(function, &mut blocks, &ty, signature.returns_reference());
    }
    merge_callee_removals(
        &mut function.callee_removed_params,
        &callee.callee_removed_params,
    );
    let mut after = block.instrs.split_off(index + 1);
    block.instrs.truncate(index);
    let error_region = raises
        .as_ref()
        .and_then(|raises| raised_in_place(&mut after, &block.term, raises.flag, &blocks))
        .map(PlacedRegion::new);
    let exit = ReturnExit {
        result,
        dest,
        raises: raises.clone(),
        error_region,
    };
    let at_call = |instrs: Vec<MirInstr>| -> Vec<MirOp> {
        instrs
            .into_iter()
            .map(|instr| MirOp::located(instr, call_loc.as_ref()))
            .collect()
    };
    block.instrs.extend(at_call(prologue));
    // The value stored for a parameter the callee reads by address dies
    // where the body resumes the caller.
    let mut resumed = at_call(
        (!stored.is_empty())
            .then_some(MirInstr::StackAllocLifetimeEnd { values: stored })
            .into_iter()
            .collect(),
    );
    match (result, out) {
        (Returned::None, _) => resumed.extend(at_call(vec![MirInstr::Const {
            dest,
            k: mojito_mir::mir::Const::None,
        }])),
        // The initialized result is the call's on the normal path alone:
        // past the call's error region.
        (Returned::Out, Some((allocation, allocation_ty))) => {
            let mut load = Vec::new();
            let result_ty = result_ty.unwrap_or_else(Ty::none);
            let pointer = viewed_as(function, allocation, &allocation_ty, &result_ty, &mut load);
            load.push(MirInstr::PopLoad { dest, pointer });
            load.push(MirInstr::StackAllocLifetimeEnd {
                values: vec![allocation],
            });
            let edge = raises.as_ref().and_then(|raises| {
                after.iter().position(
                    |instruction| matches!(&**instruction, MirInstr::If { cond, .. } if *cond == raises.flag),
                )
            });
            let mut load = at_call(load);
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
    function.fresh_splices.push(splice);
    Some(splice_region(
        function,
        block,
        (blocks, call_loc.as_ref()),
        resumed,
        exit,
    ))
}

/// The cost of `callee` ([`super::inline_cost`]): upstream's
/// `getNumOperations` over the body its nested pipeline cleaned, but for
/// the three operations every body holds there.
///
/// Each operation costs one, an allocation, a GEP, a load, and a store
/// included, as upstream counts them, and each constant once by its
/// value. A pointer conversion or bitcast costs nothing, as `LowerLIT`
/// makes a reference cast the operand itself, and neither does the
/// creation or field read of a `@__transparent_wrapper` struct, which
/// `LowerLIT` replaces by its field ([`flattened_singleton`]), nor a
/// region op but an `if`, one more per
/// `elif`, a `comptime if`, a loop, a `comptime for`, and a `try`. Each
/// arm of an `if` or `comptime if` costs its terminator, a yield, `break`,
/// or raise to a handler, as upstream counts its `hlcf.yield`,
/// `hlcf.break`, and `hlcf.raise`; a raise out of the function and a
/// `continue` are priced below.
///
/// A `comptime for` counts its body, terminator included,
/// [`COMPTIME_FOR_ITERATIONS`] times, as the pin weighs a body elaboration
/// has not unrolled yet, and nothing for its else region, which holds only
/// its terminator. Each arm of a `comptime if` and the body of a `comptime
/// for` is a scope of its own for constants, as the folder materializes
/// them there: one it shares with the code around it costs again. A `kgen.source_loc` costs
/// nothing, nor does a field read of its `(line, column, file)` tuple,
/// which upstream's op gives as three results ([`source_loc_values`]):
/// the pin's count of a body building a `SourceLocation` leaves the op out
/// beyond the `pop.cast_from_builtin` each `Int` field takes. Each reached
/// `continue` of a loop or a `comptime for` costs one, its
/// `hlcf.continue`, weighed as the body it ends.
///
/// An allocation left in the cleaned body is a variable whose address
/// escapes, upstream's `lit.var.decl`, and each of its lifetime markers
/// costs [`LIFETIME_START_COST`] or [`LIFETIME_END_COST`], one op however
/// many allocations it names; a `try`'s and the function's error slot
/// and their markers cost nothing ([`allocation_addresses`],
/// [`BodyFacts::priced`]). A call's
/// `VariadicPack` costs [`VARIADIC_PACK_COST`], and
/// [`PACK_ELEMENTS_COST`] more when it holds an element, beside its
/// elements' references. Its `VariadicList` costs [`VARIADIC_LIST_COST`]
/// beyond the constructor's body here, and the zero-size array an empty
/// one is built over costs only the null reference upstream passes there,
/// one constant.
///
/// Each operand a call passes to an owned (`var`) parameter or receiver
/// costs [`OWNED_TEMPORARY_COST`] beyond its value, the temporary
/// upstream's caller passes it `owned_in_mem` in, less the store when the
/// operand is a call's memory-only result, which that call writes in
/// place ([`in_place_results`]). Once `elaborated`, `LowerArgConventions`
/// has passed a register-passable one as the value, and `Mem2Reg` has
/// promoted its temporary, so only a memory-only operand costs one. One it
/// keeps in memory (`mir::owned_in_memory`: a memory-only one, or one over
/// `mem-to-reg-size-limit`) is the reference to its temporary, whose
/// allocation and store the body prices itself, the store of an in-place
/// result nothing ([`owned_temporaries`]).
///
/// A raising instruction costs [`RAISING_CALL_COST`] beyond its call and
/// the `if` on its flag, and one more when the body reads its result, as
/// upstream's throwing call passes its `ByRefError` and gives its error
/// flag, and the pin's cleanup keeps the success path's read of its result
/// only when something uses it. Storing a call's memory-only result into
/// an error slot costs nothing, as upstream's call writes it there in
/// place through its `ByRefResult`, except in a raising instruction's
/// error region ([`in_place_results`]).
///
/// Each raise out of the function costs one, its `hlcf.return %true`, and
/// the function's error slot nothing, as it is upstream's error argument.
/// A raising body that returns a value costs one more, the store into its
/// `ByRefResult`, and the `true` and `false` flags its exits return cost
/// what [`exit_flags`] leaves of them. A raising body with no raise out of
/// it costs [`RAISES_COST`] instead.
///
/// Before elaboration, the bodies spliced into `callee` since its last
/// `mem-2-reg` ([`MirFunction::fresh_splices`]) are priced as the pin's
/// `InlineParametric` measures them, uncleaned until the round's passes
/// run: [`fresh_surcharge`] beside them, one for each `comptime assert`
/// the splice closed, folded or not, which only the canonicalizer erases,
/// but for a `pop` operation's verifier ([`closed_condition`]), and nothing for a variable whose
/// address only a splice took and dropped, nor for its loads and stores
/// ([`untouched_slots`]), nor for a register-passable initializer result
/// a splice built and its traffic ([`register_results`]).
///
/// Before elaboration, cleaned or not, a body returning a value costs one
/// less, and a `comptime assert` on a condition still naming a parameter
/// ([`open_condition`]) one: the pin counts `return x` one below `pass`,
/// and the `kgen.param.assert` stands until elaboration resolves it.
pub(super) fn inline_cost(
    callee: &MirFunction,
    signature: Signature,
    declarations: &MirDeclarations,
    elaborated: bool,
) -> usize {
    let facts = body_facts(
        callee,
        declarations,
        (elaborated, !elaborated && !callee.fresh_splices.is_empty()),
        None,
    );
    let error_returns = error_returns(&callee.body);
    let fresh = if facts.fresh {
        fresh_surcharge(callee)
    } else {
        0
    };
    let value_offset = usize::from(!elaborated && result_of(signature) == Returned::Value);
    (fresh
        + block_cost(
            &callee.body,
            (callee, declarations),
            &facts,
            &mut BTreeSet::new(),
        )
        + structured_back_edges(&callee.body)
        + match (signature.raises(), error_returns) {
            (false, _) => error_returns,
            (true, 0) => RAISES_COST,
            (true, _) => {
                error_returns
                    + usize::from(!signature.ret_ty().is_none_type())
                    + exit_flags(&callee.body, error_returns)
            }
        })
    .saturating_sub(value_offset)
}

/// Mark each `comptime assert` of `block`, a callee's body being spliced,
/// and of its regions as spliced ([`MirInstr::ComptimeAssert`]).
fn mark_spliced_asserts(block: &mut MirBlock) {
    for instruction in &mut block.instrs {
        if let MirInstr::ComptimeAssert { spliced, .. } = &mut **instruction {
            *spliced = true;
        }
        for region in instruction_regions_mut(instruction) {
            mark_spliced_asserts(region);
        }
    }
}

/// The record of a splice of `generator`, instantiated as `callee`, into
/// a body whose registers `map` renumbers the callee's to
/// ([`MirFunction::fresh_splices`]). `addresses` holds each entry register
/// of the callee that takes an address, beside the caller's register
/// holding that address and whether it is an initializer's `out self`;
/// `removed` each address the call passed for an argument
/// `remove-unused-params` removed.
///
/// Its surcharge is its own splices' surcharges, but not the weights
/// [`fresh_surcharge`] gives a body's own splices, as the pin's count of
/// a callee's own nested splices is that of their cleaned code
/// (`W(W(a).v).v` over a `builtin` callee costs what one `W` does), but
/// for one more per splice of a `None`-returning callee into a callee
/// itself returning `None`, which the pin counts as it does a further
/// top-level splice (a `nodebug` `ncas(a)` calling a `nodebug` `cas[1](a)`
/// costs one more than `cas[1](a)` does); what
/// rebinding its compile-time parameters costs ([`binder_rebinds`]),
/// `builtin` callees and initializers included; and one for each value
/// the callee computes and stores through a parameter's address other
/// than its `out self`, the temporary the pin's uncleaned splice moves
/// into place. It touches each address the callee loads or stores
/// through, and drops each other one it takes, beside those its own fresh
/// splices touched and dropped, and keeps its own splices'
/// [`FreshSplice::register_results`], beside the caller's allocation for
/// `register_result`, the type of a register-passable initializer result.
/// It records whether the spliced code leaves an operation
/// ([`leaves_operation`]), whether that result stays a `!kgen.struct`,
/// and the constants the code holds, its own splices' included. `result`
/// is what the call takes of the callee's exit.
fn fresh_splice(
    (generator, callee, declarations): (&MirFunction, &MirFunction, &MirDeclarations),
    (addresses, removed): (&[(Reg, Reg, bool)], &[Reg]),
    map: &[Reg],
    (result, register_result): (Returned, Option<&Ty>),
) -> FreshSplice {
    let mut aliases: HashMap<u32, u32> = addresses
        .iter()
        .map(|(entry, _, _)| (entry.0, entry.0))
        .collect();
    let mut accessed = BTreeSet::new();
    let mut computed_writes = 0;
    pointer_traffic(&callee.body, &mut aliases, &mut |instruction, reg, root| {
        accessed.insert(root);
        if let MirInstr::PopStore { value, pointer } = instruction
            && *pointer == reg
            && !callee.entry_regs.contains(value)
            && addresses
                .iter()
                .any(|(entry, _, out)| entry.0 == root && !out)
        {
            computed_writes += 1;
        }
    });
    let (touched, dropped): (Vec<_>, Vec<_>) = addresses
        .iter()
        .partition(|(entry, _, _)| accessed.contains(&entry.0));
    let nested = |records: fn(&FreshSplice) -> &Vec<Reg>| {
        callee
            .fresh_splices
            .iter()
            .flat_map(records)
            .filter_map(|reg| map.get(reg.0 as usize).copied())
            .collect::<Vec<_>>()
    };
    let held = |bound: &[&(Reg, Reg, bool)]| -> Vec<Reg> {
        bound.iter().map(|(_, held, _)| *held).collect()
    };
    let out = addresses.iter().find(|(_, _, out)| *out);
    let out_self = out
        .and_then(|(entry, _, _)| callee.entry_regs.iter().position(|reg| reg == entry))
        .and_then(|at| generator.entry_regs.get(at).copied());
    let result_storage = out.filter(|_| register_result.is_some());
    let mut constants = Vec::new();
    constant_keys(&callee.body, &mut constants);
    let returns_none = result == Returned::None;
    let nested_surcharge: usize = callee
        .fresh_splices
        .iter()
        .map(|splice| splice.surcharge + usize::from(returns_none && splice.returns_none))
        .sum();
    FreshSplice {
        surcharge: nested_surcharge + binder_rebinds(generator, out_self) + computed_writes,
        register_results: [
            nested(|splice| &splice.register_results),
            result_storage
                .map(|(_, held, _)| *held)
                .into_iter()
                .collect(),
        ]
        .concat(),
        touched: [held(&touched), nested(|splice| &splice.touched)].concat(),
        dropped: [
            held(&dropped),
            removed.to_vec(),
            nested(|splice| &splice.dropped),
        ]
        .concat(),
        returns_none,
        leaves_operation: leaves_operation(
            callee,
            declarations,
            result_storage.map(|(entry, _, _)| *entry),
        ),
        opaque_result: register_result.is_some_and(|ty| !declarations.flattened_singleton(ty)),
        constants,
    }
}

/// Whether `callee`'s body, spliced, holds an operation [`block_cost`]
/// prices, beside the storage and traffic of `out_self`, its entry register
/// for a register-passable initializer result, and of its own splices'
/// register results ([`register_results`]).
fn leaves_operation(
    callee: &MirFunction,
    declarations: &MirDeclarations,
    out_self: Option<Reg>,
) -> bool {
    let facts = body_facts(callee, declarations, (false, true), out_self);
    block_cost(
        &callee.body,
        (callee, declarations),
        &facts,
        &mut BTreeSet::new(),
    ) > 0
}

/// Add to `out` the key [`block_cost`] counts each constant of `block` and
/// its regions by.
fn constant_keys(block: &MirBlock, out: &mut Vec<String>) {
    for instruction in &block.instrs {
        if let MirInstr::Const { k, .. } = &**instruction {
            out.push(format!("{k:?}"));
        }
        for region in instruction_regions(instruction) {
            constant_keys(region, out);
        }
    }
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

/// `callee` with each erased struct instance (`S[_REMOVED_ARG]`) its
/// call binds to one instance of the caller's typed as that instance, in
/// every register, parameter, and result type: a parameter's or the
/// result's stored type, which the call passes as `bindings` says, in
/// `args` and `result_ty`, an instance of the template erasing no argument
/// the erased one keeps ([`erased_instance_of`]).
///
/// The pin's `LowerLIT` makes a struct its fields' `!kgen.struct`, so the
/// erased instance and the caller's are one type and the inlined body
/// addresses the caller's storage as its own. An erased instance bound to
/// two of the caller's keeps its type, and so does one whose body holds
/// another instance of its template that the caller's does not lay out
/// alike, such as the concrete span an erased body converts to its own
/// erased one: there the erased type stands for both.
fn caller_instances<'c>(
    function: &MirFunction,
    (callee, signature): (Cow<'c, MirFunction>, Signature),
    bindings: &[ParameterBinding],
    args: &[Reg],
    result_ty: Option<&Ty>,
) -> Cow<'c, MirFunction> {
    let stored = |ty: &Ty| -> Ty {
        ty.kind()
            .address_parts()
            .map_or_else(|| ty.clone(), |(element, _)| element.clone())
    };
    let mut operands = args.iter();
    let mut bound: Vec<(Ty, Ty)> = bindings
        .iter()
        .zip(&callee.entry_regs)
        .filter_map(|(binding, entry)| {
            let concrete = if *binding == ParameterBinding::Out {
                result_ty
            } else {
                function.reg_types.get(&operands.next()?.0)
            };
            Some((callee.reg_types.get(&entry.0)?, concrete?))
        })
        .map(|(erased, concrete)| (stored(erased), stored(concrete)))
        .collect();
    if result_of(signature) == Returned::Value
        && let Some(result_ty) = result_ty
    {
        bound.push((stored(&signature.ret_ty()), stored(result_ty)));
    }
    let instances: Vec<(Ty, Ty)> = bound
        .iter()
        .filter(|(erased, concrete)| {
            erased_instance_of(erased, concrete)
                && bound.iter().all(|(other, instance)| {
                    erase_origins(other) != erase_origins(erased)
                        || erase_origins(instance) == erase_origins(concrete)
                })
                && !callee
                    .reg_types
                    .values()
                    .any(|ty| mentions(ty, &|held| other_instance(held, erased, concrete)))
        })
        .cloned()
        .collect();
    if instances.is_empty() {
        return callee;
    }
    let mut rewrite = CallerInstances(instances);
    let mut retyped = callee.into_owned();
    let retype = |ty: &mut Ty| {
        if let Ok(rewritten) = rewrite_ty(ty, &mut rewrite) {
            *ty = rewritten;
        }
    };
    retyped.reg_types.values_mut().for_each(retype);
    Cow::Owned(retyped)
}

/// `generator`, the lowered body of `name` so declared (`full` before
/// its removed arguments went, whose receiver the call passes), with its
/// compile-time parameters bound at the call defining `dest` and passing
/// `args` and `compile_time` in `function`, made in
/// `caller` by a pass admitting callees by `admission` ([`instantiated`]):
/// its own to the call's arguments, and its struct's to the type of the
/// receiver, the call's spelled `receiver` when it passes none (the
/// `_REMOVED_ARG` clone of a method that removed its receiver, as
/// upstream's `k3(q::Holder)_REMOVED_ARG()`), or of the constructed value,
/// beside the instance's declaration. The generator itself when it
/// declares none; `None` when the binding keeps the call.
fn instance<'c, 'd>(
    function: &MirFunction,
    (name, generator, declaration, full): (
        &str,
        &'c MirFunction,
        &'d MirFunctionDeclaration,
        &MirFunctionDeclaration,
    ),
    (result_ty, args, compile_time, receiver): (Option<&Ty>, &[Reg], &[TyArg], Option<&Ty>),
    (declarations, admission, caller): (&MirDeclarations, Admission, &str),
) -> Option<(Cow<'c, MirFunction>, Cow<'d, MirFunctionDeclaration>)> {
    let spelled = receiver.map(|ty| (peel_refs(ty), nominal_parts(peel_refs(ty))));
    let owner_ty = if let Some((ty, _)) = spelled {
        Some(ty)
    } else if passes_receiver(full) {
        let receiver = function.reg_types.get(&args.first()?.0)?;
        Some(match receiver.kind() {
            TyKind::KgenPointer { element, .. } => element,
            _ => peel_refs(receiver),
        })
    } else if mojito_symbol::symbol::is_initializer_symbol(name) {
        Some(
            mojito_mir::mir::returns_out_self(name, declaration)
                .then_some(result_ty)
                .flatten()?,
        )
    } else {
        None
    };
    // An initializer takes no receiver: its owner is the struct its
    // `out self` result declares.
    let template = match spelled {
        Some((_, parts)) => parts.map(|(template, _)| template),
        None if !passes_receiver(full) && mojito_mir::mir::returns_out_self(name, declaration) => {
            nominal_parts(&declaration.ret_ty).map(|(template, _)| template)
        }
        None => None,
    };
    let owner = match owner_ty
        .map(|ty| owner_instance(admission, caller, (generator, template), ty, declarations))
    {
        Some(Some(Owner::Applied(owner))) => Some(owner),
        Some(Some(Owner::Unbound)) | None => None,
        Some(None) => return None,
    };
    instantiated(
        generator,
        declaration,
        owner.as_ref(),
        &Arguments { compile_time },
        (declarations, caller),
    )
}

/// The direct `call` the call-shaped `instruction` of `function` is, as
/// upstream emits each as a `kgen.call` of its callee: a resolved method
/// call's of the method, its receiver operand 0; a checked subscript read's
/// of its accessor and a subscript store's of its setter, the receiver
/// operand 0 and the indexes, and the store's value, in the callee's layout,
/// the store's `None` result a fresh register of `function`'s; and a call
/// through a closure the caller makes ([`CallerBody::closures`]), of the
/// function it names. `None` for any other instruction, a method call
/// adapting the reference its method returns or a subscript read taking
/// one as a value, and a method call of a callee taking no receiver.
fn direct_call(
    function: &mut MirFunction,
    instruction: &MirInstr,
    declarations: &MirDeclarations,
    facts: &CallerBody,
) -> Option<MirInstr> {
    let mut call = instruction.clone();
    match &call {
        MirInstr::MethodCall { .. } => {}
        MirInstr::Index {
            dest,
            call: Some(accessor),
            intrinsic: None,
            ..
        }
        | MirInstr::MultiIndex {
            dest,
            call: Some(accessor),
            ..
        } => {
            let declared = declarations.function(&accessor.target)?;
            let value = !is_address(function.reg_types.get(&dest.0)?);
            if declared.returns_reference && value
                || !subscript_read_call(&mut call, &declared.call_layout())
            {
                return None;
            }
        }
        MirInstr::MultiSet {
            receiver,
            call: setter,
            ..
        } => {
            let declared = declarations.function(&setter.target)?;
            let span = function
                .spans
                .0
                .get(&receiver.0)
                .map(|(span, _)| span.clone());
            let dest = fresh_register(function, Ty::none(), span.as_ref());
            if !subscript_store_call(&mut call, dest, &declared.call_layout()) {
                return None;
            }
        }
        MirInstr::CallIndirect {
            dest,
            callee,
            raises,
            args,
            capture_accesses,
            param_arg_regs,
            instantiated_args,
            spread,
            ..
        } if capture_accesses.is_empty() => {
            return Some(MirInstr::Call {
                dest: *dest,
                func: FuncRef::named(facts.closures.get(&callee.0)?),
                raises: raises.clone(),
                args: args.clone(),
                capture_accesses: Vec::new(),
                param_arg_regs: param_arg_regs.clone(),
                receiver: None,
                instantiated_args: instantiated_args.clone(),
                spread: *spread,
                result: None,
            });
        }
        _ => return None,
    }
    let MirInstr::MethodCall {
        dest,
        recv,
        resolved: Some(target),
        raises,
        result_adapter: None,
        args,
        capture_accesses,
        param_arg_regs,
        instantiated_args,
        spread,
        ..
    } = call
    else {
        return None;
    };
    passes_receiver(declarations.function(target.as_str())?).then(|| MirInstr::Call {
        dest,
        func: FuncRef(target),
        raises,
        args: std::iter::once(recv).chain(args).collect(),
        capture_accesses,
        param_arg_regs,
        receiver: None,
        instantiated_args,
        spread: spread.map(|position| position + 1),
        result: None,
    })
}

/// [`inline_call`] over every call of `block` and its regions, the regions
/// of an instruction before the instruction itself, `loop_binders` holding
/// the binders of the `comptime for` loops enclosing `block`; returns
/// whether it inlined one.
fn inline_in_block(
    function: &mut MirFunction,
    block: &mut MirBlock,
    pass: (&MirDeclarations, &Callees<'_>, Admission),
    (caller, loop_binders, facts): (&str, &mut Vec<ParamId>, &CallerBody),
) -> bool {
    let mut changed = false;
    let mut index = 0;
    // After elaboration the spliced body is skipped: the callee's own calls
    // were decided when it was processed.
    let resumed = usize::from(matches!(pass.2, Admission::Automatic { .. }));
    while index < block.instrs.len() {
        if let MirInstr::ComptimeFor {
            binder,
            body,
            orelse,
            ..
        } = &mut *block.instrs[index]
        {
            loop_binders.push(binder.id.clone());
            changed |= inline_in_block(function, body, pass, (caller, loop_binders, facts));
            loop_binders.pop();
            changed |= inline_in_block(function, orelse, pass, (caller, loop_binders, facts));
        } else {
            for region in instruction_regions_mut(&mut block.instrs[index]) {
                changed |= inline_in_block(function, region, pass, (caller, loop_binders, facts));
            }
        }
        match inline_call(function, block, index, pass, (caller, loop_binders, facts)) {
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
/// `!kgen.pointer`. A returned reference's defining call or subscript
/// records the call's reference as its result too
/// ([`retype_reference_results`]).
fn retype_returned(function: &mut MirFunction, block: &mut MirBlock, ty: &Ty, reference: bool) {
    let erased = erase_origins(ty);
    let mut returned = Vec::new();
    references_and_returns(block, &mut HashMap::new(), &mut returned);
    carried_values(block, &mut returned);
    for &reg in &returned {
        if let Some(own) = function.reg_types.get_mut(&reg.0)
            && own != ty
            && (reference || erase_origins(own) == erased)
        {
            *own = ty.clone();
        }
    }
    if reference {
        retype_reference_results(block, &returned, ty);
    }
}

/// Whether `held` is an instance of the template of `erased` other than
/// `erased` and `concrete`, origins aside, that `concrete` does not
/// specialize ([`erased_instance_of`]).
fn other_instance(held: &Ty, erased: &Ty, concrete: &Ty) -> bool {
    let template = |ty: &Ty| {
        ty.kind()
            .as_non_simd_struct()
            .map(|(name, _)| struct_template(name.as_str()).to_string())
    };
    let held_origins = erase_origins(held);
    template(held).is_some_and(|name| Some(name) == template(erased))
        && held_origins != erase_origins(erased)
        && held_origins != erase_origins(concrete)
        && !erased_instance_of(held, concrete)
}

/// The rewrite of each erased struct instance a call binds to its
/// caller's instance ([`caller_instances`]), wherever a type holds it: the
/// caller's instance itself, or at the occurrence's own origins where
/// those are not the bound one's.
struct CallerInstances(Vec<(Ty, Ty)>);

impl TyRewrite for CallerInstances {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        let (_, origins) = ty.kind().as_non_simd_struct()?;
        if let Some((_, concrete)) = self.0.iter().find(|(erased, _)| erased == ty) {
            return Some(concrete.clone());
        }
        let erased = erase_origins(ty);
        let (_, concrete) = self
            .0
            .iter()
            .find(|(bound, _)| erase_origins(bound) == erased)?;
        let (name, arguments) = concrete
            .kind()
            .as_non_simd_struct()
            .filter(|(_, arguments)| arguments.len() == origins.len())?;
        let arguments = arguments
            .iter()
            .zip(origins)
            .map(|(argument, own)| match own {
                TyArg::Origin(..) => own.clone(),
                _ => argument.clone(),
            })
            .collect();
        Some(concrete.reusing(TyKind::Struct(name.clone(), arguments)))
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(expr.clone())
    }

    fn visits_closed(&self) -> bool {
        true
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

/// What [`CallerBody::of`] gathers from a body: each capture-free
/// closure's register and the function it names, each register's stores
/// as a pointer (its one stored value, `None` when stored more often), each
/// load's pointer, each register read otherwise, and each pointer
/// conversion's or bitcast's operand.
#[derive(Default)]
struct ClosureWalk {
    made: HashMap<u32, String>,
    stores: HashMap<u32, Option<u32>>,
    loads: HashMap<u32, u32>,
    escaped: HashSet<u32>,
    conversions: HashMap<u32, Reg>,
}

impl ClosureWalk {
    fn block(&mut self, block: &MirBlock) {
        for instruction in &block.instrs {
            for region in instruction_regions(instruction) {
                self.block(region);
            }
            match &**instruction {
                MirInstr::MakeClosure {
                    dest,
                    function,
                    captures,
                    captured,
                    arguments,
                } if captures.is_empty() && captured.is_empty() && arguments.is_empty() => {
                    self.made.insert(dest.0, function.to_string());
                }
                MirInstr::PopStore { value, pointer } => {
                    self.stores
                        .entry(pointer.0)
                        .and_modify(|stored| *stored = None)
                        .or_insert(Some(value.0));
                    self.escaped.insert(value.0);
                }
                MirInstr::PopLoad { dest, pointer } => {
                    self.loads.insert(dest.0, pointer.0);
                }
                MirInstr::PointerConvert { dest, value }
                | MirInstr::PointerBitcast { dest, value } => {
                    self.conversions.insert(dest.0, *value);
                    self.escaped.insert(value.0);
                }
                _ => {
                    let mut operands = Vec::new();
                    instruction_operand_regs(instruction, &mut operands);
                    self.escaped.extend(operands.iter().map(|reg| reg.0));
                }
            }
        }
        self.escaped
            .extend(terminator_regs(&block.term).iter().map(|reg| reg.0));
    }
}

/// Whether a value of `ty` is an address: a `!kgen.pointer` or a
/// `!lit.ref`, which a call passes as the address it holds.
fn is_address(ty: &Ty) -> bool {
    matches!(ty.kind(), TyKind::KgenPointer { .. } | TyKind::Ref(_))
}

/// The error region of the raising call whose flag is `flag`, taken out
/// of `after`, the instructions past the call, when each raise of `body`,
/// the body inlined at the call, can take it in place, as upstream's
/// inlined raise leaves its scope for the handler the call's error edge
/// names: the `if` on the flag opens `after`, past the lifetime markers
/// that end or start allocations on both of the call's paths, which the
/// region then opens with as well; nothing else there or in `term`, the
/// block's terminator, reads the flag; and the region leaves by its own
/// raise alone, naming no `try` of `body`, whose tries would take it.
fn raised_in_place(
    after: &mut Vec<MirOp>,
    term: &MirTerm,
    flag: Reg,
    body: &MirBlock,
) -> Option<MirBlock> {
    let edge = after
        .iter()
        .position(|instruction| mojito_mir::mir::lifetime_marker_values(instruction).is_none())?;
    let Some(MirInstr::If {
        results,
        cond,
        then,
        elifs,
        orelse,
        ..
    }) = after.get(edge).map(|op| &op.instr)
    else {
        return None;
    };
    let mut body_tries = Vec::new();
    try_labels(body, &mut body_tries);
    let placeable = *cond == flag
        && results.is_empty()
        && elifs.is_empty()
        && orelse.instrs.is_empty()
        && matches!(&orelse.term, MirTerm::Yield(values) if values.is_empty())
        && matches!(then.term, MirTerm::TryRaise { .. } | MirTerm::ErrorReturn)
        && leaves_by_raise(then, &body_tries)
        && !after[edge + 1..]
            .iter()
            .any(|instruction| instruction_reads(instruction, flag))
        && !terminator_regs(term).contains(&flag);
    if !placeable {
        return None;
    }
    let mut markers = after[..edge].to_vec();
    match after.remove(edge).instr {
        MirInstr::If { mut then, .. } => {
            markers.append(&mut then.instrs);
            then.instrs = markers;
            Some(*then)
        }
        _ => None,
    }
}

/// Remove the allocation defining `slot` from `block` and its regions,
/// and every lifetime marker's mention of it.
fn remove_allocation(block: &mut MirBlock, slot: Reg) {
    block.instrs.retain(
        |instruction| !matches!(&**instruction, MirInstr::StackAllocation { dest, .. } if *dest == slot),
    );
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            remove_allocation(region, slot);
        }
    }
    mojito_mir::mir::erase_lifetime_markers(block, &|value| value == slot);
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

/// The key [`block_cost`] counts the null reference an empty
/// `VariadicList` is built over by, one constant however many lists share
/// it.
const NULL_REFERENCE: &str = "null reference";

/// What a `not` costs at the pin: what a spliced `Bool.__invert__`
/// holds, a `pop.simd.xor` of the operand and a `#kgen.simd<true>`, so
/// `sinkb(not b)` and `sinkb(~b)` cost the same there, and `sinkb(not (x
/// != x))` two more than `sinkb(x != x)`, whose `SIMD.__ne__` holds one.
const NOT_COST: usize = 2;

/// What the instructions of `block`, a body of `callee`, and its regions
/// cost ([`inline_cost`]), beside `facts`, what the pricing reads of
/// `callee`'s body, and `constants`, the constant values counted so far.
fn block_cost(
    block: &MirBlock,
    callee: (&MirFunction, &MirDeclarations),
    facts: &BodyFacts,
    constants: &mut BTreeSet<String>,
) -> usize {
    let error_slot = callee.0.error_slot.and_then(ErrorSlot::address);
    block
        .instrs
        .iter()
        .map(|instruction| {
            let own = match &**instruction {
                MirInstr::StackAllocation { dest, .. } | MirInstr::StructGep { dest, .. }
                    if facts.register_results.contains(&dest.0) =>
                {
                    0
                }
                MirInstr::PopLoad { pointer, .. } | MirInstr::PopStore { pointer, .. }
                    if facts.register_results.contains(&pointer.0) =>
                {
                    0
                }
                MirInstr::StackAllocation { dest, .. }
                    if facts.result_slots.contains_key(&dest.0) =>
                {
                    0
                }
                MirInstr::PopLoad { pointer, .. }
                    if facts.result_slots.contains_key(&pointer.0) =>
                {
                    0
                }
                MirInstr::StackAllocation { dest, .. } if facts.untouched.contains(&dest.0) => 0,
                MirInstr::StackAllocation { dest, .. } if facts.allocations.contains(&dest.0) => 1,
                MirInstr::StackAllocLifetimeStart { values } => {
                    LIFETIME_START_COST
                        * usize::from(values.iter().any(|value| facts.priced(*value)))
                }
                MirInstr::StackAllocLifetimeEnd { values } => {
                    LIFETIME_END_COST * usize::from(values.iter().any(|value| facts.priced(*value)))
                }
                MirInstr::StackAllocation { dest, .. } if Some(*dest) == error_slot => 0,
                MirInstr::PopLoad { pointer, .. } | MirInstr::PopStore { pointer, .. }
                    if facts.untouched.contains(&pointer.0) =>
                {
                    0
                }
                MirInstr::ComptimeAssert { value, message, .. } if !facts.elaborated => {
                    usize::from(
                        (facts.fresh && closed_condition(value) || open_condition(value))
                            && !verifier_assert(message.as_ref()),
                    )
                }
                MirInstr::StackAllocation { dest, .. } if facts.empty_lists.contains(&dest.0) => {
                    usize::from(constants.insert(NULL_REFERENCE.to_owned()))
                }
                MirInstr::PopStore { pointer, .. } if facts.empty_lists.contains(&pointer.0) => 0,
                MirInstr::PopStore { value, pointer }
                    if (facts.error_slots.contains(&pointer.0)
                        || facts.owned_temporaries.contains(&pointer.0))
                        && facts.in_place.contains(&value.0) =>
                {
                    0
                }
                MirInstr::Const { k, .. } => usize::from(constants.insert(format!("{k:?}"))),
                MirInstr::UnOp {
                    op: PrefixOp::Not, ..
                } => NOT_COST,
                MirInstr::MakeStruct { dest, .. } if variadic_list(callee.0, *dest) => {
                    VARIADIC_LIST_COST
                }
                MirInstr::MakeStruct { dest, .. } => match pack_elements(callee.0, *dest) {
                    Some(0) => VARIADIC_PACK_COST,
                    Some(_) => VARIADIC_PACK_COST + PACK_ELEMENTS_COST,
                    None if flattened_singleton(callee, *dest) => 0,
                    None => 1,
                },
                MirInstr::GetField { base, .. } if flattened_singleton(callee, *base) => 0,
                MirInstr::GetField { base, .. } | MirInstr::StructExtract { base, .. }
                    if facts.located.contains(&base.0) =>
                {
                    0
                }
                MirInstr::SourceLoc { .. }
                | MirInstr::PointerConvert { .. }
                | MirInstr::PointerBitcast { .. }
                | MirInstr::ComptimeAssert { .. }
                | MirInstr::Match { .. } => 0,
                MirInstr::ComptimeIf { arms, orelse, .. } => {
                    1 + arms.iter().map(arm_exit_cost).sum::<usize>() + arm_exit_cost(orelse)
                }
                MirInstr::ComptimeFor { .. } => 1,
                MirInstr::Try { .. } => TRY_COST,
                MirInstr::If {
                    then,
                    elifs,
                    orelse,
                    ..
                } => {
                    1 + elifs.len()
                        + arm_exit_cost(then)
                        + elifs
                            .iter()
                            .map(|elif| arm_exit_cost(&elif.then))
                            .sum::<usize>()
                        + arm_exit_cost(orelse)
                }
                _ => 1,
            };
            let regions = match &**instruction {
                MirInstr::ComptimeFor { body, orelse, .. } => {
                    COMPTIME_FOR_ITERATIONS
                        * (block_cost(body, callee, facts, &mut BTreeSet::new())
                            + arm_exit_cost(body))
                        + block_cost(orelse, callee, facts, &mut BTreeSet::new())
                }
                MirInstr::ComptimeIf { .. } => instruction_regions(instruction)
                    .into_iter()
                    .map(|region| block_cost(region, callee, facts, &mut BTreeSet::new()))
                    .sum(),
                _ => instruction_regions(instruction)
                    .into_iter()
                    .map(|region| block_cost(region, callee, facts, constants))
                    .sum(),
            };
            own + raise_edge_cost(instruction, facts)
                + owned_temporaries_cost(instruction, callee, facts)
                + regions
        })
        .sum()
}

/// What the terminator ending `arm`, an arm of an `if` or `comptime if` or
/// a `comptime for`'s body, costs ([`inline_cost`]).
const fn arm_exit_cost(arm: &MirBlock) -> usize {
    match arm.term {
        MirTerm::ErrorReturn | MirTerm::Continue { .. } | MirTerm::ComptimeContinue(_) => 0,
        _ => 1,
    }
}

/// What `instruction` costs for its raise edge, beyond its call and the
/// `if` on its flag ([`inline_cost`]): [`RAISING_CALL_COST`], and one more
/// when the body reads its result, the value its result slot holds for a
/// call passing one.
fn raise_edge_cost(instruction: &MirInstr, facts: &BodyFacts) -> usize {
    instruction.raise_edge().map_or(0, |raises| {
        let mut results = Vec::new();
        instruction_result_regs(instruction, &mut results);
        if let MirInstr::Call {
            result: Some(slot), ..
        } = instruction
        {
            results.extend(facts.result_value(*slot));
        }
        RAISING_CALL_COST
            + usize::from(
                results
                    .iter()
                    .any(|result| *result != raises.flag && facts.reads.contains(&result.0)),
            )
    })
}

/// What the temporaries upstream's caller materializes for the owned
/// operands of `instruction`, an instruction of `callee`, cost
/// ([`inline_cost`]).
fn owned_temporaries_cost(
    instruction: &MirInstr,
    (callee, declarations): (&MirFunction, &MirDeclarations),
    facts: &BodyFacts,
) -> usize {
    owned_operands(instruction, callee, declarations)
        .into_iter()
        .filter(|operand| {
            let ty = callee.reg_types.get(&operand.0);
            !ty.is_some_and(is_address)
                && (!facts.elaborated || ty.is_none_or(|ty| !declarations.register_passable(ty)))
        })
        .map(|operand| OWNED_TEMPORARY_COST - usize::from(facts.in_place.contains(&operand.0)))
        .sum()
}

/// Add to `reads` the number of every register `block` and its regions
/// read, terminators included.
fn read_registers(block: &MirBlock, reads: &mut BTreeSet<u32>) {
    let mut operands = Vec::new();
    for instruction in &block.instrs {
        instruction_operand_regs(instruction, &mut operands);
        for region in instruction_regions(instruction) {
            read_registers(region, reads);
        }
    }
    operands.extend(terminator_regs(&block.term));
    reads.extend(operands.into_iter().map(|reg| reg.0));
}

/// How many raises out of the function `block` and its regions hold:
/// upstream's `lit.error_return`s.
fn error_returns(block: &MirBlock) -> usize {
    usize::from(matches!(block.term, MirTerm::ErrorReturn))
        + block
            .instrs
            .iter()
            .flat_map(|op| instruction_regions(op))
            .map(error_returns)
            .sum::<usize>()
}

/// Add to `out` the result of each direct call of `block` and its regions,
/// a body of `callee`, whose type is not register-passable, except in a
/// raising instruction's error region: upstream's call takes such a
/// result's storage as its `ByRefResult` argument, so a `raise` of it
/// stores into the error slot in place, while the conversion of an error
/// a call raises builds the converted error first and then stores it. A
/// call passing its result slot ([`result_slot_values`]) has the value
/// the slot holds as its result.
fn in_place_results(
    block: &MirBlock,
    (callee, declarations): (&MirFunction, &MirDeclarations),
    result_slots: &HashMap<u32, Option<Reg>>,
    out: &mut BTreeSet<u32>,
) {
    let mut flags = BTreeSet::new();
    for instruction in &block.instrs {
        if let MirInstr::Call { dest, result, .. } = &**instruction {
            let value = result.map_or(Some(*dest), |slot| {
                result_slots.get(&slot.0).copied().flatten()
            });
            out.extend(
                value
                    .filter(|value| {
                        callee
                            .reg_types
                            .get(&value.0)
                            .is_some_and(|ty| !declarations.register_passable(ty))
                    })
                    .map(|value| value.0),
            );
        }
        if matches!(&**instruction, MirInstr::If { cond, .. } if flags.contains(&cond.0)) {
            continue;
        }
        if let Some(raises) = instruction.raise_edge() {
            flags.insert(raises.flag.0);
        }
        for region in instruction_regions(instruction) {
            in_place_results(region, (callee, declarations), result_slots, out);
        }
    }
}

/// Add to `out` each allocation of `callee` whose address, converted, a
/// call passes as an owned operand: the temporary `lower-arg-conventions`
/// stores an operand `mir::owned_in_memory` keeps in memory into. Upstream's
/// call writes a memory-only result straight into the `owned_in_mem`
/// temporary it passes, so storing an in-place result there costs nothing.
fn owned_temporaries(
    callee: &MirFunction,
    declarations: &MirDeclarations,
    out: &mut BTreeSet<u32>,
) {
    let mut conversions = HashMap::new();
    let mut operands = Vec::new();
    collect_owned_addresses(
        &callee.body,
        callee,
        declarations,
        &mut conversions,
        &mut operands,
    );
    out.extend(
        operands
            .into_iter()
            .filter_map(|operand| conversions.get(&operand).copied()),
    );
}

/// [`owned_temporaries`]' walk of `block` and its regions: each pointer
/// conversion's source by its result into `conversions`, and each owned
/// operand of a call that is an address into `operands`.
fn collect_owned_addresses(
    block: &MirBlock,
    callee: &MirFunction,
    declarations: &MirDeclarations,
    conversions: &mut HashMap<u32, u32>,
    operands: &mut Vec<u32>,
) {
    for instruction in &block.instrs {
        if let MirInstr::PointerConvert { dest, value } = &**instruction {
            conversions.insert(dest.0, value.0);
        }
        operands.extend(
            owned_operands(instruction, callee, declarations)
                .into_iter()
                .filter(|operand| callee.reg_types.get(&operand.0).is_some_and(is_address))
                .map(|operand| operand.0),
        );
        for region in instruction_regions(instruction) {
            collect_owned_addresses(region, callee, declarations, conversions, operands);
        }
    }
}

/// How many of the `true` and `false` flags a raising body's exits return
/// stay at the pin, beside the `raises` out of its body.
///
/// Upstream's raise out of a function is `hlcf.return %true` and its
/// normal return `hlcf.return %false`. `HoistConditionalReturn` moves the
/// code after an `if` whose one arm raises into its other, yielding arm,
/// which the function's own return then ends; the `if` yields the flag,
/// and `IfYieldSelect` folds a two-armed one yielding `true` and `false`
/// to its condition. When each raise ends an arm of such an `if` directly
/// in the body, the innermost one folds and the rest yield `true` beside
/// an inner condition, so one flag stays for two or more and none for
/// one. A raise anywhere else keeps both.
fn exit_flags(body: &MirBlock, raises: usize) -> usize {
    let exits = body
        .instrs
        .iter()
        .filter(|instruction| {
            matches!(&***instruction, MirInstr::If { then, elifs, orelse, .. }
                if elifs.is_empty()
                    && matches!(
                        (&then.term, &orelse.term),
                        (MirTerm::ErrorReturn, MirTerm::Yield(_))
                            | (MirTerm::Yield(_), MirTerm::ErrorReturn)
                    )
                    && error_returns(then) + error_returns(orelse) == 1)
        })
        .count();
    match exits {
        _ if exits != raises => 2,
        0 | 1 => 0,
        _ => 1,
    }
}

/// What [`block_cost`] reads of the body it prices beside its
/// instructions.
#[derive(Default)]
struct BodyFacts {
    /// The body's [`source_loc_values`].
    located: BTreeSet<u32>,
    /// The number of every register the body reads, terminators included.
    reads: BTreeSet<u32>,
    /// The allocations of the body other than a `try`'s or the function's
    /// error slot and an empty list's array ([`allocation_addresses`]).
    allocations: BTreeSet<u32>,
    /// The registers addressing the zero-size array an empty
    /// `VariadicList` is built over.
    empty_lists: BTreeSet<u32>,
    /// The addresses of the function's and each `try` handler's error
    /// slot.
    error_slots: BTreeSet<u32>,
    /// The results a call returns in memory ([`in_place_results`]).
    in_place: BTreeSet<u32>,
    /// Each result slot a call passes, by the value loaded from it
    /// ([`result_slot_values`]).
    result_slots: HashMap<u32, Option<Reg>>,
    /// The temporaries `lower-arg-conventions` stores an owned operand
    /// into, whose address the call passes ([`owned_temporaries`]).
    owned_temporaries: BTreeSet<u32>,
    /// Whether the body is an instance `LowerArgConventions` has run
    /// over.
    elaborated: bool,
    /// Whether the body holds bodies spliced since its last `mem-2-reg`
    /// ([`MirFunction::fresh_splices`]), priced before elaboration.
    fresh: bool,
    /// The body's allocations no fresh splice touches, which a `mem-2-reg`
    /// would promote, and the pointer conversions of each
    /// ([`untouched_slots`]).
    untouched: BTreeSet<u32>,
    /// The allocations of a register-passable initializer result a fresh
    /// splice built, and the addresses into each, which upstream's splice
    /// does not hold ([`register_results`]).
    register_results: BTreeSet<u32>,
}

impl BodyFacts {
    /// Whether the allocation `value` is priced with its lifetime
    /// markers: a variable whose address escapes, which upstream declares
    /// by `lit.var.decl`, but no error slot, empty list, untouched slot,
    /// or register-passable initializer result.
    fn priced(&self, value: Reg) -> bool {
        self.allocations.contains(&value.0)
            && !self.untouched.contains(&value.0)
            && !self.register_results.contains(&value.0)
            && !self.result_slots.contains_key(&value.0)
    }

    /// The value the result slot `slot` holds once its call returns.
    fn result_value(&self, slot: Reg) -> Option<Reg> {
        self.result_slots.get(&slot.0).copied().flatten()
    }
}

/// What [`inline_cost`] reads of `callee`'s body, `elaborated` or not and
/// `fresh` or not ([`BodyFacts`]), `out_self` holding the entry register
/// of a register-passable initializer result whose storage and traffic
/// count nothing, as a fresh splice's ([`register_results`]).
fn body_facts(
    callee: &MirFunction,
    declarations: &MirDeclarations,
    (elaborated, fresh): (bool, bool),
    out_self: Option<Reg>,
) -> BodyFacts {
    let mut facts = BodyFacts {
        elaborated,
        fresh,
        ..BodyFacts::default()
    };
    source_loc_values(&callee.body, &mut facts.located);
    read_registers(&callee.body, &mut facts.reads);
    let mut error_slots: Vec<Reg> = callee
        .error_slot
        .and_then(ErrorSlot::address)
        .into_iter()
        .collect();
    handler_error_slots(&callee.body, &mut error_slots);
    allocation_addresses(&callee.body, callee, &error_slots, &mut facts);
    facts.error_slots = error_slots.iter().map(|slot| slot.0).collect();
    result_slot_values(&callee.body, &mut facts.result_slots);
    in_place_results(
        &callee.body,
        (callee, declarations),
        &facts.result_slots,
        &mut facts.in_place,
    );
    owned_temporaries(callee, declarations, &mut facts.owned_temporaries);
    if facts.fresh {
        untouched_slots(callee, &mut facts);
        register_results(callee, out_self, &mut facts);
    }
    facts
}

/// Add to `facts` each allocation of `block` and its regions, a register
/// of `callee`, but the `error_slots`: one of a zero-size array of
/// references, the array an empty `VariadicList` is built over, to
/// [`BodyFacts::empty_lists`] with each pointer conversion or bitcast of
/// it, any other to [`BodyFacts::allocations`].
///
/// An allocation the body's cleanup leaves is a variable whose address
/// escapes, which upstream declares by `lit.var.decl`; upstream passes an
/// empty list a null reference instead of an array.
fn allocation_addresses(
    block: &MirBlock,
    callee: &MirFunction,
    error_slots: &[Reg],
    facts: &mut BodyFacts,
) {
    for instruction in &block.instrs {
        match &**instruction {
            MirInstr::StackAllocation { dest, .. } if !error_slots.contains(dest) => {
                if empty_reference_array(callee, *dest) {
                    facts.empty_lists.insert(dest.0);
                } else {
                    facts.allocations.insert(dest.0);
                }
            }
            MirInstr::PointerConvert { dest, value } | MirInstr::PointerBitcast { dest, value }
                if facts.empty_lists.contains(&value.0) =>
            {
                facts.empty_lists.insert(dest.0);
            }
            _ => {}
        }
        for region in instruction_regions(instruction) {
            allocation_addresses(region, callee, error_slots, facts);
        }
    }
}

/// Add to `out` each result slot a call of `block` and its regions passes,
/// by the value loaded from it: the storage upstream's caller passes as
/// the `byref_result` operand, which holds the result in place, so the
/// slot, its lifetime, and the load cost nothing beyond the call, as a
/// call returning the value costs.
fn result_slot_values(block: &MirBlock, out: &mut HashMap<u32, Option<Reg>>) {
    for instruction in &block.instrs {
        match &**instruction {
            MirInstr::Call {
                result: Some(slot), ..
            } => {
                out.entry(slot.0).or_insert(None);
            }
            MirInstr::PopLoad { dest, pointer } => {
                if let Some(value) = out.get_mut(&pointer.0) {
                    value.get_or_insert(*dest);
                }
            }
            _ => {}
        }
        for region in instruction_regions(instruction) {
            result_slot_values(region, out);
        }
    }
}

/// Add to `out` the address of the error slot of every handler of every
/// `try` of `block` and its regions.
fn handler_error_slots(block: &MirBlock, out: &mut Vec<Reg>) {
    for instruction in &block.instrs {
        if let MirInstr::Try { handlers, .. } = &**instruction {
            out.extend(
                handlers
                    .iter()
                    .filter_map(|handler| handler.error.and_then(ErrorSlot::address)),
            );
        }
        for region in instruction_regions(instruction) {
            handler_error_slots(region, out);
        }
    }
}

/// Whether `reg` of `callee` addresses a zero-size `!pop.array` of
/// references.
fn empty_reference_array(callee: &MirFunction, reg: Reg) -> bool {
    callee.reg_types.get(&reg.0).is_some_and(|ty| {
        matches!(ty.kind(), TyKind::KgenPointer { element, .. }
            if matches!(element.kind(), TyKind::PopArray { size: ArraySize::Known(0), element }
                if matches!(element.kind(), TyKind::Ref(_))))
    })
}

/// Whether `reg` of `callee` holds a `VariadicList`.
fn variadic_list(callee: &MirFunction, reg: Reg) -> bool {
    callee
        .reg_types
        .get(&reg.0)
        .is_some_and(|ty| variadic_list_element(ty.kind()).is_some())
}

/// How many elements the `!lit.ref.pack` `reg` of `callee` holds, `None`
/// when it holds no reference pack.
fn pack_elements(callee: &MirFunction, reg: Reg) -> Option<usize> {
    callee.reg_types.get(&reg.0).and_then(|ty| match ty.kind() {
        TyKind::LitRefPack { elements, .. } => Some(elements.len()),
        _ => None,
    })
}

/// Add to `located` the number of each register of `block` and its
/// regions holding a `kgen.source_loc`'s tuple or its `storage`: the
/// values upstream's op gives as its three results, so no operation reads
/// them apart.
fn source_loc_values(block: &MirBlock, located: &mut BTreeSet<u32>) {
    for instruction in &block.instrs {
        match &**instruction {
            MirInstr::SourceLoc { dest, .. } => {
                located.insert(dest.0);
            }
            MirInstr::GetField { dest, base, .. } if located.contains(&base.0) => {
                located.insert(dest.0);
            }
            _ => {}
        }
        for region in instruction_regions(instruction) {
            source_loc_values(region, located);
        }
    }
}

/// Whether `reg` of `callee` holds a value upstream's `LowerLIT` replaces
/// by its one field ([`MirDeclarations::flattened_singleton`]), so its
/// creation and field read are no operation there. Any other struct of one
/// field, register-passable or not, stays a `!kgen.struct` whose creation
/// and field read each cost one.
fn flattened_singleton((callee, declarations): (&MirFunction, &MirDeclarations), reg: Reg) -> bool {
    callee
        .reg_types
        .get(&reg.0)
        .is_some_and(|ty| declarations.flattened_singleton(ty))
}

/// Add to `out` the label of every `try` of `block` and its regions.
fn try_labels(block: &MirBlock, out: &mut Vec<TryLabel>) {
    for instruction in &block.instrs {
        if let MirInstr::Try { label, .. } = &**instruction {
            out.push(*label);
        }
        for region in instruction_regions(instruction) {
            try_labels(region, out);
        }
    }
}

/// Whether `block` and its regions leave only by a raise naming none of
/// `tries`, and by no `return`, `break`, or `continue`, so a raise of an
/// inlined body may end in it whatever loops and tries enclose the raise.
fn leaves_by_raise(block: &MirBlock, tries: &[TryLabel]) -> bool {
    let own = match &block.term {
        MirTerm::TryRaise { label, .. } => !tries.contains(label),
        MirTerm::Return(_) | MirTerm::Break { .. } | MirTerm::Continue { .. } => false,
        _ => true,
    };
    own && block
        .instrs
        .iter()
        .flat_map(|op| instruction_regions(op))
        .all(|region| leaves_by_raise(region, tries))
}

/// Whether `instruction` or its regions read `reg`.
fn instruction_reads(instruction: &MirInstr, reg: Reg) -> bool {
    let mut reads = Vec::new();
    instruction_operand_regs(instruction, &mut reads);
    reads.contains(&reg)
        || instruction_regions(instruction).into_iter().any(|region| {
            terminator_regs(&region.term).contains(&reg)
                || region
                    .instrs
                    .iter()
                    .any(|instruction| instruction_reads(instruction, reg))
        })
}

/// What the bodies spliced into `function` since its last `mem-2-reg`
/// cost at the pin beyond their instructions here: each splice's own
/// [`FreshSplice::surcharge`], its [`splice_weight`], and one for each
/// copy of a constant beyond the first that the splices left, as each
/// uncleaned splice holds its own (`sinkb(~b)` three times costs two more
/// than three `pop.simd.xor`s with one `true`). The splices a callee's own
/// body took count only through its surcharge ([`fresh_splice`]).
fn fresh_surcharge(function: &MirFunction) -> usize {
    let splices = &function.fresh_splices;
    let trigger = splices
        .iter()
        .any(|splice| splice.surcharge > 0 || !splice.constants.is_empty());
    let mut copies: HashMap<&str, usize> = HashMap::new();
    for key in splices.iter().flat_map(|splice| &splice.constants) {
        *copies.entry(key).or_default() += 1;
    }
    splices
        .iter()
        .map(|splice| splice.surcharge + splice_weight(splice, trigger))
        .sum::<usize>()
        + copies.values().map(|copies| copies - 1).sum::<usize>()
}

/// What the pin's uncleaned `splice` holds beyond its instructions here
/// and its surcharge, given whether a `trigger` splice, one with a
/// surcharge or a constant, shares the body, read off the pin's prices of
/// the first `InlineParametric` round (first matching rule):
///
/// - a `None`-returning callee's one (`c11(x)` over a `pass` body);
/// - one with a surcharge one (`x * x`, `ceq1(x, x)`);
/// - one otherwise leaving an operation nothing (`~b`, `a & b`, `bcmp(a,
///   b)` over a concrete `Bool`);
/// - one building a register-passable initializer result that stays a
///   `!kgen.struct` one (`V(x)`, not a `@__transparent_wrapper`);
/// - a pure forward, which leaves nothing and returns a value it was
///   handed (`W(x)`, `Bool(mlir_value=..)`, `b.__bool__()`), one, or
///   nothing beside a `trigger` (`sinkf(W(x).v)` then `sinkf(x * x)` costs
///   what `sinkf(x * x)` beside a further splice does).
fn splice_weight(splice: &FreshSplice, trigger: bool) -> usize {
    if splice.returns_none || splice.surcharge > 0 {
        1
    } else if splice.leaves_operation {
        0
    } else {
        usize::from(splice.opaque_result || !trigger)
    }
}

/// What the pin's splice of `generator`, a body generic over compile-time
/// parameters, holds for rebinding them, per parameter: one for each
/// binder the body reads, named by the type of a value it reads or by a
/// compile-time value an operation carries (a `comptime assert`'s
/// condition, a constant, a fast-math flag); one for each entry parameter
/// so typed that an operation of the body reads, beside its terminator;
/// and one when its terminator returns such a value it computed, not an
/// entry parameter it passes through. Building an initializer's result
/// through `out_self`, its `out self` entry register, only reads the value
/// it stores, as upstream's initializer returns the value it builds. A
/// rule read off the pin's prices of program-defined twins whose upstream
/// operation is not yet known.
///
/// Over `[dt: DType]`, `return a` costs one more at the pin than its
/// `Float64` twin, `pop.neg` of `a` three, `pop.mul` of `a` and `b` four
/// (an unused third parameter nothing), and `pop.cmp` of `a` and `b` to a
/// `Scalar[DType.bool]` three; each over `[dt, w: SIMDLength]` one more,
/// as `SIMD`'s own members cost; the `builtin` initializer of a
/// `@__transparent_wrapper` `GW[dt: DType]` over a `Scalar[dt]` one more
/// than its `Float64` twin, its twin storing a `!kgen.simd` of two
/// binders two more; a `nodebug` body over `[k: Int, j: Int, l: Int]`
/// asserting on each three more than over `[k]`; and `SIMD.fma`, whose
/// `pop.fma` carries its `flag` binder, one more than over `dt` and `w`
/// alone.
fn binder_rebinds(generator: &MirFunction, out_self: Option<Reg>) -> usize {
    let mut built: HashMap<u32, u32> = out_self.iter().map(|reg| (reg.0, reg.0)).collect();
    result_uses(&generator.body, &mut built, &mut BTreeSet::new());
    let mut reads = SymbolicReads {
        entries: generator
            .entry_regs
            .iter()
            .filter(|reg| Some(**reg) != out_self)
            .filter(|reg| generator.reg_types.get(&reg.0).is_some_and(is_symbolic))
            .map(|reg| (reg.0, reg.0))
            .collect(),
        ..SymbolicReads::default()
    };
    symbolic_reads(&generator.body, generator, &built, &mut reads);
    reads.binders.len() + reads.read_params.len() + usize::from(reads.computed_result)
}

/// Add to `aliases`, mapping each address register of `block` and its
/// regions to the address it converts, a register `aliases` already holds,
/// each pointer conversion or bitcast of one, and call `access` with each
/// other instruction reading one, the register it reads, and the address
/// that converts.
fn pointer_traffic(
    block: &MirBlock,
    aliases: &mut HashMap<u32, u32>,
    access: &mut dyn FnMut(&MirInstr, Reg, u32),
) {
    for instruction in &block.instrs {
        if let MirInstr::PointerConvert { dest, value } | MirInstr::PointerBitcast { dest, value } =
            &**instruction
        {
            if let Some(&root) = aliases.get(&value.0) {
                aliases.insert(dest.0, root);
            }
        } else {
            let mut operands = Vec::new();
            instruction_operand_regs(instruction, &mut operands);
            for reg in operands {
                if let Some(&root) = aliases.get(&reg.0) {
                    access(instruction, reg, root);
                }
            }
        }
        for region in instruction_regions(instruction) {
            pointer_traffic(region, aliases, access);
        }
    }
}

/// Add to [`BodyFacts::untouched`] each allocation of `callee` that a
/// `mem-2-reg` would promote, every use a whole load or store through it
/// or a pointer conversion of it, whose address a fresh splice dropped
/// ([`FreshSplice::dropped`]) and none touches ([`FreshSplice::touched`]),
/// with each conversion of it.
///
/// Such a variable is one whose address the body passed to a callee its
/// splice then dropped. The pin's uncleaned splice holds neither the
/// variable nor its traffic: `var s = x; nop(s)` over a `nodebug` `nop(mut
/// a: Float64)` that is `pass` costs what `return x` costs there.
fn untouched_slots(callee: &MirFunction, facts: &mut BodyFacts) {
    let mut aliases: HashMap<u32, u32> = facts
        .allocations
        .iter()
        .map(|&allocation| (allocation, allocation))
        .collect();
    let mut escaped: BTreeSet<u32> = callee
        .fresh_splices
        .iter()
        .flat_map(|splice| &splice.touched)
        .map(|reg| reg.0)
        .collect();
    pointer_traffic(&callee.body, &mut aliases, &mut |instruction, reg, root| {
        let whole = match instruction {
            MirInstr::PopLoad { .. }
            | MirInstr::StackAllocLifetimeStart { .. }
            | MirInstr::StackAllocLifetimeEnd { .. } => true,
            MirInstr::PopStore { pointer, .. } => *pointer == reg,
            _ => false,
        };
        if !whole {
            escaped.insert(root);
        }
    });
    let mut terminators = Vec::new();
    terminator_reads(&callee.body, &mut terminators);
    escaped.extend(
        terminators
            .iter()
            .filter_map(|reg| aliases.get(&reg.0).copied()),
    );
    let roots = |regs: &mut dyn Iterator<Item = u32>| -> BTreeSet<u32> {
        regs.filter_map(|reg| aliases.get(&reg).copied()).collect()
    };
    let escaped = roots(&mut escaped.iter().copied());
    let dropped = roots(
        &mut callee
            .fresh_splices
            .iter()
            .flat_map(|splice| &splice.dropped)
            .map(|reg| reg.0),
    );
    facts.untouched = aliases
        .iter()
        .filter(|(_, root)| dropped.contains(root) && !escaped.contains(root))
        .map(|(&reg, _)| reg)
        .collect();
}

/// Set [`BodyFacts::register_results`] to each allocation of `callee`
/// holding a register-passable initializer result a fresh splice built
/// ([`FreshSplice::register_results`]), and `out_self`, the entry register
/// of such a result `callee` itself builds, and each address into either,
/// when the body only loads and stores through those addresses.
///
/// Upstream builds such a result as the value its initializer returns, so
/// the pin's uncleaned splice holds neither the storage nor its traffic:
/// `sinkf(W(x).v)` over a `@__transparent_wrapper` `W` with a `builtin`
/// initializer costs one there, the splice's own count. An address the
/// body passes on keeps its storage priced.
fn register_results(callee: &MirFunction, out_self: Option<Reg>, facts: &mut BodyFacts) {
    let mut roots: HashMap<u32, u32> = callee
        .fresh_splices
        .iter()
        .flat_map(|splice| &splice.register_results)
        .chain(&out_self)
        .map(|reg| (reg.0, reg.0))
        .collect();
    let mut escaped = BTreeSet::new();
    result_uses(&callee.body, &mut roots, &mut escaped);
    let mut terminators = Vec::new();
    terminator_reads(&callee.body, &mut terminators);
    escaped.extend(
        terminators
            .iter()
            .filter_map(|reg| roots.get(&reg.0).copied()),
    );
    facts.register_results = roots
        .into_iter()
        .filter(|(_, root)| !escaped.contains(root))
        .map(|(reg, _)| reg)
        .collect();
}

/// Whether the `kgen.param.assert` condition `value` is closed and not
/// `False`: one upstream's simplifier folds to `True` once the splice
/// binds its parameters, which stands in the uncleaned splice until the
/// canonicalizer erases it ([`super::super::canonicalize`]), whether or
/// not the fold here reached it: a builtin method's application folds to
/// its body, but one of an ordinary callable
/// (`_integral_type_of(DType.int) == DType.int`) stays an application
/// only CTFE evaluates.
fn closed_condition(value: &Const) -> bool {
    match value {
        Const::Bool(holds) => *holds,
        Const::Param(condition) => condition.is_closed() && condition.as_bool() != Some(false),
        _ => false,
    }
}

/// Whether the `kgen.param.assert` condition `value` still names a
/// parameter, so no fold reaches it before elaboration and the pin's body
/// holds it as an operation, cleaned or not (`comptime assert k < 3` and
/// `comptime assert k < 4` in a generic `M[k]` cost one more than the
/// first alone).
fn open_condition(value: &Const) -> bool {
    matches!(value, Const::Param(condition) if !condition.is_closed())
}

/// Whether an assertion carrying `message` stands for a `pop` operation's
/// verifier, no operation at the pin ([`is_operand_verification_message`]).
fn verifier_assert(message: Option<&Const>) -> bool {
    matches!(message, Some(Const::Str(message)) if is_operand_verification_message(message))
}

/// What [`symbolic_reads`] found a body to read.
#[derive(Default)]
struct SymbolicReads {
    /// Each entry register typed over the parameters, the body's
    /// initializer result aside, and each address derived from one, keyed
    /// to the entry register it derives from.
    entries: HashMap<u32, u32>,
    /// The binders named by the type of a value the body reads, the
    /// initializer result's addresses aside, or by a compile-time value
    /// one of its operations carries.
    binders: BTreeSet<ParamId>,
    /// The entry registers of [`Self::entries`] an operation reads, beside
    /// its terminator and building the initializer result.
    read_params: BTreeSet<u32>,
    /// A terminator returns a value typed over the parameters that the body
    /// computed, no entry register passed through.
    computed_result: bool,
}

/// Record in `reads` what `block` and its regions, a body of `generator`,
/// read of registers typed over its compile-time parameters; an access
/// through `built`, the initializer result's addresses, only names what
/// it reads.
fn symbolic_reads(
    block: &MirBlock,
    generator: &MirFunction,
    built: &HashMap<u32, u32>,
    reads: &mut SymbolicReads,
) {
    let typed =
        |reg: &Reg, holds: fn(&Ty) -> bool| generator.reg_types.get(&reg.0).is_some_and(holds);
    let symbolic = |reg: &Reg| typed(reg, is_symbolic);
    let named = |regs: &[Reg], binders: &mut BTreeSet<ParamId>| {
        regs.iter()
            .filter(|reg| !built.contains_key(&reg.0))
            .filter_map(|reg| generator.reg_types.get(&reg.0))
            .for_each(|ty| binders.extend(referenced_binders(ty)));
    };
    for instruction in &block.instrs {
        let mut operands = Vec::new();
        instruction_operand_regs(instruction, &mut operands);
        let builds = match &**instruction {
            MirInstr::StructGep {
                container: base, ..
            }
            | MirInstr::PointerConvert { value: base, .. }
            | MirInstr::PointerBitcast { value: base, .. }
            | MirInstr::PopStore { pointer: base, .. } => built.contains_key(&base.0),
            _ => false,
        };
        let derived = match &**instruction {
            MirInstr::StructGep {
                dest, container, ..
            } => Some((dest, container)),
            MirInstr::PointerConvert { dest, value } | MirInstr::PointerBitcast { dest, value } => {
                Some((dest, value))
            }
            _ => None,
        };
        named(&operands, &mut reads.binders);
        let Ok(()) = walk_instruction(&mut CarriedBinders(&mut reads.binders), instruction);
        if let Some((dest, base)) = derived
            && let Some(&entry) = reads.entries.get(&base.0)
        {
            reads.entries.insert(dest.0, entry);
        } else if !builds {
            let read: Vec<u32> = operands
                .iter()
                .filter_map(|reg| reads.entries.get(&reg.0).copied())
                .collect();
            reads.read_params.extend(read);
        }
        for region in instruction_regions(instruction) {
            symbolic_reads(region, generator, built, reads);
        }
    }
    let terminator = terminator_regs(&block.term);
    named(&terminator, &mut reads.binders);
    reads.computed_result |= matches!(block.term, MirTerm::Return(_))
        && terminator.iter().any(|reg| {
            symbolic(reg) && !generator.entry_regs.contains(reg) && !built.contains_key(&reg.0)
        });
}

/// Add to `roots`, mapping each address register of `block` and its
/// regions to the allocation it addresses, a register `roots` already
/// holds, each field address and pointer conversion or bitcast of one,
/// and to `escaped` each allocation an instruction reads an address of
/// other than to load or store through it.
fn result_uses(block: &MirBlock, roots: &mut HashMap<u32, u32>, escaped: &mut BTreeSet<u32>) {
    for instruction in &block.instrs {
        let derived = match &**instruction {
            MirInstr::StructGep {
                dest, container, ..
            } => Some((dest, container)),
            MirInstr::PointerConvert { dest, value } | MirInstr::PointerBitcast { dest, value } => {
                Some((dest, value))
            }
            _ => None,
        };
        if let Some((dest, base)) = derived
            && let Some(&root) = roots.get(&base.0)
        {
            roots.insert(dest.0, root);
        } else {
            let mut operands = Vec::new();
            instruction_operand_regs(instruction, &mut operands);
            for reg in operands {
                let Some(&root) = roots.get(&reg.0) else {
                    continue;
                };
                let through = match &**instruction {
                    MirInstr::PopLoad { pointer, .. } | MirInstr::PopStore { pointer, .. } => {
                        *pointer == reg
                    }
                    MirInstr::StackAllocLifetimeStart { .. }
                    | MirInstr::StackAllocLifetimeEnd { .. } => true,
                    _ => false,
                };
                if !through {
                    escaped.insert(root);
                }
            }
        }
        for region in instruction_regions(instruction) {
            result_uses(region, roots, escaped);
        }
    }
}

/// Add to `out` every register a terminator of `block` or its regions
/// reads.
fn terminator_reads(block: &MirBlock, out: &mut Vec<Reg>) {
    out.extend(terminator_regs(&block.term));
    for region in block.instrs.iter().flat_map(|op| instruction_regions(op)) {
        terminator_reads(region, out);
    }
}

/// The binders named by the compile-time values an instruction carries,
/// as MLIR's `AttrTypeWalker` reaches an op's attributes: a constant, a
/// `comptime assert`'s condition, a fast-math flag. A call's bracket
/// arguments are types the walk gives [`TypeVisitor::visit_param_arg`],
/// no attribute the spliced body reads, and stay out.
struct CarriedBinders<'b>(&'b mut BTreeSet<ParamId>);

impl TypeVisitor for CarriedBinders<'_> {
    type Error = Infallible;

    fn visit_constant(&mut self, constant: &Const) -> Result<(), Infallible> {
        if let Const::Param(value) = constant
            && !value.is_closed()
        {
            self.0
                .extend(value.free_parameters().into_iter().map(|param| param.id));
        }
        Ok(())
    }
    fn visit_ty(&mut self, _: &Ty, _: TySite) -> Result<(), Infallible> {
        Ok(())
    }
    fn visit_ty_arg(&mut self, _: &TyArg) -> Result<(), Infallible> {
        Ok(())
    }
    fn visit_variant_alternatives(&mut self, _: &[Ty]) -> Result<(), Infallible> {
        Ok(())
    }
    fn visit_variant_index(&mut self, _: &VariantIndex) -> Result<(), Infallible> {
        Ok(())
    }
    fn visit_field_index(&mut self, _: &FieldIndex) -> Result<(), Infallible> {
        Ok(())
    }
    fn visit_field_step(&mut self, _: &Proj, _: Option<&Ty>) -> Result<(), Infallible> {
        Ok(())
    }
    fn visit_lane_mask(&mut self, _: &LaneMask) -> Result<(), Infallible> {
        Ok(())
    }
    fn visit_param_arg(&mut self, _: &MirParamArg, _: ParamArgSite) -> Result<(), Infallible> {
        Ok(())
    }
    fn visit_param_decls(&mut self, _: &[ParamDecl], _: ParamDeclSite) -> Result<(), Infallible> {
        Ok(())
    }
    fn visit_param_ref(&mut self, _: &ParamRef) -> Result<(), Infallible> {
        Ok(())
    }
    fn visit_sequence(&mut self, _: &ComptimeSequence) -> Result<(), Infallible> {
        Ok(())
    }
}

/// Locate every op of `block`, at any depth, a body inlined from `callee`
/// at a call located at `call`, as MLIR's inliner relocates an inlined op
/// and the pin's line table places it: a plain `@always_inline` or
/// automatic callee's op keeps its own location inside the call's frame,
/// `callsite(op at call)`, and a `nodebug` or `builtin` callee's takes the
/// call's location, so its code steps as the call. An op without a
/// location takes the call's.
fn inline_locations(
    block: &mut MirBlock,
    inline: InlineLevel,
    callee: &str,
    call: Option<&MirLoc>,
) {
    for op in &mut block.instrs {
        op.loc = match (inline, &op.loc, call) {
            (InlineLevel::NoDebug | InlineLevel::Builtin, _, _) | (_, None, _) | (_, _, None) => {
                call.cloned()
            }
            (
                InlineLevel::Always | InlineLevel::Automatic | InlineLevel::Never,
                Some(own),
                Some(call),
            ) => Some(own.inlined(callee, call)),
        };
        for region in instruction_regions_mut(op) {
            inline_locations(region, inline, callee, call);
        }
    }
}
