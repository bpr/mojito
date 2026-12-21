//! Drop elaboration's register-loan facts, read off a body's ops.
//!
//! They are MIR's `DropFacts` over one generator of the parametric
//! import, by the rules of [`mojito_mir::mir::register_loan_lattice`]: one
//! forward walk ([`walk_forward`], entering every region op) records the
//! loan generations reaching each op and each block's ends, the parts each
//! op uses through its operand values, and the owned values each op,
//! region op, and terminator defines or ends. The walk never refuses an
//! op, and no verdict comes from it.
//!
//! An op is read where it stands for a MIR instruction: a place's steps
//! (`lit.ref.struct_ger`, `mojito.ref_project`) and a slot's declaration
//! (`lit.var_decl`) stand for none and are skipped, and a place's index operands are read as the operands of the
//! op accessing it, before its own, in MIR's operand order. What could not
//! be read is refused before the walk, which reads each op's step once.
//!
//! Upstream keeps an origin's storage live while a value whose type names
//! that origin is, with loans derived from origins; the provenance here is
//! Mojito's stand-in for it, and the `mojito.loans_establish` markers it
//! reads are the divergence the roadmap files.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::OneOpdInterface;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_mir::mir::loan_lattice::LoanGenerationState;
use mojito_mir::mir::register_loan_lattice::{
    DropFactsState, DropLoanGeneration, RegisterLoanStep, RegisterUses, aliases_owned_storage,
    arguments_by_value, loads_bits, named_storage, names_operand_storage, owns_bits,
    receiver_loads, tracked_pointer,
};
use mojito_mir::mir::value_set::ValueRef;
use mojito_mir::mir::{
    ArgumentBinding, Callee, MirDeclarations, ParameterContract, passes_receiver, receiver_value_ty,
};
use mojito_types::types::{Ty, TyKind};

use super::facts::{Body, VarId, place_step, through};
use super::loans::LoanFacts;
use super::region_walk::{ForwardObserver, ForwardScan, region_op, walk_forward};
use super::register_ends::{RegisterEnds, terminator};
use super::values::DropValues;
use crate::export::{mir_ordered_ops, value_register};
use crate::hlcf::ops::{ComptimeYieldOp, IfOp, YieldOp};
use crate::kgen::call::{
    CallIndirectOp, CallOp, CallOpInterface, CallOperands, CallParamOp, RaiseEdgeInterface,
};
use crate::kgen::pog::OptionalType;
use crate::lit::ownership::MarkDestroyedOp;
use crate::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp};
use crate::mojito::call::{CallMethodOp, PayloadResultAdapter, name_of, spread_position};
use crate::mojito::lifecycle::ValueCopyOp;
use crate::mojito::loan::{LoanOperands, LoansEstablishOp};
use crate::mojito::scalar::OperatorCallOp;
use crate::mojito::slot::{PayloadIntrinsic, RefMakeOp, StorageGetOp};
use crate::mojito::variant::constructor;
use crate::rewriter::{operands, region_blocks};
use crate::transforms::callees::deinit_receiver;

pub mod accesses;

use accesses::OpAccesses;

/// The forward facts drop elaboration reads of one generator.
///
/// They are the loan generations reaching each op and each block's ends, the parts each op
/// uses through its operand values, and the owned values each op, region
/// op, and terminator defines or ends. An op the walk never reaches has no
/// generations and uses nothing.
pub struct DropFacts {
    /// The distinct generation states the walk passed through.
    states: Vec<LoanGenerationState>,
    /// The state reaching each op, region ops included.
    before: HashMap<Ptr<Operation>, usize>,
    uses: HashMap<Ptr<Operation>, RegisterUses>,
    blocks: HashMap<Ptr<BasicBlock>, BlockFacts>,
    /// The owned values each region op defines, and those it ends.
    ops: HashMap<Ptr<Operation>, OpRegisters>,
    /// The parts each generation lends, by its marker's register.
    loan_roots: BTreeMap<u32, DropLoanGeneration>,
    /// What drop liveness reads of each op standing for a MIR instruction.
    accesses: HashMap<Ptr<Operation>, OpAccesses>,
    unreached: LoanGenerationState,
    unused: RegisterUses,
    no_registers: Vec<ValueRef>,
    no_accesses: OpAccesses,
}

impl DropFacts {
    /// The generations reaching `op`.
    pub fn before(&self, op: Ptr<Operation>) -> &LoanGenerationState {
        self.before
            .get(&op)
            .map_or(&self.unreached, |index| &self.states[*index])
    }

    /// The parts `op` uses through its operand values.
    pub fn uses(&self, op: Ptr<Operation>) -> &RegisterUses {
        self.uses.get(&op).unwrap_or(&self.unused)
    }

