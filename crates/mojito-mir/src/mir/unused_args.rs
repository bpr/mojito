//! Argument uses: which of a function's runtime parameters its body never
//! uses, the analysis upstream's `RemoveUnusedParams` runs first
//! (`identifyUnusedArguments`), before it reads the generator for unused
//! compile-time parameters with those arguments gone.
//!
//! A slot is used by every instruction and handler binding that names it, but a drop of a value whose drop runs no code
//! ([`MirDeclarations::drop_runs_no_code`]): upstream counts no such drop as
//! a user, so an owned `var a: Arr[n]` whose struct only holds a vector is
//! as unused as a borrowed one.

use crate::mir::call_defaults::erase_unpassed_defaults;
use crate::mir::param_uses::erase_forward_chains;
use crate::mir::verify::{instruction_operand_regs, instruction_result_regs};
use crate::mir::{
    MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr, MirSubscriptArg,
    MirSubscriptCall, Reg, Signature, SlotParameter, dunder_method_call, function_register_reads,
    instruction_regions, instruction_regions_mut, instruction_slots, instruction_subscript_call,
    instruction_subscript_call_mut, operator_method, retire_parameters, store_operands,
    subscript_store_call, table_member, terminator_regs,
};
use mojito_ast::call::LayoutSlot;
use mojito_checked::checked::CheckedCallArgumentSource;
use mojito_hir::hir::VarId;
use mojito_types::origin::Origin;
use mojito_types::types::{Ty, TyArg, TyKind, mentions};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The [`argument_candidates`] of `name`, the body `function`, that nothing
/// in it uses ([`used_parameters`]), ascending.
///
/// They are the arguments upstream's `RemoveUnusedParams` removes from the
/// generator a direct call names.
pub fn unused_arguments(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Vec<VarId> {
    let Some(declaration) = declarations.function(name) else {
        return Vec::new();
    };
    let candidates = argument_candidates(name, function.n_params, declaration, |slot| {
        crate::mir::body_slot_ty(function, slot)
    });
    if candidates.is_empty() {
        return Vec::new();
    }
    let used = used_parameters(function, declarations);
    candidates
        .into_iter()
        .filter(|slot| !used.contains(slot))
        .collect()
}

/// The parameter slots of `name`, so declared, that the pass may remove if
/// nothing uses them, ascending.
///
/// The body binds `n_params` slots, and `entry` types its receiver and
/// collectors, as [`Signature::param_ty_with`] takes it.
///
/// Every function but a constructor, a lifecycle member, and a member a
/// backend reaches from a value's type ([`crate::mir::table_member`]),
/// which keep every argument, and
/// one whose signature ties an origin or a returned reference to a
/// parameter, has candidates: a free function, a nested one, and a method
/// a method call, an operator, a protocol's call (`len`, `in`, `for`,
/// `==`), a subscript read, or a subscript store names, the callees whose
/// every demand the elaborator reduces. A nested body's calls by name are
/// direct calls, one declared in a `comptime for` too, which each unrolled
/// copy makes, and its captures are leading arguments like any other. A
/// `deinit` parameter and a callable one are never candidates; a method's
/// receiver is one like any other argument, an accessor's and a setter's
/// too, and the call of a generator without it passes none. A collector is
/// one too, whose elements the rewritten call passes none of, but an owned
/// collector's drop runs code, so it is a use.
pub fn argument_candidates(
    name: &str,
    n_params: usize,
    declaration: &MirFunctionDeclaration,
    entry: impl Fn(usize) -> Option<Ty>,
) -> Vec<VarId> {
    if !reducible(name, n_params, declaration) {
        return Vec::new();
    }
    let signature = Signature::of(Some(declaration));
    (0..n_params)
        .filter(|&slot| {
            slot < signature.slot_count()
                && signature.result_slot() != Some(slot)
                && !signature.is_deinit(slot)
                && !signature.param_ty_with(slot, &entry).is_some_and(|ty| {
                    mentions(&ty, &|ty| {
                        matches!(
                            ty.kind(),
                            TyKind::Func(_)
                                | TyKind::GenericFunc(_)
                                | TyKind::Param {
                                    callable_bound: Some(_),
                                    ..
                                }
                        )
                    })
                })
        })
        .map(|slot| slot as VarId)
        .collect()
}

/// The parameters `function` uses: the slots it names ([`used_slots`]) or,
/// lowered ([`MirFunction::is_lowered_only`]), the parameters whose entry
/// register it reads ([`read_entry_registers`]).
pub fn used_parameters(function: &MirFunction, declarations: &MirDeclarations) -> BTreeSet<VarId> {
    if function.is_lowered_only() {
        read_entry_registers(function)
    } else {
        used_slots(function, declarations)
    }
}

/// The parameters of the lowered body `function` whose entry register an
/// instruction or terminator reads, in its regions too.
///
/// Upstream's `RemoveUnusedParams` keeps an argument with a use. A store of
/// the entry register into an allocation nothing but its lifetime markers
/// names ([`dead_parameter_spills`]) is no use: `lower-memory` spills each
/// by-value parameter so, and the spill of one the body never reads is
/// dead, as `mem-2-reg` erases an allocation only stored to.
pub fn read_entry_registers(function: &MirFunction) -> BTreeSet<VarId> {
    let mut reads = HashMap::new();
    count_operand_reads(&function.body, &mut reads);
    for (value, _) in dead_parameter_spills(function, &reads) {
        if let Some(count) = reads.get_mut(&value.0) {
            *count -= 1;
        }
    }
    function
        .entry_regs
        .iter()
        .enumerate()
        .filter(|(_, reg)| reads.get(&reg.0).is_some_and(|count| *count > 0))
        .map(|(parameter, _)| parameter as VarId)
        .collect()
}

/// Erase from the lowered body `function` the spill of each entry
/// register among `retired`, of a parameter it no longer takes.
///
/// A spill is the entry's store into an allocation nothing but its markers names
/// ([`dead_parameter_spills`]): the store, the allocation, and its type go.
pub fn erase_retired_spills(function: &mut MirFunction, retired: &[Reg]) {
    let mut reads = HashMap::new();
    count_operand_reads(&function.body, &mut reads);
    let spills: HashMap<u32, u32> = dead_parameter_spills(function, &reads)
        .into_iter()
        .filter(|(value, _)| retired.contains(value))
        .map(|(value, allocation)| (allocation.0, value.0))
        .collect();
    if spills.is_empty() {
        return;
    }
    erase_spills(&mut function.body, &spills);
    function
        .reg_types
        .retain(|reg, _| !spills.contains_key(reg));
}

/// `function` and its `declaration` with the parameter slots `removed` gone.
///
/// It is the generator upstream's `RemoveUnusedParams` leaves a direct call
/// naming: each slot's drops leave the body, its parameter entries the body
/// and the declaration, and every slot above one moves down past it. Each
/// slot maps to its parameter by the body-slot layout
/// ([`MirFunctionDeclaration::slot_parameter`]): a generator without its
/// receiver declares none, and one without a collector collects nothing.
pub fn without_removed_arguments(
    function: &MirFunction,
    declaration: &MirFunctionDeclaration,
    removed: &[VarId],
) -> (MirFunction, MirFunctionDeclaration) {
    let retired: BTreeSet<VarId> = removed.iter().copied().collect();
    let mut view = function.clone();
    remove_drops(&mut view.body, &retired);
    retire_parameters(&mut view, &retired);
    view.removed_args.clear();
    (view, declaration_without_arguments(declaration, removed))
}

/// `declaration` with the parameter slots `removed` gone: the declaration
/// half of [`without_removed_arguments`], which a pass over another form of
/// the body takes alone.
pub fn declaration_without_arguments(
    declaration: &MirFunctionDeclaration,
    removed: &[VarId],
) -> MirFunctionDeclaration {
    let mut declaration = declaration.clone();
    let parameters: Vec<SlotParameter> = removed
        .iter()
        .map(|&slot| declaration.slot_parameter(slot as usize))
        .collect();
    let positions: BTreeSet<usize> = parameters
        .iter()
        .filter_map(|parameter| match parameter {
            SlotParameter::Position(position) => Some(*position),
            _ => None,
        })
        .collect();
    let below = |limit: usize| positions.range(..limit).count();
    declaration.variadic_index = declaration.variadic_index.map(|index| index - below(index));
    for parameter in &parameters {
        match parameter {
            SlotParameter::Receiver => {
                declaration.has_receiver = false;
                declaration.receiver_convention = None;
                declaration.receiver_ref = None;
            }
            SlotParameter::Variadic => {
                declaration.variadic = None;
                declaration.variadic_convention = None;
                declaration.variadic_index = None;
            }
            SlotParameter::KwVariadic => {
                declaration.kw_variadic = None;
                declaration.kw_variadic_convention = None;
            }
            SlotParameter::Position(_) | SlotParameter::Result => {}
        }
    }
    for &position in positions.iter().rev() {
        let remove = |length: usize| position < length;
        if remove(declaration.param_names.len()) {
            declaration.param_names.remove(position);
        }
        if remove(declaration.param_types.len()) {
            declaration.param_types.remove(position);
        }
        if remove(declaration.defaults.len()) {
            declaration.defaults.remove(position);
        }
        if remove(declaration.required.len()) {
            declaration.required.remove(position);
        }
        if remove(declaration.param_conventions.len()) {
            declaration.param_conventions.remove(position);
        }
        if remove(declaration.ref_params.len()) {
            declaration.ref_params.remove(position);
        }
    }
    // A marker no kept parameter stands behind goes, but a positional
    // collector's, which marks where the keyword-only parameters start.
    let shifted = |limit: usize| limit - below(limit);
    let count = declaration.param_types.len();
    declaration.positional_only = declaration
        .positional_only
        .map(shifted)
        .filter(|&at| at > 0);
    declaration.keyword_only = declaration
        .keyword_only
        .map(shifted)
        .filter(|&at| declaration.variadic.is_some() || at < count);
    declaration
}

/// The operand indexes that bind the `removed` slots of `declaration`'s
/// function in a call passing `positional` operands.
///
/// They are the operands upstream's rewritten call of the generator
/// without those slots passes none of. A call passes its operands in the
/// callee's layout, so a removed slot's operand is the one at its
/// position; a removed slot the call omits, whose default is never
/// evaluated, binds none.
pub fn removed_argument_operands(
    declaration: &MirFunctionDeclaration,
    removed: &[VarId],
    positional: usize,
) -> BTreeSet<usize> {
    let layout = declaration.call_layout();
    removed
        .iter()
        .filter_map(|&slot| {
            let slot = match declaration.slot_parameter(slot as usize) {
                SlotParameter::Position(position) => LayoutSlot::Regular(position),
                SlotParameter::Variadic => LayoutSlot::Variadic,
                SlotParameter::KwVariadic => LayoutSlot::KwVariadic,
                SlotParameter::Receiver | SlotParameter::Result => return None,
            };
            layout.position(slot).filter(|&at| at < positional)
        })
        .collect()
}

/// The operand indexes of a `call` of `declaration`'s function, passing
/// `operands` operands, that bind its `removed` slots.
///
/// A call that passes its callee's receiver as operand 0
/// ([`crate::mir::passes_receiver`]) binds slot *i* at operand *i*: the
/// receiver's slot at 0 and each other slot one past its
/// [`removed_argument_operands`] position.
pub fn removed_call_operands(
    declaration: &MirFunctionDeclaration,
    removed: &[VarId],
    operands: usize,
) -> BTreeSet<usize> {
    if !crate::mir::passes_receiver(declaration) {
        return removed_argument_operands(declaration, removed, operands);
    }
    let receiver = (operands > 0 && removed.contains(&0)).then_some(0);
    receiver
        .into_iter()
        .chain(
            removed_argument_operands(declaration, removed, operands.saturating_sub(1))
                .into_iter()
                .map(|position| position + 1),
        )
        .collect()
}

/// The callee `instruction` calls directly, whose removed arguments its
/// operands bind: a call's, a resolved method call's, a resolved
/// operator's dunder, or a subscript read's accessor or store's setter.
pub fn direct_call_target(instruction: &MirInstr) -> Option<&str> {
    match instruction {
        MirInstr::Call { func, .. } => Some(func.0.as_str()),
        MirInstr::MethodCall { resolved, .. } => resolved.as_deref(),
        MirInstr::BinOp { op, resolved, .. } if operator_method(*op).is_some() => {
            resolved.as_deref()
        }
        _ => instruction_subscript_call(instruction).map(|call| call.target.as_str()),
    }
}

/// `function` with its direct calls passing no operand for their callees'
/// removed arguments, `removed(callee)`; `None` when no call drops one.
///
/// The instructions that only computed such an operand are erased too.
/// Returns the view and the callees whose calls dropped an operand.
///
/// It is the body upstream's `RemoveUnusedParams` reads once it has
/// rewritten each call of a generator it removed an argument from to name
/// the clone without it (`_REMOVED_ARG`), as it walks callees first: an
/// argument the body only passed on to one is unused in turn. A call drops
/// the operands [`removed_argument_operands`] binds, and
/// a resolved method call whose callee removed its receiver takes a
/// register no instruction defines, of the receiver's type, in its stead:
/// the rewritten call passes no receiver but still names the struct
/// parameters its type spells. An erased forward is a
/// whole-place load, a borrow, a copy of a slot whose type has no
/// destructor, or a move of a parameter whose drop runs no code; a copy of
/// any other value is a call of its own, and stays. The evaluation of a
/// default the call left out goes too, with the read temporary it was
/// bound to ([`crate::mir::call_defaults::erase_unpassed_defaults`]).
pub fn without_removed_argument_forwards<'a>(
    function: &MirFunction,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [VarId]>,
) -> Option<(MirFunction, Vec<String>)> {
    argument_forwards_view(function, declarations, removed, Operands::Drop, false)
        .map(|view| (view.function, view.discounted))
}

