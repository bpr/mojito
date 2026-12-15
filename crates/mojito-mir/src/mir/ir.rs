//! Flattened MIR data model shared by lowering, analysis, and execution.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

/// Whether the callee is responsible for running a parameter's `__deinit__` when
/// it reaches its last use still initialized — i.e. a plain consuming `var`
/// parameter (the caller transferred ownership; the callee must destroy it).
///
/// A `deinit` parameter is deliberately excluded: it is the destructor/
/// move-source convention (`__deinit__(deinit self)`, `__moveinit__(out self,
/// deinit other)`). Such a value is *consumed* — the function body transfers
/// its resources (move-only fields with `^`, copyable fields by copy) — so
/// auto-running its whole-value `__deinit__` at function end would destroy a value
/// whose resources already moved elsewhere, double-freeing it.
#[allow(
    clippy::ref_option,
    clippy::trivially_copy_pass_by_ref,
    reason = "TODO: take Option<&T>; TODO: take by value and update the call sites"
)]
pub(super) const fn is_owned(c: &Option<ArgConvention>) -> bool {
    matches!(c, Some(ArgConvention::Var))
}

/// Whether an argument convention is `deinit` — the destructor/move-source
/// convention (`__deinit__(deinit self)`, `__moveinit__(out self, deinit other)`).
/// The callee is responsible for tearing the value down, but as a *consume*:
/// its fields die by their own drops while its whole-value `__deinit__` is
/// skipped (its resources moved into the receiver), so drop elaboration ends
/// such a parameter with `ConsumeVar` rather than `DropVar`.
#[allow(
    clippy::ref_option,
    clippy::trivially_copy_pass_by_ref,
    reason = "TODO: take Option<&T>; TODO: take by value and update the call sites"
)]
pub(super) const fn is_deinit(c: &Option<ArgConvention>) -> bool {
    matches!(c, Some(ArgConvention::Deinit))
}

/// A fresh register of `function`, of type `ty`, located at `span` when it
/// has a location.
pub fn fresh_register(function: &mut MirFunction, ty: Ty, span: Option<&SourceSpan>) -> Reg {
    let reg = Reg(function.n_regs);
    function.n_regs += 1;
    function.reg_types.insert(reg.0, ty);
    if let Some(span) = span {
        function.spans.0.insert(reg.0, (span.clone(), None));
    }
    reg
}

/// Every region an instruction holds, each its one block.
///
/// The order is fixed: an `if`'s then region, each elif's condition and
/// then regions, and its else region; a loop's body; a `comptime if`'s arms
/// and its else region; a `comptime for`'s body and else region; a `try`'s
/// body, each handler in order, and its else part.
pub fn instruction_regions(instruction: &MirInstr) -> Vec<&MirBlock> {
    match instruction {
        MirInstr::If {
            then,
            elifs,
            orelse,
            ..
        } => std::iter::once(&**then)
            .chain(elifs.iter().flat_map(|elif| [&elif.cond, &elif.then]))
            .chain(std::iter::once(&**orelse))
            .collect(),
        MirInstr::Loop { body, .. } => vec![body],
        MirInstr::ComptimeIf { arms, orelse, .. } => {
            arms.iter().chain(std::iter::once(&**orelse)).collect()
        }
        MirInstr::ComptimeFor { body, orelse, .. } => vec![body, orelse],
        MirInstr::Match { cases, orelse, .. } => cases
            .iter()
            .map(|case| &case.body)
            .chain(std::iter::once(&**orelse))
            .collect(),
        MirInstr::Try {
            body,
            handlers,
            orelse,
            ..
        } => std::iter::once(&**body)
            .chain(handlers.iter().map(|handler| &handler.block))
            .chain(orelse.as_deref())
            .collect(),
        _ => Vec::new(),
    }
}

/// [`instruction_regions`], mutably.
pub fn instruction_regions_mut(instruction: &mut MirInstr) -> Vec<&mut MirBlock> {
    match instruction {
        MirInstr::If {
            then,
            elifs,
            orelse,
            ..
        } => std::iter::once(&mut **then)
            .chain(
                elifs
                    .iter_mut()
                    .flat_map(|elif| [&mut elif.cond, &mut elif.then]),
            )
            .chain(std::iter::once(&mut **orelse))
            .collect(),
        MirInstr::Loop { body, .. } => vec![body],
        MirInstr::ComptimeIf { arms, orelse, .. } => arms
            .iter_mut()
            .chain(std::iter::once(&mut **orelse))
            .collect(),
        MirInstr::ComptimeFor { body, orelse, .. } => vec![body, orelse],
        MirInstr::Match { cases, orelse, .. } => cases
            .iter_mut()
            .map(|case| &mut case.body)
            .chain(std::iter::once(&mut **orelse))
            .collect(),
        MirInstr::Try {
            body,
            handlers,
            orelse,
            ..
        } => std::iter::once(&mut **body)
            .chain(handlers.iter_mut().map(|handler| &mut handler.block))
            .chain(orelse.as_deref_mut())
            .collect(),
        _ => Vec::new(),
    }
}

/// Every register an instruction of `block` defines, at any depth: its
/// results, and a region op's results and region arguments.
pub fn defined_registers(block: &MirBlock, out: &mut Vec<Reg>) {
    for instruction in super::nested_instructions(block) {
        super::verify::instruction_result_regs(instruction, out);
    }
}

/// Visit every register `blocks` define or read, at any depth.
pub fn for_each_register(block: &mut MirBlock, visit: &mut impl FnMut(&mut Reg)) {
    for instruction in &mut block.instrs {
        instruction_regs_mut(instruction)
            .into_iter()
            .for_each(&mut *visit);
        for region in instruction_regions_mut(instruction) {
            for_each_register(region, visit);
        }
    }
    terminator_regs_mut(&mut block.term)
        .into_iter()
        .for_each(&mut *visit);
}

/// Every register a terminator reads, mutably.
pub fn terminator_regs_mut(term: &mut MirTerm) -> Vec<&mut Reg> {
    match term {
        MirTerm::ElifCond { cond, values } => std::iter::once(cond).chain(values).collect(),
        MirTerm::Return(Some(reg)) => vec![reg],
        MirTerm::Yield(values)
        | MirTerm::TryRaise { values, .. }
        | MirTerm::TryYield(values)
        | MirTerm::ComptimeYield(values)
        | MirTerm::MatchNext(values)
        | MirTerm::MatchComplete(values)
        | MirTerm::ComptimeBreak(values)
        | MirTerm::ComptimeContinue(values)
        | MirTerm::Break { values, .. }
        | MirTerm::Continue { values, .. } => values.iter_mut().collect(),
        MirTerm::Return(None) | MirTerm::ErrorReturn | MirTerm::Unreachable => Vec::new(),
    }
}

/// Every register a terminator reads.
pub fn terminator_regs(term: &MirTerm) -> Vec<Reg> {
    match term {
        MirTerm::ElifCond { cond, values } => std::iter::once(*cond)
            .chain(values.iter().copied())
            .collect(),
        MirTerm::Return(Some(reg)) => vec![*reg],
        MirTerm::Yield(values)
        | MirTerm::TryRaise { values, .. }
        | MirTerm::TryYield(values)
        | MirTerm::ComptimeYield(values)
        | MirTerm::MatchNext(values)
        | MirTerm::MatchComplete(values)
        | MirTerm::ComptimeBreak(values)
        | MirTerm::ComptimeContinue(values)
        | MirTerm::Break { values, .. }
        | MirTerm::Continue { values, .. } => values.clone(),
        MirTerm::Return(None) | MirTerm::ErrorReturn | MirTerm::Unreachable => Vec::new(),
    }
}

/// The kind of region op a region terminator leaves to.
///
/// A `break`/`continue` names the nearest loop carrying its label (any loop
/// when it has none), `comptime.for.break`/`continue` the nearest `comptime
/// for`, `match.next`/`match.complete` the nearest `match` case, and a
/// labelled `raise` the body of the nearest `try` carrying its label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionFrame {
    Loop(Option<LoopLabel>),
    ComptimeFor,
    MatchCase,
    Try(TryLabel),
}

impl RegionFrame {
    /// Whether a terminator naming `self` resolves to the enclosing frame
    /// `frame`.
    pub fn names(self, frame: Self) -> bool {
        match (self, frame) {
            (Self::Loop(label), Self::Loop(found)) => label.is_none() || found == label,
            (Self::ComptimeFor, Self::ComptimeFor) | (Self::MatchCase, Self::MatchCase) => true,
            (Self::Try(label), Self::Try(found)) => label == found,
            _ => false,
        }
    }
}

/// The frame a region terminator leaves to, and whether it resumes that
/// frame (a `continue`, `comptime.for.continue`, or `match.next`) or leaves
/// it; `None` for every other terminator.
pub const fn region_exit(term: &MirTerm) -> Option<(RegionFrame, bool)> {
    match term {
        MirTerm::Break { label, .. } => Some((RegionFrame::Loop(*label), false)),
        MirTerm::Continue { label, .. } => Some((RegionFrame::Loop(*label), true)),
        MirTerm::ComptimeBreak(_) => Some((RegionFrame::ComptimeFor, false)),
        MirTerm::ComptimeContinue(_) => Some((RegionFrame::ComptimeFor, true)),
        MirTerm::MatchComplete(_) => Some((RegionFrame::MatchCase, false)),
        MirTerm::MatchNext(_) => Some((RegionFrame::MatchCase, true)),
        _ => None,
    }
}

/// What lies between a region op and a `break`, `continue`, or
/// `match.next` that leaves it or resumes it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BreakSite {
    /// The exit sits in a `try` part the op holds.
    pub in_try_part: bool,
}

/// Visit the `values` of every `break` that leaves the loop labelled
/// `label` whose body is `body`, with what lies between them.
///
/// A break resolves as `RemoveUnusedLoopResults`' `getParentLoop` resolves
/// it: an unlabelled one leaves the nearest loop, a labelled one the
/// nearest carrying its label.
pub fn loop_breaks_mut(
    body: &mut MirBlock,
    label: Option<LoopLabel>,
    visit: &mut impl FnMut(&mut Vec<Reg>, BreakSite),
) {
    exits_in(
        body,
        label,
        false,
        &mut Vec::new(),
        BreakSite::default(),
        visit,
    );
}

/// Visit the `values` of every `continue` that resumes the loop labelled
/// `label` whose body is `body`, with what lies between them.
///
/// A continue resolves as [`loop_breaks_mut`]'s breaks do, as
/// `RemoveUnusedLoopArgs`' `getParentLoop` resolves it.
pub fn loop_continues_mut(
    body: &mut MirBlock,
    label: Option<LoopLabel>,
    visit: &mut impl FnMut(&mut Vec<Reg>, BreakSite),
) {
    exits_in(
        body,
        label,
        true,
        &mut Vec::new(),
        BreakSite::default(),
        visit,
    );
}

/// Visit the `values` of every `match.next` that leaves the `match` case
/// whose body is `case`, with what lies between them.
///
/// A `match.next` resolves as `MatchOp::getCaseRegionIndexContaining`
/// resolves it: it names the nearest `match` whose case region holds it, so
/// a nested match's cases capture their own and its `else` region does not.
pub fn match_nexts_mut(case: &mut MirBlock, visit: &mut impl FnMut(&mut Vec<Reg>, BreakSite)) {
    case_exits_in(case, true, BreakSite::default(), visit);
}

/// Visit the `values` of every `match.complete` that leaves the `match`
/// case whose body is `case`, with what lies between them.
///
/// A `match.complete` resolves as `MatchCompleteOp::isParentNode`
/// (`containsInCaseRegion`) resolves it, as [`match_nexts_mut`]'s
/// `match.next`s do.
pub fn match_completes_mut(case: &mut MirBlock, visit: &mut impl FnMut(&mut Vec<Reg>, BreakSite)) {
    case_exits_in(case, false, BreakSite::default(), visit);
}

/// Visit the handler index and `values` of every `raise` that enters a
/// handler of the `try` labelled `label` whose body is `body`.
///
/// A raise resolves as `TryRaiseOp`'s label does: it names the nearest
/// enclosing `try` carrying its label whose body holds it, so a nested
/// `try` carrying the same label captures its body's raises, and its
/// handlers' and `else`'s reach this one.
pub fn try_raises_mut(
    block: &mut MirBlock,
    label: TryLabel,
    visit: &mut impl FnMut(u32, &mut Vec<Reg>),
) {
    for instruction in &mut block.instrs {
        match &mut **instruction {
            MirInstr::Try {
                label: inner,
                handlers,
                orelse,
                ..
            } if *inner == label => {
                for region in handlers
                    .iter_mut()
                    .map(|handler| &mut handler.block)
                    .chain(orelse.as_deref_mut())
                {
                    try_raises_mut(region, label, visit);
                }
            }
            _ => {
                for region in instruction_regions_mut(instruction) {
                    try_raises_mut(region, label, visit);
                }
            }
        }
    }
    if let MirTerm::TryRaise {
        label: found,
        handler,
        values,
    } = &mut block.term
        && *found == label
    {
        visit(*handler, values);
    }
}

/// Visit the `values` of every `comptime.for.break` that leaves the
/// `comptime for` whose body is `body`, with what lies between them.
///
/// A `comptime.for.break` resolves as `ComptimeForBreakOp::isParentNode`
/// (`isa<ComptimeForOp>`) resolves it: it names the nearest enclosing
/// `comptime for`.
pub fn comptime_for_breaks_mut(
    body: &mut MirBlock,
    visit: &mut impl FnMut(&mut Vec<Reg>, BreakSite),
) {
    comptime_exits_in(body, false, BreakSite::default(), visit);
}

/// Visit the `values` of every `comptime.for.continue` that resumes the
/// `comptime for` whose body is `body`, with what lies between them,
/// resolved as [`comptime_for_breaks_mut`]'s breaks are.
pub fn comptime_for_continues_mut(
    body: &mut MirBlock,
    visit: &mut impl FnMut(&mut Vec<Reg>, BreakSite),
) {
    comptime_exits_in(body, true, BreakSite::default(), visit);
}

/// Resolve each replaced register through chains of replacements.
pub fn resolve_replacements<S: std::hash::BuildHasher>(
    replaced: &HashMap<u32, Reg, S>,
) -> HashMap<u32, Reg> {
    replaced
        .keys()
        .map(|&reg| {
            let mut root = replaced[&reg];
            for _ in 0..replaced.len() {
                match replaced.get(&root.0) {
                    Some(next) => root = *next,
                    None => break,
                }
            }
            (reg, root)
        })
        .collect()
}

/// The registers `instruction` reads, its regions' aside.
///
/// That is every register it names ([`instruction_regs_mut`]) but each of
/// its own results once, so a register both read and defined is still
/// read.
///
/// The results are skipped through a sorted list, so a region op carrying
/// many values costs no more than its registers.
pub fn instruction_read_regs_mut(instruction: &mut MirInstr) -> Vec<&mut Reg> {
    let mut results = Vec::new();
    verify::instruction_result_regs(instruction, &mut results);
    results.sort_unstable_by_key(|reg| reg.0);
    let mut skipped = vec![false; results.len()];
    instruction_regs_mut(instruction)
        .into_iter()
        .filter(|reg| {
            let first = results.partition_point(|result| result.0 < reg.0);
            let unskipped = (first..results.len())
                .take_while(|&at| results[at] == **reg)
                .find(|&at| !skipped[at]);
            unskipped.map(|at| skipped[at] = true).is_none()
        })
        .collect()
}

/// Rewrite every read in `blocks`, at any depth, of a key of `roots` to its
/// root; definitions are left alone.
pub fn replace_register_reads<S: std::hash::BuildHasher>(
    block: &mut MirBlock,
    roots: &HashMap<u32, Reg, S>,
) {
    if roots.is_empty() {
        return;
    }
    for instruction in &mut block.instrs {
        for reg in instruction_read_regs_mut(instruction) {
            if let Some(root) = roots.get(&reg.0) {
                *reg = *root;
            }
        }
        for region in instruction_regions_mut(instruction) {
            replace_register_reads(region, roots);
        }
    }
    for reg in terminator_regs_mut(&mut block.term) {
        if let Some(root) = roots.get(&reg.0) {
            *reg = *root;
        }
    }
}

/// Every compile-time argument slot an instruction carries, mutably.
///
/// They are a call's bracket arguments, a subscript call's, and a
/// constructed element, and none of a `try` region's blocks, which the
/// caller walks itself.
pub fn instruction_param_args_mut(instruction: &mut MirInstr) -> Vec<&mut MirParamArg> {
    match instruction {
        MirInstr::Call { param_arg_regs, .. }
        | MirInstr::CallIndirect { param_arg_regs, .. }
        | MirInstr::MethodCall { param_arg_regs, .. }
        | MirInstr::CallParam { param_arg_regs, .. } => param_arg_regs.iter_mut().collect(),
        MirInstr::Index { call, .. } | MirInstr::MultiIndex { call, .. } => call
            .iter_mut()
            .flat_map(|call| call.param_arg_regs.iter_mut())
            .collect(),
        MirInstr::MultiSet { call, .. } => call.param_arg_regs.iter_mut().collect(),
        _ => Vec::new(),
    }
}

/// The method a binary operator `op` on a nominal left operand calls, its
/// left operand the receiver; `in` and `not in`, which dispatch on the
/// right operand, call none.
pub fn operator_method(op: InfixOp) -> Option<&'static str> {
    op.dunder()
        .filter(|_| !matches!(op, InfixOp::In | InfixOp::NotIn))
}

/// The call of the operator method `method` on `recv` that a nominal
/// operator, prefix, or builtin conversion is, passing `args` past the
/// receiver, as upstream's parser spells `a + b` as `a.__add__(b)`.
pub fn dunder_method_call(
    dest: Reg,
    recv: Reg,
    method: &str,
    resolved: Option<SymbolRef>,
    raises: Option<Raises>,
    args: Vec<Reg>,
) -> MirInstr {
    MirInstr::MethodCall {
        dest,
        recv,
        method: method.to_string(),
        resolved,
        raises,
        reference_result: None,
        result_adapter: None,
        args,
        recv_writes: false,
        receiver_convention: None,
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        param_decls: Vec::new(),
        instantiated_args: Vec::new(),
        spread: None,
        refined_bound: None,
    }
}

/// Rewrite a subscript store `instruction` into the call it is; returns
/// whether it was one.
///
/// The call is `object.__setitem__(indexes..., value)` in the setter's
/// layout ([`placed_operands`]), its `None` result `dest`, as upstream's
/// `a[i] = v` is that call: the value binds its own slot
/// ([`store_operands`]), the setter's last unless a keyword-only index
/// follows it. Where the setter, whose operands are in `layout`, collects
/// its indexes, each with its place, the collector the store builds is the
/// operand the call spreads, as a call building one passes it. The call
/// takes the contract's target, compile-time parameter list and
/// application, error edge, receiver convention, and capture accesses. A
/// store whose operands do not fill the setter's slots is no call and
/// stays as it is.
pub fn subscript_store_call(
    instruction: &mut MirInstr,
    dest: Reg,
    layout: &mojito_ast::call::CallLayout,
) -> bool {
    let MirInstr::MultiSet {
        args,
        value,
        value_slot,
        ..
    } = &*instruction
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
    let Some((positional, spread)) = placed_operands(layout, operands) else {
        return false;
    };
    let MirInstr::MultiSet { receiver, call, .. } =
        std::mem::replace(instruction, MirInstr::Unsupported(String::new()))
    else {
        return false;
    };
    let call = *call;
    *instruction = MirInstr::MethodCall {
        dest,
        recv: receiver,
        method: "__setitem__".to_string(),
        resolved: Some(call.target),
        raises: call.raises,
        reference_result: None,
        result_adapter: None,
        args: positional,
        recv_writes: !matches!(
            call.receiver_convention,
            Some(mojito_ast::ast::ArgConvention::Imm)
        ),
        receiver_convention: call.receiver_convention,
        capture_accesses: call.capture_accesses,
        param_arg_regs: call.param_arg_regs,
        param_decls: call.param_decls,
        instantiated_args: call.instantiated_args,
        spread,
        refined_bound: call.refined_bound.map(MirRefinedBound::boxed),
    };
    true
}

/// A subscript store's operands in its setter's layout.
///
/// That is `indexes` with `value` at the position its `value_slot` names
/// ([`MirInstr::MultiSet`]), after them while it names none, as upstream
/// binds the value by the name of the parameter it is passed to.
pub fn store_operands<T>(mut indexes: Vec<T>, value: T, value_slot: Option<usize>) -> Vec<T> {
    let position = value_slot.map_or(indexes.len(), |slot| slot.min(indexes.len()));
    indexes.insert(position, value);
    indexes
}

/// Rewrite a subscript read `instruction` into the call it is; returns
/// whether it was one.
///
/// The call is `object.__getitem__(indexes...)` in the accessor's layout
/// ([`placed_operands`]), as upstream's `a[i]` is that call; an accessor
/// keyed on value parameters of its own (`__getitem_param__`) takes no
/// runtime index. A read whose operands do not fill the accessor's slots
/// is no call and stays as it is.
pub fn subscript_read_call(
    instruction: &mut MirInstr,
    layout: &mojito_ast::call::CallLayout,
) -> bool {
    let operands = match &*instruction {
        MirInstr::Index {
            index,
            call: Some(_),
            ..
        } => (!layout.is_empty()).then_some(*index).into_iter().collect(),
        MirInstr::MultiIndex {
            args,
            call: Some(_),
            ..
        } => args
            .iter()
            .map(|MirSubscriptArg::Index(reg)| *reg)
            .collect(),
        _ => return false,
    };
    let Some((positional, spread)) = placed_operands(layout, operands) else {
        return false;
    };
    let (MirInstr::Index {
        dest,
        base: recv,
        call: Some(call),
        ..
    }
    | MirInstr::MultiIndex {
        dest,
        object: recv,
        call: Some(call),
        ..
    }) = std::mem::replace(instruction, MirInstr::Unsupported(String::new()))
    else {
        return false;
    };
    let call = *call;
    *instruction = MirInstr::MethodCall {
        dest,
        recv,
        method: "__getitem__".to_string(),
        resolved: Some(call.target),
        raises: call.raises,
        reference_result: call.reference_result.map(Box::new),
        result_adapter: None,
        args: positional,
        recv_writes: !matches!(
            call.receiver_convention,
            None | Some(mojito_ast::ast::ArgConvention::Imm)
        ),
        receiver_convention: call.receiver_convention,
        capture_accesses: call.capture_accesses,
        param_arg_regs: call.param_arg_regs,
        param_decls: call.param_decls,
        instantiated_args: call.instantiated_args,
        spread,
        refined_bound: call.refined_bound.map(MirRefinedBound::boxed),
    };
    true
}

/// Rewrite a subscript read `instruction` into the receiverless call of its
/// accessor's generator; returns whether it was one.
///
/// The call names the instance the contract names, as upstream's rewritten
/// call of an accessor that never reads `self` passes none. It passes the
/// indexes the read passes, each with its place, the collector the read
/// builds the operand it spreads, as the accessor, so `declared`, binds
/// them, and takes the contract's application, error edge, and capture
/// accesses. A read whose operands do not fill the accessor's slots is no
/// call and stays as it is.
pub fn receiverless_subscript_call(
    instruction: &mut MirInstr,
    declared: &MirFunctionDeclaration,
) -> bool {
    let (dest, args) = match &*instruction {
        MirInstr::Index {
            dest,
            index,
            call: Some(_),
            ..
        } => (*dest, vec![*index]),
        MirInstr::MultiIndex {
            dest,
            args,
            call: Some(_),
            ..
        } => (
            *dest,
            args.iter()
                .map(|MirSubscriptArg::Index(reg)| *reg)
                .collect(),
        ),
        _ => return false,
    };
    let Some((args, spread)) = placed_operands(&declared.call_layout(), args) else {
        return false;
    };
    let (MirInstr::Index {
        call: Some(call), ..
    }
    | MirInstr::MultiIndex {
        call: Some(call), ..
    }) = std::mem::replace(instruction, MirInstr::Unsupported(String::new()))
    else {
        return false;
    };
    *instruction = MirInstr::Call {
        dest,
        func: FuncRef::named(&call.target),
        raises: call.raises,
        args,
        capture_accesses: call.capture_accesses,
        param_arg_regs: call.param_arg_regs,
        receiver: None,
        instantiated_args: call.instantiated_args,
        spread,
    };
    true
}

/// The checker-selected `__getitem__`/`__setitem__` call a subscript
/// instruction carries, if any.
pub fn instruction_subscript_call(instruction: &MirInstr) -> Option<&MirSubscriptCall> {
    match instruction {
        MirInstr::Index { call, .. } | MirInstr::MultiIndex { call, .. } => call.as_deref(),
        MirInstr::MultiSet { call, .. } => Some(call),
        _ => None,
    }
}

/// [`instruction_subscript_call`], mutably.
pub fn instruction_subscript_call_mut(instruction: &mut MirInstr) -> Option<&mut MirSubscriptCall> {
    match instruction {
        MirInstr::Index { call, .. } | MirInstr::MultiIndex { call, .. } => call.as_deref_mut(),
        MirInstr::MultiSet { call, .. } => Some(call),
        _ => None,
    }
}

/// The capture accesses an instruction records: static ownership facts
/// whose roots name the same slots the body addresses.
pub fn capture_accesses(instruction: &MirInstr) -> &[MirCaptureAccess] {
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
        } => capture_accesses,
        MirInstr::Index {
            call: Some(call), ..
        }
        | MirInstr::MultiIndex {
            call: Some(call), ..
        }
        | MirInstr::MultiSet { call, .. } => &call.capture_accesses,
        _ => &[],
    }
}

/// Add every register read in `blocks`, their regions included, to
/// `reads`. Each register an instruction names counts as a read but its
/// own results, so an operand no enumeration classifies is kept alive.
pub fn count_register_reads(block: &mut MirBlock, reads: &mut [u32]) {
    let count = |reads: &mut [u32], reg: &Reg| {
        if let Some(count) = reads.get_mut(reg.0 as usize) {
            *count += 1;
        }
    };
    for instruction in &mut block.instrs {
        for reg in instruction_read_regs_mut(instruction) {
            count(reads, reg);
        }
        for region in instruction_regions_mut(instruction) {
            count_register_reads(region, reads);
        }
    }
    for reg in terminator_regs_mut(&mut block.term) {
        count(reads, reg);
    }
}

/// How many times `function` reads each of its registers.
///
/// That is what its body reads ([`count_register_reads`]), and its error
/// slot's address once per `lit.error_return`, which hands the slot to the
/// caller, so the slot lives while a raise out of the function does even
/// when nothing stores into it, as upstream's error slot is an argument of
/// the function.
pub fn function_register_reads(function: &mut MirFunction) -> Vec<u32> {
    register_reads(&mut function.body, function.error_slot, function.n_regs)
}

/// Whether a `pointer.convert` from `value` to `dest` keeps its operand's
/// type, origins included: a cast MLIR folds to its operand.
///
/// A `!lit.ref` of another origin stays, since a region result or
/// `pop.select` types its operands by their origins.
pub fn identity_conversion<S: std::hash::BuildHasher>(
    dest: Reg,
    value: Reg,
    reg_types: &HashMap<u32, Ty, S>,
) -> bool {
    reg_types
        .get(&dest.0)
        .is_some_and(|ty| reg_types.get(&value.0) == Some(ty))
}

/// Each supplied compile-time argument with a run-time register paired
/// with the declaration it names, and that register.
pub fn matched_parameter_arguments<'a>(
    decls: &'a [ParamDecl],
    arguments: &'a [MirParamArg],
) -> Vec<(&'a ParamDecl, Reg, &'a MirParamArg)> {
    supplied_parameter_arguments(decls, arguments)
        .into_iter()
        .filter_map(|(declaration, argument)| {
            argument
                .value
                .map(|value_reg| (declaration, value_reg, argument))
        })
        .collect()
}

/// Each supplied compile-time argument paired with the declaration of
/// `decls` it names ([`MirParamArg::declaration_index`]).
///
/// A closed value or type argument with no register, and an erased origin
/// argument, is included; an argument naming no declaration is dropped.
pub fn supplied_parameter_arguments<'a>(
    decls: &'a [ParamDecl],
    arguments: &'a [MirParamArg],
) -> Vec<(&'a ParamDecl, &'a MirParamArg)> {
    arguments
        .iter()
        .filter_map(|argument| Some((&decls[argument.declaration_index(decls)?], argument)))
        .collect()
}

/// Every register an instruction defines or reads, mutably.
///
/// The registers of its places and subscript arguments are included, and
/// none of a region's blocks, which the caller walks itself.
/// Renumbering a copied block rewrites them all.
pub fn instruction_regs_mut(instruction: &mut MirInstr) -> Vec<&mut Reg> {
    let mut out = Vec::new();
    match instruction {
        MirInstr::EstablishLoans { loans, marker, .. } => {
            places_regs_mut(loans.iter_mut().map(|loan| &mut loan.place), &mut out);
            out.push(marker);
        }
        MirInstr::InvalidateInteriors { marker, .. } => out.push(marker),
        MirInstr::MakeRef { dest, place }
        | MirInstr::MovePlace { dest, place }
        | MirInstr::LoadPlace { dest, place } => {
            out.push(dest);
            place_regs_mut(place, &mut out);
        }
        MirInstr::ReadRef { dest, reference }
        | MirInstr::LoadIndirect {
            dest,
            pack: reference,
        } => out.extend([dest, reference]),
        MirInstr::CopyValue { dest, value, .. }
        | MirInstr::MoveValue { dest, value, .. }
        | MirInstr::Rebind { dest, value } => {
            out.extend([dest, value]);
        }
        MirInstr::WriteRef { reference, value } => out.extend([reference, value]),
        MirInstr::StackAllocation { dest, .. } => out.push(dest),
        MirInstr::StackAllocLifetimeStart { values }
        | MirInstr::StackAllocLifetimeEnd { values } => out.extend(values),
        MirInstr::StructGep {
            dest,
            container: pointer,
            ..
        }
        | MirInstr::PopLoad { dest, pointer }
        | MirInstr::VariantBitcast {
            dest,
            variant: pointer,
            ..
        }
        | MirInstr::VariantDiscrGep {
            dest,
            variant: pointer,
        } => out.extend([dest, pointer]),
        MirInstr::PopStore { value, pointer } => out.extend([value, pointer]),
        MirInstr::MakeClosure {
            dest,
            captures,
            captured,
            ..
        } => {
            out.push(dest);
            places_regs_mut(
                captures.iter_mut().map(|capture| &mut capture.place),
                &mut out,
            );
            out.extend(captured.iter_mut());
        }
        MirInstr::KeepAlive { .. }
        | MirInstr::DeclareVar { .. }
        | MirInstr::DropVar { .. }
        | MirInstr::ConsumeVar { .. }
        | MirInstr::Unsupported(_)
        | MirInstr::ComptimeAssert { .. } => {}
        MirInstr::If { .. }
        | MirInstr::Match { .. }
        | MirInstr::Try { .. }
        | MirInstr::ComptimeIf { .. }
        | MirInstr::Loop { .. }
        | MirInstr::ComptimeFor { .. } => out.extend(region_op_regs_mut(instruction)),
        MirInstr::Const { dest, .. }
        | MirInstr::ParamListAddress { dest, .. }
        | MirInstr::GlobalConstant { dest, .. }
        | MirInstr::IsRunInComptimeInterpreter { dest }
        | MirInstr::SourceLoc { dest, .. } => out.push(dest),
        MirInstr::MaterializeLiteral { dest, value, .. }
        | MirInstr::ScalarCast { dest, value, .. }
        | MirInstr::BuiltinCast { dest, value }
        | MirInstr::PointerConvert { dest, value }
        | MirInstr::PointerBitcast { dest, value } => out.extend([dest, value]),
        MirInstr::StoreToMem { dest, src } => out.extend([dest, src]),
        MirInstr::UseVar { dest, .. } => out.push(dest),
        MirInstr::DefVar { src, .. } => out.push(src),
        MirInstr::UnOp {
            dest, a, raises, ..
        } => {
            out.extend([dest, a]);
            raise_edge_regs_mut(raises, &mut out);
        }
        MirInstr::BinOp {
            dest, a, b, raises, ..
        } => {
            out.extend([dest, a, b]);
            raise_edge_regs_mut(raises, &mut out);
        }
        MirInstr::Call {
            dest,
            raises,
            args,
            param_arg_regs,
            ..
        } => {
            out.push(dest);
            raise_edge_regs_mut(raises, &mut out);
            out.extend(args.iter_mut());
            param_arg_regs_mut(param_arg_regs, &mut out);
        }
        MirInstr::CallIndirect {
            dest,
            callee,
            raises,
            args,
            param_arg_regs,
            ..
        } => {
            out.extend([dest, callee]);
            raise_edge_regs_mut(raises, &mut out);
            out.extend(args.iter_mut());
            param_arg_regs_mut(param_arg_regs, &mut out);
        }
        MirInstr::MethodCall {
            dest,
            recv,
            raises,
            args,
            param_arg_regs,
            ..
        } => {
            out.extend([dest, recv]);
            raise_edge_regs_mut(raises, &mut out);
            out.extend(args.iter_mut());
            param_arg_regs_mut(param_arg_regs, &mut out);
        }
        MirInstr::CallParam {
            dest,
            recv,
            raises,
            args,
            param_arg_regs,
            ..
        } => {
            out.push(dest);
            out.extend(recv.as_mut());
            raise_edge_regs_mut(raises, &mut out);
            out.extend(args.iter_mut());
            param_arg_regs_mut(param_arg_regs, &mut out);
        }
        MirInstr::PointerStorageTake {
            dest,
            pointer,
            index,
            ..
        }
        | MirInstr::PointerStorageDestroy {
            dest,
            pointer,
            index,
            ..
        } => out.extend([dest, pointer, index]),
        MirInstr::GetField { dest, base, .. } => out.extend([dest, base]),
        MirInstr::Index {
            dest,
            base,
            index,
            call,
            ..
        } => {
            out.extend([dest, base, index]);
            if let Some(call) = call {
                subscript_call_regs_mut(call, &mut out);
            }
        }
        MirInstr::MultiIndex {
            dest,
            object,
            args,
            call,
        } => {
            out.extend([dest, object]);
            for arg in args {
                subscript_arg_regs_mut(arg, &mut out);
            }
            if let Some(call) = call {
                subscript_call_regs_mut(call, &mut out);
            }
        }
        MirInstr::MultiSet {
            receiver,
            args,
            value,
            call,
            ..
        } => {
            out.extend([receiver, value]);
            for arg in args {
                subscript_arg_regs_mut(arg, &mut out);
            }
            subscript_call_regs_mut(call, &mut out);
        }
        MirInstr::Store { place: target, src } => {
            place_regs_mut(target, &mut out);
            out.push(src);
        }
        MirInstr::StoreRef {
            place: target,
            reference,
        } => {
            place_regs_mut(target, &mut out);
            out.push(reference);
        }
        MirInstr::MakeTuple { dest, elems, .. }
        | MirInstr::MakeSimd { dest, elems, .. }
        | MirInstr::Pop {
            dest,
            operands: elems,
            ..
        }
        | MirInstr::MakeArray { dest, elems }
        | MirInstr::MakeRefPack { dest, elems }
        | MirInstr::ConcatRefPack { dest, packs: elems }
        | MirInstr::StructConcat {
            dest,
            structs: elems,
        }
        | MirInstr::MakeStruct {
            dest,
            fields: elems,
        } => {
            out.push(dest);
            out.extend(elems.iter_mut());
        }
        MirInstr::CallLlvmIntrinsic { dest, args, .. }
        | MirInstr::ExternalCall { dest, args, .. } => {
            out.extend(dest.iter_mut());
            out.extend(args.iter_mut());
        }
        MirInstr::Atomic {
            dest,
            reference,
            operands,
            ..
        } => {
            out.extend(dest.iter_mut());
            out.extend(reference.iter_mut());
            out.extend(operands.iter_mut());
        }
        MirInstr::MakeVariant { dest, value, .. } => out.extend([dest, value]),
        MirInstr::VariantIs { dest, variant, .. }
        | MirInstr::VariantTag { dest, variant }
        | MirInstr::VariantGet { dest, variant, .. }
        | MirInstr::VariantTake { dest, variant, .. }
        | MirInstr::VariantCopy { dest, variant, .. } => out.extend([dest, variant]),
        MirInstr::SimdCast { dest, value, .. } | MirInstr::SimdBitcast { dest, value, .. } => {
            out.extend([dest, value]);
        }
        MirInstr::ArrayRepeat { .. }
        | MirInstr::ArrayGet { .. }
        | MirInstr::ArrayReplace { .. }
        | MirInstr::ArrayGep { .. }
        | MirInstr::StructExtract { .. } => out.extend(array_op_regs_mut(instruction)),
        MirInstr::SimdShuffle {
            dest, value, other, ..
        } => {
            out.extend([dest, value]);
            out.extend(other.iter_mut());
        }
        MirInstr::Select { .. }
        | MirInstr::SimdSelect { .. }
        | MirInstr::SimdExtract { .. }
        | MirInstr::SimdInsert { .. }
        | MirInstr::SimdReduce { .. } => out.extend(select_and_lane_regs_mut(instruction)),
        MirInstr::Drop { reg, .. } => out.push(reg),
        MirInstr::DropPlace { place: target, .. }
        | MirInstr::MarkInitialized { place: target }
        | MirInstr::MarkDestroyed { place: target } => place_regs_mut(target, &mut out),
    }
    out
}

