//! The lifetime scan: the per-place init/move lattice (`Own`, `Key`,
//! `Node`) and the flow-sensitive `analyze_lifetimes` driver, which checks
//! moves and interior origins in one walk.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
pub(super) use mojito_mir::mir::move_lattice::{
    Key, Node, Own, field_needs_drop, join_states, may_alias_owned_storage, place_display,
    place_path,
};
use mojito_mir::mir::{OperandAddresses, Signature, operand_addresses};

/// The per-function facts the move walk reads beside the instructions.
pub(super) struct MoveContext {
    /// Each `MakeRef` handle naming a reference parameter's whole referent,
    /// by register: a `WriteRef` or `ReadRef` carries only the register, so
    /// the parameter it writes back or reads is recovered here.
    refills: HashMap<u32, VarId>,
    /// Each reference slot holding a call operand awaiting its setup read,
    /// with the owner places its setup loans name: the read through the slot
    /// reads them, so an owner moved between the operand and its call's setup
    /// is used after its move.
    setup_owners: HashMap<VarId, Vec<MirPlace>>,
    /// Each local bound to a reference into a borrowed parameter's place
    /// (a closure body's capture of its storage's field): the caller's
    /// storage, which a move through the local must refill by every exit,
    /// as a reference parameter's.
    caller_aliases: HashSet<VarId>,
    /// Each register a direct call, method call, or checked subscript takes
    /// as an operand, the receiver included, or a variadic pack collects
    /// for one.
    call_operands: HashSet<u32>,
    /// The storage each call operand addresses.
    addresses: OperandAddresses,
    /// The place each `ref.make` addresses, by the register it defines: a
    /// variadic pack's element is read where the pack is formed.
    made_refs: HashMap<u32, MirPlace>,
    /// The function's `mut` and `ref` parameters, whose storage is the
    /// caller's.
    reference_parameters: HashSet<VarId>,
    /// The function's `deinit` parameters.
    deinit_parameters: HashSet<VarId>,
}

/// How an instruction touches a place: a whole-value *read* (using the subtree),
/// or a write, whose *structural* check is on the parent (the parent must merely
/// be initialized, not wholly moved — so reinitializing a moved `p.a` is fine).
pub(super) enum Touch {
    Read,
    Write { parent: Vec<Key> },
}

