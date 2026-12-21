//! Place-loan analysis over MIR: the loan accesses each instruction makes,
//! and the walks that check them against the live references' reaching
//! loans, by the rules of `mojito_mir::mir::loan_lattice`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_mir::mir::OperandAddresses;

pub(super) fn transfer_loan_generation(
    state: &mut LoanGenerationState,
    instruction: &MirInstr,
    generation_dests: &BTreeMap<u32, Option<MirInteriorOrigin>>,
    addresses: &OperandAddresses,
) {
    let domain_of = |marker: u32| {
        generation_dests
            .get(&marker)
            .and_then(Option::as_ref)
            .map(|domain| domain.path.as_slice())
    };
    match instruction {
        MirInstr::EstablishLoans {
            reference,
            marker,
            dest_interior,
            ..
        } => state.establish(
            *reference,
            marker.0,
            dest_interior.as_ref().map(|domain| domain.path.as_slice()),
            domain_of,
        ),
        // Writing through a place releases the interior-domain generations
        // it covers: the overwrite destroyed the stored aliases.
        MirInstr::Store { place, .. } | MirInstr::StoreRef { place, .. } => {
            state.release_covered(place.root, &place_path(place), domain_of);
        }
        // A definition with no following `EstablishLoans` replaces a
        // reference-bearing value with one carrying no owner dependency.
        MirInstr::DefVar { var, .. }
        | MirInstr::DropVar { var, .. }
        | MirInstr::ConsumeVar { var } => state.end(*var),
        MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } | MirInstr::Call { .. } => {
            if let Some(var) = instruction.consumed_receiver_slot(addresses) {
                state.end(var);
            }
        }
        _ => {}
    }
}

/// Destination domain per loan generation marker, for domain-aware
/// generation replacement and release. Collected deep through `try` regions
/// (markers are function-wide unique, so region entries are inert for
/// top-level-only walks).
pub(super) fn loan_generation_dests(f: &MirFunction) -> BTreeMap<u32, Option<MirInteriorOrigin>> {
    let mut dests = BTreeMap::new();
    for_each_instr_deep(&f.body, &mut |instruction| {
        if let MirInstr::EstablishLoans {
            marker,
            dest_interior,
            ..
        } = instruction
        {
            dests.insert(marker.0, dest_interior.clone());
        }
    });
    dests
}

/// Persistent local-loan checking. Reference variables participate in ordinary
/// backward liveness through `MirPlace::through`, so a loan is active precisely
/// from `EstablishLoans` through the reference's last use, including branch
/// joins and loops.
///
/// A loan names an origin and borrows nothing exclusively, as upstream's
/// references do: reads, stores, and mutating calls of the place it names
/// coexist with it, and so do other loans of the same storage (upstream
/// checks argument exclusivity at the call, in the checker). What a live
/// whole-place loan excludes is the end of the value it keeps alive — a
/// move out, a consuming argument, a destruction — which upstream reports
/// as a use of the uninitialized value. Interior-storage loans have
/// generation semantics instead: the lifetime scan stales them at a
/// structural mutation of their container. Through a reference, a write
/// needs a mutable loan, and a mutable reborrow a mutable source.
///
/// The check walks the structured body twice: backward for reference
/// liveness (`region_walk.rs`'s `DestructorInsertion`-shaped walk) and
/// forward for the loan generations reaching each instruction. Both follow
/// a `try`'s control flow, the `break` its handler leaves a `for` loop with
/// included, but inside it only reads count: it kills no reference, and
/// neither the loans established nor the accesses made there are checked.
/// Upstream has no persistent-loan check at all (argument exclusivity is
/// checked at the call), so the exemption keeps the check on the side of
/// the pin's acceptance.
pub(super) fn analyze_loans(
    f: &MirFunction,
    declarations: &MirDeclarations,
    callees: &CalleeRefParams<'_>,
) -> Result<(), OwnershipError> {
    let mut generations: BTreeMap<u32, Vec<Loan>> = BTreeMap::new();
    let mut references = HashSet::new();
    // The instructions outside every `try`, by address, which is stable
    // while `f` is borrowed: the only ones the walks apply and check.
    let mut outside = HashSet::new();
    for_each_instr_outside_try(&f.body, &mut |instr| {
        outside.insert(std::ptr::from_ref(instr));
        if let MirInstr::EstablishLoans {
            reference,
            loans: established,
            marker,
            ..
        } = instr
        {
            references.insert(*reference);
            generations.insert(marker.0, established.iter().map(lent).collect());
        }
    });
    if generations.is_empty() {
        return Ok(());
    }
    let addresses = mojito_mir::mir::operand_addresses(f, declarations);
    let callee_slots = mojito_mir::mir::callee_slots(&f.body);
    // The references live just before each instruction, in declaration
    // order, so a conflict names the same one on every run; keyed by the
    // instruction's address, which is stable while `f` is borrowed.
    let mut live_references: HashMap<*const MirInstr, Vec<VarId>> = HashMap::new();
    let liveness = ReferenceLiveness {
        outside: &outside,
        addresses: &addresses,
    };
    walk_backward(
        &liveness,
        &f.body,
        &mut |instr: &MirInstr, live: &HashSet<VarId>| {
            let mut active: Vec<VarId> = live
                .iter()
                .copied()
                .filter(|var| references.contains(var))
                .collect();
            if !active.is_empty() {
                active.sort_unstable();
                live_references.insert(std::ptr::from_ref(instr), active);
            }
        },
    );
    let scan = LoanScan {
        dests: loan_generation_dests(f),
        outside: &outside,
        addresses: &addresses,
    };
    let mut check = |state: &LoanGenerationState, instr: &MirInstr| {
        if !outside.contains(&std::ptr::from_ref(instr)) {
            return Ok(());
        }
        let active = live_references
            .get(&std::ptr::from_ref(instr))
            .map_or(&[][..], Vec::as_slice);
        check_loans_at(
            f,
            (callees, &addresses, &callee_slots),
            &generations,
            state,
            active,
            instr,
        )
    };
    walk_forward(&scan, LoanGenerationState::default(), &f.body, &mut check).map(|_| ())
}