/// Every slot an instruction names, none of its regions' among them.
///
/// Those are its place roots and `through` slots, its capture-access
/// roots, loan and interior roots, the slot operands of the variable and
/// iterator instructions, a `try`'s error slot, and the error slot a
/// raise edge writes; the caller walks a region op's blocks itself.
/// [`for_each_instruction_slot_mut`] visits the same slots in the same
/// order.
pub fn instruction_slots(instruction: &MirInstr) -> Vec<VarId> {
    let mut out = Vec::new();
    for place in super::verify::instruction_places(instruction) {
        out.push(place.root);
        out.extend(place.through);
    }
    out.extend(
        capture_accesses(instruction)
            .iter()
            .map(|access| access.root),
    );
    match instruction {
        MirInstr::EstablishLoans {
            reference,
            loans,
            dest_interior,
            ..
        } => {
            out.push(*reference);
            out.extend(
                loans
                    .iter()
                    .filter_map(|loan| loan.interior.as_ref())
                    .chain(dest_interior.as_ref())
                    .map(|interior| interior.root),
            );
        }
        MirInstr::InvalidateInteriors { base, except, .. } => {
            out.push(base.root);
            out.extend(*except);
        }
        MirInstr::KeepAlive { var }
        | MirInstr::UseVar { var, .. }
        | MirInstr::DefVar { var, .. }
        | MirInstr::DeclareVar { var }
        | MirInstr::DropVar { var, .. }
        | MirInstr::ConsumeVar { var } => out.push(*var),
        MirInstr::Try { handlers, .. } => out.extend(
            handlers
                .iter()
                .filter_map(|handler| handler.error.and_then(ErrorSlot::var)),
        ),
        _ => {}
    }
    out.extend(
        instruction
            .raise_edge()
            .and_then(|raises| raises.error.var()),
    );
    out
}

/// Visit every slot [`instruction_slots`] lists, mutably and in the same
/// order. A visitor rather than a list: the places and the slot operands
/// borrow the instruction apart.
pub fn for_each_instruction_slot_mut(
    instruction: &mut MirInstr,
    visit: &mut impl FnMut(&mut VarId),
) {
    for place in super::verify::instruction_places_mut(instruction) {
        visit(&mut place.root);
        if let Some(through) = &mut place.through {
            visit(through);
        }
    }
    for access in capture_accesses_mut(instruction) {
        visit(&mut access.root);
    }
    match instruction {
        MirInstr::EstablishLoans {
            reference,
            loans,
            dest_interior,
            ..
        } => {
            visit(reference);
            for interior in loans
                .iter_mut()
                .filter_map(|loan| loan.interior.as_mut())
                .chain(dest_interior.as_mut())
            {
                visit(&mut interior.root);
            }
        }
        MirInstr::InvalidateInteriors { base, except, .. } => {
            visit(&mut base.root);
            if let Some(except) = except {
                visit(except);
            }
        }
        MirInstr::KeepAlive { var }
        | MirInstr::UseVar { var, .. }
        | MirInstr::DefVar { var, .. }
        | MirInstr::DeclareVar { var }
        | MirInstr::DropVar { var, .. }
        | MirInstr::ConsumeVar { var } => visit(var),
        MirInstr::Try { handlers, .. } => {
            for handler in handlers {
                if let Some(ErrorSlot::Var(error)) = &mut handler.error {
                    visit(error);
                }
            }
        }
        _ => {}
    }
    if let Some(Raises {
        error: ErrorSlot::Var(error),
        ..
    }) = instruction.raise_edge_mut()
    {
        visit(error);
    }
}

/// Renumber every slot `blocks` name: each instruction's
/// ([`for_each_instruction_slot_mut`]) and every region's.
pub fn renumber_block_slots(block: &mut MirBlock, renumber: &dyn Fn(VarId) -> VarId) {
    for instruction in &mut block.instrs {
        for_each_instruction_slot_mut(instruction, &mut |var| *var = renumber(*var));
        for region in instruction_regions_mut(instruction) {
            renumber_block_slots(region, renumber);
        }
    }
}

/// Renumber every slot `function` names ([`renumber_block_slots`]), its
/// error slot, and each span origin.
pub fn renumber_slots(function: &mut MirFunction, renumber: &dyn Fn(VarId) -> VarId) {
    renumber_block_slots(&mut function.body, renumber);
    if let Some(ErrorSlot::Var(slot)) = &mut function.error_slot {
        *slot = renumber(*slot);
    }
    for (_, origin) in function.spans.0.values_mut() {
        if let Some(var) = origin {
            *var = renumber(*var);
        }
    }
}

/// Remove the `retired` slots from `function`, none of them a parameter nor
/// still addressed: every slot above one moves down past it, and its name
/// and type leave the tables.
///
/// A span naming a retired slot names no slot.
///
/// # Panics
///
/// In debug builds, when a retired slot is a parameter or still addressed.
pub fn retire_slots(function: &mut MirFunction, retired: &BTreeSet<VarId>) {
    debug_assert!(
        retired
            .iter()
            .all(|&slot| slot as usize >= function.n_params),
        "a parameter slot is never retired"
    );
    retire(function, retired);
}

/// The registers whose span or type `function` keeps though no value of
/// MLIR's would carry it, each list ascending: see [`stray_registers`].
#[derive(Debug, Default, PartialEq, Eq)]
pub struct StrayRegisters {
    /// The registers with a span that no entry or instruction defines.
    pub spans: Vec<u32>,
    /// The registers with a type that nothing defines or reads.
    pub types: Vec<u32>,
}

/// The registers `function` keeps a span or a type for that its body no
/// longer names.
///
/// MLIR erases a value's type and location with the op defining it: a
/// span goes with its register's definition, and a type with its last
/// definition or read. A type on a register an instruction reads but
/// nothing defines is the verifier's undefined-read finding, not a stray
/// one.
pub fn stray_registers(function: &MirFunction) -> StrayRegisters {
    let defined = defined_register_set(function);
    let mut spans: Vec<u32> = function
        .spans
        .0
        .keys()
        .copied()
        .filter(|reg| !defined.contains(reg))
        .collect();
    spans.sort_unstable();
    let mut types: Vec<u32> = function
        .reg_types
        .keys()
        .copied()
        .filter(|reg| !defined.contains(reg))
        .collect();
    if !types.is_empty() {
        let mut body = function.body.clone();
        let reads = register_reads(&mut body, function.error_slot, function.n_regs);
        types.retain(|reg| !is_read(&reads, *reg));
        types.sort_unstable();
    }
    StrayRegisters { spans, types }
}

/// Drop every span and type of `function` that [`stray_registers`] finds,
/// as MLIR erases a value's location and type with the op defining it.
pub fn retire_unnamed_registers(function: &mut MirFunction) {
    let defined = defined_register_set(function);
    function.spans.0.retain(|reg, _| defined.contains(reg));
    if function.reg_types.keys().any(|reg| !defined.contains(reg)) {
        let reads = function_register_reads(function);
        function
            .reg_types
            .retain(|reg, _| defined.contains(reg) || is_read(&reads, *reg));
    }
}

/// One past the highest register `function` names, or zero when it names
/// none.
///
/// It names an entry register, its error slot's address, any register an
/// instruction or terminator names at any depth, a fresh splice's
/// register, and a key of its type or span table.
pub fn register_bound(function: &MirFunction) -> u32 {
    let mut body = function.body.clone();
    let mut highest: Option<u32> = None;
    let mut note = |reg: u32| highest = Some(highest.map_or(reg, |high| high.max(reg)));
    for_each_register(&mut body, &mut |reg| note(reg.0));
    function
        .entry_regs
        .iter()
        .chain(function.error_slot.and_then(ErrorSlot::address).as_ref())
        .chain(function.fresh_splices.iter().flat_map(|splice| {
            splice
                .register_results
                .iter()
                .chain(&splice.touched)
                .chain(&splice.dropped)
        }))
        .for_each(|reg| note(reg.0));
    function
        .reg_types
        .keys()
        .chain(function.spans.0.keys())
        .for_each(|reg| note(*reg));
    highest.map_or(0, |high| high + 1)
}

/// Set `function`'s register count to [`register_bound`], so a finished
/// body counts the registers it names and no more.
pub fn trim_registers(function: &mut MirFunction) {
    function.n_regs = register_bound(function);
}

/// Remove the parameter slots `retired`, none still addressed, from
/// `function`, as [`retire_slots`] removes a local.
///
/// The parameter tables lose their entries, a span naming one names no
/// slot, and every slot above one moves down past it. A lowered body
/// ([`MirFunction::is_lowered_only`]) has no slots: it loses each retired
/// parameter's entry register instead, and the dead spill of each
/// ([`crate::mir::erase_retired_spills`]). An entry register a direct call
/// still passes for its callee's removed argument keeps its type: the
/// call keeps that operand, with its register's type, for the elaborator
/// to drop ([`crate::mir::with_removed_argument_forwards_erased`]).
///
/// # Panics
///
/// In debug builds, when a retired slot is no parameter or still addressed.
pub fn retire_parameters(function: &mut MirFunction, retired: &BTreeSet<VarId>) {
    debug_assert!(
        retired
            .iter()
            .all(|&slot| (slot as usize) < function.n_params),
        "only a parameter slot is retired"
    );
    let lowered = function.is_lowered_only();
    for &slot in retired.iter().rev() {
        let slot = slot as usize;
        for table in [
            &mut function.owned_params,
            &mut function.deinit_params,
            &mut function.ref_params,
        ] {
            if slot < table.len() {
                table.remove(slot);
            }
        }
        if slot < function.param_types.len() {
            function.param_types.remove(slot);
        }
    }
    function.n_params -= retired.len();
    if lowered {
        let entries: Vec<Reg> = retired
            .iter()
            .filter_map(|&slot| function.entry_regs.get(slot as usize).copied())
            .collect();
        crate::mir::erase_retired_spills(function, &entries);
        let reads = function_register_reads(function);
        for &slot in retired.iter().rev() {
            let reg = function.entry_regs.remove(slot as usize);
            if reads.get(reg.0 as usize) == Some(&0) {
                function.reg_types.remove(&reg.0);
            }
        }
    } else {
        retire(function, retired);
    }
}

/// The slots `block` addresses, the regions it holds included.
pub fn addressed_slots(block: &MirBlock) -> BTreeSet<VarId> {
    let mut addressed = BTreeSet::new();
    collect_block_slots(block, &mut addressed);
    addressed
}

/// The operands of the call a subscript passing `operands` to a function
/// whose operands are in `layout` becomes, beside the position of the
/// collector the subscript builds: they are in that layout already, as
/// upstream's `a[i] = v` is the positional `__setitem__` call. `None` for
/// a subscript whose operands do not fill every slot, which no call can
/// pass.
fn placed_operands(
    layout: &mojito_ast::call::CallLayout,
    operands: Vec<Reg>,
) -> Option<(Vec<Reg>, Option<usize>)> {
    (operands.len() == layout.len()).then(|| {
        (
            operands,
            layout.position(mojito_ast::call::LayoutSlot::Variadic),
        )
    })
}

/// The renumbering [`retire_slots`] and [`retire_parameters`] share. A
/// span naming a retired slot names no slot.
fn retire(function: &mut MirFunction, retired: &BTreeSet<VarId>) {
    for (_, origin) in function.spans.0.values_mut() {
        if origin.is_some_and(|var| retired.contains(&var)) {
            *origin = None;
        }
    }
    let addressed = std::cell::Cell::new(false);
    let renumber = |var: VarId| {
        addressed.set(addressed.get() || retired.contains(&var));
        var - retired.range(..var).count() as VarId
    };
    renumber_slots(function, &renumber);
    debug_assert!(!addressed.get(), "a retired slot is still addressed");
    for &slot in retired.iter().rev() {
        function.var_names.remove(slot as usize);
    }
    function.var_tys = function
        .var_tys
        .iter()
        .filter(|(var, _)| !retired.contains(var))
        .map(|(var, ty)| (renumber(*var), ty.clone()))
        .collect();
    function.ref_bindings = function
        .ref_bindings
        .iter()
        .filter(|var| !retired.contains(var))
        .map(|var| renumber(*var))
        .collect();
    function.n_vars -= retired.len();
}

/// Every slot one block names: its instructions', and its regions'.
fn collect_block_slots(block: &MirBlock, addressed: &mut BTreeSet<VarId>) {
    for instruction in &block.instrs {
        addressed.extend(instruction_slots(instruction));
        for inner in instruction_regions(instruction) {
            collect_block_slots(inner, addressed);
        }
    }
}

/// [`capture_accesses`], mutably.
fn capture_accesses_mut(instruction: &mut MirInstr) -> &mut [MirCaptureAccess] {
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
        } => capture_accesses,
        MirInstr::Index {
            call: Some(call), ..
        }
        | MirInstr::MultiIndex {
            call: Some(call), ..
        }
        | MirInstr::MultiSet { call, .. } => &mut call.capture_accesses,
        _ => &mut [],
    }
}

/// The registers of a subscript argument, mutably.
fn subscript_arg_regs_mut<'a>(arg: &'a mut MirSubscriptArg, out: &mut Vec<&'a mut Reg>) {
    match arg {
        MirSubscriptArg::Index(reg) => out.push(reg),
    }
}

/// The run-time registers of compile-time arguments, mutably.
fn param_arg_regs_mut<'a>(args: &'a mut [MirParamArg], out: &mut Vec<&'a mut Reg>) {
    out.extend(args.iter_mut().filter_map(|arg| arg.value.as_mut()));
}

/// A raise edge's flag, and the address it raises into once `lower-memory`
/// has lowered its error slot, mutably.
fn raise_edge_regs_mut<'a>(raises: &'a mut Option<Raises>, out: &mut Vec<&'a mut Reg>) {
    if let Some(Raises { flag, error, .. }) = raises {
        out.push(flag);
        if let ErrorSlot::Address(address) = error {
            out.push(address);
        }
    }
}

/// The address a lowered error slot names, mutably: an operand of the
/// instruction naming it, as upstream's throwing call takes the pointer to
/// its error slot.
const fn error_address_mut(error: &mut Option<ErrorSlot>) -> Option<&mut Reg> {
    match error {
        Some(ErrorSlot::Address(address)) => Some(address),
        _ => None,
    }
}

/// A subscript call's compile-time argument registers and raise edge,
/// mutably.
fn subscript_call_regs_mut<'a>(call: &'a mut MirSubscriptCall, out: &mut Vec<&'a mut Reg>) {
    param_arg_regs_mut(&mut call.param_arg_regs, out);
    raise_edge_regs_mut(&mut call.raises, out);
}

/// The index registers of a place's projections.
fn place_regs_mut<'a>(place: &'a mut MirPlace, out: &mut Vec<&'a mut Reg>) {
    for projection in &mut place.proj {
        if let Proj::Index(reg) = projection {
            out.push(reg);
        }
    }
}

/// The index registers of every place.
fn places_regs_mut<'a>(
    places: impl IntoIterator<Item = &'a mut MirPlace>,
    out: &mut Vec<&'a mut Reg>,
) {
    for item in places {
        place_regs_mut(item, out);
    }
}

/// Whether an argument convention is a written-back reference (`mut`/`ref`).
#[allow(
    clippy::ref_option,
    clippy::trivially_copy_pass_by_ref,
    reason = "TODO: take Option<&T>; TODO: take by value and update the call sites"
)]
pub(super) const fn is_ref(c: &Option<ArgConvention>) -> bool {
    ArgConvention::is_reference(*c)
}
use mojito_hir::hir::VarId;
use std::collections::HashMap;

/// A virtual ("infinite") register — a fresh one per intermediate value (SSA-ish).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Reg(pub u32);

/// One compile-time argument of a call, named by the declared parameter
/// it binds.
///
/// Upstream's call op holds one attribute per declared parameter, so no
/// consumer binds an argument again: `name` is the declaration's (each
/// element of a pack names the pack, an origin argument its origin
/// binder), `None` for an argument the check bound to no declaration.
/// A call's compile-time argument has no run-time form: its
/// `instantiated_args` carry the value, as `kgen.call`'s callee attribute
/// does, so a call's slot holds neither `value` nor `expr`, and a pack
/// element's holds its index's `expr` alone.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MirParamArg {
    pub name: Option<String>,
    /// A subscript's compile-time index register, which is also the
    /// subscript's index operand; absent at every other site.
    pub value: Option<Reg>,
    /// The expression a pack element's index (`Ts[i]()`) or a subscript's
    /// index register denotes over the enclosing declaration's binders,
    /// which the elaborator evaluates under the caller instance's
    /// bindings.
    pub expr: Option<mojito_types::param_expr::ParamExpr>,
}

impl MirParamArg {
    /// The index in `decls` of the declared parameter this argument names.
    pub fn declaration_index(&self, decls: &[ParamDecl]) -> Option<usize> {
        let name = self.name.as_deref()?;
        decls
            .iter()
            .position(|decl| mojito_ast::call::CompileTimeParam::keyword(decl) == name)
    }
}

/// Rename `arguments`, named by `contract`'s declarations, to the witness's
/// own declarations in `decls`.
///
/// Each takes the declaration in the same position of `decls`'s trailing
/// own parameters, as a conformance maps a requirement's parameters to its
/// witness's (`def[n: Int](Int)` answered by `__call__[k: Int]`), over
/// each list's [`ParamDecl::argument_view`]. An argument naming no
/// argument binder of the contract, an origin argument included, keeps
/// its name.
pub fn witness_arguments(
    contract: &[ParamDecl],
    decls: &[ParamDecl],
    arguments: &mut [MirParamArg],
) {
    let contract = ParamDecl::argument_view(contract);
    let decls = ParamDecl::argument_view(decls);
    let own = &decls[decls.len().saturating_sub(contract.len())..];
    for argument in arguments {
        if let Some(witness) = argument
            .declaration_index(&contract)
            .and_then(|index| own.get(index))
        {
            argument.name = Some(mojito_ast::call::CompileTimeParam::keyword(witness).to_string());
        }
    }
}

/// A source byte range `(start, end)` — re-exported from [`mojito_common::token`], the
/// canonical span type stamped by the parser onto every AST node.
pub use mojito_common::token::Span;

/// How a variable is used at a given site (set from `^` and param conventions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UseMode {
    Copy,
    /// End the slot and move-initialize a new value from it.
    Move,
    BorrowShared,
    BorrowMut,
    /// End the slot and hand its storage to the register's consumer with no
    /// move initializer: an owned (`var`/`deinit`) parameter of the call that
    /// consumes the register, as Mojo's owned argument convention binds the
    /// caller's storage, or a conditional expression's result temporary,
    /// which its consumer takes as any other rvalue, or a discard (`_ = x^`),
    /// whose slot destroys the storage in place. Ownership treats it
    /// exactly as [`UseMode::Move`].
    Forward,
}

impl UseMode {
    /// Whether the use ends the slot: [`UseMode::Move`] or
    /// [`UseMode::Forward`].
    pub const fn moves(self) -> bool {
        matches!(self, Self::Move | Self::Forward)
    }
}

/// The name prefix of a call-result slot, upstream's synthesized
/// `__call_result_tmp__`.
///
/// A result its callee returns through memory (the checker's
/// `ResultConvention::Slot`) that no destination takes is bound to one such slot
/// at its call, in place when the call cannot raise, and each consumer
/// uses that storage by its own convention: a read parameter, receiver, or
/// operand reads it once, an owned one takes it by a forward at the call's
/// setup (so a raise in a later operand destroys it through the slot), a
/// field read projects it, and a discarded result's slot is dead at its
/// definition. When the result is a copy whose source dies there, copy
/// elision forwards or lends the source's storage instead.
pub const CALL_RESULT_SLOT: &str = "$call_result_tmp_r";

/// The tag a slot's name carries after its binding's spelling when another
/// binding of the function already holds that spelling (`x$binding12`).
pub const BINDING_SLOT_TAG: &str = "$binding";

/// The source spelling of the binding a slot named `slot` holds: the name
/// without its [`BINDING_SLOT_TAG`] suffix.
pub fn binding_slot_spelling(slot: &str) -> &str {
    slot.rsplit_once(BINDING_SLOT_TAG)
        .filter(|(spelling, owner)| {
            !spelling.is_empty() && !owner.is_empty() && owner.bytes().all(|b| b.is_ascii_digit())
        })
        .map_or(slot, |(spelling, _)| spelling)
}

/// One already-evaluated argument to a multi-dimensional subscript.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum MirSubscriptArg {
    Index(Reg),
}

/// Checked non-nominal dispatch for an index or slice instruction.
///
/// A missing [`MirSubscriptCall`] is never an invitation for the VM to inspect
/// the runtime value and guess semantics: lowering records the exact
/// compiler/runtime storage family selected by the checked base type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MirIntrinsicSubscript {
    /// Compiler-private heterogeneous Tuple/RuntimePack storage, or the
    /// element references of a `!lit.ref.pack`.
    TupleStorage,
    /// Compiler-private homogeneous `*args` storage.
    VariadicStorage,
    ComptimeList,
}

/// A compile-time-known literal.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Const {
    Int(i64),
    Float(f64),
    IntLiteral(mojito_common::literal::IntLiteral),
    FloatLiteral(mojito_common::literal::FloatLiteral),
    Bool(bool),
    Str(String),
    Function(SymbolRef),
    /// A generic function's instance at the compile-time arguments its
    /// value's bracket bound, in declaration order (`twice[4]`,
    /// `ident[Point]`): upstream's symbol reference to a specialization. The
    /// elaborator names the instance, so concrete MIR holds none. A static
    /// of a parametric struct (`P[Int].st`, `Self.gst[3]`) also names the
    /// struct instance it is a member of, in the reader's binder scope, as
    /// upstream's reference names the struct's specialization and the
    /// method's together.
    FunctionInstance {
        function: SymbolRef,
        arguments: Vec<TyArg>,
        receiver: Option<Ty>,
    },
    /// A `DType` value.
    Dtype(mojito_ast::ast::Dtype),
    None,
    /// A parameter expression read as a runtime value (`Ts.length`,
    /// `len(Ts)`, `Ts.contains[X]()`): upstream's `kgen.param.constant` with
    /// a symbolic attribute. A generator carries it and the elaborator folds
    /// it under the instance's bindings; concrete MIR has none.
    Param(mojito_types::param_expr::ParamExpr),
    /// A closed typed value read as a runtime value: upstream's
    /// `kgen.param.constant` over a constant attribute. The elaborator folds
    /// a binder read to it (`Self.key` of an `AHasher[key: U256]` instance,
    /// a `UInt` parameter), and `sccp` folds a literal materialized to `UInt`
    /// or a one-lane SIMD type, or a splat or per-lane construction of a SIMD type of any width, to it. It holds a `CtValue::UInt`, a
    /// `CtValue::Simd`, or a `CtValue::Struct` of such values and scalars.
    Value(mojito_types::ct::CtValue),
    /// The value of a promoted slot that holds nothing on this edge:
    /// upstream's `kgen.param.constant #interp.uninitmem`, which `mem-2-reg`
    /// materializes for a read or a carried value with no store before it.
    /// It is typed by its register; it may be copied, stored, and dropped,
    /// but never turned into a concrete value.
    UninitMem,
}

impl Const {
    /// The element a closed `index` attribute constant names (`array.get`'s,
    /// `array.replace`'s); `None` for a parameter constant.
    pub const fn index_attribute(&self) -> Option<i64> {
        match self {
            Self::Int(index) | Self::Value(CtValue::Index(index) | CtValue::Int(index)) => {
                Some(*index)
            }
            _ => None,
        }
    }

    /// The LLVM intrinsic a closed `llvm.intrinsic` name constant names,
    /// when it is one in the table.
    pub fn llvm_intrinsic(&self) -> Option<mojito_types::llvm_intrinsic::LlvmIntrinsic> {
        match self {
            Self::Value(mojito_types::ct::CtValue::KgenString(name)) => {
                mojito_types::llvm_intrinsic::LlvmIntrinsic::parse(name)
            }
            _ => None,
        }
    }

    /// Whether this is a scalar constant `sccp` tracks: a built-in scalar or
    /// literal, a `UInt` value, or a one-lane SIMD value.
    pub const fn is_folded_scalar(&self) -> bool {
        match self {
            Self::Int(_)
            | Self::Float(_)
            | Self::Bool(_)
            | Self::IntLiteral(_)
            | Self::FloatLiteral(_)
            | Self::Value(CtValue::UInt(_)) => true,
            Self::Value(CtValue::Simd { lanes, .. }) => lanes.len() == 1,
            _ => false,
        }
    }

    /// Whether this is a constant `sccp` tracks: a folded scalar, a SIMD
    /// value of any width, or a struct or `!pop.array` constant of them,
    /// upstream's `#kgen.struct` and `#pop.array` attributes.
    pub fn is_folded(&self) -> bool {
        fn folded(value: &CtValue) -> bool {
            match value {
                CtValue::Struct { fields, .. } => fields.iter().all(|(_, field)| folded(field)),
                CtValue::PopArray { elements, .. } => elements.iter().all(folded),
                CtValue::Int(_) | CtValue::Float(_) | CtValue::Bool(_) | CtValue::Index(_) => true,
                value => Const::Value(value.clone()).is_folded(),
            }
        }
        match self {
            Self::Value(CtValue::Simd { lanes, .. }) => !lanes.is_empty(),
            Self::Value(value @ (CtValue::Struct { .. } | CtValue::PopArray { .. })) => {
                folded(value)
            }
            _ => self.is_folded_scalar(),
        }
    }

    /// The constant a read of the parameter value `value` at `slot_ty` is: a
    /// scalar or `None`, a function named by a callable-typed slot, a string read at the
    /// nominal `String` or a vector, struct, or tuple as the typed constant a
    /// backend materializes at that type (upstream's `kgen.param.constant`),
    /// an untyped or a target attribute as the attribute constant the
    /// compile-time interpreter holds, a frozen pointer read at a pointer type as the
    /// memory a backend materializes, and any other string as its literal.
    pub fn of_parameter_value(value: &CtValue, slot_ty: Option<&Ty>) -> Option<Self> {
        match value {
            CtValue::Int(value) => Some(Self::Int(*value)),
            CtValue::UInt(value) => Some(Self::Value(CtValue::UInt(*value))),
            CtValue::Index(value) => Some(Self::Value(CtValue::Index(*value))),
            CtValue::Float(bits) => Some(Self::Float(f64::from_bits(*bits))),
            CtValue::Bool(value) => Some(Self::Bool(*value)),
            CtValue::None => Some(Self::None),
            CtValue::Dtype(value) => Some(Self::Dtype(*value)),
            CtValue::FuncSymbol(function) if function.is_bare() => {
                Some(Self::Function(function.symbol.clone()))
            }
            CtValue::FuncSymbol(function) => Some(Self::FunctionInstance {
                function: function.symbol.clone(),
                arguments: function.arguments.clone(),
                receiver: None,
            }),
            CtValue::Str(_) if slot_ty.is_some_and(mojito_types::types::is_nominal_string) => {
                Some(Self::Value(value.clone()))
            }
            CtValue::Str(value) => Some(Self::Str(value.clone())),
            value @ (CtValue::Simd { .. }
            | CtValue::Struct { .. }
            | CtValue::Tuple(_)
            | CtValue::PopArray { .. }) => Some(Self::Value(value.clone())),
            CtValue::MlirAttr(_) | CtValue::KgenTarget(_)
                if slot_ty.is_none_or(|ty| mojito_types::types::has_no_llvm_type(ty.kind())) =>
            {
                Some(Self::Value(value.clone()))
            }
            CtValue::KgenString(_)
                if slot_ty.is_none_or(|ty| matches!(ty.kind(), TyKind::KgenString)) =>
            {
                Some(Self::Value(value.clone()))
            }
            // A generator read as a run-time value is upstream's trivial
            // register value of `!kgen.generator` type, which holds nothing.
            CtValue::Generator(_)
                if slot_ty.is_some_and(|ty| matches!(ty.kind(), TyKind::Generator(_))) =>
            {
                Some(Self::Value(value.clone()))
            }
            CtValue::Pointer { .. } if slot_ty.is_some_and(Ty::is_pointer) => {
                Some(Self::Value(value.clone()))
            }
            _ => None,
        }
    }

    /// The constant a chain of field projections selects out of a
    /// struct-typed parameter value, read at `ty`, `None` unless every step
    /// names a field of a closed struct value.
    pub fn of_projected_parameter_value(
        value: &CtValue,
        projections: &[Proj],
        ty: Option<&Ty>,
    ) -> Option<Self> {
        let value =
            projections
                .iter()
                .try_fold(value, |value, projection| match (projection, value) {
                    (Proj::Field(field), CtValue::Struct { fields, .. }) => fields
                        .iter()
                        .find(|(name, _)| name == field)
                        .map(|(_, value)| value),
                    _ => None,
                })?;
        (!projections.is_empty())
            .then(|| Self::of_parameter_value(value, ty))
            .flatten()
    }
}