    /// The generations entering `block`.
    pub fn entry(&self, block: Ptr<BasicBlock>) -> &LoanGenerationState {
        self.blocks
            .get(&block)
            .map_or(&self.unreached, |facts| &self.states[facts.entry])
    }

    /// The generations at `block`'s terminator; `None` when the walk never
    /// reaches it.
    pub fn end(&self, block: Ptr<BasicBlock>) -> Option<&LoanGenerationState> {
        self.blocks
            .get(&block)
            .and_then(|facts| facts.end)
            .map(|index| &self.states[index])
    }

    /// Which of the slots the walk tracks the ending of have ended on every
    /// path to `block`'s terminator; `None` when the walk never reaches it.
    pub fn ended(&self, block: Ptr<BasicBlock>) -> Option<&BTreeSet<VarId>> {
        self.blocks
            .get(&block)
            .and_then(|facts| facts.end.map(|_| &facts.ended))
    }

    /// The parts `block`'s terminator uses through the values it yields,
    /// as an op's result takes each value over.
    pub fn yielded(&self, block: Ptr<BasicBlock>) -> &RegisterUses {
        self.blocks
            .get(&block)
            .map_or(&self.unused, |facts| &facts.yielded)
    }

    /// The owned values `block`'s terminator takes ownership of
    /// ([`RegisterEnds::consumed_by`]): what it carries out of its region,
    /// returns, or raises, a use at the terminator and no death.
    pub fn term_ended(&self, block: Ptr<BasicBlock>) -> &[ValueRef] {
        self.blocks
            .get(&block)
            .map_or(&self.no_registers, |facts| &facts.term_ended)
    }

    /// The owned values the region op `op` defines: its owned results, and
    /// a raising call's when `op` is its raise-edge `if`.
    pub fn op_defined(&self, op: Ptr<Operation>) -> &[ValueRef] {
        self.ops
            .get(&op)
            .map_or(&self.no_registers, |registers| &registers.defined)
    }

    /// The owned values the region op `op` takes ownership of: a loop's
    /// operands.
    pub fn op_ended(&self, op: Ptr<Operation>) -> &[ValueRef] {
        self.ops
            .get(&op)
            .map_or(&self.no_registers, |registers| &registers.ended)
    }

    /// The parts each loan generation lends, by its marker's register.
    pub const fn loan_roots(&self) -> &BTreeMap<u32, DropLoanGeneration> {
        &self.loan_roots
    }

    /// Whether `op` stands for a MIR instruction: no region op, place
    /// step, slot declaration, or terminator.
    pub fn stands(&self, op: Ptr<Operation>) -> bool {
        self.accesses.contains_key(&op)
    }

    /// What drop liveness reads of `op` ([`OpAccesses`]); nothing for an op
    /// standing for no MIR instruction.
    pub fn accesses(&self, op: Ptr<Operation>) -> &OpAccesses {
        self.accesses.get(&op).unwrap_or(&self.no_accesses)
    }

