//! What the lifetime scan reads of one body beside its ops: each slot's name,
//! the places each op reads, writes, moves, or defines, the body's
//! per-function facts, read once from the emitted ops, and its interior
//! origins ([`InteriorFacts`]).
//!
//! A place is read as its key path straight off its steps ([`place_keys`]), as
//! upstream's `CheckLifetimes` reads its access paths. A span is that of the
//! value the check reports at.

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::value::Value;

use mojito_checked::declarations::{Declarations, Signature};
use mojito_common::token::SourceSpan;
use mojito_ir::OwnedStep;
use mojito_ir::loan_lattice::LoanPlace;
use mojito_ir::move_lattice::{Key, field_needs_drop};
use mojito_ir::slots::out_self_slot_of;
use mojito_types::types::TyKind;

use super::interior::InteriorFacts;
use super::region_walk::{known_terminator, region_op};
use super::register_ends::RegisterEnds;
use crate::export::{ordered_ops, slot_values};
use crate::fold::FoldAdaptor;
use crate::kgen::call::{CallIndirectOp, CallOp, CallOperands, CallParamOp, RaiseEdgeInterface};
use crate::kgen::memory::{GepIndex, gep_index};
use crate::kgen::ops::Signature as GeneratorSignature;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::lit::origin::PayloadSeg;
use crate::lit::ownership::{MarkDestroyedOp, MarkInitializedOp, OwnershipUseOp};
use crate::lit::pack::RefPackCreateOp;
use crate::lit::var::{Access, GerElement, LoadConsumeOp, RefLoadOp, RefStoreOp, RefStructGerOp};
use crate::location::{location_span, op_spans, value_location};
use crate::mojito::call::{CallMethodOp, captures};
use crate::mojito::lifecycle::DestroyOp;
use crate::mojito::loan::{LoanOperands, LoansEstablishOp};
use crate::mojito::slot::{
    ATTR_KEY_MOJITO_SLOTS, PayloadProject, PlaceAttr, RefMakeOp, RefProjectOp, SlotsAttr,
    carried_place,
};
use crate::pop::array::ArrayCreateOp;
use crate::rewriter::{named_values, operands, region_blocks};
use crate::transforms::callees::{deinit_receiver, passed_by_address};
use crate::transforms::trivial_types::TrivialTypes;

/// A slot, by its index in slot order.
pub(super) type VarId = u32;

/// How an op touches a place: a whole-value read (using the subtree), or a
/// write, whose structural check is on the parent (the parent must merely
/// be initialized, not wholly moved, so reinitializing a moved `p.a` is
/// fine).
pub(super) enum Touch {
    Read,
    Write { parent: Vec<Key> },
}

/// A place an op reads or structurally touches, with the span of the value it
/// is reported at.
pub(super) struct Use {
    pub(super) root: VarId,
    pub(super) path: Vec<Key>,
    pub(super) touch: Touch,
    pub(super) span: SourceSpan,
}

/// What an op does to the move state of a place.
pub(super) enum Effect {
    /// Its value is transferred or ended: it is uninitialized after.
    Move(VarId, Vec<Key>),
    /// It holds a value again.
    Def(VarId, Vec<Key>),
}

/// What the moves scan reads of one op.
#[derive(Default)]
pub(super) struct OpFacts {
    /// The places it reads or writes, in source order, each checked against
    /// the state reaching it.
    pub(super) uses: Vec<Use>,
    pub(super) effect: Option<Effect>,
    /// The slot a definition redefines whole.
    pub(super) defines: Option<VarId>,
    /// A store into a static field or element of droppable type, not
    /// through a reference: what the module-scope refill check reads.
    pub(super) refill: Option<Use>,
}

/// What a reading of one body's move facts is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reading {
    /// The check of moves and interior origins.
    Check,
    /// The module-scope refill check: the stores it reads, no interior.
    Refills,
    /// A replay of the moves alone, as drop elaboration's store and
    /// receiver drops read them.
    Replay,
}

/// What reading a module's bodies needs: its types, and the adaptor
/// a call's parameters are read through.
pub(super) struct Reader<'a> {
    pub(super) types: &'a TrivialTypes,
    pub(super) adaptor: &'a FoldAdaptor<'a>,
}

/// The per-function facts the moves scan reads beside the ops.
pub(super) struct MoveFacts {
    /// Each slot's source name.
    pub(super) names: Vec<String>,
    /// How many slots are parameters.
    pub(super) params: usize,
    pub(super) ops: HashMap<Ptr<Operation>, OpFacts>,
    /// Each op that moves a part out of its place, in source order, with the
    /// place and the span of its transfer.
    pub(super) consumers: Vec<(VarId, Vec<Key>, SourceSpan)>,
    /// The function's `mut` and `ref` parameters, whose storage is the
    /// caller's.
    pub(super) reference_parameters: HashSet<VarId>,
    /// The function's `deinit` parameters.
    pub(super) deinit_parameters: HashSet<VarId>,
    /// Each local bound to a reference into a borrowed parameter's place
    /// (a closure body's capture of its storage's field): the caller's
    /// storage, which a move through the local must refill by every exit,
    /// as a reference parameter's.
    pub(super) caller_aliases: HashSet<VarId>,
    /// The function's entry block.
    pub(super) entry: Ptr<BasicBlock>,
    /// The body's interior origins, when it installs an interior
    /// generation and is not read for its module-scope refills.
    pub(super) interior: Option<InteriorFacts>,
    /// The body's owned values, when it is read for the check.
    pub(super) registers: RegisterFacts,
}

