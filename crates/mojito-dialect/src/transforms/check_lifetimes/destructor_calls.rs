//! The destructor calls of drop elaboration, upstream's
//! `DestructorInserter::emitDestructorCall` (`CheckLifetimes.cpp:4102`),
//! which MIR's `analysis::emit_destructor_calls` is the oracle of, over the
//! body copy elision left.
//!
//! Three steps, each a walk of the body in MIR's instruction order
//! ([`mir_ordered_ops`]):
//!
//! - each death of a pack aggregate that names no destructor becomes its
//!   elements' deaths and its slot's end ([`pack_deaths`]), as
//!   `VariadicPack.__deinit__` destroys each element, and each op a region
//!   holds without a location, a death at a region's entry, takes its
//!   nearest located enclosing op's, as every op upstream has one;
//! - each `mojito.drop_reg` of a memory-only value stores it to a fresh
//!   slot, `$drop_r<N>`, and destroys that slot, as upstream stores a
//!   value that is no reference to an implicit `__dtor_tmp__` var;
//! - each death names the destructor of its type, and each that names one
//!   becomes that destructor's `kgen.call`, taking its `deinit self`: a
//!   dying register itself, a register-passable slot's or part's value
//!   moved out of it, or a mutable reference to a memory-only one's
//!   storage. Each storage destroy (`mojito.pointer_destroy`) names its
//!   element's destructor.
//!
//! A value a call takes is named after a fresh register, in MIR's order,
//! with the span of the latest register originating in the dying slot,
//! and the call's result with the same span, as MIR's `lower_drops`
//! numbers and spans them. The module initializer's values live to the
//! program's end, so it gets the last step alone.

use std::collections::HashMap;

use pliron::builtin::op_interfaces::OneOpdInterface;
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_mir::mir::{
    MirPlace, PackDeath, Reg, UseMode, consumed_place_handle, owned_pack_slot, pack_deaths,
};
use mojito_types::types::Ty;

use super::MODULE_INITIALIZER;
use super::facts::{Slots, VarId};
use crate::export::{chain_place, mir_ordered_ops, value_register};
use crate::import::place_reference;
use crate::kgen::call::FuncSymbolAttr;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::lit::ownership::MarkDestroyedOp;
use crate::lit::var::{Access, LoadConsumeOp, RefStoreOp, VarDeclOp};
use crate::location::{locate_unlocated, location_span, value_location, without_origin};
use crate::mojito::OptionalName;
use crate::mojito::lifecycle::{
    DestroyOp, DropRegOp, PointerDestroyOp, clear_destructor, destructor, set_destructor,
};
use crate::mojito::slot::{
    ATTR_KEY_MOJITO_SLOTS, PayloadUseMode, PayloadVar, PlaceAttr, RefMakeOp, SlotsAttr, VarAttr,
    VarStoreAttr, VarUseAttr, referent, slot_type,
};
use crate::rewriter::{PatternRewriter, named_values, operands};
use crate::transforms::callees::declared_signature;
use crate::transforms::lifecycle_calls::{lower_destroy_death, lower_drop};
use crate::transforms::lower_lit_ops::erase_dead_steps;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::import_type;

/// Emit the destructor calls of the generator `function`, its types read
/// by `types`, each value made named by `rewriter`.
///
/// # Errors
///
/// A body whose slots, places, or types the readers do not read, a death
/// of a part indexed by a value no register names, or a destructor no
/// declaration declares.
pub(super) fn emit(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    rewriter: &mut PatternRewriter<'_>,
) -> Result<()> {
    let symbol = Slots::of(ctx, function)?.symbol;
    if symbol != MODULE_INITIALIZER {
        refine_packs(ctx, function, types)?;
        locate_unlocated(ctx, function, None);
        spill_register_deaths(ctx, function, types)?;
    }
    call_destructors(ctx, function, types, rewriter)
}

