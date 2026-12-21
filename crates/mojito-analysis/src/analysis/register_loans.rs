//! MIR's reading of drop elaboration's register-loan facts: the rules of
//! `mojito_mir::mir::register_loan_lattice`, keyed by register and
//! instruction.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_mir::mir::register_loan_lattice::{
    DropFactsState, DropLoanGeneration, RegisterLoanStep, arguments_by_value, loads_bits,
    named_storage, names_operand_storage, owns_bits, receiver_loads, tracked_pointer,
};
pub(super) use mojito_mir::mir::register_loan_lattice::{RegisterUses, aliases_owned_storage};
use mojito_mir::mir::{
    CallArguments, Callee, OperandAddresses, ParameterContract, RegisterEnds, receiver_ty,
};
use mojito_types::types::{Ty, TyKind};

/// Which operand registers an instruction receives by value, as the callee's
/// declared contract says: a concrete register-passable `read` or `var`
/// parameter is loaded at call setup, while a memory-only one — a generic
/// `T`, a variadic collector, a callee with no declaration (`print`) — takes
/// the argument's address for the whole call.
pub(super) struct ArgumentPassing<'a> {
    declarations: &'a MirDeclarations,
}

impl<'a> ArgumentPassing<'a> {
    pub(super) const fn new(declarations: &'a MirDeclarations) -> Self {
        Self { declarations }
    }

    /// The operand registers `instruction` loads by value, each with its
    /// load rank. The subscript-call forms never reach ownership:
    /// `call_subscript_accessors` rewrites them into their accessors'
    /// calls before MIR verifies.
    pub(super) fn by_value(
        &self,
        instruction: &MirInstr,
        register_types: &HashMap<u32, Ty>,
        addresses: &OperandAddresses,
    ) -> Vec<(u32, usize)> {
        let declarations = self.declarations;
        let operands = addresses.operands(instruction);
        let receiver_by_value = |callee: Callee, receiver: Reg, loaded: &mut Vec<(u32, usize)>| {
            // A requirement's receiver is a bound parameter, which is
            // memory-only.
            if let Callee::Declared(declaration) = callee
                && receiver_loads(declarations, declaration, register_types.get(&receiver.0))
            {
                loaded.push((receiver.0, 0));
            }
        };
        let arguments_by_value = |arguments: &CallArguments,
                                  contract: &ParameterContract,
                                  offset: usize,
                                  loaded: &mut Vec<(u32, usize)>| {
            let bound = arguments
                .bindings(contract)
                .into_iter()
                .map(|argument| (argument.reg.0, argument.placed, argument.binding));
            arguments_by_value(declarations, bound, contract, offset, loaded);
        };
        match instruction {
            MirInstr::Call {
                func, args, spread, ..
            } => Callee::direct(declarations, &func.0).map_or_default(|callee| {
                let mut loaded = Vec::new();
                // A call of a method passes its receiver as operand 0.
                let (receiver, arguments) =
                    CallArguments::of_call(args, operands, *spread, declarations.function(&func.0));
                if let Some(receiver) = receiver
                    && receiver.place.is_none()
                {
                    receiver_by_value(callee, receiver.reg, &mut loaded);
                }
                arguments_by_value(
                    &arguments,
                    &callee.contract(),
                    usize::from(receiver.is_some()),
                    &mut loaded,
                );
                loaded
            }),
            MirInstr::MethodCall { args, spread, .. }
            | MirInstr::CallParam { args, spread, .. } => {
                Callee::of_method_call(declarations, instruction, register_types).map_or_default(
                    |callee| {
                        let mut loaded = Vec::new();
                        let recv = instruction.method_receiver();
                        if let Some(recv) = recv
                            && operands.receiver.is_none()
                        {
                            receiver_by_value(callee, recv, &mut loaded);
                        }
                        let arguments = CallArguments::new(args, operands, *spread);
                        arguments_by_value(
                            &arguments,
                            &callee.contract(),
                            usize::from(recv.is_some()),
                            &mut loaded,
                        );
                        loaded
                    },
                )
            }
            MirInstr::BinOp {
                a,
                b,
                resolved: Some(name),
                refined_bound,
                ..
            } => Callee::resolve(
                declarations,
                name,
                receiver_ty(*a, register_types),
                refined_bound
                    .as_deref()
                    .map(|bound| bound.traits.as_slice()),
            )
            .map_or_default(|callee| {
                let mut loaded = Vec::new();
                receiver_by_value(callee, *a, &mut loaded);
                let arguments = CallArguments {
                    args: std::slice::from_ref(b),
                    ..CallArguments::default()
                };
                arguments_by_value(&arguments, &callee.contract(), 1, &mut loaded);
                loaded
            }),
            MirInstr::CallIndirect {
                callee,
                resolved,
                args,
                instantiated_contract,
                spread,
                ..
            } => {
                let arguments = CallArguments::new(args, operands, *spread);
                let mut loaded = Vec::new();
                let contract = instantiated_contract
                    .as_ref()
                    .or_else(|| register_types.get(&callee.0));
                if let Some(TyKind::Func(function)) = contract.map(Ty::kind) {
                    arguments_by_value(&arguments, &function.as_ref().into(), 0, &mut loaded);
                } else if let Some(declaration) = resolved
                    .as_deref()
                    .and_then(|name| declarations.function(name))
                {
                    arguments_by_value(&arguments, &declaration.into(), 1, &mut loaded);
                }
                loaded
            }
            // The rest run callee code or consume a whole value: none loads a
            // scalar operand.
            MirInstr::Try { .. } => Vec::new(),
            _ => {
                let mut operands = Vec::new();
                mojito_mir::mir::verify::instruction_operand_regs(instruction, &mut operands);
                operands
                    .into_iter()
                    .enumerate()
                    .map(|(rank, operand)| (operand.0, rank))
                    .collect()
            }
        }
    }
}

