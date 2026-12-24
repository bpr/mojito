//! The walrus `target := value`, the counterpart of upstream's
//! `BinOpNode::emitWalrus`, which stores into the target and yields the
//! stored value: for a register-passable type the value, read where the
//! walrus is written, and for a memory type its destination, which the
//! consumer reads or copies as it does a name's, at its call's setup. The
//! check records which ([`CheckedOp::Named`]'s `yields_value`).
//!
//! The store is built once, where the walrus is written, and its place
//! remembered for the statement ([`Emitter::walrus_place`]): a name's slot,
//! a field's or an element's place, or the place an accessor's reference
//! or a pointer designates, held in a hidden slot. A subscript its setter
//! stores has no place, so its walrus yields a copy of the value taken
//! before the setter does ([`Emitter::yield_stored`]).

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_checked::checked::{CheckedExpr, CheckedNodeId, CheckedOp, CheckedSubscriptLValue};
use mojito_dialect::import::pointer_conversion;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::var::{Access, RefStoreOp};
use mojito_dialect::mojito::slot::VarStoreAttr;
use mojito_dialect::types::import_type;
use mojito_hir::hir::HirExpr;
use mojito_ir::MirPlace;
use mojito_types::types::{Ty, TyKind};

use crate::emitter::{EmitError, Emitter};
use crate::exprs::Uses;

/// What a store wrote through.
pub enum Stored {
    /// The place it stored into.
    Place(MirPlace),
    /// A getter's reference, or a pointer's.
    Reference(Value),
    /// A setter or an uninitialized address, which leaves no place to
    /// read.
    NoPlace,
}

/// The walrus whose setter-stored value is being built.
pub struct WalrusYield {
    /// The node of the value the setter takes.
    pub value: CheckedNodeId,
    /// The walrus's type.
    pub ty: Option<Ty>,
    /// The copy of the value, once it is built.
    pub copy: Option<Value>,
}

impl<'a> Emitter<'a> {
    /// The value of walrus `node`, which `expression` evaluates, as the
    /// lowering's `walrus_read` and `lower_walrus_store` read it.
    pub fn walrus_read(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let [target, value] = expression.children.as_slice() else {
            return self.refuse("expr.Named");
        };
        if self.stores_through_setter(target) {
            let enclosing = self.walrus_yield.replace(WalrusYield {
                value: self.handled(value).node,
                ty: node.ty.clone(),
                copy: None,
            });
            let stored = self.store_place(ctx, target, value);
            let yielded = std::mem::replace(&mut self.walrus_yield, enclosing);
            stored?;
            return match yielded.and_then(|walrus| walrus.copy) {
                Some(copy) => Ok(copy),
                None => self.refuse("expr.Named"),
            };
        }
        let place = self.walrus_place(ctx, (expression, node))?;
        let Some(ty) = place.ty.clone().or_else(|| node.ty.clone()) else {
            return self.refuse("expr.untyped");
        };
        let location = node.location();
        self.place_use(ctx, (&place, &ty), &location, uses)
    }

    /// Whether the walrus `node`, which `expression` evaluates, yields its
    /// stored destination.
    pub fn yields_destination(&self, expression: &HirExpr, node: &CheckedExpr) -> bool {
        matches!(
            node.op,
            CheckedOp::Named {
                yields_value: false,
                ..
            }
        ) && expression
            .children
            .first()
            .is_some_and(|target| !self.stores_through_setter(target))
    }

    /// Whether `expression` is a field chain over a value no slot holds: a
    /// walrus that yields its value, a literal, or a chained comparison.
    pub fn rooted_at_value(&self, expression: &HirExpr) -> bool {
        self.walrus_root(expression)
            .is_some_and(|(walrus, node)| !self.yields_destination(walrus, node))
            || self.rooted_at_literal(expression)
    }

    /// Store the walrus the place `operand` designates is rooted at, where
    /// it is written, ahead of the setup its read may belong to.
    pub fn store_walrus_root(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
    ) -> Result<(), EmitError> {
        let operand = self
            .converted(operand)
            .map_or(operand, |(_, source)| source);
        match self.walrus_root(operand) {
            Some((walrus, node)) if self.yields_destination(walrus, node) => {
                self.walrus_place(ctx, (walrus, node)).map(drop)
            }
            _ => Ok(()),
        }
    }

    /// The transfer `node` of the walrus `operand`, `(x := v)^`: its
    /// destination moved out of, as the lowering's `transfer` moves it.
    pub fn walrus_transfer(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        let place = self.lvalue(ctx, operand)?;
        if place.is_whole_root() {
            let Some(ty) = place.ty.clone() else {
                return self.refuse("expr.untyped");
            };
            return self.move_out_held(ctx, place.root, &ty, &node.location());
        }
        let value = self.move_place(ctx, &place, node)?;
        if let Some(ty) = place.ty {
            self.value_tys.insert(value, ty);
        }
        Ok(value)
    }

    /// The place the walrus stores into, its store built once, at the
    /// walrus, as the lowering's `walrus_stored_place` lowers it. A walrus
    /// a setter stores has none.
    pub fn walrus_place(
        &mut self,
        ctx: &mut Context,
        walrus: (&HirExpr, &CheckedExpr),
    ) -> Result<MirPlace, EmitError> {
        if let Some(place) = self.walrus_destinations.get(&walrus.1.id) {
            return Ok(place.clone());
        }
        let place = self.at(Some(walrus.1.location()), |this| {
            this.stored_walrus_place(ctx, walrus.0)
        })?;
        self.walrus_destinations.insert(walrus.1.id, place.clone());
        Ok(place)
    }