/// The place the `mojito.destroy` `destroy` of the body `slots` describes
/// ends: a whole slot, typed as its referent, or the place it carries.
fn dying_place(
    ctx: &Context,
    types: &TrivialTypes,
    slots: &Slots,
    destroy: DestroyOp,
) -> Result<MirPlace> {
    let reference = destroy.get_operand(ctx);
    let Some(place) = destroy.place(ctx) else {
        let slot = slots.values.get(&reference).copied().map_or_else(
            || input_err_noloc!("`{}` destroys a value that is no slot", slots.symbol),
            Ok,
        )?;
        let ty = referent(ctx, reference.get_type(ctx))
            .map(|ty| types.export(ctx, ty))
            .transpose()?;
        return Ok(MirPlace::root(slot, ty));
    };
    chain_place(
        ctx,
        types.params(),
        |value| slots.values.get(&value).copied(),
        &slots.symbol,
        reference,
        &place,
    )
}

/// Give the death or storage destroy `op` of a value of type `ty` the
/// destructor of `ty`, or none when its type names none; the destructor.
fn name_destructor(
    ctx: &Context,
    types: &TrivialTypes,
    op: Ptr<Operation>,
    ty: Option<&Ty>,
) -> Result<Option<FuncSymbolAttr>> {
    let declarations = types.declarations();
    let Some(symbol) = ty.and_then(|ty| declarations.destructor(ty)) else {
        clear_destructor(ctx, op);
        return Ok(None);
    };
    let Some(signature) = declared_signature(ctx, declarations, symbol)? else {
        return input_err_noloc!("a death names `{symbol}`, which no declaration declares");
    };
    let member = FuncSymbolAttr {
        symbol: symbol.to_string(),
        arguments: Vec::new(),
        signature,
    };
    set_destructor(ctx, op, Some(member.clone()));
    Ok(Some(member))
}

/// Refine each death of a pack aggregate naming no destructor into its
/// elements' deaths and its slot's end, each at the death's location, as
/// MIR's `refine_pack_drops` does.
fn refine_packs(ctx: &mut Context, function: Ptr<Operation>, types: &TrivialTypes) -> Result<()> {
    let declarations = types.declarations();
    let slots = Slots::of(ctx, function)?;
    let owned_pack = declarations
        .signature(&slots.symbol)
        .declaration()
        .and_then(owned_pack_slot);
    let runs_no_code = |ty: &Ty| declarations.drop_runs_no_code(ty);
    let mut refined = Vec::new();
    for op in mir_ordered_ops(ctx, function) {
        let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) else {
            continue;
        };
        if destructor(ctx, op).is_some() {
            continue;
        }
        let place = dying_place(ctx, types, &slots, destroy)?;
        if let Some(deaths) = pack_deaths(&place, owned_pack, &runs_no_code) {
            refined.push((op, deaths));
        }
    }
    if refined.is_empty() {
        return Ok(());
    }
    let registers: HashMap<u32, Value> = named_values(ctx, function).into_iter().collect();
    let by_slot: HashMap<VarId, Value> = slots
        .values
        .iter()
        .map(|(value, slot)| (*slot, *value))
        .collect();
    let symbol = slots.symbol.as_str();
    let slot = |slot: VarId| {
        by_slot.get(&slot).copied().map_or_else(
            || input_err_noloc!("`{symbol}` destroys a pack in its slot ${slot}, which it lacks"),
            Ok,
        )
    };
    let operand = |register: Reg| {
        registers.get(&register.0).copied().map_or_else(
            || {
                input_err_noloc!(
                    "`{symbol}` indexes a pack by %r{}, which it lacks",
                    register.0
                )
            },
            Ok,
        )
    };
    for (op, deaths) in refined {
        let location = op.deref(ctx).loc().clone();
        let mut made = Vec::new();
        for death in deaths {
            match death {
                PackDeath::Element(place) => {
                    let root = slot(place.root)?;
                    let (reference, attr) =
                        place_reference(ctx, symbol, (root, &place), &operand, &mut made)?;
                    made.push(DestroyOp::new(ctx, reference, Some(attr), None).get_operation());
                }
                PackDeath::End(var) => {
                    made.push(MarkDestroyedOp::new(ctx, slot(var)?, None).get_operation());
                }
            }
        }
        for new in made {
            new.deref_mut(ctx).set_loc(location.clone());
            new.insert_before(ctx, op);
        }
        let read = operands(ctx, op);
        Operation::erase(op, ctx);
        erase_dead_steps(ctx, read);
    }
    Ok(())
}