#[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
pub(super) fn loan_accesses(
    f: &MirFunction,
    instr: &MirInstr,
    callees: &CalleeRefParams<'_>,
    (addresses, callee_slots): (&OperandAddresses, &HashMap<u32, VarId>),
) -> Vec<(LoanPlace, LoanAccess, mojito_common::token::SourceSpan)> {
    // A call reads the storage each by-address operand's `ref.make`
    // addresses, as upstream's checking reads the `!lit.ref` operand.
    let operands = addresses.operands(instr);
    let fallback = mojito_common::token::SourceSpan::new(None, mojito_common::token::DUMMY_SPAN);
    let span_for = |reg: Reg| {
        f.spans
            .0
            .get(&reg.0)
            .map_or_else(|| fallback.clone(), |(span, _)| span.clone())
    };
    // A capture access of a call through a closure's storage value is the
    // body's access through that storage's own loan on the captured place,
    // as a `ref` capture field is reached through the closure value.
    let captured_through =
        |access: &mojito_mir::mir::MirCaptureAccess, marker: Reg, through: Option<VarId>| {
            let mut place = MirPlace::root(access.root, None);
            place.through = through;
            // A concrete field prefix improves precision. Abstract indices,
            // element projections (an access to the whole base, as
            // upstream's `CheckLifetimes` treats one), and interior-storage
            // markers collapse to their owner prefix, which is the
            // conservative overlap relation required for call-side effects.
            for segment in &access.path {
                match segment {
                    mojito_types::origin::OriginSeg::Field(field) => {
                        place.proj.push(Proj::Field(field.clone()));
                    }
                    mojito_types::origin::OriginSeg::AnyIndex
                    | mojito_types::origin::OriginSeg::Element(_)
                    | mojito_types::origin::OriginSeg::Interior(_)
                    | mojito_types::origin::OriginSeg::Subtree => break,
                }
            }
            (
                place,
                if access.access == mojito_types::origin::CaptureAccess::Write {
                    LoanAccess::Write
                } else {
                    LoanAccess::Read
                },
                span_for(marker),
            )
        };
    let captured = |access: &mojito_mir::mir::MirCaptureAccess, marker: Reg| {
        captured_through(access, marker, None)
    };
    let access_for_convention = convention_access;
    let subscript_accesses = |call: &mojito_mir::mir::MirSubscriptCall,
                              receiver_place: Option<&MirPlace>,
                              positional_places: &[Option<&MirPlace>],
                              marker: Reg| {
        let mut accesses = Vec::new();
        if let Some(place) = receiver_place {
            accesses.push((
                place.clone(),
                access_for_convention(call.receiver_convention),
                span_for(marker),
            ));
        }
        for argument in &call.arguments {
            let place = match argument.source {
                mojito_checked::checked::CheckedCallArgumentSource::Positional(index) => {
                    positional_places.get(index).copied().flatten()
                }
                mojito_checked::checked::CheckedCallArgumentSource::Keyword(_)
                | mojito_checked::checked::CheckedCallArgumentSource::Default => None,
            };
            if let Some(place) = place {
                accesses.push((
                    place.clone(),
                    access_for_convention(argument.convention),
                    span_for(marker),
                ));
            }
        }
        accesses.extend(
            call.capture_accesses
                .iter()
                .map(|access| captured(access, marker)),
        );
        accesses
    };
    let accesses = match instr {
        MirInstr::UseVar {
            var, dest, mode, ..
        } => vec![(
            MirPlace::root(*var, None),
            if mode.moves() {
                LoanAccess::End
            } else {
                LoanAccess::Read
            },
            span_for(*dest),
        )],
        MirInstr::DefVar { var, src, .. } => vec![(
            MirPlace::root(*var, None),
            LoanAccess::Write,
            span_for(*src),
        )],
        MirInstr::LoadPlace { dest, place } => {
            vec![(place.clone(), LoanAccess::Read, span_for(*dest))]
        }
        MirInstr::Store { place, src } => {
            vec![(place.clone(), LoanAccess::Write, span_for(*src))]
        }
        MirInstr::StoreRef { place, reference } => {
            vec![(place.clone(), LoanAccess::Write, span_for(*reference))]
        }
        // The stored value binds its own slot among the indexes.
        MirInstr::MultiSet {
            call,
            value,
            value_slot,
            ..
        } => subscript_accesses(
            call,
            operands.receiver,
            &mojito_mir::mir::store_operands(operands.positional, operands.value, *value_slot),
            *value,
        ),
        MirInstr::Index { dest, call, .. } => {
            if let Some(call) = call {
                subscript_accesses(call, operands.receiver, &[operands.index], *dest)
            } else {
                operands
                    .receiver
                    .into_iter()
                    .chain(operands.index)
                    .cloned()
                    .map(|place| (place, LoanAccess::Read, span_for(*dest)))
                    .collect()
            }
        }
        MirInstr::MultiIndex { dest, call, .. } => {
            if let Some(call) = call {
                subscript_accesses(call, operands.receiver, &operands.positional, *dest)
            } else {
                operands
                    .receiver
                    .into_iter()
                    .chain(operands.positional.iter().copied().flatten())
                    .cloned()
                    .map(|place| (place, LoanAccess::Read, span_for(*dest)))
                    .collect()
            }
        }
        MirInstr::MovePlace { dest, place } => {
            vec![(place.clone(), LoanAccess::End, span_for(*dest))]
        }
        MirInstr::MakeClosure { dest, captures, .. } => captures
            .iter()
            .map(|capture| (capture.place.clone(), LoanAccess::Read, span_for(*dest)))
            .collect(),
        MirInstr::MarkInitialized { place } => {
            vec![(place.clone(), LoanAccess::Write, span_for(Reg(0)))]
        }
        MirInstr::DropPlace { place, .. } | MirInstr::MarkDestroyed { place } => {
            vec![(place.clone(), LoanAccess::End, span_for(Reg(0)))]
        }
        MirInstr::Call {
            dest,
            func,
            args,
            capture_accesses,
            spread,
            ..
        } => {
            // A retained place is classified by the callee's declaration at
            // the parameter its operand binds (`CalleeRefParams`): a write where that parameter
            // writes through its place, a shared read elsewhere. An unknown
            // callee (a builtin, an unresolved dispatch) stays conservatively
            // exclusive. A call of a method passes its receiver as operand
            // 0, which writes through its place where the method's receiver
            // convention does ([`receiver_access`]).
            let method = callees
                .declaration(&func.0)
                .filter(|declaration| mojito_mir::mir::passes_receiver(declaration));
            let (receiver, positional) = match (method, operands.positional.split_first()) {
                (Some(_), Some((receiver, positional))) => (*receiver, positional),
                _ => (None, operands.positional.as_slice()),
            };
            let spread = match method {
                Some(_) => spread.and_then(|position| position.checked_sub(1)),
                None => *spread,
            };
            let receiver_ty = method
                .and_then(|_| args.first())
                .and_then(|recv| f.reg_types.get(&recv.0));
            let mut accesses = receiver
                .zip(method)
                .map(|(place, declaration)| {
                    (
                        place.clone(),
                        receiver_access(declaration, receiver_ty),
                        span_for(*dest),
                    )
                })
                .into_iter()
                .chain(
                    positional
                        .iter()
                        .enumerate()
                        .filter_map(|(parameter, place)| {
                            place.cloned().map(|place| {
                                let access =
                                    callees.positional_access(&func.0, parameter, false, spread);
                                (place, access, span_for(*dest))
                            })
                        }),
                )
                .collect::<Vec<_>>();
            // A closure storage's own body charges its capture accesses to
            // the storage its receiver names.
            let storage = receiver
                .filter(|_| receiver_ty.is_some_and(is_closure_storage))
                .map(|place| place.root);
            accesses.extend(
                capture_accesses
                    .iter()
                    .map(|access| captured_through(access, *dest, storage)),
            );
            accesses
        }
        MirInstr::CallIndirect {
            dest,
            callee,
            capture_accesses,
            ..
        } => {
            // A retained place is classified by the convention the callee's
            // function type declares at that slot; a slot the type does not
            // declare stays exclusive. The callee is a closure or function
            // value, passed by value.
            let conventions = f
                .reg_types
                .get(&callee.0)
                .and_then(mojito_types::types::Ty::callable)
                .map(|func| func.conventions.as_slice());
            let argument_access = |parameter: usize| {
                conventions
                    .and_then(|conventions| conventions.get(parameter).copied())
                    .map_or(LoanAccess::Unclassified, access_for_convention)
            };
            let mut accesses = operands
                .positional
                .iter()
                .enumerate()
                .filter_map(|(parameter, place)| {
                    place
                        .cloned()
                        .map(|place| (place, argument_access(parameter), span_for(*dest)))
                })
                .collect::<Vec<_>>();
            // The closure's storage is the slot its callee's defining load
            // reads.
            let storage = callee_slots.get(&callee.0).copied();
            accesses.extend(
                capture_accesses
                    .iter()
                    .map(|access| captured_through(access, *dest, storage)),
            );
            accesses
        }
        MirInstr::MethodCall {
            dest,
            recv_writes,
            capture_accesses,
            spread,
            ..
        }
        | MirInstr::CallParam {
            dest,
            recv_writes,
            capture_accesses,
            spread,
            ..
        } => {
            let (method, resolved) = instr.method_selection().unwrap_or_default();
            // A borrowed `self` receiver reads its retained place; only a
            // `mut`/mutable-`ref`/consuming receiver writes through it.
            // Retained argument places are classified by the resolved
            // callee's declaration at the parameter each binds.
            let receiver_access = if *recv_writes {
                LoanAccess::Write
            } else {
                LoanAccess::Read
            };
            // A `def(...)` bound's `__call__` requirement call classifies
            // its arguments by the bound's signature, as a call through the
            // value did, and it and a closure storage's own `__call__`
            // charge their capture accesses to the storage their receiver
            // names.
            let bound = mojito_mir::mir::bound_call_contract(instr, &f.reg_types);
            let calls_closure = method == "__call__"
                && instr
                    .method_receiver()
                    .and_then(|recv| f.reg_types.get(&recv.0))
                    .is_some_and(is_closure_storage);
            let argument_access = |argument: usize| match bound {
                Some(contract) => contract
                    .conventions
                    .get(argument)
                    .copied()
                    .map_or(LoanAccess::Unclassified, access_for_convention),
                None => resolved.map_or(LoanAccess::Unclassified, |callee| {
                    callees.positional_access(callee, argument, true, *spread)
                }),
            };
            let mut accesses =
                operands
                    .receiver
                    .into_iter()
                    .cloned()
                    .map(|place| (place, receiver_access, span_for(*dest)))
                    .chain(operands.positional.iter().enumerate().filter_map(
                        |(argument, place)| {
                            place
                                .cloned()
                                .map(|place| (place, argument_access(argument), span_for(*dest)))
                        },
                    ))
                    .collect::<Vec<_>>();
            let storage = (bound.is_some() || calls_closure)
                .then_some(operands.receiver)
                .flatten()
                .map(|place| place.root);
            accesses.extend(
                capture_accesses
                    .iter()
                    .map(|access| captured_through(access, *dest, storage)),
            );
            accesses
        }
        MirInstr::DropVar { var, .. } => {
            vec![(MirPlace::root(*var, None), LoanAccess::End, fallback)]
        }
        _ => Vec::new(),
    };
    accesses
        .into_iter()
        .map(|(place, access, span)| (LoanPlace::of(&place), access, span))
        .collect()
}