    /// Copy `value`, the built value of `expression`, for the walrus
    /// whose setter is about to take it; nothing for any other value.
    pub fn yield_stored(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        value: Value,
    ) -> Result<(), EmitError> {
        let node = self.handled(expression).node;
        let Some(ty) = self
            .walrus_yield
            .as_ref()
            .filter(|walrus| walrus.value == node && walrus.copy.is_none())
            .map(|walrus| walrus.ty.clone())
        else {
            return Ok(());
        };
        let (Some(ty), Some(at)) = (ty, self.tables.expression(node).map(CheckedExpr::location))
        else {
            return self.refuse("expr.untyped");
        };
        let copied = self.copy_read(ctx, value, &ty, (&at, None))?;
        if let Some(walrus) = &mut self.walrus_yield {
            walrus.copy = Some(copied);
        }
        Ok(())
    }

    /// Whether an assignment to `target` calls a setter, which leaves no
    /// place to read.
    fn stores_through_setter(&self, target: &HirExpr) -> bool {
        self.tables
            .expression(self.handled(target).node)
            .is_some_and(|target| {
                matches!(
                    target.op.subscript_lvalue(),
                    Some(CheckedSubscriptLValue::Set { .. } | CheckedSubscriptLValue::WriteBack(_))
                )
            })
    }

    /// The walrus the field chain `expression` is rooted at, and its node.
    fn walrus_root<'e>(&self, expression: &'e HirExpr) -> Option<(&'e HirExpr, &'a CheckedExpr)> {
        let (used, _) = self.used(expression, "place").ok()?;
        let node = self.tables.expression(used.node)?;
        match &node.op {
            CheckedOp::Named { .. } => Some((used, node)),
            CheckedOp::Member { .. } => self.walrus_root(used.children.first()?),
            _ => None,
        }
    }

    /// Whether `expression` is a field chain over a literal or a chained
    /// comparison.
    fn rooted_at_literal(&self, expression: &HirExpr) -> bool {
        let used = self.handled(expression);
        let Some(CheckedOp::Member { .. }) = self.tables.expression(used.node).map(|node| &node.op)
        else {
            return false;
        };
        used.children.first().is_some_and(|object| {
            let root = self.handled(object);
            matches!(
                self.tables.expression(root.node).map(|node| &node.op),
                Some(
                    CheckedOp::Bool(_)
                        | CheckedOp::Int(_)
                        | CheckedOp::Float(_)
                        | CheckedOp::Str(_)
                        | CheckedOp::None
                        | CheckedOp::Compare { .. }
                )
            ) || self.rooted_at_literal(root)
        })
    }

    /// Build the store of the walrus `expression` evaluates, and answer the
    /// place it stored into.
    fn stored_walrus_place(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
    ) -> Result<MirPlace, EmitError> {
        let [target, value] = expression.children.as_slice() else {
            return self.refuse("place.Named");
        };
        let Some(node) = self.tables.expression(self.handled(target).node) else {
            return self.refuse("expr.unchecked");
        };
        if matches!(node.op, CheckedOp::Identifier(..)) {
            return self.stored_name_place(ctx, node, value);
        }
        match self.store_place(ctx, target, value)? {
            Stored::Place(place) => Ok(place),
            Stored::Reference(handle) => {
                self.stored_reference_place(ctx, (self.handled(target), node), handle)
            }
            Stored::NoPlace => self.refuse("place.Named"),
        }
    }

    /// Store `value` into the slot of name `target`, binding the name when
    /// the walrus declares it, and answer the place it roots, as the
    /// lowering's `walrus_name_store` stores it.
    fn stored_name_place(
        &mut self,
        ctx: &mut Context,
        target: &CheckedExpr,
        value: &HirExpr,
    ) -> Result<MirPlace, EmitError> {
        let Some(at) = self
            .tables
            .expression(self.handled(value).node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let stored = self.value(ctx, value)?;
        let Some(slot) = self
            .cfg
            .slots
            .get(&target.id)
            .copied()
            .or_else(|| self.owner_slots.get(&target.binding?).copied())
        else {
            return self.refuse("expr.name");
        };
        if let Some(binding) = target.binding {
            self.owner_slots.entry(binding).or_insert(slot);
        }
        let stored = match self.slot_tys.get(&slot).cloned() {
            Some(ty) => self.materialize_at(ctx, stored, &ty, &at)?,
            None => stored,
        };
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Absent,
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, stored, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(self.slot_place(slot, target))
    }

    /// The place walrus target `target`, node `node`, designates through
    /// `handle`, the getter's reference or the pointer its store wrote
    /// through, as the lowering's `materialize_stored_reference` holds it:
    /// a pointer is converted to its own `!lit.ref`, as upstream's
    /// `lit.ref.from_pointer` makes it.
    fn stored_reference_place(
        &mut self,
        ctx: &mut Context,
        (target, node): (&HirExpr, &CheckedExpr),
        handle: Value,
    ) -> Result<MirPlace, EmitError> {
        let Some(ty) = self.value_tys.get(&handle).cloned() else {
            return self.refuse("expr.untyped");
        };
        let (handle, reference) = match ty.kind() {
            TyKind::Ref(reference) => (handle, reference.clone()),
            kind => {
                let Some(reference) = kind.pointer_lit_ref() else {
                    return self.refuse("place.Named");
                };
                let ty = Ty::new(TyKind::Ref(reference.clone()));
                let dest = self.fresh(&node.location(), None);
                let into = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
                let op = pointer_conversion(ctx, handle, into);
                self.define(ctx, op, &[dest]);
                let converted = op.deref(ctx).get_result(0);
                self.value_tys.insert(converted, ty);
                (converted, reference)
            }
        };
        self.held_reference_place(
            ctx,
            (target, node),
            (&reference, handle),
            (false, false, false),
        )
    }
}
