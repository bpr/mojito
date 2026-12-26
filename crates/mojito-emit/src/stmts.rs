//! Statements and structured control flow, the counterpart of upstream's
//! `ParserStmts.cpp`: each HIR instruction its op, each region its block,
//! and each terminator its op. A `ref` declaration over a place stores the
//! place's reference in its slot and establishes its loan, a store into
//! a place writes it after its steps, and answers what it wrote through,
//! which a walrus yields ([`Stored`]), and a `for` loop's
//! iteration protocol is built as upstream's `emitForStmt` builds it
//! ([`crate::iteration`]).
//!
//! An instruction's ops take the location of the expression it tests or
//! evaluates, else its statement's, and a raise's store the location of the
//! construct it leaves. A region op's regions are built in source order (an
//! `if`'s arm, each `elif`'s test and arm, then its `else`; a `try`'s body,
//! handlers, `else`, and `finally`), which numbers their values, and placed by
//! the op's region order; what the argument fill makes in them is numbered in
//! the finished body's order instead, so a `try`'s re-raising handler, built
//! after its `finally`, comes ahead of the `else` and the `finally`
//! ([`Emitter::begin_fill`]). A frame's exits inside a `try` part stay as they
//! are. The argument anchors an instruction's calls make are kept alive at its
//! end, before its store, after its condition, and after a terminator's
//! operand.

use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_ast::ast::InfixOp;
use mojito_checked::checked::{
    AddressOp, CheckedExpr, CheckedOp, CheckedRaiseRoute, CheckedStmt, CheckedStmtId,
    CheckedStmtOp, ComptimeIteration, ComptimeSequence, ConversionMaterialization, ImplicitOp,
    InteriorInvalidation, MaterializedTemporary,
};
use mojito_checked::closure_uses::LoopIndex;
use mojito_common::slot::VarId;
use mojito_common::token::{DUMMY_SPAN, SourceSpan};
use mojito_dialect::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeForSequence,
    ComptimeIfOp, ComptimeYieldOp, ContinueOp, IfElifCondYieldOp, IfOp, LoopOp, MatchCompleteOp,
    MatchNextOp, MatchOp, ReturnOp, UnreachableOp, YieldOp, label as hlcf_label, loop_label_name,
    new_op, set_label,
};
use mojito_dialect::kgen::comptime::{ParamAssertOp, import_assertion};
use mojito_dialect::kgen::constant::import_const;
use mojito_dialect::kgen::param::{ParamDeclAttr, import_param};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lifecycle_rules::use_constructor_member;
use mojito_dialect::lit::ops::{
    ELSE_REGION, ErrorReturnOp, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp,
    TryRaiseOp, TryYieldOp, try_label_name,
};
use mojito_dialect::lit::ownership::OwnershipUseOp;
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefStoreOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::loan::{InteriorsInvalidateOp, InvalidateAttr};
use mojito_dialect::mojito::slot::{PayloadUseMode, VarDeclareOp, VarStoreAttr, VarUseAttr};
use mojito_dialect::mojito::{PayloadErrorSlot, TryErrorSlotsAttr};
use mojito_dialect::place::{LoopLabel, Place, PlaceLoan, TryLabel, UseMode};
use mojito_dialect::types::import_type;
use mojito_dialect::value::Const;
use mojito_dialect::variadic_list::element_lit_ref_type;
use mojito_hir::hir::{DISCARD_SLOT, HirExcept, HirExpr, HirInstr, HirRegion, Terminator};
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::origin::{Mutability, OwnerId};
use mojito_types::param_expr::ParamExpr;
use mojito_types::types::{Ty, TyKind, default_literal};

use crate::emitter::{EmitError, Emitter, TryTarget};
use crate::exprs::Uses;
use crate::origin_loans::{interior_path, reference_binding_loans};
use crate::stores::element_store;
use crate::walruses::Stored;