/// The callee of a `MirInstr::Call` — a function/struct-constructor/builtin name.
/// (Resolution to a concrete target happens in the backend's assembler.)
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FuncRef(pub SymbolRef);
impl FuncRef {
    pub fn named(name: &str) -> Self {
        Self(SymbolRef::new(name))
    }
}

/// One step of a **place** projection: a field of a struct, or a subscript.
///
/// A place is a *writable location* — a root variable followed by projections
/// — as opposed to an rvalue (a computed register). This mirrors `rustc` MIR's
/// `Place`/`Projection` split, and is what a write / read-modify-write
/// targets.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Proj {
    Field(String),
    Index(Reg), // the subscript index, flattened to a register (evaluated once)
    /// A statically selected element of compiler-private heterogeneous Tuple
    /// storage. Unlike [`Proj::Index`], distinct constant indices are disjoint
    /// ownership paths, so moving element 0 does not move element 1.
    ConstIndex(usize),
    /// Payload of a checked `Variant` alternative.  The tag is static; runtime
    /// navigation traps if the active alternative differs.
    Variant(mojito_types::types::VariantIndex),
    /// `rebind[Dest](place)`: the same storage addressed at `Dest`, the
    /// step's `projection_tys` entry, as upstream's reference `rebind`
    /// applies `kgen.rebind` to the pointer it returns. Storage, ownership,
    /// and execution read through it ([`MirPlace::storage`]); the elaborator
    /// judges and erases it, so concrete MIR never holds one.
    Rebind,
    /// Upstream's `lit.ref.struct.ger` at an index: the field of a struct
    /// that is still a parameter, or at an index that is (a `comptime for`
    /// variable), which `reflect[T].field_ref[idx](s)` designates. Its type
    /// is the step's `projection_tys` entry, dependent on the index; the
    /// elaborator closes it to [`Proj::Field`] per instance, so concrete MIR
    /// never holds one.
    FieldAt(mojito_types::param_expr::ParamExpr),
}

/// A writable location: a root variable plus a chain of projections
/// (`p.items[i].x` = root `p`, proj `[Field("items"), Index(i), Field("x")]`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MirPlace {
    pub root: VarId,
    /// Checked type of the root slot before projections. `None` is permitted only
    /// for compatibility HIR built without a `CheckedProgram`; production MIR
    /// verification rejects it.
    pub root_ty: Option<Ty>,
    pub proj: Vec<Proj>,
    /// Result type after each corresponding projection in `proj`.
    pub projection_tys: Vec<Ty>,
    /// Checked type of the designated storage after all projections.
    pub ty: Option<Ty>,
    /// The local reference through which this place is accessed. `None` means
    /// direct owner access. This is static metadata ignored by the VM.
    pub through: Option<VarId>,
}

/// A place's types are shared handles, so a place is its two lists and a
/// few words.
const _: () = assert!(std::mem::size_of::<MirPlace>() <= 80);

impl MirPlace {
    pub fn root(root: VarId, ty: Option<Ty>) -> Self {
        Self {
            root,
            root_ty: ty.clone(),
            proj: Vec::new(),
            projection_tys: Vec::new(),
            ty,
            through: None,
        }
    }

    pub fn project(&mut self, projection: Proj, ty: Ty) {
        self.proj.push(projection);
        self.projection_tys.push(ty.clone());
        self.ty = Some(ty);
    }

    pub const fn is_typed(&self) -> bool {
        self.root_ty.is_some() && self.ty.is_some() && self.proj.len() == self.projection_tys.len()
    }

    /// The type of the storage this place designates: its own, else its
    /// last projection's, else its root's (the place's or `var_tys`') when
    /// it projects nothing.
    pub fn storage_ty<'a, S: std::hash::BuildHasher>(
        &'a self,
        var_tys: &'a HashMap<VarId, Ty, S>,
    ) -> Option<&'a Ty> {
        self.ty
            .as_ref()
            .or_else(|| self.projection_tys.last())
            .or_else(|| {
                self.proj
                    .is_empty()
                    .then(|| self.root_ty.as_ref().or_else(|| var_tys.get(&self.root)))
                    .flatten()
            })
    }

    /// The storage this place designates: every [`Proj::Rebind`] step and
    /// its type removed, the terminal type kept. Borrowed when the place has
    /// no such step, as every concrete place.
    pub fn storage(&self) -> std::borrow::Cow<'_, Self> {
        if !self.proj.iter().any(|step| matches!(step, Proj::Rebind)) {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut storage = self.clone();
        let mut types = std::mem::take(&mut storage.projection_tys).into_iter();
        let (proj, projection_tys) = std::mem::take(&mut storage.proj)
            .into_iter()
            .zip(types.by_ref())
            .filter(|(step, _)| !matches!(step, Proj::Rebind))
            .unzip();
        storage.proj = proj;
        storage.projection_tys = projection_tys;
        storage.projection_tys.extend(types);
        std::borrow::Cow::Owned(storage)
    }

    /// The steps that select storage: every step but a [`Proj::Rebind`].
    pub fn steps(&self) -> std::iter::Filter<std::slice::Iter<'_, Proj>, fn(&&Proj) -> bool> {
        self.proj
            .iter()
            .filter(|step| !matches!(step, Proj::Rebind))
    }

    /// Whether this place designates its whole root, rebound or not.
    pub fn is_whole_root(&self) -> bool {
        self.proj.iter().all(|step| matches!(step, Proj::Rebind))
    }

    /// The path of the owned part this place names directly in its root
    /// slot: fields and tuple elements, at least one, and no reference on
    /// the way.
    pub fn owned_path(&self) -> Option<Vec<OwnedStep>> {
        if self.through.is_some() || self.proj.is_empty() {
            return None;
        }
        self.proj
            .iter()
            .map(|step| match step {
                Proj::Field(name) => Some(OwnedStep::Field(name.clone())),
                Proj::ConstIndex(index) => Some(OwnedStep::Element(*index)),
                _ => None,
            })
            .collect()
    }
}

/// One step of the path to an owned part of a slot ([`MirPlace::owned_path`]):
/// a field, or an element of compiler-private tuple storage.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OwnedStep {
    Field(String),
    Element(usize),
}

/// Canonical, runtime-erased identity of an interior storage generation after
/// stable checker owners have been mapped to MIR slots.
///
/// `Interior` path segments are invalidation domains; ordinary field/index
/// segments retain field sensitivity.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct MirInteriorOrigin {
    pub root: VarId,
    pub path: Vec<mojito_types::origin::OriginSeg>,
}

/// One owner dependency carried by a reference or reference-bearing value.
///
/// `place` is the executable target; `interior` is the distinct analytical
/// generation identity when the target lives behind container-owned storage. A
/// `shared` loan (a `Pointer(to=place)` alias) never conflicts with another
/// shared loan of overlapping storage; against owner accesses and exclusive
/// loans it is an ordinary borrow. A `setup` loan keeps its owner live and
/// carries its interior generation, but excludes no access and no other
/// loan, and each read through it reads its owner, so a move of the owner
/// before the reference's last use is a use of a moved value. A by-value
/// call operand's lvalue holds one until its call's setup reads it, and a
/// `ref` binding's slot holds one for its whole life: upstream's `ref`
/// binding names an origin rather than borrowing exclusively.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MirLoan {
    pub place: MirPlace,
    pub mutable: bool,
    pub interior: Option<MirInteriorOrigin>,
    pub shared: bool,
    pub setup: bool,
}

/// Complete checker-selected contract for a nominal subscript invocation.
/// Intrinsic pointer/SIMD/private-storage operations carry no such payload.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MirSubscriptCall {
    pub target: SymbolRef,
    pub raises: Option<Raises>,
    /// Checker-selected executable result type, including the instantiated
    /// origin and mutability of a reference result.
    pub result_ty: Ty,
    pub receiver_requires_place: bool,
    pub receiver_convention: Option<mojito_ast::ast::ArgConvention>,
    pub arguments: Vec<mojito_checked::checked::CheckedCallArgument>,
    pub capture_accesses: Vec<MirCaptureAccess>,
    pub reference_result: Option<mojito_types::origin::RefTy>,
    pub param_arg_regs: Vec<MirParamArg>,
    pub param_decls: Vec<mojito_types::types::ParamDecl>,
    /// The accessor's compile-time arguments the checker solved, one per
    /// binder of `param_decls`, in the caller's binder scope, as
    /// `MirInstr::Call::instantiated_args` carries a `def`'s; empty once
    /// the call names an instance.
    #[serde(default)]
    pub instantiated_args: Vec<TyArg>,
    /// See [`mojito_checked::checked::CheckedCallContract::refined_bound`].
    pub refined_bound: Option<Vec<String>>,
}

impl MirSubscriptCall {
    /// How many of the subscript's operands its contract still binds by
    /// keyword: those lowering writes after the positional ones, the value
    /// of a store among them, until [`crate::mir::fill_omitted_arguments`]
    /// places them and names every argument by its position.
    pub fn keyword_operands(&self) -> usize {
        self.arguments
            .iter()
            .filter(|argument| {
                matches!(
                    argument.source,
                    mojito_checked::checked::CheckedCallArgumentSource::Keyword(_)
                )
            })
            .count()
    }
}

/// A raising instruction's error contract and its raise edge.
///
/// Upstream's throwing `lit.call` returns an `i1` error flag as its result
/// 0 and takes the error slot `findNearestErrorSlot` returns as its
/// `ByRefError` argument, which the callee's raise writes. MIR lowering
/// follows the instruction with an `if` on `flag` whose `then` region
/// marks `error` initialized and raises (`addErrorRegions`), so each raise
/// point is its own region exit; `flag` is a result of the instruction,
/// read only by that `if`. On the normal path `error` is untouched, and on
/// the raise path the instruction's other results are undefined.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Raises {
    /// The checked error type.
    pub ty: Ty,
    /// The `Bool` that is true when the instruction raised.
    pub flag: Reg,
    /// The error slot the instruction writes its error of type `ty` into
    /// when it raises: the nearest `try`'s, the function's, or a temporary
    /// whose error region converts it into the nearest.
    pub error: ErrorSlot,
}

/// The storage a raise writes its error into.
///
/// It is a variable slot, or, once `lower-memory` has lowered the
/// function's slots, the register holding
/// the address of that slot's `pop.stack_allocation`, as upstream's
/// throwing call takes the pointer to its error slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ErrorSlot {
    Var(VarId),
    Address(Reg),
}

impl ErrorSlot {
    /// The slot, before `lower-memory`.
    pub const fn var(self) -> Option<VarId> {
        match self {
            Self::Var(var) => Some(var),
            Self::Address(_) => None,
        }
    }

    /// The register holding the allocation's address, after
    /// `lower-memory`.
    pub const fn address(self) -> Option<Reg> {
        match self {
            Self::Address(reg) => Some(reg),
            Self::Var(_) => None,
        }
    }
}

