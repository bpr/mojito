//! Written-back subscripts, the counterpart of upstream's `SubscriptDLValue`
//! used as a mutable place: a value `__getitem__`'s result, loaded into a
//! temporary the operation works on, then stored through `__setitem__` once
//! the operation returns.

use pliron::context::Context;

use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedSubscriptLValue, CheckedSubscriptWriteBack,
};
use mojito_dialect::place::Place;

use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::stores::SubscriptDLValue;

/// One written-back subscript whose store awaits the end of the operation
/// using it: the subscript `target`, whose core is `node`, its accessor
/// `plan`, its formed `lvalue`, and the `element` its getter loaded.
pub struct PendingWriteBack {
    target: ExprTree,
    lvalue: SubscriptDLValue,
    element: Place,
}

/// The accessors subscript `node` is written back through, when the check
/// planned its write-back.
pub fn write_back(node: &CheckedExpr) -> Option<&CheckedSubscriptWriteBack> {
    match node.op.subscript_lvalue()? {
        CheckedSubscriptLValue::WriteBack(plan) => Some(plan),
        CheckedSubscriptLValue::Store(_) | CheckedSubscriptLValue::Set { .. } => None,
    }
}

impl Emitter<'_> {
    /// The place of written-back subscript `target`: the element its getter
    /// loads, whose store is pending until the enclosing operation ends
    /// ([`Self::with_write_backs`]). The receiver and the indexes are
    /// evaluated where written; the getter runs at the setup of the call
    /// awaiting it, when `target` is one of its operands.
    pub fn write_back_place(
        &mut self,
        ctx: &mut Context,
        target: &ExprTree,
    ) -> Result<Place, EmitError> {
        let lvalue = self.open_write_back(ctx, target)?;
        if let Some(node) = self.tables.expression(target.node) {
            self.begin_awaited_setup_read(ctx, node.id);
        }
        self.load_write_back(ctx, target, lvalue)
    }

    /// The written-back subscript `target` formed where it is written, its
    /// receiver and its indexes evaluated and its getter not run.
    pub fn open_write_back(
        &mut self,
        ctx: &mut Context,
        target: &ExprTree,
    ) -> Result<SubscriptDLValue, EmitError> {
        let tables = self.tables;
        let Some((node, plan)) = tables
            .expression(target.node)
            .and_then(|node| Some((node, write_back(node)?)))
        else {
            return self.refuse("access.write_back");
        };
        self.subscript_dlvalue(ctx, (target, node), (&plan.getter, &plan.setter))
    }

    /// The place of the element the getter of `lvalue`, written-back subscript
    /// `target`'s, loads, its store pending.
    pub fn load_write_back(
        &mut self,
        ctx: &mut Context,
        target: &ExprTree,
        lvalue: SubscriptDLValue,
    ) -> Result<Place, EmitError> {
        let tables = self.tables;
        let Some((node, plan)) = tables
            .expression(target.node)
            .and_then(|node| Some((node, write_back(node)?)))
        else {
            return self.refuse("access.write_back");
        };
        let element =
            self.load_subscript(ctx, (target, node), &lvalue, (&plan.getter, plan.element.0))?;
        self.pending_write_backs.push(PendingWriteBack {
            target: target.clone(),
            lvalue,
            element: element.clone(),
        });
        Ok(element)
    }

    /// The subscript `expression` is, under the uses over it, when it is
    /// written back: its getter runs at the setup of the call it is an
    /// operand of, as upstream loads a `SubscriptDLValue` where the call
    /// uses it.
    pub fn written_back(&self, expression: &ExprTree) -> Option<CheckedNodeId> {
        let node = self.tables.expression(self.handled(expression).node)?;
        write_back(node).map(|_| node.id)
    }

    /// Store each written-back subscript pending, innermost first.
    pub fn store_write_backs(&mut self, ctx: &mut Context) -> Result<(), EmitError> {
        while let Some(pending) = self.pending_write_backs.pop() {
            let tables = self.tables;
            let Some((node, plan)) = tables
                .expression(pending.target.node)
                .and_then(|node| Some((node, write_back(node)?)))
            else {
                return self.refuse("access.write_back");
            };
            self.store_subscript(
                ctx,
                (&pending.target, node),
                &pending.lvalue,
                (&plan.getter, &plan.setter),
                &pending.element,
            )?;
        }
        Ok(())
    }

    /// Build what `build` builds, an operation that may use written-back
    /// subscripts, then store each back, innermost first, as upstream stores
    /// a `SubscriptDLValue` once the operation through it returns.
    pub fn with_write_backs<R>(
        &mut self,
        ctx: &mut Context,
        build: impl FnOnce(&mut Self, &mut Context) -> Result<R, EmitError>,
    ) -> Result<R, EmitError> {
        let enclosing = std::mem::take(&mut self.pending_write_backs);
        let built = build(self, ctx).and_then(|built| self.store_write_backs(ctx).map(|()| built));
        self.pending_write_backs = enclosing;
        built
    }
}
