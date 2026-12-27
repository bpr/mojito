//! Comprehensions, as upstream's `emitComprehension` builds them: the
//! empty collection's construction into a slot, the clauses nested in
//! source order around the element's insertion, and the collection moved
//! out of its slot.
//!
//! A `for` clause is a `for` loop whose body is the rest of the clauses,
//! as upstream's `emitComprehensionsAnd` emits each clause through
//! `emitForStmt`, so it is built from the loop's own steps
//! ([`crate::iteration`]); a filter is an `hlcf.if` around them.

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedComprehensionBinding, CheckedComprehensionClause, CheckedComprehensionUnpack,
    CheckedConstruction, CheckedExpr, CollectionConstruction, IterationMode, IterationProtocol,
};
use mojito_common::slot::VarId;
use mojito_dialect::hlcf::ops::{ContinueOp, IfOp, LoopOp, YieldOp, loop_label_name, set_label};
use mojito_dialect::place::Place;
use mojito_hir::hir::HirExpr;
use mojito_types::origin::{Mutability, OwnerId};
use mojito_types::types::Ty;

use crate::calls::CallTarget;
use crate::emitter::{EmitError, Emitter};
use crate::stmts::terminator_op;

impl Emitter<'_> {
    /// Comprehension `node` over `clauses`, which `expression` evaluates:
    /// its collection built empty by the initializer the check selected
    /// and bound to a hidden slot, each element inserted by `append`,
    /// `add`, or `__setitem__` from inside the clauses, and the
    /// collection moved out.
    pub fn comprehension(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        clauses: &[CheckedComprehensionClause],
    ) -> Result<Value, EmitError> {
        let Some(CheckedConstruction::Collection(construction)) = node
            .op
            .callee()
            .and_then(|callee| callee.construction.as_deref())
        else {
            return self.refuse("comprehension.unplanned");
        };
        let collection = self.empty_collection(ctx, node, construction)?;
        self.comprehension_clauses(
            ctx,
            &Collection {
                slot: collection,
                construction,
            },
            (clauses, &node.comprehension_bindings),
            &expression.children,
        )?;
        self.move_out_of(
            ctx,
            (collection, self.imported(ctx, &construction.target)?),
            Some((&node.location(), Some(collection))),
        )
    }

    /// The slot holding the empty collection `construction` builds for
    /// comprehension `node`: its initializer's call, stored in a hidden
    /// slot. An initializer declaring a parameter, which the call would
    /// leave to its default, is refused.
    fn empty_collection(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        construction: &CollectionConstruction,
    ) -> Result<VarId, EmitError> {
        let CollectionConstruction {
            target,
            constructor,
            ..
        } = construction;
        let Some((_, arguments)) = target.kind().as_non_simd_struct() else {
            return self.refuse("comprehension.unplanned");
        };
        if self
            .declarations
            .function(constructor)
            .is_some_and(|declaration| !declaration.param_names.is_empty())
        {
            return self.refuse("call.omitted");
        }
        let callee = self.callee_symbol(ctx, constructor, arguments)?;
        let dest = self.fresh(&node.location(), None);
        let empty = self.call_op(
            ctx,
            CallTarget::function(callee),
            Vec::new(),
            (dest, self.imported(ctx, target)?),
            (None, None),
        )?;
        let slot = self.synthetic_slot(ctx, self.imported(ctx, target)?)?;
        self.store_binding(ctx, slot, empty, self.imported(ctx, target)?)?;
        Ok(slot)
    }

    /// Clauses `clauses` nested in source order around the insertion into
    /// `collection`. `bindings` holds the binder of each `for` clause left,
    /// and `operands` the operands left, in evaluation order: a `for`
    /// clause's iterable, its target's place leaves, and the binder its
    /// target destructures, or a filter's condition; then the element's key
    /// and value.
    fn comprehension_clauses(
        &mut self,
        ctx: &mut Context,
        collection: &Collection<'_>,
        (clauses, bindings): (
            &[CheckedComprehensionClause],
            &[CheckedComprehensionBinding],
        ),
        operands: &[HirExpr],
    ) -> Result<(), EmitError> {
        let Some((clause, clauses)) = clauses.split_first() else {
            return self.insert_element(ctx, collection, operands);
        };
        let Some((operand, operands)) = operands.split_first() else {
            return self.refuse("comprehension.operand");
        };
        match clause {
            CheckedComprehensionClause::If(_) => {
                let cond = self.condition(ctx, operand)?;
                let op = IfOp::new(ctx, cond, Vec::new(), 0).get_operation();
                self.in_region(ctx, (op, 0), |this, ctx| {
                    this.comprehension_clauses(ctx, collection, (clauses, bindings), operands)?;
                    this.flush_anchors(ctx)?;
                    let yielded = terminator_op::<YieldOp>(ctx);
                    this.terminate(ctx, yielded);
                    Ok::<_, EmitError>(())
                })?;
                self.terminated_region::<YieldOp>(ctx, (op, 1));
                self.define(ctx, op, &[]);
                Ok(())
            }
            CheckedComprehensionClause::For {
                var,
                unpack,
                protocol,
                ..
            } => {
                let (Some(protocol), Some((binding, bindings))) =
                    (protocol.as_deref(), bindings.split_first())
                else {
                    return self.refuse("comprehension.unplanned");
                };
                let places = unpack
                    .as_ref()
                    .map_or(0, |unpack| unpack.target.expressions().len() + 1);
                let Some((unpacked, operands)) = operands.split_at_checked(places) else {
                    return self.refuse("comprehension.operand");
                };
                let unpack = unpack.as_ref().zip(unpacked.split_last());
                self.for_clause(
                    ctx,
                    (operand, protocol),
                    (var, binding, unpack),
                    |this, ctx| {
                        this.comprehension_clauses(ctx, collection, (clauses, bindings), operands)
                    },
                )
            }
        }
    }

    /// The loop of `for` clause `var in iterable`, iterated by `protocol`,
    /// `body` its body past the binding of each element: the iterable
    /// borrowed or owned in a slot of its own and its iterator made of it
    /// before the loop, then each round's raising `__next__`, whose handler
    /// leaves the loop, and `binding` bound to the result, which `unpack`
    /// distributes to a destructuring target's leaves. A temporary source
    /// the iterator may refer to is kept live past the loop.
    fn for_clause(
        &mut self,
        ctx: &mut Context,
        (iterable, protocol): (&HirExpr, &IterationProtocol),
        (var, binding, unpack): (&str, &CheckedComprehensionBinding, Option<ClauseUnpack<'_>>),
        body: impl FnOnce(&mut Self, &mut Context) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        let source = self.intern_slot(ctx, &format!("$compiter{}", self.vars.len()))?;
        if let Some(origin) = &protocol.borrowed_origin {
            let origin = self.imported_origin(ctx, origin)?;
            self.borrow_iteration_source(ctx, (source, iterable), origin, false)?;
        } else {
            let Some(ty) = self
                .tables
                .expression(self.tables.held(iterable.node))
                .and_then(|iterable| iterable.ty.clone())
            else {
                return self.refuse("expr.untyped");
            };
            let value = self.value(ctx, iterable)?;
            let ty = self.imported(ctx, &ty)?;
            self.store_binding(ctx, source, value, ty)?;
            self.slot_tys.insert(source, ty);
        }
        let iterator = self.intern_slot(ctx, &format!("$compiterobj{}", self.vars.len()))?;
        self.get_iter(ctx, (source, iterator), protocol)?;
        let dest = self.bind_clause_slot(binding.owner)?;
        let declared = unpack
            .iter()
            .flat_map(|(unpack, _)| unpack.target.declared_bindings())
            .filter_map(|(_, owner)| owner)
            .map(|owner| self.bind_clause_slot(owner))
            .collect::<Result<Vec<_>, _>>()?;
        let label = self.loop_label();
        let name = loop_label_name(label);
        let op = LoopOp::new(ctx, Vec::new(), Vec::new(), Some(name.clone())).get_operation();
        self.in_region(ctx, (op, 0), |this, ctx| {
            let plan = &binding.plan;
            let raw = this.intern_slot(ctx, &format!("$compyield{var}${}", binding.owner.0))?;
            let yielded = this.imported(ctx, &plan.yielded_ty)?;
            let exhaustion = this.imported(ctx, &protocol.exhaustion)?;
            this.next_or_break(
                ctx,
                (iterator, raw, yielded),
                (&protocol.next, exhaustion),
                label,
            )?;
            this.bind_iteration(ctx, plan, (raw, dest, iterator), binding.owner)?;
            if let Some((unpack, (value, places))) = unpack {
                let plan = (&unpack.target, unpack.elements.as_slice());
                this.destructure(ctx, plan, (places, value), &declared)?;
            }
            body(this, ctx)?;
            this.flush_anchors(ctx)?;
            let again = terminator_op::<ContinueOp>(ctx);
            set_label(ctx, again, Some(name));
            this.terminate(ctx, again);
            Ok::<_, EmitError>(())
        })?;
        self.define(ctx, op, &[]);
        if protocol.borrowed_origin.is_none()
            && protocol.source_retained
            && protocol.mode == IterationMode::Borrowed
        {
            self.keep_alive(ctx, source)?;
        }
        Ok(())
    }

    /// The slot HIR declared for `owner`, a binding of a `for` clause's
    /// target, which its reads name from here on.
    fn bind_clause_slot(&mut self, owner: OwnerId) -> Result<VarId, EmitError> {
        let Some(slot) = self.cfg.bindings.get(&owner).copied() else {
            return self.refuse("comprehension.binding");
        };
        self.owner_slots.insert(owner, slot);
        Ok(slot)
    }

    /// The insertion of the element `operands` evaluate, a value or a key
    /// then its value, into `collection`: the insertion method's call on
    /// the slot's mutable reference, located at the value.
    fn insert_element(
        &mut self,
        ctx: &mut Context,
        collection: &Collection<'_>,
        operands: &[HirExpr],
    ) -> Result<(), EmitError> {
        let Some(location) = operands
            .last()
            .and_then(|value| self.tables.expression(self.tables.held(value.node)))
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let element = operands
            .iter()
            .map(|operand| self.value(ctx, operand))
            .collect::<Result<Vec<_>, _>>()?;
        let CollectionConstruction { target, insert, .. } = collection.construction;
        let place = Place::root(collection.slot, Some(self.imported(ctx, target)?));
        let handle_ty = self.place_handle_ty(ctx, &place, Mutability::Mutable)?;
        let receiver =
            self.place_reference(ctx, &place, handle_ty, (&location, collection.slot))?;
        let callee = self.callee_symbol(ctx, insert, &[])?;
        let dest = self.fresh(&location, None);
        self.call_op(
            ctx,
            CallTarget::function(callee),
            std::iter::once(receiver).chain(element).collect(),
            (dest, self.imported(ctx, &Ty::none())?),
            (None, None),
        )?;
        Ok(())
    }
}

/// The collection a comprehension builds, in the hidden slot holding it.
struct Collection<'c> {
    slot: VarId,
    construction: &'c CollectionConstruction,
}

/// A `for` clause's destructuring target, with the binder it destructures
/// and its place leaves.
type ClauseUnpack<'c> = (&'c CheckedComprehensionUnpack, (&'c HirExpr, &'c [HirExpr]));