/// The places an instruction *reads* or structurally touches (for reporting),
/// each with the register whose span points at the offending source. Moves and
/// definitions are applied separately by [`apply_effects`].
pub(super) fn place_uses(
    i: &MirInstr,
    context: &MoveContext,
) -> Vec<(VarId, Vec<Key>, Touch, Reg)> {
    match i {
        // A read through a reference parameter's own handle reads the whole
        // referent.
        MirInstr::ReadRef { dest, reference } => context
            .refills
            .get(&reference.0)
            .map(|var| (*var, Vec::new(), Touch::Read, *dest))
            .into_iter()
            .collect(),
        MirInstr::EstablishLoans { loans, marker, .. } => loans
            .iter()
            .map(|loan| {
                (
                    loan.place.root,
                    place_path(&loan.place),
                    Touch::Read,
                    *marker,
                )
            })
            .collect(),
        // A whole-variable read/borrow (a bare `x`) or move (`x^`): reads the
        // whole variable first.
        MirInstr::UseVar { dest, var, .. } => vec![(*var, Vec::new(), Touch::Read, *dest)],
        // A place read (`p.a`, a read-modify-write load) or a partial move
        // (`p.a^`): reads that specific sub-place.
        MirInstr::LoadPlace { dest, place } | MirInstr::MovePlace { dest, place } => {
            let owners = place
                .through
                .and_then(|through| context.setup_owners.get(&through))
                .into_iter()
                .flatten()
                .map(|owner| (owner.root, place_path(owner), Touch::Read, *dest));
            std::iter::once((place.root, place_path(place), Touch::Read, *dest))
                .chain(owners)
                .collect()
        }
        // A `deinit`-receiver call consuming a part of its receiver reads
        // that part, as upstream's `checkConsume` requires it live.
        MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } => i
            .consumed_receiver(&context.addresses)
            .filter(|place| !place.is_whole_root())
            .zip(i.method_receiver())
            .map(|(place, recv)| (place.root, place_path(place), Touch::Read, recv))
            .into_iter()
            .collect(),
        // A call of a method passes its receiver as operand 0.
        MirInstr::Call { args, .. } => i
            .consumed_receiver(&context.addresses)
            .filter(|place| !place.is_whole_root())
            .zip(args.first())
            .map(|(place, recv)| (place.root, place_path(place), Touch::Read, *recv))
            .into_iter()
            .collect(),
        MirInstr::DropPlace { place, .. } | MirInstr::MarkDestroyed { place } => {
            vec![(place.root, place_path(place), Touch::Read, Reg(0))]
        }
        // A call's by-address operand reads the storage it addresses, as
        // upstream's call checks a `read` or `mut` argument initialized.
        MirInstr::MakeRef { dest, place } if context.call_operands.contains(&dest.0) => {
            vec![(place.root, place_path(place), Touch::Read, *dest)]
        }
        MirInstr::MakeClosure { dest, captures, .. } => captures
            .iter()
            .map(|capture| {
                (
                    capture.place.root,
                    place_path(&capture.place),
                    Touch::Read,
                    *dest,
                )
            })
            .collect(),
        // A place write `p…​.f = e`: the *parent* place must be initialized (the
        // field itself is being overwritten, so it need not be). A statically
        // selected private Tuple element has the same independent-place
        // semantics. A dynamic-index write keeps the whole chain as the parent.
        MirInstr::Store { place, src } => {
            let path = place_path(place);
            let mut parent = path.clone();
            if matches!(
                place.steps().next_back(),
                Some(Proj::Field(_) | Proj::ConstIndex(_))
            ) {
                parent.pop(); // drop the final sub-place — check its parent
            }
            vec![(place.root, path, Touch::Write { parent }, *src)]
        }
        MirInstr::StoreRef { place, reference } => {
            let path = place_path(place);
            let mut parent = path.clone();
            if matches!(
                place.steps().next_back(),
                Some(Proj::Field(_) | Proj::ConstIndex(_))
            ) {
                parent.pop();
            }
            vec![(place.root, path, Touch::Write { parent }, *reference)]
        }
        // Marking a place initialized writes it without a value: its parent
        // must hold a value, as for a store.
        MirInstr::MarkInitialized { place } => {
            let path = place_path(place);
            let mut parent = path.clone();
            if matches!(
                place.steps().next_back(),
                Some(Proj::Field(_) | Proj::ConstIndex(_))
            ) {
                parent.pop();
            }
            vec![(place.root, path, Touch::Write { parent }, Reg(0))]
        }
        // A subscript set reads the storage its receiver operand addresses.
        MirInstr::MultiSet { value, .. } => context
            .addresses
            .operands(i)
            .receiver
            .into_iter()
            .map(|place| (place.root, place_path(place), Touch::Read, *value))
            .collect(),
        _ => Vec::new(),
    }
}

/// Apply an instruction's move/def effects to a place-tree state (no reporting):
/// a `DefVar` (re)initializes a whole variable, a `^` transfer moves one, a
/// partial move `p.a^` moves that sub-place, and a field store reinitializes the
/// written field.
pub(super) fn apply_effects(state: &mut [Node], i: &MirInstr, context: &MoveContext) {
    match i {
        // A whole write through a reference parameter's own handle puts a
        // value back into the caller's storage.
        MirInstr::WriteRef { reference, .. } => {
            if let Some(var) = context.refills.get(&reference.0) {
                state[*var as usize].do_def(&[]);
            }
        }
        MirInstr::DefVar { var, .. } => state[*var as usize].do_def(&[]),
        MirInstr::UseVar { var, mode, .. } if mode.moves() => state[*var as usize].do_move(&[]),
        MirInstr::MovePlace { place, .. } => {
            state[place.root as usize].do_move(&place_path(place));
        }
        // A `deinit` parameter's or pack's end before the exit.
        MirInstr::ConsumeVar { var } => state[*var as usize].do_move(&[]),
        // A `deinit`-receiver call consumes its receiver place, as
        // upstream's call consumes its `DeinitMem` operand.
        MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } | MirInstr::Call { .. } => {
            if let Some(place) = i.consumed_receiver(&context.addresses) {
                state[place.root as usize].do_move(&place_path(place));
            }
        }
        MirInstr::DropPlace { place, .. } | MirInstr::MarkDestroyed { place } => {
            state[place.root as usize].do_move(&place_path(place));
        }
        // A field or statically selected private Tuple-element store
        // reinitializes exactly that sub-place. A dynamic-index store cannot
        // precisely reinitialize one element, so it remains conservative.
        MirInstr::Store { place, .. } | MirInstr::StoreRef { place, .. }
            if matches!(
                place.steps().next_back(),
                Some(Proj::Field(_) | Proj::ConstIndex(_))
            ) =>
        {
            state[place.root as usize].do_def(&place_path(place));
        }
        // A place marked initialized holds a value from here on, whatever
        // storage lies behind it (upstream's `lit.ownership.mark_initialized`).
        MirInstr::MarkInitialized { place } => {
            state[place.root as usize].do_def(&place_path(place));
        }
        _ => {}
    }
}