/// A single three-address instruction. Each value-producing instruction writes a
/// fresh `dest` register; control flow lives in the block's [`MirTerm`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum MirInstr {
    /// Establish one fresh generation containing every owner loan carried by a
    /// reference or aggregate binding. Grouping the loans makes rebinding reset
    /// the old generation atomically instead of merging historical loans for
    /// the same variable slot.
    EstablishLoans {
        reference: VarId,
        loans: Vec<MirLoan>,
        marker: Reg,
        /// Interior destination domain within `reference` that holds the
        /// loans (`None` ≡ the whole root). Rebinding a place that covers
        /// this domain releases the generation; sibling domains coexist.
        dest_interior: Option<MirInteriorOrigin>,
    },
    /// Invalidate established interior generations rooted below `base`.
    /// `include_base_generation` also replaces the exact named generation at
    /// `base`; `except` preserves the generation used to perform an ordinary
    /// mutation through an interior reference while still invalidating nested
    /// interiors. `lower-lit` erases it after drop elaboration; concrete MIR
    /// holds none.
    InvalidateInteriors {
        base: MirInteriorOrigin,
        except: Option<VarId>,
        include_base_generation: bool,
        marker: Reg,
    },
    /// Materialize a runtime reference handle to a verified place. If the root
    /// is already a reference parameter, its handle is forwarded and extended.
    MakeRef {
        dest: Reg,
        place: MirPlace,
    },
    ReadRef {
        dest: Reg,
        reference: Reg,
    },
    /// `rebind[Dest](value)` read as a value: `dest`, typed `Dest`, holds
    /// what `value` held, typed the operand's own type — upstream's
    /// `kgen.rebind`. Only a generator holds one; the elaborator asserts the
    /// two register types equal per instance and replaces `dest` by `value`.
    Rebind {
        dest: Reg,
        value: Reg,
    },
    /// Materialize an owned copy of a register value.  Reference-returning
    /// expressions use this after `ReadRef` in ordinary value contexts; an
    /// explicit `ref` binding retains the handle and therefore never emits it.
    /// Keeping the operation explicit prevents the VM from guessing whether a
    /// handle read is a borrow, a forwarding read, or a lifecycle copy.
    /// `constructor` names the `__copyinit__` the copy runs, as on
    /// [`MirInstr::UseVar`]. A lowered body holds no named one, as drop
    /// elaboration and `lower-lit` call the constructor, and none whose
    /// type's copy runs no code, which is the value itself
    /// ([`crate::mir::forward_trivial_lifecycles`]): only a copy of a type
    /// an instance decides stays, for the elaborator.
    CopyValue {
        dest: Reg,
        value: Reg,
        constructor: Option<SymbolRef>,
    },
    /// Move the owned register `value` into `dest`, running the
    /// `__moveinit__` `constructor` names, as upstream's destructor
    /// insertion leaves a move a call of its type's `__moveinit__` (through
    /// its witness for a parameter type). Only a body `lower-memory`
    /// lowered before the elaborator holds one, for a `var.use move` of a
    /// symbolic type: `lower-lit` calls a named one and makes one no
    /// instance of whose type names a `__moveinit__` the value itself
    /// ([`crate::mir::forward_trivial_lifecycles`]), and the elaborator
    /// names each remaining instance's constructor and calls it
    /// ([`crate::mir::lower_copies_and_moves`]), or, naming none, reads
    /// `dest` as `value`, a move by bits. Concrete MIR holds none.
    MoveValue {
        dest: Reg,
        value: Reg,
        constructor: Option<SymbolRef>,
    },
    WriteRef {
        reference: Reg,
        value: Reg,
    },
    /// Build a non-escaping closure value from a lifted function and its explicit
    /// environment: a reference handle to each captured place, or, once
    /// `lower-memory` has lowered the places, the address each `captured`
    /// register holds, `captures` then empty.
    MakeClosure {
        dest: Reg,
        function: SymbolRef,
        captures: Vec<MirClosureCapture>,
        #[serde(default)]
        captured: Vec<Reg>,
        /// The compile-time arguments a bracket bound to a generic nested
        /// `def`'s own parameters (`inner[1]`), naming that instance's
        /// closure as `Const::FunctionInstance` names a function's; the
        /// elaborator names the instance, so concrete MIR holds none.
        arguments: Vec<TyArg>,
    },
    /// Extend an owner's MIR live range through a closure invocation without
    /// performing a value-level copy. `lower-lit` erases it after drop
    /// elaboration; concrete MIR holds none.
    KeepAlive {
        var: VarId,
    },
    Const {
        dest: Reg,
        k: Const,
    },
    /// The static address of a parameter list's elements, laid out once for
    /// the whole program as a constant array (upstream's `global_constant`
    /// over `#pop.variadic_to_array`): `dest` is a `Pointer[E,
    /// ImmStaticOrigin]` to the first element. A template holds the list as
    /// the `Const::Param` it denotes; the elaborator closes it to the
    /// `Const::Value` tuple of its elements.
    ParamListAddress {
        dest: Reg,
        values: Const,
    },
    /// Move `src` into compile-time memory and set `dest`, a reference
    /// typed by `dest`'s register, to it: upstream's `#lit.store_to_mem`,
    /// the `ref[ComptimeOrigin]` a parameter-domain value is borrowed
    /// through — immutable for a binding (`PMBValue`), mutable for a
    /// temporary (`PMRValue`). Only a lifted compile-time evaluation's body
    /// holds one, where it anchors a value the evaluation borrows (a local
    /// `comptime` binding, a folded receiver); compile-time memory is never
    /// destroyed, so a reference into it survives the evaluation's result.
    StoreToMem {
        dest: Reg,
        src: Reg,
    },
    /// Cross the compile-time literal boundary selected by the checker.  The
    /// operand is an exact `IntLiteral`/`FloatLiteral`; `target` is a concrete
    /// scalar (or width-one scalar alias).  Backends must implement this
    /// conversion explicitly rather than infer it from a later store.
    MaterializeLiteral {
        dest: Reg,
        value: Reg,
        target: Ty,
    },
    /// The built-in scalar conversion of a numeric scalar or literal, a
    /// `Bool`, or a width-one SIMD value to `target`. MIR lowering emits
    /// only the `Bool` one, a scalar's truthiness test, standing for the
    /// `@always_inline("builtin")` `__bool__` upstream inlines, and
    /// `lower-lit` writes it as that body ([`super::lower_scalar_truth`]),
    /// so concrete MIR holds none.
    ScalarCast {
        dest: Reg,
        value: Reg,
        target: ScalarConversion,
    },
    /// Upstream's `pop.cast_from_builtin` or `pop.cast_to_builtin`: the
    /// operand's bits retyped between the MLIR builtin `index` and its
    /// `!kgen.scalar<index>` storage, an `Int`, between the builtin `i1`
    /// and its `!kgen.scalar<bool>` storage, or between the builtin `ui8`
    /// and its `!kgen.scalar<ui8>` storage. Exactly one of `dest` and
    /// `value` is the builtin, which names the direction.
    BuiltinCast {
        dest: Reg,
        value: Reg,
    },
    /// An address retyped among a `Pointer`, the `!kgen.pointer` it wraps,
    /// and the `!lit.ref` it is built from, with its bits unchanged: what
    /// upstream's one-field `Pointer` computes with `struct.create` and
    /// `struct.extract` over `_mlir_value`, and `lit.ref.to_pointer`.
    PointerConvert {
        dest: Reg,
        value: Reg,
    },
    /// A `Pointer` retyped to a new pointee with its address and origin
    /// unchanged: upstream's `pop.pointer.bitcast`, the body of
    /// `Pointer.unsafe_bitcast[U]()`.
    PointerBitcast {
        dest: Reg,
        value: Reg,
    },
    /// An upstream `pop` lane op no built-in operator computes, over
    /// `operands` of the destination's type: `pop.div` and `pop.rem`
    /// (truncating; `index.divs`), `pop.abs` (wrapping), `pop.round` (half
    /// to even), `pop.floor`, `pop.ceil`, `pop.trunc` (the identity on
    /// integer lanes), `pop.fma`, and `pop.max` and `pop.min` (`maxnum` and
    /// `minnum` over float lanes, or and and over `bool` ones). An unsigned
    /// `index.cmp` (`ult`, `ule`, `ugt`, `uge`) compares two `index`
    /// operands into a `Bool`. Each lane is `mlir::pop_int_lane`,
    /// `mlir::pop_float_lane`, or `mlir::pop_bool_lane`; an integer
    /// division by zero traps.
    Pop {
        dest: Reg,
        op: PopOp,
        operands: Vec<Reg>,
        /// Upstream's `fastmathFlags` attribute, which `pop.fma` takes:
        /// `None` when the op has none. In a template it may be a parameter
        /// constant; in concrete MIR it is a closed `#pop.fmf<flag>`
        /// attribute (`mlir::FastMathFlags`), which a native backend writes
        /// on the intrinsic call.
        fastmath: Option<Const>,
    },
    /// `pop.call_llvm_intrinsic`: a call of the LLVM intrinsic `intrinsic`
    /// names (a `!kgen.string`) over `args`, with the `Bool` side-effect
    /// flag `has_side_effect`; the destination is typed by the call's
    /// `_type`, and there is none when `_type=None` (upstream's op has no
    /// result then). In a template either constant
    /// may be a parameter, and `spread` the position of a heterogeneous
    /// collector the call passes as its elements. In concrete MIR both are
    /// closed, the name is one `llvm_intrinsic::LlvmIntrinsic` parses,
    /// nothing spreads, and the register types are a signature it takes.
    CallLlvmIntrinsic {
        dest: Option<Reg>,
        intrinsic: Const,
        has_side_effect: Const,
        args: Vec<Reg>,
        spread: Option<usize>,
    },
    /// `pop.external_call`: a call of the C function `symbol` (its `func`
    /// attribute) over the loaded values `args`, as upstream's
    /// `external_call` body emits it. The destination is typed by the
    /// declared return type; a `void` callee has none, as upstream's op
    /// with `_type=None` has no result. `symbol`
    /// names a row of the closed libc table (`mojito_types::ffi`), which
    /// gives the C prototype each backend calls it by. The call may read
    /// and write any memory its pointer operands reach.
    ExternalCall {
        dest: Option<Reg>,
        symbol: String,
        args: Vec<Reg>,
    },
    /// An atomic access, as `std.atomic` spells it: a `pop.load` or
    /// `pop.store` carrying an `ordering`, `pop.atomic.rmw`,
    /// `pop.atomic.cmpxchg`, or `pop.fence` (`mlir::AtomicOp`).
    /// `reference` is the address as an untracked `!lit.ref` to the
    /// element, absent for a fence; `operands` are a store's value, an
    /// rmw's operand, or a cmpxchg's expected and desired values. `dest` is
    /// a load's value, an rmw's replaced value, or a cmpxchg's
    /// `(value, !kgen.scalar<bool>)` literal struct; a store and a fence
    /// have none, as upstream's ops have no result.
    /// `ordering` (a cmpxchg's success ordering) and `failure_ordering`
    /// are `#pop.atomic_ordering<…>` attributes and `syncscope` a
    /// `!kgen.string`: parameter constants in a template, closed ones the
    /// op takes (`AtomicOp::ordering_error`) in concrete MIR.
    Atomic {
        dest: Option<Reg>,
        op: mojito_types::mlir::AtomicOp,
        reference: Option<Reg>,
        operands: Vec<Reg>,
        ordering: Const,
        failure_ordering: Option<Const>,
        syncscope: Option<Const>,
    },
    /// Upstream's `kgen.is_run_in_comptime_interpreter`: a `Bool` that is
    /// `True` while the comptime interpreter runs the function and `False`
    /// in the compiled program. The VM answers it per run, under CTFE fuel or
    /// not, and a native backend writes `False`; no pass folds it.
    IsRunInComptimeInterpreter {
        dest: Reg,
    },
    /// Upstream's `kgen.source_loc{inlineCount}`: the `(line, column,
    /// file)` tuple (`index`, `index`, `!kgen.string`) of the call site
    /// `inline_count` frames out along `location`, the call-site chain
    /// the inliner built, innermost first, as MLIR's `callsite(callee at
    /// caller)` location nests it. Lowering starts it at the op's own
    /// span; an `@always_inline` splice appends the call's site, and a
    /// `nodebug` or `builtin` one replaces it by the call's, so the walk
    /// past the last frame stays at the outermost site.
    /// `inline_count` is a closed `index` constant, or a template's
    /// parameter constant the elaborator closes. The driver resolves each
    /// one to constants after the post-elaboration pipeline; the VM
    /// answers one it meets in a compile-time application with the pin's
    /// parameter-context placeholder.
    SourceLoc {
        dest: Reg,
        inline_count: Const,
        /// Not encoded, as [`MirFunction::spans`]: a decoded op answers
        /// its register's span.
        #[serde(skip)]
        location: Vec<SourceSpan>,
    },
    /// `x`, `x^`, `borrow x`, … — a use of a variable, tagged with how (`mode`).
    /// `constructor` names the `__copyinit__` a copy runs or the
    /// `__moveinit__` a move runs, as upstream's copy/move insertion names it
    /// at each site: the template member in a parametric body, its instance
    /// in concrete MIR. `None` for a borrow, a forward, or a value whose
    /// struct records no such member, which is copied or moved by its type.
    UseVar {
        dest: Reg,
        var: VarId,
        mode: UseMode,
        constructor: Option<SymbolRef>,
    },
    /// A **partial move** `p.a^`, or a constant-index move from compiler-private
    /// Tuple storage — transfer one independently owned sub-place out of a
    /// variable, reading its value into `dest`. The ownership analysis tracks
    /// this at place granularity (moving `p.a` leaves `p.b` usable, and moving
    /// Tuple element 0 leaves element 1 usable); at runtime the slot is left a
    /// tombstone so a later aggregate drop skips it. Whole-variable moves stay
    /// `UseVar { mode: Move | Forward }`; user-facing indexed transfers remain restricted
    /// by checking to copyable value reads.
    MovePlace {
        dest: Reg,
        place: MirPlace,
    },
    /// `var := <register>` — (re)define a variable slot from a register (lowered
    /// from a HIR `Bind`). The write paired with `UseVar`; Stage 6 reads it as a
    /// dataflow *def* (transitions the var to `Owned`). `binding_ty` is the
    /// checker-resolved destination type; source annotation syntax never enters
    /// MIR. `None` on reassignment keeps the slot's existing runtime type.
    /// `in_place` marks the binding as the result storage of the immediately
    /// preceding non-raising call-family instruction (Mojo's `out`-slot
    /// initialization): the binding is part of its producer, so the producer's
    /// deaths happen after it and the slot, dead at its definition, drops
    /// before the call's argument temporaries.
    DefVar {
        var: VarId,
        src: Reg,
        binding_ty: Option<Ty>,
        in_place: bool,
    },
    /// `var x: T` — the slot's declaration point, where its scope begins
    /// (Mojo gives a `var` its storage at the declaration, and the first
    /// assignment initializes it). It writes and reads nothing, is no
    /// liveness def or use, and is a no-op on both backends; region locality
    /// counts it as a def site, so a slot declared outside a `try` survives
    /// the body's exit however many of its stores lie inside.
    DeclareVar {
        var: VarId,
    },
    UnOp {
        op: PrefixOp,
        dest: Reg,
        a: Reg,
        /// The error contract of the operator method's call, as a call's
        /// `raises`; `None` for a built-in or non-raising operator.
        raises: Option<Raises>,
    },
    BinOp {
        op: InfixOp,
        dest: Reg,
        a: Reg,
        b: Reg,
        /// Checker-selected operator implementation when nominal overload
        /// resolution was required (notably a concrete Tuple membership
        /// overload). Backends must not reselect it by name/arity.
        resolved: Option<SymbolRef>,
        /// The error contract of the operator call, as a call's `raises`;
        /// `None` for a built-in or non-raising operator.
        raises: Option<Raises>,
        /// As a `MethodCall`'s: the bound `resolved` was selected through
        /// when it differs from what the left operand's type spells.
        refined_bound: Option<Box<MirRefinedBound>>,
        /// Upstream's `fastmathFlags` attribute on a `pop.add`, `pop.sub`,
        /// or `pop.mul` this computes: `None` for every operator and for an
        /// op without one. In a template it may be a parameter constant; in
        /// concrete MIR it is a closed `#pop.fmf<flag>` attribute
        /// (`mlir::FastMathFlags`), which a native backend writes on a float
        /// instruction and integer lanes ignore.
        fastmath: Option<Const>,
    },
    /// A free-function / constructor / builtin call. `args` are the
    /// callee's operands in its call layout, one per declared parameter in
    /// order, as upstream's call passes them after binding: the call has no
    /// keyword operand ([`crate::mir::fill_omitted_arguments`] places each
    /// written keyword at its parameter's slot).
    /// An operand the callee binds by address is a `ref.make` of the
    /// caller's storage, as upstream's `lit.call` takes a `!lit.ref`
    /// operand; the call carries no other record of the places it reads
    /// ([`crate::mir::OperandAddresses`]).
    Call {
        dest: Reg,
        func: FuncRef,
        /// Checker-selected error contract for this call, if it may raise.
        raises: Option<Raises>,
        args: Vec<Reg>,
        /// Concrete captured-owner effects performed transitively during this
        /// call. Static verification consumes these; execution erases them.
        capture_accesses: Vec<MirCaptureAccess>,
        /// Supplied compile-time arguments in the callee's declaration
        /// order, each named by the declared parameter it binds
        /// ([`MirParamArg`]); type arguments have no register. Origin
        /// arguments are semantically erased before this list.
        param_arg_regs: Vec<MirParamArg>,
        /// The spelled receiver of a static call on a generic struct
        /// (`Pair[Self.U].count()`), in the caller's binder scope. No runtime
        /// argument need carry the struct's parameters, so the elaborator
        /// binds them from this type; a resolved call keeps none.
        receiver: Option<Ty>,
        /// The compile-time arguments the checker solved for a call of a
        /// generic `def`, over the argument view of its declared list
        /// ([`ParamDecl::argument_view`]), in the caller's binder scope. A type argument no runtime parameter or result spells
        /// (`bytes[Int]()`) is bound from here by the elaborator; a resolved
        /// call keeps none.
        instantiated_args: Vec<TyArg>,
        /// The position in `args` of the operand the callee's positional
        /// collector takes whole, the last positional one: the pack the
        /// call builds of its overflow (`total(1, 2)`, a `tuple.make`, as
        /// upstream's call builds the `VariadicPack`), or the caller's own
        /// collector spread (`show(*args)`), a `VariadicPack` over a pack
        /// still a parameter. The elaborator reads a spread's elements from
        /// that operand and builds the call's pack of them; a call of the
        /// builtin `print` takes the elements as its arguments instead.
        spread: Option<usize>,
    },
    /// A call through a runtime function value. Callable parameters use this
    /// instruction instead of treating the parameter name as a global symbol.
    /// The callee is the operand alone, as upstream's indirect call takes
    /// the closure or function value; a pass wanting its storage follows
    /// the operand's defining load ([`crate::mir::callee_slots`]).
    CallIndirect {
        dest: Reg,
        callee: Reg,
        /// Exact checker-selected nominal `__call__` target, or a
        /// signature-qualified abstract target for a `def(...)` value. The VM
        /// consults this only when `callee` is a nominal callable struct.
        resolved: Option<SymbolRef>,
        /// Checker-selected error contract of the callable value.
        raises: Option<Raises>,
        args: Vec<Reg>,
        capture_accesses: Vec<MirCaptureAccess>,
        /// Compile-time arguments supplied while invoking a generic callable
        /// value, named by their declarations as `Call`'s are.
        param_arg_regs: Vec<MirParamArg>,
        /// The whole declared list of the generic callable contract selected
        /// by checking, origin binders in place. Contract-side
        /// defaults govern omitted arguments even when the concrete function
        /// value declares different defaults.
        param_decls: Vec<ParamDecl>,
        /// Fully instantiated checker contract for this invocation, when
        /// explicit compile-time arguments resolve dependent parameter/result
        /// types. Generic callable storage may remain symbolic; executable
        /// operand verification uses this concrete view.
        instantiated_contract: Option<Ty>,
        /// Complete checker-resolved generic arguments over the argument
        /// view of `param_decls`.
        /// This semantic-only substitution witness lets verification validate
        /// `instantiated_contract` without inspecting the instructions which
        /// materialized compile-time argument registers.
        instantiated_args: Vec<TyArg>,
        /// Like `Call::spread`: the position in `args` of the operand a
        /// nested `def`'s or function value's positional collector takes
        /// whole, the pack the call builds or the caller's spread
        /// (`count(*args^)`), which the elaborator expands before it names
        /// the lifted body's instance.
        spread: Option<usize>,
    },
    /// A method call `recv.method(args)`. A receiver the method binds by
    /// address is a `ref.make` of the caller's storage, as `Call`'s
    /// operands are: a writable place for a `mut self` method, or the
    /// call-result slot a borrowing view or a memory-only `read` receiver
    /// is retained in.
    MethodCall {
        dest: Reg,
        recv: Reg,
        method: String,
        resolved: Option<SymbolRef>,
        /// Checker-selected concrete or trait-requirement error contract.
        raises: Option<Raises>,
        /// Reference-return ABI retained independently from the destination
        /// value type. A value-returning method may itself produce a
        /// reference-valued element, so the verifier must not infer ABI from
        /// `reg_types[dest]`.
        reference_result: Option<Box<mojito_types::origin::RefTy>>,
        /// Checker-proven adaptation from a concrete implementation ABI to the
        /// abstract result promised at this call site, with the constructor
        /// its copy names.
        result_adapter: Option<Box<MirResultAdapter>>,
        args: Vec<Reg>,
        /// Whether the call may write through its receiver: a `mut` or
        /// mutable `ref` receiver, or a consuming one. A borrowed `self`
        /// receiver only reads its place, so a live shared loan on that place
        /// (a reference result used as the receiver) does not conflict with
        /// the call. Unchecked lowering paths stay conservatively `true`.
        recv_writes: bool,
        /// The selected callee's receiver convention, as upstream's call
        /// carries each operand's convention; `None` when the call records
        /// no checked contract. A `deinit` receiver (upstream's `DeinitMem`)
        /// makes the call itself consume the storage its receiver
        /// `ref.make` addresses, as upstream's call consumes its operand
        /// (`memConsume`), so no marker after the call ends it; a
        /// register-passable `var` or `deinit` receiver consumes the
        /// receiver register.
        receiver_convention: Option<mojito_ast::ast::ArgConvention>,
        capture_accesses: Vec<MirCaptureAccess>,
        /// Compile-time arguments supplied by direct parameterized-method
        /// syntax, in source order. Callable/scalar value parameters retain a
        /// runtime register; type parameters occupy an erased slot.
        param_arg_regs: Vec<MirParamArg>,
        /// Checker-selected method's whole declared list, origin binders in
        /// place. This prevents lowering from reconstructing a bound-method
        /// type from the source member.
        param_decls: Vec<ParamDecl>,
        /// The method's own compile-time arguments the checker solved, over
        /// the argument view of `param_decls`, as `Call::instantiated_args`
        /// carries a `def`'s:
        /// symbolic only over the caller's own binders. A binder no runtime
        /// argument spells (`s.name[Int]()`) is bound from here by the
        /// elaborator; a resolved call keeps none.
        instantiated_args: Vec<TyArg>,
        /// Like `Call::spread`: the position in `args` of the operand the
        /// method's positional collector takes whole, the pack the call
        /// builds or the caller's spread (`Sink().take(*args)`).
        spread: Option<usize>,
        /// The bound the checker selected `resolved` through when it
        /// differs from what the receiver's type spells.
        refined_bound: Option<Box<MirRefinedBound>>,
    },
    /// A call through a trait bound: the requirement its bound's
    /// conformance answers, called on `recv`, as upstream's
    /// `kgen.call_param` calls `#kgen.get_witness<T, @Trait, "name">`.
    /// The callee is the witness alone ([`MirWitness`]); the operands,
    /// conventions, and compile-time arguments are a method call's, bound
    /// by the requirement's signature. Where the witness's type value
    /// closes at a struct, the inliner or the elaborator folds the call to
    /// the `call` of the member its conformance records.
    ///
    /// An initializer's witness (`T()`, `T(copy=x)`) takes no receiver, as
    /// upstream's op has no receiver slot: its `out self` is `dest`, and
    /// [`crate::mir::construct_type_parameters`] folds it.
    CallParam {
        dest: Reg,
        callee: Box<MirWitness>,
        recv: Option<Reg>,
        /// The requirement's error contract.
        raises: Option<Raises>,
        /// Like `MethodCall::reference_result`.
        reference_result: Option<Box<mojito_types::origin::RefTy>>,
        /// Like `MethodCall::result_adapter`.
        result_adapter: Option<Box<MirResultAdapter>>,
        args: Vec<Reg>,
        /// Like `MethodCall::recv_writes`.
        recv_writes: bool,
        /// Like `MethodCall::receiver_convention`.
        receiver_convention: Option<mojito_ast::ast::ArgConvention>,
        capture_accesses: Vec<MirCaptureAccess>,
        /// Like `MethodCall::param_arg_regs`.
        param_arg_regs: Vec<MirParamArg>,
        /// The requirement's whole declared list, origin binders in place.
        param_decls: Vec<ParamDecl>,
        /// The requirement's own compile-time arguments the checker
        /// solved, over the argument view of `param_decls`.
        instantiated_args: Vec<TyArg>,
        /// Like `MethodCall::spread`.
        spread: Option<usize>,
    },
    /// Move the initialized element at an address out, upstream's
    /// `lit.load.consume` of `__get_address_as_owned_value(k)`. The storage
    /// becomes uninitialized, so later reads, takes, and destroys are invalid
    /// until a store initializes it. `lower-lit` makes it a plain load, so a
    /// lowered body holds none.
    PointerStorageTake {
        dest: Reg,
        pointer: Reg,
        index: Reg,
        element: Ty,
    },
    /// Destroy the initialized element at an address and leave its
    /// storage uninitialized: the discard of `__get_address_as_owned_value`
    /// (the body of the library's `unsafe_deinit_pointee`), an assignment
    /// through a handle, or a parametric slot's drop. It is upstream's
    /// `lit.load.consume` whose value destructor insertion destroys.
    /// `destructor` names the element's `__deinit__`, as on
    /// [`MirInstr::DropVar`]. `lower-lit` makes it its destructor's call, or
    /// the call of `Deinitable.__deinit__`'s witness where only an instance
    /// decides it, so a lowered body holds none.
    PointerStorageDestroy {
        dest: Reg,
        pointer: Reg,
        index: Reg,
        element: Ty,
        destructor: Option<SymbolRef>,
    },
    /// Struct/field *read* `base.field` inside an rvalue (name-based; the backend
    /// resolves layout). Field/index *writes* go through `Store`/a `MirPlace`.
    GetField {
        dest: Reg,
        base: Reg,
        field: String,
    },
    /// Subscript *read* `base[index]` inside an rvalue. Nominal collection
    /// subscripts carry their complete checker-selected invocation in `call`.
    /// This includes the exact `__getitem__` target, effects, parameter access,
    /// compile-time arguments, captures, and any reference-return contract; the
    /// backend never re-derives overload resolution or borrowing semantics.
    Index {
        dest: Reg,
        base: Reg,
        index: Reg,
        call: Option<Box<MirSubscriptCall>>,
        intrinsic: Option<MirIntrinsicSubscript>,
    },
    /// `object[a, b:c]`: variadic `__getitem__` dispatch with every slice
    /// descriptor selected by the checker and constructed explicitly by the VM.
    /// The operands are positional, one per slot of the accessor's
    /// [`mojito_ast::call::CallLayout`], as upstream's `s[byte=i]` is the
    /// call `s.__getitem__(i)` after sema: each contract argument names
    /// its operand by position. Lowering writes the keyword operands
    /// (`s[byte=i]`, `s[byte=a:b]`) after the positional ones, in written
    /// order, as the contract's keyword sources name them, until
    /// [`crate::mir::fill_omitted_arguments`] places them.
    MultiIndex {
        dest: Reg,
        object: Reg,
        args: Vec<MirSubscriptArg>,
        call: Option<Box<MirSubscriptCall>>,
    },
    /// `object[a, b:c] = value`: checked `__setitem__` dispatch. A `mut self`
    /// implementation's receiver is a `ref.make` of the storage it writes,
    /// as a method call's is. The operands are `args`, then `value`, one per
    /// slot of the setter's layout, as `MultiIndex`'s are: upstream's
    /// `a[k=i] = v` is the positional call `a.__setitem__(i, v)`, the value
    /// bound to the parameter `SubscriptDLValue::emitStore` names, the first
    /// declared setter's last, through ordinary call binding: its slot is
    /// wherever the setter declares that parameter, so a keyword-only
    /// index declared after it follows it (`value_slot`). Until the fill
    /// places them, keyword index operands follow the positional ones in
    /// `args` and the value is the contract's last keyword source.
    MultiSet {
        receiver: Reg,
        args: Vec<MirSubscriptArg>,
        value: Reg,
        call: Box<MirSubscriptCall>,
        /// The position the value binds among the placed operands when an
        /// index follows it ([`store_operands`]); `None` while it is the
        /// last.
        #[serde(default)]
        value_slot: Option<usize>,
    },
    /// `place = src` — a write through a place (`p.x = e`, `xs[i] = e`, nested).
    Store {
        place: MirPlace,
        src: Reg,
    },
    /// Initialize reference-valued storage with a reference handle.  Ordinary
    /// `Store` on the same typed place writes through the established handle.
    StoreRef {
        place: MirPlace,
        reference: Reg,
    },
    /// Read a place into a register — for a read-modify-write (`place OP= e`),
    /// where the place (and its indices) must be evaluated exactly once.
    LoadPlace {
        dest: Reg,
        place: MirPlace,
    },
    /// Construct the compiler-private heterogeneous pack-storage primitive.
    /// Source Tuple/List/Set/Dict values are nominal structs and therefore use
    /// ordinary `Call`/`MethodCall` instructions instead of aggregate opcodes.
    /// One typed the elements' tuple is a heterogeneous collector bound to a
    /// list or a typed `Tuple[T, ...]` construction.
    MakeTuple {
        dest: Reg,
        elems: Vec<Reg>,
        /// Resolved element types when available. Typed `Tuple[T, ...](...)`
        /// construction uses these to materialize each argument precisely.
        element_types: Option<Vec<Ty>>,
    },
    /// Build `dest`'s `!pop.array` from one register per element, in
    /// order: upstream's `pop.array.create`, which a call emits for the
    /// element pointers of its callee's `*xs: T`
    /// ([`crate::mir::variadics`]).
    MakeArray {
        dest: Reg,
        elems: Vec<Reg>,
    },
    /// Build `dest`'s reference pack (`!lit.ref.pack`, `TyKind::LitRefPack`)
    /// from one reference per element, in order: upstream's
    /// `lit.ref.pack.create`, which a call emits for the elements of its
    /// callee's `*args: *Ts` ([`crate::mir::variadics`]).
    MakeRefPack {
        dest: Reg,
        elems: Vec<Reg>,
    },
    /// Concatenate the reference packs `packs` (each a `TyKind::LitRefPack`
    /// of `dest`'s origin and mutability) into `dest`'s, whose element list
    /// is the `param_list.concat` of theirs: upstream's
    /// `lit.ref.pack.concat`, which a call emits for a collector `*args:
    /// *Ts` it passes plain operands and unpacked packs together
    /// ([`crate::mir::call_defaults`]). `lower-lit` makes it a
    /// [`Self::StructConcat`].
    ConcatRefPack {
        dest: Reg,
        packs: Vec<Reg>,
    },
    /// Concatenate the literal structs `structs` (`TyKind::Tuple`, or a
    /// `TyKind::LitRefPack` as the struct of its element references) into
    /// `dest`'s, every element of each in order: upstream's
    /// `kgen.struct.concat`, which `LowerLIT` makes of a
    /// `lit.ref.pack.concat`. The elaborator expands it into
    /// [`Self::StructExtract`]s and a [`Self::MakeStruct`] once every
    /// operand's length is bound.
    StructConcat {
        dest: Reg,
        structs: Vec<Reg>,
    },
    /// Load the value each `!kgen.pointer` of the literal struct `pack`
    /// addresses into `dest`'s literal struct (`TyKind::Tuple`) of those
    /// values: upstream's `kgen.struct.load_indirect`, which
    /// `VariadicPack` applies to `get_as_kgen_pack()` to load its elements.
    /// The elaborator expands it once the pack is bound.
    LoadIndirect {
        dest: Reg,
        pack: Reg,
    },
    /// Element `index` of the literal struct `base` (`TyKind::Tuple`, or a
    /// `TyKind::LitRefPack` as the struct of its element references):
    /// upstream's `kgen.struct.extract`, which `LowerLIT` makes of a
    /// `lit.ref.pack.extract`. The index is its `index` attribute, a closed
    /// `index` constant, or a template's parameter constant the elaborator
    /// closes, as [`Self::ArrayGet`]'s is.
    StructExtract {
        dest: Reg,
        base: Reg,
        index: Const,
    },
    /// Build `dest`'s `!pop.array` holding `value` in every element:
    /// upstream's `pop.array.repeat`. The element count is `dest`'s type's.
    ArrayRepeat {
        dest: Reg,
        value: Reg,
    },
    /// Element `index` of the `!pop.array` `array`: upstream's
    /// `pop.array.get`. The index is its `index` attribute, a closed `index`
    /// constant, or a template's parameter constant the elaborator closes.
    /// `dest` is the owned value of the element's bits, as upstream's op
    /// result is an owned SSA value; the array never destroys its elements.
    ArrayGet {
        dest: Reg,
        array: Reg,
        index: Const,
    },
    /// The `!pop.array` `array` with element `index` replaced by `value`:
    /// upstream's `pop.array.replace`, whose `index` is [`Self::ArrayGet`]'s.
    ArrayReplace {
        dest: Reg,
        array: Reg,
        value: Reg,
        index: Const,
    },
    /// The `!kgen.pointer` to element `index` (a run-time
    /// `!kgen.scalar<index>` register) of the `!pop.array` the `!kgen.pointer` `array`
    /// addresses: upstream's `pop.array.gep`, which reads nothing and
    /// bound-checks nothing.
    ArrayGep {
        dest: Reg,
        array: Reg,
        index: Reg,
    },
    /// Fresh stack storage for one value of the element type of `dest`'s
    /// `!kgen.pointer`, whose address `dest` holds: upstream's
    /// `pop.stack_allocation` of count 1, which `LowerLIT` makes of a
    /// `lit.var.decl`. The storage holds no value until a store writes
    /// it, and it lives until its frame returns. `name` is the source name
    /// of the variable it holds, if any.
    ///
    /// Every allocation has upstream's `markedLifetimes`: the values it
    /// holds begin and end at [`Self::StackAllocLifetimeStart`] and
    /// [`Self::StackAllocLifetimeEnd`] ops naming it.
    StackAllocation {
        dest: Reg,
        name: Option<String>,
    },
    /// The start of a value's lifetime in each of the allocations
    /// `values`: upstream's `pop.stack_alloc.lifetime.start`, which
    /// `LowerLIT` makes of the `lit.var.lifetime.start` `CheckLifetimes`
    /// places before the op defining a variable's value, its first
    /// definition and each reassignment, but not an update in place
    /// through a reference. Each operand is a distinct
    /// [`Self::StackAllocation`]'s address. It allocates (MLIR's
    /// `Allocate`), and running it does nothing.
    StackAllocLifetimeStart {
        values: Vec<Reg>,
    },
    /// The end of the value's lifetime in each of the allocations
    /// `values`: upstream's `pop.stack_alloc.lifetime.end`, which
    /// `LowerLIT` makes of the `lit.var.lifetime.end` `CheckLifetimes`
    /// places after the op where a variable's value dies, its destruction
    /// or a move out of it, once for every value reaching that point.
    /// Each operand is a distinct [`Self::StackAllocation`]'s address. It
    /// frees (MLIR's `Free`), and running it does nothing.
    StackAllocLifetimeEnd {
        values: Vec<Reg>,
    },
    /// The `!kgen.pointer` to a read-only copy of `value`, laid out once for
    /// the whole program at the element type of `dest`'s pointer:
    /// upstream's `pop.global_constant`, which `stack-reuse` makes of an
    /// allocation that only ever holds a large array constant
    /// (`optimizeReadOnlyMemory`). Writing through it is undefined.
    GlobalConstant {
        dest: Reg,
        value: Const,
    },
    /// The `!kgen.pointer` to field `index` of the struct (a declared
    /// struct, a literal struct, or a `SIMD`'s one `!kgen.simd` field) the
    /// `!kgen.pointer` `container` addresses: upstream's `kgen.struct.gep`,
    /// which `LowerLIT` makes of a `lit.ref.struct.ger`. It reads nothing.
    /// A template's index may be a parameter ([`Proj::FieldAt`]'s), which
    /// the elaborator closes per instance.
    StructGep {
        dest: Reg,
        container: Reg,
        index: mojito_types::types::FieldIndex,
    },
    /// Load the value the `!kgen.pointer` `pointer` addresses into `dest`,
    /// typed its element type: upstream's `pop.load`.
    PopLoad {
        dest: Reg,
        pointer: Reg,
    },
    /// Store `value` where the `!kgen.pointer` `pointer` addresses, typed
    /// its element type: upstream's `pop.store`.
    PopStore {
        value: Reg,
        pointer: Reg,
    },
    /// The `!kgen.pointer` to alternative `index`'s payload of the
    /// `Variant` the `!kgen.pointer` `variant` addresses: upstream's
    /// `pop.variant.bitcast`. It reads nothing and checks no tag.
    VariantBitcast {
        dest: Reg,
        variant: Reg,
        index: mojito_types::types::VariantIndex,
    },
    /// The `!kgen.pointer` to the tag of the `Variant` the `!kgen.pointer`
    /// `variant` addresses, an unsigned integer scalar at the variant
    /// layout's tag width: upstream's `pop.variant.discr_gep`. It reads
    /// nothing.
    VariantDiscrGep {
        dest: Reg,
        variant: Reg,
    },
    /// Build a struct value of `dest`'s type from one register per field,
    /// in declaration order, running no constructor: upstream's
    /// `kgen.struct.create`, which `sroa` emits for a whole read of a split
    /// slot or allocation. It is pure, as upstream's is: the slot form
    /// builds one only of a type whose drop runs no code, and the lowered
    /// form's whole load moves the value, which no later drop elaboration
    /// reads.
    MakeStruct {
        dest: Reg,
        fields: Vec<Reg>,
    },
    /// Construct a tagged union. Alternative order determines the runtime tag.
    /// The payload takes `value` by move, as upstream's `init_pointee_move`;
    /// `constructor` names the `__moveinit__` it runs, as on a `var.use`
    /// move.
    MakeVariant {
        dest: Reg,
        alternatives: Vec<Ty>,
        index: mojito_types::types::VariantIndex,
        value: Reg,
        constructor: Option<SymbolRef>,
    },
    /// Test a tag selected during semantic checking.
    VariantIs {
        dest: Reg,
        variant: Reg,
        index: mojito_types::types::VariantIndex,
    },
    /// The index of the active alternative, an `Int`: the discriminant an
    /// `enum`'s storage reads, as upstream's `pop.variant.discr_gep`.
    VariantTag {
        dest: Reg,
        variant: Reg,
    },
    /// Extract the active alternative, trapping on a tag mismatch.
    VariantGet {
        dest: Reg,
        variant: Reg,
        index: mojito_types::types::VariantIndex,
    },
    /// Move alternative `index`'s payload out of an already-consumed
    /// variant value, whatever its tag: the payload's `pop.load` through
    /// `pop.variant.bitcast` that upstream's `_VariantStorage.unwrap` is.
    /// `Variant.unwrap` tests the tag first, in its library body.
    VariantTake {
        dest: Reg,
        variant: Reg,
        index: mojito_types::types::VariantIndex,
    },
    /// Fresh `Variant` storage of `variant`'s type holding alternative
    /// `index`, whose payload is a copy of `variant`'s, which holds that
    /// alternative: an arm of upstream's
    /// `_DefaultVariantStorage.__init__(copy=)`, which sets the
    /// discriminant and writes the payload's copy in place through
    /// `pop.variant.bitcast` (`unsafe_write(copy=)`), so no move follows.
    /// `constructor` names the `__copyinit__` that initializes the payload;
    /// a copy naming none copies the payload's bits, which concrete MIR
    /// allows only for a payload whose copy runs no code. The elaborator
    /// writes a copy of storage whose copy runs code as a `variant.is`
    /// switch over these ([`crate::mir::expand_by_type_copies`]).
    VariantCopy {
        dest: Reg,
        variant: Reg,
        index: mojito_types::types::VariantIndex,
        constructor: Option<SymbolRef>,
    },
    /// SIMD construction `SIMD[DType.<dt>, width](elems)` (or a scalar-alias like
    /// `Int32(x)`). The element `dtype`/`width` are the construction type's
    /// slots: known, or in a generator the parameter expressions the body
    /// names (`Scalar[dt](x)`, `SIMD[dt, 2 * n](x)`), which the elaborator
    /// closes per instance; concrete MIR holds known slots. `elems` are the
    /// lane values (exactly `width`, or one to splat).
    MakeSimd {
        dest: Reg,
        dtype: mojito_types::types::SimdDtype,
        width: mojito_types::types::SimdWidth,
        elems: Vec<Reg>,
    },
    /// Elementwise dtype conversion, upstream's `pop.cast`: integer lanes
    /// wrap, float lanes truncate toward zero into an integer, a `bool` lane
    /// widens to 0 or 1, and a lane cast to `bool` is its low bit (`trunc`
    /// to `i1`; a float lane truncated first, as `fptoui` reads one in
    /// range). The target `dtype`/`width` are the result type's slots, like
    /// [`MirInstr::MakeSimd`]'s.
    SimdCast {
        dest: Reg,
        value: Reg,
        dtype: mojito_types::types::SimdDtype,
        width: mojito_types::types::SimdWidth,
        /// Upstream's `fastmathFlags` attribute on the `pop.cast`: `None`
        /// when it has none. In concrete MIR it is a closed `#pop.fmf<flag>`
        /// attribute, which LLVM lowering drops, as upstream's does.
        fastmath: Option<Const>,
    },
    /// Bit reinterpretation, upstream's `pop.bitcast`: the operand's bits
    /// read as the result type, which has the same total bit width. Lanes
    /// pack little-endian, lane 0 lowest; a `bool` lane is one bit, so the
    /// lane count may differ (eight `bool` lanes are one `uint8`). The
    /// target `dtype`/`width` are the result type's slots, like
    /// [`MirInstr::MakeSimd`]'s.
    SimdBitcast {
        dest: Reg,
        value: Reg,
        dtype: mojito_types::types::SimdDtype,
        width: mojito_types::types::SimdWidth,
    },
    /// Lane gather `v.shuffle[*mask]()`, `v.slice[...]()`, or `v.join(w)`:
    /// result lane `i` is lane `mask[i]` of `value`'s lanes followed by
    /// `other`'s, which only a join has (`shufflevector`'s second operand,
    /// of `value`'s own type). The mask is a compile-time parameter: a
    /// known one has every index within those lanes and a valid SIMD width
    /// as its length; a template's names its binders, or is a
    /// `pop.simd.shuffle` attribute it computes from them, and the
    /// elaborator closes it per instance. Concrete MIR holds only a known
    /// mask.
    SimdShuffle {
        dest: Reg,
        value: Reg,
        other: Option<Reg>,
        mask: mojito_types::types::LaneMask,
    },
    /// `pop.select`: `on_true` where the one-lane `bool` `condition` (a
    /// `Bool`'s `!kgen.scalar<bool>` storage) is set, else `on_false`. Both
    /// cases are of the destination's type, a trivially register-passable
    /// one, and the two are evaluated before the selection.
    Select {
        dest: Reg,
        condition: Reg,
        on_true: Reg,
        on_false: Reg,
    },
    /// `pop.simd.select`: lane `i` of the result is `on_true`'s where lane
    /// `i` of the `bool` `mask` is set, else `on_false`'s. Both cases are of
    /// the destination's type, at the mask's width (`m.select(a, b)`).
    SimdSelect {
        dest: Reg,
        mask: Reg,
        on_true: Reg,
        on_false: Reg,
    },
    /// `pop.simd.extractelement`: lane `index` of `value`, a width-one
    /// vector of its dtype (`v[i]`). The index is an `Int`, a `UInt`, or an
    /// `Int`'s `!kgen.scalar<index>` storage, never an unconverted literal; one outside the lanes traps,
    /// where upstream's lane is poison.
    SimdExtract {
        dest: Reg,
        value: Reg,
        index: Reg,
    },
    /// `pop.simd.insertelement`: `value` with lane `index` replaced by
    /// `element`, a width-one vector of its dtype or, for `bool` lanes, a
    /// `Bool` (`v[i] = x` stores the result back to `v`). The index traps as [`MirInstr::SimdExtract`]'s
    /// does.
    SimdInsert {
        dest: Reg,
        value: Reg,
        element: Reg,
        index: Reg,
    },
    /// `pop.simd.reduce_and` / `pop.simd.reduce_or`: whether every lane, or
    /// some lane, of the `bool` vector `value` is set, as a `Bool`
    /// (`m.reduce_and()`).
    SimdReduce {
        dest: Reg,
        value: Reg,
        op: SimdReduction,
    },
    /// `lit.try` once `LowerSemanticCF`'s `lowerTryFinally` has run: a
    /// `try`/`except`/`else` whose `finally` MIR lowering copied before
    /// each terminator leaving it. Each part is a region of one block that
    /// **shares this function's registers and slots**, its block ids local.
    /// `handlers` are `lit.try`'s `exceptRegions`, of which there is at
    /// least one (`TryOp::verify`): the `except` clause's, the re-raising
    /// one MIR lowering synthesizes for a raising `try`/`finally`, or,
    /// when nothing raises to the `try`, the [`MirHandler::unreachable`]
    /// stub upstream's `parseTryStmt` gives a `try`/`finally`. A
    /// [`MirTerm::TryRaise`] in `body` naming `label` enters the handler
    /// it indexes. `label` is upstream's `try<N>`, numbered per function;
    /// labels need not be unique, as a raise names the nearest `try`
    /// carrying its label.
    ///
    /// The values are `lit.try`'s, which only `mem-2-reg` gives it, as
    /// upstream's `Mem2Reg` does: `body` takes no arguments
    /// (`TryOp::getEntryTargets`); each handler's `args` are defined by
    /// every raise entering it; `else_args` are `orelse`'s, which the
    /// body's [`MirTerm::TryYield`] defines; and `results` are the op's,
    /// which the handlers' and `orelse`'s `try.yield`s define, or the
    /// body's when there is no `orelse`.
    Try {
        label: TryLabel,
        results: Vec<Reg>,
        body: Box<MirBlock>,
        handlers: Vec<MirHandler>,
        else_args: Vec<Reg>,
        orelse: Option<Box<MirBlock>>,
    },
    /// `hlcf.if`: run `then` when `cond` holds; otherwise try each `elifs`
    /// arm in order, running its `cond` region (ended by
    /// [`MirTerm::ElifCond`]) and its `then` when that holds; otherwise run
    /// `orelse`. An arm that completes ends in [`MirTerm::Yield`], whose
    /// values define `results`. `else_args` are `orelse`'s arguments, which
    /// the last elif's [`MirTerm::ElifCond`] defines; the op enters `then`,
    /// the first elif's condition, and an `orelse` without elifs with no
    /// values, so their arguments are empty. Regions share the function's
    /// registers and slots, with local block ids like a [`MirInstr::Try`]
    /// part's; the structured form holds each as one block. Concrete MIR
    /// keeps it: the VM runs it, and Pliron lowers it to LLVM blocks as
    /// upstream's `LowerControlFlow` does.
    If {
        results: Vec<Reg>,
        cond: Reg,
        then: Box<MirBlock>,
        elifs: Vec<MirElif>,
        else_args: Vec<Reg>,
        orelse: Box<MirBlock>,
    },
    /// `hlcf.loop`: run `body` until a [`MirTerm::Break`] leaves it, its
    /// values defining `results`; [`MirTerm::Continue`] starts the next
    /// iteration. `args` are the body's arguments, one per operand: the
    /// first iteration enters with `operands`, and each `continue` defines
    /// them for the next. `label` names the loop for a labelled
    /// `break`/`continue`, which targets the nearest enclosing loop carrying
    /// it.
    Loop {
        label: Option<LoopLabel>,
        operands: Vec<Reg>,
        args: Vec<Reg>,
        results: Vec<Reg>,
        body: Box<MirBlock>,
    },
    /// `hlcf.comptime.if`: run the arm of the first of `values` that holds,
    /// else `orelse`. Each value is the `Bool` parameter value upstream's op
    /// takes as its `i1` attribute — a [`Const::Param`] of `Bool` meta the
    /// elaborator decides, or a [`Const::Bool`] once closed. `arms` has one
    /// region per value; an arm that completes ends in
    /// [`MirTerm::ComptimeYield`], whose values define `results`.
    ComptimeIf {
        results: Vec<Reg>,
        values: Vec<Const>,
        arms: Vec<MirBlock>,
        orelse: Box<MirBlock>,
    },
    /// `hlcf.comptime.for`: run `body` once per iterator the compile-time
    /// sequence `source` steps through, binding it to the parameter binder
    /// `binder`; the loop variable is an alias of `source.next_value` over
    /// it and has no storage. The body is one block holding a
    /// [`MirInstr::ComptimeIf`] on `source.has_next` and ending
    /// in [`MirTerm::Unreachable`]: the arm is the suite, which ends an
    /// iteration with [`MirTerm::ComptimeContinue`], and the else arm is the
    /// stop arm, which leaves the loop with [`MirTerm::ComptimeBreak`], as a
    /// `break` in the suite does. Nothing continues after the op but a
    /// break. `args` are the body's arguments, one per operand: the first
    /// iteration enters with `operands`, and each `comptime.for.continue`
    /// defines them for the next; each `comptime.for.break` defines
    /// `results`, whose types are the operands'. `orelse` is upstream's
    /// else region after `LowerSemanticCF`: one block holding
    /// [`MirTerm::Unreachable`], with no arguments.
    ComptimeFor {
        binder: mojito_types::param_expr::ParamRef,
        source: mojito_checked::checked::ComptimeSequence,
        operands: Vec<Reg>,
        args: Vec<Reg>,
        results: Vec<Reg>,
        body: Box<MirBlock>,
        orelse: Box<MirBlock>,
    },
    /// `kgen.param.assert`: a compile-time assertion over its `Bool`
    /// parameter value, the `i1` attribute upstream's op takes, as a
    /// [`MirInstr::ComptimeIf`] value is. The elaborator judges `value` per
    /// reached instance, failing the instance when it does not hold with
    /// `message`, a compile-time string ([`Const::Str`]) or the parameter
    /// expression ([`Const::Param`]) it evaluates to one there; concrete
    /// MIR carries none.
    ComptimeAssert {
        value: Const,
        message: Option<Const>,
        /// Whether a call graph pass spliced the assertion in with its
        /// callee's body. A `comptime if` arm that leaves drops it with the
        /// tail after the op unjudged, as the pin judges only the tail's
        /// own assertions there: `SIMD.__round__`'s dead `self * exp` at a
        /// `bool` instance never reports `SIMD.__mul__`'s.
        #[serde(default)]
        spliced: bool,
    },
    /// `hlcf.match`: run `cases` in order until one completes. A case
    /// region tests its pattern, binds, and runs its body: a failed test or
    /// guard ends in [`MirTerm::MatchNext`], which enters the next case
    /// region, or `orelse` after the last, its values defining that
    /// region's arguments (a [`MirCase`]'s `args`, or `else_args`); the op
    /// enters the first case with no values. A body that runs to its end
    /// ends in [`MirTerm::MatchComplete`], which leaves the op, its values
    /// defining `results`. `orelse` runs when no case completed and ends in
    /// [`MirTerm::Yield`], whose values define `results` too. A
    /// `break`/`continue` in a case names the enclosing loop, as in any
    /// region. Concrete MIR keeps it: the VM runs it, and Pliron lowers it
    /// to LLVM blocks as upstream's `LowerControlFlow` does.
    Match {
        results: Vec<Reg>,
        cases: Vec<MirCase>,
        else_args: Vec<Reg>,
        orelse: Box<MirBlock>,
    },
    /// Destroy the owned value in `reg`, upstream's direct `ValueToDestroy`:
    /// drop elaboration's death of an owned register that no instruction
    /// consumes. `destructor` names the `__deinit__` the drop runs, as on
    /// [`MirInstr::DropVar`]; `lower_drops` rewrites a named one into that
    /// call on `reg`, so no lowered body holds a named one: what stays is
    /// the death of a value whose type only an instance decides, which the
    /// elaborator names and calls, or drops by its fields' types.
    Drop {
        reg: Reg,
        destructor: Option<SymbolRef>,
    },
    /// Drop the value in a variable slot — placed by drop elaboration at a
    /// variable's last use (ASAP destruction) — and leave the slot empty.
    /// `destructor` names the `__deinit__` the drop runs on the whole value,
    /// as upstream's destructor insertion names it at each death: the
    /// template member in a parametric body, its instance in concrete MIR.
    /// `None` when the value's type has no destructor of its own; such a
    /// value's fields are dropped by their types, in reverse order. A no-op
    /// for values without anything to destroy. Drop elaboration lowers a
    /// named one to its destructor's call (`lower_drops`), so a named drop
    /// does not outlive it.
    DropVar {
        var: VarId,
        destructor: Option<SymbolRef>,
    },
    /// End a variable without running implicit destruction, upstream's
    /// exit `mark_destroyed`: a `deinit` parameter's or pack's end before
    /// the exit, whose parts drop elaboration has destroyed. A call's
    /// `deinit` receiver needs none, as the call consumes it
    /// ([`MirInstr::consumed_receiver`]).
    ConsumeVar {
        var: VarId,
    },
    /// Mark `place` initialized without writing it (upstream's
    /// `lit.ownership.mark_initialized`): ownership treats the place as
    /// defined from here, so a constructor may fill its storage through
    /// pointers. The ownership analysis and drop elaboration read it, and
    /// `lower-lit` erases it, so no backend sees one.
    MarkInitialized {
        place: MirPlace,
    },
    /// End `place`'s value without destroying it (upstream's
    /// `lit.ownership.mark_destroyed`): ownership treats the place as moved
    /// from here, its storage having been moved out through pointers, or,
    /// for a whole slot, handed on through a pointer to it (an owned
    /// `VariadicList`'s element, which the list's destructor ends), so no
    /// destructor runs on it. The ownership analysis and drop elaboration
    /// read it, and `lower-lit` erases it, so no backend sees one.
    MarkDestroyed {
        place: MirPlace,
    },
    /// Destroy one projected field of an aggregate now — running the field
    /// value's own destructor — and tombstone it, leaving the rest of the
    /// aggregate live. Drop elaboration emits this for a `deinit`
    /// parameter's direct fields, each at its own last use (the receiver's
    /// later `ConsumeVar` skips the tombstoned fields), and immediately
    /// before a `Store` that overwrites an initialized droppable sub-place,
    /// so the replaced value is destroyed at the assignment. `destructor`
    /// names the place value's own `__deinit__`, as on [`MirInstr::DropVar`].
    /// A named one is lowered to the call of its destructor on the place
    /// (`lower_drops`), so a `drop.place` stays only where no destructor is
    /// named yet.
    DropPlace {
        place: MirPlace,
        destructor: Option<SymbolRef>,
    },
    /// A construct the MIR/backends don't lower yet (a `try` with its exceptional
    /// edges, a nested declaration). Kept as an explicit node — rather than a
    /// lowering-time `panic!` — so a backend can report a clean error instead of
    /// crashing on an otherwise-valid program.
    Unsupported(String),
}

