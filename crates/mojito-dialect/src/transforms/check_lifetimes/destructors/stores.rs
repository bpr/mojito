//! The deaths at the writes drop liveness does not follow, MIR's
//! `analysis::store_drops`: a write into an initialized droppable place
//! destroys the value it replaces first, as upstream's indirect `checkDef`
//! does inside `DestructorInsertion`.
//!
//! A whole slot's redefinition, a store into a part the layout splits
//! ([`DropValues`]), and a whole write through a rewritten parameter's own
//! reference need no death of their own: the old value dies at its last use
//! before the definition. Two writes have none: a static field or element of
//! a root kept whole (an initializer's `out self`, a `deinit` parameter, the
//! module initializer's slots), destroyed right before the write, and a
//! whole place written through a reference whose old value lives in other
//! storage, destroyed before the in-place initializer filling the stored
//! value ([`Stores::in_place_initializer`]), or before the write when a
//! temporary holds it. Each is placed only where the replay of moves says
//! the old value is initialized on every path, so every death it places is
//! decided.
//!
//! An op is read where it stands for a MIR instruction: a place's steps
//! take no step, and a death goes before the first step of the op it
//! precedes, a copy of the write's own steps before its destruction.

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::{Context, Ptr};
use pliron::linked_list::LinkedList;
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_mir::mir::destructor_rules::{
    INITIALIZER_OPERAND_DEPTH, droppable_store, entry_states, overwrites_initialized,
    overwrites_through_reference, owns_its_bits, receiver_entry, receiver_fields,
};
use mojito_mir::mir::move_lattice::{Key, Node};
use mojito_mir::mir::out_self_slot_of;
use mojito_types::types::Ty;

use super::super::facts::{Body, MoveFacts, VarId, place_step, through};
use super::super::loans::LoanFacts;
use super::super::moves::observe_move_states;
use super::super::values::DropValues;
use super::splice::{At, Kill, Placed, first_step, located_at};
use crate::export::mir_ordered_ops;
use crate::kgen::call::{CallIndirectOp, CallOp, CallParamOp, RaiseEdgeInterface};
use crate::kgen::memory::GepIndex;
use crate::kgen::pog::OptionalType;
use crate::lit::var::{Access, GerElement, LoadConsumeOp, RefLoadOp, RefStoreOp, RefStructGerOp};
use crate::mojito::call::CallMethodOp;
use crate::mojito::slot::{PlaceAttr, RefMakeOp, referent};

/// The deaths at the writes of one body, each with the op it goes before.
pub(in super::super) struct StoreDrops {
    name: String,
    points: Vec<(Ptr<Operation>, Vec<Placed>)>,
}

/// The deaths at the writes of the generator `function`, read through
/// `body`, its slots' reads `loans`, and its moves `moves`, unless the
/// layout `values` says drop liveness follows the write. The module
/// initializer has no layout: none of its writes is followed.
///
/// # Errors
///
/// A place whose steps or types the readers do not read.
pub(in super::super) fn plan(
    ctx: &Context,
    function: Ptr<Operation>,
    body: &Body<'_>,
    values: Option<&DropValues>,
    loans: &LoanFacts,
    moves: &MoveFacts,
) -> Result<StoreDrops> {
    let stores = Stores { ctx, body, loans };
    let candidates = stores.candidates(function, values)?;
    let mut overwrites = HashSet::new();
    if !candidates.is_empty() {
        let observed = observe_move_states(ctx, moves, stores.entry()?, &mut |state, op| {
            if candidates
                .get(&op)
                .is_some_and(|candidate| candidate.overwrites(state))
            {
                overwrites.insert(op);
            }
        });
        if observed.is_err() {
            overwrites.clear();
        }
    }
    let mut points: Vec<(Ptr<Operation>, Vec<Placed>)> = Vec::new();
    for op in mir_ordered_ops(ctx, function) {
        let Some(candidate) = candidates.get(&op).filter(|_| overwrites.contains(&op)) else {
            continue;
        };
        let point = stores.in_place_initializer(op, candidate).unwrap_or(op);
        let death = Placed::new(
            Kill::Stored {
                reference: candidate.reference,
                place: candidate.place.clone(),
            },
            located_at(ctx, point),
        );
        match points.iter_mut().find(|(at, _)| *at == point) {
            Some((_, deaths)) => deaths.push(death),
            None => points.push((point, vec![death])),
        }
    }
    Ok(StoreDrops {
        name: body.slots.symbol.clone(),
        points,
    })
}

