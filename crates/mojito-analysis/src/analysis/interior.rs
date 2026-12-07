//! Interior origins, the interior half of the lifetime scan
//! (`moves.rs`'s `analyze_lifetimes`, upstream's `TrackedAndInteriorLiveness`):
//! the generations interior references carry, their invalidation by
//! container mutation, and the check of a use through a stale one.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

/// One `EstablishLoans` generation that contains at least one reference into
/// container-owned storage. The marker register is its stable identity; a
/// reference variable can name several possible markers after a CFG join.
#[derive(Clone)]
pub(super) struct InteriorGeneration {
    origins: Vec<MirInteriorOrigin>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct InteriorInvalidationState {
    at: mojito_common::token::SourceSpan,
    origin: MirInteriorOrigin,
    /// The origin's root was moved away or destroyed rather than mutated: a
    /// use through the reference is a use of the uninitialized root, as
    /// upstream reports it.
    root_moved: bool,
}

/// Forward may-state for interior origins. `active[reference]` is the set of
/// generations the reference variable may carry on paths reaching this point.
/// Invalidations are retained only while their generation remains carried
/// (active or formed); this preserves path correlation when a hidden handle is
/// refreshed on one branch after an invalidation and another branch keeps the
/// old, still-valid one.
/// Mojo interior origins are invalidation generations, not exclusive loans:
/// ordinary reads and element writes may coexist with references into a
/// container, while a structural mutation makes every matching old
/// generation stale.
///
/// `formed[var]` is the generation a declared variable's type was bound to
/// at its first initialization since its declaration (empty while declared
/// but not yet initialized), as upstream's `TrackedAndInteriorLiveness`
/// forms a `var`'s reference once: a later assignment, even after the value
/// was moved out, stores into that same type, so a use after an
/// invalidation of the formed generation is stale whatever was stored since.
/// A compiler temporary has no declaration and is re-formed by each store.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct InteriorState {
    active: BTreeMap<VarId, BTreeSet<u32>>,
    formed: BTreeMap<VarId, BTreeSet<u32>>,
    invalidated: BTreeMap<u32, InteriorInvalidationState>,
}

impl InteriorState {
    /// Every reference variable with the generations it carries: those its
    /// current value may hold and those its declaration formed.
    fn carried(&self) -> impl Iterator<Item = (VarId, &BTreeSet<u32>)> {
        self.active
            .iter()
            .chain(&self.formed)
            .map(|(var, generations)| (*var, generations))
    }

    fn carries(&self, generation: u32) -> bool {
        self.carried()
            .any(|(_, generations)| generations.contains(&generation))
    }
}

/// Every `EstablishLoans` generation under `block`, at any region depth,
/// that names at least one interior origin.
pub(super) fn collect_interior_generations(block: &MirBlock) -> BTreeMap<u32, InteriorGeneration> {
    let mut generations = BTreeMap::new();
    for_each_instr_deep(block, &mut |instr| {
        if let MirInstr::EstablishLoans { loans, marker, .. } = instr {
            let mut origins: Vec<_> = loans
                .iter()
                .filter_map(|loan| loan.interior.clone())
                .collect();
            origins.sort();
            origins.dedup();
            if !origins.is_empty() {
                generations.insert(marker.0, InteriorGeneration { origins });
            }
        }
    });
    generations
}

pub(super) fn join_interior_states(
    mut left: InteriorState,
    right: &InteriorState,
) -> InteriorState {
    for (reference, generations) in &right.active {
        left.active
            .entry(*reference)
            .or_default()
            .extend(generations);
    }
    for (var, generations) in &right.formed {
        left.formed.entry(*var).or_default().extend(generations);
    }
    for (generation, invalidation) in &right.invalidated {
        match left.invalidated.entry(*generation) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(invalidation.clone());
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                if invalidation_precedes(invalidation, entry.get()) {
                    entry.insert(invalidation.clone());
                }
            }
        }
    }
    left
}

pub(super) fn invalidation_precedes(
    candidate: &InteriorInvalidationState,
    current: &InteriorInvalidationState,
) -> bool {
    candidate
        .at
        .source
        .cmp(&current.at.source)
        .then_with(|| candidate.at.span.cmp(&current.at.span))
        .then_with(|| candidate.origin.cmp(&current.origin))
        .is_lt()
}

