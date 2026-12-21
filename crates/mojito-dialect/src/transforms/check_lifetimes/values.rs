//! The values drop elaboration tracks, read off a body's ops.
//!
//! They are the layout of its slots and owned values
//! ([`mojito_mir::mir::value_set`], upstream's `ValueSet`), keyed by the
//! values and ops of one generator of the parametric import, as MIR's
//! `DropValues` keys it by registers and instructions.
//!
//! A slot is split along the owned parts the body stores a value needing
//! destruction into (`lit.ref.store` of a place), and a `deinit` parameter
//! along each of its fields ([`RootRules`]); every owned value
//! ([`RegisterEnds`]) is one bit after the slots', in the order of the
//! registers they stand for. A `mut` or `ref` parameter whose every handle
//! of its whole referent only feeds whole writes is rewritten: its old
//! value dies at its last use before the write, as upstream's
//! `DestructorInsertion` tracks argument memory.

use std::collections::{BTreeSet, HashMap};

use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_mir::mir::value_set::{RootRules, StoredParts, ValueRef, ValueSet, holds_droppable};
use mojito_types::types::Ty;

use super::facts::{Body, VarId, through};
use super::register_ends::{RegisterEnds, region_arguments};
use crate::export::mir_ordered_ops;
use crate::kgen::pog::OptionalType;
use crate::lit::var::{Access, RefStoreOp};
use crate::mojito::slot::{PlaceAttr, RefMakeOp, VarDeclareOp, referent};

/// The layout of one generator's slots and owned values ([`ValueSet`]),
/// with the values and ops drop elaboration reads it by.
pub struct DropValues {
    set: ValueSet,
    /// Each owned value's root.
    register_roots: HashMap<Value, VarId>,
    /// The parameters a whole write through their own reference
    /// redefines.
    rewritten: BTreeSet<VarId>,
    /// The handle each of those writes goes through, beside its parameter.
    write_handles: HashMap<Value, VarId>,
}

impl DropValues {
    /// The layout of the slots and owned values.
    pub const fn set(&self) -> &ValueSet {
        &self.set
    }

    /// The root of `value`, when it is an owned value.
    pub fn register_root(&self, value: Value) -> Option<VarId> {
        self.register_roots.get(&value).copied()
    }

    /// The whole of each owned value of `values`.
    pub fn register_refs(&self, values: impl IntoIterator<Item = Value>) -> Vec<ValueRef> {
        values
            .into_iter()
            .filter_map(|value| self.register_root(value))
            .map(|root| self.set.whole(root))
            .collect()
    }

    /// The part the place `reference` reaches ([`ValueSet::reach`]) along
    /// its leading field and element steps, as MIR's `DropValues::access`
    /// reads its place. A `through` reference is the caller's to add.
    pub(super) fn access(&self, body: &Body<'_>, reference: Value) -> Result<ValueRef> {
        let (root, steps) = body.leading_steps(reference)?;
        Ok(self.set.reach(root, steps.into_iter()))
    }

    /// Whether `v` is a parameter a whole write through its own reference
    /// redefines, which dies at its last use before that write.
    pub fn is_rewritten(&self, v: VarId) -> bool {
        self.rewritten.contains(&v)
    }