/// The body an instance of `function` runs, as
/// [`without_removed_argument_forwards`] views it but for the operands.
///
/// The instructions that only computed an operand its direct calls pass
/// for their callees' removed arguments, `removed(callee)`, are erased,
/// a left-out default's evaluation among them; `None` when no call drops
/// one.
///
/// Each call keeps those operands, with their registers' types, a removed
/// receiver taking a register no instruction defines as in that view, since the elaborator binds the call against the
/// callee's full declaration before it drops them, as it names the
/// generator without them. Returns the view beside the kept operands no
/// instruction defines any more, ascending, whose types the instance
/// sheds once its calls drop them.
pub fn with_removed_argument_forwards_erased<'a>(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [VarId]>,
) -> Option<(MirFunction, Vec<Reg>)> {
    argument_forwards_view(
        function,
        declarations,
        removed,
        Operands::Keep,
        name == crate::mir::MODULE_INITIALIZER,
    )
    .map(|view| (view.function, view.undefined))
}

/// Drop from the one `instruction` the operands it passes for its direct
/// callee's removed arguments, `removed(callee)`, its regions aside.
///
/// It is the rewrite [`without_removed_argument_forwards`] makes of each
/// call of a body, which a reader of another form of the body hands each
/// instruction it stands for over to. `operand_types` gives the type of
/// each register the instruction reads, and a receiver the rewritten call
/// passes none of is replaced by a register numbered from `n_regs`, which
/// no instruction defines, of the receiver's type. Returns the callee, when
/// it dropped an operand, beside each such register and its type.
pub fn drop_removed_argument_operands<'a>(
    instruction: &mut MirInstr,
    operand_types: impl IntoIterator<Item = (u32, Ty)>,
    n_regs: &mut u32,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [VarId]>,
) -> Option<(String, Vec<(u32, Ty)>)> {
    let mut reg_types: HashMap<u32, Ty> = operand_types.into_iter().collect();
    let operands: HashSet<u32> = reg_types.keys().copied().collect();
    let mut discounted = BTreeSet::new();
    drop_instruction_operands(
        instruction,
        &mut Receivers {
            n_regs,
            reg_types: &mut reg_types,
        },
        declarations,
        removed,
        Operands::Drop,
        &mut discounted,
        &mut BTreeSet::new(),
    );
    let callee = discounted.pop_first()?;
    let fresh = reg_types
        .into_iter()
        .filter(|(register, _)| !operands.contains(register))
        .collect();
    Some((callee, fresh))
}