    /// Walk the generator `function` forward from its entry, where no
    /// generation is active and no value carries a loan, reading its ops
    /// through `body`, its owned values' ends `ends`, their layout
    /// `values`, and its loans `loans`.
    ///
    /// # Errors
    ///
    /// A type that does not export, a value not named after its register,
    /// or a place whose steps the readers do not read.
    pub(super) fn of(
        ctx: &Context,
        function: Ptr<Operation>,
        body: &Body<'_>,
        ends: &RegisterEnds,
        values: &DropValues,
        loans: &LoanFacts,
    ) -> Result<Self> {
        let declarations = body.reader.types.declarations();
        let signature = declarations.signature(&body.slots.symbol);
        let set = values.set();
        let exits: Vec<VarId> = (0..body.slots.params)
            .filter(|&slot| set.is_split(slot as VarId) && signature.is_deinit(slot))
            .map(|slot| slot as VarId)
            .collect();
        let reader = StepReader {
            ctx,
            body,
            ends,
            values,
            loans,
            declarations,
        };
        let mut loan_roots: BTreeMap<u32, DropLoanGeneration> = BTreeMap::new();
        let mut steps = HashMap::new();
        let mut accesses = HashMap::new();
        let mut region_results = HashMap::new();
        for op in mir_ordered_ops(ctx, function) {
            if let Some(establish) = Operation::get_op::<LoansEstablishOp>(op, ctx) {
                let count = establish
                    .loans(ctx)
                    .map_or_else(|| body.shape(), Ok)?
                    .loans
                    .len();
                let marker = value_register(ctx, op.deref(ctx).get_result(0))?;
                let generation = loan_roots.entry(marker).or_default();
                for place in LoanOperands::of(ctx, op, count).places {
                    generation.add(values.access(body, place)?);
                }
            }
            if region_op(ctx, op) {
                region_results.insert(op, reader.region_results(op));
            } else if !place_step(ctx, op)
                && !terminator(ctx, op)
                && !op
                    .deref(ctx)
                    .results()
                    .any(|value| body.slots.values.contains_key(&value))
            {
                steps.insert(op, reader.op_step(op)?);
                accesses.insert(op, reader.accesses(op)?);
            }
        }
        let scan = DropFactsScan {
            steps: &steps,
            region_results: &region_results,
            loans,
            loan_roots: &loan_roots,
            exits: &exits,
            first_register: set.first_register(),
        };
        let mut observer = DropFactsObserver {
            ctx,
            scan: &scan,
            ends,
            values,
            raise_flags: HashMap::new(),
            facts: Self {
                states: Vec::new(),
                before: HashMap::new(),
                uses: HashMap::new(),
                blocks: HashMap::new(),
                ops: HashMap::new(),
                loan_roots: BTreeMap::new(),
                accesses: HashMap::new(),
                unreached: LoanGenerationState::default(),
                unused: RegisterUses::none(),
                no_registers: Vec::new(),
                no_accesses: OpAccesses::default(),
            },
        };
        // The observer never refuses an op.
        let _ = walk_forward(
            ctx,
            &scan,
            DropFactsState::default(),
            body.slots.entry,
            &mut observer,
        );
        let mut facts = observer.facts;
        facts.loan_roots = loan_roots;
        facts.accesses = accesses;
        Ok(facts)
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

/// The owned values one region op defines and ends.
struct OpRegisters {
    /// Its owned results, and for a raising call's raise-edge `if` the
    /// call's owned results, which exist on its normal path alone.
    defined: Vec<ValueRef>,
    /// What it takes ownership of: a loop's operands.
    ended: Vec<ValueRef>,
}

/// What the walk reads of one op standing for a MIR instruction, read
/// once before it.
struct OpStep {
    step: RegisterLoanStep<Value>,
    /// The operand values the op loads by value, each with its load rank
    /// ([`StepReader::by_value`]).
    by_value: Vec<(Value, usize)>,
    /// The raise flag of a raising call.
    raises: Option<Value>,
    /// The slot it defines whole.
    defines: Option<VarId>,
}

/// One owned result of a region op: the value, its whole root, and the
/// values its arms yield in its place.
type RegionResult = (Value, ValueRef, Vec<Value>);

/// The reader of one body's steps.
struct StepReader<'a> {
    ctx: &'a Context,
    body: &'a Body<'a>,
    ends: &'a RegisterEnds,
    values: &'a DropValues,
    loans: &'a LoanFacts,
    declarations: &'a MirDeclarations,
}

impl StepReader<'_> {
    /// The step of `op`, as MIR's drop facts read the instruction it
    /// stands for.
    fn op_step(&self, op: Ptr<Operation>) -> Result<OpStep> {
        let ctx = self.ctx;
        let declarations = self.declarations;
        let set = self.values.set();
        let results: Vec<Value> = op
            .deref(ctx)
            .results()
            .filter(|value| value_register(ctx, *value).is_ok())
            .collect();
        let split = call_split(ctx, op);
        let raises = raise_flag(ctx, op);
        let dest = match &split {
            Some(_) => results
                .last()
                .copied()
                .filter(|value| Some(*value) != raises),
            None => results.first().copied(),
        };
        let dest_ty = dest.map(|value| self.ty(value)).transpose()?;
        let dest_ty = dest_ty.as_ref();
        let access = Access::carried(ctx, op);
        let loads = Operation::is_op::<RefLoadOp>(op, ctx);

        let mut single_hop = None;
        let mut reached = BTreeSet::new();
        let mut aliased = BTreeSet::new();
        let mut owns = None;
        if loads {
            let reference = op.deref(ctx).get_operand(0);
            match &access[..] {
                // A shallow place read: an aggregate (or unknown-typed)
                // result aliases the place through every consumer, and a
                // scalar one borrows it for one hop.
                [Access::Place(attr)] => {
                    let place_ty = self.optional_ty(&attr.ty)?;
                    let read_ty = place_ty.as_ref().or(dest_ty);
                    if owns_bits(read_ty, declarations) && owns_bits(dest_ty, declarations) {
                        owns = dest;
                    }
                    let parts = self.reached(reference, through(attr))?;
                    if read_ty.is_none_or(|ty| aliases_owned_storage(ty, declarations)) {
                        aliased = parts;
                    } else if let Some(dest) = dest {
                        single_hop = Some((dest, parts));
                    }
                }
                [] if owns_bits(dest_ty, declarations) => owns = dest,
                _ => {}
            }
        }
        // A handle into its place's storage retains the part it reaches,
        // and the reference it is reached through, through every consumer.
        if let Some(make) = Operation::get_op::<RefMakeOp>(op, ctx) {
            let attr = make.place(ctx).map_or_else(|| self.body.shape(), Ok)?;
            reached = self.reached(make.get_operand(ctx), through(&attr))?;
        }

        // A callee-produced handle into the storage its receiver addresses:
        // a method call returning `ref T` (no adapter) or a tracked pointer,
        // or a call of a method returning either.
        let mut seeded = BTreeSet::new();
        let seed_receiver = if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            let gap = call.gap(ctx).map_or_else(|| self.body.shape(), Ok)?;
            let handle =
                gap.refresult && matches!(gap.result_adapter, PayloadResultAdapter::Absent);
            (handle || tracked_pointer(dest_ty))
                .then(|| split.as_ref().and_then(|split| split.leading))
                .flatten()
        } else if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
            let gap = call.gap(ctx).map_or_else(|| self.body.shape(), Ok)?;
            let handle =
                gap.refresult && matches!(gap.result_adapter, PayloadResultAdapter::Absent);
            (handle || tracked_pointer(dest_ty))
                .then(|| split.as_ref().and_then(|split| split.leading))
                .flatten()
        } else if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            let method = call
                .callee(ctx)
                .and_then(|callee| declarations.function(&callee.symbol))
                .is_some_and(|declaration| {
                    passes_receiver(declaration)
                        && (declaration.returns_reference || tracked_pointer(dest_ty))
                });
            method
                .then(|| {
                    split
                        .as_ref()
                        .and_then(|split| split.arguments.first().copied())
                })
                .flatten()
        } else {
            None
        };
        if let Some(receiver) = seed_receiver
            && self.body.addressed(receiver)?.is_some()
        {
            seeded = self.made_reach(receiver)?;
        }
        // An element read out of pack storage is the same shallow read as a
        // place read.
        let storage = Operation::get_op::<StorageGetOp>(op, ctx);
        if let Some(get) = storage
            && matches!(
                get.intrinsic(ctx),
                Some(PayloadIntrinsic::TupleStorage | PayloadIntrinsic::VariadicStorage)
            )
        {
            let base = op.deref(ctx).get_operand(0);
            if self.body.subscripted(base)?.is_some() {
                let parts = self.made_reach(base)?;
                if dest_ty.is_none_or(|ty| aliases_owned_storage(ty, declarations)) {
                    seeded.extend(parts);
                } else if let Some(dest) = dest {
                    single_hop = Some((dest, parts));
                }
            }
        }

        // A call or subscript returning a tracked pointer or a reference
        // keeps alive the storage its result type's origin names, which the
        // operands whose types name that origin carry.
        let call_operands: Option<Vec<Value>> = if Operation::is_op::<CallOp>(op, ctx) {
            split.as_ref().map(|split| split.arguments.clone())
        } else if Operation::is_op::<CallMethodOp>(op, ctx)
            || Operation::is_op::<CallParamOp>(op, ctx)
        {
            split.as_ref().map(|split| {
                split
                    .leading
                    .into_iter()
                    .chain(split.arguments.iter().copied())
                    .collect()
            })
        } else {
            storage.map(|_| operands(ctx, op))
        };
        let mut origin_operands = Vec::new();
        if let Some(candidates) = call_operands
            && (tracked_pointer(dest_ty) || matches!(dest_ty.map(Ty::kind), Some(TyKind::Ref(_))))
        {
            let named = named_storage(dest_ty);
            let constructs_pointer =
                Operation::is_op::<CallOp>(op, ctx) && tracked_pointer(dest_ty);
            for operand in candidates {
                let ty = self.ty(operand)?;
                if names_operand_storage(&named, Some(&ty))
                    || (constructs_pointer && self.body.addressed(operand)?.is_some())
                {
                    origin_operands.push(operand);
                }
            }
        }

        let loads_bits = loads
            && access.is_empty()
            && loads_bits(
                Some(&self.ty(op.deref(ctx).get_operand(0))?),
                dest_ty,
                declarations,
            );
        let call_result =
            split.is_some() || storage.is_some() || Operation::is_op::<OperatorCallOp>(op, ctx);
        let owned = results
            .iter()
            .filter_map(|value| {
                self.values
                    .register_root(*value)
                    .map(|root| (*value, set.whole(root)))
            })
            .collect();
        let mut ended = self.moved_slots(op)?;
        ended.extend(
            self.ends
                .consumed(op)
                .iter()
                .filter_map(|value| self.values.register_root(*value)),
        );
        let step = RegisterLoanStep {
            operands: self.mir_operands(op),
            results,
            uses: self.loans.uses(op).to_vec(),
            reached,
            seeded,
            call_result,
            loads_bits,
            origin_operands,
            aliased,
            copies: Operation::is_op::<ValueCopyOp>(op, ctx) && constructor(ctx, op).is_some(),
            single_hop,
            owns_bits: owns,
            ended,
            owned,
            first_register: set.first_register(),
        };
        Ok(OpStep {
            by_value: self.by_value(op, &step.operands)?,
            step,
            raises,
            defines: self.defined_slot(op)?,
        })
    }

    /// The owned results of the region op `op`, each with the values its
    /// arms yield in its place.
    fn region_results(&self, op: Ptr<Operation>) -> Vec<RegionResult> {
        let ctx = self.ctx;
        let set = self.values.set();
        let terminators: Vec<Ptr<Operation>> = region_blocks(ctx, op)
            .into_iter()
            .filter_map(|block| block.deref(ctx).get_tail())
            .collect();
        let mut results = Vec::new();
        for (index, result) in op.deref(ctx).results().enumerate() {
            let Some(root) = self.values.register_root(result) else {
                continue;
            };
            let handed = terminators
                .iter()
                .filter_map(|terminator| handed_values(ctx, *terminator).get(index).copied())
                .collect();
            results.push((result, set.whole(root), handed));
        }
        results
    }

    /// The operand values of `op` in MIR's operand order: the index
    /// operands of the places it accesses, then its own operands standing
    /// for registers, a write through a reference register's reference
    /// before its value.
    fn mir_operands(&self, op: Ptr<Operation>) -> Vec<Value> {
        let ctx = self.ctx;
        let all = operands(ctx, op);
        let mut ordered = Vec::new();
        for operand in &all {
            if operand
                .defining_op()
                .is_some_and(|defining| place_step(ctx, defining))
            {
                ordered.extend(self.body.index_operands(*operand));
            }
        }
        let mut own: Vec<Value> = all
            .into_iter()
            .filter(|value| value_register(ctx, *value).is_ok())
            .collect();
        if Operation::is_op::<RefStoreOp>(op, ctx) && Access::carried(ctx, op).is_empty() {
            own.reverse();
        }
        ordered.extend(own);
        ordered
    }

    /// The operand values `op` loads by value, each with its load rank, as
    /// the callee's declared contract says: a concrete register-passable
    /// `read` or `var` parameter is loaded at call setup, while a
    /// memory-only one takes the argument's address for the whole call.
    /// An op running no callee ranks its operands `ordered` by position.
    fn by_value(&self, op: Ptr<Operation>, ordered: &[Value]) -> Result<Vec<(Value, usize)>> {
        let ctx = self.ctx;
        let declarations = self.declarations;
        let mut loaded = Vec::new();
        if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            let (Some(callee), Some(gap), Some(split)) =
                (call.callee(ctx), call.gap(ctx), call_split(ctx, op))
            else {
                return Ok(loaded);
            };
            let Some(declaration) = declarations.function(&callee.symbol) else {
                return Ok(loaded);
            };
            let spread = spread_position(&gap.spread);
            // A call of a method passes its receiver as operand 0.
            let (arguments, spread, offset) = match split.arguments.split_first() {
                Some((receiver, rest)) if passes_receiver(declaration) => {
                    if !self.placed(*receiver)?
                        && receiver_loads(declarations, declaration, Some(&self.ty(*receiver)?))
                    {
                        loaded.push((*receiver, 0));
                    }
                    (rest, spread.and_then(|position| position.checked_sub(1)), 1)
                }
                _ => (split.arguments.as_slice(), spread, 0),
            };
            self.arguments(arguments, spread, &declaration.into(), offset, &mut loaded)?;
        } else if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            let (Some(gap), Some(split)) = (call.gap(ctx), call_split(ctx, op)) else {
                return Ok(loaded);
            };
            let Some(receiver) = split.leading else {
                return Ok(loaded);
            };
            let receiver_ty = self.ty(receiver)?;
            let bound = gap.refined_bound.export();
            let Some(callee) = name_of(&gap.resolved).and_then(|name| {
                Callee::resolve(
                    declarations,
                    &name,
                    Some(receiver_value_ty(&receiver_ty)),
                    bound.as_deref().map(|bound| bound.traits.as_slice()),
                )
            }) else {
                return Ok(loaded);
            };
            if !self.placed(receiver)? {
                self.receiver(callee, receiver, &receiver_ty, &mut loaded);
            }
            let spread = spread_position(&gap.spread);
            self.arguments(&split.arguments, spread, &callee.contract(), 1, &mut loaded)?;
        } else if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
            let (Some(witness), Some(gap), Some(split)) =
                (call.callee(ctx), call.gap(ctx), call_split(ctx, op))
            else {
                return Ok(loaded);
            };
            let witness = witness.export(ctx, self.body.reader.types.params())?;
            let Some(callee) = Callee::witness(declarations, &witness) else {
                return Ok(loaded);
            };
            if let Some(receiver) = split.leading
                && !self.placed(receiver)?
            {
                self.receiver(callee, receiver, &self.ty(receiver)?, &mut loaded);
            }
            let spread = spread_position(&gap.spread);
            let offset = usize::from(split.leading.is_some());
            self.arguments(
                &split.arguments,
                spread,
                &callee.contract(),
                offset,
                &mut loaded,
            )?;
        } else if let Some(call) = Operation::get_op::<OperatorCallOp>(op, ctx) {
            let (Some(gap), &[a, b]) = (call.gap(ctx), operands(ctx, op).as_slice()) else {
                return Ok(loaded);
            };
            let receiver_ty = self.ty(a)?;
            let bound = gap.refined_bound.export();
            if let Some(callee) = Callee::resolve(
                declarations,
                &gap.resolved,
                Some(receiver_value_ty(&receiver_ty)),
                bound.as_deref().map(|bound| bound.traits.as_slice()),
            ) {
                self.receiver(callee, a, &receiver_ty, &mut loaded);
                let contract = callee.contract();
                let binding = contract.bind_arguments(1, None)[0];
                arguments_by_value(
                    declarations,
                    [(b, false, binding)],
                    &contract,
                    1,
                    &mut loaded,
                );
            }
        } else if let Some(call) = Operation::get_op::<CallIndirectOp>(op, ctx) {
            let (Some(gap), Some(split)) = (call.gap(ctx), call_split(ctx, op)) else {
                return Ok(loaded);
            };
            let spread = spread_position(&gap.spread);
            let contract = match (gap.instantiated_contract, split.leading) {
                (OptionalType::Some(ty), _) => Some(self.body.reader.types.export(ctx, ty)?),
                (OptionalType::Absent, Some(callee)) => Some(self.ty(callee)?),
                (OptionalType::Absent, None) => None,
            };
            if let Some(TyKind::Func(function)) = contract.as_ref().map(Ty::kind) {
                let contract = function.as_ref().into();
                self.arguments(&split.arguments, spread, &contract, 0, &mut loaded)?;
            } else if let Some(declaration) =
                name_of(&gap.resolved).and_then(|name| declarations.function(&name))
            {
                self.arguments(
                    &split.arguments,
                    spread,
                    &declaration.into(),
                    1,
                    &mut loaded,
                )?;
            }
        } else {
            loaded.extend(
                ordered
                    .iter()
                    .enumerate()
                    .map(|(rank, operand)| (*operand, rank)),
            );
        }
        Ok(loaded)
    }

    /// Push `receiver`, of type `ty`, at rank zero when `callee` takes it
    /// by value. A requirement's receiver is a bound parameter, which is
    /// memory-only.
    fn receiver(&self, callee: Callee, receiver: Value, ty: &Ty, loaded: &mut Vec<(Value, usize)>) {
        if let Callee::Declared(declaration) = callee
            && receiver_loads(self.declarations, declaration, Some(ty))
        {
            loaded.push((receiver, 0));
        }
    }

    /// Push each of `arguments`, a call's spreading the one at `spread`,
    /// that `contract` loads by value, ranked after `offset` receiver
    /// slots.
    fn arguments(
        &self,
        arguments: &[Value],
        spread: Option<usize>,
        contract: &ParameterContract<'_>,
        offset: usize,
        loaded: &mut Vec<(Value, usize)>,
    ) -> Result<()> {
        let bindings: Vec<ArgumentBinding> = contract.bind_arguments(arguments.len(), spread);
        let mut bound = Vec::with_capacity(arguments.len());
        for (argument, binding) in arguments.iter().zip(bindings) {
            bound.push((*argument, self.placed(*argument)?, binding));
        }
        arguments_by_value(self.declarations, bound, contract, offset, loaded);
        Ok(())
    }

    /// The slots `op` ends by moving them, MIR's `vars_moved`: a slot's
    /// move, a `deinit` parameter's or pack's end before the exit, a
    /// `deinit`-receiver call's whole receiver, a whole slot marked
    /// destroyed, and a move of a slot's whole value not reached through a
    /// reference, through rebinds that name the same storage.
    fn moved_slots(&self, op: Ptr<Operation>) -> Result<Vec<VarId>> {
        let ctx = self.ctx;
        let body = self.body;
        let reference = || op.deref(ctx).get_operand(0);
        if Operation::is_op::<LoadConsumeOp>(op, ctx) {
            return Ok(match &Access::carried(ctx, op)[..] {
                [Access::Use(attr)] if attr.mode.export().moves() => vec![body.slot(reference())?],
                [Access::Place(attr)] if through(attr).is_none() => {
                    let (root, path) = body.place_keys(reference())?;
                    path.is_empty().then_some(root).into_iter().collect()
                }
                _ => Vec::new(),
            });
        }
        if let Some(mark) = Operation::get_op::<MarkDestroyedOp>(op, ctx) {
            let reference = mark.get_operand(ctx);
            if mark.place(ctx).is_none() {
                return Ok(vec![body.slot(reference)?]);
            }
            let (root, path) = body.place_keys(reference)?;
            return Ok(path.is_empty().then_some(root).into_iter().collect());
        }
        if let Some(receiver) = deinit_receiver(ctx, op, self.declarations)
            && let Some(place) = body.addressed(receiver)?
            && place.path.is_empty()
        {
            return Ok(vec![place.root]);
        }
        Ok(Vec::new())
    }

    /// The slot `op` defines whole, MIR's `var_def`: a `lit.ref.store`
    /// into a slot.
    fn defined_slot(&self, op: Ptr<Operation>) -> Result<Option<VarId>> {
        let ctx = self.ctx;
        if Operation::is_op::<RefStoreOp>(op, ctx)
            && let [Access::Store(_)] = Access::carried(ctx, op)[..]
        {
            return self.body.slot(op.deref(ctx).get_operand(1)).map(Some);
        }
        Ok(None)
    }

    /// The parts a place reached by `reference`, accessed through the slot
    /// `through`, keeps alive: the part it reaches and the reference.
    fn reached(&self, reference: Value, through: Option<VarId>) -> Result<BTreeSet<ValueRef>> {
        let set = self.values.set();
        let mut parts = BTreeSet::from([self.values.access(self.body, reference)?]);
        parts.extend(through.map(|slot| set.whole(slot)));
        Ok(parts)
    }

    /// The parts the place of the `mojito.ref_make` `value` is keeps alive.
    fn made_reach(&self, value: Value) -> Result<BTreeSet<ValueRef>> {
        let ctx = self.ctx;
        let make = value
            .defining_op()
            .and_then(|op| Operation::get_op::<RefMakeOp>(op, ctx))
            .map_or_else(|| self.body.shape(), Ok)?;
        let attr = make.place(ctx).map_or_else(|| self.body.shape(), Ok)?;
        self.reached(make.get_operand(ctx), through(&attr))
    }

    /// Whether a call passes `value` by address.
    fn placed(&self, value: Value) -> Result<bool> {
        Ok(self.body.addressed(value)?.is_some())
    }

    /// The MIR type of `value`.
    fn ty(&self, value: Value) -> Result<Ty> {
        self.body
            .reader
            .types
            .export(self.ctx, value.get_type(self.ctx))
    }

    /// The MIR type `ty` names, when it names one.
    fn optional_ty(&self, ty: &OptionalType) -> Result<Option<Ty>> {
        match ty {
            OptionalType::Some(ty) => self.body.reader.types.export(self.ctx, *ty).map(Some),
            OptionalType::Absent => Ok(None),
        }
    }
}

