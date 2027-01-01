//! The values a body abandons, upstream's `emitDestructorCall`
//! (`CheckLifetimes.cpp`) where a death's type has no destructor.
//!
//! Drop elaboration has put a death where each value dies, and the emitter one
//! where a store replaces what a pointer addresses. One of a type that
//! must be explicitly destroyed, by the clauses and `comptime if` arms around it
//! ([`Assumptions`]), is the error.

use std::collections::HashMap;
use std::iter;

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::OneOpdInterface;
use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use super::destructor_calls::dying_place;
use super::destructors::{Fault, FaultKind, Site};
use super::facts::{Slots, VarId, place_step};
use super::scan_order::ScanOrder;
use crate::export::ordered_ops;
use crate::hlcf::ops::IfOp;
use crate::kgen::call::RaiseEdgeInterface;
use crate::lit::assumptions::Assumptions;
use crate::lit::ops::{ErrorReturnOp, TryRaiseOp};
use crate::lit::ownership::MarkInitializedOp;
use crate::lit::type_decl_info::{SpecialMemberInfo, TypeDeclInfo};
use crate::lit::types::RefType;
use crate::location::own_span;
use crate::mojito::lifecycle::{DestroyOp, DropRegOp, PointerDestroyOp};
use crate::mojito::slot::VarDeclareOp;
use crate::place::Place;
use crate::slots::STORE_OPERAND_SLOT;
use crate::types::isa;
use mojito_common::error::OwnershipError;
use mojito_common::token::SourceSpan;

/// The value the generator `function`, whose deaths are placed, abandons: the
/// first upstream's backward walk meets ([`ScanOrder`]).
///
/// # Errors
///
/// A body whose slots, places, or types the readers do not read.
pub(super) fn abandoned(
    ctx: &Context,
    function: Ptr<Operation>,
    types: &TypeDeclInfo,
) -> Result<Option<OwnershipError>> {
    let slots = Slots::of(ctx, function)?;
    let ops = ordered_ops(ctx, function);
    let mut deaths = Deaths::new(ctx, function, types, &slots, &ops);
    let order = ScanOrder::of(ctx, function);
    let mut met: Vec<Ptr<Operation>> = ops.iter().rev().copied().collect();
    met.sort_by_cached_key(|op| order.death(ctx, *op));
    for op in &met {
        if let Some(dying) = deaths.dying(*op)?
            && let Some(error) = deaths.judge(Site::Op(*op), thrown(ctx, *op), &dying)?
        {
            return Ok(Some(error));
        }
    }
    Ok(None)
}

/// The deaths of one body, being asked which abandon a value.
pub(super) struct Deaths<'a> {
    ctx: &'a Context,
    function: Ptr<Operation>,
    types: &'a TypeDeclInfo,
    slots: &'a Slots,
    ops: &'a [Ptr<Operation>],
    /// The first op taking each slot after its declaration, once asked.
    makers: Option<HashMap<Value, Ptr<Operation>>>,
}

/// What one death ends.
struct Dying {
    ty: TypeHandle,
    holder: Holder,
}

/// What holds a dying value.
enum Holder {
    Slot(VarId),
    Register(Value),
    /// The storage this reference or pointer addresses, which no slot of the
    /// body names.
    Referent(Value),
}

impl<'a> Deaths<'a> {
    /// The deaths of the generator `function`, whose slots are `slots` and
    /// whose ops are `ops`, in instruction order.
    pub(super) const fn new(
        ctx: &'a Context,
        function: Ptr<Operation>,
        types: &'a TypeDeclInfo,
        slots: &'a Slots,
        ops: &'a [Ptr<Operation>],
    ) -> Self {
        Self {
            ctx,
            function,
            types,
            slots,
            ops,
            makers: None,
        }
    }