/// Rewrite each direct call in `function` of a callee `removed` names
/// arguments of to call the callee's clone without them, passing no
/// operand for them; returns the callees rewritten, sorted.
///
/// The clone is [`mojito_symbol::symbol::removed_argument_symbol`]'s, as
/// upstream's `RemoveUnusedParams` updates every caller of the generator
/// it replaces.
///
/// Each call drops the operands [`without_removed_argument_forwards`]
/// drops, and the instructions that only computed one go, as there. A
/// resolved operator becomes the dunder's method call, a subscript store
/// the setter's, and a subscript read sheds its accessor's removed
/// operands and contract arguments. A method call, operator, or subscript
/// whose callee removed its receiver becomes a `call` of the clone whose
/// spelled receiver is the receiver's type, which still names the struct
/// parameters the clone binds, as upstream's `k3(q::Holder)_REMOVED_ARG()`
/// does, and any other the `call` of its method
/// ([`crate::mir::call_resolved_methods`]). A call no such rewrite fits, a
/// store whose operands do not fill the setter's slots, keeps calling the
/// full generator. A `module_scope`
/// body keeps its slots, which are the module's bindings.
///
/// Each clone must be declared in `declarations`.
pub fn rewrite_removed_argument_calls<'a>(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [VarId]>,
    module_scope: bool,
) -> Vec<String> {
    match argument_forwards_view(
        function,
        declarations,
        removed,
        Operands::Retarget,
        module_scope,
    ) {
        Some(view) => {
            *function = view.function;
            crate::mir::call_resolved_methods(function, declarations);
            crate::mir::retire_unnamed_registers(function);
            view.discounted
        }
        None => Vec::new(),
    }
}

/// The clone of `function`, so `declaration`, without its `removed`
/// arguments, named `clone`: upstream's `_REMOVED_ARG` generator, which
/// every direct call names ([`rewrite_removed_argument_calls`]).
///
/// It is [`without_removed_arguments`] of the body, under its own name; a
/// self-recursive call in the body must already name the clone.
pub fn removed_argument_clone(
    clone: &str,
    function: &MirFunction,
    declaration: &MirFunctionDeclaration,
    removed: &[VarId],
) -> (MirFunction, MirFunctionDeclaration) {
    let (mut body, mut declaration) = without_removed_arguments(function, declaration, removed);
    body.callee_removed_args.clear();
    crate::mir::retire_unnamed_registers(&mut body);
    declaration.lowered_name = clone.to_string();
    (body, declaration)
}

/// Erase from `function` each instruction that only computed an operand a
/// rewrite took from a call for a callee's removed argument.
///
/// `before` is how many times the body read each register before it: an
/// inlined generator without the argument takes none, as upstream's
/// rewritten call passes none. The erasures are
/// [`without_removed_argument_forwards`]'s.
pub fn erase_removed_operands(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    before: &[u32],
) {
    erase_forward_chains(function, declarations, &HashSet::new(), before, false);
}

/// The runtime operands of one call, with the position of
/// the positional collector it passes: MIR's registers, or any other
/// form's values of them.
pub struct CallOperands<'c, T = Reg> {
    pub args: &'c mut Vec<T>,
    pub spread: &'c mut Option<usize>,
}

impl<T> CallOperands<'_, T> {
    /// Remove the operands at the `positional` indexes, the collector's
    /// position following its operand, or leaving with it; gives the
    /// operands removed.
    pub fn remove(&mut self, positional: &BTreeSet<usize>) -> Vec<T> {
        *self.spread = self.spread.and_then(|spread| {
            (!positional.contains(&spread)).then(|| spread - positional.range(..spread).count())
        });
        positional
            .iter()
            .rev()
            .map(|&index| self.args.remove(index))
            .collect()
    }
}

impl CallOperands<'_> {
    /// Drop the operands at the `positional` indexes, those that bind a
    /// callee's removed slots, or, by `operands`, keep them, adding their
    /// registers to `dropped`; returns those indexes when there is one.
    fn drop(
        mut self,
        positional: BTreeSet<usize>,
        operands: Operands,
        dropped: &mut BTreeSet<u32>,
    ) -> Option<BTreeSet<usize>> {
        match operands {
            Operands::Drop | Operands::Retarget => {
                dropped.extend(self.remove(&positional).into_iter().map(|reg| reg.0));
            }
            Operands::Keep => {
                dropped.extend(positional.iter().map(|&index| self.args[index].0));
            }
        }
        (!positional.is_empty()).then_some(positional)
    }
}