/// An instruction is sized for its common variants: the places and subscript
/// calls only a few call variants carry sit behind boxes, and a type is one
/// handle. The call variants' argument lists set this bound.
const _: () = assert!(std::mem::size_of::<MirInstr>() <= 328);

impl MirInstr {
    /// The `fastmathFlags` constant of the `pop.add`, `pop.sub`, `pop.mul`,
    /// `pop.fma`, or `pop.cast` this instruction computes, if it has one.
    pub const fn fastmath(&self) -> Option<&Const> {
        match self {
            Self::BinOp { fastmath, .. }
            | Self::Pop { fastmath, .. }
            | Self::SimdCast { fastmath, .. } => fastmath.as_ref(),
            _ => None,
        }
    }

    /// [`Self::fastmath`], mutably.
    pub const fn fastmath_mut(&mut self) -> Option<&mut Const> {
        match self {
            Self::BinOp { fastmath, .. }
            | Self::Pop { fastmath, .. }
            | Self::SimdCast { fastmath, .. } => fastmath.as_mut(),
            _ => None,
        }
    }

    /// The place a `deinit`-receiver call consumes in place, as upstream's
    /// call consumes a `DeinitMem` operand (`memConsume`): the storage its
    /// receiver operand, a `ref.make`, addresses (`addresses`). A `call`'s
    /// receiver is its operand 0, `deinit` as its callee declares it
    /// ([`crate::mir::OperandAddresses::deinit_receiver`]). A receiver
    /// passed by value, moved out of its storage, consumes no place here.
    pub fn consumed_receiver<'a>(
        &self,
        addresses: &'a crate::mir::OperandAddresses,
    ) -> Option<&'a MirPlace> {
        match self {
            Self::MethodCall { recv, .. }
            | Self::CallParam {
                recv: Some(recv), ..
            } if self.deinit_receiver() => addresses.made(*recv),
            Self::Call { func, args, .. } if addresses.deinit_receiver(&func.0) => {
                addresses.made(*args.first()?)
            }
            _ => None,
        }
    }

    /// The receiver operand of a call whose callee's receiver is `deinit`,
    /// upstream's `DeinitMem` operand: a `call.method`'s receiver, or the
    /// operand 0 of a `call` of a function `declarations` declares with a
    /// `deinit` receiver ([`crate::mir::passes_receiver`]).
    pub fn deinit_receiver_operand(
        &self,
        declarations: &crate::mir::MirDeclarations,
    ) -> Option<Reg> {
        match self {
            Self::MethodCall { recv, .. }
            | Self::CallParam {
                recv: Some(recv), ..
            } if self.deinit_receiver() => Some(*recv),
            Self::Call { func, args, .. } => declarations
                .function(&func.0)
                .filter(|declaration| {
                    crate::mir::passes_receiver(declaration)
                        && declaration.receiver_convention
                            == Some(mojito_ast::ast::ArgConvention::Deinit)
                })
                .and_then(|_| args.first().copied()),
            _ => None,
        }
    }

    /// The instruction that takes the value `place` holds into `dest`,
    /// ending the storage, as upstream moves an owned argument out of it: a
    /// forwarding use of a whole slot, or a `place.move` of a part.
    pub fn take_place(dest: Reg, place: MirPlace) -> Self {
        if place.proj.is_empty() && place.through.is_none() {
            Self::UseVar {
                dest,
                var: place.root,
                mode: UseMode::Forward,
                constructor: None,
            }
        } else {
            Self::MovePlace { dest, place }
        }
    }

    /// The receiver operand of a `call.method` or a `call.param`, `None`
    /// for an initializer's witness call and any other instruction.
    pub const fn method_receiver(&self) -> Option<Reg> {
        match self {
            Self::MethodCall { recv, .. } => Some(*recv),
            Self::CallParam { recv, .. } => *recv,
            _ => None,
        }
    }

    /// The method a `call.method` names and the symbol it selected, or a
    /// `call.param`'s requirement name and dispatch symbol; `None` for any
    /// other instruction.
    pub fn method_selection(&self) -> Option<(&str, Option<&SymbolRef>)> {
        match self {
            Self::MethodCall {
                method, resolved, ..
            } => Some((method, resolved.as_ref())),
            Self::CallParam { callee, .. } => Some((callee.method(), Some(&callee.requirement))),
            _ => None,
        }
    }

    /// Whether this instruction is call-shaped: a call, a method call, a
    /// witness call, or a subscript, the instructions that bind operands to
    /// a callee's parameters.
    pub const fn is_call_shaped(&self) -> bool {
        matches!(
            self,
            Self::Call { .. }
                | Self::CallIndirect { .. }
                | Self::MethodCall { .. }
                | Self::CallParam { .. }
                | Self::Index { .. }
                | Self::MultiIndex { .. }
                | Self::MultiSet { .. }
        )
    }

    /// Whether this is a `call.method` whose callee's receiver is
    /// `deinit`, upstream's `DeinitMem` convention, as the call records it
    /// (a `call`'s is its callee's: [`Self::deinit_receiver_operand`]).
    pub const fn deinit_receiver(&self) -> bool {
        matches!(
            self,
            Self::MethodCall {
                receiver_convention: Some(mojito_ast::ast::ArgConvention::Deinit),
                ..
            } | Self::CallParam {
                receiver_convention: Some(mojito_ast::ast::ArgConvention::Deinit),
                ..
            }
        )
    }

    /// The slot a `deinit`-receiver call consumes whole: its receiver place
    /// names a root, which ends there as a `consume.var` of it would.
    pub fn consumed_receiver_slot(
        &self,
        addresses: &crate::mir::OperandAddresses,
    ) -> Option<VarId> {
        self.consumed_receiver(addresses)
            .filter(|place| place.is_whole_root())
            .map(|place| place.root)
    }

    /// The checked error type a call instruction raises, if it raises.
    pub fn call_error(&self) -> Option<&Ty> {
        self.raise_edge().map(|raises| &raises.ty)
    }

    /// A raising instruction's error contract and raise edge: a call
    /// declared `raises`. A `raise` statement is a terminator,
    /// [`MirTerm::Raise`].
    pub fn raise_edge(&self) -> Option<&Raises> {
        match self {
            Self::Call { raises, .. }
            | Self::CallIndirect { raises, .. }
            | Self::MethodCall { raises, .. }
            | Self::CallParam { raises, .. }
            | Self::UnOp { raises, .. }
            | Self::BinOp { raises, .. } => raises.as_ref(),
            Self::Index { call, .. } | Self::MultiIndex { call, .. } => {
                call.as_ref().and_then(|call| call.raises.as_ref())
            }
            Self::MultiSet { call, .. } => call.raises.as_ref(),
            _ => None,
        }
    }

    /// [`Self::raise_edge`], mutably.
    pub fn raise_edge_mut(&mut self) -> Option<&mut Raises> {
        match self {
            Self::Call { raises, .. }
            | Self::CallIndirect { raises, .. }
            | Self::MethodCall { raises, .. }
            | Self::CallParam { raises, .. }
            | Self::UnOp { raises, .. }
            | Self::BinOp { raises, .. } => raises.as_mut(),
            Self::Index { call, .. } | Self::MultiIndex { call, .. } => {
                call.as_mut().and_then(|call| call.raises.as_mut())
            }
            Self::MultiSet { call, .. } => call.raises.as_mut(),
            _ => None,
        }
    }

    /// Whether the instruction has no effect but reading, so it can be
    /// erased once nothing reads its results: MLIR's
    /// `wouldOpBeTriviallyDead`, which upstream's `Canonicalizer` asks.
    ///
    /// As in MLIR, an instruction that does not declare itself free of
    /// effects has them, and a possible trap is none: a dead built-in
    /// division or remainder goes, as upstream's `pop.div` and `index.divs`
    /// do, and so does a dead `rebind`, as `kgen.rebind` does before any
    /// instance judges it. These stay:
    /// - a copy (`var.use` in copy mode, `value.copy`): it may run
    ///   `__copyinit__`, which only an instance decides; a `value.copy` that
    ///   is the identity is folded instead ([`Self::forwarded_operand`]);
    /// - a move, forward, or place move: each ends a slot, and a
    ///   `value.move` may run `__moveinit__`;
    /// - an operator but a built-in one ([`crate::mir::core::effects`]
    ///   over `reg_types`): a generic operand's becomes a dunder call per
    ///   instance;
    /// - a tuple or variant construction: it takes or copies owned
    ///   operands; a type construction
    ///   runs an initializer;
    /// - a place read through an index, variant, uninit-payload, or rebind
    ///   projection: each calls `__getitem__`, traps, or is an assertion the
    ///   elaborator judges per instance;
    /// - every call, store, drop, consume, ownership mark, loan or interior
    ///   marker, keep-alive, scope start, iterator step, `raise`, region op,
    ///   compile-time assertion, and unsupported instruction.
    pub fn would_be_trivially_dead<S: std::hash::BuildHasher>(
        &self,
        reg_types: &HashMap<u32, Ty, S>,
    ) -> bool {
        let reads_storage = |place: &MirPlace| {
            place
                .proj
                .iter()
                .all(|step| matches!(step, Proj::Field(_) | Proj::ConstIndex(_)))
        };
        match self {
            Self::Const { .. }
            | Self::MaterializeLiteral { .. }
            | Self::ScalarCast { .. }
            | Self::BuiltinCast { .. }
            | Self::PointerConvert { .. }
            | Self::PointerBitcast { .. }
            | Self::IsRunInComptimeInterpreter { .. }
            | Self::SourceLoc { .. }
            | Self::ParamListAddress { .. }
            | Self::GlobalConstant { .. }
            | Self::GetField { .. }
            | Self::ReadRef { .. }
            | Self::VariantIs { .. }
            | Self::VariantTag { .. }
            | Self::MakeSimd { .. }
            | Self::MakeStruct { .. }
            | Self::MakeArray { .. }
            | Self::MakeRefPack { .. }
            | Self::ConcatRefPack { .. }
            | Self::StructConcat { .. }
            | Self::LoadIndirect { .. }
            | Self::StructExtract { .. }
            | Self::ArrayRepeat { .. }
            | Self::ArrayGet { .. }
            | Self::ArrayReplace { .. }
            | Self::ArrayGep { .. }
            | Self::StackAllocation { .. }
            | Self::StructGep { .. }
            | Self::PopLoad { .. }
            | Self::VariantBitcast { .. }
            | Self::VariantDiscrGep { .. }
            | Self::SimdCast { .. }
            | Self::SimdBitcast { .. }
            | Self::SimdShuffle { .. }
            | Self::Select { .. }
            | Self::SimdSelect { .. }
            | Self::SimdReduce { .. }
            | Self::Pop { .. }
            | Self::Rebind { .. } => true,
            // An intrinsic declared without side effects computes its
            // result from its operands alone.
            Self::CallLlvmIntrinsic {
                has_side_effect, ..
            } => matches!(has_side_effect, Const::Value(CtValue::Bool(false))),
            // A closure is a struct of pointers to its captured places, as
            // upstream's trivially register-passable closure is.
            Self::MakeClosure { .. } => true,
            Self::UnOp { .. } | Self::BinOp { .. } => {
                crate::mir::core::effects(self, reg_types).free_of_effects()
            }
            Self::UseVar { mode, .. } => matches!(mode, UseMode::BorrowShared | UseMode::BorrowMut),
            Self::LoadPlace { place, .. } | Self::MakeRef { place, .. } => reads_storage(place),
            Self::EstablishLoans { .. }
            | Self::InvalidateInteriors { .. }
            | Self::CopyValue { .. }
            | Self::MoveValue { .. }
            | Self::WriteRef { .. }
            | Self::PopStore { .. }
            | Self::StackAllocLifetimeStart { .. }
            | Self::StackAllocLifetimeEnd { .. }
            | Self::KeepAlive { .. }
            | Self::MovePlace { .. }
            | Self::DefVar { .. }
            | Self::StoreToMem { .. }
            | Self::DeclareVar { .. }
            | Self::Call { .. }
            | Self::CallIndirect { .. }
            | Self::MethodCall { .. }
            | Self::CallParam { .. }
            | Self::PointerStorageTake { .. }
            | Self::PointerStorageDestroy { .. }
            | Self::Index { .. }
            | Self::SimdExtract { .. }
            | Self::SimdInsert { .. }
            | Self::MultiIndex { .. }
            | Self::MultiSet { .. }
            | Self::Store { .. }
            | Self::StoreRef { .. }
            | Self::MakeTuple { .. }
            | Self::MakeVariant { .. }
            | Self::VariantGet { .. }
            | Self::VariantTake { .. }
            | Self::VariantCopy { .. }
            | Self::Try { .. }
            | Self::If { .. }
            | Self::Loop { .. }
            | Self::ComptimeIf { .. }
            | Self::ComptimeFor { .. }
            | Self::ComptimeAssert { .. }
            | Self::Match { .. }
            | Self::Drop { .. }
            | Self::DropVar { .. }
            | Self::ConsumeVar { .. }
            | Self::MarkInitialized { .. }
            | Self::MarkDestroyed { .. }
            | Self::DropPlace { .. }
            | Self::Unsupported(_)
            | Self::Atomic { .. }
            | Self::ExternalCall { .. } => false,
        }
    }

    /// The operand this instruction's result always equals, when it folds to
    /// one: MLIR's `fold` returning an operand, after which upstream's
    /// `Canonicalizer` replaces the result's uses with it. `constant` gives
    /// an operand's folded constant.
    ///
    /// A `value.copy`, or a `value.move` naming no constructor, folds when
    /// its source and destination are typed alike by a type whose copy is
    /// the identity ([`MirDeclarations::copy_is_identity`]): a one-register
    /// value, or a register-passable trivial one, which upstream's parser
    /// loads into an SSA value its copies and moves are. A widening copy changes its readers'
    /// operand type, and a `rebind` is an assertion the elaborator judges
    /// per instance.
    ///
    /// Over SIMD values held alike, `pop.simd.reduce` of one lane is that
    /// lane, and `pop.cmp ne m, False` (or `eq m, True`) over `bool` lanes
    /// is `m`, as `arith.cmpi` folds over `i1`: the shape of upstream's
    /// `__bool__` of a comparison's mask.
    ///
    /// A `pop.select` of two equal cases, or on a constant condition, is
    /// the case it picks, as `arith.select` folds, when the case is held as
    /// the result is ([`mojito_types::types::held_alike`]).
    ///
    /// A `pointer.convert` to its operand's own type
    /// ([`identity_conversion`]) is its operand, as MLIR folds a cast to
    /// its operand's type, and so are a `simd.cast` to it and a
    /// `simd.make` splatting one value of it, as `pop.cast` and
    /// `pop.simd.splat` fold. An integer `binary add` with a zero operand,
    /// or `binary sub` of zero, is the other operand, as `pop.add` and
    /// `pop.sub` fold.
    pub fn forwarded_operand(
        &self,
        constant: &dyn Fn(Reg) -> Option<Const>,
        reg_types: &HashMap<u32, Ty>,
        declarations: &MirDeclarations,
    ) -> Option<Reg> {
        let held = |reg: &Reg| reg_types.get(&reg.0).map(mojito_types::types::storage_ty);
        let held_alike = |dest: &Reg, operand: &Reg| {
            reg_types
                .get(&dest.0)
                .zip(reg_types.get(&operand.0))
                .is_some_and(|(dest, operand)| mojito_types::types::held_alike(dest, operand))
        };
        match self {
            Self::CopyValue { dest, value, .. }
            | Self::MoveValue {
                dest,
                value,
                constructor: None,
            } => {
                let source = reg_types.get(&value.0)?;
                (reg_types.get(&dest.0) == Some(source) && declarations.copy_is_identity(source))
                    .then_some(*value)
            }
            Self::PointerConvert { dest, value }
                if identity_conversion(*dest, *value, reg_types) =>
            {
                Some(*value)
            }
            // A `!lit.ref` converted from a reference to its element type (a
            // `Pointer` or another `!lit.ref`) is that reference, as
            // upstream's lowering makes them one pointer.
            Self::PointerConvert { dest, value } => {
                let address_element = |reg: &Reg| match reg_types.get(&reg.0)?.kind() {
                    TyKind::Ref(mojito_types::origin::RefTy {
                        referent: element, ..
                    }) => Some(mojito_types::types::erase_origins(element)),
                    pointer => pointer
                        .pointer_layout()
                        .map(|(element, _)| element)
                        .map(mojito_types::types::erase_origins),
                };
                (matches!(
                    reg_types.get(&dest.0).map(Ty::kind),
                    Some(TyKind::Ref { .. })
                ) && address_element(dest).is_some()
                    && address_element(dest) == address_element(value))
                .then_some(*value)
            }
            Self::SimdReduce { dest, value, .. }
                if held_alike(dest, value)
                    && held(value).is_some_and(|ty| {
                        matches!(
                            mojito_types::types::kgen_simd_slots(ty.kind()),
                            Some((
                                mojito_types::types::SimdDtype::Known(_),
                                mojito_types::types::SimdWidth::Known(1)
                            ))
                        )
                    }) =>
            {
                Some(*value)
            }
            Self::Select {
                dest,
                condition,
                on_true,
                on_false,
            } => {
                let case = if on_true == on_false {
                    *on_true
                } else {
                    match constant(*condition)? {
                        Const::Bool(true) => *on_true,
                        Const::Bool(false) => *on_false,
                        Const::Value(CtValue::Simd {
                            dtype: Dtype::Bool,
                            lanes,
                        }) => match lanes.as_slice() {
                            [mojito_types::ct::CtLane::Bool(true)] => *on_true,
                            [mojito_types::ct::CtLane::Bool(false)] => *on_false,
                            _ => return None,
                        },
                        _ => return None,
                    }
                };
                held_alike(dest, &case).then_some(case)
            }
            Self::BinOp {
                op: op @ (InfixOp::Eq | InfixOp::Ne),
                dest,
                a,
                b,
                resolved: None,
                raises: None,
                ..
            } if held_alike(dest, a) => {
                let identity = *op == InfixOp::Eq;
                let width = match mojito_types::types::kgen_simd_slots(reg_types.get(&b.0)?.kind())?
                {
                    (
                        mojito_types::types::SimdDtype::Known(Dtype::Bool),
                        mojito_types::types::SimdWidth::Known(width),
                    ) => usize::try_from(width).ok()?,
                    _ => return None,
                };
                match constant(*b)? {
                    Const::Value(CtValue::Simd {
                        dtype: Dtype::Bool,
                        lanes,
                    }) if lanes.len() == width
                        && lanes
                            .iter()
                            .all(|lane| *lane == mojito_types::ct::CtLane::Bool(identity)) =>
                    {
                        Some(*a)
                    }
                    _ => None,
                }
            }
            // A lane conversion to its operand's own type, and a splat of a
            // value already of the result's type, is that value, as
            // upstream's `pop.cast` and `pop.simd.splat` fold.
            Self::SimdCast { dest, value, .. }
                if reg_types
                    .get(&dest.0)
                    .is_some_and(|ty| reg_types.get(&value.0) == Some(ty)) =>
            {
                Some(*value)
            }
            Self::MakeSimd { dest, elems, .. }
                if let [element] = elems.as_slice()
                    && reg_types
                        .get(&dest.0)
                        .is_some_and(|ty| reg_types.get(&element.0) == Some(ty)) =>
            {
                Some(*element)
            }
            // An integer sum with zero, or difference from it, is the other
            // operand, as upstream's `pop.add` and `pop.sub` fold.
            Self::BinOp {
                op: op @ (InfixOp::Add | InfixOp::Sub),
                dest,
                a,
                b,
                resolved: None,
                raises: None,
                ..
            } => {
                let zero = |reg: &Reg| constant(*reg).is_some_and(|k| integer_zero(&k));
                let kept = if zero(b) {
                    *a
                } else if *op == InfixOp::Add && zero(a) {
                    *b
                } else {
                    return None;
                };
                held_alike(dest, &kept).then_some(kept)
            }
            _ => None,
        }
    }

    /// The constant this instruction's one result always equals when its
    /// operands hold the constants `constant` gives: MLIR's `fold` returning
    /// an attribute, which upstream's `SCCP` asks.
    ///
    /// Only a built-in operator, a literal materialization to `Int`, `UInt`,
    /// `Float64`, or a one-lane SIMD type, a `simd.make` with one element
    /// (upstream's `pop.simd.splat`) or one element per lane, each a lane
    /// scalar of its dtype, a built-in scalar conversion
    /// ([`Self::ScalarCast`], upstream's inlined `pop.cast`), a `SIMD`'s
    /// `struct.create` from its storage and `field.get` of it (upstream's
    /// `kgen.struct` folds), a constant `Bool`'s `_mlir_value`, its one
    /// `bool` lane, and a forwarded copy fold, and only over values
    /// whose constant kind is the one their register's type names. A
    /// materialization folds to the lane the VM materializes (`CtValue::materialize_as`), a `UInt` or SIMD one to a
    /// `Const::Value`.
    /// A `binary`, `unary`, `simd.cast`, or `simd.make` over constant lanes
    /// folds by the evaluator the core table names for it, which the VM
    /// runs too ([`mojito_types::mlir::binary_lane`],
    /// [`mojito_types::mlir::unary_lane`], [`mojito_types::mlir::cast_lane`],
    /// [`mojito_types::mlir::splat_lane`]), so where the evaluator computes
    /// no lane (a zero integer divisor, an operator the lanes do not take,
    /// an element of another dtype) nothing folds and the run-time
    /// operation stays. An operator over two
    /// numeric literals is the literal parameter expression it stands for
    /// (`#pop<int_literal_bin>`), which the parameter folder computes. A
    /// scalar conversion folds by the VM's own rule
    /// (`CtValue::folded_conversion`), but for a float converted to `Int` or
    /// `UInt` out of range or not finite.
    pub fn folded_constant(
        &self,
        constant: impl Fn(Reg) -> Option<Const>,
        reg_types: &HashMap<u32, Ty>,
        declarations: &MirDeclarations,
    ) -> Option<Const> {
        use mojito_types::param_expr::ParamOp;
        use mojito_types::param_expr::fold::{
            fold_infix, fold_invert, fold_literal_convert, fold_neg,
        };
        let operand = |reg: Reg| const_ct_value(&constant(reg)?, reg_types.get(&reg.0)?);
        let (dest, value) = match self {
            Self::BinOp {
                op,
                dest,
                a,
                b,
                resolved: None,
                raises: None,
                ..
            } if a == b
                && let Some(value) =
                    self_comparison(*op, reg_types.get(&a.0)?, reg_types.get(&dest.0)?) =>
            {
                (dest, value)
            }
            Self::BinOp {
                op,
                dest,
                a,
                b,
                resolved: None,
                raises: None,
                ..
            } => {
                let (left, right) = (operand(*a)?, operand(*b)?);
                let value = if is_numeric_literal(&left) && is_numeric_literal(&right) {
                    fold_infix(*op, &left, &right).ok()?
                } else {
                    binary_constant(*op, &left, &right)?
                };
                (dest, value)
            }
            Self::UnOp {
                op,
                dest,
                a,
                raises: None,
            } => {
                let value = operand(*a)?;
                let folded = match op {
                    _ if !is_numeric_literal(&value) => unary_constant(*op, &value)?,
                    PrefixOp::Neg => fold_neg(&value).ok()?,
                    PrefixOp::Invert => fold_invert(&value).ok()?,
                    PrefixOp::Pos => value,
                    PrefixOp::Not => return None,
                };
                (dest, folded)
            }
            Self::MaterializeLiteral {
                dest,
                value,
                target,
            } => {
                let literal = operand(*value)?;
                if let Some((_, width)) = mojito_types::types::simd_shape(
                    mojito_types::types::storage_simd(target)?.kind(),
                ) && width > 1
                {
                    // Upstream's `#pop.int_literal_convert` at a vector
                    // storage: the converted lane at every lane, a `bool`
                    // lane whether the literal is nonzero.
                    let (op, literal) = match literal {
                        CtValue::IntLiteral(value) => {
                            (ParamOp::IntLiteralConvert, CtValue::PopIntLiteral(value))
                        }
                        CtValue::FloatLiteral(value) => (
                            ParamOp::FloatLiteralConvert,
                            CtValue::PopFloatLiteral(value),
                        ),
                        _ => return None,
                    };
                    let folded = fold_literal_convert(op, target, &literal).ok()?;
                    return ct_const(folded, reg_types.get(&dest.0)?);
                }
                let target = &mojito_types::types::storage_simd(target)?;
                let materializes = target.is_int()
                    || target.is_uint()
                    || target.is_float64()
                    || mojito_types::types::scalar_simd_dtype(target.kind()).is_some();
                if !materializes
                    || !matches!(literal, CtValue::IntLiteral(_) | CtValue::FloatLiteral(_))
                {
                    return None;
                }
                let materialized = literal.materialize_as(target)?;
                (dest, materialized)
            }
            Self::MakeSimd {
                dest,
                dtype: mojito_types::types::SimdDtype::Known(dtype),
                width: mojito_types::types::SimdWidth::Known(width),
                elems,
            } => {
                let width = usize::try_from(*width).ok().filter(|width| *width > 0)?;
                if elems.len() != 1 && elems.len() != width {
                    return None;
                }
                let lanes = elems
                    .iter()
                    .map(|element| {
                        let (element_dtype, _) = mojito_types::types::lane_scalar_slots(
                            reg_types.get(&element.0)?.kind(),
                        )?;
                        let (_, lanes) = constant_lanes(&operand(*element)?)?;
                        let [lane] = lanes.as_slice() else {
                            return None;
                        };
                        mojito_types::mlir::splat_lane(element_dtype.known()?, *dtype, lane.lane())
                            .ok()
                            .map(mojito_types::ct::CtLane::of_lane)
                    })
                    .collect::<Option<Vec<_>>>()?;
                let lanes = match lanes.as_slice() {
                    [lane] => vec![lane.clone(); width],
                    _ => lanes,
                };
                (
                    dest,
                    CtValue::Simd {
                        dtype: *dtype,
                        lanes,
                    },
                )
            }
            Self::CopyValue { dest, .. } => (
                dest,
                operand(self.forwarded_operand(&constant, reg_types, declarations)?)?,
            ),
            Self::ScalarCast {
                dest,
                value,
                target,
            } => (dest, operand(*value)?.folded_conversion(*target)?),
            // A numeric literal's value is its type's attribute, so its
            // construction (`return {}` in a builtin literal dunder, once
            // inlined) is that constant.
            Self::MakeStruct { dest, fields } if fields.is_empty() => {
                let ty = reg_types.get(&dest.0)?;
                let value = ty
                    .int_literal_value()
                    .map(|value| CtValue::IntLiteral(value.clone()))
                    .or_else(|| {
                        ty.float_literal_value()
                            .map(|value| CtValue::FloatLiteral(value.clone()))
                    })?;
                (dest, value)
            }
            // A `SIMD` created from a constant storage is that constant
            // (upstream's `StructCreateOp::fold`), and a constant `SIMD`'s
            // storage is its value at the storage type
            // (`StructExtractOp::fold`).
            Self::MakeStruct { dest, fields } if reg_types.get(&dest.0)?.is_simd() => {
                match fields.as_slice() {
                    [storage] => (dest, operand(*storage)?),
                    _ => return None,
                }
            }
            Self::GetField { dest, base, field }
                if field == mojito_types::ct::MLIR_VALUE_FIELD
                    && reg_types.get(&base.0)?.is_simd() =>
            {
                (dest, operand(*base)?)
            }
            // A constant `Bool`'s storage is its one `bool` lane.
            Self::GetField { dest, base, field }
                if field == mojito_types::ct::MLIR_VALUE_FIELD
                    && reg_types.get(&base.0)?.is_bool() =>
            {
                let CtValue::Bool(value) = operand(*base)? else {
                    return None;
                };
                (
                    dest,
                    CtValue::Simd {
                        dtype: Dtype::Bool,
                        lanes: vec![mojito_types::ct::CtLane::Bool(value)],
                    },
                )
            }
            // A field of a constant struct is that field's constant
            // (upstream's `StructExtractOp::fold`), an element of a
            // constant array at a closed index that element's
            // (`ArrayGetOp::fold`), and a struct or array created from
            // constants the struct or array constant (`StructCreateOp::fold`,
            // `ArrayCreateOp::fold`), each of a value whose copy and
            // destruction run no code.
            Self::MakeStruct { dest, fields }
                if let Some((name, _)) = reg_types.get(&dest.0)?.kind().as_non_simd_struct()
                    && !reg_types.get(&dest.0)?.is_bool()
                    && bits_value(reg_types.get(&dest.0)?, declarations) =>
            {
                let names = declarations.field_types(reg_types.get(&dest.0)?)?;
                if names.len() != fields.len() {
                    return None;
                }
                let fields = names
                    .iter()
                    .zip(fields)
                    .map(|((field, _), reg)| Some((field.clone(), operand(*reg)?)))
                    .collect::<Option<Vec<_>>>()?;
                (
                    dest,
                    CtValue::Struct {
                        name: name.clone(),
                        fields,
                    },
                )
            }
            Self::GetField { dest, base, field }
                if bits_value(reg_types.get(&dest.0)?, declarations) =>
            {
                let CtValue::Struct { fields, .. } = operand(*base)? else {
                    return None;
                };
                let (_, value) = fields.into_iter().find(|(name, _)| name == field)?;
                (dest, value)
            }
            Self::ArrayGet { dest, array, index }
                if bits_value(reg_types.get(&dest.0)?, declarations) =>
            {
                let CtValue::PopArray { elements, .. } = operand(*array)? else {
                    return None;
                };
                let index = usize::try_from(index.index_attribute()?).ok()?;
                (dest, elements.into_iter().nth(index)?)
            }
            Self::MakeArray { dest, elems } => {
                let TyKind::PopArray { element, .. } = reg_types.get(&dest.0)?.kind() else {
                    return None;
                };
                if !bits_value(element, declarations) {
                    return None;
                }
                let elements = elems
                    .iter()
                    .map(|elem| operand(*elem))
                    .collect::<Option<Vec<_>>>()?;
                (
                    dest,
                    CtValue::PopArray {
                        element: element.clone(),
                        elements,
                    },
                )
            }
            // A host integer cast into one integer lane wraps, as
            // `MakeSimd` builds it (`Int64(n)` through `SIMD`'s cast
            // initializer over a folded `n`).
            Self::SimdCast {
                dest,
                value,
                dtype: mojito_types::types::SimdDtype::Known(dtype),
                width: mojito_types::types::SimdWidth::Known(1),
                fastmath: _,
            } if dtype.is_integral() => {
                let value = operand(*value)?;
                if !matches!(value, CtValue::Int(_) | CtValue::UInt(_)) {
                    return None;
                }
                let (source, lane) = mojito_types::ct::CtLane::of_scalar(&value)?;
                let lane = mojito_types::mlir::cast_lane(source, *dtype, lane.lane());
                (
                    dest,
                    CtValue::Simd {
                        dtype: *dtype,
                        lanes: vec![mojito_types::ct::CtLane::of_lane(lane)],
                    },
                )
            }
            _ => return None,
        };
        ct_const(value, reg_types.get(&dest.0)?)
    }
}

/// The bound a call through an archetype receiver was selected by.
///
/// It is recorded where it differs from what the receiver's type spells: a
/// call's record of upstream's downcast receiver (see
/// [`mojito_checked::checked::CheckedCallContract::refined_bound`]), which
/// [`crate::mir::register_ends::Callee::resolve`] finds the requirement
/// through.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MirRefinedBound {
    pub traits: Vec<String>,
}

impl MirRefinedBound {
    /// The boxed record of a checked contract's `refined_bound`.
    pub fn boxed(traits: Vec<String>) -> Box<Self> {
        Box::new(Self { traits })
    }
}

/// The callee of a [`MirInstr::CallParam`]: upstream's
/// `#kgen.get_witness<T, @Trait, "name">`, the entry `requirement` of the
/// table recording `ty`'s conformance to `trait_name`.
///
/// `ty` is the receiver's type through any reference, a type parameter, an
/// associated projection, or a pack element while the call is generic;
/// `trait_name` is the trait that declares the requirement, the bound the
/// call was selected through or a trait it refines; and `requirement` is
/// the requirement's dispatch symbol (`__trait_dispatch.name$ov$…`), which
/// names it among the trait's overloads as upstream's witness name does.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MirWitness {
    pub ty: Ty,
    pub trait_name: String,
    pub requirement: SymbolRef,
}

impl MirWitness {
    /// The requirement's source name ([`requirement_method`]).
    pub fn method(&self) -> &str {
        requirement_method(&self.requirement)
    }
}

/// The source name of the requirement the dispatch symbol `requirement`
/// names: its method part without the overload suffix.
pub fn requirement_method(requirement: &str) -> &str {
    mojito_symbol::symbol::split_method_symbol(requirement)
        .map_or(requirement, |(_, method)| method)
        .split(mojito_symbol::symbol::OV_SEP)
        .next()
        .unwrap_or_default()
}

/// The adaptation a [`MirInstr::MethodCall`] applies to its concrete result.
///
/// `kind` is the checked adaptation and `constructor` the `__copyinit__` the
/// copy it performs runs, as on [`MirInstr::CopyValue`]: none while the
/// result's type records no such member.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MirResultAdapter {
    pub kind: mojito_checked::checked::CheckedResultAdapter,
    pub constructor: Option<SymbolRef>,
}