/// Insert each death of `drops` before the first step of its op.
///
/// # Errors
///
/// A death whose ops do not build.
pub(in super::super) fn apply(ctx: &mut Context, drops: StoreDrops) -> Result<()> {
    for (point, deaths) in drops.points {
        let mut at = At::Before(first_step(ctx, point));
        for death in deaths {
            at = At::After(death.insert(ctx, &drops.name, at)?);
        }
    }
    Ok(())
}

/// A write that may replace a value to destroy, MIR's `replaced_place`.
struct Candidate {
    /// The reference the destroyed place is reached through.
    reference: Value,
    /// The destroyed place.
    place: PlaceAttr,
    root: VarId,
    path: Vec<Key>,
    /// Whether the place is a static field or element of droppable type
    /// written directly.
    static_part: bool,
    /// Whether the place is a whole root of droppable type written through
    /// a reference whose old value lives in other storage.
    through_reference: bool,
    /// The write's own `mojito.ref_make` handle, for a write through one.
    handle: Option<Value>,
}

impl Candidate {
    /// Whether the write replaces a value initialized on every path, which
    /// `state` says.
    fn overwrites(&self, state: &[Node]) -> bool {
        let node = &state[self.root as usize];
        overwrites_initialized(node, &self.path, self.static_part, true)
            || overwrites_through_reference(node, self.through_reference, true)
    }
}

/// What the deaths at one body's writes are read through.
struct Stores<'a> {
    ctx: &'a Context,
    body: &'a Body<'a>,
    loans: &'a LoanFacts,
}