/// Remove from a subscript's checked `call` the arguments that bound the
/// `removed` slots of its accessor, so declared.
///
/// Those bound the operands at the `positional` indexes
/// ([`removed_argument_operands`]). The contract lists one argument per
/// declared parameter past the receiver, by position, then one per
/// operand a collector takes; the kept ones name their operands by the
/// indexes the instruction keeps once [`shed_subscript_operands`] sheds the
/// rest, as upstream's rewritten call of the accessor passes none for them.
pub fn shed_subscript_contract(
    call: &mut MirSubscriptCall,
    declaration: &MirFunctionDeclaration,
    removed: &[VarId],
    positional: &BTreeSet<usize>,
) {
    let positions: BTreeSet<usize> = removed
        .iter()
        .filter_map(|&slot| match declaration.slot_parameter(slot as usize) {
            SlotParameter::Position(position) => Some(position),
            _ => None,
        })
        .collect();
    let declared = declaration.param_names.len();
    let mut position = 0;
    call.arguments.retain(|argument| {
        let kept = if position < declared {
            !positions.contains(&position)
        } else {
            !matches!(argument.source,
                CheckedCallArgumentSource::Positional(index) if positional.contains(&index))
        };
        position += 1;
        kept
    });
    for argument in &mut call.arguments {
        if let CheckedCallArgumentSource::Positional(index) = &mut argument.source {
            *index -= positional.range(..*index).count();
        }
    }
}

/// Remove from a subscript `instruction` the operands at the `positional`
/// indexes; gives their registers.
///
/// An `index.get` or a slice whose one operand goes becomes a
/// multi-subscript with none, as upstream's rewritten call of the accessor
/// passes none.
pub fn shed_subscript_operands(
    instruction: &mut MirInstr,
    positional: &BTreeSet<usize>,
) -> Vec<Reg> {
    let shed = subscript_operand_regs(instruction, positional);
    match instruction {
        MirInstr::Index {
            dest,
            base: object,
            call,
            ..
        } if positional.contains(&0) => {
            let (dest, object, call) = (*dest, *object, call.take());
            *instruction = MirInstr::MultiIndex {
                dest,
                object,
                args: Vec::new(),
                call,
            };
        }
        MirInstr::MultiIndex { args, .. } => shed_indexes(args, positional),
        _ => {}
    }
    shed
}

/// Count into `reads` how many times `block` and its regions read each
/// register, its terminators included.
pub fn count_operand_reads(block: &MirBlock, reads: &mut HashMap<u32, u32>) {
    let mut operands = Vec::new();
    for instruction in &block.instrs {
        instruction_operand_regs(instruction, &mut operands);
        for region in instruction_regions(instruction) {
            count_operand_reads(region, reads);
        }
    }
    operands.extend(terminator_regs(&block.term));
    for reg in operands {
        *reads.entry(reg.0).or_default() += 1;
    }
}

/// Whether `name`, so declared, is a function whose arguments the pass may
/// remove ([`unused_arguments`]).
fn reducible(name: &str, n_params: usize, declaration: &MirFunctionDeclaration) -> bool {
    name != "__toplevel__"
        && (declaration.enclosing.is_some()
            || mojito_symbol::symbol::split_method_symbol(name).is_none_or(|(_, method)| {
                !mojito_symbol::symbol::is_initializer_member(member_base(method))
                    && table_member(method).is_none()
            }))
        && !declaration.returns_reference
        && Signature::of(Some(declaration)).slot_count() == n_params
        && !declaration
            .param_types
            .iter()
            .chain(std::iter::once(&declaration.ret_ty))
            .any(names_a_place)
}

/// The method spelling `method` before any overload qualifier.
fn member_base(method: &str) -> &str {
    method.split('$').next().unwrap_or(method)
}

/// Whether `ty` holds an origin that names a place, which may be a
/// parameter's.
fn names_a_place(ty: &Ty) -> bool {
    fn place(origin: &Origin) -> bool {
        match origin {
            Origin::Place(_) => true,
            Origin::Union(origins) => origins.iter().any(place),
            Origin::MutCast(inner, _) => place(inner),
            _ => false,
        }
    }
    mentions(ty, &|ty| match ty.kind() {
        TyKind::Ref(reference) => place(&reference.origin),
        struct_ty if let Some((_, arguments)) = struct_ty.as_non_simd_struct() => arguments
            .iter()
            .any(|argument| matches!(argument, TyArg::Origin(origin, ..) if place(origin))),
        _ => false,
    })
}

/// The slots `function` uses: those its instructions and handler bindings
/// name, in its regions too, but a `drop.var` of a slot whose drop runs no
/// code.
fn used_slots(function: &MirFunction, declarations: &MirDeclarations) -> BTreeSet<VarId> {
    let trivial = |slot: VarId| {
        function
            .var_tys
            .get(&slot)
            .is_some_and(|ty| declarations.drop_runs_no_code(ty))
    };
    let mut used = BTreeSet::new();
    collect_used(&function.body, &trivial, &mut used);
    used
}

/// Add to `used` each slot `blocks` and their regions use ([`used_slots`]),
/// where `trivial` answers whether dropping a slot runs no code.
fn collect_used(block: &MirBlock, trivial: &dyn Fn(VarId) -> bool, used: &mut BTreeSet<VarId>) {
    for instruction in &block.instrs {
        match &**instruction {
            MirInstr::DropVar { var, .. } if trivial(*var) => {}
            _ => used.extend(instruction_slots(instruction)),
        }
        for region in instruction_regions(instruction) {
            collect_used(region, trivial, used);
        }
    }
}

/// Remove from `blocks` and their regions every drop of a `retired` slot,
/// a `drop.var`.
fn remove_drops(block: &mut MirBlock, retired: &BTreeSet<VarId>) {
    block.instrs.retain(
        |instruction| !matches!(&**instruction, MirInstr::DropVar { var, .. } if retired.contains(var)),
    );
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            remove_drops(region, retired);
        }
    }
}

/// Whether a view of a body drops the operands its calls pass for their
/// callees' removed arguments, as [`without_removed_argument_forwards`]
/// does, keeps them, as [`with_removed_argument_forwards_erased`] does, or
/// drops them from calls it retargets to the callees' clones, as
/// [`rewrite_removed_argument_calls`] does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operands {
    Drop,
    Keep,
    Retarget,
}

/// A view [`argument_forwards_view`] builds.
struct ArgumentForwards {
    function: MirFunction,
    /// The callees whose calls dropped an operand, sorted.
    discounted: Vec<String>,
    /// The operands a call keeps that no instruction defines any more,
    /// ascending; empty when the calls drop them.
    undefined: Vec<Reg>,
}

/// The view of `function` that [`without_removed_argument_forwards`] or,
/// by `operands`, [`with_removed_argument_forwards_erased`] describes.
fn argument_forwards_view<'a>(
    function: &MirFunction,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [VarId]>,
    operands: Operands,
    module_scope: bool,
) -> Option<ArgumentForwards> {
    if !calls_removing(&function.body, removed) {
        return None;
    }
    let mut view = function.clone();
    let original = function_register_reads(&mut view);
    let mut discounted = BTreeSet::new();
    let mut dropped = BTreeSet::new();
    drop_removed_operands(
        &mut view.body,
        &mut Receivers {
            n_regs: &mut view.n_regs,
            reg_types: &mut view.reg_types,
        },
        declarations,
        removed,
        match operands {
            Operands::Retarget => Operands::Retarget,
            Operands::Drop | Operands::Keep => Operands::Drop,
        },
        &mut discounted,
        &mut dropped,
    );
    if discounted.is_empty() {
        return None;
    }
    let mut erased = erase_unpassed_defaults(&mut view, declarations, &dropped, &original);
    view.reg_types.retain(|reg, _| !erased.contains(reg));
    erased.extend(erase_forward_chains(
        &mut view,
        declarations,
        &HashSet::new(),
        &original,
        module_scope,
    ));
    let mut undefined = Vec::new();
    if operands == Operands::Keep {
        view = function.clone();
        let mut kept = BTreeSet::new();
        drop_removed_operands(
            &mut view.body,
            &mut Receivers {
                n_regs: &mut view.n_regs,
                reg_types: &mut view.reg_types,
            },
            declarations,
            removed,
            Operands::Keep,
            &mut BTreeSet::new(),
            &mut kept,
        );
        erase_unpassed_defaults(&mut view, declarations, &kept, &original);
        erase_results(&mut view.body, &erased);
        erase_stored_slots(&mut view.body, &erased);
        undefined = kept
            .into_iter()
            .filter(|&reg| erased.contains(&reg) || reg >= function.n_regs)
            .map(Reg)
            .collect();
        view.reg_types
            .retain(|reg, _| !erased.contains(reg) || undefined.contains(&Reg(*reg)));
        crate::mir::param_uses::retire_unnamed_storage(&mut view);
    }
    Some(ArgumentForwards {
        function: view,
        discounted: discounted.into_iter().collect(),
        undefined,
    })
}