pub(super) fn transfer_interior_instruction(
    state: &mut InteriorState,
    instr: &MirInstr,
    generations: &BTreeMap<u32, InteriorGeneration>,
    f: &MirFunction,
    addresses: &mojito_mir::mir::OperandAddresses,
) {
    match instr {
        MirInstr::DropVar { var, .. } | MirInstr::ConsumeVar { var } => {
            remove_active_interior_reference(state, *var);
        }
        MirInstr::MethodCall { .. } | MirInstr::Call { .. } => {
            if let Some(var) = instr.consumed_receiver_slot(addresses) {
                remove_active_interior_reference(state, var);
            }
        }
        // Moving a variable out relocates the storage its interior
        // generations designate (a `var` argument like `dealloc(a^)`, a
        // whole-variable rebind): every generation rooted at it becomes
        // stale, so a use-after-free through a tracked pointer rejects
        // statically instead of trapping in the VM. (Whole-place loans
        // already make such moves conflict eagerly; interior-domain loans
        // are non-exclusive and need this lazy channel.)
        MirInstr::UseVar {
            dest, var, mode, ..
        } if mode.moves() => {
            invalidate_generations_rooted_at(state, *var, generations, || span_for_reg(f, *dest));
            remove_active_interior_reference(state, *var);
        }
        MirInstr::MovePlace { dest, place } if place.is_whole_root() => {
            invalidate_generations_rooted_at(state, place.root, generations, || {
                span_for_reg(f, *dest)
            });
        }
        // A declaration resets the generation its variable's type forms.
        MirInstr::DeclareVar { var }
        | MirInstr::DefVar {
            var,
            binding_ty: Some(_),
            ..
        } => {
            let removed = state.formed.insert(*var, BTreeSet::new());
            forget_uncarried_invalidations(state, removed.unwrap_or_default());
        }
        // A declared variable's first initialization forms its generation;
        // a later store keeps it, beside the stored value's own.
        MirInstr::EstablishLoans {
            reference, marker, ..
        } => {
            remove_active_interior_reference(state, *reference);
            let fresh = generations.contains_key(&marker.0).then_some(marker.0);
            let mut active: BTreeSet<u32> = fresh.into_iter().collect();
            if let Some(formed) = state.formed.get_mut(reference) {
                if formed.is_empty() {
                    formed.clone_from(&active);
                } else {
                    active.extend(formed.iter().copied());
                }
            }
            if !active.is_empty() {
                state.active.insert(*reference, active);
            }
        }
        MirInstr::InvalidateInteriors {
            base,
            except,
            include_base_generation,
            marker,
        } => {
            let at = span_for_reg(f, *marker);
            let mut invalidated = Vec::new();
            for (reference, active) in state.carried() {
                let excepted = Some(reference) == *except;
                for generation_id in active {
                    let Some(generation) = generations.get(generation_id) else {
                        continue;
                    };
                    let Some(origin) = generation.origins.iter().find(|origin| {
                        // A mutation through the excepted handle preserves that
                        // handle's own generation — except when it is a subtree
                        // generation, which self-invalidates on any write below
                        // its base, its own included.
                        if excepted
                            && !matches!(
                                origin.path.last(),
                                Some(mojito_types::origin::OriginSeg::Subtree)
                            )
                        {
                            return false;
                        }
                        interior_origin_invalidated_by(origin, base, *include_base_generation)
                    }) else {
                        continue;
                    };
                    invalidated.push((*generation_id, origin.clone()));
                }
            }
            for (generation_id, origin) in invalidated {
                state.invalidated.entry(generation_id).or_insert_with(|| {
                    InteriorInvalidationState {
                        at: at.clone(),
                        origin,
                        root_moved: false,
                    }
                });
            }
        }
        _ => {}
    }
}

/// Mark every active generation whose origin roots at `root` as invalidated:
/// the root's storage was moved away or destroyed.
pub(super) fn invalidate_generations_rooted_at(
    state: &mut InteriorState,
    root: VarId,
    generations: &BTreeMap<u32, InteriorGeneration>,
    at: impl Fn() -> mojito_common::token::SourceSpan,
) {
    let rooted: Vec<_> = state
        .carried()
        .flat_map(|(_, carried)| carried)
        .filter(|generation_id| !state.invalidated.contains_key(generation_id))
        .filter_map(|generation_id| {
            let origin = generations
                .get(generation_id)?
                .origins
                .iter()
                .find(|origin| origin.root == root)?;
            Some((*generation_id, origin.clone()))
        })
        .collect();
    for (generation_id, origin) in rooted {
        state
            .invalidated
            .entry(generation_id)
            .or_insert_with(|| InteriorInvalidationState {
                at: at(),
                origin,
                root_moved: true,
            });
    }
}

pub(super) fn remove_active_interior_reference(state: &mut InteriorState, reference: VarId) {
    let removed = state.active.remove(&reference).unwrap_or_default();
    forget_uncarried_invalidations(state, removed);
}