/// Check one instruction against the loans of the references `active` live
/// before it, given the loan generations `state` reaching it: a mutable
/// reborrow of a shared reference, a write through a reference that holds
/// no mutable loan, or the end of a value a live whole-place loan keeps
/// alive, conflicts.
fn check_loans_at(
    f: &MirFunction,
    (callees, addresses, callee_slots): (
        &CalleeRefParams<'_>,
        &OperandAddresses,
        &HashMap<u32, VarId>,
    ),
    generations: &BTreeMap<u32, Vec<Loan>>,
    state: &LoanGenerationState,
    active: &[VarId],
    instr: &MirInstr,
) -> Result<(), OwnershipError> {
    let conflict = |place: &LoanPlace, reference: VarId, span| {
        loan_conflict(
            &f.var_names[place.root as usize],
            &f.var_names[reference as usize],
            place,
            span,
        )
    };
    if let MirInstr::EstablishLoans {
        reference,
        loans: established,
        marker,
        ..
    } = instr
    {
        for loan in established {
            let loan = lent(loan);
            if let Some(other) = reborrow_conflict(state, generations, active, *reference, &loan) {
                return Err(conflict(&loan.place, other, span_for_reg(f, *marker)));
            }
        }
        return Ok(());
    }
    let mutable_reference = |reference: VarId| {
        f.binds_reference(reference) && f.var_tys.get(&reference).is_some_and(mutable_reference_ty)
    };
    for (place, access, span) in loan_accesses(f, instr, callees, (addresses, callee_slots)) {
        if let Some(reference) = access_conflict(
            state,
            generations,
            active,
            (&place, access),
            mutable_reference,
        ) {
            return Err(conflict(&place, reference, span));
        }
    }
    Ok(())
}