/// Whether `block` or their regions hold a direct call, a resolved method
/// call, a resolved operator, or a subscript read or store of a callee
/// `removed` names arguments of.
fn calls_removing<'a>(block: &MirBlock, removed: &dyn Fn(&str) -> Option<&'a [VarId]>) -> bool {
    block.instrs.iter().any(|instruction| {
        direct_call_target(instruction)
            .and_then(removed)
            .is_some_and(|slots| !slots.is_empty())
            || instruction_regions(instruction)
                .into_iter()
                .any(|region| calls_removing(region, removed))
    })
}

/// Where a view takes a register no instruction defines, for a call's
/// receiver its rewrite passes none of.
struct Receivers<'f> {
    n_regs: &'f mut u32,
    reg_types: &'f mut HashMap<u32, Ty>,
}

impl Receivers<'_> {
    /// A fresh register of the type `reg` holds.
    fn fresh(&mut self, reg: Reg) -> Reg {
        let fresh = Reg(*self.n_regs);
        *self.n_regs += 1;
        if let Some(ty) = self.reg_types.get(&reg.0).cloned() {
            self.reg_types.insert(fresh.0, ty);
        }
        fresh
    }

    /// A fresh `None` register: the result of the call a subscript store is.
    fn unit(&mut self) -> Reg {
        let fresh = Reg(*self.n_regs);
        *self.n_regs += 1;
        self.reg_types.insert(fresh.0, Ty::none());
        fresh
    }
}

/// Drop from each direct call in `block` and their regions the operands
/// of its callee's removed arguments or, by `operands`, keep them, adding each callee that lost one to `discounted` and each operand's
/// register to `dropped`.
///
/// A resolved operator is the call of the dunder it names, the receiver
/// its left operand, a subscript read the call of its accessor, and a
/// subscript store the call of its setter, the value its last argument:
/// the view that drops operands holds the call the elaborator rewrites
/// each to, the operator as the dunder's method call, the read shed of the
/// operands and contract arguments the accessor's removed arguments bound,
/// and the store as the setter's method call
/// ([`crate::mir::subscript_store_call`]), while the view that keeps them
/// leaves each instruction for the elaborator to rewrite. A read or store
/// whose callee removed its receiver takes a register no instruction
/// defines in its stead, as a method call does.
fn drop_removed_operands<'a>(
    block: &mut MirBlock,
    receivers: &mut Receivers<'_>,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [VarId]>,
    operands: Operands,
    discounted: &mut BTreeSet<String>,
    dropped: &mut BTreeSet<u32>,
) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            drop_removed_operands(
                region,
                receivers,
                declarations,
                removed,
                operands,
                discounted,
                dropped,
            );
        }
        drop_instruction_operands(
            &mut instruction.instr,
            receivers,
            declarations,
            removed,
            operands,
            discounted,
            dropped,
        );
    }
}

/// [`drop_removed_operands`] of the one `instruction`, its regions aside.
fn drop_instruction_operands<'a>(
    instruction: &mut MirInstr,
    receivers: &mut Receivers<'_>,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [VarId]>,
    operands: Operands,
    discounted: &mut BTreeSet<String>,
    dropped: &mut BTreeSet<u32>,
) {
    let callee = |target: &str| {
        removed(target)
            .filter(|slots| !slots.is_empty())
            .zip(declarations.function(target))
    };
    if operands == Operands::Retarget {
        retarget_call(
            instruction,
            receivers,
            declarations,
            removed,
            discounted,
            dropped,
        );
        return;
    }
    if let MirInstr::BinOp {
        op,
        dest,
        a,
        b,
        resolved: Some(target),
        raises,
        ..
    } = &mut *instruction
        && let Some(method) = operator_method(*op)
        && let Some((slots, declaration)) = callee(target)
    {
        if operands == Operands::Drop {
            *instruction = dunder_method_call(
                *dest,
                *a,
                method,
                Some(target.clone()),
                raises.take(),
                vec![*b],
            );
        } else {
            let mut changed = removed_argument_operands(declaration, slots, 1).contains(&0);
            if changed {
                dropped.insert(b.0);
            }
            if declaration.has_receiver && slots.contains(&0) {
                changed = true;
                let fresh = receivers.fresh(*a);
                *a = fresh;
                dropped.insert(fresh.0);
            }
            if changed {
                discounted.insert(target.to_string());
            }
            return;
        }
    }
    if let MirInstr::MultiSet { call, .. } = &mut *instruction
        && let Some((slots, declaration)) = callee(&call.target)
    {
        let target = call.target.to_string();
        // A store whose operands do not fill the setter's slots is no
        // call, and keeps them as the elaborator's store does.
        let rewritten = operands == Operands::Drop
            && subscript_store_call(instruction, receivers.unit(), &declaration.call_layout());
        if !rewritten {
            if keep_store_operands(instruction, receivers, declaration, slots, dropped) {
                discounted.insert(target);
            }
            return;
        }
    }
    if let Some(call) = instruction_subscript_call(instruction)
        && let Some((slots, declaration)) = callee(&call.target)
    {
        let target = call.target.to_string();
        let count = match &*instruction {
            MirInstr::MultiIndex { args, .. } => args.len(),
            _ => 1,
        };
        let positional = if call.arguments.is_empty() {
            BTreeSet::new()
        } else {
            removed_argument_operands(declaration, slots, count)
        };
        let receiver = declaration.has_receiver && slots.contains(&0);
        if positional.is_empty() && !receiver {
            return;
        }
        // The rewritten call passes no receiver, but still names its
        // struct's parameters, which its type spells, as a method
        // call's does.
        if receiver
            && let MirInstr::Index { base: object, .. } | MirInstr::MultiIndex { object, .. } =
                &mut *instruction
        {
            let fresh = receivers.fresh(*object);
            *object = fresh;
            dropped.insert(fresh.0);
        }
        match operands {
            Operands::Drop => {
                if let Some(call) = instruction_subscript_call_mut(instruction) {
                    shed_subscript_contract(call, declaration, slots, &positional);
                }
                let shed = shed_subscript_operands(instruction, &positional);
                dropped.extend(shed.into_iter().map(|reg| reg.0));
            }
            // The elaborator sheds the operands and the contract's
            // arguments as it names the accessor's generator.
            Operands::Keep => {
                let kept = subscript_operand_regs(instruction, &positional);
                dropped.extend(kept.into_iter().map(|reg| reg.0));
            }
            Operands::Retarget => {}
        }
        discounted.insert(target);
        return;
    }
    match &mut *instruction {
        MirInstr::Call {
            func,
            args,
            spread,
            receiver,
            ..
        } => {
            let Some((slots, declaration)) = callee(&func.0) else {
                return;
            };
            let positional = removed_call_operands(declaration, slots, args.len());
            // A call of a method without its receiver passes none, but
            // still names its struct's parameters, which the
            // receiver's type spells, as a static call's spelled
            // receiver does.
            if operands == Operands::Drop
                && crate::mir::passes_receiver(declaration)
                && positional.contains(&0)
                && receiver.is_none()
            {
                *receiver = receivers
                    .reg_types
                    .get(&args[0].0)
                    .map(|ty| crate::mir::receiver_value_ty(ty).clone());
            }
            let call = CallOperands { args, spread };
            if call.drop(positional, operands, dropped).is_some() {
                discounted.insert(func.0.to_string());
            }
        }
        MirInstr::MethodCall {
            recv,
            resolved: Some(target),
            args,
            spread,
            ..
        } => {
            let Some((slots, declaration)) = callee(target) else {
                return;
            };
            let name = target.to_string();
            // A collector spread whole binds its slot alone, as the
            // collector a call builds does.
            let call = CallOperands { args, spread };
            let positional = removed_argument_operands(declaration, slots, call.args.len());
            let mut changed = call.drop(positional, operands, dropped).is_some();
            if declaration.has_receiver && slots.contains(&0) {
                changed = true;
                // The rewritten call passes no receiver, but still
                // names its struct's parameters, which its type spells:
                // a register no instruction defines carries that type.
                let fresh = receivers.fresh(*recv);
                *recv = fresh;
                dropped.insert(fresh.0);
            }
            if changed {
                discounted.insert(name);
            }
        }
        _ => {}
    }
}