pub(super) fn check_interior_instruction_uses(
    state: &InteriorState,
    instr: &MirInstr,
    f: &MirFunction,
    (addresses, made_refs): (&mojito_mir::mir::OperandAddresses, &HashMap<u32, MirPlace>),
) -> Result<(), OwnershipError> {
    for (reference, marker) in interior_reference_uses(instr, addresses, made_refs) {
        let Some(active) = state.active.get(&reference) else {
            continue;
        };
        if let Some(invalidation) = active
            .iter()
            .find_map(|generation| state.invalidated.get(generation))
        {
            if invalidation.root_moved {
                return Err(OwnershipError::UseAfterMove {
                    var: var_name(f, invalidation.origin.root),
                    span: span_for_reg(f, marker),
                });
            }
            let origin = interior_origin_display(f, &invalidation.origin);
            let name = var_name(f, reference);
            // A call operand's hidden handle or temporary slot is named by
            // its origin, as the pin names it.
            return Err(OwnershipError::InvalidatedInteriorReference {
                reference: if ["$call_ref_r", "$call_result_tmp_r", "$arg_loan_r"]
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
                {
                    origin.clone()
                } else {
                    name
                },
                origin,
                span: span_for_reg(f, marker),
                invalidated_at: Box::new(invalidation.at.clone()),
            });
        }
    }
    Ok(())
}

pub(super) fn interior_origin_invalidated_by(
    origin: &MirInteriorOrigin,
    base: &MirInteriorOrigin,
    include_base_generation: bool,
) -> bool {
    if origin.root != base.root {
        return false;
    }
    // A subtree generation designates its base or any descendant, so a
    // mutation anywhere at, above, or below that base stales it — including a
    // write through the subtree reference itself (the base then carries the
    // subtree tail), which is the first-write self-invalidation rule.
    let subtree = matches!(
        origin.path.last(),
        Some(mojito_types::origin::OriginSeg::Subtree)
    );
    if !subtree && base.path.len() > origin.path.len() {
        return false;
    }
    // An element projection is an access to its whole base, as upstream's
    // `CheckLifetimes` treats one, so it matches any segment.
    let prefix_matches = base.path.iter().zip(&origin.path).all(|(left, right)| {
        left == right
            || matches!(
                left,
                mojito_types::origin::OriginSeg::AnyIndex
                    | mojito_types::origin::OriginSeg::Element(_)
                    | mojito_types::origin::OriginSeg::Subtree
            )
            || matches!(
                right,
                mojito_types::origin::OriginSeg::AnyIndex
                    | mojito_types::origin::OriginSeg::Element(_)
                    | mojito_types::origin::OriginSeg::Subtree
            )
    });
    if !prefix_matches {
        return false;
    }
    subtree
        || include_base_generation
        || origin.path[base.path.len()..]
            .iter()
            .any(|segment| matches!(segment, mojito_types::origin::OriginSeg::Interior(_)))
}