/// The forward facts drop elaboration reads, from one walk of the
/// structured body (`walk_forward`, entering every region op): the loan
/// generations reaching each instruction and each block's ends, the roots
/// each instruction consumes through its operand registers, and the owned
/// registers each instruction, region op, and terminator defines or ends.
/// Keyed by node address, which is stable while the body is borrowed; an
/// instruction the walk never reaches has no generations and consumes
/// nothing.
pub(super) struct DropFacts {
    /// The distinct generation states the walk passed through.
    states: Vec<LoanGenerationState>,
    /// The state reaching each instruction, region ops included.
    before: HashMap<*const MirInstr, usize>,
    uses: HashMap<*const MirInstr, RegisterUses>,
    blocks: HashMap<*const MirBlock, BlockFacts>,
    /// The owned registers each region op defines, and those it ends.
    ops: HashMap<*const MirInstr, OpRegisters>,
    unreached: LoanGenerationState,
    unused: RegisterUses,
    no_registers: Vec<ValueRef>,
}

/// The owned registers one region op defines and ends.
#[derive(Default)]
struct OpRegisters {
    /// Its owned results, and for a raising instruction's raise-edge `if`
    /// the instruction's owned results, which exist on its normal path
    /// alone.
    defined: Vec<ValueRef>,
    /// What it takes ownership of: a loop's operands.
    ended: Vec<ValueRef>,
}

impl DropFacts {
    /// Walk `f` forward from its entry, where no generation is active and
    /// no register carries a loan. A raise hands its handler the
    /// generations and no register: no SSA handle survives into a region
    /// entered by raise.
    pub(super) fn new(
        f: &MirFunction,
        declarations: &MirDeclarations,
        loan_roots: &BTreeMap<u32, DropLoanGeneration>,
        generation_dests: &BTreeMap<u32, Option<MirInteriorOrigin>>,
        passing: &ArgumentPassing,
        values: &DropValues,
        exits: &[VarId],
    ) -> Self {
        let ends = RegisterEnds::new(f, declarations);
        let scan = DropFactsScan {
            loan_roots,
            generation_dests,
            reg_types: &f.reg_types,
            values,
            ends: &ends,
            declarations,
            exits,
        };
        let mut observer = DropFactsObserver {
            scan: &scan,
            passing,
            raise_flags: HashMap::new(),
            facts: Self {
                states: Vec::new(),
                before: HashMap::new(),
                uses: HashMap::new(),
                blocks: HashMap::new(),
                ops: HashMap::new(),
                unreached: LoanGenerationState::default(),
                unused: RegisterUses::none(),
                no_registers: Vec::new(),
            },
        };
        // The observer never refuses an instruction.
        let _ = walk_forward(&scan, DropFactsState::default(), &f.body, &mut observer);
        observer.facts
    }

    /// The generations reaching `instr`.
    pub(super) fn before(&self, instr: &MirInstr) -> &LoanGenerationState {
        self.before
            .get(&std::ptr::from_ref(instr))
            .map_or(&self.unreached, |index| &self.states[*index])
    }

