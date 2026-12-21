//! MIR's readers of interior origins, the interior half of the lifetime
//! scan (`moves.rs`'s `analyze_lifetimes`, upstream's
//! `TrackedAndInteriorLiveness`): the generations a body's
//! `EstablishLoans` install, what each instruction does to them, and the
//! references it reads, checked by the rules of
//! [`mojito_mir::mir::interior_lattice`].

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
pub(super) use mojito_mir::mir::interior_lattice::{
    InteriorGeneration, InteriorGenerations, InteriorState, first_use_per_reference,
};

/// Every `EstablishLoans` generation under `block`, at any region depth,
/// that names at least one interior origin.
pub(super) fn collect_interior_generations(block: &MirBlock) -> InteriorGenerations {
    let mut generations = InteriorGenerations::new();
    for_each_instr_deep(block, &mut |instr| {
        if let MirInstr::EstablishLoans { loans, marker, .. } = instr
            && let Some(generation) =
                InteriorGeneration::of(loans.iter().filter_map(|loan| loan.interior.clone()))
        {
            generations.insert(marker.0, generation);
        }
    });
    generations
}

pub(super) fn transfer_interior_instruction(
    state: &mut InteriorState,
    instr: &MirInstr,
    generations: &InteriorGenerations,
    f: &MirFunction,
    addresses: &mojito_mir::mir::OperandAddresses,
) {
    match instr {
        MirInstr::DropVar { var, .. } | MirInstr::ConsumeVar { var } => state.end(*var),
        MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } | MirInstr::Call { .. } => {
            if let Some(var) = instr.consumed_receiver_slot(addresses) {
                state.end(var);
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
            state.invalidate_rooted_at(*var, generations, || span_for_reg(f, *dest));
            state.end(*var);
        }
        MirInstr::MovePlace { dest, place } if place.is_whole_root() => {
            state.invalidate_rooted_at(place.root, generations, || span_for_reg(f, *dest));
        }
        // A store replaces the generations its destination carried.
        MirInstr::EstablishLoans {
            reference, marker, ..
        } => state.establish(*reference, marker.0, generations),
        MirInstr::InvalidateInteriors {
            base,
            except,
            include_base_generation,
            marker,
        } => state.invalidate(
            (base, *include_base_generation),
            *except,
            &span_for_reg(f, *marker),
            generations,
        ),
        _ => {}
    }
}

pub(super) fn check_interior_instruction_uses(
    state: &InteriorState,
    instr: &MirInstr,
    f: &MirFunction,
    (addresses, made_refs): (&mojito_mir::mir::OperandAddresses, &HashMap<u32, MirPlace>),
) -> Result<(), OwnershipError> {
    state.check_uses(
        &interior_reference_uses(instr, addresses, made_refs),
        |marker| span_for_reg(f, *marker),
        |var| var_name(f, var),
    )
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
        MirInstr::MethodCall { dest, .. } | MirInstr::CallParam { dest, .. } => {
            if let Some((place, recv)) = instr
                .consumed_receiver(addresses)
                .filter(|place| !place.is_whole_root())
                .zip(instr.method_receiver())
            {
                add_place(&mut uses, place, recv);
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
        | MirInstr::GlobalConstant { .. }
        | MirInstr::StoreToMem { .. }
        | MirInstr::IsRunInComptimeInterpreter { .. }
        | MirInstr::SourceLoc { .. }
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
        | MirInstr::StackAllocLifetimeStart { .. }
        | MirInstr::StackAllocLifetimeEnd { .. }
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
    first_use_per_reference(&mut uses);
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