/// Rewrite `instruction`, if it is a direct call of a callee `removed`
/// names arguments of, to call that callee's clone without them
/// ([`rewrite_removed_argument_calls`]), adding the callee to `discounted`
/// and each operand the call no longer passes to `dropped`; a call no
/// rewrite fits stays as it is.
fn retarget_call<'a>(
    instruction: &mut MirInstr,
    receivers: &mut Receivers<'_>,
    declarations: &MirDeclarations,
    removed: &dyn Fn(&str) -> Option<&'a [VarId]>,
    discounted: &mut BTreeSet<String>,
    dropped: &mut BTreeSet<u32>,
) {
    let Some(target) = direct_call_target(instruction).map(str::to_string) else {
        return;
    };
    let Some(slots) = removed(&target).filter(|slots| !slots.is_empty()) else {
        return;
    };
    let clone = mojito_symbol::symbol::removed_argument_symbol(&target);
    let (Some(declaration), Some(cloned)) = (
        declarations.function(&target),
        declarations.function(&clone),
    ) else {
        return;
    };
    let original = instruction.clone();
    let n_regs = *receivers.n_regs;
    let mut shed = BTreeSet::new();
    let call = Retarget {
        declaration,
        cloned,
        clone: &clone,
        slots,
        declarations,
    };
    if call.rewrite(instruction, receivers, &mut shed) {
        discounted.insert(target);
        dropped.extend(shed);
    } else {
        *instruction = original;
        receivers.reg_types.retain(|reg, _| *reg < n_regs);
        *receivers.n_regs = n_regs;
    }
}

/// A direct call's callee, so `declaration`, and its clone without the
/// `slots` it removed, so `cloned`, named `clone`, among `declarations`.
struct Retarget<'d> {
    declaration: &'d MirFunctionDeclaration,
    cloned: &'d MirFunctionDeclaration,
    clone: &'d str,
    slots: &'d [VarId],
    declarations: &'d MirDeclarations,
}

impl Retarget<'_> {
    /// Rewrite `instruction` to call the clone, adding each operand it no
    /// longer passes to `dropped`; returns whether it fit.
    fn rewrite(
        &self,
        instruction: &mut MirInstr,
        receivers: &mut Receivers<'_>,
        dropped: &mut BTreeSet<u32>,
    ) -> bool {
        let receiver_removed = self.declaration.has_receiver && self.slots.contains(&0);
        if let MirInstr::BinOp {
            op,
            dest,
            a,
            b,
            resolved: Some(resolved),
            raises,
            ..
        } = instruction
            && let Some(method) = operator_method(*op)
        {
            if !self.operator_fits(*a, *b, receiver_removed, receivers) {
                return false;
            }
            *instruction = dunder_method_call(
                *dest,
                *a,
                method,
                Some(resolved.clone()),
                raises.take(),
                vec![*b],
            );
        }
        if matches!(instruction, MirInstr::MultiSet { .. }) {
            let unit = receivers.unit();
            if !subscript_store_call(instruction, unit, &self.declaration.call_layout()) {
                return false;
            }
        }
        let spelled = |reg: Reg, receivers: &Receivers<'_>| {
            receivers
                .reg_types
                .get(&reg.0)
                .map(|ty| crate::mir::receiver_value_ty(ty).clone())
        };
        match instruction {
            MirInstr::Index { .. } | MirInstr::MultiIndex { .. } => {
                let (count, object) = match &*instruction {
                    MirInstr::MultiIndex { args, object, .. } => (args.len(), *object),
                    MirInstr::Index { base, .. } => (1, *base),
                    _ => return false,
                };
                let Some(call) = instruction_subscript_call_mut(instruction) else {
                    return false;
                };
                let positional = if call.arguments.is_empty() {
                    BTreeSet::new()
                } else {
                    removed_argument_operands(self.declaration, self.slots, count)
                };
                shed_subscript_contract(call, self.declaration, self.slots, &positional);
                call.target = mojito_types::symbol_ref::SymbolRef::new(self.clone);
                let shed = shed_subscript_operands(instruction, &positional);
                dropped.extend(shed.into_iter().map(|reg| reg.0));
                if !receiver_removed {
                    return true;
                }
                let Some(ty) = spelled(object, receivers) else {
                    return false;
                };
                if !crate::mir::receiverless_subscript_call(instruction, self.cloned) {
                    return false;
                }
                if let MirInstr::Call { receiver, .. } = instruction {
                    *receiver = Some(ty);
                }
                true
            }
            MirInstr::Call {
                func,
                args,
                spread,
                receiver,
                ..
            } => {
                let positional = removed_call_operands(self.declaration, self.slots, args.len());
                // A call of a method without its receiver passes none, but
                // still names its struct's parameters, which the
                // receiver's type spells, as a static call's spelled
                // receiver does.
                if crate::mir::passes_receiver(self.declaration)
                    && positional.contains(&0)
                    && receiver.is_none()
                {
                    let Some(ty) = spelled(args[0], receivers) else {
                        return false;
                    };
                    *receiver = Some(ty);
                }
                let removed = CallOperands { args, spread }.remove(&positional);
                dropped.extend(removed.into_iter().map(|reg| reg.0));
                *func = crate::mir::FuncRef::named(self.clone);
                true
            }
            MirInstr::MethodCall {
                dest,
                recv,
                resolved: resolved @ Some(_),
                raises,
                args,
                capture_accesses,
                param_arg_regs,
                instantiated_args,
                spread,
                ..
            } => {
                let positional =
                    removed_argument_operands(self.declaration, self.slots, args.len());
                let removed = CallOperands { args, spread }.remove(&positional);
                dropped.extend(removed.into_iter().map(|reg| reg.0));
                if !receiver_removed {
                    *resolved = Some(mojito_types::symbol_ref::SymbolRef::new(self.clone));
                    return true;
                }
                let Some(ty) = spelled(*recv, receivers) else {
                    return false;
                };
                *instruction = MirInstr::Call {
                    dest: *dest,
                    func: crate::mir::FuncRef::named(self.clone),
                    raises: raises.take(),
                    args: std::mem::take(args),
                    capture_accesses: std::mem::take(capture_accesses),
                    param_arg_regs: std::mem::take(param_arg_regs),
                    receiver: Some(ty),
                    instantiated_args: std::mem::take(instantiated_args),
                    spread: *spread,
                    result: None,
                };
                true
            }
            _ => false,
        }
    }

    /// Whether a resolved operator over the values `a` and `b` is a call
    /// of the clone: one that passes neither where the callee receives it
    /// by address, which a value operand is not, as the call's receiver
    /// and argument are, the reference to the place that holds each.
    fn operator_fits(
        &self,
        a: Reg,
        b: Reg,
        receiver_removed: bool,
        receivers: &Receivers<'_>,
    ) -> bool {
        let value = |reg: Reg| receivers.reg_types.get(&reg.0);
        let receiver_fits = receiver_removed
            || value(a).is_some_and(|ty| {
                crate::mir::addressed_receiver(ty).is_some()
                    || crate::mir::by_address_receiver(self.declaration, ty, self.declarations)
                        .is_none()
            });
        let argument_fits = removed_argument_operands(self.declaration, self.slots, 1).contains(&0)
            || value(b).is_some_and(|ty| {
                crate::mir::by_address_parameter(self.declaration, self.declarations, 0).is_none()
                    || self
                        .declaration
                        .value_ty(0)
                        .is_some_and(|param| crate::mir::addressed_operand(ty, param).is_some())
            });
        receiver_fits && argument_fits
    }
}