    /// The parts `instr` consumes through its operand registers.
    pub(super) fn uses(&self, instr: &MirInstr) -> &RegisterUses {
        self.uses
            .get(&std::ptr::from_ref(instr))
            .unwrap_or(&self.unused)
    }

    /// Follow `from`'s block to `to`, where the caller moved it.
    pub(super) fn moved_block(&mut self, from: *const MirBlock, to: &MirBlock) {
        if let Some(moved) = self.blocks.remove(&from) {
            self.blocks.insert(std::ptr::from_ref(to), moved);
        }
    }

    /// The generations entering `block`.
    pub(super) fn entry(&self, block: &MirBlock) -> &LoanGenerationState {
        self.blocks
            .get(&std::ptr::from_ref(block))
            .map_or(&self.unreached, |facts| &self.states[facts.entry])
    }

    /// The generations at `block`'s terminator; `None` when the walk never
    /// reaches it.
    pub(super) fn end(&self, block: &MirBlock) -> Option<&LoanGenerationState> {
        self.blocks
            .get(&std::ptr::from_ref(block))
            .and_then(|facts| facts.end)
            .map(|index| &self.states[index])
    }

    /// Which of the variables the walk tracks the ending of have ended on
    /// every path to `block`'s terminator, a whole transfer's or teardown's;
    /// `None` when the walk never reaches it.
    pub(super) fn ended(&self, block: &MirBlock) -> Option<&BTreeSet<VarId>> {
        self.blocks
            .get(&std::ptr::from_ref(block))
            .and_then(|facts| facts.end.map(|_| &facts.ended))
    }

    /// The parts `block`'s terminator consumes through the values it
    /// yields, as an op's result takes each value over.
    pub(super) fn yielded(&self, block: &MirBlock) -> &RegisterUses {
        self.blocks
            .get(&std::ptr::from_ref(block))
            .map_or(&self.unused, |facts| &facts.yielded)
    }

    /// The owned registers `block`'s terminator takes ownership of
    /// ([`RegisterEnds::consumed_by`]): what it carries out of its region,
    /// returns, or raises, a use at the terminator and no death.
    pub(super) fn term_ended(&self, block: &MirBlock) -> &[ValueRef] {
        self.blocks
            .get(&std::ptr::from_ref(block))
            .map_or(&self.no_registers, |facts| &facts.term_ended)
    }

    /// The owned registers the region op `op` defines: its owned results,
    /// and a raising instruction's when `op` is its raise-edge `if`.
    pub(super) fn op_defined(&self, op: &MirInstr) -> &[ValueRef] {
        self.ops
            .get(&std::ptr::from_ref(op))
            .map_or(&self.no_registers, |registers| &registers.defined)
    }

    /// The owned registers the region op `op` takes ownership of: a loop's
    /// operands.
    pub(super) fn op_ended(&self, op: &MirInstr) -> &[ValueRef] {
        self.ops
            .get(&std::ptr::from_ref(op))
            .map_or(&self.no_registers, |registers| &registers.ended)
    }

    fn intern(&mut self, state: &LoanGenerationState) -> usize {
        if self.states.last() != Some(state) {
            self.states.push(state.clone());
        }
        self.states.len() - 1
    }
}

/// What [`DropFacts`] keeps per block.
struct BlockFacts {
    entry: usize,
    end: Option<usize>,
    yielded: RegisterUses,
    ended: BTreeSet<VarId>,
    term_ended: Vec<ValueRef>,
}

/// The forward walk [`DropFacts`] records.
struct DropFactsScan<'a> {
    loan_roots: &'a BTreeMap<u32, DropLoanGeneration>,
    generation_dests: &'a BTreeMap<u32, Option<MirInteriorOrigin>>,
    reg_types: &'a HashMap<u32, Ty>,
    values: &'a DropValues,
    ends: &'a RegisterEnds<'a>,
    declarations: &'a MirDeclarations,
    /// The variables whose ending the walk tracks: the split `deinit`
    /// parameters, which every exit ends unless a path already did.
    exits: &'a [VarId],
}