    /// The error of `fault`, a death [`super::destructors::faults`] found that
    /// is not in the body: none where it is no death.
    ///
    /// # Errors
    ///
    /// As [`abandoned`].
    pub(super) fn judge_fault(&mut self, fault: &Fault) -> Result<Option<OwnershipError>> {
        let FaultKind::Death(Some(ty)) = fault.kind else {
            return Ok(None);
        };
        let ctx = self.ctx;
        let thrown = match fault.site {
            Site::Op(_) => false,
            Site::Entry(block) => {
                let first = block.deref(ctx).get_head();
                first.is_some_and(|op| thrown(ctx, op))
            }
        };
        let holder = Holder::Slot(fault.root);
        self.judge(fault.site, thrown, &Dying { ty, holder })
    }

    /// What the op `op` ends, when it is a death.
    fn dying(&self, op: Ptr<Operation>) -> Result<Option<Dying>> {
        let ctx = self.ctx;
        if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) {
            let place = dying_place(ctx, self.slots, destroy)?;
            let holder = if self.in_other_storage(&place) {
                Holder::Referent(destroy.get_operand(ctx))
            } else {
                Holder::Slot(place.root)
            };
            return Ok(place.ty.map(|ty| Dying { ty, holder }));
        }
        if let Some(destroy) = Operation::get_op::<PointerDestroyOp>(op, ctx) {
            let holder = Holder::Referent(op.deref(ctx).get_operand(0));
            return Ok(destroy.element(ctx).map(|ty| Dying { ty, holder }));
        }
        Ok(Operation::get_op::<DropRegOp>(op, ctx).map(|drop| {
            let value = drop.get_operand(ctx);
            Dying {
                ty: value.get_type(ctx),
                holder: Holder::Register(value),
            }
        }))
    }

    /// Whether the value a store through a reference replaces at `place` is one
    /// upstream tracks no value of: a `ref` binding's or a pointer's referent,
    /// not a parameter's own.
    fn in_other_storage(&self, place: &Place) -> bool {
        place.through.is_some_and(|through| {
            let mut bindings = self.slots.ref_bindings.iter();
            through != place.root || bindings.any(|(_, slot)| *slot == through)
        })
    }

    /// The error of a death at `site`, where nothing around it proves that what
    /// dies has a destructor: `thrown` when a call's error left it behind.
    fn judge(&mut self, site: Site, thrown: bool, dying: &Dying) -> Result<Option<OwnershipError>> {
        let ctx = self.ctx;
        let alone = Assumptions::default();
        if self.types.destructor_for_type(ctx, dying.ty, &alone)? == SpecialMemberInfo::Available {
            return Ok(None);
        }
        let inside = match site {
            Site::Op(op) => Some(op),
            Site::Entry(block) => block.deref(ctx).get_head(),
        };
        let mut known = Assumptions::at(ctx, self.function, inside.unwrap_or(self.function))?;
        let made = self.maker(&dying.holder, inside);
        if let Some(made) = made {
            known.assume_asserted(ctx, self.function, made);
        }
        let SpecialMemberInfo::Unavailable { message, archetype } =
            self.types.destructor_for_type(ctx, dying.ty, &known)?
        else {
            return Ok(None);
        };
        Ok(Some(OwnershipError::Abandoned {
            var: self.name(&dying.holder),
            message,
            archetype,
            thrown,
            span: self.span(site, made)?,
        }))
    }

    /// The op that makes the value `holder` holds: for a slot, the first that
    /// takes it after its declaration, since a variable declared without a value
    /// has the type its first store gives it. A parameter's caller makes its
    /// value. What a reference addresses has the type the reference has at the
    /// op `at` it dies at.
    fn maker(&mut self, holder: &Holder, at: Option<Ptr<Operation>>) -> Option<Ptr<Operation>> {
        let slot = match holder {
            Holder::Referent(_) => return at,
            Holder::Register(value) => return value.defining_op(),
            Holder::Slot(slot) => *slot,
        };
        if (slot as usize) < self.slots.params {
            return None;
        }
        let held = self.slots.values.iter().find(|(_, held)| **held == slot);
        let (ctx, ops) = (self.ctx, self.ops);
        let makers = self.makers.get_or_insert_with(|| {
            let mut makers = HashMap::new();
            let declares = |op: &&Ptr<Operation>| Operation::is_op::<VarDeclareOp>(**op, ctx);
            for op in ops.iter().filter(|op| !declares(op)) {
                for operand in op.deref(ctx).operands() {
                    makers.entry(operand).or_insert(*op);
                }
            }
            makers
        });
        makers.get(held?.0).copied()
    }

    /// The name a diagnostic gives what `holder` holds: its variable, whichever
    /// part of it dies, and none for what a store through a reference replaces.
    fn name(&self, holder: &Holder) -> Option<String> {
        let ctx = self.ctx;
        let variable = match holder {
            Holder::Slot(slot) => self.slots.names.get(*slot as usize).map(String::as_str),
            Holder::Register(_) => None,
            Holder::Referent(value) if isa::<RefType>(ctx, value.get_type(ctx)) => return None,
            Holder::Referent(_) => Some(OwnershipError::OWNED_ADDRESS),
        };
        let name = variable.map_or(OwnershipError::TEMPORARY, |name| {
            if name.starts_with(STORE_OPERAND_SLOT) {
                OwnershipError::ANONYMOUS
            } else if name.starts_with('$') {
                OwnershipError::TEMPORARY
            } else {
                name
            }
        });
        Some(name.to_string())
    }

    /// Where a death at `site` of the value `made` makes is reported: at its
    /// op's location, else its nearest located enclosing op's, else where the
    /// value was made. A body locating none of them is reported at its first
    /// value.
    fn span(&self, site: Site, made: Option<Ptr<Operation>>) -> Result<SourceSpan> {
        let ctx = self.ctx;
        let dies = match site {
            Site::Op(op) => Some(op),
            Site::Entry(block) => block.deref(ctx).get_parent_op(ctx),
        };
        for start in [dies, made].into_iter().flatten() {
            let mut at = Some(start);
            while let Some(op) = at.filter(|op| *op != self.function) {
                if let Some(span) = own_span(ctx, op)? {
                    return Ok(span);
                }
                at = op.deref(ctx).get_parent_op(ctx);
            }
        }
        Ok(self.slots.register_zero.clone())
    }
}

