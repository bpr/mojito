//! A partly built `self` at a raise, MIR's `analysis::receiver_drops`:
//! the destructor insertion ends an initializer's `out self` wherever a
//! path leaves without returning it, and each such whole
//! `mojito.destroy` becomes what the receiver holds there, as upstream's
//! `DestructorInsertion` destroys a partially initialized `self` field by
//! field (`selfPartiallyInitializedAttrName`).

use std::collections::HashMap;

use pliron::builtin::op_interfaces::OneOpdInterface;
use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::result::Result;

use mojito_mir::mir::destructor_rules::{
    ReceiverEnd, entry_states, receiver_end, receiver_entry, receiver_fields,
};
use mojito_mir::mir::{MirPlace, Proj, out_self_slot_of};

use super::super::facts::{Body, MoveFacts};
use super::super::moves::observe_move_states;
use super::splice::{At, Kill, Placed};
use super::stores::slot_type;
use crate::mojito::lifecycle::DestroyOp;
use crate::rewriter::nested_ops;

/// How each whole death of an initializer's receiver ends it.
pub(in super::super) struct ReceiverDrops {
    name: String,
    /// Each death, with the deaths of the fields standing for it, or
    /// `None` when it stays whole.
    ends: Vec<(Ptr<Operation>, Option<Vec<Placed>>)>,
}

/// The ends of the generator `function`'s receiver, read through `body`
/// and replayed over its moves `moves`: a wholly initialized receiver
/// stays one death, which runs its destructor; a partly initialized one
/// becomes a death of each field set on every path that needs one, in
/// declaration order; an uninitialized one, or a death no path reaches,
/// destroys nothing.
///
/// # Errors
///
/// A receiver whose type does not export.
pub(in super::super) fn plan(
    ctx: &Context,
    function: Ptr<Operation>,
    body: &Body<'_>,
    moves: &MoveFacts,
) -> Result<ReceiverDrops> {
    let slots = body.slots;
    let name = slots.symbol.clone();
    let declarations = body.reader.types.declarations();
    let Some(slot) = out_self_slot_of(&slots.symbol, slots.params, &slots.names, declarations)
    else {
        return Ok(ReceiverDrops {
            name,
            ends: Vec::new(),
        });
    };
    let Some(value) = slots
        .values
        .iter()
        .find(|(_, var)| **var == slot)
        .map(|(value, _)| *value)
    else {
        return body.shape();
    };
    let root_ty = slot_type(ctx, body, slot)?;
    let declared = receiver_fields(root_ty.as_ref(), declarations);
    let fields = declared.clone().unwrap_or_default();
    let entry = entry_states(
        slots.names.len(),
        slots.params,
        Some((slot, receiver_entry(declared.as_deref()))),
    );
    let deaths: Vec<Ptr<Operation>> = nested_ops(ctx, function)
        .into_iter()
        .filter(|op| {
            Operation::get_op::<DestroyOp>(*op, ctx).is_some_and(|destroy| {
                destroy.place(ctx).is_none() && destroy.get_operand(ctx) == value
            })
        })
        .collect();
    let mut decided: HashMap<Ptr<Operation>, ReceiverEnd> = HashMap::new();
    if !deaths.is_empty() {
        let observed = observe_move_states(ctx, moves, entry, &mut |state, op| {
            if deaths.contains(&op) {
                decided.insert(op, receiver_end(&state[slot as usize], &fields));
            }
        });
        if observed.is_err() {
            decided.clear();
        }
    }
    let ends = deaths
        .into_iter()
        .map(|death| {
            let held = match decided.remove(&death) {
                Some(ReceiverEnd::Whole) => return (death, None),
                Some(ReceiverEnd::Fields(held)) => held,
                None => Vec::new(),
            };
            let location = death.deref(ctx).loc().clone();
            let parts = held
                .into_iter()
                .map(|index| {
                    let (field, ty) = &fields[index];
                    let mut place = MirPlace::root(slot, root_ty.clone());
                    place.project(Proj::Field(field.clone()), ty.clone());
                    Placed::new(Kill::Part { slot: value, place }, location.clone())
                })
                .collect();
            (death, Some(parts))
        })
        .collect();
    Ok(ReceiverDrops { name, ends })
}

/// Replace each death of `drops` that does not stay whole by its fields'
/// deaths.
///
/// # Errors
///
/// A field's death whose ops do not build.
pub(in super::super) fn apply(ctx: &mut Context, drops: ReceiverDrops) -> Result<()> {
    for (death, parts) in drops.ends {
        let Some(parts) = parts else {
            continue;
        };
        let mut at = At::Before(death);
        for part in parts {
            at = At::After(part.insert(ctx, &drops.name, at)?);
        }
        Operation::erase(death, ctx);
    }
    Ok(())
}