/// Keep the operands a subscript store `instruction` passes for the
/// removed `slots` of its setter, so declared, adding their registers to
/// `dropped`, and give it a receiver no instruction defines
/// where the setter removed its own; returns whether it lost an operand.
///
/// The value binds its own slot among the indexes, as the call the store
/// is passes it ([`crate::mir::subscript_store_call`]).
fn keep_store_operands(
    instruction: &mut MirInstr,
    receivers: &mut Receivers<'_>,
    declaration: &MirFunctionDeclaration,
    slots: &[VarId],
    dropped: &mut BTreeSet<u32>,
) -> bool {
    let MirInstr::MultiSet {
        receiver,
        args,
        value,
        value_slot,
        ..
    } = instruction
    else {
        return false;
    };
    let operands = store_operands(
        args.iter()
            .map(|MirSubscriptArg::Index(reg)| *reg)
            .collect(),
        *value,
        *value_slot,
    );
    let positional = removed_argument_operands(declaration, slots, operands.len());
    let mut changed = !positional.is_empty();
    dropped.extend(
        positional
            .iter()
            .filter_map(|&index| operands.get(index))
            .map(|reg| reg.0),
    );
    if declaration.has_receiver && slots.contains(&0) {
        changed = true;
        let fresh = receivers.fresh(*receiver);
        *receiver = fresh;
        dropped.insert(fresh.0);
    }
    changed
}

/// The registers of a subscript `instruction`'s operands at the
/// `positional` indexes: an `index.get`'s index, a multi-subscript's
/// indexes and slices.
fn subscript_operand_regs(instruction: &MirInstr, positional: &BTreeSet<usize>) -> Vec<Reg> {
    match instruction {
        MirInstr::Index { index, .. } if positional.contains(&0) => vec![*index],
        MirInstr::MultiIndex { args, .. } => positional
            .iter()
            .filter_map(|&index| args.get(index))
            .map(|MirSubscriptArg::Index(reg)| *reg)
            .collect(),
        _ => Vec::new(),
    }
}

/// Remove from `operands` the `indexes`.
fn shed_indexes<T>(operands: &mut Vec<T>, indexes: &BTreeSet<usize>) {
    for &index in indexes.iter().rev() {
        if index < operands.len() {
            operands.remove(index);
        }
    }
}

/// Erase from `block` and their regions each slot a store of an `erased`
/// register defines, its stores, declarations, drops, and consumptions:
/// a slot the view erased as only stored to, whose stored value it erased.
fn erase_stored_slots(blocks: &mut MirBlock, erased: &HashSet<u32>) {
    fn stored(block: &MirBlock, erased: &HashSet<u32>, slots: &mut BTreeSet<VarId>) {
        for instruction in &block.instrs {
            if let MirInstr::DefVar { var, src, .. } = &**instruction
                && erased.contains(&src.0)
            {
                slots.insert(*var);
            }
            for region in instruction_regions(instruction) {
                stored(region, erased, slots);
            }
        }
    }
    fn erase(block: &mut MirBlock, slots: &BTreeSet<VarId>) {
        block.instrs.retain(|instruction| {
            crate::mir::param_uses::slot_marker(instruction).is_none_or(|var| !slots.contains(&var))
        });
        for instruction in &mut block.instrs {
            for region in instruction_regions_mut(instruction) {
                erase(region, slots);
            }
        }
    }
    let mut slots = BTreeSet::new();
    stored(blocks, erased, &mut slots);
    if !slots.is_empty() {
        erase(blocks, &slots);
    }
}

/// Remove from `blocks` and their regions each instruction that defines
/// only `erased` registers, and each store through an erased allocation.
fn erase_results(block: &mut MirBlock, erased: &HashSet<u32>) {
    block.instrs.retain_mut(|instruction| {
        for region in instruction_regions_mut(instruction) {
            erase_results(region, erased);
        }
        if let MirInstr::PopStore { pointer, .. } = &mut **instruction {
            return !erased.contains(&pointer.0);
        }
        let mut results = Vec::new();
        instruction_result_regs(instruction, &mut results);
        results.is_empty() || !results.iter().all(|reg| erased.contains(&reg.0))
    });
}