impl DropFactsScan<'_> {
    /// The step of `instruction`, read off its form.
    fn step(&self, instruction: &MirInstr) -> RegisterLoanStep<u32> {
        let register_types = self.reg_types;
        let declarations = self.declarations;
        let values = self.values;
        let addresses = self.ends.addresses();
        let ty = |reg: &Reg| register_types.get(&reg.0);
        // The part a place reaches, and the reference it is reached through.
        let reached = |place: &MirPlace| {
            std::iter::once(values.access(place)).chain(place.through.map(|v| values.whole(v)))
        };
        let mut operands = Vec::new();
        mojito_mir::mir::verify::instruction_operand_regs(instruction, &mut operands);
        let mut single_hop = None;
        let owns_bits = match instruction {
            MirInstr::LoadPlace { dest, place }
                if owns_bits(place.ty.as_ref().or_else(|| ty(dest)), declarations)
                    && owns_bits(ty(dest), declarations) =>
            {
                Some(dest.0)
            }
            MirInstr::ReadRef { dest, .. } if owns_bits(ty(dest), declarations) => Some(dest.0),
            _ => None,
        };

        // `MakeRef` creates a transient handle directly into its place root.  That
        // root is not necessarily an established reference generation itself (for
        // example `box.value` where `box` merely *contains* a stored reference), so
        // the generation closure cannot discover it. Retain the storage root
        // through every SSA consumer of the handle; `through` additionally keeps a
        // substituted reference binding alive when the place was reached via one.
        //
        // `LoadPlace` needs the same retention for a different reason: it reads the
        // place shallowly, so a pointer-owning (lifecycle) result register aliases
        // the root's storage until a `CopyValue` runs the copy lifecycle or a
        // consuming call finishes. Dropping the root between the load and that
        // consumer would free storage the pending register still references, so
        // an aggregate (or unknown-typed) result retains through every consumer
        // (`aliased`), as Mojo destroys `h` once `h.c`'s copy is made.
        // A scalar read owns its bits, but the read is still a borrow of its
        // owner that lasts through the instruction consuming the register (Mojo
        // passes `t.n` to `print` as a reference to `t`, which therefore outlives
        // the call): the root is retained for that single hop only.
        let mut made = BTreeSet::new();
        let mut aliased = BTreeSet::new();
        match instruction {
            MirInstr::MakeRef { place, .. } => made.extend(reached(place)),
            MirInstr::LoadPlace { dest, place } => {
                if place
                    .ty
                    .as_ref()
                    .or_else(|| ty(dest))
                    .is_none_or(|ty| aliases_owned_storage(ty, declarations))
                {
                    aliased.extend(reached(place));
                } else {
                    single_hop = Some((dest.0, reached(place).collect()));
                }
            }
            _ => {}
        }

        // A method call returning `ref T` (no adapter) establishes a transient
        // handle to the storage its receiver operand addresses, as upstream's
        // call reads its `!lit.ref` receiver; a by-value receiver carries no
        // storage to seed. Unlike `MakeRef`, the handle is produced by the
        // callee, so no explicit loan generation exists at this instruction.
        // Seed the destination register with the receiver root directly;
        // subsequent `ReadRef`/call uses then keep that caller slot alive until
        // the handle has actually been consumed.
        let receiver = || addresses.operands(instruction).receiver;
        let reference_receiver_place = match instruction {
            MirInstr::MethodCall {
                reference_result: Some(_),
                result_adapter: None,
                ..
            }
            | MirInstr::CallParam {
                reference_result: Some(_),
                result_adapter: None,
                ..
            } => receiver(),
            // A method call returning a tracked pointer (`xs.unsafe_ptr()`, an
            // `origin_of(self)` or place `origin` argument) hands out a handle into
            // the receiver's storage the same way: the receiver must outlive
            // every consumer of the pointer register — a callee reading the
            // pointee included. Untracked and unsafe-any results carry no loan.
            MirInstr::MethodCall { dest, .. } | MirInstr::CallParam { dest, .. }
                if tracked_pointer(ty(dest)) =>
            {
                receiver()
            }
            // A call of a method passes its receiver as operand 0.
            MirInstr::Call { dest, func, .. }
                if declarations.function(&func.0).is_some_and(|declaration| {
                    mojito_mir::mir::passes_receiver(declaration)
                        && (declaration.returns_reference || tracked_pointer(ty(dest)))
                }) =>
            {
                addresses
                    .operands(instruction)
                    .positional
                    .first()
                    .copied()
                    .flatten()
            }
            _ => None,
        };
        let mut seeded = BTreeSet::new();
        if let Some(place) = reference_receiver_place {
            seeded.extend(reached(place));
        }
        // A call, method call, or subscript returning a tracked pointer or a
        // reference keeps alive the storage its result type's origin names,
        // which the operands whose types name that origin carry, as upstream
        // keeps an origin's memory live while a value whose type names it is:
        // `v.get()` over a register-passable `View[origin_of(x)]` keeps `x`.
        let origin_operands = match instruction {
            MirInstr::Call { dest, .. }
            | MirInstr::MethodCall { dest, .. }
            | MirInstr::CallParam { dest, .. }
            | MirInstr::Index { dest, .. }
                if tracked_pointer(ty(dest))
                    || matches!(ty(dest).map(Ty::kind), Some(TyKind::Ref(_))) =>
            {
                let named = named_storage(ty(dest));
                // A tracked pointer a call constructs over a by-address
                // argument (`Pointer(to=x)`) names that argument's storage,
                // as upstream's result origin `origin_of(x)` does.
                let constructs_pointer =
                    matches!(instruction, MirInstr::Call { .. }) && tracked_pointer(ty(dest));
                mojito_mir::mir::call_operands(instruction)
                    .into_iter()
                    .map(|operand| operand.reg)
                    .filter(|operand| {
                        names_operand_storage(&named, ty(operand))
                            || (constructs_pointer && addresses.made(*operand).is_some())
                    })
                    .map(|operand| operand.0)
                    .collect()
            }
            _ => Vec::new(),
        };
        // An element read out of pack storage is the same shallow read as a
        // `LoadPlace`: an aggregate element aliases the pack until its consumer
        // finishes, and a scalar one borrows the pack for that consumer alone.
        if let MirInstr::Index {
            dest,
            intrinsic:
                Some(MirIntrinsicSubscript::TupleStorage | MirIntrinsicSubscript::VariadicStorage),
            ..
        } = instruction
            && let Some(place) = receiver()
        {
            if ty(dest).is_none_or(|ty| aliases_owned_storage(ty, declarations)) {
                seeded.extend(reached(place));
            } else {
                single_hop = Some((dest.0, reached(place).collect()));
            }
        }
        let loads_bits = matches!(
            instruction,
            MirInstr::ReadRef { dest, reference }
                if loads_bits(ty(reference), ty(dest), declarations)
        );
        let call_result = matches!(
            instruction,
            MirInstr::Call { .. }
                | MirInstr::CallIndirect { .. }
                | MirInstr::MethodCall { .. }
                | MirInstr::CallParam { .. }
                | MirInstr::Index { .. }
                | MirInstr::MultiIndex { .. }
                | MirInstr::BinOp {
                    resolved: Some(_),
                    ..
                }
        );
        let mut results = Vec::new();
        mojito_mir::mir::verify::instruction_result_regs(instruction, &mut results);
        let owned = results
            .iter()
            .filter_map(|reg| {
                values
                    .register_root(*reg)
                    .map(|root| (reg.0, values.whole(root)))
            })
            .collect();
        let mut consumed = Vec::new();
        self.ends.consumed(instruction, &mut consumed);
        let mut ended = vars_moved(instruction, addresses);
        ended.extend(
            consumed
                .into_iter()
                .filter_map(|reg| values.register_root(reg)),
        );
        RegisterLoanStep {
            operands: operands.into_iter().map(|reg| reg.0).collect(),
            results: results.into_iter().map(|reg| reg.0).collect(),
            uses: var_uses(instruction, addresses)
                .into_iter()
                .map(|(var, _)| var)
                .collect(),
            reached: made,
            seeded,
            call_result,
            loads_bits,
            origin_operands,
            aliased,
            copies: matches!(
                instruction,
                MirInstr::CopyValue {
                    constructor: Some(_),
                    ..
                }
            ),
            single_hop,
            owns_bits,
            ended,
            owned,
            first_register: values.first_register(),
        }
    }
}