/// Every reference variable semantically consumed by an instruction, paired
/// with a register carrying the source span for the diagnostic. Place roots are
/// included as well as `through`: roots can themselves be reference-bearing
/// aggregate slots, while an ordinary reference place normally names its owner
/// root and records the actual reference in `through`. A subscript call's
/// operand place is the storage `addresses` says it addresses.
pub(super) fn interior_reference_uses(
    instr: &MirInstr,
    addresses: &mojito_mir::mir::OperandAddresses,
    made_refs: &HashMap<u32, MirPlace>,
) -> Vec<(VarId, Reg)> {
    pub(super) fn add_place(uses: &mut Vec<(VarId, Reg)>, place: &MirPlace, marker: Reg) {
        uses.push((place.root, marker));
        if let Some(reference) = place.through {
            uses.push((reference, marker));
        }
    }

    pub(super) fn add_subscript_call_places(
        uses: &mut Vec<(VarId, Reg)>,
        call: &mojito_mir::mir::MirSubscriptCall,
        receiver_place: Option<&MirPlace>,
        positional_places: &[Option<&MirPlace>],
        marker: Reg,
    ) {
        if call.receiver_requires_place
            && let Some(place) = receiver_place
        {
            add_place(uses, place, marker);
        }
        for argument in &call.arguments {
            if !argument.requires_place {
                continue;
            }
            let place = match argument.source {
                mojito_checked::checked::CheckedCallArgumentSource::Positional(index) => {
                    positional_places.get(index).copied().flatten()
                }
                mojito_checked::checked::CheckedCallArgumentSource::Keyword(_)
                | mojito_checked::checked::CheckedCallArgumentSource::Default => None,
            };
            if let Some(place) = place {
                add_place(uses, place, marker);
            }
        }
    }

    pub(super) fn add_operand_places(
        uses: &mut Vec<(VarId, Reg)>,
        operands: &mojito_mir::mir::AddressedOperands<'_>,
        marker: Reg,
    ) {
        for place in operands
            .receiver
            .into_iter()
            .chain(operands.positional.iter().copied().flatten())
            .chain(operands.keyword.iter().copied().flatten())
        {
            add_place(uses, place, marker);
        }
    }

    let mut uses = Vec::new();
    match instr {
        MirInstr::EstablishLoans { loans, marker, .. } => {
            for loan in loans {
                add_place(&mut uses, &loan.place, *marker);
            }
        }
        MirInstr::MakeRef { dest, place }
        | MirInstr::MovePlace { dest, place }
        | MirInstr::LoadPlace { dest, place } => add_place(&mut uses, place, *dest),
        MirInstr::MakeClosure { dest, captures, .. } => {
            for capture in captures {
                add_place(&mut uses, &capture.place, *dest);
            }
        }
        MirInstr::UseVar { dest, var, .. } => uses.push((*var, *dest)),
        MirInstr::Store { place, src } => add_place(&mut uses, place, *src),
        MirInstr::StoreRef { place, reference } => {
            add_place(&mut uses, place, *reference);
        }
        MirInstr::MultiSet {
            value,
            call,
            value_slot,
            ..
        } => {
            let operands = addresses.operands(instr);
            add_subscript_call_places(
                &mut uses,
                call,
                operands.receiver,
                &mojito_mir::mir::store_operands(operands.positional, operands.value, *value_slot),
                *value,
            );
        }
        MirInstr::Index {
            dest,
            call: Some(call),
            ..
        } => {
            let operands = addresses.operands(instr);
            add_subscript_call_places(&mut uses, call, operands.receiver, &[operands.index], *dest);
        }
        MirInstr::MultiIndex {
            dest,
            call: Some(call),
            ..
        } => {
            let operands = addresses.operands(instr);
            add_subscript_call_places(
                &mut uses,
                call,
                operands.receiver,
                &operands.positional,
                *dest,
            );
        }
        MirInstr::DropPlace { place, .. } => add_place(&mut uses, place, Reg(0)),
        // A call reads each by-address operand at the call, as upstream's
        // call reads its `!lit.ref` operands once every argument is
        // evaluated: a reference a later argument stales is used stale. A
        // `deinit`-receiver call consuming a part of its receiver reads it,
        // as upstream's `checkConsume` checks the interior origins reachable
        // through a consumed operand.
        MirInstr::MethodCall { dest, recv, .. } => {
            if let Some(place) = instr
                .consumed_receiver(addresses)
                .filter(|place| !place.is_whole_root())
            {
                add_place(&mut uses, place, *recv);
            }
            add_operand_places(&mut uses, &addresses.operands(instr), *dest);
        }
        MirInstr::Call { dest, .. } | MirInstr::CallIndirect { dest, .. } => {
            add_operand_places(&mut uses, &addresses.operands(instr), *dest);
        }
        // A variadic pack is formed once every argument is evaluated, so it
        // reads each element reference there.
        MirInstr::MakeRefPack { dest, elems } => {
            for place in elems.iter().filter_map(|elem| made_refs.get(&elem.0)) {
                add_place(&mut uses, place, *dest);
            }
        }
        // Invalidating, dropping, or keeping an analytical handle alive is not
        // a read through that handle. Region ops' regions are replayed separately.
        MirInstr::InvalidateInteriors { .. }
        | MirInstr::DefVar { .. }
        | MirInstr::DeclareVar { .. }
        | MirInstr::DropVar { .. }
        | MirInstr::ConsumeVar { .. }
        | MirInstr::KeepAlive { .. }
        | MirInstr::Try { .. }
        | MirInstr::If { .. }
        | MirInstr::Loop { .. }
        | MirInstr::ComptimeIf { .. }
        | MirInstr::ComptimeFor { .. }
        | MirInstr::ComptimeAssert { .. }
        | MirInstr::Match { .. }
        | MirInstr::Const { .. }
        | MirInstr::ParamListAddress { .. }
        | MirInstr::StoreToMem { .. }
        | MirInstr::IsRunInComptimeInterpreter { .. }
        | MirInstr::SourceLoc { .. }
        | MirInstr::ConstructTypeParam { .. }
        | MirInstr::ConstructType { .. }
        | MirInstr::MaterializeLiteral { .. }
        | MirInstr::ScalarCast { .. }
        | MirInstr::BuiltinCast { .. }
        | MirInstr::PointerConvert { .. }
        | MirInstr::PointerBitcast { .. }
        | MirInstr::Pop { .. }
        | MirInstr::CallLlvmIntrinsic { .. }
        | MirInstr::ExternalCall { .. }
        | MirInstr::Atomic { .. }
        | MirInstr::ReadRef { .. }
        | MirInstr::CopyValue { .. }
        | MirInstr::MoveValue { .. }
        | MirInstr::Rebind { .. }
        | MirInstr::WriteRef { .. }
        | MirInstr::UnOp { .. }
        | MirInstr::BinOp { .. }
        | MirInstr::GetField { .. }
        | MirInstr::Index { call: None, .. }
        | MirInstr::MultiIndex { call: None, .. }
        | MirInstr::MakeTuple { .. }
        | MirInstr::MakeStruct { .. }
        | MirInstr::MakeArray { .. }
        | MirInstr::ConcatRefPack { .. }
        | MirInstr::StructConcat { .. }
        | MirInstr::LoadIndirect { .. }
        | MirInstr::StructExtract { .. }
        | MirInstr::ArrayRepeat { .. }
        | MirInstr::ArrayGet { .. }
        | MirInstr::ArrayReplace { .. }
        | MirInstr::ArrayGep { .. }
        | MirInstr::StackAllocation { .. }
        | MirInstr::StructGep { .. }
        | MirInstr::PopLoad { .. }
        | MirInstr::PopStore { .. }
        | MirInstr::VariantBitcast { .. }
        | MirInstr::VariantDiscrGep { .. }
        | MirInstr::MakeVariant { .. }
        | MirInstr::VariantIs { .. }
        | MirInstr::VariantTag { .. }
        | MirInstr::VariantGet { .. }
        | MirInstr::VariantTake { .. }
        | MirInstr::VariantCopy { .. }
        | MirInstr::PointerStorageTake { .. }
        | MirInstr::PointerStorageDestroy { .. }
        | MirInstr::MarkInitialized { .. }
        | MirInstr::MarkDestroyed { .. }
        | MirInstr::MakeSimd { .. }
        | MirInstr::SimdCast { .. }
        | MirInstr::SimdBitcast { .. }
        | MirInstr::SimdShuffle { .. }
        | MirInstr::Select { .. }
        | MirInstr::SimdSelect { .. }
        | MirInstr::SimdExtract { .. }
        | MirInstr::SimdInsert { .. }
        | MirInstr::SimdReduce { .. }
        | MirInstr::Drop { .. }
        | MirInstr::Unsupported(_) => {}
    }
    uses.sort_unstable_by_key(|(reference, _)| *reference);
    uses.dedup_by_key(|(reference, _)| *reference);
    uses
}