/// The owned values a body's ops read, take, and define, upstream's
/// one-bit entries of `ValueSet`.
#[derive(Default)]
pub(super) struct RegisterFacts {
    pub(super) ops: HashMap<Ptr<Operation>, RegisterOps>,
    /// The owned arguments of each block that has one.
    pub(super) arguments: HashMap<Ptr<BasicBlock>, Vec<Value>>,
}

impl RegisterFacts {
    fn of(
        ctx: &Context,
        function: Ptr<Operation>,
        ordered: &[Ptr<Operation>],
        body: &Body<'_>,
    ) -> Result<Self> {
        let ends = RegisterEnds::of(ctx, function, body)?;
        let mut facts = Self::default();
        if ends.is_empty() {
            return Ok(facts);
        }
        let owned = |values: Vec<Value>| -> Vec<Value> {
            values
                .into_iter()
                .filter(|value| ends.owned(*value))
                .collect()
        };
        for &op in ordered {
            let taken = ends.positions(op);
            let operands: Vec<_> = operands(ctx, op)
                .into_iter()
                .enumerate()
                .filter(|(_, value)| ends.owned(*value))
                .map(|(at, value)| RegisterOperand {
                    value,
                    taken: taken.contains(&at),
                })
                .collect();
            let defines = owned(op.deref(ctx).results().collect());
            if !(operands.is_empty() && defines.is_empty()) {
                let result = op.deref(ctx).results().last();
                let span = result
                    .or_else(|| operands.first().map(|operand| operand.value))
                    .map_or_else(
                        || Ok(SourceSpan::new(None, (0, 0))),
                        |value| value_span(ctx, value),
                    )?;
                facts.ops.insert(
                    op,
                    RegisterOps {
                        operands,
                        defines,
                        span,
                    },
                );
            }
            for block in region_blocks(ctx, op) {
                let arguments = owned(block.deref(ctx).arguments().collect());
                if !arguments.is_empty() {
                    facts.arguments.insert(block, arguments);
                }
            }
        }
        Ok(facts)
    }
}

/// What one op does to owned values.
pub(super) struct RegisterOps {
    /// Its owned operands, in order.
    pub(super) operands: Vec<RegisterOperand>,
    pub(super) defines: Vec<Value>,
    /// The span of the value it yields last, else of its first operand.
    pub(super) span: SourceSpan,
}

/// An owned operand: upstream's `regConsume` when the op takes ownership of
/// it, else its `regUse`.
pub(super) struct RegisterOperand {
    pub(super) value: Value,
    pub(super) taken: bool,
}

impl MoveFacts {
    /// Whether a value may die missing a part: some op moves a part out of a
    /// slot, not the slot whole, or stores into a part of a part, which a
    /// branch may do alone.
    pub(super) fn may_leave_a_hole(&self) -> bool {
        self.ops.values().any(|op| match &op.effect {
            Some(Effect::Move(_, path)) => !path.is_empty(),
            Some(Effect::Def(_, path)) => path.len() > 1,
            None => false,
        })
    }

    /// The facts of the generator `function`, whose signature is
    /// `signature`, as `reading` reads them.
    ///
    /// # Errors
    ///
    /// A shape the scan cannot read: a place no chain of steps leads to
    /// from a slot, an access without its slot, or a region ending in a
    /// terminator the walk does not know.
    pub(super) fn of(
        ctx: &Context,
        function: Ptr<Operation>,
        signature: Signature<'_>,
        reader: &Reader<'_>,
        reading: Reading,
    ) -> Result<Self> {
        let slots = Slots::of(ctx, function)?;
        let parameters = |flag: &dyn Fn(usize) -> bool| -> HashSet<VarId> {
            (0..slots.params)
                .filter(|&slot| flag(slot))
                .map(|slot| slot as VarId)
                .collect()
        };
        let mut facts = Self {
            names: slots.names.clone(),
            params: slots.params,
            ops: HashMap::new(),
            consumers: Vec::new(),
            reference_parameters: parameters(&|slot| signature.is_ref(slot)),
            deinit_parameters: parameters(&|slot| signature.is_deinit(slot)),
            caller_aliases: HashSet::new(),
            entry: slots.entry,
            interior: None,
            registers: RegisterFacts::default(),
        };
        let ordered = ordered_ops(ctx, function);
        let mut body = Body::new(ctx, &slots, reader);
        body.checks = reading == Reading::Check;
        let context = body.context(&ordered, signature, &mut facts)?;
        body.terminators(slots.entry)?;
        for &op in &ordered {
            if region_op(ctx, op) {
                for block in region_blocks(ctx, op) {
                    body.terminators(block)?;
                }
            }
            let op_facts = body.op_facts(op, &context, reading == Reading::Refills)?;
            if let Some((root, path, span)) = op_facts.consumed.clone() {
                facts.consumers.push((root, path, span));
            }
            if op_facts.facts.effect.is_some()
                || !op_facts.facts.uses.is_empty()
                || op_facts.facts.refill.is_some()
            {
                facts.ops.insert(op, op_facts.facts);
            }
        }
        if reading == Reading::Check {
            facts.interior = InteriorFacts::of(ctx, &ordered, &body)?;
            facts.registers = RegisterFacts::of(ctx, function, &ordered, &body)?;
        }
        Ok(facts)
    }
}