/// End each dying value of a memory-only type through storage, as MIR's
/// `drop_registers_through_storage` does: its `mojito.drop_reg` becomes a
/// fresh slot's definition by the value and that slot's
/// `mojito.destroy`, both at the death's location, the slot declared last
/// among the body's.
fn spill_register_deaths(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
) -> Result<()> {
    let declarations = types.declarations();
    let slots = Slots::of(ctx, function)?;
    let mut spilled = Vec::new();
    for op in mir_ordered_ops(ctx, function) {
        let Some(drop) = Operation::get_op::<DropRegOp>(op, ctx) else {
            continue;
        };
        let value = drop.get_operand(ctx);
        let ty = types.export(ctx, value.get_type(ctx))?;
        if !declarations.register_passable(&ty) {
            spilled.push((op, value, ty));
        }
    }
    if spilled.is_empty() {
        return Ok(());
    }
    keep_slots(ctx, function, &slots)?;
    let mut last = slots
        .entry
        .deref(ctx)
        .iter(ctx)
        .take_while(|op| Operation::is_op::<VarDeclOp>(*op, ctx))
        .last();
    for (count, (op, value, ty)) in (slots.names.len()..).zip(spilled) {
        let register = value_register(ctx, value)?;
        let var = VarAttr(PayloadVar {
            name: format!("$drop_r{register}"),
            ref_binding: false,
        });
        let declared = VarDeclOp::new(ctx, var, slot_type(ctx, &ty)?).get_operation();
        match last {
            Some(previous) => declared.insert_after(ctx, previous),
            None => declared.insert_at_front(slots.entry, ctx),
        }
        last = Some(declared);
        let slot = declared.deref(ctx).get_result(0);
        slot.set_name(ctx, Some(Identifier::try_from(format!("v{count}"))?));
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(value.get_type(ctx)),
            in_place: false,
        });
        let store = RefStoreOp::new(ctx, value, slot, Some(access)).get_operation();
        let member = destructor(ctx, op);
        let destroy = DestroyOp::new(ctx, slot, None, member).get_operation();
        let location = op.deref(ctx).loc().clone();
        for new in [store, destroy] {
            new.deref_mut(ctx).set_loc(location.clone());
            new.insert_before(ctx, op);
        }
        Operation::erase(op, ctx);
    }
    Ok(())
}

/// Mark `function`, whose slots are `slots`, as a body keeping its slots,
/// as the import marks one declaring any: a body declaring none so far has
/// no parameter either, since each parameter is a slot.
fn keep_slots(ctx: &Context, function: Ptr<Operation>, slots: &Slots) -> Result<()> {
    let attributes = &mut function.deref_mut(ctx).attributes;
    if attributes
        .get::<SlotsAttr>(&ATTR_KEY_MOJITO_SLOTS)
        .is_some()
    {
        return Ok(());
    }
    if slots.entry.deref(ctx).get_num_arguments() > 0 {
        return input_err_noloc!(
            "`{}` binds entry arguments and keeps no slots, so a value it drops has no slot",
            slots.symbol
        );
    }
    attributes.set(ATTR_KEY_MOJITO_SLOTS.clone(), SlotsAttr(Vec::new()));
    Ok(())
}