pub(super) fn span_for_reg(f: &MirFunction, reg: Reg) -> mojito_common::token::SourceSpan {
    f.spans.0.get(&reg.0).map_or_else(
        || mojito_common::token::SourceSpan::new(None, mojito_common::token::DUMMY_SPAN),
        |(span, _)| span.clone(),
    )
}

pub(super) fn var_name(f: &MirFunction, var: VarId) -> String {
    f.var_names
        .get(var as usize)
        .cloned()
        .unwrap_or_else(|| format!("${var}"))
}

pub(super) fn interior_origin_display(f: &MirFunction, origin: &MirInteriorOrigin) -> String {
    let mut display = var_name(f, origin.root);
    for segment in &origin.path {
        match segment {
            mojito_types::origin::OriginSeg::Field(field) => {
                display.push('.');
                display.push_str(field);
            }
            mojito_types::origin::OriginSeg::AnyIndex => display.push_str("[…]"),
            mojito_types::origin::OriginSeg::Interior(tag) => {
                display.push('[');
                display.push_str(&tag.subscript());
                display.push(']');
            }
            mojito_types::origin::OriginSeg::Element(index) => {
                display.push_str(".[");
                display.push_str(&index.subscript());
                display.push(']');
            }
            // Upstream names a subtree origin `origin_of(base).subtree`.
            mojito_types::origin::OriginSeg::Subtree => {
                display = format!("origin_of({display}).subtree");
            }
        }
    }
    display
}

/// Forget the invalidation of each of `released`'s generations no variable
/// carries any more.
fn forget_uncarried_invalidations(state: &mut InteriorState, released: BTreeSet<u32>) {
    for generation in released {
        if !state.carries(generation) {
            state.invalidated.remove(&generation);
        }
    }
}