/// A body's slots: each one's source name and whether it binds a reference, by
/// its index in slot order, and what the readers of its places and spans read
/// beside them.
pub(super) struct Slots {
    /// The generator's symbol.
    pub(super) symbol: String,
    pub(super) names: Vec<String>,
    /// Each slot value, by the slot it is.
    pub(super) values: HashMap<Value, VarId>,
    /// The slots binding a reference (`ref` bindings), each with its value.
    pub(super) ref_bindings: Vec<(Value, VarId)>,
    /// How many slots are parameters.
    pub(super) params: usize,
    /// The function's entry block.
    pub(super) entry: Ptr<BasicBlock>,
    /// The span of the value named `r0`, which a mark or a place's drop is
    /// reported at.
    pub(super) register_zero: SourceSpan,
}

impl Slots {
    /// The `out self`, when the body is an initializer's.
    pub(super) fn receiver(&self, declarations: &Declarations) -> Option<VarId> {
        out_self_slot_of(&self.symbol, self.params, &self.names, declarations)
    }

    /// The slots of the generator `function`.
    ///
    /// # Errors
    ///
    /// A body without an entry block, or whose parameter slots do not
    /// match its entry block's arguments.
    pub(super) fn of(ctx: &Context, function: Ptr<Operation>) -> Result<Self> {
        let symbol = GeneratorSignature::of(ctx, function)?.symbol;
        let entry = function
            .deref(ctx)
            .regions()
            .next()
            .and_then(|region| region.deref(ctx).get_head())
            .map_or_else(|| input_err_noloc!("`{symbol}` has a body"), Ok)?;
        let params = function
            .deref(ctx)
            .attributes
            .get::<SlotsAttr>(&ATTR_KEY_MOJITO_SLOTS)
            .cloned()
            .unwrap_or_else(|| SlotsAttr(Vec::new()));
        let mut names = Vec::new();
        let mut values = HashMap::new();
        let mut ref_bindings = Vec::new();
        for (value, var) in slot_values(ctx, entry, &params, &symbol)? {
            let slot = names.len() as VarId;
            values.insert(value, slot);
            if var.ref_binding {
                ref_bindings.push((value, slot));
            }
            names.push(var.name);
        }
        Ok(Self {
            register_zero: register_zero_span(ctx, function)?,
            symbol,
            names,
            values,
            ref_bindings,
            params: params.0.len(),
            entry,
        })
    }
}

/// One body being read: its places by their key paths, its slots, and
/// its values' spans.
pub(super) struct Body<'a> {
    ctx: &'a Context,
    pub(super) slots: &'a Slots,
    pub(super) reader: &'a Reader<'a>,
    /// Whether it is read for the check, which holds a slot's destruction to
    /// the slot's state. Drop elaboration's replays read the destructions it
    /// inserted itself.
    checks: bool,
}

/// The handles and operands of a body the scan reads per op, collected
/// before it reads them.
struct Handles {
    /// Each `mojito.ref_make` naming a reference parameter's whole
    /// referent through itself: a write or read through it carries only
    /// the reference, so the parameter it writes back or reads is
    /// recovered here.
    refills: HashMap<Value, VarId>,
    /// Each reference slot holding a call operand awaiting its setup
    /// read, with the owner places its setup loans name: the read through
    /// the slot reads them, so an owner moved between the operand and its
    /// call's setup is used after its move.
    setup_owners: HashMap<VarId, Vec<(VarId, Vec<Key>)>>,
    /// Each value a direct call, method call, or witness call takes as an
    /// operand, the receiver included, or an array or a variadic pack
    /// collects for one.
    call_operands: HashSet<Value>,
}

/// One op's facts, with the part it consumes when it moves one out.
struct Facts {
    facts: OpFacts,
    consumed: Option<(VarId, Vec<Key>, SourceSpan)>,
}

impl<'a> Body<'a> {
    /// The reader of the body whose slots are `slots`.
    pub(super) const fn new(ctx: &'a Context, slots: &'a Slots, reader: &'a Reader<'a>) -> Self {
        Self {
            ctx,
            slots,
            reader,
            checks: false,
        }
    }

    /// The places the call `op`, whose captures' root slots are `roots`,
    /// accesses through the closures it calls, and whether it writes each.
    ///
    /// A concrete field prefix improves precision. Abstract indices, element
    /// projections (an access to the whole base, as upstream's
    /// `CheckLifetimes` treats one), and interior-storage markers collapse to
    /// their owner prefix, which is the conservative overlap relation
    /// required for call-side effects.
    pub(super) fn captured_places(
        &self,
        op: Ptr<Operation>,
        roots: &[Value],
    ) -> Result<Vec<(VarId, Vec<Key>, bool)>> {
        let accesses = captures(self.ctx, op).map_or_else(Vec::new, |captures| captures.accesses);
        accesses
            .iter()
            .zip(roots)
            .map(|(access, root)| {
                let path = access.path.iter().map_while(|segment| match segment {
                    PayloadSeg::Field(field) => Some(Key::Field(field.clone())),
                    _ => None,
                });
                Ok((self.slot(*root)?, path.collect(), access.write))
            })
            .collect()
    }