impl MirResultAdapter {
    /// The adapter the checked contract `kind` selects, its constructor not
    /// yet named.
    pub fn new(kind: mojito_checked::checked::CheckedResultAdapter) -> Box<Self> {
        Box::new(Self {
            kind,
            constructor: None,
        })
    }
}

/// One captured place of a [`MirInstr::MakeClosure`]: a reference to it,
/// which the lifted body takes as a leading reference parameter.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MirClosureCapture {
    pub place: MirPlace,
}

/// A static access to owner storage performed by a callable environment while
/// executing a call. Origin paths deliberately retain abstract indices; the VM
/// never interprets this metadata.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MirCaptureAccess {
    pub root: VarId,
    pub path: Vec<mojito_types::origin::OriginSeg>,
    pub access: mojito_types::origin::CaptureAccess,
}

/// How a region's one block hands off control: a return, the end of a
/// `try` part, or one of upstream's `hlcf` region terminators. Values are
/// registers.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub enum MirTerm {
    Return(Option<Reg>),
    /// `lit.try.yield`: a `try` part completed (see
    /// [`hir::Terminator::TryYield`]), so the `try` goes on to its `else`
    /// or completes, its values defining the `else`'s arguments or the
    /// op's results. Never appears in a function body's blocks.
    TryYield(Vec<Reg>),
    /// `hlcf.yield`: end an [`MirInstr::If`] arm, its values defining the
    /// op's results.
    Yield(Vec<Reg>),
    /// `hlcf.if.elifcond.yield`: end an elif condition region with the
    /// `Bool` that selects its arm. `values` define the arguments of the
    /// region it enters: the elif's `then`, or the next elif's condition
    /// (the `orelse` after the last elif).
    ElifCond {
        cond: Reg,
        values: Vec<Reg>,
    },
    /// `hlcf.break`: leave the nearest enclosing [`MirInstr::Loop`], or
    /// the nearest one carrying `label`, its `values` defining that loop's
    /// results.
    Break {
        label: Option<LoopLabel>,
        values: Vec<Reg>,
    },
    /// `hlcf.continue`: start the next iteration of the loop
    /// [`MirTerm::Break`] would leave, its `values` defining that loop's
    /// arguments.
    Continue {
        label: Option<LoopLabel>,
        values: Vec<Reg>,
    },
    /// `hlcf.comptime.yield`: end a [`MirInstr::ComptimeIf`] arm, its
    /// values defining the op's results.
    ComptimeYield(Vec<Reg>),
    /// `hlcf.comptime.for.break`: leave the nearest enclosing
    /// [`MirInstr::ComptimeFor`], its values defining the op's results.
    ComptimeBreak(Vec<Reg>),
    /// `hlcf.comptime.for.continue`: end this iteration of the nearest
    /// enclosing [`MirInstr::ComptimeFor`], its values defining the body's
    /// arguments for the next.
    ComptimeContinue(Vec<Reg>),
    /// `hlcf.match.next`: the nearest enclosing [`MirInstr::Match`] case
    /// did not match; try the next case, or the op's `orelse` after the
    /// last, its values defining that region's arguments.
    MatchNext(Vec<Reg>),
    /// `hlcf.match.complete`: the nearest enclosing [`MirInstr::Match`]
    /// case ran; leave the op, its values defining the op's results.
    MatchComplete(Vec<Reg>),
    /// `lit.try.raise`, as `LowerSemanticCF`'s `emitRaise` lowers a raise
    /// inside a `try` body: enter handler `handler` (`$handlerIndex`) of
    /// the nearest enclosing [`MirInstr::Try`] carrying `label`, whose body
    /// holds the raise, leaving every region in between. The error is
    /// already in that handler's `error` slot, which the raise initialized
    /// first; `values` define the handler's arguments, as
    /// `lit.try.raise`'s operands do. A `raise` statement and a raising
    /// instruction's error region both end in one inside a `try` body.
    TryRaise {
        label: TryLabel,
        handler: u32,
        values: Vec<Reg>,
    },
    /// `lit.error_return`, as `emitRaise` lowers a raise outside every
    /// `try` body: leave the function raising the error its error slot
    /// ([`MirFunction::error_slot`]) holds, which the raise initialized
    /// first. A `raise` statement and a raising instruction's error region
    /// both end in one outside every `try` body.
    ErrorReturn,
    /// `hlcf.unreachable`: control never reaches here.
    #[default]
    Unreachable,
}

/// One `elif` arm of a [`MirInstr::If`]: the region computing its
/// condition, ended by [`MirTerm::ElifCond`], and the arm it selects.
///
/// `cond_args` are the condition region's arguments, which the previous
/// elif's [`MirTerm::ElifCond`] defines (the first elif's are empty), and
/// `then_args` the arm's, which this elif's defines.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MirElif {
    pub cond_args: Vec<Reg>,
    pub cond: MirBlock,
    pub then_args: Vec<Reg>,
    pub then: MirBlock,
}

/// One case region of a [`MirInstr::Match`].
///
/// `args` are the region's arguments, which every [`MirTerm::MatchNext`]
/// leaving the previous case defines (the first case's are empty).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MirCase {
    pub args: Vec<Reg>,
    pub body: MirBlock,
}

/// One `except` region of a [`MirInstr::Try`], an element of `lit.try`'s
/// `exceptRegions`.
///
/// `error` is the slot the raises entering it initialize and its region
/// reads: the `__try_error__` declaration upstream's
/// `finalizeErrorSlotsForHandler` makes for it (the `except` binding's
/// own, when the clause binds one). `args` are the region's arguments,
/// which every [`MirTerm::TryRaise`] entering it defines.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MirHandler {
    pub error: Option<ErrorSlot>,
    pub args: Vec<Reg>,
    pub block: MirBlock,
}

impl MirHandler {
    /// The except region upstream's `parseTryStmt` gives a `try`/`finally`
    /// nothing raises to: one holding only `UnreachableOp`, since
    /// `lit.try` holds at least one.
    pub fn unreachable(error: Option<ErrorSlot>) -> Self {
        Self {
            error,
            args: Vec::new(),
            block: MirBlock::default(),
        }
    }

    /// Whether this is the [`MirHandler::unreachable`] stub: no arguments
    /// and one empty block ending in `unreachable`.
    pub const fn is_unreachable(&self) -> bool {
        self.args.is_empty()
            && self.block.instrs.is_empty()
            && matches!(self.block.term, MirTerm::Unreachable)
    }
}

/// The label of a [`MirInstr::Loop`]: upstream's string attribute, spelled
/// as a number. Labels need not be unique; a labelled `break`/`continue`
/// targets the nearest enclosing loop carrying it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct LoopLabel(pub u32);

impl LoopLabel {
    /// Upstream's `inlined_cf_scope`: the label of the loop
    /// `inline-parametric` wraps every inlined body in, whose returns
    /// become breaks of it. No source loop carries it, so such a break
    /// leaves every loop of the callee's own; wrappers nested by inlining
    /// share it, as upstream's do, each break leaving the nearest.
    pub const INLINED_CF_SCOPE: Self = Self(u32::MAX);

    /// Upstream's `param_for_outer`: the label of the loop the elaborator
    /// makes of an unrolled `comptime for`, whose `comptime.for.break`s
    /// become breaks of it; the loop of each iteration inside it is
    /// unlabelled, and each `comptime.for.continue` breaks that one. No
    /// source loop carries it, and the loops of nested `comptime for`s share
    /// it, each break leaving the nearest.
    pub const PARAM_FOR_OUTER: Self = Self(u32::MAX - 1);
}

/// The label of a [`MirInstr::Try`]: `LowerSemanticCF`'s `try<N>`, spelled
/// as a number. A [`MirTerm::TryRaise`] carrying it raises to the nearest
/// enclosing `try` carrying it whose body holds the raise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TryLabel(pub u32);

/// A region's one block, upstream's `SizedRegion<1>`: a function body and
/// every region of a region op hold exactly one.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct MirBlock {
    pub instrs: Vec<MirOp>,
    pub term: MirTerm,
}

impl MirBlock {
    /// The block's instructions, without their locations.
    pub fn instructions(&self) -> Vec<&MirInstr> {
        self.instrs.iter().map(|op| &op.instr).collect()
    }

    /// Replace the ops of `range` with `instrs`, each at the location of
    /// the op at `anchor`, as an MLIR rewrite gives the ops it builds for
    /// an op that op's location.
    pub fn splice_for(
        &mut self,
        range: impl std::ops::RangeBounds<usize>,
        anchor: usize,
        instrs: impl IntoIterator<Item = MirInstr>,
    ) {
        let loc = self.instrs.get(anchor).and_then(|op| op.loc.clone());
        let ops: Vec<MirOp> = instrs
            .into_iter()
            .map(|instr| MirOp::located(instr, loc.as_ref()))
            .collect();
        self.instrs.splice(range, ops);
    }
}

/// An operation of a block: its instruction and its location, as every
/// MLIR op carries a `Location`.
///
/// The location is the source span the op lowered from, absent when the
/// op stands for no source construct. A rewrite that replaces an op gives
/// the ops it builds the replaced op's location, as an MLIR rewrite
/// pattern does ([`Self::replacing`]). It dereferences to its instruction,
/// and it encodes and debug-prints as its instruction, as MLIR prints an op
/// without its location unless asked.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct MirOp {
    pub instr: MirInstr,
    /// Not encoded, as [`MirFunction::spans`]: a package writes its
    /// bodies' locations against its own file table.
    #[serde(skip)]
    pub loc: Option<MirLoc>,
}

impl std::fmt::Debug for MirOp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.instr.fmt(formatter)
    }
}

impl MirOp {
    /// `instr` at `loc`.
    pub const fn new(instr: MirInstr, loc: Option<MirLoc>) -> Self {
        Self { instr, loc }
    }

    /// `instr` at `loc`, and every op its regions hold without a location
    /// at `loc` too: an op a builder makes, with the ops it nests.
    pub fn located(mut instr: MirInstr, loc: Option<&MirLoc>) -> Self {
        /// Locate every op of `block` without a location, at any depth, at
        /// its nearest located enclosing op's location, or at `loc`.
        fn locate_unlocated(block: &mut MirBlock, loc: &MirLoc) {
            for op in &mut block.instrs {
                let loc = op.loc.get_or_insert_with(|| loc.clone()).clone();
                for region in instruction_regions_mut(&mut op.instr) {
                    locate_unlocated(region, &loc);
                }
            }
        }
        if let Some(loc) = loc {
            for region in instruction_regions_mut(&mut instr) {
                locate_unlocated(region, loc);
            }
        }
        Self::new(instr, loc.cloned())
    }

    /// `instrs`, each at this op's location: the ops a rewrite builds in
    /// place of this one.
    pub fn replacing(
        &self,
        instrs: impl IntoIterator<Item = MirInstr>,
    ) -> impl Iterator<Item = Self> {
        let loc = self.loc.clone();
        instrs
            .into_iter()
            .map(move |instr| Self::located(instr, loc.as_ref()))
    }

    /// The op holding `instr` at this op's location.
    #[must_use]
    pub fn with(&self, instr: MirInstr) -> Self {
        Self::located(instr, self.loc.as_ref())
    }
}

impl std::ops::Deref for MirOp {
    type Target = MirInstr;
    fn deref(&self) -> &MirInstr {
        &self.instr
    }
}

impl std::ops::DerefMut for MirOp {
    fn deref_mut(&mut self) -> &mut MirInstr {
        &mut self.instr
    }
}

/// An op's location, as MLIR's: the source span it lowered from, inside
/// the frames of the calls its code was inlined at, as MLIR's
/// `callsite(callee at caller)` location nests.
///
/// A lowered op's location is a span alone. Inlining a plain
/// `@always_inline` or automatically inlined callee stacks the call onto
/// the location of every op it brings ([`Self::inlined`]), so the op keeps
/// its own line inside the callee's frame, as upstream's inliner keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MirLoc {
    /// The op's own span, in the innermost frame's callee.
    pub span: SourceSpan,
    /// The call the innermost frame's code was inlined at, absent for code
    /// that was never inlined.
    pub inlined_at: Option<std::sync::Arc<InlinedAt>>,
}

impl MirLoc {
    /// This location's code inlined into a caller at `call`, from the
    /// function named `callee`: the call stacks onto the outermost frame,
    /// as MLIR's inliner stacks a call site onto the locations it inlines.
    #[must_use]
    pub fn inlined(&self, callee: &str, call: &Self) -> Self {
        let inlined_at = match &self.inlined_at {
            None => InlinedAt {
                callee: callee.to_string(),
                call: call.clone(),
            },
            Some(frame) => InlinedAt {
                callee: frame.callee.clone(),
                call: frame.call.inlined(callee, call),
            },
        };
        Self {
            span: self.span.clone(),
            inlined_at: Some(std::sync::Arc::new(inlined_at)),
        }
    }

    /// The span of the outermost frame: where the code sits in the
    /// function that holds the op, the call it was inlined at when it was.
    pub fn outermost(&self) -> &SourceSpan {
        self.inlined_at
            .as_ref()
            .map_or(&self.span, |frame| frame.call.outermost())
    }

    /// Every frame's span, innermost first: the op's own, then each call
    /// it was inlined at.
    pub fn spans(&self) -> impl Iterator<Item = &SourceSpan> {
        std::iter::successors(Some(self), |loc| {
            loc.inlined_at.as_ref().map(|frame| &frame.call)
        })
        .map(|loc| &loc.span)
    }
}

impl From<SourceSpan> for MirLoc {
    fn from(span: SourceSpan) -> Self {
        Self {
            span,
            inlined_at: None,
        }
    }
}

/// The call a frame's code was inlined at: the function whose code holds
/// the inner span, which names the frame's scope, and the call's own
/// location.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InlinedAt {
    /// The inlined function's MIR symbol.
    pub callee: String,
    /// The call's location, itself chained when the call was inlined too.
    pub call: MirLoc,
}

/// The ops of a block a rewrite rebuilds, as upstream's `OpBuilder`
/// builds them: each instruction it builds takes the location set last
/// ([`Self::at`]), that of the op being rewritten.
#[derive(Debug, Default)]
pub struct OpBuilder {
    ops: Vec<MirOp>,
    loc: Option<MirLoc>,
}

impl OpBuilder {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            ops: Vec::with_capacity(capacity),
            loc: None,
        }
    }

    /// Build the next instructions at `op`'s location.
    pub fn at(&mut self, op: &MirOp) {
        self.loc.clone_from(&op.loc);
    }

    /// Build the next instructions at `loc`.
    pub fn at_loc(&mut self, loc: Option<MirLoc>) {
        self.loc = loc;
    }

    /// Append `instr` at the builder's location.
    pub fn push(&mut self, instr: MirInstr) {
        self.ops.push(MirOp::located(instr, self.loc.as_ref()));
    }

    /// Append `op`, kept at its own location.
    pub fn push_op(&mut self, op: MirOp) {
        self.ops.push(op);
    }

    /// Insert `instr` at `index`, at the builder's location.
    pub fn insert(&mut self, index: usize, instr: MirInstr) {
        self.ops
            .insert(index, MirOp::located(instr, self.loc.as_ref()));
    }

    /// The ops built so far.
    pub fn ops(&self) -> &[MirOp] {
        &self.ops
    }

    /// The ops built.
    pub fn finish(self) -> Vec<MirOp> {
        self.ops
    }
}

/// The ops built so far, which a rewrite may search and edit in place.
impl std::ops::Deref for OpBuilder {
    type Target = Vec<MirOp>;

    fn deref(&self) -> &Vec<MirOp> {
        &self.ops
    }
}

impl std::ops::DerefMut for OpBuilder {
    fn deref_mut(&mut self) -> &mut Vec<MirOp> {
        &mut self.ops
    }
}

impl Extend<MirInstr> for OpBuilder {
    fn extend<T: IntoIterator<Item = MirInstr>>(&mut self, instrs: T) {
        for instr in instrs {
            self.push(instr);
        }
    }
}

/// `instrs` as ops without a location, for a region a builder nests in
/// an op it then locates ([`MirOp::located`]).
pub fn unlocated(instrs: impl IntoIterator<Item = MirInstr>) -> Vec<MirOp> {
    instrs.into_iter().map(MirOp::from).collect()
}

impl From<MirInstr> for MirOp {
    fn from(instr: MirInstr) -> Self {
        Self { instr, loc: None }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct MirFunction {
    pub body: MirBlock,
    pub n_regs: u32,
    /// Number of variable slots (the interner size). A frame allocates this many
    /// var cells; `UseVar`/`DefVar` index into them.
    pub n_vars: usize,
    /// The name of each variable slot (`var_names[id]` is `VarId` `id`'s source
    /// name; synthetic `$…` names for compiler temporaries). For diagnostics — the
    /// ownership analysis names the offending variable.
    pub var_names: Vec<String>,
    /// Number of leading vars that are parameters (`vars[0..n_params]`), bound from
    /// the call's arguments in declaration order — the VM call ABI.
    pub n_params: usize,
    /// Once `lower-memory` has lowered the slots, the register each
    /// parameter binds on entry, in declaration order: a by-address
    /// parameter's (`mut`, `ref`, a memory-only `read`, an initializer's
    /// `out self`) is a `!kgen.pointer` to the storage the call binds; any
    /// other's holds the operand's value. Empty before the lowering, when
    /// the parameters are the leading slots.
    #[serde(default)]
    pub entry_regs: Vec<Reg>,
    /// The checker-resolved type of each parameter (same order/length as the
    /// params), used when binding arguments. Empty for `__toplevel__`.
    pub param_types: Vec<Ty>,
    /// Whether each parameter is consuming (the callee takes ownership, so it drops
    /// the value — unlike a borrowed `read`/`mut` parameter). Same order as the
    /// params; the caller transfers with `^`, so its own drop is skipped.
    pub owned_params: Vec<bool>,
    /// Whether each parameter is a `deinit` (destructor/move-source) parameter.
    /// Same order/length as the params. Such a parameter is *consumed* at its
    /// drop point — its fields die by their own drops but its whole-value
    /// `__deinit__` is skipped (its resources moved into the receiver), so drop
    /// elaboration ends it with `ConsumeVar` instead of `DropVar`.
    pub deinit_params: Vec<bool>,
    /// Whether each parameter is a `mut`/`ref` **reference** (its final value is
    /// written back to the caller). Same order as the params, `self` included:
    /// a `mut self` receiver is parameter 0 and is flagged here.
    pub ref_params: Vec<bool>,
    pub returns_reference: bool,
    /// The slots that bind a reference, upstream's `!lit.ref`-valued
    /// binding: a `ref` parameter or local, whose reads read through the
    /// reference it holds. The binding position decides it, never the
    /// slot's type; a binding's type is the reference type.
    pub ref_bindings: BTreeSet<VarId>,
    /// Checked type of each variable slot, as far as lowering recorded one.
    /// Parameters, bindings, and synthetic locals are covered on the checked
    /// path; instruction typing and verification read slot types from here.
    #[serde(serialize_with = "super::sorted_map")]
    pub var_tys: HashMap<VarId, Ty>,
    /// Checked return type. `None` only on unchecked compatibility paths;
    /// production lowering always records it (`TyKind::None` for no return).
    pub ret_ty: Option<Ty>,
    /// Checked raising contract (`raises Never` records as nonraising).
    pub raises: bool,
    /// Declared error type when `raises` is true and the contract is typed.
    pub error_ty: Option<Ty>,
    /// The slot a raise out of the function stores its error into before
    /// its [`MirTerm::ErrorReturn`], upstream's error argument, which
    /// `findNearestErrorSlot` returns outside every `try`: uninitialized on
    /// entry, it holds the error at each `lit.error_return` and nothing at
    /// a `return`. Present exactly when the function raises.
    pub error_slot: Option<ErrorSlot>,
    /// Not encoded: a package writes its bodies' locations against its own
    /// file table.
    #[serde(skip)]
    pub spans: SpanTable,
    /// Resolved type of registers originating in checked expressions. Synthetic
    /// control-flow registers are filled by instruction typing before verification.
    #[serde(serialize_with = "super::sorted_map")]
    pub reg_types: HashMap<u32, Ty>,
    /// The compile-time parameters nothing in its body or signature reads,
    /// of its own, its struct's for a method, or its enclosing
    /// declarations' for a nested function, sorted by owner and slot:
    /// upstream's `RemoveUnusedParams`
    /// result, which the elaborator leaves out of an instance's identity.
    /// Not encoded: a package holds its bodies before the pipeline that
    /// computes it. Empty on a concrete instance.
    #[serde(skip)]
    pub removed_params: Vec<mojito_types::param_expr::ParamId>,
    /// Each callee whose removed parameters `removed_params` discounted a
    /// forward to, with those parameters, sorted by callee: the calls
    /// upstream's `RemoveUnusedParams` would have rewritten to drop the
    /// arguments, which the verifier masks in turn. Not encoded, as
    /// `removed_params`. Empty on a concrete instance.
    #[serde(skip)]
    pub callee_removed_params: Vec<(String, Vec<mojito_types::param_expr::ParamId>)>,
    /// The parameter slots nothing in its body uses but a drop that runs no
    /// code, ascending: upstream's `identifyUnusedArguments`, which
    /// `RemoveUnusedParams` drops from the generator a direct call names.
    /// `removed_params` is read with them gone
    /// ([`super::without_removed_arguments`]); the elaborator instantiates
    /// that reduced generator for a direct call and the full one for every
    /// other use. Not encoded, as `removed_params`. Empty on a concrete
    /// instance.
    #[serde(skip)]
    pub removed_args: Vec<VarId>,
    /// Each callee whose removed arguments `removed_args` relied on
    /// dropping a forward to, with those arguments, sorted by callee: the
    /// calls upstream's `RemoveUnusedParams` rewrote to pass no operand
    /// for them, which the verifier drops in turn. Not encoded, as
    /// `removed_params`. Empty on a concrete instance.
    #[serde(skip)]
    pub callee_removed_args: Vec<(String, Vec<VarId>)>,
    /// Every call the body lowered from a checked call, which
    /// [`super::fill_omitted_arguments`] binds against its callee's
    /// declaration once every declaration is lowered, writing each omitted
    /// argument into the call as upstream's call binding does. Not encoded;
    /// empty once lowering is done.
    #[serde(skip)]
    pub lowered_calls: Vec<LoweredCall>,
    /// Each callee `inline-parametric` spliced into the body since its last
    /// `mem-2-reg`, which clears it, in splice order: the bodies upstream's
    /// `InlineParametric` holds as its splice left them, uncleaned until
    /// the round's `SROA`, `Mem2Reg`, and `Canonicalizer` run. Not encoded:
    /// a finished body has had its last `mem-2-reg`.
    #[serde(skip)]
    pub fresh_splices: Vec<FreshSplice>,
}

/// One splice of a callee into a body since the body's last `mem-2-reg`
/// ([`MirFunction::fresh_splices`]), beside what its uncleaned operations
/// cost at the pin beyond the instructions it left.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FreshSplice {
    /// The operations the splice holds upstream beyond its instructions
    /// here: those of the callee's own fresh splices, the rebinding of its
    /// compile-time parameters, and each value it computed and stored
    /// through a parameter's address.
    pub surcharge: usize,
    /// The body's allocations of a register-passable initializer result
    /// the splice built, the callee's own splices' included: storage
    /// upstream's splice does not hold, as upstream builds such an
    /// initializer's `out self` as the value it returns.
    pub register_results: Vec<Reg>,
    /// The registers of the body holding an address the spliced code loads
    /// or stores through, the callee's own splices' included.
    pub touched: Vec<Reg>,
    /// The registers of the body holding an address the splice bound to a
    /// parameter that the spliced code neither loads nor stores through,
    /// the callee's own splices' included.
    pub dropped: Vec<Reg>,
    /// Whether the spliced callee returns `None`.
    pub returns_none: bool,
    /// Whether the spliced code holds an operation the body's price counts,
    /// beyond the storage and traffic of a register-passable initializer
    /// result, its own or its own splices'.
    pub leaves_operation: bool,
    /// Whether the splice built a register-passable initializer result of
    /// a struct upstream's `LowerLIT` keeps a `!kgen.struct`, one that is
    /// not a `@__transparent_wrapper` of one field.
    pub opaque_result: bool,
    /// The value of each constant the spliced code holds, its regions'
    /// included, keyed as the body's price counts constants.
    pub constants: Vec<String>,
}

/// A call's keyword operands by name, as the fill binds them.
pub type KeywordOperands = Vec<(String, Reg)>;

/// A call lowered from a checked call, as the fill binds it.
///
/// It records the register its result writes, the callee the checked call
/// selected, how many leading operands precede the callee's regular
/// parameter slots, and the names of the keyword operands the call was
/// written with.
///
/// `keywords` names the call's last `keywords.len()` operands, in written
/// order: lowering appends a keyword argument's operand after the
/// positional ones and keeps its name here, the binding state upstream's
/// sema holds while it matches a call, until
/// [`super::fill_omitted_arguments`] places each one at its parameter's
/// slot and clears the record. No instruction carries a keyword.
///
/// `unpacked` lists the operands written as unpacks (`*args`), which
/// the fill passes whole when one is the collector's only operand and
/// concatenates with the collector's other operands otherwise.
///
/// `callee` is `None` for a call through a function value whose callee the
/// check did not name; the fill resolves it from the function the callee
/// register statically holds ([`super::callable_targets`]). `leading`
/// counts a nested body's captured places, which lead its lifted body's
/// parameters and which its declaration does not list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredCall {
    pub dest: Reg,
    pub callee: Option<SymbolRef>,
    pub leading: usize,
    pub keywords: Vec<String>,
    /// The positions among the call's operands of its unpacked packs
    /// (`*args`), upstream's operand `unpackStyle`: the fill concatenates
    /// them with the collector's other operands.
    pub unpacked: Vec<usize>,
}

impl LoweredCall {
    /// `operands`, the recorded call's, split into its positional operands
    /// and its keyword operands by name; `None` when it passes fewer
    /// operands than it names keywords.
    pub fn split_operands(&self, operands: &[Reg]) -> Option<(Vec<Reg>, KeywordOperands)> {
        let positional = operands.len().checked_sub(self.keywords.len())?;
        let (args, keywords) = operands.split_at(positional);
        Some((
            args.to_vec(),
            self.keywords
                .iter()
                .cloned()
                .zip(keywords.iter().copied())
                .collect(),
        ))
    }
}

impl MirFunction {
    /// Whether a call of this function can leave by a raise: it raises,
    /// and its error type is not `Never`, which elaborating a `raises E`
    /// at `E = Never` leaves and which no raise produces.
    pub fn can_raise(&self) -> bool {
        self.raises && self.error_ty.as_ref().is_none_or(|ty| *ty != TyKind::Never)
    }

    /// Whether this body is lowered MIR, which `lower-memory` made: it
    /// keeps no variable slot and binds one entry register per parameter.
    /// A body with neither parameters nor slots is both forms at once.
    pub const fn is_lowered(&self) -> bool {
        self.n_vars == 0 && self.entry_regs.len() == self.n_params
    }

    /// Whether this body is lowered MIR and no slot-form body: lowered
    /// ([`Self::is_lowered`]), and binding an entry register, raising
    /// through an address, or holding a `pop.stack_allocation`, which only
    /// `lower-memory` makes. A body with none of these is both forms at
    /// once, and a pass reads it alike in either.
    pub fn is_lowered_only(&self) -> bool {
        self.is_lowered()
            && (self.n_params > 0
                || self.error_slot.is_some_and(|slot| slot.address().is_some())
                || holds_allocation(&self.body))
    }

    /// Whether slot `var` binds a reference ([`Self::ref_bindings`]).
    pub fn binds_reference(&self, var: VarId) -> bool {
        self.ref_bindings.contains(&var)
    }

    /// Whether slot `var` holds an address: a `ref` binding, or a parameter
    /// whose slot is typed as a reference to the value it declares
    /// ([`crate::mir::addressed_operand`]), which its call binds to the
    /// argument's address as upstream binds a by-address parameter to a
    /// `!lit.ref`. A parameter declared of reference type holds that
    /// reference as its value, not an address of it.
    pub fn binds_address(&self, var: VarId) -> bool {
        self.binds_reference(var)
            || ((var as usize) < self.n_params
                && self
                    .var_tys
                    .get(&var)
                    .zip(self.param_types.get(var as usize))
                    .is_some_and(|(slot, value)| {
                        crate::mir::addressed_operand(slot, value).is_some()
                    }))
    }

    /// The instructions of this body at any depth: a region op counts once,
    /// and its regions' instructions with it. Terminators are not counted.
    pub fn instruction_count(&self) -> usize {
        region_counts(&self.body).0
    }

    /// The blocks of this body at any depth: its own, and every region's.
    pub fn block_count(&self) -> usize {
        region_counts(&self.body).1
    }
}

/// The instructions and the blocks of `block` at any depth.
fn region_counts(block: &MirBlock) -> (usize, usize) {
    block
        .instrs
        .iter()
        .flat_map(|op| instruction_regions(op))
        .map(region_counts)
        .fold(
            (block.instrs.len(), 1),
            |(instructions, blocks), (held_instructions, held_blocks)| {
                (instructions + held_instructions, blocks + held_blocks)
            },
        )
}

/// Maps each register the body defines to its source span and (if it names
/// one) the origin variable.
///
/// Borrow-checker diagnostics point at real code through it. An erasure
/// retires a register's span with its definition (`retire_unnamed_storage`),
/// as MLIR erases an op's location with the op.
#[derive(Debug, Clone, Default)]
pub struct SpanTable(pub HashMap<u32 /*reg*/, (SourceSpan, Option<VarId>)>);

/// The scalar `constant` denotes in a register of type `ty`, when its kind
/// is the one `ty` names. A `!kgen.simd` register holds its vector's
/// constants.
fn const_ct_value(constant: &Const, ty: &Ty) -> Option<CtValue> {
    let ty = &mojito_types::types::storage_value_ty(ty);
    match (constant, ty.kind()) {
        (Const::Int(value), kind) if kind.is_int() => Some(CtValue::Int(*value)),
        (Const::Float(value), kind) if kind.is_float64() => Some(CtValue::Float(value.to_bits())),
        (Const::Bool(value), kind) if kind.is_bool() || matches!(kind, TyKind::I1) => {
            Some(CtValue::Bool(*value))
        }
        (Const::IntLiteral(value), kind) if kind.is_int_literal() => {
            Some(CtValue::IntLiteral(value.clone()))
        }
        (Const::FloatLiteral(value), kind) if kind.is_float_literal() => {
            Some(CtValue::FloatLiteral(value.clone()))
        }
        (Const::Value(value @ CtValue::UInt(_)), kind) if kind.is_uint() => Some(value.clone()),
        (Const::Value(value @ CtValue::Index(_)), TyKind::Index) => Some(value.clone()),
        (Const::Value(value @ CtValue::Simd { dtype, lanes }), kind)
            if let Some((own, width)) = kind.known_simd()
                && own == *dtype
                && usize::try_from(width) == Ok(lanes.len()) =>
        {
            Some(value.clone())
        }
        (Const::Value(value), kind) if aggregate_value(value, kind) => Some(value.clone()),
        _ => None,
    }
}

/// Whether `value` is a constant aggregate of the type `kind`: a
/// `#pop.array` of a `!pop.array`, or a struct constant of a struct (an
/// instance's constant names the instance, its type the template).
fn aggregate_value(value: &CtValue, kind: &TyKind) -> bool {
    match (value, kind) {
        (
            CtValue::PopArray { element, elements },
            TyKind::PopArray {
                size: mojito_types::types::ArraySize::Known(size),
                element: own,
            },
        ) => element == own && u64::try_from(elements.len()) == Ok(*size),
        (CtValue::Struct { .. }, kind) => kind.as_non_simd_struct().is_some(),
        _ => false,
    }
}

/// Whether a value of `ty` is its bits, which a constant may stand for:
/// copying and destroying it run no code.
fn bits_value(ty: &Ty, declarations: &MirDeclarations) -> bool {
    declarations.copy_runs_no_code(ty) && declarations.drop_runs_no_code(ty)
}

/// Whether `value` is an exact numeric literal, an `IntLiteral` or
/// `FloatLiteral`.
const fn is_numeric_literal(value: &CtValue) -> bool {
    matches!(value, CtValue::IntLiteral(_) | CtValue::FloatLiteral(_))
}

/// The `binary` op `op` over two constants of one lane type, by its
/// evaluator ([`mojito_types::mlir::binary_lane`]); `None` where the
/// evaluator computes no lane.
fn binary_constant(op: InfixOp, left: &CtValue, right: &CtValue) -> Option<CtValue> {
    let ((dtype, xs), (other, ys)) = (constant_lanes(left)?, constant_lanes(right)?);
    if dtype != other || xs.len() != ys.len() {
        return None;
    }
    let lanes = xs
        .iter()
        .zip(&ys)
        .map(|(a, b)| mojito_types::mlir::binary_lane(op, dtype, a.lane(), b.lane()).ok())
        .map(|lane| lane.map(mojito_types::ct::CtLane::of_lane))
        .collect::<Option<Vec<_>>>()?;
    lanes_constant(left, dtype, lanes)
}