/// The forward walk [`DropFacts`] records.
struct DropFactsScan<'a> {
    steps: &'a HashMap<Ptr<Operation>, OpStep>,
    region_results: &'a HashMap<Ptr<Operation>, Vec<RegionResult>>,
    loans: &'a LoanFacts,
    loan_roots: &'a BTreeMap<u32, DropLoanGeneration>,
    /// The slots whose ending the walk tracks: the split `deinit`
    /// parameters, which every exit ends unless a path already did.
    exits: &'a [VarId],
    /// The first owned value's root: roots below it are slots'.
    first_register: VarId,
}

impl ForwardScan for DropFactsScan<'_> {
    type State = DropFactsState<Value>;

    fn join(&self, state: &Self::State, other: &Self::State) -> Self::State {
        state.join(other)
    }

    fn transfer(&self, state: &mut Self::State, op: Ptr<Operation>) {
        let Some(step) = self.steps.get(&op) else {
            return;
        };
        let owners = step.step.owners(&state.generations, self.loan_roots);
        step.step.transfer(&owners, &mut state.registers);
        self.loans.apply(&mut state.generations, op);
        state.track_exits(self.exits, step.defines, step.step.ended.iter().copied());
    }

    fn raise_seed(&self, state: &Self::State) -> Self::State {
        state.raise_seed()
    }

    /// Each owned result of a region op is a fresh owned value, upstream's
    /// owned SSA result.
    fn leave_op(&self, state: &mut Self::State, op: Ptr<Operation>) {
        for (result, root, handed) in self.region_results.get(&op).into_iter().flatten() {
            state.registers.define_region_result(
                *result,
                *root,
                handed.iter().copied(),
                self.first_register,
            );
        }
    }
}