impl Stores<'_> {
    /// Every slot's state entering the body: parameters initialized, other
    /// slots not, an initializer's `out self` with every field
    /// uninitialized.
    fn entry(&self) -> Result<Vec<Node>> {
        let slots = self.body.slots;
        let declarations = self.body.reader.types.declarations();
        let receiver = out_self_slot_of(&slots.symbol, slots.params, &slots.names, declarations)
            .map(|slot| -> Result<(VarId, Node)> {
                let ty = slot_type(self.ctx, self.body, slot)?;
                let fields = receiver_fields(ty.as_ref(), declarations);
                Ok((slot, receiver_entry(fields.as_deref())))
            })
            .transpose()?;
        Ok(entry_states(slots.names.len(), slots.params, receiver))
    }

    /// The writes of `function` that may replace a value to destroy and
    /// whose place drop liveness does not follow (`values`).
    fn candidates(
        &self,
        function: Ptr<Operation>,
        values: Option<&DropValues>,
    ) -> Result<HashMap<Ptr<Operation>, Candidate>> {
        let ctx = self.ctx;
        let body = self.body;
        let slots = body.slots;
        let signature = body.reader.types.declarations().signature(&slots.symbol);
        let mut candidates = HashMap::new();
        for op in mir_ordered_ops(ctx, function) {
            if !Operation::is_op::<RefStoreOp>(op, ctx) {
                continue;
            }
            let written = op.deref(ctx).get_operand(1);
            let (reference, place, handle, walked) = match &Access::carried(ctx, op)[..] {
                [Access::Place(place)] => {
                    let walked = values
                        .map(|values| defines_part(body, values, written, place))
                        .transpose()?
                        .unwrap_or(false);
                    (written, place.clone(), None, walked)
                }
                [] => {
                    let Some(make) = written
                        .defining_op()
                        .and_then(|make| Operation::get_op::<RefMakeOp>(make, ctx))
                    else {
                        continue;
                    };
                    let place = make.place(ctx).map_or_else(|| body.shape(), Ok)?;
                    let walked = values.is_some_and(|values| values.rewrite(ctx, op).is_some());
                    (make.get_operand(ctx), place, Some(written), walked)
                }
                _ => continue,
            };
            if walked {
                continue;
            }
            let (root, path) = body.place_keys(reference)?;
            let droppable = droppable_store(self.export(&place.ty)?.as_ref());
            let static_part =
                handle.is_none() && droppable && static_step(ctx, reference).unwrap_or(false);
            let through_reference = droppable
                && path.is_empty()
                && through(&place).is_some_and(|through| {
                    through != root
                        || ((root as usize) < slots.params && signature.is_ref(root as usize))
                        || slots.ref_bindings.iter().any(|(_, slot)| *slot == root)
                });
            if static_part || through_reference {
                candidates.insert(
                    op,
                    Candidate {
                        reference,
                        place,
                        root,
                        path,
                        static_part,
                        through_reference,
                        handle,
                    },
                );
            }
        }
        Ok(candidates)
    }

    /// The type `ty` names, when it names one.
    fn export(&self, ty: &OptionalType) -> Result<Option<Ty>> {
        match ty {
            OptionalType::Some(ty) => self.body.reader.types.export(self.ctx, *ty).map(Some),
            OptionalType::Absent => Ok(None),
        }
    }

    /// The initializer of the value the write `store` stores into its
    /// whole place through a reference, before which the old value is
    /// destroyed, as upstream's indirect `checkDef` destroys it and the
    /// initializer then fills its `out` result in place through the
    /// reference: a non-raising call or a slot's read defining the stored
    /// value in the same block, after its own operands.
    ///
    /// An initializer that reads the destination's storage, or whose
    /// operands borrow it, fills a temporary the write moves in instead,
    /// as a raising call does, so the death stays at the write; so does
    /// one with any op between it and the write that reads that storage,
    /// other than the write's own handle. A destination reached through a
    /// reference slot alone names no referent, so its initializer must
    /// read no slot at all.
    fn in_place_initializer(
        &self,
        store: Ptr<Operation>,
        candidate: &Candidate,
    ) -> Option<Ptr<Operation>> {
        let ctx = self.ctx;
        let through = through(&candidate.place).filter(|_| candidate.path.is_empty())?;
        let root = candidate.root;
        let named = root != through;
        let storage = move |var: VarId| !named || var == root || var == through;
        let stored = store.deref(ctx).get_operand(0);
        let initializer = stored.defining_op()?;
        let block = store.deref(ctx).get_parent_block()?;
        let between = ops_between(ctx, block, initializer, store)?;
        let between_clear = between.iter().all(|op| {
            let own_handle = Operation::get_op::<RefMakeOp>(*op, ctx)
                .is_some_and(|make| Some(make.get_result(ctx)) == candidate.handle);
            own_handle || (op.deref(ctx).num_regions() == 0 && !self.touches(*op, &storage))
        });
        (self.initializes(initializer)
            && between_clear
            && self.operands_independent(initializer, &storage, INITIALIZER_OPERAND_DEPTH))
        .then_some(initializer)
    }

    /// Whether `op` can fill its value in place: a call that does not
    /// raise, a method or witness call also returning no reference, or a
    /// whole slot's read.
    fn initializes(&self, op: Ptr<Operation>) -> bool {
        let ctx = self.ctx;
        if matches!(&Access::carried(ctx, op)[..], [Access::Use(_)]) {
            return Operation::is_op::<RefLoadOp>(op, ctx)
                || Operation::is_op::<LoadConsumeOp>(op, ctx);
        }
        let refresult = if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            call.gap(ctx).is_none_or(|gap| gap.refresult)
        } else if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
            call.gap(ctx).is_none_or(|gap| gap.refresult)
        } else if Operation::is_op::<CallOp>(op, ctx) || Operation::is_op::<CallIndirectOp>(op, ctx)
        {
            false
        } else {
            return false;
        };
        let dynamic = Operation::get_op_dyn(op, ctx);
        let raises =
            op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()).is_none_or(|call| call.raises(ctx));
        !raises && !refresult
    }

    /// Whether `op` reads a slot `storage` admits.
    fn touches(&self, op: Ptr<Operation>, storage: &dyn Fn(VarId) -> bool) -> bool {
        self.loans.uses(op).iter().any(|var| storage(*var))
    }

    /// Whether `value` borrows no storage `storage` admits: a value owning
    /// its bits, or one whose definition reads no such storage and whose
    /// operands borrow none.
    fn independent(&self, value: Value, storage: &dyn Fn(VarId) -> bool, depth: usize) -> bool {
        let ctx = self.ctx;
        if self
            .body
            .reader
            .types
            .export(ctx, value.get_type(ctx))
            .is_ok_and(|ty| owns_its_bits(&ty))
        {
            return true;
        }
        let Some(definition) = value.defining_op() else {
            return false;
        };
        depth > 0 && self.operands_independent(definition, storage, depth - 1)
    }

    /// Whether `op` reads no storage `storage` admits, and none of its
    /// operands borrows any. A slot or a place is no operand value; a
    /// place's indices are.
    fn operands_independent(
        &self,
        op: Ptr<Operation>,
        storage: &dyn Fn(VarId) -> bool,
        depth: usize,
    ) -> bool {
        let ctx = self.ctx;
        if self.touches(op, storage) || op.deref(ctx).num_regions() > 0 {
            return false;
        }
        let mut values = Vec::new();
        for operand in op.deref(ctx).operands() {
            if self.body.slots.values.contains_key(&operand) {
                continue;
            }
            if operand
                .defining_op()
                .is_some_and(|step| place_step(ctx, step))
            {
                values.extend(self.body.index_operands(operand));
            } else {
                values.push(operand);
            }
        }
        values
            .into_iter()
            .all(|value| self.independent(value, storage, depth))
    }
}

