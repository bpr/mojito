//! The values a body abandons, upstream's `emitDestructorCall`
//! (`CheckLifetimes.cpp`) where a death's type has no destructor.
//!
//! Drop elaboration has put a death where each value dies. One of a type that
//! must be explicitly destroyed, by the clauses and `comptime if` arms around it
//! ([`Assumptions`]), is the error.

use std::collections::HashMap;

use pliron::builtin::op_interfaces::OneOpdInterface;
use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use super::destructor_calls::dying_place;
use super::facts::{Slots, VarId};
use crate::export::ordered_ops;
use crate::lit::assumptions::Assumptions;
use crate::lit::type_decl_info::{SpecialMemberInfo, TypeDeclInfo};
use crate::location::own_span;
use crate::mojito::lifecycle::{DestroyOp, DropRegOp};
use crate::mojito::slot::VarDeclareOp;
use mojito_common::error::OwnershipError;
use mojito_common::token::SourceSpan;

/// The value the generator `function`, whose deaths are placed, abandons: the
/// last in instruction order, which upstream's backward walk reports first.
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
    let mut body = Abandoned {
        ctx,
        function,
        types,
        slots: &slots,
        ops: &ops,
        makers: None,
    };
    for op in ops.iter().rev() {
        if let Some(dying) = body.dying(*op)?
            && let Some(error) = body.judge(*op, &dying)?
        {
            return Ok(Some(error));
        }
    }
    Ok(None)
}

/// One body being asked what it abandons.
struct Abandoned<'a> {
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
}

impl Abandoned<'_> {
    /// What the op `op` ends, when it is a death.
    fn dying(&self, op: Ptr<Operation>) -> Result<Option<Dying>> {
        let ctx = self.ctx;
        if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) {
            let place = dying_place(ctx, self.slots, destroy)?;
            return Ok(place.ty.map(|ty| Dying {
                ty,
                holder: Holder::Slot(place.root),
            }));
        }
        Ok(Operation::get_op::<DropRegOp>(op, ctx).map(|drop| {
            let value = drop.get_operand(ctx);
            Dying {
                ty: value.get_type(ctx),
                holder: Holder::Register(value),
            }
        }))
    }

    /// The error of the death `op`, where nothing around it proves that what
    /// dies has a destructor.
    fn judge(&mut self, op: Ptr<Operation>, dying: &Dying) -> Result<Option<OwnershipError>> {
        let ctx = self.ctx;
        let alone = Assumptions::default();
        if self.types.destructor_for_type(ctx, dying.ty, &alone)? == SpecialMemberInfo::Available {
            return Ok(None);
        }
        let mut known = Assumptions::at(ctx, self.function, op)?;
        let made = self.maker(&dying.holder);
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
            span: self.span(op, made)?,
        }))
    }

    /// The op that makes the value `holder` holds: for a slot, the first that
    /// takes it after its declaration, since a variable declared without a value
    /// has the type its first store gives it. A parameter's caller makes its
    /// value.
    fn maker(&mut self, holder: &Holder) -> Option<Ptr<Operation>> {
        let slot = match holder {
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
    /// part of it dies.
    fn name(&self, holder: &Holder) -> String {
        match holder {
            Holder::Slot(slot) => self.slots.names.get(*slot as usize),
            Holder::Register(_) => None,
        }
        .filter(|name| !name.starts_with('$'))
        .map_or_else(|| OwnershipError::TEMPORARY.to_string(), Clone::clone)
    }

    /// Where the death `op` of the value `made` makes is reported: at its own
    /// location, else its nearest located enclosing op's, else where the value
    /// was made. A body locating none of them is reported at its first value.
    fn span(&self, op: Ptr<Operation>, made: Option<Ptr<Operation>>) -> Result<SourceSpan> {
        let ctx = self.ctx;
        for start in [Some(op), made].into_iter().flatten() {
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