/// The observer filling [`DropFacts`].
struct DropFactsObserver<'a> {
    ctx: &'a Context,
    scan: &'a DropFactsScan<'a>,
    ends: &'a RegisterEnds,
    values: &'a DropValues,
    /// Each raising call's flag beside its owned results, which its
    /// raise-edge `if` defines.
    raise_flags: HashMap<Value, Vec<ValueRef>>,
    facts: DropFacts,
}

impl ForwardObserver<DropFactsState<Value>> for DropFactsObserver<'_> {
    fn op(
        &mut self,
        state: &DropFactsState<Value>,
        op: Ptr<Operation>,
    ) -> std::result::Result<(), mojito_common::error::OwnershipError> {
        let Some(step) = self.scan.steps.get(&op) else {
            return Ok(());
        };
        let index = self.facts.intern(&state.generations);
        self.facts.before.insert(op, index);
        let mut single_hop = Vec::new();
        let owners = step.step.owners(&state.generations, self.scan.loan_roots);
        let retained = step
            .step
            .retained(&owners, &state.registers, &mut single_hop);
        let mut uses = RegisterUses::split(retained, single_hop, || step.by_value.clone());
        (uses.defined, uses.ended) = step
            .step
            .register_effects(step.raises.is_some(), self.values.set());
        if let Some(flag) = step.raises {
            let results: Vec<ValueRef> = step.step.owned.iter().map(|(_, root)| *root).collect();
            if !results.is_empty() {
                self.raise_flags.insert(flag, results);
            }
        }
        self.facts.uses.insert(op, uses);
        Ok(())
    }

    fn region_op(&mut self, state: &DropFactsState<Value>, op: Ptr<Operation>) {
        let ctx = self.ctx;
        let index = self.facts.intern(&state.generations);
        self.facts.before.insert(op, index);
        let mut defined = self.values.register_refs(op.deref(ctx).results());
        if Operation::is_op::<IfOp>(op, ctx)
            && let Some(raised) = self.raise_flags.get(&op.deref(ctx).get_operand(0))
        {
            defined.extend(raised.iter().copied());
        }
        let ended = self
            .values
            .register_refs(self.ends.consumed(op).iter().copied());
        if !defined.is_empty() || !ended.is_empty() {
            self.facts.ops.insert(op, OpRegisters { defined, ended });
        }
    }

    fn block(
        &mut self,
        entry: &DropFactsState<Value>,
        end: Option<&DropFactsState<Value>>,
        block: Ptr<BasicBlock>,
    ) {
        let ctx = self.ctx;
        let entry = self.facts.intern(&entry.generations);
        let last = block.deref(ctx).get_tail();
        let term_ended = last.map_or_else(Vec::new, |last| {
            self.values
                .register_refs(self.ends.consumed_by(last).iter().copied())
        });
        let mut yielded = RegisterUses::none();
        let ended = end.map_or_else(BTreeSet::new, |state| state.ended.clone());
        let end = end.map(|state| {
            let handed = last.map_or_else(Vec::new, |last| handed_values(ctx, last));
            yielded.retained = state.registers.provenance(handed).into_iter().collect();
            self.facts.intern(&state.generations)
        });
        self.facts.blocks.insert(
            block,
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

/// The values the terminator `op` hands on: those an arm yields.
fn handed_values(ctx: &Context, op: Ptr<Operation>) -> Vec<Value> {
    if Operation::is_op::<YieldOp>(op, ctx) || Operation::is_op::<ComptimeYieldOp>(op, ctx) {
        operands(ctx, op)
    } else {
        Vec::new()
    }
}

/// The split operands of the call `op`; `None` for any other op.
fn call_split(ctx: &Context, op: Ptr<Operation>) -> Option<CallOperands> {
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())?.call_operands(ctx)
}

/// The raise flag of the call `op`, when it raises.
fn raise_flag(ctx: &Context, op: Ptr<Operation>) -> Option<Value> {
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())?.raise_flag(ctx)
}