/// The `unary` op `op` over a constant of a lane type, by its evaluator
/// ([`mojito_types::mlir::unary_lane`]); `None` where the evaluator
/// computes no lane.
fn unary_constant(op: PrefixOp, value: &CtValue) -> Option<CtValue> {
    let (dtype, lanes) = constant_lanes(value)?;
    let lanes = lanes
        .iter()
        .map(|lane| mojito_types::mlir::unary_lane(op, dtype, lane.lane()).ok())
        .map(|lane| lane.map(mojito_types::ct::CtLane::of_lane))
        .collect::<Option<Vec<_>>>()?;
    lanes_constant(value, dtype, lanes)
}

/// Whether `k` is an integer zero: every lane of it the integer `0`.
fn integer_zero(k: &Const) -> bool {
    match k {
        Const::Int(value) => *value == 0,
        Const::Value(value) => constant_lanes(value).is_some_and(|(_, lanes)| {
            !lanes.is_empty()
                && lanes
                    .iter()
                    .all(|lane| *lane == mojito_types::ct::CtLane::Int(0))
        }),
        _ => false,
    }
}

/// A constant of a lane type as its dtype and lanes: a vector's own, or
/// the one lane of a host `Int`, `UInt`, `index`, `Float64`, or `Bool`.
fn constant_lanes(value: &CtValue) -> Option<(Dtype, Vec<mojito_types::ct::CtLane>)> {
    match value {
        CtValue::Simd { dtype, lanes } => Some((*dtype, lanes.clone())),
        CtValue::Index(n) => Some((Dtype::Int, vec![mojito_types::ct::CtLane::Int((*n).into())])),
        scalar => {
            mojito_types::ct::CtLane::of_scalar(scalar).map(|(dtype, lane)| (dtype, vec![lane]))
        }
    }
}

/// The constant `lanes` computed over operands shaped as `operand` is: a
/// vector of them, its dtype `dtype` or, for a comparison's `bool` lanes,
/// `bool`, or the host scalar of `operand`'s kind holding the one lane, a
/// comparison's a `Bool`.
fn lanes_constant(
    operand: &CtValue,
    dtype: Dtype,
    lanes: Vec<mojito_types::ct::CtLane>,
) -> Option<CtValue> {
    use mojito_types::ct::CtLane;
    let dtype = match lanes.first() {
        Some(CtLane::Bool(_)) => Dtype::Bool,
        _ => dtype,
    };
    if matches!(operand, CtValue::Simd { .. }) {
        return Some(CtValue::Simd { dtype, lanes });
    }
    Some(match (operand, lanes.as_slice()) {
        (_, [CtLane::Bool(lane)]) => CtValue::Bool(*lane),
        (CtValue::Int(_), [CtLane::Int(lane)]) => CtValue::Int(*lane as i64),
        (CtValue::Index(_), [CtLane::Int(lane)]) => CtValue::Index(*lane as i64),
        (CtValue::UInt(_), [CtLane::Int(lane)]) => CtValue::UInt(*lane as u64),
        (CtValue::Float(_), [CtLane::Float(bits)]) => CtValue::Float(*bits),
        _ => return None,
    })
}

/// The value a built-in comparison `op` of one register of type `operand`
/// with itself always gives as a `dest`: `False` for `lt`, `gt`, and `ne`,
/// `True` for `le`, `ge`, and `eq`, splat across a mask's lanes, as
/// upstream's `foldSIMDCmp` folds `cmp(x, x)`. Only an int-like operand
/// (`Int`, `UInt`, `Bool`, or an integral or `bool` vector) folds: a float
/// may be NaN.
fn self_comparison(op: InfixOp, operand: &Ty, dest: &Ty) -> Option<CtValue> {
    let (operand, dest) = (
        &mojito_types::types::storage_value_ty(operand),
        &mojito_types::types::storage_value_ty(dest),
    );
    let holds = match op {
        InfixOp::Eq | InfixOp::Le | InfixOp::Ge => true,
        InfixOp::Ne | InfixOp::Lt | InfixOp::Gt => false,
        _ => return None,
    };
    let int_like = operand.is_bool()
        || operand.kind().is_int_literal()
        || operand
            .as_simd()
            .and_then(|(dtype, _)| dtype.known())
            .is_some_and(|dtype| !dtype.is_float());
    if !int_like {
        return None;
    }
    match dest.kind() {
        kind if kind.is_bool() => Some(CtValue::Bool(holds)),
        kind if let Some((Dtype::Bool, width)) = kind.known_simd() => Some(CtValue::Simd {
            dtype: Dtype::Bool,
            lanes: vec![mojito_types::ct::CtLane::Bool(holds); usize::try_from(width).ok()?],
        }),
        _ => None,
    }
}

/// The constant a register of type `ty` holding the scalar `value` is
/// defined by, when `ty` names `value`'s kind. A `!kgen.simd` register
/// holds its vector's constants, an `Int`, `UInt`, or `Float64` lane is its
/// host scalar, and a `Bool` placed in a one-lane mask is the mask's lane.
pub(super) fn ct_const(value: CtValue, ty: &Ty) -> Option<Const> {
    let ty = &mojito_types::types::storage_value_ty(ty);
    let value = match value {
        value @ CtValue::Simd { .. } if mojito_types::types::has_host_scalar_value(ty.kind()) => {
            value.materialize_as(ty)?
        }
        CtValue::Bool(value) if ty.kind().known_simd() == Some((Dtype::Bool, 1)) => CtValue::Simd {
            dtype: Dtype::Bool,
            lanes: vec![mojito_types::ct::CtLane::Bool(value)],
        },
        value => value,
    };
    match (value, ty.kind()) {
        (CtValue::Int(value), kind) if kind.is_int() => Some(Const::Int(value)),
        (CtValue::Float(bits), kind) if kind.is_float64() => {
            Some(Const::Float(f64::from_bits(bits)))
        }
        (CtValue::Bool(value), kind) if kind.is_bool() || matches!(kind, TyKind::I1) => {
            Some(Const::Bool(value))
        }
        (CtValue::IntLiteral(value), kind) if kind.is_int_literal() => {
            Some(Const::IntLiteral(value))
        }
        (CtValue::FloatLiteral(value), kind) if kind.is_float_literal() => {
            Some(Const::FloatLiteral(value))
        }
        (value @ (CtValue::UInt(_) | CtValue::Index(_) | CtValue::Simd { .. }), _) => {
            let constant = Const::Value(value);
            const_ct_value(&constant, ty).is_some().then_some(constant)
        }
        (value, kind) if aggregate_value(&value, kind) => Some(Const::Value(value)),
        _ => None,
    }
}

/// [`loop_breaks_mut`] (or, when `resume`, [`loop_continues_mut`]) over
/// `blocks`, which sit inside the loops labelled `nested` (innermost last)
/// between them and the loop labelled `label`.
fn exits_in(
    block: &mut MirBlock,
    label: Option<LoopLabel>,
    resume: bool,
    nested: &mut Vec<Option<LoopLabel>>,
    site: BreakSite,
    visit: &mut impl FnMut(&mut Vec<Reg>, BreakSite),
) {
    for instruction in &mut block.instrs {
        let inner = match &mut **instruction {
            MirInstr::Loop { label, .. } => Some(*label),
            _ => None,
        };
        let site = BreakSite {
            in_try_part: site.in_try_part || matches!(&mut **instruction, MirInstr::Try { .. }),
        };
        nested.extend(inner);
        for region in instruction_regions_mut(instruction) {
            exits_in(region, label, resume, nested, site, visit);
        }
        if inner.is_some() {
            nested.pop();
        }
    }
    let exit = match &mut block.term {
        MirTerm::Break {
            label: named,
            values,
        } if !resume => Some((named, values)),
        MirTerm::Continue {
            label: named,
            values,
        } if resume => Some((named, values)),
        _ => None,
    };
    if let Some((named, values)) = exit
        && match named {
            None => nested.is_empty(),
            Some(_) => !nested.contains(named) && *named == label,
        }
    {
        visit(values, site);
    }
}

/// The registers of a `select` or a SIMD lane instruction
/// [`instruction_regs_mut`] lists, its destination first.
fn select_and_lane_regs_mut(instruction: &mut MirInstr) -> Vec<&mut Reg> {
    match instruction {
        MirInstr::Select {
            dest,
            condition: mask,
            on_true,
            on_false,
        }
        | MirInstr::SimdSelect {
            dest,
            mask,
            on_true,
            on_false,
        } => vec![dest, mask, on_true, on_false],
        MirInstr::SimdExtract { dest, value, index } => vec![dest, value, index],
        MirInstr::SimdInsert {
            dest,
            value,
            element,
            index,
        } => vec![dest, value, element, index],
        MirInstr::SimdReduce { dest, value, .. } => vec![dest, value],
        _ => Vec::new(),
    }
}

/// The registers of a `pop.array` op [`instruction_regs_mut`] lists, its
/// destination first.
fn array_op_regs_mut(instruction: &mut MirInstr) -> Vec<&mut Reg> {
    match instruction {
        MirInstr::ArrayRepeat { dest, value }
        | MirInstr::ArrayGet {
            dest, array: value, ..
        }
        | MirInstr::StructExtract {
            dest, base: value, ..
        } => vec![dest, value],
        MirInstr::ArrayReplace {
            dest, array, value, ..
        } => vec![dest, array, value],
        MirInstr::ArrayGep { dest, array, index } => vec![dest, array, index],
        _ => Vec::new(),
    }
}

/// The registers of a region op [`instruction_regs_mut`] lists: the
/// results, every region argument, a loop's or `comptime for`'s operands,
/// and an `if`'s condition.
fn region_op_regs_mut(instruction: &mut MirInstr) -> Vec<&mut Reg> {
    match instruction {
        MirInstr::If {
            results,
            cond,
            elifs,
            else_args,
            ..
        } => results
            .iter_mut()
            .chain(
                elifs
                    .iter_mut()
                    .flat_map(|elif| elif.cond_args.iter_mut().chain(&mut elif.then_args)),
            )
            .chain(else_args)
            .chain([cond])
            .collect(),
        MirInstr::Match {
            results,
            cases,
            else_args,
            ..
        } => results
            .iter_mut()
            .chain(cases.iter_mut().flat_map(|case| &mut case.args))
            .chain(else_args)
            .collect(),
        MirInstr::Try {
            results,
            handlers,
            else_args,
            ..
        } => {
            let mut regs: Vec<&mut Reg> = results.iter_mut().collect();
            let mut addresses = Vec::new();
            for handler in handlers {
                regs.extend(&mut handler.args);
                addresses.extend(error_address_mut(&mut handler.error));
            }
            regs.extend(else_args);
            regs.extend(addresses);
            regs
        }
        MirInstr::ComptimeIf { results, .. } => results.iter_mut().collect(),
        MirInstr::Loop {
            operands,
            args,
            results,
            ..
        }
        | MirInstr::ComptimeFor {
            operands,
            args,
            results,
            ..
        } => results.iter_mut().chain(args).chain(operands).collect(),
        _ => Vec::new(),
    }
}

/// [`match_nexts_mut`] (or, unless `resume`, [`match_completes_mut`]) over
/// `blocks`, which sit at `site` in the case.
fn case_exits_in(
    block: &mut MirBlock,
    resume: bool,
    site: BreakSite,
    visit: &mut impl FnMut(&mut Vec<Reg>, BreakSite),
) {
    for instruction in &mut block.instrs {
        let site = BreakSite {
            in_try_part: site.in_try_part || matches!(&mut **instruction, MirInstr::Try { .. }),
        };
        match &mut **instruction {
            MirInstr::Match { orelse, .. } => case_exits_in(orelse, resume, site, visit),
            _ => {
                for region in instruction_regions_mut(instruction) {
                    case_exits_in(region, resume, site, visit);
                }
            }
        }
    }
    match &mut block.term {
        MirTerm::MatchNext(values) if resume => visit(values, site),
        MirTerm::MatchComplete(values) if !resume => visit(values, site),
        _ => {}
    }
}

/// [`comptime_for_breaks_mut`] (or, when `resume`,
/// [`comptime_for_continues_mut`]) over `blocks`, which sit at `site` in
/// the body; a nested `comptime for` captures its own.
fn comptime_exits_in(
    block: &mut MirBlock,
    resume: bool,
    site: BreakSite,
    visit: &mut impl FnMut(&mut Vec<Reg>, BreakSite),
) {
    for instruction in &mut block.instrs {
        if matches!(&mut **instruction, MirInstr::ComptimeFor { .. }) {
            continue;
        }
        let site = BreakSite {
            in_try_part: site.in_try_part || matches!(&mut **instruction, MirInstr::Try { .. }),
        };
        for region in instruction_regions_mut(instruction) {
            comptime_exits_in(region, resume, site, visit);
        }
    }
    match &mut block.term {
        MirTerm::ComptimeContinue(values) if resume => visit(values, site),
        MirTerm::ComptimeBreak(values) if !resume => visit(values, site),
        _ => {}
    }
}

/// Remove each operand `erased` holds of from the lifetime markers of
/// `block` and its regions, and each marker left naming none, as
/// upstream's passes erase the markers of an allocation they erase.
pub fn erase_lifetime_markers(block: &mut MirBlock, erased: &dyn Fn(Reg) -> bool) {
    block.instrs.retain_mut(|instruction| {
        for region in instruction_regions_mut(instruction) {
            erase_lifetime_markers(region, erased);
        }
        match &mut **instruction {
            MirInstr::StackAllocLifetimeStart { values }
            | MirInstr::StackAllocLifetimeEnd { values } => {
                values.retain(|value| !erased(*value));
                !values.is_empty()
            }
            _ => true,
        }
    });
}

/// The allocations a lifetime marker names, upstream's
/// `pop.stack_alloc.lifetime.start` or `.end`; `None` for any other op.
pub fn lifetime_marker_values(instruction: &MirInstr) -> Option<&[Reg]> {
    match instruction {
        MirInstr::StackAllocLifetimeStart { values }
        | MirInstr::StackAllocLifetimeEnd { values } => Some(values),
        _ => None,
    }
}

/// Whether `block` or one of its regions holds a `pop.stack_allocation`.
pub fn holds_allocation(block: &MirBlock) -> bool {
    block.instrs.iter().any(|instruction| {
        matches!(&**instruction, MirInstr::StackAllocation { .. })
            || instruction_regions(instruction)
                .into_iter()
                .any(holds_allocation)
    })
}

/// How many times a body reads each of its `n_regs` registers, as
/// [`function_register_reads`] counts them.
fn register_reads(body: &mut MirBlock, error_slot: Option<ErrorSlot>, n_regs: u32) -> Vec<u32> {
    let mut reads = vec![0_u32; n_regs as usize];
    count_register_reads(body, &mut reads);
    if let Some(count) = error_slot
        .and_then(ErrorSlot::address)
        .and_then(|slot| reads.get_mut(slot.0 as usize))
    {
        *count += error_return_count(body);
    }
    reads
}

/// Every register `function`'s entry or an instruction of its body
/// defines, at any depth.
fn defined_register_set(function: &MirFunction) -> HashSet<u32> {
    let mut defined = function.entry_regs.clone();
    defined_registers(&function.body, &mut defined);
    defined.into_iter().map(|reg| reg.0).collect()
}

/// Whether `reads` counts a read of `reg`.
fn is_read(reads: &[u32], reg: u32) -> bool {
    reads.get(reg as usize).is_some_and(|count| *count > 0)
}