/// The type the slot `slot` of `body` holds.
pub(in super::super) fn slot_type(
    ctx: &Context,
    body: &Body<'_>,
    slot: VarId,
) -> Result<Option<Ty>> {
    let value = body
        .slots
        .values
        .iter()
        .find(|(_, var)| **var == slot)
        .map(|(value, _)| *value);
    value
        .and_then(|value| referent(ctx, value.get_type(ctx)))
        .map(|ty| body.reader.types.export(ctx, ty))
        .transpose()
}

/// Whether the place a write `reference` reaches is a part the layout
/// lays out in its root, MIR's `DropValues::defines_part`: an owned path
/// of fields and closed elements, not reached through a reference.
fn defines_part(
    body: &Body<'_>,
    values: &DropValues,
    reference: Value,
    place: &PlaceAttr,
) -> Result<bool> {
    if through(place).is_some() {
        return Ok(false);
    }
    let (root, path) = body.owned_path(reference)?;
    Ok(path.is_some_and(|path| values.set().part(root, &path).is_some()))
}

/// Whether the last step reaching `reference` is a field or a closed
/// element; `None` when it is no step.
fn static_step(ctx: &Context, reference: Value) -> Option<bool> {
    let ger = Operation::get_op::<RefStructGerOp>(reference.defining_op()?, ctx)?;
    Some(matches!(
        ger.element(ctx)?,
        GerElement::Field(_) | GerElement::Index(GepIndex::Known(_))
    ))
}

/// The ops of `block` strictly between `first` and `last` that stand for
/// MIR instructions, when `first` comes before `last` in it.
fn ops_between(
    ctx: &Context,
    block: Ptr<BasicBlock>,
    first: Ptr<Operation>,
    last: Ptr<Operation>,
) -> Option<Vec<Ptr<Operation>>> {
    if first.deref(ctx).get_parent_block() != Some(block) {
        return None;
    }
    let mut between = Vec::new();
    let mut at = last.deref(ctx).get_prev();
    while let Some(op) = at {
        if op == first {
            between.reverse();
            return Some(between);
        }
        if !place_step(ctx, op) {
            between.push(op);
        }
        at = op.deref(ctx).get_prev();
    }
    None
}