/// Each store, as its value and allocation, of an entry register of the
/// lowered body `function` into an allocation that store alone names, by
/// the read counts `reads`: the spill of a parameter nothing reads.
fn dead_parameter_spills(function: &MirFunction, reads: &HashMap<u32, u32>) -> Vec<(Reg, Reg)> {
    /// The allocations, the stores, and how many lifetime markers name
    /// each allocation, which reads nothing of it.
    #[derive(Default)]
    struct Spills {
        allocations: HashSet<u32>,
        stores: Vec<(Reg, Reg)>,
        marked: HashMap<u32, u32>,
    }
    fn walk(block: &MirBlock, spills: &mut Spills) {
        for instruction in &block.instrs {
            match &**instruction {
                MirInstr::StackAllocation { dest, .. } => {
                    spills.allocations.insert(dest.0);
                }
                MirInstr::PopStore { value, pointer } => spills.stores.push((*value, *pointer)),
                _ => {
                    for value in crate::mir::lifetime_marker_values(instruction).unwrap_or(&[]) {
                        *spills.marked.entry(value.0).or_default() += 1;
                    }
                }
            }
            for region in instruction_regions(instruction) {
                walk(region, spills);
            }
        }
    }
    if function.entry_regs.is_empty() {
        return Vec::new();
    }
    let entries: HashSet<u32> = function.entry_regs.iter().map(|reg| reg.0).collect();
    let mut spills = Spills::default();
    walk(&function.body, &mut spills);
    let Spills {
        allocations,
        mut stores,
        marked,
    } = spills;
    stores.retain(|(value, pointer)| {
        entries.contains(&value.0)
            && allocations.contains(&pointer.0)
            && reads.get(&pointer.0).copied()
                == Some(1 + marked.get(&pointer.0).copied().unwrap_or(0))
    });
    stores
}

/// Remove from `block` and its regions each allocation `spills` names,
/// its lifetime markers, and the store into it of the entry register it
/// maps to.
fn erase_spills(block: &mut MirBlock, spills: &HashMap<u32, u32>) {
    crate::mir::erase_lifetime_markers(block, &|value| spills.contains_key(&value.0));
    block.instrs.retain(|instruction| match &**instruction {
        MirInstr::StackAllocation { dest, .. } => !spills.contains_key(&dest.0),
        MirInstr::PopStore { value, pointer } => spills.get(&pointer.0) != Some(&value.0),
        _ => true,
    });
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            erase_spills(region, spills);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::MirTerm;

    /// A lowered body of two `Int` parameters, each spilled by its entry
    /// store, of which it reads only the second's allocation.
    fn spilled_parameters() -> MirFunction {
        let ty = |reg: u32| {
            let int = Ty::int();
            (
                reg,
                if reg % 2 == 1 {
                    Ty::kgen_pointer(int, mojito_types::types::AddressSpaceSlot::GENERIC)
                } else {
                    int
                },
            )
        };
        MirFunction {
            n_params: 2,
            entry_regs: vec![Reg(0), Reg(2)],
            n_regs: 5,
            reg_types: (0..5).map(ty).collect(),
            body: MirBlock {
                instrs: vec![
                    MirInstr::StackAllocation {
                        dest: Reg(1),
                        name: Some("a".to_string()),
                    }
                    .into(),
                    MirInstr::PopStore {
                        value: Reg(0),
                        pointer: Reg(1),
                    }
                    .into(),
                    MirInstr::StackAllocation {
                        dest: Reg(3),
                        name: Some("b".to_string()),
                    }
                    .into(),
                    MirInstr::PopStore {
                        value: Reg(2),
                        pointer: Reg(3),
                    }
                    .into(),
                    MirInstr::PopLoad {
                        dest: Reg(4),
                        pointer: Reg(3),
                    }
                    .into(),
                ],
                term: MirTerm::Return(Some(Reg(4))),
            },
            ..MirFunction::default()
        }
    }

    /// `f(a: Int, b: Int)` over [`spilled_parameters`], with the given
    /// positional-only and keyword-only markers.
    fn two_parameters(
        positional_only: Option<usize>,
        keyword_only: Option<usize>,
    ) -> MirFunctionDeclaration {
        MirFunctionDeclaration {
            lowered_name: "f".into(),
            param_names: vec!["a".into(), "b".into()],
            param_types: vec![Ty::int(), Ty::int()],
            defaults: vec![None, None],
            required: vec![true, true],
            variadic: None,
            variadic_convention: None,
            variadic_index: None,
            kw_variadic: None,
            kw_variadic_convention: None,
            positional_only,
            keyword_only,
            param_decls: Vec::new(),
            has_receiver: false,
            receiver_convention: None,
            param_conventions: vec![None, None],
            ret_ty: Ty::int(),
            returns_reference: false,
            result_convention: mojito_checked::checked::ResultConvention::Direct,
            raises: false,
            error_ty: None,
            ref_params: vec![false, false],
            receiver_ref: None,
            availability: Vec::new(),
            enclosing: None,
            region_binders: Vec::new(),
            inline: mojito_checked::declaration::InlineLevel::default(),
            provenance: mojito_checked::declaration::FunctionProvenance::default(),
        }
    }

    #[test]
    fn a_marker_no_kept_parameter_stands_behind_goes() {
        let function = spilled_parameters();
        let without =
            |declaration, slot| without_removed_arguments(&function, &declaration, &[slot]).1;
        assert_eq!(without(two_parameters(None, Some(1)), 1).keyword_only, None);
        assert_eq!(
            without(two_parameters(None, Some(1)), 0).keyword_only,
            Some(0)
        );
        assert_eq!(
            without(two_parameters(Some(1), None), 0).positional_only,
            None
        );
        assert_eq!(
            without(two_parameters(Some(1), None), 1).positional_only,
            Some(1)
        );
    }

    #[test]
    fn a_parameter_only_spilled_is_unread() {
        assert_eq!(
            read_entry_registers(&spilled_parameters()),
            BTreeSet::from([1])
        );
    }

    #[test]
    fn retiring_a_lowered_parameter_erases_its_spill() {
        let mut function = spilled_parameters();
        crate::mir::retire_parameters(&mut function, &BTreeSet::from([0]));
        assert_eq!(function.entry_regs, vec![Reg(2)]);
        assert!(!function.reg_types.contains_key(&1));
        assert!(function.body.instrs.iter().all(|instruction| !matches!(
            &**instruction,
            MirInstr::StackAllocation { dest: Reg(1), .. }
                | MirInstr::PopStore { value: Reg(0), .. }
        )));
        // The read parameter's spill stays.
        assert_eq!(function.body.instrs.len(), 3);
    }

    #[test]
    fn retiring_a_forwarded_lowered_parameter_keeps_its_type() {
        let mut function = MirFunction {
            n_params: 1,
            entry_regs: vec![Reg(0)],
            n_regs: 2,
            reg_types: [(0, Ty::int()), (1, Ty::none())].into_iter().collect(),
            body: MirBlock {
                instrs: vec![
                    MirInstr::Call {
                        dest: Reg(1),
                        func: crate::mir::FuncRef::named("g"),
                        raises: None,
                        args: vec![Reg(0)],
                        capture_accesses: Vec::new(),
                        param_arg_regs: Vec::new(),
                        receiver: None,
                        instantiated_args: Vec::new(),
                        spread: None,
                        result: None,
                    }
                    .into(),
                ],
                term: MirTerm::Return(None),
            },
            ..MirFunction::default()
        };
        crate::mir::retire_parameters(&mut function, &BTreeSet::from([0]));
        assert!(function.entry_regs.is_empty());
        // The call keeps the operand for the elaborator to drop.
        assert_eq!(function.reg_types.get(&0), Some(&Ty::int()));
    }
}