/// Scan one function body's lifetimes as upstream's `UninitializedValueScan`
/// scans them, carrying `TrackedAndInteriorLiveness`: each variable's
/// move/init place-tree and the interior-origin generations its references
/// carry, checked together in walk order.
///
/// Moves are field-sensitive (partial moves): a value transferred with `^`
/// — whole (`x^`) or a field (`p.a^`) — may not be read again on that path,
/// but a disjoint sibling (`p.b`) stays usable. A use through a reference
/// whose interior origin a container mutation invalidated on any path to
/// it is rejected.
///
/// A structured body is walked by the region walk (`region_walk.rs`): an
/// `if` joins its arms, a `match` case starts from the states its
/// predecessors' `match.next` left, and a loop iterates its body until the
/// state its `continue`s carry back stops changing, the states at its
/// `break`s being its live-out. A `break`/`continue` reaches the loop it
/// names after the `finally` copies MIR lowering put before it. `try`
/// regions are walked with the precise raise-point rule: an `except` arm
/// starts from the join of the states at every raise naming its `try`,
/// each raising call's in its error region included, so a value consumed before a raising call is
/// uninitialized there while one consumed after the last raise is not.
///
/// A field moved out of a value must be written back before any other part
/// of the value is used, before the variable is redefined, and before the
/// function exits; a `deinit` parameter's direct fields are exempt because
/// each is destroyed on its own.
pub(super) fn analyze_lifetimes(
    f: &MirFunction,
    signature: Signature,
    declarations: &MirDeclarations,
) -> Result<(), OwnershipError> {
    scan_lifetimes(f, signature, declarations, Checks::All)
}

/// [`analyze_lifetimes`]' interior half alone, for a function whose moves
/// the dialects' port of the scan checked
/// (`mojito_dialect::transforms::check_lifetimes`).
pub(super) fn analyze_interior(
    f: &MirFunction,
    signature: Signature,
    declarations: &MirDeclarations,
) -> Result<(), OwnershipError> {
    scan_lifetimes(f, signature, declarations, Checks::Interior)
}

/// Replay one function body's move states from `entry`, handing `observer`
/// the state that reaches each instruction, before its effects, exactly once.
/// A `finally` body is observed from the join of every channel entering it.
pub(super) fn observe_move_states(
    f: &MirFunction,
    signature: Signature,
    declarations: &MirDeclarations,
    entry: Vec<Node>,
    observer: &mut impl FnMut(&[Node], &MirInstr),
) -> Result<(), OwnershipError> {
    let scan = LifetimeScan {
        f,
        context: move_context(f, signature, declarations),
        interior: BTreeMap::new(),
    };
    let entry = LifetimeState {
        moves: entry,
        interior: InteriorState::default(),
    };
    let mut observe = |state: &LifetimeState, instr: &MirInstr| -> Result<(), OwnershipError> {
        observer(&state.moves, instr);
        Ok(())
    };
    walk_forward(&scan, entry, &f.body, &mut observe).map(|_| ())
}

/// The span recorded for a use's register, or an empty span when the
/// instruction has none.
pub(super) fn use_span(f: &MirFunction, reg: Reg) -> mojito_common::token::SourceSpan {
    f.spans.0.get(&reg.0).map_or_else(
        || mojito_common::token::SourceSpan::new(None, (0, 0)),
        |(span, _)| span.clone(),
    )
}

