//! Comprehensions, as upstream's `emitComprehension` builds them: the
//! empty collection's construction into a slot, the clauses nested in
//! source order around the element's insertion, and the collection moved
//! out of its slot.
//!
//! Each `for` clause is the loop a `for` statement is ([`Emitter::for_loop`]),
//! as upstream's `emitComprehensionsAnd` emits it through `emitForStmt`, so
//! only the collection is built here.

use mojito_checked::ast_type::AstType;
use mojito_dialect::lit::types::OriginMutSlot;
use pliron::context::Context;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedComprehensionBinding, CheckedComprehensionClause, CheckedConstruction, CheckedExpr,
    CheckedNodeId, CheckedOp, CollectionConstruction,
};
use mojito_common::slot::VarId;
use mojito_dialect::place::Place;

use crate::body_slots::LoopSlots;
use crate::calls::CallTarget;
use crate::control_flow::{Arm, ForHeader};
use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;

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
        let body_slots = self.body_slots;
        let (
            Some(construction),
            Some(slots),
            CheckedOp::Comprehension {
                clauses,
                key,
                value,
                ..
            },
        ) = (
            collection_construction(node),
            body_slots.comprehensions.get(&node.id),
            &node.op,
        )
        else {
            return self.refuse("comprehension.unplanned");
        };
        let collection = slots.collection;
        self.empty_collection(ctx, node, construction, collection)?;
        let nest = ClauseNest {
            construction,
            collection,
            key: *key,
            value: *value,
        };
        let bound = (
            node.comprehension_bindings.as_slice(),
            slots.loops.as_slice(),
        );
        self.clauses(ctx, &nest, clauses, bound)?;
        self.move_out_of(
            ctx,
            (collection, construction.target.0),
            Some((&node.location(), Some(collection))),
        )
    }

    /// `clauses` in source order, each a `for` loop or an `hlcf.if` whose body
    /// is the rest of them, as upstream's `emitComprehensionsAnd` nests them,
    /// around the element's insertion. `bound` holds the binder and the slots of
    /// each `for` clause left.
    fn clauses(
        &mut self,
        ctx: &mut Context,
        nest: &ClauseNest<'_>,
        clauses: &[CheckedComprehensionClause],
        (binders, loops): (&[CheckedComprehensionBinding], &[LoopSlots]),
    ) -> Result<(), EmitError> {
        let Some((clause, clauses)) = clauses.split_first() else {
            let location = self.location_of(nest.value);
            return self.located(ctx, Some(location), |this, ctx| {
                this.insert_element(ctx, nest)
            });
        };
        match clause {
            CheckedComprehensionClause::For {
                iter,
                target,
                protocol,
                ..
            } => {
                let (Some((binder, binders)), Some((slots, loops)), Some(protocol)) = (
                    binders.split_first(),
                    loops.split_first(),
                    protocol.as_deref(),
                ) else {
                    return self.refuse("comprehension.unplanned");
                };
                let header = ForHeader {
                    binding: binder.owner,
                    iter: *iter,
                    protocol,
                    slots: *slots,
                };
                self.for_loop(ctx, &header, &[], |this, ctx| {
                    this.suite(ctx, target)?;
                    this.clauses(ctx, nest, clauses, (binders, loops))
                })
            }
            CheckedComprehensionClause::If(test) => {
                self.if_op(ctx, *test, &[], |this, ctx, arm| match arm {
                    Arm::Then => this.clauses(ctx, nest, clauses, (binders, loops)),
                    Arm::Elif(_) | Arm::Else => Ok(()),
                })
            }
        }
    }

    /// The insertion of the element of `nest` into its collection, by `append`,
    /// `add`, or `__setitem__`: the insertion method's call on the slot's
    /// mutable reference, located at the value.
    fn insert_element(
        &mut self,
        ctx: &mut Context,
        nest: &ClauseNest<'_>,
    ) -> Result<(), EmitError> {
        let CollectionConstruction { target, insert, .. } = nest.construction;
        let collection = nest.collection;
        let location = self.location_of(nest.value);
        let tables = self.tables;
        let element = (nest.key.into_iter())
            .chain([nest.value])
            .map(|operand| self.value(ctx, &ExprTree::of(tables, operand)))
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

/// What a comprehension's innermost clause inserts, and into which slot.
struct ClauseNest<'a> {
    construction: &'a CollectionConstruction,
    collection: VarId,
    key: Option<CheckedNodeId>,
    value: CheckedNodeId,
}

/// How the check builds comprehension `node`'s collection.
fn collection_construction(node: &CheckedExpr) -> Option<&CollectionConstruction> {
    match node.op.callee()?.construction.as_deref()? {
        CheckedConstruction::Collection(construction) => Some(construction),
        CheckedConstruction::Initializer(_) => None,
    }
}