impl ForwardScan for DropFactsScan<'_> {
    type State = DropFactsState<u32>;

    fn join(&self, state: &Self::State, other: &Self::State) -> Self::State {
        state.join(other)
    }

    fn transfer(&self, state: &mut Self::State, instr: &MirInstr) {
        let step = self.step(instr);
        let owners = step.owners(&state.generations, self.loan_roots);
        step.transfer(&owners, &mut state.registers);
        transfer_loan_generation(
            &mut state.generations,
            instr,
            self.generation_dests,
            self.ends.addresses(),
        );
        state.track_exits(
            self.exits,
            var_def(instr),
            vars_moved(instr, self.ends.addresses()),
        );
    }

    fn raise_seed(&self, state: &Self::State) -> Self::State {
        state.raise_seed()
    }

    fn enters(&self, _instr: &MirInstr) -> bool {
        true
    }

    /// Each owned result of a region op is a fresh owned value, upstream's
    /// owned SSA result ([`RegisterLoanState::define_region_result`]).
    fn leave_op(&self, state: &mut Self::State, instr: &MirInstr) {
        let mut results = Vec::new();
        mojito_mir::mir::owned_result_regs(instr, &mut results);
        let regions = mojito_mir::mir::instruction_regions(instr);
        for (index, result) in results.into_iter().enumerate() {
            let Some(root) = self.values.register_root(result) else {
                continue;
            };
            let handed = regions
                .iter()
                .filter_map(|region| handed_values(&region.term).get(index))
                .map(|value| value.0);
            state.registers.define_region_result(
                result.0,
                self.values.whole(root),
                handed,
                self.values.first_register(),
            );
        }
    }
}