/// Which of the lifetime scan's checks a walk reports.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Checks {
    /// The move checks and the interior check.
    All,
    /// The interior check alone.
    Interior,
}

/// The lifetime scan of [`analyze_lifetimes`], reporting `checks`.
fn scan_lifetimes(
    f: &MirFunction,
    signature: Signature,
    declarations: &MirDeclarations,
    checks: Checks,
) -> Result<(), OwnershipError> {
    let moves = checks == Checks::All;
    let scan = LifetimeScan {
        f,
        context: move_context(f, signature, declarations),
        interior: collect_interior_generations(&f.body),
    };
    // The entry starts every variable `Owned` — the checker guarantees definite
    // assignment before use, so this never causes a false negative for our
    // purpose (tracking transfers) and avoids a spurious "uninitialized" lattice.
    let entry = LifetimeState {
        moves: vec![Node::owned(); f.n_vars],
        interior: InteriorState::default(),
    };
    let mut check = |state: &LifetimeState, instr: &MirInstr| -> Result<(), OwnershipError> {
        if moves {
            check_instruction_uses(&state.moves, instr, f, &scan.context)?;
            if let MirInstr::DefVar { var, .. } = instr {
                check_whole_destruction(&state.moves[*var as usize], *var, f, &scan.context)?;
            }
        }
        if !scan.interior.is_empty() {
            check_interior_instruction_uses(
                &state.interior,
                instr,
                f,
                (&scan.context.addresses, &scan.context.made_refs),
            )?;
        }
        Ok(())
    };
    let flow = walk_forward(&scan, entry, &f.body, &mut check)?;
    if !moves {
        return Ok(());
    }
    // A reference parameter is the caller's storage, so it holds a whole
    // value again on each channel that leaves the function.
    for (state, raising) in [
        (&flow.normal, false),
        (&flow.exits, false),
        (&flow.raises, true),
    ] {
        for (var, node) in (0..).zip(state.iter().flat_map(|state| &state.moves)) {
            let caller_storage = scan.context.reference_parameters.contains(&var)
                || scan.context.caller_aliases.contains(&var);
            check_reference_parameter_refilled(
                node,
                var,
                f,
                &scan.context.addresses,
                raising,
                caller_storage,
            )?;
        }
    }
    // Every variable dies at the function's exit, on each channel that
    // leaves it: a value that gets there with a field moved out cannot be
    // destroyed as a whole.
    for state in [&flow.normal, &flow.exits, &flow.raises]
        .into_iter()
        .flatten()
    {
        for (var, node) in (0..).zip(&state.moves) {
            check_whole_destruction(node, var, f, &scan.context)?;
        }
    }
    Ok(())
}

/// The state one program point carries in the lifetime scan.
#[derive(Clone, PartialEq)]
struct LifetimeState {
    /// Each variable's move/init place-tree.
    moves: Vec<Node>,
    /// The interior-origin generations each reference may carry.
    interior: InteriorState,
}

/// The lifetime scan of one function: the facts its walk reads beside the
/// instructions, and the interior generations it tracks (none when the
/// body establishes no interior reference).
struct LifetimeScan<'f> {
    f: &'f MirFunction,
    context: MoveContext,
    interior: BTreeMap<u32, InteriorGeneration>,
}

impl ForwardScan for LifetimeScan<'_> {
    type State = LifetimeState;

    fn join(&self, state: &LifetimeState, other: &LifetimeState) -> LifetimeState {
        LifetimeState {
            moves: join_states(&state.moves, &other.moves),
            interior: join_interior_states(state.interior.clone(), &other.interior),
        }
    }

    fn transfer(&self, state: &mut LifetimeState, instr: &MirInstr) {
        apply_effects(&mut state.moves, instr, &self.context);
        if !self.interior.is_empty() {
            transfer_interior_instruction(
                &mut state.interior,
                instr,
                &self.interior,
                self.f,
                &self.context.addresses,
            );
        }
    }

    fn raise_seed(&self, state: &LifetimeState) -> LifetimeState {
        state.clone()
    }

    fn enters(&self, _instr: &MirInstr) -> bool {
        true
    }
}