/// How many `lit.error_return`s end `block` and its regions.
fn error_return_count(block: &MirBlock) -> u32 {
    u32::from(matches!(block.term, MirTerm::ErrorReturn))
        + block
            .instrs
            .iter()
            .flat_map(|op| instruction_regions(op))
            .map(error_return_count)
            .sum::<u32>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_ast::lang_items::LangItem;
    use mojito_types::symbol_ref::SymbolRef;

    #[test]
    fn only_an_instruction_free_of_effects_would_be_trivially_dead() {
        let constant = MirInstr::Const {
            dest: Reg(0),
            k: Const::Int(1),
        };
        let copy = MirInstr::UseVar {
            dest: Reg(1),
            var: 0,
            mode: UseMode::Copy,
            constructor: None,
        };
        let borrow = MirInstr::UseVar {
            dest: Reg(2),
            var: 0,
            mode: UseMode::BorrowShared,
            constructor: None,
        };
        let types = HashMap::new();
        assert!(constant.would_be_trivially_dead(&types));
        assert!(borrow.would_be_trivially_dead(&types));
        assert!(!copy.would_be_trivially_dead(&types));
        assert!(
            !MirInstr::DropVar {
                var: 0,
                destructor: None
            }
            .would_be_trivially_dead(&types)
        );
    }

    #[test]
    fn only_a_built_in_operator_would_be_trivially_dead_trapping_or_not() {
        let operator = |op| MirInstr::BinOp {
            op,
            dest: Reg(2),
            a: Reg(0),
            b: Reg(1),
            resolved: None,
            raises: None,
            refined_bound: None,
            fastmath: None,
        };
        let index: HashMap<u32, Ty> = (0..3).map(|reg| (reg, Ty::new(TyKind::Index))).collect();
        assert!(operator(InfixOp::Lt).would_be_trivially_dead(&index));
        assert!(operator(InfixOp::Add).would_be_trivially_dead(&index));
        assert!(operator(InfixOp::Div).would_be_trivially_dead(&index));
        assert!(operator(InfixOp::Mod).would_be_trivially_dead(&index));
        assert!(!operator(InfixOp::Lt).would_be_trivially_dead(&HashMap::new()));
        let rebind = MirInstr::Rebind {
            dest: Reg(1),
            value: Reg(0),
        };
        assert!(rebind.would_be_trivially_dead(&HashMap::new()));
    }

    #[test]
    fn forwarded_operand_folds_only_an_identity_copy() {
        let lane = |width| mojito_types::types::canonical_simd_ty(Dtype::Int32, width);
        let param = Ty::new(TyKind::Param {
            binder: mojito_types::param_expr::ParamRef::unbound("T"),
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        });
        let folds = |source: Ty, dest: Ty| {
            let reg_types = HashMap::from([(0, source), (1, dest)]);
            MirInstr::CopyValue {
                dest: Reg(1),
                value: Reg(0),
                constructor: None,
            }
            .forwarded_operand(&|_| None, &reg_types, &string_literal_declarations())
        };
        assert_eq!(folds(Ty::int(), Ty::int()), Some(Reg(0)));
        assert_eq!(folds(lane(1), lane(1)), Some(Reg(0)));
        assert_eq!(folds(param.clone(), param), None);
        let string = Ty::new(TyKind::Struct(SymbolRef::new("String"), Vec::new()));
        assert_eq!(folds(string.clone(), string), None);
        assert_eq!(folds(lane(4), lane(4)), Some(Reg(0)));
        let literal = Ty::string_literal_of("s");
        assert_eq!(folds(literal.clone(), literal), Some(Reg(0)));
        assert_eq!(folds(Ty::int_literal_of(&0.into()), Ty::int()), None);
        let reg_types = HashMap::from([(0, Ty::int()), (1, Ty::int())]);
        let rebind = MirInstr::Rebind {
            dest: Reg(1),
            value: Reg(0),
        };
        assert_eq!(
            rebind.forwarded_operand(&|_| None, &reg_types, &MirDeclarations::default()),
            None
        );
    }

    /// A `def(Int) -> Int` value in `environment`, its one parameter
    /// named `name`.
    fn int_function(environment: mojito_types::origin::CallableEnvironment, name: &str) -> Ty {
        Ty::new(TyKind::Func(Box::new(mojito_types::types::FuncTy {
            environment,
            params: vec![Ty::int()],
            names: vec![name.into()],
            ret: Ty::int(),
            required: vec![true],
            variadic: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: vec![None],
            ref_params: vec![None],
            ref_return: None,
            transfers: mojito_types::types::TransferSet(Vec::new()),
        })))
    }

    #[test]
    fn copy_is_identity_holds_of_a_thin_function_value_alone() {
        use mojito_types::origin::{CallableEnvironment, CaptureOriginSet};
        let declarations = MirDeclarations::default();
        assert!(declarations.copy_is_identity(&int_function(CallableEnvironment::Thin, "v")));
        for environment in [
            CallableEnvironment::Default,
            CallableEnvironment::Capturing(CaptureOriginSet(Vec::new())),
        ] {
            assert!(!declarations.copy_is_identity(&int_function(environment, "v")));
        }
    }

    #[test]
    fn select_folds_a_function_value_named_apart_from_its_result() {
        use mojito_types::origin::CallableEnvironment;
        let fold = |case: Ty| {
            let reg_types = HashMap::from([
                (0, Ty::bool()),
                (1, case.clone()),
                (2, case),
                (3, int_function(CallableEnvironment::Thin, "arg0")),
            ]);
            MirInstr::Select {
                dest: Reg(3),
                condition: Reg(0),
                on_true: Reg(1),
                on_false: Reg(2),
            }
            .forwarded_operand(
                &|_| Some(Const::Bool(true)),
                &reg_types,
                &MirDeclarations::default(),
            )
        };
        assert_eq!(
            fold(int_function(CallableEnvironment::Thin, "v")),
            Some(Reg(1))
        );
        assert_eq!(fold(int_function(CallableEnvironment::Default, "v")), None);
    }

    #[test]
    fn copy_is_identity_answers_from_a_trivial_register_passable_declaration() {
        use mojito_checked::checked::StructConformance;
        let param = || {
            Ty::new(TyKind::Param {
                binder: mojito_types::param_expr::ParamRef::unbound("T"),
                bounds: Vec::new(),
                callable_bound: None,
                trait_param: None,
            })
        };
        let structure =
            |name: &str, fields: Vec<Ty>, trait_name: &str, conditions| MirStructDeclaration {
                name: name.into(),
                module: String::new(),
                fields: fields
                    .into_iter()
                    .enumerate()
                    .map(|(at, ty)| (format!("f{at}"), ty))
                    .collect(),
                param_decls: Vec::new(),
                explicit_destructors: HashMap::new(),
                provided_defaults: Vec::new(),
                explicit_destroy: None,
                conformances: Vec::new(),
                declared: vec![StructConformance {
                    trait_name: trait_name.into(),
                    conditions,
                }],
                register_passable: false,
                transparent_wrapper: false,
                associated_types: Vec::new(),
                parameterized_associated_types: Vec::new(),
                associated_values: Vec::new(),
                parameterized_associated_values: Vec::new(),
                witness_tables: Vec::new(),
                members: Vec::new(),
            };
        let struct_ty = |name: &str| Ty::new(TyKind::Struct(SymbolRef::new(name), Vec::new()));
        let unconditional = || vec![GenericConstraint::Bool(true)];
        let lanes = mojito_types::types::canonical_simd_ty(Dtype::Int32, 4);
        let string = struct_ty("String");
        let trivial = "TrivialRegisterPassable";
        let mut declarations = MirDeclarations {
            structs: vec![
                structure(
                    "P",
                    vec![Ty::int(), lanes.clone()],
                    trivial,
                    unconditional(),
                ),
                structure("Nested", vec![struct_ty("P")], trivial, unconditional()),
                structure("Copied", vec![Ty::int()], trivial, unconditional()),
                structure("Holds", vec![string], trivial, unconditional()),
                structure("Generic", vec![param()], trivial, unconditional()),
                structure(
                    "Conditional",
                    vec![Ty::int()],
                    trivial,
                    vec![GenericConstraint::Conforms {
                        operand: mojito_types::types::ConstraintOperand::Param(
                            mojito_types::param_expr::ParamRef::unbound("T"),
                        ),
                        trait_name: trivial.into(),
                    }],
                ),
                structure(
                    "Implicit",
                    vec![Ty::int()],
                    "ImplicitlyCopyable",
                    unconditional(),
                ),
                // `StringLiteral` is the library's field-less
                // `TrivialRegisterPassable` struct.
                structure(
                    LangItem::StringLiteral.linked(),
                    Vec::new(),
                    trivial,
                    unconditional(),
                ),
            ],
            ..MirDeclarations::default()
        };
        let width = mojito_types::types::ParamDecl::Value {
            id: mojito_types::param_expr::ParamId::new("Lanes", 0),
            name: "n".into(),
            ty: Ty::int(),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        };
        let lanes_over = |id: &str| {
            let width = mojito_types::param_expr::ParamContext::detached().decl_ref(
                mojito_types::param_expr::ParamId::new(id, 0),
                "n",
                width.binder_meta(),
            );
            let width = mojito_types::types::simd_length_converted(
                &mojito_types::param_expr::ParamContext::detached(),
                "SIMDLength.__init__$ov$Int",
                &width,
            )
            .expect("an Int converts");
            mojito_types::types::simd_ty_from_slots(
                mojito_types::types::SimdDtype::Known(Dtype::Int32),
                mojito_types::types::SimdWidth::Expr(width),
            )
            .expect("a symbolic SIMD type")
        };
        let mut generic_lanes =
            structure("Lanes", vec![lanes_over("Lanes")], trivial, unconditional());
        generic_lanes.param_decls = vec![width];
        declarations.structs.push(generic_lanes);
        let lanes_at = |arguments| Ty::new(TyKind::Struct(SymbolRef::new("Lanes"), arguments));
        assert!(declarations.copy_is_identity(&lanes_at(vec![TyArg::value(CtValue::Int(4))])));
        let forwarded = mojito_types::param_expr::ParamContext::detached().decl_ref(
            mojito_types::param_expr::ParamId::new("f", 0),
            "n",
            mojito_types::param_expr::MetaTy::value(Ty::int()),
        );
        assert!(declarations.copy_is_identity(&lanes_at(vec![TyArg::expr(forwarded)])));
        assert!(!declarations.copy_is_identity(&lanes_at(Vec::new())));
        if let Some(copied) = declarations
            .structs
            .iter_mut()
            .find(|declaration| declaration.name == "Copied")
        {
            copied.members.push(MirStructMember {
                member: "__copyinit__".into(),
                symbol: "Copied.__copyinit__".into(),
            });
        }
        let answers = |name: &str| declarations.copy_is_identity(&struct_ty(name));
        assert!(answers("P"));
        assert!(answers("Nested"));
        assert!(declarations.copy_is_identity(&lanes));
        assert!(declarations.copy_is_identity(&Ty::string_literal_of("s")));
        for kept in [
            "Copied",
            "Holds",
            "Generic",
            "Conditional",
            "Implicit",
            "Tuple",
        ] {
            assert!(!answers(kept), "{kept}");
        }
        assert!(!declarations.copy_is_identity(&param()));
    }

    #[test]
    fn register_field_answers_a_one_field_register_passable_declaration() {
        use mojito_checked::checked::StructConformance;
        let structure =
            |name: &str, fields: usize, trait_name: &str, conditions, register_passable: bool| {
                MirStructDeclaration {
                    name: name.into(),
                    module: String::new(),
                    fields: (0..fields)
                        .map(|at| (format!("f{at}"), Ty::int()))
                        .collect(),
                    param_decls: Vec::new(),
                    explicit_destructors: HashMap::new(),
                    provided_defaults: Vec::new(),
                    explicit_destroy: None,
                    conformances: Vec::new(),
                    declared: vec![StructConformance {
                        trait_name: trait_name.into(),
                        conditions,
                    }],
                    register_passable,
                    transparent_wrapper: false,
                    associated_types: Vec::new(),
                    parameterized_associated_types: Vec::new(),
                    associated_values: Vec::new(),
                    parameterized_associated_values: Vec::new(),
                    witness_tables: Vec::new(),
                    members: Vec::new(),
                }
            };
        let unconditional = || vec![GenericConstraint::Bool(true)];
        let trivial = "TrivialRegisterPassable";
        let mut destroyed = structure("Destroyed", 1, "RegisterPassable", unconditional(), true);
        destroyed.members.push(MirStructMember {
            member: "__deinit__".into(),
            symbol: "Destroyed.__deinit__".into(),
        });
        let declarations = MirDeclarations {
            structs: vec![
                structure("Held", 1, trivial, unconditional(), true),
                structure("Pair", 2, trivial, unconditional(), true),
                structure("Copied", 1, "Copyable", unconditional(), false),
                structure("Passed", 1, "RegisterPassable", unconditional(), true),
                structure(
                    "Conditional",
                    1,
                    trivial,
                    vec![GenericConstraint::Conforms {
                        operand: mojito_types::types::ConstraintOperand::Param(
                            mojito_types::param_expr::ParamRef::unbound("T"),
                        ),
                        trait_name: trivial.into(),
                    }],
                    false,
                ),
                destroyed,
            ],
            ..MirDeclarations::default()
        };
        for held in ["Held", "Passed", "Destroyed"] {
            assert_eq!(
                declarations.register_field(held),
                Some(&("f0".to_string(), Ty::int())),
                "{held}"
            );
        }
        for boxed in ["Pair", "Copied", "Conditional", "Absent"] {
            assert_eq!(declarations.register_field(boxed), None, "{boxed}");
        }
    }

    #[test]
    fn register_passable_answers_memory_only_by_default() {
        use mojito_checked::checked::StructConformance;
        let structure = |name: &str, trait_name: &str, conditions| MirStructDeclaration {
            name: name.into(),
            module: String::new(),
            fields: vec![(
                "f0".into(),
                Ty::new(TyKind::Struct(SymbolRef::new("String"), Vec::new())),
            )],
            param_decls: Vec::new(),
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            explicit_destroy: None,
            conformances: Vec::new(),
            declared: vec![StructConformance {
                trait_name: trait_name.into(),
                conditions,
            }],
            register_passable: false,
            transparent_wrapper: false,
            associated_types: Vec::new(),
            parameterized_associated_types: Vec::new(),
            associated_values: Vec::new(),
            parameterized_associated_values: Vec::new(),
            witness_tables: Vec::new(),
            members: vec![MirStructMember {
                member: "__deinit__".into(),
                symbol: format!("{name}.__deinit__"),
            }],
        };
        let unconditional = || vec![GenericConstraint::Bool(true)];
        let declarations = MirDeclarations {
            structs: vec![
                structure("Passed", "RegisterPassable", unconditional()),
                structure(
                    "Conditional",
                    "RegisterPassable",
                    vec![GenericConstraint::Conforms {
                        operand: mojito_types::types::ConstraintOperand::Param(
                            mojito_types::param_expr::ParamRef::unbound("T"),
                        ),
                        trait_name: "RegisterPassable".into(),
                    }],
                ),
                structure("Movable", "Movable", unconditional()),
            ],
            ..MirDeclarations::default()
        };
        let struct_ty = |name: &str| Ty::new(TyKind::Struct(SymbolRef::new(name), Vec::new()));
        assert!(declarations.register_passable(&struct_ty("Passed")));
        assert!(!declarations.copy_is_identity(&struct_ty("Passed")));
        assert!(declarations.register_passable(&Ty::new(TyKind::Tuple(vec![
            struct_ty("Passed"),
            Ty::int(),
        ]))));
        assert!(declarations.register_passable(&Ty::string_literal_of("s")));
        assert!(declarations.register_passable(&Ty::new(TyKind::KgenString)));
        let param = |bounds: &[&str]| {
            Ty::new(TyKind::Param {
                binder: mojito_types::param_expr::ParamRef::unbound("T"),
                bounds: bounds.iter().map(|&bound| bound.into()).collect(),
                callable_bound: None,
                trait_param: None,
            })
        };
        assert!(declarations.register_passable(&param(&["Copyable", "RegisterPassable"])));
        assert!(!declarations.register_passable(&param(&["Copyable", "Movable"])));
        for memory_only in ["Conditional", "Movable", "String"] {
            assert!(
                !declarations.register_passable(&struct_ty(memory_only)),
                "{memory_only}"
            );
        }
        assert!(
            !declarations.register_passable(&Ty::new(TyKind::Tuple(vec![struct_ty("Movable")])))
        );
    }

    #[test]
    fn register_passable_judges_a_conditional_row_at_closed_arguments() {
        use mojito_checked::checked::StructConformance;
        use mojito_types::param_expr::{ParamId, ParamRef};
        use mojito_types::types::{ConstraintOperand, ParamDecl, TyArg};
        // `Optional[T]` is `RegisterPassable where conforms_to(T,
        // RegisterPassable)` and `Tuple[*Ts]` is `RegisterPassable where
        // conforms_to(Ts.values, RegisterPassable)`.
        let structure = |name: &str, variadic: bool| {
            let id = ParamId::new(name, 0);
            let operand = ConstraintOperand::Param(ParamRef {
                id: id.clone(),
                name: "T".into(),
            });
            let trait_name = "RegisterPassable".to_string();
            MirStructDeclaration {
                name: name.into(),
                module: String::new(),
                fields: Vec::new(),
                param_decls: vec![ParamDecl::Type {
                    id,
                    name: "T".into(),
                    bounds: Vec::new(),
                    trait_param: None,
                    callable_bound: None,
                    default: None,
                    infer_only: false,
                    keyword_only: false,
                    variadic,
                    constraints: Vec::new(),
                }],
                explicit_destructors: HashMap::new(),
                provided_defaults: Vec::new(),
                explicit_destroy: None,
                conformances: Vec::new(),
                declared: vec![StructConformance {
                    trait_name: trait_name.clone(),
                    conditions: vec![GenericConstraint::conforms(
                        if variadic {
                            ConstraintOperand::Values(Box::new(operand))
                        } else {
                            operand
                        },
                        &trait_name,
                    )],
                }],
                register_passable: false,
                transparent_wrapper: false,
                associated_types: Vec::new(),
                parameterized_associated_types: Vec::new(),
                associated_values: Vec::new(),
                parameterized_associated_values: Vec::new(),
                witness_tables: Vec::new(),
                members: Vec::new(),
            }
        };
        let declarations = MirDeclarations {
            structs: vec![structure("Opt", false), structure("Tup", true)],
            ..MirDeclarations::default()
        };
        let applied = |name: &str, arguments: Vec<Ty>| {
            Ty::new(TyKind::Struct(
                SymbolRef::new(name),
                arguments.into_iter().map(TyArg::Ty).collect(),
            ))
        };
        let string = || Ty::new(TyKind::Struct(SymbolRef::new("String"), Vec::new()));
        assert!(declarations.register_passable(&applied("Opt", vec![Ty::int()])));
        assert!(!declarations.register_passable(&applied("Opt", vec![string()])));
        assert!(!declarations.register_passable(&applied("Opt", Vec::new())));
        assert!(declarations.register_passable(&applied("Tup", vec![Ty::int(), Ty::float64()])));
        assert!(!declarations.register_passable(&applied("Tup", vec![Ty::int(), string()])));
        assert!(
            declarations.register_passable(&applied("Opt", vec![applied("Tup", vec![Ty::int()])]))
        );
    }

    fn fold_binary(
        op: InfixOp,
        a: Const,
        b: Const,
        operand: TyKind,
        dest: TyKind,
    ) -> Option<Const> {
        let reg_types = HashMap::from([
            (0, Ty::new(operand.clone())),
            (1, Ty::new(operand)),
            (2, Ty::new(dest)),
        ]);
        let operands = [a, b];
        MirInstr::BinOp {
            op,
            dest: Reg(2),
            a: Reg(0),
            b: Reg(1),
            resolved: None,
            raises: None,
            refined_bound: None,
            fastmath: None,
        }
        .folded_constant(
            |reg| operands.get(reg.0 as usize).cloned(),
            &reg_types,
            &MirDeclarations::default(),
        )
    }

    /// Declarations holding the library's `StringLiteral`, a field-less
    /// `TrivialRegisterPassable` struct.
    fn string_literal_declarations() -> MirDeclarations {
        MirDeclarations {
            structs: vec![MirStructDeclaration {
                name: LangItem::StringLiteral.linked().into(),
                module: String::new(),
                fields: Vec::new(),
                param_decls: Vec::new(),
                explicit_destructors: HashMap::new(),
                provided_defaults: Vec::new(),
                explicit_destroy: None,
                conformances: Vec::new(),
                declared: vec![mojito_checked::checked::StructConformance {
                    trait_name: "TrivialRegisterPassable".into(),
                    conditions: vec![GenericConstraint::Bool(true)],
                }],
                register_passable: true,
                transparent_wrapper: false,
                associated_types: Vec::new(),
                parameterized_associated_types: Vec::new(),
                associated_values: Vec::new(),
                parameterized_associated_values: Vec::new(),
                witness_tables: Vec::new(),
                members: Vec::new(),
            }],
            ..MirDeclarations::default()
        }
    }

    fn int_literal(value: i64) -> Const {
        Const::IntLiteral(mojito_common::literal::IntLiteral::from(value))
    }

    #[test]
    fn folded_constant_folds_only_what_the_vm_computes_alike() {
        use mojito_common::literal::IntLiteral;
        let none = MirDeclarations::default();
        let ty = |kind| Ty::new(kind);
        let binary = fold_binary;
        let literal = int_literal;
        assert!(matches!(
            binary(InfixOp::Add, literal(2), literal(3), mojito_types::types::Ty::int_literal_at(mojito_types::types::TyArg::value(mojito_types::ct::CtValue::PopIntLiteral(0.into()))).kind().clone(), mojito_types::types::Ty::int_literal_at(mojito_types::types::TyArg::value(mojito_types::ct::CtValue::PopIntLiteral(0.into()))).kind().clone()),
            Some(Const::IntLiteral(value)) if value == IntLiteral::from(5i64)
        ));
        assert!(matches!(
            binary(
                InfixOp::Lt,
                literal(1),
                literal(2),
                mojito_types::types::Ty::int_literal_at(mojito_types::types::TyArg::value(
                    mojito_types::ct::CtValue::PopIntLiteral(0.into())
                ))
                .kind()
                .clone(),
                Ty::bool().kind().clone()
            ),
            Some(Const::Bool(true))
        ));
        assert!(matches!(
            binary(
                InfixOp::Add,
                Const::Int(i64::MAX),
                Const::Int(1),
                Ty::int().kind().clone(),
                Ty::int().kind().clone()
            ),
            Some(Const::Int(i64::MIN))
        ));
        assert!(matches!(
            binary(
                InfixOp::Div,
                Const::Int(-7),
                Const::Int(2),
                Ty::int().kind().clone(),
                Ty::int().kind().clone()
            ),
            Some(Const::Int(-3))
        ));
        for (op, a, b) in [
            (InfixOp::FloorDiv, Const::Int(7), Const::Int(0)),
            (InfixOp::Mod, Const::Int(7), Const::Int(0)),
            (InfixOp::Div, Const::Int(7), Const::Int(0)),
            (InfixOp::Pow, Const::Int(2), Const::Int(3)),
        ] {
            assert!(binary(op, a, b, Ty::int().kind().clone(), Ty::int().kind().clone()).is_none());
        }
        // A shift masks its amount to the lane width, as the VM's does.
        assert!(matches!(
            binary(
                InfixOp::Shl,
                Const::Int(1),
                Const::Int(64),
                Ty::int().kind().clone(),
                Ty::int().kind().clone()
            ),
            Some(Const::Int(1))
        ));
        assert!(
            binary(
                InfixOp::Add,
                Const::Int(1),
                Const::Int(2),
                Ty::uint().kind().clone(),
                Ty::uint().kind().clone()
            )
            .is_none()
        );
        assert!(matches!(
            binary(
                InfixOp::BitAnd,
                Const::Bool(true),
                Const::Bool(false),
                Ty::bool().kind().clone(),
                Ty::bool().kind().clone()
            ),
            Some(Const::Bool(false))
        ));
        // An ordered float comparison over NaN is `False`, as the VM's
        // `pop.cmp` computes it.
        let nan = Const::Float(f64::NAN);
        assert!(matches!(
            binary(
                InfixOp::Lt,
                nan.clone(),
                nan,
                Ty::float64().kind().clone(),
                Ty::bool().kind().clone()
            ),
            Some(Const::Bool(false))
        ));
        let param = Const::Param(
            ParamContext::new()
                .constant(CtValue::Int(1))
                .expect("a closed Int is a parameter expression"),
        );
        assert!(
            binary(
                InfixOp::Add,
                param.clone(),
                param,
                Ty::int().kind().clone(),
                Ty::int().kind().clone()
            )
            .is_none()
        );

        let reg_types = HashMap::from([
            (0, ty(Ty::int().kind().clone())),
            (1, ty(Ty::int().kind().clone())),
            (2, ty(Ty::int().kind().clone())),
        ]);
        let ones = |_: Reg| Some(Const::Int(1));
        let raising = MirInstr::BinOp {
            op: InfixOp::Add,
            dest: Reg(2),
            a: Reg(0),
            b: Reg(1),
            resolved: None,
            raises: Some(Raises {
                ty: ty(Ty::int().kind().clone()),
                flag: Reg(3),
                error: ErrorSlot::Var(0),
            }),
            refined_bound: None,
            fastmath: None,
        };
        assert!(raising.folded_constant(ones, &reg_types, &none).is_none());
        let dunder = MirInstr::BinOp {
            op: InfixOp::Add,
            dest: Reg(2),
            a: Reg(0),
            b: Reg(1),
            resolved: Some(SymbolRef::new("Int.__add__")),
            raises: None,
            refined_bound: None,
            fastmath: None,
        };
        assert!(dunder.folded_constant(ones, &reg_types, &none).is_none());
    }

    #[test]
    fn folded_constant_reads_a_storage_register_as_its_vector() {
        use mojito_types::ct::CtLane;
        let storage = |dtype| mojito_types::types::kgen_simd_ty(dtype, 1).kind().clone();
        assert!(matches!(
            fold_binary(
                InfixOp::Add,
                Const::Int(2),
                Const::Int(3),
                storage(Dtype::Int),
                storage(Dtype::Int)
            ),
            Some(Const::Int(5))
        ));
        assert!(matches!(
            fold_binary(
                InfixOp::Lt,
                Const::Int(2),
                Const::Int(3),
                storage(Dtype::Int),
                storage(Dtype::Bool)
            ),
            Some(Const::Value(CtValue::Simd { dtype: Dtype::Bool, lanes }))
                if lanes == [CtLane::Bool(true)]
        ));
        // A `SIMD` created from a constant storage is that constant, and a
        // constant `SIMD`'s storage its value at the storage type.
        let int32 = mojito_types::types::canonical_simd_ty(Dtype::Int32, 1);
        let reg_types = HashMap::from([(0, mojito_types::types::storage_ty(&int32)), (1, int32)]);
        let eleven = || {
            Some(Const::Value(CtValue::Simd {
                dtype: Dtype::Int32,
                lanes: vec![CtLane::Int(11)],
            }))
        };
        let none = MirDeclarations::default();
        let is_eleven = |folded: Option<Const>| {
            matches!(folded, Some(Const::Value(CtValue::Simd { dtype: Dtype::Int32, lanes }))
                if lanes == [CtLane::Int(11)])
        };
        let create = MirInstr::MakeStruct {
            dest: Reg(1),
            fields: vec![Reg(0)],
        };
        assert!(is_eleven(create.folded_constant(
            |_| eleven(),
            &reg_types,
            &none
        )));
        let extract = MirInstr::GetField {
            dest: Reg(0),
            base: Reg(1),
            field: mojito_types::ct::MLIR_VALUE_FIELD.to_string(),
        };
        assert!(is_eleven(extract.folded_constant(
            |_| eleven(),
            &reg_types,
            &none
        )));
    }

    #[test]
    fn folded_constant_materializes_only_what_the_vm_computes_alike() {
        use mojito_common::literal::IntLiteral;
        use mojito_types::ct::CtLane;
        let none = MirDeclarations::default();
        let ty = |kind| Ty::new(kind);
        let literal = int_literal;
        let materialize = |target: TyKind| {
            let reg_types = HashMap::from([
                (
                    0,
                    ty(
                        mojito_types::types::Ty::int_literal_at(mojito_types::types::TyArg::value(
                            mojito_types::ct::CtValue::PopIntLiteral(0.into()),
                        ))
                        .kind()
                        .clone(),
                    ),
                ),
                (1, ty(target.clone())),
            ]);
            MirInstr::MaterializeLiteral {
                dest: Reg(1),
                value: Reg(0),
                target: ty(target),
            }
            .folded_constant(
                |_| {
                    Some(Const::IntLiteral(
                        IntLiteral::from(1i64).shl(&IntLiteral::from(63i64))?,
                    ))
                },
                &reg_types,
                &none,
            )
        };
        // A literal converts at a `!kgen.simd` storage only, as
        // `#pop.int_literal_convert` is typed.
        let storage = mojito_types::types::storage_ty;
        assert!(matches!(
            materialize(storage(&Ty::int()).kind().clone()),
            Some(Const::Int(i64::MIN))
        ));
        assert!(matches!(
            materialize(storage(&Ty::uint()).kind().clone()),
            Some(Const::Value(CtValue::UInt(value))) if value == 1 << 63
        ));
        assert!(materialize(Ty::int().kind().clone()).is_none());

        let lane = |dtype| mojito_types::types::kgen_simd_ty(dtype, 1);
        let materialize_into = |literal: Const, source: TyKind, target: Ty| {
            let reg_types = HashMap::from([(0, ty(source)), (1, target.clone())]);
            MirInstr::MaterializeLiteral {
                dest: Reg(1),
                value: Reg(0),
                target,
            }
            .folded_constant(|_| Some(literal.clone()), &reg_types, &none)
        };
        let simd = |dtype, lane| {
            Const::Value(CtValue::Simd {
                dtype,
                lanes: vec![lane],
            })
        };
        let into_lane = |value: i64, dtype| {
            materialize_into(
                literal(value),
                mojito_types::types::Ty::int_literal_at(mojito_types::types::TyArg::value(
                    mojito_types::ct::CtValue::PopIntLiteral(0.into()),
                ))
                .kind()
                .clone(),
                lane(dtype),
            )
        };
        assert!(matches!(
            (into_lane(250, Dtype::UInt8), simd(Dtype::UInt8, CtLane::Int(250))),
            (Some(Const::Value(a)), Const::Value(b)) if a == b
        ));
        assert!(matches!(
            (into_lane(300, Dtype::UInt8), simd(Dtype::UInt8, CtLane::Int(44))),
            (Some(Const::Value(a)), Const::Value(b)) if a == b
        ));
        assert!(matches!(
            materialize_into(
                literal(-1),
                mojito_types::types::Ty::int_literal_at(mojito_types::types::TyArg::value(
                    mojito_types::ct::CtValue::PopIntLiteral(0.into())
                ))
                .kind()
                .clone(),
                storage(&Ty::uint())
            ),
            Some(Const::Value(CtValue::UInt(u64::MAX)))
        ));
        let tenth =
            mojito_common::literal::FloatLiteral::parse_decimal("0.1").expect("decimal literal");
        assert!(matches!(
            materialize_into(
                Const::FloatLiteral(tenth),
                mojito_types::types::Ty::float_literal_at(mojito_types::types::TyArg::value(mojito_types::ct::CtValue::PopFloatLiteral(mojito_common::literal::FloatLiteral::from_int(&0.into())))).kind().clone(),
                lane(Dtype::Float32)
            ),
            Some(Const::Value(CtValue::Simd { lanes, .. }))
                if lanes == [CtLane::Float(f64::from(0.1f32).to_bits())]
        ));
        assert!(matches!(
            (into_lane(2, Dtype::Bool), simd(Dtype::Bool, CtLane::Bool(true))),
            (Some(Const::Value(a)), Const::Value(b)) if a == b
        ));
        assert!(into_lane(1, Dtype::Int32).is_some());
        assert!(
            materialize_into(
                literal(1),
                mojito_types::types::Ty::int_literal_at(mojito_types::types::TyArg::value(
                    mojito_types::ct::CtValue::PopIntLiteral(0.into())
                ))
                .kind()
                .clone(),
                mojito_types::types::canonical_simd_ty(Dtype::Int32, 4)
            )
            .is_none()
        );
    }

    #[test]
    fn folded_arithmetic_computes_only_what_the_vm_computes_alike() {
        use mojito_types::ct::CtLane;
        let none = MirDeclarations::default();
        let ty = |kind| Ty::new(kind);
        let binary = fold_binary;
        let literal = int_literal;
        let lane = |dtype| mojito_types::types::canonical_simd_ty(dtype, 1);
        let simd = |dtype, lane| {
            Const::Value(CtValue::Simd {
                dtype,
                lanes: vec![lane],
            })
        };
        let uint = Const::Value(CtValue::UInt(1));
        assert!(matches!(
            binary(
                InfixOp::Add,
                uint.clone(),
                uint.clone(),
                Ty::uint().kind().clone(),
                Ty::uint().kind().clone()
            ),
            Some(Const::Value(CtValue::UInt(2)))
        ));
        assert!(
            binary(
                InfixOp::FloorDiv,
                Const::Value(CtValue::UInt(7)),
                Const::Value(CtValue::UInt(0)),
                Ty::uint().kind().clone(),
                Ty::uint().kind().clone()
            )
            .is_none()
        );

        let lanes = |op, a: Const, b: Const, operand: Ty, dest: Ty| {
            let right = match &b {
                Const::IntLiteral(_) => ty(mojito_types::types::Ty::int_literal_at(
                    mojito_types::types::TyArg::value(mojito_types::ct::CtValue::PopIntLiteral(
                        0.into(),
                    )),
                )
                .kind()
                .clone()),
                Const::FloatLiteral(_) => ty(mojito_types::types::Ty::float_literal_at(
                    mojito_types::types::TyArg::value(mojito_types::ct::CtValue::PopFloatLiteral(
                        mojito_common::literal::FloatLiteral::from_int(&0.into()),
                    )),
                )
                .kind()
                .clone()),
                _ => operand.clone(),
            };
            let reg_types = HashMap::from([(0, operand), (1, right), (2, dest)]);
            MirInstr::BinOp {
                op,
                dest: Reg(2),
                a: Reg(0),
                b: Reg(1),
                resolved: None,
                raises: None,
                refined_bound: None,
                fastmath: None,
            }
            .folded_constant(
                |reg| [a.clone(), b.clone()].get(reg.0 as usize).cloned(),
                &reg_types,
                &none,
            )
        };
        let byte = |value| simd(Dtype::UInt8, CtLane::Int(value));
        assert!(matches!(
            lanes(InfixOp::Add, byte(250), byte(10), lane(Dtype::UInt8), lane(Dtype::UInt8)),
            Some(Const::Value(CtValue::Simd { lanes, .. })) if lanes == [CtLane::Int(4)]
        ));
        // A lane beside a literal is no `binary` the VM runs.
        assert!(
            lanes(
                InfixOp::Add,
                byte(250),
                literal(10),
                lane(Dtype::UInt8),
                lane(Dtype::UInt8)
            )
            .is_none()
        );
        // `pop.floordiv` by a zero lane is undefined: `SIMD.__floordiv__`
        // masks it before the op.
        assert!(
            lanes(
                InfixOp::FloorDiv,
                byte(7),
                byte(0),
                lane(Dtype::UInt8),
                lane(Dtype::UInt8)
            )
            .is_none()
        );
        assert!(matches!(
            lanes(InfixOp::Lt, byte(3), byte(4), lane(Dtype::UInt8), lane(Dtype::Bool)),
            Some(Const::Value(CtValue::Simd { dtype: Dtype::Bool, lanes }))
                if lanes == [CtLane::Bool(true)]
        ));
        assert!(
            lanes(
                InfixOp::Lt,
                byte(3),
                byte(4),
                lane(Dtype::UInt8),
                ty(Ty::bool().kind().clone())
            )
            .is_none()
        );
        // A shift masks its amount to the lane width, as the VM's does.
        assert!(matches!(
            lanes(
                InfixOp::Shl,
                byte(1),
                byte(9),
                lane(Dtype::UInt8),
                lane(Dtype::UInt8)
            ),
            Some(Const::Value(CtValue::Simd { lanes, .. })) if lanes == [CtLane::Int(2)]
        ));
        let single = |value: f64| simd(Dtype::Float32, CtLane::Float(value.to_bits()));
        assert!(matches!(
            lanes(
                InfixOp::Mul,
                single(1.5),
                single(2.0),
                lane(Dtype::Float32),
                lane(Dtype::Float32)
            ),
            Some(Const::Value(CtValue::Simd { lanes, .. }))
                if lanes == [CtLane::Float(3.0f64.to_bits())]
        ));
        // Float lanes take `//`, as the VM's `pop.floordiv` does.
        assert!(matches!(
            lanes(
                InfixOp::FloorDiv,
                single(7.5),
                single(2.0),
                lane(Dtype::Float32),
                lane(Dtype::Float32)
            ),
            Some(Const::Value(CtValue::Simd { lanes, .. }))
                if lanes == [CtLane::Float(3.0f64.to_bits())]
        ));

        let make = |width: i64| {
            let target = mojito_types::types::canonical_simd_ty(Dtype::UInt8, width);
            let reg_types = HashMap::from([
                (0, mojito_types::types::kgen_simd_ty(Dtype::UInt8, 1)),
                (1, target),
            ]);
            let byte = Const::Value(CtValue::Simd {
                dtype: Dtype::UInt8,
                lanes: vec![CtLane::Int(7)],
            });
            MirInstr::MakeSimd {
                dest: Reg(1),
                dtype: mojito_types::types::SimdDtype::Known(Dtype::UInt8),
                width: mojito_types::types::SimdWidth::Known(width),
                elems: vec![Reg(0); width as usize],
            }
            .folded_constant(|_| Some(byte.clone()), &reg_types, &none)
            .and_then(|folded| match folded {
                Const::Value(CtValue::Simd { lanes, .. }) => Some(lanes),
                _ => None,
            })
        };
        assert_eq!(make(1), Some(vec![CtLane::Int(7)]));
        assert_eq!(make(4), Some(vec![CtLane::Int(7); 4]));
        let reg_types = HashMap::from([
            (0, ty(Ty::uint().kind().clone())),
            (1, ty(Ty::uint().kind().clone())),
        ]);
        assert!(matches!(
            MirInstr::CopyValue {
                dest: Reg(1),
                value: Reg(0),
                constructor: None,
            }
            .folded_constant(|_| Some(uint.clone()), &reg_types, &none),
            Some(Const::Value(CtValue::UInt(1)))
        ));
    }

    #[test]
    fn folded_constant_folds_a_self_comparison_of_int_like_values() {
        use mojito_types::ct::CtLane;
        use mojito_types::types::{SimdDtype, SimdWidth};
        let simd = |dtype, width| Ty::simd(SimdDtype::Known(dtype), SimdWidth::Known(width));

        let compare = |op, operand: Ty, dest: Ty| {
            let reg_types = HashMap::from([(0, operand), (1, dest)]);
            MirInstr::BinOp {
                op,
                dest: Reg(1),
                a: Reg(0),
                b: Reg(0),
                resolved: None,
                raises: None,
                refined_bound: None,
                fastmath: None,
            }
            .folded_constant(|_| None, &reg_types, &MirDeclarations::default())
        };
        for (op, holds) in [
            (InfixOp::Lt, false),
            (InfixOp::Gt, false),
            (InfixOp::Ne, false),
            (InfixOp::Le, true),
            (InfixOp::Ge, true),
            (InfixOp::Eq, true),
        ] {
            for operand in [Ty::int(), Ty::uint(), Ty::bool()] {
                assert!(matches!(
                    compare(op, operand, Ty::bool()),
                    Some(Const::Bool(value)) if value == holds
                ));
            }
            assert!(matches!(
                compare(op, simd(Dtype::Int32, 4), simd(Dtype::Bool, 4)),
                Some(Const::Value(CtValue::Simd { dtype: Dtype::Bool, lanes }))
                    if lanes == vec![CtLane::Bool(holds); 4]
            ));
            assert!(compare(op, Ty::float64(), Ty::bool()).is_none());
            assert!(compare(op, simd(Dtype::Float32, 4), simd(Dtype::Bool, 4)).is_none());
        }
        assert!(compare(InfixOp::Add, Ty::int(), Ty::int()).is_none());
    }

    #[test]
    fn folded_constant_folds_lane_splats() {
        use mojito_common::literal::IntLiteral;
        use mojito_types::ct::CtLane;
        use mojito_types::types::{canonical_simd_ty, kgen_simd_ty};
        let none = MirDeclarations::default();
        let byte = |value| {
            Const::Value(CtValue::Simd {
                dtype: Dtype::UInt8,
                lanes: vec![CtLane::Int(value)],
            })
        };
        let splat = |element: Const, source: Ty, dtype, width: i64| {
            let reg_types = HashMap::from([(0, source), (1, kgen_simd_ty(dtype, width))]);
            MirInstr::MakeSimd {
                dest: Reg(1),
                dtype: mojito_types::types::SimdDtype::Known(dtype),
                width: mojito_types::types::SimdWidth::Known(width),
                elems: vec![Reg(0)],
            }
            .folded_constant(|_| Some(element.clone()), &reg_types, &none)
        };
        let lanes_of = |folded: Option<Const>| match folded {
            Some(Const::Value(CtValue::Simd { lanes, .. })) => Some(lanes),
            _ => None,
        };
        let uint8 = kgen_simd_ty(Dtype::UInt8, 1);
        assert_eq!(
            lanes_of(splat(byte(7), uint8.clone(), Dtype::UInt8, 4)),
            Some(vec![CtLane::Int(7); 4])
        );
        // The element is a lane scalar of the vector's dtype, as
        // `pop.simd.splat` takes one: another dtype, a literal, or an
        // `Int` folds nothing.
        assert!(splat(byte(7), uint8, Dtype::Int8, 4).is_none());
        assert!(
            splat(
                Const::IntLiteral(IntLiteral::from(300)),
                Ty::int_literal_of(&0.into()),
                Dtype::UInt8,
                4
            )
            .is_none()
        );
        assert!(splat(Const::Int(300), Ty::int(), Dtype::UInt8, 1).is_none());
        assert_eq!(
            lanes_of(splat(Const::Bool(true), Ty::bool(), Dtype::Bool, 4)),
            Some(vec![CtLane::Bool(true); 4])
        );

        let quad = canonical_simd_ty(Dtype::Int32, 4);
        let ones = Const::Value(CtValue::Simd {
            dtype: Dtype::Int32,
            lanes: vec![CtLane::Int(1); 4],
        });
        let twos = Const::Value(CtValue::Simd {
            dtype: Dtype::Int32,
            lanes: vec![CtLane::Int(2); 4],
        });
        let reg_types = HashMap::from([(0, quad.clone()), (1, quad.clone()), (2, quad)]);
        let sum = MirInstr::BinOp {
            op: InfixOp::Add,
            dest: Reg(2),
            a: Reg(0),
            b: Reg(1),
            resolved: None,
            raises: None,
            refined_bound: None,
            fastmath: None,
        }
        .folded_constant(
            |reg| [ones.clone(), twos.clone()].get(reg.0 as usize).cloned(),
            &reg_types,
            &none,
        );
        assert_eq!(lanes_of(sum), Some(vec![CtLane::Int(3); 4]));
        assert!(const_ct_value(&ones, &canonical_simd_ty(Dtype::Int32, 2)).is_none());
    }

    #[test]
    fn folded_constant_converts_a_literal_at_a_vector_storage() {
        use mojito_common::literal::{FloatLiteral, IntLiteral};
        use mojito_types::ct::CtLane;
        use mojito_types::types::{canonical_simd_ty, storage_ty};
        let none = MirDeclarations::default();
        let convert = |literal: Const, source: Ty, dtype, width: i64| {
            let target = storage_ty(&canonical_simd_ty(dtype, width));
            let reg_types = HashMap::from([(0, source), (1, target.clone())]);
            MirInstr::MaterializeLiteral {
                dest: Reg(1),
                value: Reg(0),
                target,
            }
            .folded_constant(|_| Some(literal.clone()), &reg_types, &none)
        };
        let lanes_of = |folded: Option<Const>| match folded {
            Some(Const::Value(CtValue::Simd { lanes, .. })) => Some(lanes),
            _ => None,
        };
        let int = |value: i64| Const::IntLiteral(IntLiteral::from(value));
        assert_eq!(
            lanes_of(convert(
                int(300),
                Ty::int_literal_of(&0.into()),
                Dtype::UInt8,
                4
            )),
            Some(vec![CtLane::Int(44); 4])
        );
        let tenth = FloatLiteral::parse_decimal("0.1").expect("decimal literal");
        assert_eq!(
            lanes_of(convert(
                Const::FloatLiteral(tenth),
                Ty::float_literal_of(&mojito_common::literal::FloatLiteral::from_int(&0.into())),
                Dtype::Float32,
                8
            )),
            Some(vec![CtLane::Float(f64::from(0.1f32).to_bits()); 8])
        );
        assert_eq!(
            lanes_of(convert(
                int(-1),
                Ty::int_literal_of(&0.into()),
                Dtype::Bool,
                4
            )),
            Some(vec![CtLane::Bool(true); 4])
        );
    }

    #[test]
    fn folded_constant_folds_per_lane_construction() {
        use mojito_common::literal::IntLiteral;
        use mojito_types::ct::CtLane;
        use mojito_types::types::kgen_simd_ty;
        let none = MirDeclarations::default();
        let make = |elements: Vec<(Option<Const>, Ty)>, dtype, width: i64| {
            let dest = elements.len() as u32;
            let mut reg_types: HashMap<u32, Ty> = (0..dest)
                .zip(elements.iter().map(|(_, ty)| ty.clone()))
                .collect();
            reg_types.insert(dest, kgen_simd_ty(dtype, width));
            let folded = MirInstr::MakeSimd {
                dest: Reg(dest),
                dtype: mojito_types::types::SimdDtype::Known(dtype),
                width: mojito_types::types::SimdWidth::Known(width),
                elems: (0..dest).map(Reg).collect(),
            }
            .folded_constant(
                |reg| elements.get(reg.0 as usize).and_then(|(c, _)| c.clone()),
                &reg_types,
                &none,
            );
            match folded {
                Some(Const::Value(CtValue::Simd { lanes, .. })) => Some(lanes),
                _ => None,
            }
        };
        let lane = |dtype, lane: CtLane| {
            (
                Some(Const::Value(CtValue::Simd {
                    dtype,
                    lanes: vec![lane],
                })),
                kgen_simd_ty(dtype, 1),
            )
        };
        let ints = |dtype, values: &[i128]| -> Vec<(Option<Const>, Ty)> {
            values
                .iter()
                .map(|value| lane(dtype, CtLane::Int(*value)))
                .collect()
        };
        assert_eq!(
            make(ints(Dtype::Int32, &[1, 2, 3, 4]), Dtype::Int32, 4),
            Some((1..=4).map(CtLane::Int).collect())
        );
        let floats = vec![
            lane(Dtype::Float32, CtLane::Float(f64::from(0.1f32).to_bits())),
            lane(Dtype::Float32, CtLane::Float(1f64.to_bits())),
        ];
        assert_eq!(
            make(floats, Dtype::Float32, 2),
            Some(vec![
                CtLane::Float(f64::from(0.1f32).to_bits()),
                CtLane::Float(1f64.to_bits())
            ])
        );
        assert_eq!(
            make(
                vec![
                    (Some(Const::Bool(true)), Ty::bool()),
                    (Some(Const::Bool(false)), Ty::bool())
                ],
                Dtype::Bool,
                2
            ),
            Some(vec![CtLane::Bool(true), CtLane::Bool(false)])
        );
        let mut mixed = ints(Dtype::Int32, &[7, 2]);
        mixed[1] = lane(Dtype::UInt8, CtLane::Int(2));
        assert!(make(mixed, Dtype::Int32, 2).is_none());
        let mut literal = ints(Dtype::Int32, &[7, 2]);
        literal[1] = (
            Some(Const::IntLiteral(IntLiteral::from(2))),
            Ty::int_literal_of(&0.into()),
        );
        assert!(make(literal, Dtype::Int32, 2).is_none());
        assert!(make(ints(Dtype::Int32, &[1, 2, 3]), Dtype::Int32, 4).is_none());
        let mut unknown = ints(Dtype::Int32, &[1, 2]);
        unknown[1].0 = None;
        assert!(make(unknown, Dtype::Int32, 2).is_none());
    }

    #[test]
    fn folded_constant_folds_scalar_conversions() {
        use mojito_common::literal::IntLiteral;
        let none = MirDeclarations::default();
        let conversion = |target: ScalarConversion, operand: Const, source| {
            let reg_types = HashMap::from([(0, Ty::new(source)), (1, target.ty())]);
            MirInstr::ScalarCast {
                dest: Reg(1),
                value: Reg(0),
                target,
            }
            .folded_constant(|_| Some(operand.clone()), &reg_types, &none)
        };
        assert!(matches!(
            conversion(
                ScalarConversion::UInt,
                Const::Int(7),
                Ty::int().kind().clone()
            ),
            Some(Const::Value(CtValue::UInt(7)))
        ));
        assert!(matches!(
            conversion(
                ScalarConversion::Bool,
                Const::IntLiteral(IntLiteral::from(1)),
                mojito_types::types::Ty::int_literal_at(mojito_types::types::TyArg::value(
                    mojito_types::ct::CtValue::PopIntLiteral(0.into())
                ))
                .kind()
                .clone()
            ),
            Some(Const::Bool(true))
        ));
        assert!(
            conversion(
                ScalarConversion::Int,
                Const::Float(1e30),
                Ty::float64().kind().clone()
            )
            .is_none()
        );
    }

    #[test]
    fn tuple_storage_drop_runs_no_code_but_a_runtime_pack_drop_does() {
        let declarations = MirDeclarations::default();
        let noisy: Ty = TyKind::Struct(SymbolRef::new("Noisy"), Vec::new()).into();
        assert!(!declarations.drop_runs_no_code(&noisy));
        assert!(declarations.drop_runs_no_code(&TyKind::Tuple(vec![noisy.clone()]).into()));
        assert!(!declarations.drop_runs_no_code(&TyKind::RuntimePack(vec![noisy]).into()));
    }

    #[test]
    fn a_binder_drop_runs_no_code_only_under_a_trivial_register_passable_bound() {
        let declarations = MirDeclarations::default();
        let binder = |bound: &str| -> Ty {
            TyKind::Param {
                binder: mojito_types::param_expr::ParamRef::unbound("T"),
                bounds: vec![bound.to_string()],
                callable_bound: None,
                trait_param: None,
            }
            .into()
        };
        assert!(
            declarations.drop_runs_no_code(&binder(LangItem::TrivialRegisterPassable.linked()))
        );
        assert!(!declarations.drop_runs_no_code(&binder(LangItem::RegisterPassable.linked())));
        assert!(!declarations.drop_runs_no_code(&binder("Movable")));
    }
}
