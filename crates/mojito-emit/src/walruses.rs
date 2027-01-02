//! The walrus `target := value`, the counterpart of upstream's
//! `BinOpNode::emitWalrus`, which stores into the target and yields the
//! stored value: for a register-passable type the value, read where the
//! walrus is written, and for a memory type its destination, which the
//! consumer reads or copies as it does a name's, at its call's setup. The
//! check records which ([`CheckedOp::Named`]'s `yields_value`).
//!
//! The store is built where the walrus is written ([`Emitter::walrus_place`]),
//! into a name's slot, a field's or an element's place, or the place an
//! accessor's reference or a pointer designates, held in a hidden slot. An
//! lvalue its setter stores has no place, so its walrus yields the value, which
//! the setter takes as it does any value its caller keeps
//! ([`Emitter::walrus_dlvalue`]).

use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;

use mojito_checked::checked::{CheckedExpr, CheckedOp};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::var::{Access, RefStoreOp};
use mojito_dialect::mojito::slot::VarStoreAttr;
use mojito_dialect::place::Place;

use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::values::{AnyValue, Load, MLValue, MRValue};

/// What a store wrote through.
pub enum Stored {
    /// The place it stored into.
    Place(Place),
    /// A setter or an uninitialized address, which leaves no place to
    /// read.
    NoPlace,
}

impl Emitter<'_> {
    /// The value of walrus `node`, which `expression` evaluates.
    pub fn walrus_value(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
    ) -> Result<AnyValue<'static>, EmitError> {
        let [target, value] = expression.children.as_slice() else {
            return self.refuse("expr.Named");
        };
        if self.is_dynamic(target) {
            let (target, _) = self.used(target, "store")?;
            let (Some(stored), Some(ty)) = (
                self.tables.expression(target.node),
                node.ty.map(TypeHandle::from),
            ) else {
                return self.refuse("expr.untyped");
            };
            return (self.walrus_dlvalue(ctx, (target, stored), value, ty)).map(AnyValue::from);
        }
        let place = self.walrus_place(ctx, (expression, node))?;
        let Some(ty) = place.ty.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        if !self.yields_destination(expression, node) {
            let stored = self.load_place(ctx, &place, ty, (&node.location(), place.root))?;
            self.value_tys.insert(stored, ty);
            return Ok(stored.into());
        }
        Ok(AnyValue::Place(MLValue {
            origin: place.root,
            place,
            ty,
            value_ty: ty,
            load: Load::Place,
        }))
    }

    /// Whether the walrus `node`, which `expression` evaluates, yields its
    /// stored destination.
    pub fn yields_destination(&self, expression: &ExprTree, node: &CheckedExpr) -> bool {
        matches!(
            node.op,
            CheckedOp::Named {
                yields_value: false,
                ..
            }
        ) && expression
            .children
            .first()
            .is_some_and(|target| !self.is_dynamic(target))
    }

    /// Whether the walrus `node`, which `expression` evaluates, yields the value
    /// its setter stored, which it keeps.
    pub fn yields_kept(&self, expression: &ExprTree, node: &CheckedExpr) -> bool {
        matches!(node.op, CheckedOp::Named { .. })
            && (expression.children.first()).is_some_and(|target| self.is_dynamic(target))
    }

    /// The transfer of the walrus `operand`, `(x := v)^`: its destination's
    /// owned value.
    pub fn walrus_transfer(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
    ) -> Result<AnyValue<'static>, EmitError> {
        let place = self.lvalue(ctx, operand)?;
        if !place.is_whole_root() {
            return Ok(AnyValue::Memory(MRValue::Place(place)));
        }
        let Some(ty) = place.ty else {
            return self.refuse("expr.untyped");
        };
        let slot = place.root;
        Ok(AnyValue::Memory(MRValue::Slot { slot, ty }))
    }

    /// The place the walrus stores into, its store built at the walrus. A walrus
    /// a setter stores has none.
    pub fn walrus_place(
        &mut self,
        ctx: &mut Context,
        walrus: (&ExprTree, &CheckedExpr),
    ) -> Result<Place, EmitError> {
        self.at(Some(walrus.1.location()), |this| {
            this.stored_walrus_place(ctx, walrus.0)
        })
    }

    /// Build the store of the walrus `expression` evaluates, and answer the
    /// place it stored into.
    fn stored_walrus_place(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
    ) -> Result<Place, EmitError> {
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
            Stored::NoPlace => self.refuse("place.Named"),
        }
    }

    /// Store `value` into the slot of name `target`, binding the name when the
    /// walrus declares it, and answer the place it roots.
    fn stored_name_place(
        &mut self,
        ctx: &mut Context,
        target: &CheckedExpr,
        value: &ExprTree,
    ) -> Result<Place, EmitError> {
        let Some(at) = self
            .tables
            .expression(self.handled(value).node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let stored = self.value(ctx, value)?;
        let slot = self.local_slot(target)?;
        let stored = match self.slot_tys.get(&slot).copied() {
            Some(ty) => self.materialize_at(ctx, stored, ty, &at)?,
            None => stored,
        };
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Absent,
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, stored, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(self.slot_place(ctx, slot, target))
    }
}