    /// The parameters [`Self::is_rewritten`] admits, in slot order.
    pub fn rewritten(&self) -> impl Iterator<Item = VarId> + '_ {
        self.rewritten.iter().copied()
    }

    /// Whether `value` is a handle only a rewritten parameter's whole
    /// writes go through.
    pub fn is_write_handle(&self, value: Value) -> bool {
        self.write_handles.contains_key(&value)
    }

    /// The write handles of the parameter `v`.
    pub fn write_handles(&self, v: VarId) -> impl Iterator<Item = Value> + '_ {
        self.write_handles
            .iter()
            .filter(move |(_, parameter)| **parameter == v)
            .map(|(handle, _)| *handle)
    }

    /// The rewritten parameter the `lit.ref.store` `op` writes whole, as
    /// upstream's `checkDef` defines argument memory.
    pub fn rewrite(&self, ctx: &Context, op: Ptr<Operation>) -> Option<VarId> {
        if !Operation::is_op::<RefStoreOp>(op, ctx) || !Access::carried(ctx, op).is_empty() {
            return None;
        }
        let reference = op.deref(ctx).operands().nth(1)?;
        self.write_handles.get(&reference).copied()
    }

    /// The layout of the generator `function`, read through `body`, whose
    /// owned values `ends` classifies.
    ///
    /// # Errors
    ///
    /// A slot or a type that does not export, or a place whose steps the
    /// readers do not read.
    pub(super) fn of(
        ctx: &Context,
        function: Ptr<Operation>,
        body: &Body<'_>,
        ends: &RegisterEnds,
    ) -> Result<Self> {
        let slots = body.slots;
        let types = body.reader.types;
        let declarations = types.declarations();
        let signature = declarations.signature(&slots.symbol);
        let rules = RootRules::new(&slots.symbol, slots.params, &slots.names, declarations);
        let mut slot_types: Vec<Option<Ty>> = vec![None; slots.names.len()];
        for (value, slot) in &slots.values {
            if let Some(referent) = referent(ctx, value.get_type(ctx)) {
                slot_types[*slot as usize] = Some(types.export(ctx, referent)?);
            }
        }
        let export = |ty: &OptionalType| -> Result<Option<Ty>> {
            match ty {
                OptionalType::Some(ty) => types.export(ctx, *ty).map(Some),
                OptionalType::Absent => Ok(None),
            }
        };
        let droppable = |place: &PlaceAttr| -> Result<bool> {
            Ok(export(&place.ty)?.is_some_and(|ty| holds_droppable(&ty)))
        };
        let mut parts = StoredParts::default();
        for (var, ty) in slot_types.iter().enumerate() {
            let var = var as VarId;
            if rules.splittable(var)
                && rules.fielded(var)
                && let Some(ty) = ty
            {
                parts.fielded(var, ty, declarations);
            }
        }
        let ordered = mir_ordered_ops(ctx, function);
        let owned: HashMap<Value, usize> = ends
            .owned_values()
            .iter()
            .enumerate()
            .map(|(index, value)| (*value, index))
            .collect();
        let mut anchors = vec![slots.params as u32; owned.len()];
        let mut seen = slots.params as u32;
        let mut handles: HashMap<Value, VarId> = HashMap::new();
        for &op in &ordered {
            if let Some(declare) = Operation::get_op::<VarDeclareOp>(op, ctx) {
                seen = seen.max(body.slot(declare.get_operand(ctx))? + 1);
            } else if Operation::is_op::<RefStoreOp>(op, ctx) {
                let reference = op.deref(ctx).get_operand(1);
                match &Access::carried(ctx, op)[..] {
                    [Access::Store(_)] => seen = seen.max(body.slot(reference)? + 1),
                    [Access::Place(place)] if through(place).is_none() => {
                        let (root, path) = body.owned_path(reference)?;
                        if let Some(path) = path
                            && rules.splittable(root)
                            && droppable(place)?
                        {
                            let root_ty = export(&place.root_ty)?
                                .or_else(|| slot_types.get(root as usize).cloned().flatten());
                            parts.stored(root, root_ty.as_ref(), path);
                        }
                    }
                    _ => {}
                }
            } else if let Some(make) = Operation::get_op::<RefMakeOp>(op, ctx) {
                let place = make.place(ctx).map_or_else(|| body.shape(), Ok)?;
                let (root, path) = body.place_keys(make.get_operand(ctx))?;
                if path.is_empty()
                    && through(&place) == Some(root)
                    && (root as usize) < slots.params
                    && signature.is_ref(root as usize)
                    && droppable(&place)?
                {
                    handles.insert(make.get_result(ctx), root);
                }
            }
            for value in op.deref(ctx).results().chain(region_arguments(ctx, op)) {
                if let Some(&index) = owned.get(&value) {
                    anchors[index] = seen;
                }
            }
        }
        handles.retain(|handle, _| only_written_through(ctx, *handle));
        let set = ValueSet::new(slots.names.len(), parts, owned.len(), anchors, declarations);
        let register_roots = ends
            .owned_values()
            .iter()
            .enumerate()
            .map(|(index, value)| (*value, set.register_root(index)))
            .collect();
        Ok(Self {
            set,
            register_roots,
            rewritten: handles.values().copied().collect(),
            write_handles: handles,
        })
    }
}

/// Whether every use of the reference `handle` is the reference a
/// `lit.ref.store` of no access writes through, and one is.
fn only_written_through(ctx: &Context, handle: Value) -> bool {
    let uses = handle.uses(ctx);
    !uses.is_empty()
        && uses.iter().all(|using| {
            let op = using.user_op();
            Operation::is_op::<RefStoreOp>(op, ctx)
                && Access::carried(ctx, op).is_empty()
                && using.find_index(ctx) == 1
        })
}