/// The observer filling [`DropFacts`].
struct DropFactsObserver<'a> {
    scan: &'a DropFactsScan<'a>,
    passing: &'a ArgumentPassing<'a>,
    /// Each raising instruction's error flag beside its owned results,
    /// which its raise-edge `if` defines.
    raise_flags: HashMap<u32, Vec<ValueRef>>,
    facts: DropFacts,
}

impl ForwardObserver<DropFactsState<u32>> for DropFactsObserver<'_> {
    fn instr(
        &mut self,
        state: &DropFactsState<u32>,
        instr: &MirInstr,
    ) -> Result<(), OwnershipError> {
        let index = self.facts.intern(&state.generations);
        self.facts.before.insert(std::ptr::from_ref(instr), index);
        let mut single_hop = Vec::new();
        let step = self.scan.step(instr);
        let owners = step.owners(&state.generations, self.scan.loan_roots);
        let retained = step.retained(&owners, &state.registers, &mut single_hop);
        let mut uses = RegisterUses::split(retained, single_hop, || {
            self.passing
                .by_value(instr, self.scan.reg_types, self.scan.ends.addresses())
        });
        let raises = instr.raise_edge();
        (uses.defined, uses.ended) = step.register_effects(raises.is_some(), self.scan.values);
        if let Some(raises) = raises {
            let results: Vec<ValueRef> = step.owned.iter().map(|(_, root)| *root).collect();
            if !results.is_empty() {
                self.raise_flags.insert(raises.flag.0, results);
            }
        }
        self.facts.uses.insert(std::ptr::from_ref(instr), uses);
        Ok(())
    }

    fn op(&mut self, state: &DropFactsState<u32>, instr: &MirInstr) {
        let index = self.facts.intern(&state.generations);
        self.facts.before.insert(std::ptr::from_ref(instr), index);
        let values = self.scan.values;
        let mut results = Vec::new();
        mojito_mir::mir::owned_result_regs(instr, &mut results);
        let mut defined = values.register_refs(results);
        if let MirInstr::If { cond, .. } = instr
            && let Some(raised) = self.raise_flags.get(&cond.0)
        {
            defined.extend(raised.iter().copied());
        }
        let mut consumed = Vec::new();
        self.scan.ends.consumed(instr, &mut consumed);
        let ended = values.register_refs(consumed);
        if !defined.is_empty() || !ended.is_empty() {
            self.facts
                .ops
                .insert(std::ptr::from_ref(instr), OpRegisters { defined, ended });
        }
    }

    fn block(
        &mut self,
        entry: &DropFactsState<u32>,
        end: Option<&DropFactsState<u32>>,
        block: &MirBlock,
    ) {
        let entry = self.facts.intern(&entry.generations);
        let mut yielded = RegisterUses::none();
        let term_ended = self
            .scan
            .values
            .register_refs(self.scan.ends.consumed_by(&block.term));
        let ended = end.map_or_default(|state| state.ended.clone());
        let end = end.map(|state| {
            let handed = handed_values(&block.term).iter().map(|value| value.0);
            yielded.retained = state.registers.provenance(handed).into_iter().collect();
            self.facts.intern(&state.generations)
        });
        self.facts.blocks.insert(
            std::ptr::from_ref(block),
            BlockFacts {
                entry,
                end,
                yielded,
                ended,
                term_ended,
            },
        );
    }
}