/// The loan of the lattice MIR's `loan` is.
fn lent(loan: &mojito_mir::mir::MirLoan) -> Loan {
    Loan {
        place: LoanPlace::of(&loan.place),
        mutable: loan.mutable,
        lends: Lends::of(loan.interior.as_ref()),
        shared: loan.shared,
        setup: loan.setup,
    }
}

/// The backward liveness of reference variables the loan check reads; an
/// instruction inside a `try` only reads.
struct ReferenceLiveness<'a> {
    outside: &'a HashSet<*const MirInstr>,
    addresses: &'a OperandAddresses,
}

impl BackwardScan for ReferenceLiveness<'_> {
    type State = HashSet<VarId>;

    fn join(&self, state: &mut HashSet<VarId>, other: &HashSet<VarId>) {
        state.extend(other);
    }

    fn transfer(&self, live: &mut HashSet<VarId>, instr: &MirInstr) {
        if self.outside.contains(&std::ptr::from_ref(instr))
            && let Some(def) = loan_liveness_def(instr)
        {
            live.remove(&def);
        }
        live.extend(
            var_uses(instr, self.addresses)
                .into_iter()
                .map(|(used, _)| used),
        );
    }

    fn enters(&self, _instr: &MirInstr) -> bool {
        true
    }
}

/// The loan generations reaching each instruction, which no instruction
/// inside a `try` changes.
struct LoanScan<'a> {
    dests: BTreeMap<u32, Option<MirInteriorOrigin>>,
    outside: &'a HashSet<*const MirInstr>,
    addresses: &'a OperandAddresses,
}

impl ForwardScan for LoanScan<'_> {
    type State = LoanGenerationState;

    fn join(
        &self,
        state: &LoanGenerationState,
        other: &LoanGenerationState,
    ) -> LoanGenerationState {
        join_loan_generation_states(state.clone(), other)
    }

    fn transfer(&self, state: &mut LoanGenerationState, instr: &MirInstr) {
        if self.outside.contains(&std::ptr::from_ref(instr)) {
            transfer_loan_generation(state, instr, &self.dests, self.addresses);
        }
    }

    fn raise_seed(&self, state: &LoanGenerationState) -> LoanGenerationState {
        state.clone()
    }

    fn enters(&self, _instr: &MirInstr) -> bool {
        true
    }
}