    /// The slot `reference` is.
    pub(super) fn slot(&self, reference: Value) -> Result<VarId> {
        self.slots
            .values
            .get(&reference)
            .copied()
            .map_or_else(|| self.shape(), Ok)
    }

    /// The root slot of the place `reference` reaches and its key path: a
    /// field or a closed element index its own key, a symbolic index or a
    /// subscript a wildcard, an alternative's payload its alternative, and
    /// a rebind none.
    pub(super) fn place_keys(&self, reference: Value) -> Result<(VarId, Vec<Key>)> {
        let ctx = self.ctx;
        let mut keys = Vec::new();
        let mut at = reference;
        loop {
            if let Some(slot) = self.slots.values.get(&at) {
                keys.reverse();
                return Ok((*slot, keys));
            }
            let op = at.defining_op().map_or_else(|| self.shape(), Ok)?;
            if let Some(ger) = Operation::get_op::<RefStructGerOp>(op, ctx) {
                keys.push(match ger.element(ctx).map_or_else(|| self.shape(), Ok)? {
                    GerElement::Field(name) => Key::Field(name),
                    GerElement::Index(GepIndex::Known(index)) => {
                        Key::ConstIndex(usize::try_from(index).map_or_else(|_| self.shape(), Ok)?)
                    }
                    GerElement::Index(GepIndex::Expr(_)) => Key::FieldAt,
                });
            } else if let Some(project) = Operation::get_op::<RefProjectOp>(op, ctx) {
                match project.step(ctx).map_or_else(|| self.shape(), Ok)? {
                    PayloadProject::Index => keys.push(Key::Index),
                    PayloadProject::Variant => {
                        keys.push(Key::Variant(match gep_index(ctx, op) {
                            Some(GepIndex::Known(index)) => usize::try_from(index).ok(),
                            Some(GepIndex::Expr(_)) => None,
                            None => return self.shape(),
                        }));
                    }
                    PayloadProject::Rebind => {}
                }
            } else {
                return self.shape();
            }
            at = op.deref(ctx).get_operand(0);
        }
    }

    /// The root slot of the place `reference` reaches, and the path of the
    /// owned part it names directly in that slot: fields and closed elements,
    /// at least one; `None` past any other step.
    pub(super) fn owned_path(&self, reference: Value) -> Result<(VarId, Option<Vec<OwnedStep>>)> {
        let ctx = self.ctx;
        let mut steps = Some(Vec::new());
        let mut at = reference;
        loop {
            if let Some(slot) = self.slots.values.get(&at) {
                let path = steps.filter(|steps| !steps.is_empty()).map(|mut steps| {
                    steps.reverse();
                    steps
                });
                return Ok((*slot, path));
            }
            let op = at.defining_op().map_or_else(|| self.shape(), Ok)?;
            let step = if let Some(ger) = Operation::get_op::<RefStructGerOp>(op, ctx) {
                match ger.element(ctx).map_or_else(|| self.shape(), Ok)? {
                    GerElement::Field(name) => Some(OwnedStep::Field(name)),
                    GerElement::Index(GepIndex::Known(index)) => Some(OwnedStep::Element(
                        usize::try_from(index).map_or_else(|_| self.shape(), Ok)?,
                    )),
                    GerElement::Index(GepIndex::Expr(_)) => None,
                }
            } else if Operation::is_op::<RefProjectOp>(op, ctx) {
                None
            } else {
                return self.shape();
            };
            steps = steps.zip(step).map(|(mut steps, step)| {
                steps.push(step);
                steps
            });
            at = op.deref(ctx).get_operand(0);
        }
    }

    /// The root slot of the place `reference` reaches and the owned steps
    /// leading it from that slot: its fields and closed elements up to its
    /// first other step, a rebind included.
    pub(super) fn leading_steps(&self, reference: Value) -> Result<(VarId, Vec<OwnedStep>)> {
        let ctx = self.ctx;
        let mut steps = Vec::new();
        let mut at = reference;
        loop {
            if let Some(slot) = self.slots.values.get(&at) {
                steps.reverse();
                return Ok((*slot, steps.into_iter().map_while(|step| step).collect()));
            }
            let op = at.defining_op().map_or_else(|| self.shape(), Ok)?;
            steps.push(
                if let Some(ger) = Operation::get_op::<RefStructGerOp>(op, ctx) {
                    match ger.element(ctx).map_or_else(|| self.shape(), Ok)? {
                        GerElement::Field(name) => Some(OwnedStep::Field(name)),
                        GerElement::Index(GepIndex::Known(index)) => Some(OwnedStep::Element(
                            usize::try_from(index).map_or_else(|_| self.shape(), Ok)?,
                        )),
                        GerElement::Index(GepIndex::Expr(_)) => None,
                    }
                } else if Operation::is_op::<RefProjectOp>(op, ctx) {
                    None
                } else {
                    return self.shape();
                },
            );
            at = op.deref(ctx).get_operand(0);
        }
    }