/// Check one instruction's place uses against the current state, returning
/// the first violation: a read or write through a moved place, then a use of
/// a place beside a hole the same value carries. A further move of a sibling
/// is not a use — it widens the hole, which the end-of-life check reports.
fn check_instruction_uses(
    state: &[Node],
    instr: &MirInstr,
    f: &MirFunction,
    context: &MoveContext,
) -> Result<(), OwnershipError> {
    let widens_hole = matches!(
        instr,
        MirInstr::MovePlace { .. } | MirInstr::DropPlace { .. } | MirInstr::MarkDestroyed { .. }
    ) || instr
        .consumed_receiver(&context.addresses)
        .is_some_and(|place| !place.is_whole_root());
    for (root, path, touch, reg) in place_uses(instr, context) {
        let node = &state[root as usize];
        let (sev, blame) = match &touch {
            Touch::Read => node.read(&path),
            Touch::Write { parent } => node.base_at(parent),
        };
        if sev != Own::Owned {
            let var = place_display(&f.var_names[root as usize], &blame);
            return Err(match sev {
                Own::Moved => OwnershipError::UseAfterMove {
                    var,
                    span: use_span(f, reg),
                },
                _ => OwnershipError::ConditionallyMoved {
                    var,
                    span: use_span(f, reg),
                },
            });
        }
        if widens_hole {
            continue;
        }
        if let Some(hole) = node.disjoint_moved(&path, context.deinit_parameters.contains(&root)) {
            return Err(OwnershipError::ConsumedFieldUsedLater {
                field: place_display(&f.var_names[root as usize], &hole),
                var: f.var_names[root as usize].clone(),
                span: use_span(f, reg),
            });
        }
    }
    Ok(())
}

/// The whole-referent handles of `f`'s reference parameters, the owners
/// of its setup reference slots, and its locals aliasing a borrowed
/// parameter's place. `signature` is `f`'s.
fn move_context(
    f: &MirFunction,
    signature: Signature,
    declarations: &MirDeclarations,
) -> MoveContext {
    let parameters = |flag: &dyn Fn(usize) -> bool| -> HashSet<VarId> {
        (0..f.n_params)
            .filter(|&slot| flag(slot))
            .map(|slot| slot as VarId)
            .collect()
    };
    let mut context = MoveContext {
        refills: HashMap::new(),
        setup_owners: HashMap::new(),
        caller_aliases: HashSet::new(),
        call_operands: HashSet::new(),
        addresses: operand_addresses(f, declarations),
        made_refs: HashMap::new(),
        reference_parameters: parameters(&|slot| signature.is_ref(slot)),
        deinit_parameters: parameters(&|slot| signature.is_deinit(slot)),
    };
    for_each_instr_deep(&f.body, &mut |instr| {
        if let MirInstr::MakeRef { dest, place } = instr {
            context.made_refs.insert(dest.0, place.clone());
        }
    });
    let mut parameter_references = HashSet::new();
    for_each_instr_deep(&f.body, &mut |instr| match instr {
        MirInstr::Call { args, .. } | MirInstr::CallIndirect { args, .. } => {
            context
                .call_operands
                .extend(args.iter().map(|register| register.0));
        }
        MirInstr::MethodCall { args, .. } | MirInstr::CallParam { args, .. } => {
            context.call_operands.extend(
                instr
                    .method_receiver()
                    .iter()
                    .chain(args)
                    .map(|register| register.0),
            );
        }
        MirInstr::Index {
            base,
            index,
            call: Some(_),
            ..
        } => context.call_operands.extend([base.0, index.0]),
        MirInstr::MultiIndex { object, args, .. } => context.call_operands.extend(
            std::iter::once(object.0).chain(
                args.iter()
                    .map(|MirSubscriptArg::Index(register)| register.0),
            ),
        ),
        MirInstr::MultiSet {
            receiver,
            args,
            value,
            ..
        } => context.call_operands.extend(
            [receiver.0, value.0].into_iter().chain(
                args.iter()
                    .map(|MirSubscriptArg::Index(register)| register.0),
            ),
        ),
        MirInstr::MakeArray { elems, .. } | MirInstr::MakeRefPack { elems, .. } => {
            context
                .call_operands
                .extend(elems.iter().map(|register| register.0));
        }
        MirInstr::MakeRef { dest, place }
            if place.through.is_none()
                && (place.root as usize) < f.n_params
                && !signature.is_owned(place.root as usize) =>
        {
            parameter_references.insert(dest.0);
        }
        MirInstr::DefVar { var, src, .. }
            if *var as usize >= f.n_params && parameter_references.contains(&src.0) =>
        {
            context.caller_aliases.insert(*var);
        }
        MirInstr::MakeRef { dest, place }
            if place.is_whole_root()
                && place.through == Some(place.root)
                && context.reference_parameters.contains(&place.root) =>
        {
            context.refills.insert(dest.0, place.root);
        }
        MirInstr::EstablishLoans {
            reference, loans, ..
        } => {
            let owners = loans
                .iter()
                .filter(|loan| loan.setup)
                .map(|loan| loan.place.clone());
            context
                .setup_owners
                .entry(*reference)
                .or_default()
                .extend(owners);
        }
        _ => {}
    });
    context.setup_owners.retain(|_, owners| !owners.is_empty());
    context
}

