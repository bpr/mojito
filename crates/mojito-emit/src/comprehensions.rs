//! Comprehensions, as upstream's `emitComprehension` builds them: the
//! empty collection's construction into a slot, the clauses nested in
//! source order around the element's insertion, and the collection moved
//! out of its slot.
//!
//! The clauses are HIR's `for` loops and conditionals
//! ([`mojito_hir::hir::HirComprehension`]), as upstream's
//! `emitComprehensionsAnd` emits each `for` clause through `emitForStmt`, so a
//! clause is emitted as the statement is and only the collection is built
//! here.

use mojito_checked::ast_type::AstType;
use mojito_dialect::lit::types::OriginMutSlot;
use pliron::context::Context;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedConstruction, CheckedExpr, CheckedNodeId, CollectionConstruction,
};
use mojito_common::slot::VarId;
use mojito_dialect::place::Place;
use mojito_hir::hir::HirExpr;

use crate::calls::CallTarget;
use crate::emitter::{EmitError, Emitter};

impl Emitter<'_> {
    /// Comprehension `node`: its collection built empty by the initializer
    /// the check selected and bound to its slot, its clauses' loops and
    /// conditionals, which insert each element ([`Self::insert_element`]), and
    /// the collection moved out.
    pub fn comprehension(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        let cfg = self.cfg;
        let (Some(construction), Some(lowered)) = (
            collection_construction(node),
            cfg.comprehensions.get(&node.id),
        ) else {
            return self.refuse("comprehension.unplanned");
        };
        let collection = lowered.collection;
        self.empty_collection(ctx, node, construction, collection)?;
        self.instructions(ctx, &lowered.clauses)?;
        self.move_out_of(
            ctx,
            (collection, construction.target.0),
            Some((&node.location(), Some(collection))),
        )
    }

    /// The insertion of the element `value`, under `key` in a dictionary, into
    /// the slot `collection` of comprehension `comprehension`, by `append`,
    /// `add`, or `__setitem__`: the insertion method's call on the slot's
    /// mutable reference, located at the value.
    pub fn insert_element(
        &mut self,
        ctx: &mut Context,
        (comprehension, collection): (CheckedNodeId, VarId),
        (key, value): (Option<&HirExpr>, &HirExpr),
    ) -> Result<(), EmitError> {
        let Some(CollectionConstruction { target, insert, .. }) = self
            .tables
            .expression(comprehension)
            .and_then(collection_construction)
        else {
            return self.refuse("comprehension.unplanned");
        };
        let location = self.location_of(value.node);
        let element = key
            .into_iter()
            .chain([value])
            .map(|operand| self.value(ctx, operand))
            .collect::<Result<Vec<_>, _>>()?;
        let place = Place::root(collection, Some(target.0));
        let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(true))?;
        let receiver = self.place_reference(ctx, &place, handle_ty, (&location, collection))?;
        let callee = self.applied_symbol(ctx, insert, Vec::new())?;
        let dest = self.fresh(&location, None);
        self.call_op(
            ctx,
            CallTarget::function(callee),
            std::iter::once(receiver).chain(element).collect(),
            (dest, AstType::none(ctx).0),
            None,
        )?;
        Ok(())
    }

    /// Store in slot `collection` the empty collection `construction` builds
    /// for comprehension `node`, its initializer's call. An initializer
    /// declaring a parameter, which the call would leave to its default, is
    /// refused.
    fn empty_collection(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        construction: &CollectionConstruction,
        collection: VarId,
    ) -> Result<(), EmitError> {
        let CollectionConstruction {
            target,
            constructor,
            ..
        } = construction;
        let Some(arguments) = target
            .non_simd_struct(ctx)
            .map(|target| target.args.clone())
        else {
            return self.refuse("comprehension.unplanned");
        };
        if self
            .declarations
            .function(constructor)
            .is_some_and(|declaration| !declaration.param_names.is_empty())
        {
            return self.refuse("call.omitted");
        }
        let callee = self.applied_symbol(ctx, constructor, arguments)?;
        let dest = self.fresh(&node.location(), None);
        let empty = self.call_op(
            ctx,
            CallTarget::function(callee),
            Vec::new(),
            (dest, target.0),
            None,
        )?;
        self.slot_tys.insert(collection, target.0);
        self.store_binding(ctx, collection, empty, target.0)
    }
}

/// How the check builds comprehension `node`'s collection.
fn collection_construction(node: &CheckedExpr) -> Option<&CollectionConstruction> {
    match node.op.callee()?.construction.as_deref()? {
        CheckedConstruction::Collection(construction) => Some(construction),
        CheckedConstruction::Initializer(_) => None,
    }
}