    /// The index operands of the steps leading to the place `reference`
    /// reaches, from its root out.
    pub(super) fn index_operands(&self, reference: Value) -> Vec<Value> {
        let ctx = self.ctx;
        let mut indices = Vec::new();
        let mut at = reference;
        while let Some(op) = at.defining_op().filter(|op| place_step(ctx, *op)) {
            if Operation::get_op::<RefProjectOp>(op, ctx)
                .and_then(|project| project.step(ctx))
                .is_some_and(|step| matches!(step, PayloadProject::Index))
            {
                indices.push(op.deref(ctx).get_operand(1));
            }
            at = op.deref(ctx).get_operand(0);
        }
        indices.reverse();
        indices
    }

    /// The storage a `mojito.storage_get` operand `value` addresses: the
    /// place of the `mojito.ref_make` it is, unless a call reads it by
    /// value.
    pub(super) fn subscripted(&self, value: Value) -> Result<Option<LoanPlace>> {
        let ctx = self.ctx;
        let called = value.uses(ctx).iter().any(|using| {
            let dynamic = Operation::get_op_dyn(using.user_op(), ctx);
            op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()).is_some()
        });
        if called {
            return self.addressed(value);
        }
        value
            .defining_op()
            .and_then(|op| Operation::get_op::<RefMakeOp>(op, ctx))
            .map(|make| self.made(make))
            .transpose()
    }

    /// The span a use of `value` is reported at.
    pub(super) fn span(&self, value: Value) -> Result<SourceSpan> {
        value_span(self.ctx, value)
    }

    /// The place the reference `reference` reaches, accessed through the
    /// slot `through`.
    pub(super) fn place(&self, reference: Value, through: Option<VarId>) -> Result<LoanPlace> {
        let (root, path) = self.place_keys(reference)?;
        Ok(LoanPlace {
            root,
            path,
            through,
        })
    }

    /// The place a `mojito.ref_make` addresses.
    pub(super) fn made(&self, make: RefMakeOp) -> Result<LoanPlace> {
        let attr = make.place(self.ctx).map_or_else(|| self.shape(), Ok)?;
        self.place(make.get_operand(self.ctx), through(&attr))
    }

    /// The storage a call operand `value` addresses: the place of the
    /// `mojito.ref_make` it is, when every call reading it passes it by
    /// address.
    pub(super) fn addressed(&self, value: Value) -> Result<Option<LoanPlace>> {
        let ctx = self.ctx;
        let Some(make) = value
            .defining_op()
            .and_then(|op| Operation::get_op::<RefMakeOp>(op, ctx))
        else {
            return Ok(None);
        };
        if !passed_by_address(ctx, value, self.reader.types, self.reader.adaptor)? {
            return Ok(None);
        }
        self.made(make).map(Some)
    }

    /// The slots `op` ends by moving them: a slot's move, a `deinit`
    /// parameter's or pack's end before the exit, a `deinit`-receiver call's
    /// whole receiver, a whole slot marked destroyed, and a move of a slot's
    /// whole value not reached through a reference, through rebinds that name
    /// the same storage.
    pub(super) fn moved_slots(&self, op: Ptr<Operation>) -> Result<Vec<VarId>> {
        let ctx = self.ctx;
        let reference = || op.deref(ctx).get_operand(0);
        if Operation::is_op::<LoadConsumeOp>(op, ctx) {
            return Ok(match &Access::carried(ctx, op)[..] {
                [Access::Use(attr)] if attr.mode.export().moves() => vec![self.slot(reference())?],
                [Access::Place(attr)] if through(attr).is_none() => {
                    let (root, path) = self.place_keys(reference())?;
                    path.is_empty().then_some(root).into_iter().collect()
                }
                _ => Vec::new(),
            });
        }
        if let Some(mark) = Operation::get_op::<MarkDestroyedOp>(op, ctx) {
            let reference = mark.get_operand(ctx);
            if mark.place(ctx).is_none() {
                return Ok(vec![self.slot(reference)?]);
            }
            let (root, path) = self.place_keys(reference)?;
            return Ok(path.is_empty().then_some(root).into_iter().collect());
        }
        if let Some(receiver) = deinit_receiver(ctx, op, self.reader.types.declarations())
            && let Some(place) = self.addressed(receiver)?
            && place.path.is_empty()
        {
            return Ok(vec![place.root]);
        }
        Ok(Vec::new())
    }

    /// The place `op` moves out or ends, by its reference: a place's move, one
    /// marked destroyed, and a `deinit`-receiver call's receiver.
    pub(super) fn moved_part(&self, op: Ptr<Operation>) -> Result<Option<(Value, PlaceAttr)>> {
        let ctx = self.ctx;
        let reference = || op.deref(ctx).get_operand(0);
        if Operation::is_op::<LoadConsumeOp>(op, ctx) {
            return Ok(match &Access::carried(ctx, op)[..] {
                [Access::Place(attr)] => Some((reference(), attr.clone())),
                _ => None,
            });
        }
        if let Some(mark) = Operation::get_op::<MarkDestroyedOp>(op, ctx) {
            return Ok(mark.place(ctx).map(|place| (reference(), place)));
        }
        let Some(receiver) = deinit_receiver(ctx, op, self.reader.types.declarations()) else {
            return Ok(None);
        };
        if self.addressed(receiver)?.is_none() {
            return Ok(None);
        }
        Ok(receiver
            .defining_op()
            .and_then(|make| Operation::get_op::<RefMakeOp>(make, ctx))
            .and_then(|make| Some((make.get_operand(ctx), make.place(ctx)?))))
    }

    /// The slot `op` defines whole: a `lit.ref.store` into a slot.
    pub(super) fn defined_slot(&self, op: Ptr<Operation>) -> Result<Option<VarId>> {
        let ctx = self.ctx;
        if Operation::is_op::<RefStoreOp>(op, ctx)
            && let [Access::Store(_)] = Access::carried(ctx, op)[..]
        {
            return self.slot(op.deref(ctx).get_operand(1)).map(Some);
        }
        Ok(None)
    }

    /// Refuse a shape the readers do not read.
    pub(super) fn shape<T>(&self) -> Result<T> {
        input_err_noloc!(
            "an access of `{}` names its slot or its place's steps as the check of lifetimes reads them",
            self.slots.symbol
        )
    }

    /// The body's [`Handles`] and its caller aliases (into `facts`), read off
    /// `ordered`, its ops in source order.
    fn context(
        &self,
        ordered: &[Ptr<Operation>],
        signature: Signature<'_>,
        facts: &mut MoveFacts,
    ) -> Result<Handles> {
        let ctx = self.ctx;
        let mut context = Handles {
            refills: HashMap::new(),
            setup_owners: HashMap::new(),
            call_operands: HashSet::new(),
        };
        let mut parameter_references = HashSet::new();
        for &op in ordered {
            context.call_operands.extend(call_operand_values(ctx, op));
            if let Some(make) = Operation::get_op::<RefMakeOp>(op, ctx) {
                let place = make.place(ctx).map_or_else(|| self.shape(), Ok)?;
                let (root, path) = self.place_keys(make.get_operand(ctx))?;
                let through = through(&place);
                let result = make.get_result(ctx);
                if through.is_none()
                    && (root as usize) < facts.params
                    && !signature.is_owned(root as usize)
                {
                    parameter_references.insert(result);
                } else if path.is_empty()
                    && through == Some(root)
                    && facts.reference_parameters.contains(&root)
                {
                    context.refills.insert(result, root);
                }
            } else if Operation::is_op::<RefStoreOp>(op, ctx)
                && let [Access::Store(_)] = Access::carried(ctx, op)[..]
            {
                let [value, reference] = operands(ctx, op)[..] else {
                    return self.shape();
                };
                let var = self.slot(reference)?;
                if var as usize >= facts.params && parameter_references.contains(&value) {
                    facts.caller_aliases.insert(var);
                }
            } else if let Some(establish) = Operation::get_op::<LoansEstablishOp>(op, ctx) {
                let loans = establish.loans(ctx).map_or_else(|| self.shape(), Ok)?;
                let lent = LoanOperands::of(ctx, op, loans.loans.len());
                let reference = lent.reference.map_or_else(|| self.shape(), Ok)?;
                let slot = self.slot(reference)?;
                for (loan, place) in loans.loans.iter().zip(lent.places) {
                    if loan.setup {
                        let owner = self.place_keys(place)?;
                        context.setup_owners.entry(slot).or_default().push(owner);
                    }
                }
            }
        }
        Ok(context)
    }

    /// Refuse a block whose terminator the walk does not know.
    fn terminators(&self, block: Ptr<BasicBlock>) -> Result<()> {
        let ctx = self.ctx;
        match block.deref(ctx).get_tail() {
            Some(last) if known_terminator(ctx, last) => Ok(()),
            Some(last) => input_err_noloc!(
                "a region of `{}` ends in `{}`, which the check of moves does not walk",
                self.slots.symbol,
                Operation::get_opid(last, ctx)
            ),
            None => input_err_noloc!("a region of `{}` holds an empty block", self.slots.symbol),
        }
    }

    /// What `op` reads, writes, moves, and defines.
    fn op_facts(&self, op: Ptr<Operation>, context: &Handles, refills: bool) -> Result<Facts> {
        let ctx = self.ctx;
        let mut facts = OpFacts::default();
        let mut consumed = None;
        let read = |root, path, span| Use {
            root,
            path,
            touch: Touch::Read,
            span,
        };
        if let Some(make) = Operation::get_op::<RefMakeOp>(op, ctx) {
            // A call's by-address operand reads the storage it addresses, as
            // upstream's call checks a `read` or `mut` argument initialized.
            // One nothing reads is a discard's use of the place.
            let result = make.get_result(ctx);
            if context.call_operands.contains(&result) || result.num_uses(ctx) == 0 {
                let (root, path) = self.place_keys(make.get_operand(ctx))?;
                facts.uses.push(read(root, path, self.span(result)?));
            }
        } else if Operation::is_op::<RefLoadOp>(op, ctx)
            || Operation::is_op::<LoadConsumeOp>(op, ctx)
        {
            let consumes = Operation::is_op::<LoadConsumeOp>(op, ctx);
            let reference = op.deref(ctx).get_operand(0);
            let dest = op.deref(ctx).get_result(0);
            match &Access::carried(ctx, op)[..] {
                // A read through a reference parameter's own handle reads
                // the whole referent.
                [] => {
                    if let Some(var) = context.refills.get(&reference) {
                        facts.uses.push(read(*var, Vec::new(), self.span(dest)?));
                    }
                }
                // A whole-variable read or borrow (a bare `x`) or move
                // (`x^`): reads the whole variable first.
                [Access::Use(attr)] => {
                    let var = self.slot(reference)?;
                    facts.uses.push(read(var, Vec::new(), self.span(dest)?));
                    if attr.mode.export().moves() {
                        facts.effect = Some(Effect::Move(var, Vec::new()));
                    }
                }
                // A place read (`p.a`, a read-modify-write load) or a
                // partial move (`p.a^`): reads that sub-place, then the
                // setup owners of the slot it is reached through.
                [Access::Place(place)] => {
                    let (root, path) = self.place_keys(reference)?;
                    let span = self.span(dest)?;
                    facts.uses.push(read(root, path.clone(), span.clone()));
                    let owners = through(place)
                        .and_then(|slot| context.setup_owners.get(&slot))
                        .into_iter()
                        .flatten();
                    for (owner, owner_path) in owners {
                        facts
                            .uses
                            .push(read(*owner, owner_path.clone(), span.clone()));
                    }
                    if consumes {
                        consumed = Some((root, path.clone(), span));
                        facts.effect = Some(Effect::Move(root, path));
                    }
                }
                _ => return self.shape(),
            }
        } else if Operation::is_op::<RefStoreOp>(op, ctx) {
            let [value, reference] = operands(ctx, op)[..] else {
                return self.shape();
            };
            match &Access::carried(ctx, op)[..] {
                // A whole write through a reference parameter's own handle
                // puts a value back into the caller's storage.
                [] => {
                    if let Some(var) = context.refills.get(&reference) {
                        facts.effect = Some(Effect::Def(*var, Vec::new()));
                    }
                }
                [Access::Store(_)] => {
                    let var = self.slot(reference)?;
                    facts.defines = Some(var);
                    facts.effect = Some(Effect::Def(var, Vec::new()));
                }
                // A place write `p….f = e`: the parent place must be
                // initialized; a field or statically selected private
                // Tuple element is reinitialized, a dynamic-index write
                // keeps the whole chain as the parent. A place of no step
                // (a pointer's `_mlir_value`) is the slot written whole.
                [Access::Place(place)] => {
                    let (root, path) = self.place_keys(reference)?;
                    let span = self.span(value)?;
                    let (parent, independent) = parent_of(&path);
                    let whole = path.is_empty() && through(place).is_none();
                    if independent || whole {
                        facts.effect = Some(Effect::Def(root, path.clone()));
                    }
                    if independent
                        && refills
                        && through(place).is_none()
                        && self.droppable(place)?
                    {
                        facts.refill = Some(read(root, path.clone(), span.clone()));
                    }
                    if !whole {
                        facts.uses.push(Use {
                            root,
                            path,
                            touch: Touch::Write { parent },
                            span,
                        });
                    }
                }
                _ => return self.shape(),
            }
        } else if let Some(keep) = Operation::get_op::<OwnershipUseOp>(op, ctx) {
            let (own, _) = op_spans(ctx, op.deref(ctx).loc(), 0)?;
            let span = own.map_or_else(|| self.slots.register_zero.clone(), |own| own.span);
            let var = self.slot(keep.get_operand(ctx))?;
            facts.uses.push(read(var, Vec::new(), span));
        } else if let Some(establish) = Operation::get_op::<LoansEstablishOp>(op, ctx) {
            let loans = establish.loans(ctx).map_or_else(|| self.shape(), Ok)?;
            let span = self.span(establish.get_result(ctx))?;
            for place in LoanOperands::of(ctx, op, loans.loans.len()).places {
                let (root, path) = self.place_keys(place)?;
                facts.uses.push(read(root, path, span.clone()));
            }
        } else if Operation::is_op::<MarkInitializedOp>(op, ctx) {
            // Marking a place initialized writes it without a value: its
            // parent must hold a value, as for a store.
            carried_place(ctx, op).map_or_else(|| self.shape(), Ok)?;
            let (root, path) = self.place_keys(op.deref(ctx).get_operand(0))?;
            let (parent, _) = parent_of(&path);
            facts.effect = Some(Effect::Def(root, path.clone()));
            facts.uses.push(Use {
                root,
                path,
                touch: Touch::Write { parent },
                span: self.slots.register_zero.clone(),
            });
        } else if let Some(mark) = Operation::get_op::<MarkDestroyedOp>(op, ctx) {
            let reference = mark.get_operand(ctx);
            if mark.place(ctx).is_some() {
                self.destroyed(reference, &mut facts)?;
            } else {
                // A `deinit` parameter's or pack's end before the exit.
                facts.effect = Some(Effect::Move(self.slot(reference)?, Vec::new()));
            }
        } else if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) {
            if destroy.place(ctx).is_some() || self.checks {
                self.destroyed(destroy.get_operand(ctx), &mut facts)?;
            }
        } else if let Some(receiver) = deinit_receiver(ctx, op, self.reader.types.declarations())
            && let Some(make) = receiver
                .defining_op()
                .and_then(|make| Operation::get_op::<RefMakeOp>(make, ctx))
            && passed_by_address(ctx, receiver, self.reader.types, self.reader.adaptor)?
        {
            // A `deinit`-receiver call consumes its receiver place, as
            // upstream's call consumes its `DeinitMem` operand, and one
            // consuming a part of it reads that part, as `checkConsume`
            // requires it live.
            let (root, path) = self.place_keys(make.get_operand(ctx))?;
            let span = self.span(receiver)?;
            if !path.is_empty() {
                facts.uses.push(read(root, path.clone(), span.clone()));
            }
            consumed = Some((root, path.clone(), span));
            facts.effect = Some(Effect::Move(root, path));
        }
        // A call uses what the closures it calls capture, as upstream's does
        // through the origins their storage names.
        if let Some(call) = call_operands(ctx, op)
            && let Some(result) = op.deref(ctx).results().last()
        {
            for (root, path, _) in self.captured_places(op, &call.captures)? {
                facts.uses.push(read(root, path, self.span(result)?));
            }
        }
        Ok(Facts { facts, consumed })
    }

    /// A place's destruction, by a mark or a drop: it reads the place, at the
    /// span of `r0`, and moves it out.
    fn destroyed(&self, reference: Value, facts: &mut OpFacts) -> Result<()> {
        let (root, path) = self.place_keys(reference)?;
        facts.uses.push(Use {
            root,
            path: path.clone(),
            touch: Touch::Read,
            span: self.slots.register_zero.clone(),
        });
        facts.effect = Some(Effect::Move(root, path));
        Ok(())
    }

    /// Whether `place` holds a value whose destruction does work.
    fn droppable(&self, place: &PlaceAttr) -> Result<bool> {
        let OptionalType::Some(ty) = place.ty else {
            return Ok(false);
        };
        let ty = self.reader.types.export(self.ctx, ty)?;
        Ok(!matches!(ty.kind(), TyKind::Ref(_)) && field_needs_drop(&ty))
    }
}