/// Reject leaving the function with `var`, holding the caller's storage
/// (`caller_storage`: a reference parameter or a local aliasing a borrowed
/// parameter's place) — or a field of it — transferred away and not
/// written back.
fn check_reference_parameter_refilled(
    node: &Node,
    var: VarId,
    f: &MirFunction,
    addresses: &OperandAddresses,
    raising: bool,
    caller_storage: bool,
) -> Result<(), OwnershipError> {
    if !caller_storage {
        return Ok(());
    }
    let (own, path) = node.whole();
    if own == Own::Owned {
        return Ok(());
    }
    let var_name = place_display(&f.var_names[var as usize], &path);
    let span = partial_move_span(f, addresses, var, &path);
    Err(if raising {
        OwnershipError::UseAfterMove {
            var: var_name,
            span,
        }
    } else {
        OwnershipError::ReferenceParameterLeftUninitialized {
            var: var_name,
            span,
        }
    })
}

/// Reject a whole destruction or redefinition of `var` while a field of it
/// (or, for a `deinit` parameter, a field of one of its direct fields) is
/// moved out and not reinitialized.
///
/// A `deinit` parameter's direct fields are independent values: each is
/// destroyed at its own last use, so moving one out leaves no hole in the
/// receiver, while a move below a direct field still does.
fn check_whole_destruction(
    node: &Node,
    var: VarId,
    f: &MirFunction,
    context: &MoveContext,
) -> Result<(), OwnershipError> {
    let addresses = &context.addresses;
    let hole = if context.deinit_parameters.contains(&var) {
        node.direct_field_hole()
    } else {
        node.field_hole()
    };
    hole.map_or(Ok(()), |path| {
        Err(OwnershipError::FieldDestroyedOutOfTheMiddle {
            field: place_display(&f.var_names[var as usize], &path),
            span: partial_move_span(f, addresses, var, &path),
        })
    })
}

/// The source span of the transfer that moved `path` out of `var`: the
/// blamed hole's own `^`.
fn partial_move_span(
    f: &MirFunction,
    addresses: &OperandAddresses,
    var: VarId,
    path: &[Key],
) -> mojito_common::token::SourceSpan {
    let mut reg = None;
    for_each_instr_deep(&f.body, &mut |instr| {
        let moved = match instr {
            MirInstr::MovePlace { dest, place } => Some((*dest, place)),
            MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } => instr
                .consumed_receiver(addresses)
                .zip(instr.method_receiver())
                .map(|(place, recv)| (recv, place)),
            MirInstr::Call { args, .. } => instr
                .consumed_receiver(addresses)
                .zip(args.first())
                .map(|(place, recv)| (*recv, place)),
            _ => None,
        };
        if reg.is_none()
            && let Some((candidate, place)) = moved
            && place.root == var
            && place_path(place) == path
        {
            reg = Some(candidate);
        }
    });
    reg.map_or_else(
        || mojito_common::token::SourceSpan::new(None, (0, 0)),
        |reg| use_span(f, reg),
    )
}