/// Whether a death at `op` is of a value a call's error leaves behind: it is
/// among those entering the call's error region, ahead of the mark of its error
/// slot, and the region raises.
///
/// Upstream asks the same of the `lit.ownership.mark_consumed` its own error
/// region starts with. A `for` loop's step ends the loop from there, which
/// throws nothing.
fn thrown(ctx: &Context, op: Ptr<Operation>) -> bool {
    let Some(block) = op.deref(ctx).get_parent_block() else {
        return false;
    };
    let raises = block.deref(ctx).get_terminator(ctx).is_some_and(|last| {
        Operation::is_op::<ErrorReturnOp>(last, ctx)
            || Operation::get_op::<TryRaiseOp>(last, ctx)
                .and_then(|raise| raise.matching_try(ctx))
                .is_some_and(|entered| !entered.is_loop_step(ctx))
    });
    let dies = |op: &Ptr<Operation>| {
        Operation::is_op::<DestroyOp>(*op, ctx)
            || Operation::is_op::<DropRegOp>(*op, ctx)
            || place_step(ctx, *op)
    };
    raises
        && on_raise_flag(ctx, block)
        && iter::successors(Some(op), |op| op.deref(ctx).get_next())
            .find(|op| !dies(op))
            .is_some_and(|op| Operation::is_op::<MarkInitializedOp>(op, ctx))
}

/// Whether `block` is in an `hlcf.if` on the flag of a raising call.
fn on_raise_flag(ctx: &Context, block: Ptr<BasicBlock>) -> bool {
    let on_flag = |edge: Ptr<Operation>| {
        let flag = Operation::is_op::<IfOp>(edge, ctx).then(|| edge.deref(ctx).get_operand(0))?;
        let call = Operation::get_op_dyn(flag.defining_op()?, ctx);
        op_cast::<dyn RaiseEdgeInterface>(call.as_ref())?
            .raise_flag(ctx)
            .filter(|raised| *raised == flag)
    };
    block
        .deref(ctx)
        .get_parent_op(ctx)
        .and_then(on_flag)
        .is_some()
}