/// The span of `value`, the empty span when it has none.
pub(super) fn value_span(ctx: &Context, value: Value) -> Result<SourceSpan> {
    Ok(location_span(ctx, &value_location(ctx, value))?
        .map_or_else(|| SourceSpan::new(None, (0, 0)), |(span, _)| span))
}

/// The span of the value of `function` named after register 0.
fn register_zero_span(ctx: &Context, function: Ptr<Operation>) -> Result<SourceSpan> {
    named_values(ctx, function)
        .into_iter()
        .find(|(register, _)| *register == 0)
        .map_or_else(
            || Ok(SourceSpan::new(None, (0, 0))),
            |(_, value)| value_span(ctx, value),
        )
}

/// The parent a write of the place at `path` checks, and whether the
/// place is a field or a closed element, which the write reinitializes on
/// its own.
fn parent_of(path: &[Key]) -> (Vec<Key>, bool) {
    match path.split_last() {
        Some((Key::Field(_) | Key::ConstIndex(_), parent)) => (parent.to_vec(), true),
        _ => (path.to_vec(), false),
    }
}

/// Whether `op` is a step of a place, a `lit.ref.struct_ger` or a
/// `mojito.ref_project`, which the op accessing the place stands beside.
pub(super) fn place_step(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<RefStructGerOp>(op, ctx) || Operation::is_op::<RefProjectOp>(op, ctx)
}