impl Emitter<'_> {
    /// The ops of `region`'s block into the block being built: each
    /// instruction, then its terminator, a region without one ending in
    /// `lit.try.yield`.
    pub fn region(&mut self, ctx: &mut Context, region: &HirRegion) -> Result<(), EmitError> {
        let block = &self.cfg.g[region.block];
        for (instruction, statement) in block.instrs.iter().zip(&block.statements) {
            self.instruction(ctx, instruction, *statement)?;
        }
        let terminator = match &block.term {
            Some(terminator) => self.terminator(ctx, terminator)?,
            None => self.try_yield(ctx)?,
        };
        self.terminate(ctx, terminator);
        Ok(())
    }

    /// The `lit.ownership.use` of each argument anchor pending, in the order
    /// they were made, ending their temporaries' lifetime here, once the
    /// consuming call has returned.
    pub fn flush_anchors(&mut self, ctx: &mut Context) -> Result<(), EmitError> {
        for var in std::mem::take(&mut self.pending_anchors) {
            self.keep_alive(ctx, var)?;
        }
        Ok(())
    }

    /// `lit.ownership.use` of slot `var`, keeping it live here.
    pub fn keep_alive(&mut self, ctx: &mut Context, var: VarId) -> Result<(), EmitError> {
        let slot = self.slot(var)?;
        let op = OwnershipUseOp::new(ctx, slot).get_operation();
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// Use `place` where it lies: a whole slot kept live here, a part of one
    /// referenced and the reference left unread.
    pub fn use_place(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        location: &SourceSpan,
    ) -> Result<(), EmitError> {
        if place.proj.is_empty() && place.through.is_none() {
            return self.keep_alive(ctx, place.root);
        }
        let handle =
            element_lit_ref_type(&self.place_ty(ctx, place)?.unwrap_or_else(Ty::none), false);
        self.place_reference(ctx, place, &handle, (location, place.root))
            .map(drop)
    }

    /// The `mojito.interiors_invalidate` of each of `invalidations`, at
    /// `site`: each base's owner mapped to its slot, else to `fallback`, which
    /// the owner then names; a base no slot holds has no live generation here,
    /// and is skipped.
    pub fn invalidate(
        &mut self,
        ctx: &mut Context,
        invalidations: &[InteriorInvalidation],
        site: &SourceSpan,
        fallback: Option<VarId>,
    ) -> Result<(), EmitError> {
        for invalidation in invalidations {
            let Some(root) = self
                .owner_slots
                .get(&invalidation.base.root)
                .copied()
                .or(fallback)
            else {
                continue;
            };
            self.owner_slots
                .entry(invalidation.base.root)
                .or_insert(root);
            let except = invalidation
                .except
                .and_then(|owner| self.owner_slots.get(&owner).copied())
                .map(|slot| self.slot(slot))
                .transpose()?;
            let attr = InvalidateAttr {
                path: self.payload_path(ctx, &invalidation.base.path)?,
                include_base_generation: invalidation.include_base_generation,
            };
            let marker = self.fresh(site, Some(root));
            let ty = import_type(ctx, &Ty::none()).map_err(|error| self.failed(&error))?;
            let root = self.slot(root)?;
            let op = InteriorsInvalidateOp::new(ctx, root, except, attr, ty).get_operation();
            self.define(ctx, op, &[marker]);
        }
        Ok(())
    }

    /// The value of type `ty` moved out of `slot`, a consuming load naming the
    /// type's `__moveinit__`: defined at `located`'s span with its origin,
    /// else unspanned.
    pub fn move_out_of(
        &mut self,
        ctx: &mut Context,
        (slot, ty): (VarId, &Ty),
        located: Option<(&SourceSpan, Option<VarId>)>,
    ) -> Result<Value, EmitError> {
        let constructor = use_constructor_member(UseMode::Move)
            .and_then(|member| self.declarations.struct_member(ty, member));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Move),
            constructor: optional_name(constructor),
        });
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = LoadConsumeOp::new(ctx, self.slot(slot)?, access, handle).get_operation();
        if let Some((span, origin)) = located {
            let moved = self.fresh(span, origin);
            self.define(ctx, op, &[moved]);
        } else {
            let reg = self.fresh(&SourceSpan::new(None, DUMMY_SPAN), None).0;
            self.define_unspanned(ctx, op, &[reg]);
        }
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok(value)
    }

    /// The exit raising `value` from where the walk stands: `value` stored
    /// into the error slot of the handler `raised`, its type before
    /// conversion, routes it to, or else the frame's, typing an untyped slot;
    /// then `lit.try.raise` to that handler, or else `lit.error_return`.
    pub fn raise_exit(
        &mut self,
        ctx: &mut Context,
        value: Value,
        raised: Option<&Ty>,
    ) -> Result<Ptr<Operation>, EmitError> {
        let (exit, slot) = match &self.raise_target {
            Some(target) => {
                let Some((handler, slot)) = target.handler(raised) else {
                    return self.refuse("term.raise_unrouted");
                };
                let op = TryRaiseOp::new(ctx, target.label, handler, Vec::new()).get_operation();
                (op, Some(slot))
            }
            None => (terminator_op::<ErrorReturnOp>(ctx), self.error_slot),
        };
        let Some(slot) = slot else {
            return Ok(exit);
        };
        let ty = match self.slot_tys.get(&slot) {
            Some(ty) => Some(ty.clone()),
            None => self.value_tys.get(&value).cloned().inspect(|ty| {
                self.slot_tys.insert(slot, ty.clone());
            }),
        };
        if let Some(span) = self.value_spans.get(&value).cloned() {
            self.first_stores.entry(slot).or_insert(span);
        }
        let binding_ty = ty
            .map(|ty| import_type(ctx, &ty).map(OptionalType::Some))
            .transpose()
            .map_err(|error| self.failed(&error))?
            .unwrap_or(OptionalType::Absent);
        let access = Access::Store(VarStoreAttr {
            binding_ty,
            in_place: false,
        });
        let reference = self.slot(slot)?;
        let op = RefStoreOp::new(ctx, value, reference, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(exit)
    }

    /// The store of `value` into the place `target` designates, one that is no
    /// subscript: the value's ops, taken as a call operand
    /// ([`Emitter::call_result_operand`]) and a literal materialized at the
    /// place's type; the interior invalidations of the target's evaluation;
    /// then a `lit.ref.store` into the place after its steps. A subscript
    /// stores through its accessor ([`Self::subscript_store`]), an
    /// uninitialized address through its pointer
    /// ([`Self::store_uninitialized`]), and a reflected `field_ref` into the
    /// field it names ([`Self::reflected_place`]). A store into a pointer's
    /// `_mlir_value` stores the whole pointer, the value converted to its
    /// type. A store into a pointer's pointee is refused. The answer is what
    /// the store wrote through, which a walrus yields.
    pub fn store_place(
        &mut self,
        ctx: &mut Context,
        target: &HirExpr,
        value: &HirExpr,
    ) -> Result<Stored, EmitError> {
        let (designated, borrow) = self.used(target, "store")?;
        let Some(core) = self.tables.expression(designated.node) else {
            return self.refuse("expr.unchecked");
        };
        let element = element_store(core);
        if core.op.subscript_lvalue().is_some() && element.is_none() {
            return self.subscript_store(ctx, (designated, core), value);
        }
        if element.is_none()
            && (core
                .op
                .callee()
                .is_some_and(|callee| callee.contract.is_some())
                || matches!(core.op, CheckedOp::MultiIndex { .. }))
        {
            return self.refuse("store.setter");
        }
        if let CheckedOp::Address {
            op: AddressOp::UninitLvalue { element },
            ..
        } = &core.op
        {
            self.store_uninitialized(ctx, (designated, core), element, value)?;
            return Ok(Stored::NoPlace);
        }
        let pointer = match &core.op {
            CheckedOp::Member { field, .. } if field == MLIR_VALUE_FIELD => designated
                .children
                .first()
                .filter(|object| self.pointer_valued(object)),
            _ => None,
        };
        let Some(stored) = self.tables.expression(self.tables.held(value.node)) else {
            return self.refuse("expr.unchecked");
        };
        let location = stored.location();
        let src = self.value(ctx, value)?;
        let mut src = self.call_result_operand(ctx, value, src)?;
        if let Some(ty) = &core.ty {
            src = self.materialize_at(ctx, src, ty, &location)?;
        }
        self.flush_anchors(ctx)?;
        let evaluated = self
            .read_reference(designated)
            .and_then(|(_, call)| self.tables.expression(call.node))
            .unwrap_or(core);
        let invalidations = evaluated.effects.invalidations.clone();
        self.invalidate(ctx, &invalidations, &evaluated.location(), None)?;
        if let Some(object) = pointer {
            let place = self.lvalue(ctx, object)?;
            let Some(node) = self.tables.expression(self.handled(object).node) else {
                return self.refuse("expr.unchecked");
            };
            let ty = node.ty.clone().unwrap_or_else(Ty::none);
            let retyped = self.fresh(&node.location(), None);
            let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
            let op = mojito_dialect::import::pointer_conversion(ctx, src, handle);
            self.define(ctx, op, &[retyped]);
            let src = op.deref(ctx).get_result(0);
            self.value_tys.insert(src, ty);
            self.store_at(ctx, &place, src)?;
            return Ok(Stored::Place(place));
        }
        let place = match element {
            Some(plan) => {
                self.element_place(ctx, (designated, core), plan, borrow == Some(true))?
            }
            None => match self.read_reference(designated).map(|(_, call)| call) {
                Some(call)
                    if let Some(node) = self.tables.expression(call.node)
                        && let CheckedOp::FieldRef { step, .. } = &node.op =>
                {
                    self.reflected_place(ctx, (call, node), step)?
                }
                _ => self.lvalue(ctx, target)?,
            },
        };
        self.store_into(ctx, &place, src)?;
        Ok(Stored::Place(place))
    }

    /// Store `src` into `place`, after the steps to it; one below a pointer
    /// local's pointee is refused.
    pub fn store_into(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        src: Value,
    ) -> Result<(), EmitError> {
        if !place.is_whole_root() && self.slot_tys.get(&place.root).is_some_and(Ty::is_pointer) {
            return self.refuse("store.pointee");
        }
        self.store_at(ctx, place, src)
    }

    /// Store `src` into `place`, after the steps to it.
    pub fn store_at(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        src: Value,
    ) -> Result<(), EmitError> {
        let (reference, attr, steps) = self.place_operand(ctx, place)?;
        let op = RefStoreOp::new(ctx, src, reference, Some(Access::Place(attr))).get_operation();
        self.define_after_steps(ctx, steps, op, &[]);
        Ok(())
    }

    /// The exit returning `value`: an initializer's `return value` stores the
    /// value into its `out self` and returns nothing else, and an exit
    /// returning nothing else returns the named result's value, forwarded out
    /// of its slot. Neither op has a location. The end of a body whose
    /// result is a value is `hlcf.unreachable`: the checker has held every
    /// path to an exit before it.
    fn exit(
        &mut self,
        ctx: &mut Context,
        value: Option<Value>,
    ) -> Result<Ptr<Operation>, EmitError> {
        let mut value = value;
        if let (Some(stored), Some(receiver)) = (value, self.receiver_result) {
            let slot = self.slot(receiver)?;
            let access = Access::Store(VarStoreAttr {
                binding_ty: OptionalType::Absent,
                in_place: false,
            });
            let op = RefStoreOp::new(ctx, stored, slot, Some(access)).get_operation();
            self.define_unlocated(ctx, op);
            value = None;
        }
        if value.is_none()
            && let Some((result, ty)) = self.returned_result.clone()
        {
            value = Some(self.forward(ctx, result, &ty)?);
        }
        if value.is_none() && self.returns_value {
            return Ok(terminator_op::<UnreachableOp>(ctx));
        }
        Ok(ReturnOp::new(ctx, value).get_operation())
    }

    /// A block's `lit.try.yield`, or, in a frame returning its named result,
    /// an exit.
    fn try_yield(&mut self, ctx: &mut Context) -> Result<Ptr<Operation>, EmitError> {
        if self.returned_result.is_some() && self.try_depth == 0 {
            return self.exit(ctx, None);
        }
        Ok(terminator_op::<TryYieldOp>(ctx))
    }

    /// The value of slot `var`, typed `ty`, forwarded out of it: a
    /// `lit.load.consume` running no move initializer, its value numbered
    /// after the body's.
    fn forward(&mut self, ctx: &mut Context, var: VarId, ty: &Ty) -> Result<Value, EmitError> {
        let slot = self.slot(var)?;
        let ty = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Forward),
            constructor: optional_name(None),
        });
        let op = LoadConsumeOp::new(ctx, slot, access, ty).get_operation();
        self.define_unlocated(ctx, op);
        Ok(op.deref(ctx).get_result(0))
    }

    /// The error slot of handler `index` of `try` `label`, declared here:
    /// `binding`, the `except`'s own, else a fresh `$try_error<N>`.
    pub fn try_error_slot(
        &mut self,
        ctx: &mut Context,
        label: TryLabel,
        binding: Option<VarId>,
        index: usize,
    ) -> Result<VarId, EmitError> {
        let slot = match binding {
            Some(slot) => slot,
            None if index == 0 => self.intern_slot(ctx, &format!("$try_error{}", label.0))?,
            None => self.intern_slot(ctx, &format!("$try_error{}_{index}", label.0))?,
        };
        let op = VarDeclareOp::new(ctx, self.slot(slot)?).get_operation();
        self.define(ctx, op, &[]);
        Ok(slot)
    }

    /// Region `region` as a block holding the terminator `T` alone, as a
    /// `lit.try` without an `else` or a `finally` has it.
    pub fn terminated_region<T: Op>(&mut self, ctx: &mut Context, region: (Ptr<Operation>, usize)) {
        self.in_region(ctx, region, |this, ctx| {
            let terminator = terminator_op::<T>(ctx);
            this.terminate(ctx, terminator);
        });
    }

    /// A compile-time test's value, as its op's `i1` attribute takes it
    /// ([`crate::binders::EnclosingBinders::comptime_test_value`]).
    pub fn comptime_test(&self, value: Option<&ParamExpr>) -> Result<Const, EmitError> {
        match value.and_then(|value| self.binders.comptime_test_value(value)) {
            Some(value) => Ok(value),
            None => self.refuse("comptime.unrecorded"),
        }
    }

    /// The ops of `instruction`, of checked statement `statement`, at its
    /// location.
    fn instruction(
        &mut self,
        ctx: &mut Context,
        instruction: &HirInstr,
        statement: Option<CheckedStmtId>,
    ) -> Result<(), EmitError> {
        let location = self.instruction_location(instruction).or_else(|| {
            statement
                .and_then(|statement| self.tables.statement(statement))
                .map(CheckedStmt::location)
        });
        let anchors = std::mem::take(&mut self.pending_anchors);
        let built = self.at(location, |this| {
            this.with_write_backs(ctx, |this, ctx| this.dispatch(ctx, instruction))?;
            this.flush_anchors(ctx)
        });
        self.pending_anchors = anchors;
        self.walrus_destinations.clear();
        built
    }

    /// The location of the expression `instruction` evaluates or tests,
    /// which its ops take before its statement's.
    fn instruction_location(&self, instruction: &HirInstr) -> Option<SourceSpan> {
        let (HirInstr::Bind { expr, .. }
        | HirInstr::BorrowIter { expr, .. }
        | HirInstr::Eval(expr)
        | HirInstr::Discard(expr)
        | HirInstr::If { cond: expr, .. }
        | HirInstr::ComptimeFor { iter: expr, .. }) = instruction
        else {
            return None;
        };
        self.tables
            .expression(self.tables.held(expr.node))
            .map(CheckedExpr::location)
    }

    fn dispatch(&mut self, ctx: &mut Context, instruction: &HirInstr) -> Result<(), EmitError> {
        match instruction {
            HirInstr::Declare { dest, ty, binding } => {
                self.slot_tys.insert(*dest, ty.clone());
                if let Some(binding) = binding {
                    self.owner_slots.insert(*binding, *dest);
                }
                let slot = self.slot(*dest)?;
                let op = VarDeclareOp::new(ctx, slot).get_operation();
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::KeepAlive(var) => self.keep_alive(ctx, *var),
            HirInstr::Stmt(statement) => {
                let Some(node) = self.tables.statement(statement.node) else {
                    return self.refuse("stmt.unchecked");
                };
                match &node.op {
                    CheckedStmtOp::Pass
                    | CheckedStmtOp::Import { .. }
                    | CheckedStmtOp::FromImport { .. } => Ok(()),
                    CheckedStmtOp::RefDecl { .. } => {
                        match (
                            statement.expressions.as_slice(),
                            statement.declared.as_slice(),
                        ) {
                            ([value], &[reference]) => {
                                self.ref_declaration(ctx, node, value, reference)
                            }
                            _ => self.refuse("stmt.RefDecl"),
                        }
                    }
                    CheckedStmtOp::SetPlace { .. } => match statement.expressions.as_slice() {
                        [place, value] => self.store_place(ctx, place, value).map(drop),
                        _ => self.refuse("stmt.SetPlace"),
                    },
                    CheckedStmtOp::Comptime {
                        name,
                        denotes,
                        display,
                        ..
                    } => match statement.expressions.as_slice() {
                        [value] => self.comptime_binding(
                            ctx,
                            (name, node.binding),
                            (denotes.is_some(), display.is_some()),
                            value,
                        ),
                        _ => self.refuse("stmt.Comptime"),
                    },
                    CheckedStmtOp::Def(_) => {
                        self.closure_declaration(ctx, statement.node, node.binding)
                    }
                    CheckedStmtOp::AugAssign { inplace, .. } => {
                        match statement.expressions.as_slice() {
                            [place, value] => {
                                self.augmented_assignment(ctx, place, inplace.as_deref(), value)
                            }
                            _ => self.refuse("stmt.AugAssign"),
                        }
                    }
                    CheckedStmtOp::Destructure {
                        target, elements, ..
                    } => {
                        let declared = &statement.declared;
                        for ((_, binding), slot) in target.declared_bindings().iter().zip(declared)
                        {
                            if let Some(binding) = binding {
                                self.owner_slots.insert(*binding, *slot);
                            }
                        }
                        match statement.expressions.split_last() {
                            Some((value, places)) => {
                                self.destructure(ctx, (target, elements), (places, value), declared)
                            }
                            None => self.refuse("stmt.Destructure"),
                        }
                    }
                    other => self.refuse(&format!("stmt.{}", other.kind_name())),
                }
            }
            HirInstr::If {
                cond,
                then,
                elifs,
                orelse,
            } => {
                let cond = self.condition(ctx, cond)?;
                self.flush_anchors(ctx)?;
                let op = IfOp::new(ctx, cond, Vec::new(), elifs.len()).get_operation();
                self.in_region(ctx, (op, 0), |this, ctx| this.region(ctx, then))?;
                for (index, elif) in elifs.iter().enumerate() {
                    self.in_region(ctx, (op, 2 + 2 * index), |this, ctx| {
                        this.region(ctx, &elif.cond)
                    })?;
                    self.in_region(ctx, (op, 3 + 2 * index), |this, ctx| {
                        this.region(ctx, &elif.then)
                    })?;
                }
                self.in_region(ctx, (op, 1), |this, ctx| this.region(ctx, orelse))?;
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::ComptimeIf {
                values,
                arms,
                orelse,
            } => {
                let conds = values
                    .iter()
                    .map(|value| {
                        let value = self.comptime_test(value.as_ref())?;
                        import_const(ctx, &value).map_err(|error| self.failed(&error))
                    })
                    .collect::<Result<_, _>>()?;
                let op = ComptimeIfOp::new(ctx, Vec::new(), conds).get_operation();
                for (index, arm) in arms.iter().enumerate() {
                    self.in_region(ctx, (op, index), |this, ctx| this.region(ctx, arm))?;
                }
                self.in_region(ctx, (op, arms.len()), |this, ctx| this.region(ctx, orelse))?;
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::ComptimeAssert { value, message } => {
                let value = self.comptime_test(value.as_ref())?;
                let message = message.as_ref().map(assertion_message);
                let (cond, message) = import_assertion(ctx, &value, message.as_ref())
                    .map_err(|error| self.failed(&error))?;
                let op = ParamAssertOp::new(ctx, cond, message, false).get_operation();
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::Loop { label, body } => {
                let label = loop_label_name(LoopLabel(*label));
                let op = LoopOp::new(ctx, Vec::new(), Vec::new(), Some(label)).get_operation();
                self.in_region(ctx, (op, 0), |this, ctx| this.region(ctx, body))?;
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::Match { cases, orelse } => {
                let op = MatchOp::new(ctx, Vec::new(), cases.len()).get_operation();
                for (index, case) in cases.iter().enumerate() {
                    self.in_region(ctx, (op, 1 + index), |this, ctx| this.region(ctx, case))?;
                }
                self.in_region(ctx, (op, 0), |this, ctx| this.region(ctx, orelse))?;
                self.define(ctx, op, &[]);
                Ok(())
            }
            HirInstr::ComptimeFor {
                iteration: Some(iteration),
                binding,
                body,
                orelse,
                ..
            } => self.comptime_for(ctx, iteration, *binding, (body, orelse)),
            HirInstr::ComptimeFor {
                iteration: None, ..
            } => self.refuse("hir.comptime_for_unsequenced"),
            HirInstr::Discard(expression) => self.discard(ctx, expression),
            HirInstr::Eval(expression) => match self.kept_alive(expression) {
                Some(kept) => {
                    let var = self.kept_alive_slot(kept)?;
                    self.keep_alive(ctx, var)
                }
                None => self.eval(ctx, expression),
            },
            HirInstr::Bind {
                dest,
                expr,
                binding_ty,
                binding,
                invalidations,
            } => self.bind(
                ctx,
                (*dest, expr),
                (binding_ty.as_ref(), *binding),
                invalidations,
            ),
            HirInstr::BorrowIter {
                dest,
                expr,
                origin,
                mutable,
            } => self.borrow_iteration_source(ctx, (*dest, expr), origin, *mutable),
            HirInstr::Try {
                body,
                handlers,
                orelse,
                finalbody,
                routes,
                error_ty,
                reraise_conversion,
            } => self.try_region(
                ctx,
                (body, handlers),
                (orelse.as_ref(), finalbody.as_ref()),
                (routes, error_ty.as_ref(), reraise_conversion.as_deref()),
            ),
            HirInstr::GetIter {
                source,
                dest,
                protocol,
            } => self.get_iter(ctx, (*source, *dest), protocol),
            HirInstr::CallNext {
                iter,
                raw,
                call,
                error,
                element_ty,
            } => self.call_next(ctx, (*iter, *raw, element_ty), call, error),
            HirInstr::BindIteration {
                raw,
                dest,
                iter,
                plan,
                binding,
            } => self.bind_iteration(ctx, plan, (*raw, *dest, *iter), *binding),
        }
    }

    /// The op standing for `terminator`, its operands' ops emitted first.
    fn terminator(
        &mut self,
        ctx: &mut Context,
        terminator: &Terminator,
    ) -> Result<Ptr<Operation>, EmitError> {
        Ok(match terminator {
            Terminator::Return(value) => {
                let value = value
                    .as_ref()
                    .map(|value| self.return_value(ctx, value))
                    .transpose()?;
                self.flush_anchors(ctx)?;
                self.exit(ctx, value)?
            }
            // The value is read before the loops' iterators are kept live
            // into the return, so a move of the current element out of
            // one still sees it.
            Terminator::ReturnWithCleanup { value, cleanup } => {
                let value = value
                    .as_ref()
                    .map(|value| self.return_value(ctx, value))
                    .transpose()?;
                self.flush_anchors(ctx)?;
                for var in cleanup {
                    self.keep_alive(ctx, *var)?;
                }
                self.exit(ctx, value)?
            }
            Terminator::ElifCond(cond) => {
                let cond = self.condition(ctx, cond)?;
                self.flush_anchors(ctx)?;
                new_op::<IfElifCondYieldOp>(ctx, Vec::new(), vec![cond], 0).get_operation()
            }
            Terminator::Break(label) | Terminator::Continue(label) => {
                let op = if matches!(terminator, Terminator::Break(_)) {
                    terminator_op::<BreakOp>(ctx)
                } else {
                    terminator_op::<ContinueOp>(ctx)
                };
                set_label(ctx, op, Some(loop_label_name(LoopLabel(*label))));
                op
            }
            Terminator::TryYield => self.try_yield(ctx)?,
            Terminator::Yield => terminator_op::<YieldOp>(ctx),
            Terminator::ComptimeYield => terminator_op::<ComptimeYieldOp>(ctx),
            Terminator::ComptimeBreak => terminator_op::<ComptimeForBreakOp>(ctx),
            Terminator::ComptimeContinue => terminator_op::<ComptimeForContinueOp>(ctx),
            Terminator::MatchNext => terminator_op::<MatchNextOp>(ctx),
            Terminator::MatchComplete => terminator_op::<MatchCompleteOp>(ctx),
            Terminator::Unreachable => terminator_op::<UnreachableOp>(ctx),
            Terminator::Raise(value, raised) => {
                let value = self.value(ctx, value)?;
                self.flush_anchors(ctx)?;
                self.raise_exit(ctx, value, raised.as_ref())?
            }
        })
    }

    /// A `comptime for` over the sequence the check recorded as
    /// `hlcf.comptime.for`, as `LowerSemanticCF` leaves it: its body one
    /// `hlcf.comptime.if` on `has_next`, whose arm is the suite and whose
    /// `else` the stop region, both under the loop's index, and an empty
    /// `else`. The test takes the loop's location.
    fn comptime_for(
        &mut self,
        ctx: &mut Context,
        iteration: &ComptimeIteration,
        binding: Option<OwnerId>,
        (body, orelse): (&HirRegion, &HirRegion),
    ) -> Result<(), EmitError> {
        let source = ComptimeSequence {
            initial: iteration.initial.clone(),
            has_next: iteration.has_next.clone(),
            next_iter: iteration.next_iter.clone(),
            next_value: iteration.next_value.clone(),
        };
        let sequence = (|| {
            Ok(ComptimeForSequence {
                initial: import_param(ctx, &source.initial)?,
                has_next: import_param(ctx, &source.has_next)?,
                get_next_iter: import_param(ctx, &source.next_iter)?,
                param_decl: ParamDeclAttr::new(ctx, &iteration.binder, &source.binder_meta())?,
                next_value: import_param(ctx, &source.next_value)?,
            })
        })()
        .map_err(|error| self.failed(&error))?;
        let test = import_const(ctx, &Const::Param(source.has_next))
            .map_err(|error| self.failed(&error))?;
        let op = ComptimeForOp::new(ctx, Vec::new(), Vec::new(), sequence).get_operation();
        let index = LoopIndex::of(iteration, binding);
        self.in_region(ctx, (op, 0), |this, ctx| {
            let test = ComptimeIfOp::new(ctx, Vec::new(), vec![test]).get_operation();
            let outer = this.binders.clone();
            this.binders = outer.with_loops(std::slice::from_ref(&index));
            let arms = this
                .in_region(ctx, (test, 0), |this, ctx| this.region(ctx, body))
                .and_then(|()| {
                    this.in_region(ctx, (test, 1), |this, ctx| this.region(ctx, orelse))
                });
            this.binders = outer;
            arms?;
            this.define(ctx, test, &[]);
            let unreachable = terminator_op::<UnreachableOp>(ctx);
            this.terminate(ctx, unreachable);
            Ok(())
        })?;
        self.terminated_region::<UnreachableOp>(ctx, (op, 1));
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// The `comptime` binding of `name`, checked binding `binding`, to
    /// `value`: one the check bound to an application, and one of a
    /// compile-time-only value with no binding, have no run-time form, nor has
    /// a display, whose value is kept for the crossings that build it
    /// ([`Self::crossing_operand`]), or another name of one. A value binding
    /// stores its value into the slot the statement declares, as an ordinary
    /// binding at run time. A lifted function binds each as a value.
    fn comptime_binding(
        &mut self,
        ctx: &mut Context,
        (name, binding): (&str, Option<OwnerId>),
        (denotes, display): (bool, bool),
        value: &HirExpr,
    ) -> Result<(), EmitError> {
        let lifted = self.binders.lifted;
        if display && !lifted {
            if let Some(owner) = binding {
                self.display_values.insert(owner, value.clone());
            }
            return Ok(());
        }
        let Some(node) = self.tables.expression(self.tables.held(value.node)) else {
            return self.refuse("expr.unchecked");
        };
        if matches!(node.op, CheckedOp::Identifier(..))
            && binding.is_some_and(|owner| self.thunks.display(owner).is_some())
        {
            return Ok(());
        }
        let compile_time_only = node
            .ty
            .as_ref()
            .is_none_or(|ty| matches!(ty.kind(), TyKind::KgenDeferred | TyKind::ParamList(_)));
        if (binding.is_none() && compile_time_only) || (denotes && binding.is_some() && !lifted) {
            return Ok(());
        }
        let source = match self.display_read(ctx, value)? {
            Some(source) => source,
            None => self.value(ctx, value)?,
        };
        self.bind_comptime(ctx, (name, binding), value, source)
    }

    /// Bind `source`, the value of `value`, to the slot of the `comptime`
    /// binding `binding` of `name`: a materialized literal at its
    /// materialization's type, a converted initializer at its conversion's.
    /// In a lifted function a binding is a parameter-domain value, which
    /// lives in compile-time memory a borrow of it may outlast.
    pub fn bind_comptime(
        &mut self,
        ctx: &mut Context,
        (name, binding): (&str, Option<OwnerId>),
        value: &HirExpr,
        source: Value,
    ) -> Result<(), EmitError> {
        let lifted = self.binders.lifted;
        let Some(node) = self.tables.expression(self.tables.held(value.node)) else {
            return self.refuse("expr.unchecked");
        };
        let slot = match binding {
            Some(binding) => self.declare_binding_slot(ctx, binding, name)?,
            None => self.intern_slot(ctx, name)?,
        };
        let literal = |ty: &Ty| default_literal(ty) != *ty;
        let materialized = match &node.op {
            CheckedOp::Implicit {
                op: ImplicitOp::Materialize { target, .. },
                ..
            } => Some(target.clone()),
            _ => None,
        };
        let source_ty = self.value_tys.get(&source).cloned();
        let converted = source_ty.clone().filter(|register| {
            self.converts(value) || (node.ty.as_ref().is_some_and(literal) && !literal(register))
        });
        let ty = materialized
            .or(converted)
            .or_else(|| node.ty.clone())
            .or(source_ty);
        let location = node.location();
        let source = match &ty {
            Some(target) => self.materialize_at(ctx, source, target, &location)?,
            None => source,
        };
        if lifted && let Some(ty) = &ty {
            return self.comptime_memory(ctx, &location, slot, (source, ty), Mutability::Immutable);
        }
        let binding_ty = match &ty {
            Some(ty) => {
                self.slot_tys.insert(slot, ty.clone());
                OptionalType::Some(import_type(ctx, ty).map_err(|error| self.failed(&error))?)
            }
            None => OptionalType::Absent,
        };
        let access = Access::Store(VarStoreAttr {
            binding_ty,
            in_place: false,
        });
        let reference = self.slot(slot)?;
        let op = RefStoreOp::new(ctx, source, reference, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// The `_mojito_keep_alive(name)` call the check's `with` desugar
    /// anchors a manager's liveness with, as its argument's checked
    /// binding and its spelling in this frame: the name of the slot HIR
    /// resolved it to, else its own.
    fn kept_alive(&self, expression: &HirExpr) -> Option<(Option<OwnerId>, String)> {
        let node = self.tables.expression(self.tables.held(expression.node))?;
        let CheckedOp::Call { name, args, .. } = &node.op else {
            return None;
        };
        let [argument] = args.as_slice() else {
            return None;
        };
        let argument = self.tables.expression(*argument)?;
        let CheckedOp::Identifier(local, _) = &argument.op else {
            return None;
        };
        if name != "_mojito_keep_alive" {
            return None;
        }
        let local = self
            .cfg
            .slots
            .get(&argument.id)
            .and_then(|slot| self.vars.get(*slot as usize))
            .unwrap_or(local);
        Some((argument.binding, local.clone()))
    }

    /// The slot a keep-alive of `(binding, name)` keeps live: its binding's
    /// slot, else the slot of its spelling no other binding holds, which it
    /// binds.
    fn kept_alive_slot(
        &mut self,
        (binding, name): (Option<OwnerId>, String),
    ) -> Result<VarId, EmitError> {
        if let Some(slot) = binding.and_then(|binding| self.owner_slots.get(&binding)) {
            return Ok(*slot);
        }
        let Some(slot) = self.vars.iter().position(|var| *var == name) else {
            return self.refuse("hir.keep_alive_call");
        };
        let slot = slot as VarId;
        if let Some(binding) = binding {
            if self
                .owner_slots
                .iter()
                .any(|(owner, bound)| *owner != binding && *bound == slot)
            {
                return self.refuse("hir.keep_alive_call");
            }
            self.owner_slots.insert(binding, slot);
        }
        Ok(slot)
    }

    /// The `ref` declaration of checked statement `node`, binding slot
    /// `reference` to the place `value` designates: the interior invalidations
    /// of the value's evaluation, or the ops reaching a place below a call's
    /// reference result ([`Emitter::lvalue`]); the `mojito.ref_make` of the
    /// place, typed as the declaration's reference, else as a reference to the
    /// place lending the capability the value is borrowed with; its store into
    /// the slot; and the setup loan on the whole place the binding holds,
    /// which a copy of it carries. A bare reference result binds the call's
    /// handle itself ([`Emitter::reference_binding`]), and a temporary the
    /// check materialized binds its owner's slot
    /// ([`Self::materialized_binding`]). A name that is itself a `ref` binding
    /// holding a run-time handle (a `for ref` target) forwards that handle:
    /// its slot's reference, through itself, stored in the slot, which takes
    /// the name's loans as a reference binding's, tested before the name's
    /// interior loans. A `rebind` is refused.
    fn ref_declaration(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
        value: &HirExpr,
        reference: VarId,
    ) -> Result<(), EmitError> {
        if let Some(binding) = node.binding {
            self.owner_slots.insert(binding, reference);
        }
        if let Some(temporary) = self.tables.materialized_temporary(value.node) {
            return self.materialized_binding(ctx, node, (value, reference), temporary);
        }
        let (bound, borrow) = self.used(value, "ref")?;
        let Some(core) = self.tables.expression(bound.node) else {
            return self.refuse("expr.unchecked");
        };
        let mutable = borrow.unwrap_or(true);
        if self.read_reference(bound).is_some() {
            return self.reference_binding(
                ctx,
                (value, reference),
                (mutable, None),
                &node.location(),
            );
        }
        let callee = core.op.callee();
        if !matches!(
            core.op,
            CheckedOp::Identifier(..)
                | CheckedOp::Member { .. }
                | CheckedOp::Index { .. }
                | CheckedOp::Variant { .. }
        ) || callee
            .and_then(|callee| callee.contract.as_ref())
            .is_some_and(|contract| contract.reference_result.is_some())
        {
            return self.refuse("ref.reference_result");
        }
        if matches!(core.op, CheckedOp::Identifier(..)) {
            let slot = self.local_slot(core)?;
            if (slot as usize) >= self.n_params
                && self.runtime_aliases.contains(&slot)
                && self.ref_bindings.contains(&slot)
                && let Some(slot_ty) = self.slot_tys.get(&slot).cloned()
            {
                let location = node.location();
                let mut place = self.typed_root(ctx, slot, &slot_ty)?;
                place.through = Some(slot);
                let Some(handle_ty) = self.handle_ty(ctx, &place, true, None)? else {
                    return self.refuse("ref.untyped");
                };
                let handle = self.place_reference(ctx, &place, &handle_ty, (&location, slot))?;
                self.slot_tys.insert(reference, slot_ty.clone());
                self.bind_reference(ctx, reference)?;
                let binding_ty = import_type(ctx, &slot_ty).map_err(|error| self.failed(&error))?;
                let access = Access::Store(VarStoreAttr {
                    binding_ty: OptionalType::Some(binding_ty),
                    in_place: false,
                });
                let target = self.slot(reference)?;
                let op = RefStoreOp::new(ctx, handle, target, Some(access)).get_operation();
                self.define(ctx, op, &[]);
                if let Some(loans) = self.aggregate_loans.get(&slot).cloned() {
                    let origin = loans[0].place.root;
                    self.establish_loans_into(
                        ctx,
                        reference,
                        &reference_binding_loans(&loans),
                        (&location, origin),
                        None,
                    )?;
                    self.aggregate_loans.insert(reference, loans);
                }
                return Ok(());
            }
        }
        let place = if self.reaches_reference_result(value) || self.rooted_at_temporary(value) {
            self.lvalue(ctx, value)?
        } else {
            let place = self.place(ctx, value)?;
            let invalidations = core.effects.invalidations.clone();
            self.invalidate(ctx, &invalidations, &core.location(), None)?;
            place
        };
        self.bind_place(ctx, (node, value), reference, (place, mutable))
    }

    /// The `ref` declaration of checked statement `node`, binding slot
    /// `reference` to `value`, a temporary the check materialized as
    /// `temporary`: the temporary stored once in its owner's slot
    /// ([`Emitter::stored_temporary`]), upstream's anonymous
    /// `lit.var.decl`; the interior invalidations of the
    /// value's evaluation; then the slot's whole place bound as
    /// [`Self::bind_place`] binds it, lending the capability the value is
    /// borrowed with.
    fn materialized_binding(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
        (value, reference): (&HirExpr, VarId),
        temporary: MaterializedTemporary,
    ) -> Result<(), EmitError> {
        let Some(core) = self.tables.expression(self.core(value).node) else {
            return self.refuse("expr.unchecked");
        };
        self.stored_temporary(ctx, value, temporary)?;
        let (_, borrow) = self.used(value, "ref")?;
        let place = self.place(ctx, value)?;
        let invalidations = core.effects.invalidations.clone();
        self.invalidate(ctx, &invalidations, &core.location(), None)?;
        self.bind_place(
            ctx,
            (node, value),
            reference,
            (place, borrow.unwrap_or(true)),
        )
    }

    /// Bind slot `reference`, `ref` declaration `node`'s, to `place`, which
    /// its `value` designates: the `mojito.ref_make` of the place, typed as
    /// the declaration's reference, else as a reference to the place lending
    /// `mutable`'s capability; its store into the slot; and the setup loans
    /// the binding holds, which a copy of it carries: one on each interior
    /// origin the check recorded the value reaching (a field of a `ref`
    /// binding of `xs[0]`), read through the reference at the place's root
    /// when another slot owns the interior, else one on the whole place.
    fn bind_place(
        &mut self,
        ctx: &mut Context,
        (node, value): (&CheckedStmt, &HirExpr),
        reference: VarId,
        (place, mutable): (Place, bool),
    ) -> Result<(), EmitError> {
        if let Some(ty) = node
            .binding_ty
            .as_ref()
            .filter(|ty| node.binding.is_some() && matches!(ty.kind(), TyKind::Ref(_)))
        {
            self.slot_tys.insert(reference, ty.clone());
        }
        let mutability = if mutable {
            Mutability::Mutable
        } else {
            Mutability::Immutable
        };
        let bound = self
            .slot_tys
            .get(&reference)
            .filter(|ty| matches!(ty.kind(), TyKind::Ref(_)))
            .cloned();
        let binds_root = self.ref_bindings.contains(&place.root);
        let handle_ty = match bound {
            Some(ty) => Some(ty),
            None => self.handle_ty(ctx, &place, binds_root, Some(&mutability))?,
        };
        let Some(handle_ty) = handle_ty else {
            return self.refuse("ref.untyped");
        };
        self.slot_tys
            .entry(reference)
            .or_insert_with(|| handle_ty.clone());
        let location = node.location();
        let handle = self.place_reference(ctx, &place, &handle_ty, (&location, place.root))?;
        let binding_ty = import_type(ctx, &handle_ty).map_err(|error| self.failed(&error))?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(binding_ty),
            in_place: false,
        });
        let slot = self.slot(reference)?;
        let op = RefStoreOp::new(ctx, handle, slot, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        let root = place.root;
        let loan = |place, interior| PlaceLoan {
            place,
            mutable,
            interior,
            shared: false,
            setup: false,
        };
        let mut loans = Vec::new();
        for origin in self.reference_places(value) {
            let named = self.loaned(ctx, |slots| slots.interior_origin(&origin, Some(root)))?;
            let Some(canonical) = named else {
                continue;
            };
            let interior = interior_path(&canonical);
            let mut lent = place.clone();
            if interior.as_ref().is_some_and(|it| it.root != root) && lent.through.is_none() {
                lent.through = Some(root);
            }
            loans.push(loan(lent, interior));
        }
        if loans.is_empty() {
            loans.push(loan(place, None));
        }
        self.aliases.insert(reference, loans[0].clone());
        self.establish_loans_into(
            ctx,
            reference,
            &reference_binding_loans(&loans),
            (&location, root),
            None,
        )?;
        self.aggregate_loans.insert(reference, loans);
        Ok(())
    }

    /// Evaluate `expression` for its effects, its value held in its
    /// call-result slot when its call returns it through memory
    /// ([`Self::result_storage`]), or in a conditional's own result slot
    /// ([`Self::own_result_slot`]); a call's reference result is the reference
    /// alone, its referent neither read nor copied, and a name or a field of
    /// one is a place nothing reads ([`Self::unread_place`]). A field of a
    /// temporary, a reference result, or a walrus is the place alone, built
    /// and not loaded. A subscript through a value getter is that accessor's
    /// call, and a `pop.array` value op is its operands alone
    /// ([`Self::discard_array_op`]). A transfer of a place uses it where it
    /// lies ([`Self::discard_place`]), and one of any other value is owned, and
    /// dropped in a hidden slot of its own when its type owns storage. Any
    /// other expression
    /// is evaluated and its value dropped.
    fn eval(&mut self, ctx: &mut Context, expression: &HirExpr) -> Result<(), EmitError> {
        if let Some((reference, call)) = self.read_reference(expression) {
            self.reference_handle(ctx, call, reference)?;
            return Ok(());
        }
        if self.discard_array_op(ctx, expression)? || self.unread_place(expression) {
            return Ok(());
        }
        let (_, evaluated) = self.assertions(expression);
        let Some(node) = self.tables.expression(evaluated.node) else {
            return self.refuse("expr.unchecked");
        };
        let conditional = matches!(
            node.op,
            CheckedOp::Infix(InfixOp::And | InfixOp::Or, ..) | CheckedOp::IfExpr { .. }
        );
        if conditional && self.own_result_slot(ctx, evaluated)?.is_some() {
            return Ok(());
        }
        if node
            .op
            .selected_call()
            .is_some_and(|contract| contract.reference_result.is_some())
        {
            return self.refuse("eval.reference_result");
        }
        if matches!(node.op, CheckedOp::Transfer { verdict, .. }
            if verdict != Some(mojito_checked::checked::TransferVerdict::TrivialCopy))
        {
            if self.discard_place(ctx, expression)? {
                return Ok(());
            }
            let uses = Uses {
                owned: true,
                ..Uses::default()
            };
            let value = self.operand(ctx, expression, uses)?;
            let ty = self
                .value_tys
                .get(&value)
                .cloned()
                .or_else(|| node.ty.clone());
            if let (Some(ty), Some(reg)) = (ty, self.value_regs.get(&value).copied())
                && mojito_dialect::move_lattice::owns_droppable_storage(&ty)
            {
                self.hidden_slot(
                    ctx,
                    value,
                    (
                        &format!("{}{reg}", mojito_dialect::slots::CALL_RESULT_SLOT),
                        &ty,
                    ),
                )?;
            }
            return Ok(());
        }
        if self.names_place(expression)
            && (self.rooted_at_temporary(expression)
                || self.reaches_reference_result(expression)
                || self.takes_ops(expression))
        {
            return self
                .at(Some(node.location()), |this| this.lvalue(ctx, expression))
                .map(drop);
        }
        let value = self.value(ctx, expression)?;
        self.result_storage(ctx, expression, value)?;
        Ok(())
    }

    /// The discard `_ = expression` of a name, a field, or a walrus: the place
    /// it designates used ([`Self::discard_place`]), or a name of no storage
    /// evaluated.
    fn discard(&mut self, ctx: &mut Context, expression: &HirExpr) -> Result<(), EmitError> {
        if self.discard_place(ctx, expression)? {
            return Ok(());
        }
        self.eval(ctx, expression)
    }

    /// Discard `expression` when it is a place, under any transfer of it: the
    /// place is used, and stays whole and owned where it is, as upstream's
    /// `DiscardDLValue` stores nothing. Returns whether it is one.
    fn discard_place(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
    ) -> Result<bool, EmitError> {
        let mut used = self.handled(expression);
        let node = loop {
            let Some(node) = self.tables.expression(used.node) else {
                return self.refuse("expr.unchecked");
            };
            match (&node.op, used.children.first()) {
                (CheckedOp::Transfer { .. }, Some(operand)) => used = self.handled(operand),
                _ => break node,
            }
        };
        if !(self.names_place(used) || matches!(node.op, CheckedOp::Named { .. })) {
            return Ok(false);
        }
        let location = node.location();
        self.at(Some(location.clone()), |this| {
            let mut place = this.lvalue(ctx, used)?;
            if place.ty.is_none() {
                place.ty = node
                    .ty
                    .as_ref()
                    .map(|ty| this.imported(ctx, ty))
                    .transpose()?;
            }
            this.use_place(ctx, &place, &location)
        })?;
        Ok(true)
    }

    /// Bind the value of `expression` to slot `dest`: a declaration of checked
    /// binding `binding` at `binding_ty`, a literal materialized there, or a
    /// write to the slot's binding, whose store makes `invalidations` stale. A
    /// slot no declaration typed yet takes the value's type, or a function
    /// value's annotation, whose names and defaults its calls read, unless it
    /// is written through a reference; the invalidations of the value's
    /// evaluation and the statement's come before the store, which goes
    /// through the reference a reference parameter holds.
    fn bind(
        &mut self,
        ctx: &mut Context,
        (dest, expression): (VarId, &HirExpr),
        (binding_ty, binding): (Option<&Ty>, Option<OwnerId>),
        invalidations: &[InteriorInvalidation],
    ) -> Result<(), EmitError> {
        let discard = self
            .vars
            .get(dest as usize)
            .is_some_and(|name| name.starts_with(DISCARD_SLOT));
        let uses = Uses {
            owned: discard,
            ..Uses::default()
        };
        let mut value = self.operand(ctx, expression, uses)?;
        let Some(node) = self.tables.expression(self.held(expression).node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        if let Some(target) = binding_ty {
            value = self.materialize_at(ctx, value, target, &location)?;
        }
        self.flush_anchors(ctx)?;
        let through_reference =
            self.aliases.contains_key(&dest) || self.runtime_aliases.contains(&dest);
        let typed = binding_ty.is_none() && self.slot_tys.contains_key(&dest);
        let annotated = binding_ty.filter(|ty| ty.callable().is_some());
        if !through_reference
            && !typed
            && let Some(ty) = annotated
                .or_else(|| self.value_tys.get(&value))
                .cloned()
                .or_else(|| node.ty.clone())
                .or_else(|| binding_ty.cloned())
        {
            self.slot_tys.insert(dest, ty);
        }
        if let Some(binding) = binding {
            self.owner_slots.insert(binding, dest);
        }
        if let Some(evaluated) = self.evaluation_invalidation(expression) {
            self.invalidate(ctx, &evaluated.facts, &location, None)?;
        }
        self.invalidate(ctx, invalidations, &location, Some(dest))?;
        if self.write_through_binding(ctx, dest, value, &location)? {
            return Ok(());
        }
        let loans = self.aggregate_borrows(ctx, expression)?;
        let slot = self.slot(dest)?;
        let in_place = binding_ty.is_some() && self.produced_in_place(ctx, value);
        let binding_ty = binding_ty
            .map(|ty| import_type(ctx, ty).map(OptionalType::Some))
            .transpose()
            .map_err(|error| self.failed(&error))?
            .unwrap_or(OptionalType::Absent);
        let access = Access::Store(VarStoreAttr {
            binding_ty,
            in_place,
        });
        let op = RefStoreOp::new(ctx, value, slot, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        if in_place {
            self.bind_ahead_of_postlude(ctx, value, op);
        }
        if loans.is_empty() {
            self.aggregate_loans.remove(&dest);
        } else {
            self.establish_loans(ctx, dest, &loans, &location)?;
            self.aggregate_loans.insert(dest, loans);
        }
        Ok(())
    }

    /// Write `value` at `location` through slot `dest` when it is a binding of
    /// another place, and whether it is one: a `ref` binding's store goes to
    /// the place it aliases, and one through a reference the slot holds
    /// destroys the old referent first.
    pub fn write_through_binding(
        &mut self,
        ctx: &mut Context,
        dest: VarId,
        value: Value,
        location: &SourceSpan,
    ) -> Result<bool, EmitError> {
        if let Some(loan) = self.aliases.get(&dest).cloned() {
            let mut place = loan.place;
            place.through = Some(dest);
            let (reference, attr, steps) = self.place_operand(ctx, &place)?;
            let op =
                RefStoreOp::new(ctx, value, reference, Some(Access::Place(attr))).get_operation();
            self.define_after_steps(ctx, steps, op, &[]);
            return Ok(true);
        }
        if self.runtime_aliases.contains(&dest) {
            let slot_ty = self.slot_tys.get(&dest).cloned();
            let referent = match slot_ty.as_ref().map(Ty::kind) {
                Some(TyKind::Ref(reference)) => Some(reference.referent.clone()),
                _ => None,
            };
            let mut place = self.slot_root(ctx, dest)?;
            let binds_root = self.ref_bindings.contains(&dest);
            let Some(handle_ty) =
                self.handle_ty(ctx, &place, binds_root, Some(&Mutability::Mutable))?
            else {
                return self.refuse("bind.reference");
            };
            place.through = Some(dest);
            let handle = self.place_reference(ctx, &place, &handle_ty, (location, dest))?;
            if let Some(referent) = &referent {
                self.destroy_pointee(ctx, handle, referent, location)?;
            }
            let op = RefStoreOp::new(ctx, value, handle, None).get_operation();
            self.define(ctx, op, &[]);
            return Ok(true);
        }
        Ok(false)
    }

    /// A `try`: each handler's error slot, the `except`'s or a fresh
    /// `$try_error<N>`, declared before it and typed as the check typed the
    /// clause; its body, which a raise enters by the handler its type routes
    /// to; then each handler, its `else` or a block passing on, and its
    /// `finally` or an `unreachable` block, as `lit.try` keeps it; and, for a
    /// `try` without an `except`, the handler re-raising its body's error when
    /// it has a `finally` its body raises past, else an `unreachable` one. A
    /// frame's exits inside any of its parts stay as they are.
    fn try_region(
        &mut self,
        ctx: &mut Context,
        (body, handlers): (&HirRegion, &[HirExcept]),
        (orelse, finalbody): (Option<&HirRegion>, Option<&HirRegion>),
        (routes, error_ty, conversion): (
            &[CheckedRaiseRoute],
            Option<&Ty>,
            Option<&ConversionMaterialization>,
        ),
    ) -> Result<(), EmitError> {
        let label = TryLabel(self.next_try);
        self.next_try += 1;
        let mut slots = Vec::new();
        for index in 0..handlers.len().max(1) {
            let binding = handlers.get(index).and_then(|except| except.slot);
            slots.push(self.try_error_slot(ctx, label, binding, index)?);
        }
        for (slot, except) in slots.iter().zip(handlers) {
            if let Some(ty) = &except.error_ty {
                self.slot_tys.insert(*slot, ty.clone());
            }
            if let Some(binding) = except.binding.filter(|_| except.slot.is_some()) {
                self.owner_slots.insert(binding, *slot);
            }
        }
        if let Some(ty) = error_ty {
            self.slot_tys.insert(slots[0], ty.clone());
        }
        let error_slots = slots
            .iter()
            .map(|slot| PayloadErrorSlot::Var(*slot))
            .collect();
        let op = TryOp::new(ctx, label, Vec::new(), TryErrorSlotsAttr(error_slots)).get_operation();
        self.try_depth += 1;
        let built = (|| {
            let enclosing = self.raise_target.replace(TryTarget {
                label,
                slots: slots.clone(),
                routes: routes.to_vec(),
            });
            let built = self.try_part(ctx, (op, TRY_REGION), body);
            self.raise_target = enclosing;
            built?;
            for slot in &slots {
                self.slot_tys.entry(*slot).or_insert_with(Ty::error);
            }
            for (index, except) in handlers.iter().enumerate() {
                self.try_part(ctx, (op, FIRST_HANDLER_REGION + index), &except.body)?;
            }
            match orelse {
                Some(orelse) => self.try_part(ctx, (op, ELSE_REGION), orelse)?,
                None => self.terminated_region::<TryYieldOp>(ctx, (op, ELSE_REGION)),
            }
            match finalbody {
                Some(finalbody) => self.try_part(ctx, (op, FINALLY_REGION), finalbody)?,
                None => self.terminated_region::<UnreachableOp>(ctx, (op, FINALLY_REGION)),
            }
            if !handlers.is_empty() {
                return Ok(());
            }
            let reraises = finalbody.is_some() && raises_to(ctx, op, label);
            self.in_region(ctx, (op, FIRST_HANDLER_REGION), |this, ctx| {
                if reraises {
                    return this.reraising_handler(ctx, slots[0], conversion);
                }
                let unreachable = terminator_op::<UnreachableOp>(ctx);
                this.terminate(ctx, unreachable);
                Ok(())
            })
        })();
        self.try_depth -= 1;
        built?;
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// Part `part` of a `try`, into region `index` of `op`: what its
    /// statements record of the slots reached through references, and of
    /// the loans the slots' values hold, goes out of scope with it.
    fn try_part(
        &mut self,
        ctx: &mut Context,
        region: (Ptr<Operation>, usize),
        part: &HirRegion,
    ) -> Result<(), EmitError> {
        let runtime_aliases = self.runtime_aliases.clone();
        let aliases = self.aliases.clone();
        let aggregate_loans = self.aggregate_loans.clone();
        let transfer_domain_loans = self.transfer_domain_loans.clone();
        let anchors_allowed = std::mem::replace(&mut self.anchors_allowed, false);
        let built = self.in_region(ctx, region, |this, ctx| this.region(ctx, part));
        self.anchors_allowed = anchors_allowed;
        self.runtime_aliases = runtime_aliases;
        self.aliases = aliases;
        self.aggregate_loans = aggregate_loans;
        self.transfer_domain_loans = transfer_domain_loans;
        built
    }

    /// The handler a raising `try`/`finally` without an `except` gets: the
    /// caught error moved out of the `try`'s slot `error`, or converted by the
    /// check's `conversion` of it to the error type the context propagates
    /// ([`Emitter::converted_error`]), numbered after the rest of the `try`
    /// and located at the value first stored into the slot, then raised to the
    /// nearest error slot outside the `try`.
    fn reraising_handler(
        &mut self,
        ctx: &mut Context,
        error: VarId,
        conversion: Option<&ConversionMaterialization>,
    ) -> Result<(), EmitError> {
        let ty = self.slot_tys.get(&error).cloned().unwrap_or_else(Ty::error);
        let span = self.first_stores.get(&error).map(|(span, _)| span.clone());
        let value = match conversion {
            Some(conversion) => {
                let site = span.unwrap_or_else(|| SourceSpan::new(None, DUMMY_SPAN));
                self.converted_error(ctx, (error, &ty), conversion, &site)?
            }
            None => self.move_out_of(
                ctx,
                (error, &ty),
                span.as_ref().map(|span| (span, Some(error))),
            )?,
        };
        let exit = self.raise_exit(ctx, value, Some(&ty))?;
        self.terminate(ctx, exit);
        Ok(())
    }
}

/// A terminator of `T` with no operands.
pub fn terminator_op<T: Op>(ctx: &mut Context) -> Ptr<Operation> {
    new_op::<T>(ctx, Vec::new(), Vec::new(), 0).get_operation()
}

/// A compile-time assertion's message, a string when the check closed it.
fn assertion_message(message: &ParamExpr) -> Const {
    match message.as_constant() {
        Some(mojito_types::ct::CtValue::Str(text)) => Const::Str(text.clone()),
        _ => Const::Param(message.clone()),
    }
}

/// Whether the body of `try` op `op`, labeled `label`, raises to one of
/// its handlers: a `lit.try.raise` naming it, at any depth.
fn raises_to(ctx: &Context, op: Ptr<Operation>, label: TryLabel) -> bool {
    let region = op.deref(ctx).get_region(TRY_REGION);
    let mut raises = false;
    region.deref(ctx).iter(ctx).for_each(|block| {
        block.deref(ctx).iter(ctx).for_each(|nested| {
            raises |= raises_within(ctx, nested, label);
        });
    });
    raises
}

/// Whether `op` is a `lit.try.raise` to `label` or holds one.
fn raises_within(ctx: &Context, op: Ptr<Operation>, label: TryLabel) -> bool {
    if Operation::is_op::<TryRaiseOp>(op, ctx) && hlcf_label(ctx, op) == Some(try_label_name(label))
    {
        return true;
    }
    let operation = op.deref(ctx);
    operation.regions().any(|region| {
        region.deref(ctx).iter(ctx).any(|block| {
            block
                .deref(ctx)
                .iter(ctx)
                .any(|nested| raises_within(ctx, nested, label))
        })
    })
}