/// Name the destructor of each death and storage destroy, and lower each
/// death naming one to its call, as MIR's `name_destructors` does.
fn call_destructors(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    rewriter: &mut PatternRewriter<'_>,
) -> Result<()> {
    let slots = Slots::of(ctx, function)?;
    let spans = death_spans(ctx, function)?;
    for op in mir_ordered_ops(ctx, function) {
        if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) {
            let place = dying_place(ctx, types, &slots, destroy)?;
            let Some(member) = name_destructor(ctx, types, op, place.ty.as_ref())? else {
                continue;
            };
            let made = receiver(ctx, types, &slots, destroy, &place)?;
            let span = spans.get(&place.root).cloned().unwrap_or(Location::Unknown);
            lower_destroy_death(ctx, rewriter, destroy, member, (made, span))?;
        } else if let Some(drop) = Operation::get_op::<DropRegOp>(op, ctx) {
            let ty = types.export(ctx, drop.get_operand(ctx).get_type(ctx))?;
            if let Some(member) = name_destructor(ctx, types, op, Some(&ty))? {
                lower_drop(ctx, rewriter, drop, member)?;
            }
        } else if let Some(teardown) = Operation::get_op::<PointerDestroyOp>(op, ctx) {
            let element = teardown
                .element(ctx)
                .map(|element| types.export(ctx, element))
                .transpose()?;
            name_destructor(ctx, types, op, element.as_ref())?;
        }
    }
    Ok(())
}

/// The op, unlinked, handing the destructor call at `destroy` its `deinit
/// self`, which `place` of the body `slots` holds: its value moved out of
/// it when its type is register-passable (a whole slot's forwarding use),
/// else a mutable reference to its storage, as MIR's `lower_drops` makes
/// it.
fn receiver(
    ctx: &mut Context,
    types: &TrivialTypes,
    slots: &Slots,
    destroy: DestroyOp,
    place: &MirPlace,
) -> Result<Ptr<Operation>> {
    let Some(ty) = place.ty.clone() else {
        return input_err_noloc!("`{}` destroys a place of no type", slots.symbol);
    };
    let reference = destroy.get_operand(ctx);
    let handle = import_type(ctx, &ty)?;
    let carried = destroy.place(ctx).unwrap_or(PlaceAttr {
        root_ty: OptionalType::Some(handle),
        ty: OptionalType::Some(handle),
        through: OptionalNumber::Absent,
    });
    if types.declarations().register_passable(&ty) {
        let access = if place.proj.is_empty() && place.through.is_none() {
            Access::Use(VarUseAttr {
                mode: PayloadUseMode::import(UseMode::Forward),
                constructor: OptionalName::Absent,
            })
        } else {
            Access::Place(carried)
        };
        return Ok(LoadConsumeOp::new(ctx, reference, access, handle).get_operation());
    }
    let binds_root = slots
        .ref_bindings
        .iter()
        .any(|(_, slot)| *slot == place.root);
    let made = import_type(ctx, &consumed_place_handle(place, binds_root, ty))?;
    Ok(RefMakeOp::new(ctx, reference, carried, made).get_operation())
}

/// Where each slot of `function` dies, as MIR's `death_span` reads it: the
/// span of the highest register originating in it, without the origin.
fn death_spans(ctx: &Context, function: Ptr<Operation>) -> Result<HashMap<VarId, Location>> {
    let mut latest: HashMap<VarId, (u32, Location)> = HashMap::new();
    for (register, value) in named_values(ctx, function) {
        let location = value_location(ctx, value);
        let Some((_, Some(origin))) = location_span(ctx, &location)? else {
            continue;
        };
        match latest.get(&origin) {
            Some((highest, _)) if *highest > register => {}
            _ => {
                latest.insert(origin, (register, location));
            }
        }
    }
    Ok(latest
        .into_iter()
        .map(|(slot, (_, location))| (slot, without_origin(location)))
        .collect())
}