/// The slot the place is accessed through, when it is.
pub(super) const fn through(place: &PlaceAttr) -> Option<VarId> {
    match place.through {
        OptionalNumber::Some(slot) => Some(slot),
        OptionalNumber::Absent => None,
    }
}

/// The split operands of the call `op`; `None` for any other op.
pub(super) fn call_operands(ctx: &Context, op: Ptr<Operation>) -> Option<CallOperands> {
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())?.call_operands(ctx)
}

/// The values `op` takes as call operands: a direct or indirect call's
/// arguments, a method or witness call's receiver and arguments, and an
/// array's or a reference pack's elements.
fn call_operand_values(ctx: &Context, op: Ptr<Operation>) -> Vec<Value> {
    if Operation::is_op::<ArrayCreateOp>(op, ctx) || Operation::is_op::<RefPackCreateOp>(op, ctx) {
        return operands(ctx, op);
    }
    let method =
        Operation::is_op::<CallMethodOp>(op, ctx) || Operation::is_op::<CallParamOp>(op, ctx);
    let direct = Operation::is_op::<CallOp>(op, ctx) || Operation::is_op::<CallIndirectOp>(op, ctx);
    if !method && !direct {
        return Vec::new();
    }
    let Some(split) = call_operands(ctx, op) else {
        return Vec::new();
    };
    let leading = split.leading.filter(|_| method);
    leading.into_iter().chain(split.arguments).collect()
}
