//! A `try` statement, the counterpart of `parseTryStmt` and
//! `emitErrorForwardingHandlers` of upstream's `ParserStmts.cpp`: a `lit.try`
//! and its regions built from the checked statement. A `with` statement is
//! the statements the check desugars it to, its `try` among them.
//!
//! The regions are built in source order, the body, the handlers, the `else`,
//! and the `finally`, and a `try` without an `except` gets its one handler
//! last, which numbers their values. A frame's exits inside a part stay as they
//! are. A raise of the body enters the handler its type routes to
//! ([`TryTarget`]).

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_checked::checked::{
    CheckedStmt, CheckedStmtId, CheckedStmtOp, ConversionMaterialization,
};
use mojito_common::slot::VarId;
use mojito_common::token::{DUMMY_SPAN, SourceSpan};
use mojito_dialect::hlcf::ops::{UnreachableOp, label as hlcf_label};
use mojito_dialect::lit::ops::{
    ELSE_REGION, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp, TryRaiseOp, TryYieldOp,
    try_label_name,
};
use mojito_dialect::mojito::slot::VarDeclareOp;
use mojito_dialect::mojito::{PayloadErrorSlot, TryErrorSlotsAttr};
use mojito_dialect::place::TryLabel;

use crate::emitter::{EmitError, Emitter, TryTarget, region_block};
use crate::stmts::terminator_op;

impl Emitter<'_> {
    /// `try` statement `node`: each handler's error slot, the `except`'s name's
    /// or a fresh `$try_error<N>`, declared before it and typed as the check
    /// typed the clause; its body, which a raise enters by the handler its type routes
    /// to; then each handler, its `else` or a block passing on, and its
    /// `finally` or an `unreachable` block, as `lit.try` keeps it; and, for a
    /// `try` without an `except`, the handler re-raising its body's error when
    /// it has a `finally` its body raises past, else an `unreachable` one. A
    /// frame's exits inside any of its parts stay as they are.
    pub fn try_statement(
        &mut self,
        ctx: &mut Context,
        node: &CheckedStmt,
    ) -> Result<(), EmitError> {
        let CheckedStmtOp::Try {
            body,
            handlers,
            orelse,
            finalbody,
            routes,
            reraise_conversion,
        } = &node.op
        else {
            return self.refuse(&format!("stmt.{}", node.op.kind_name()));
        };
        let label = TryLabel(self.next_try);
        self.next_try += 1;
        let mut slots = Vec::new();
        for (index, except) in handlers.iter().enumerate() {
            let binding = match &except.name {
                Some(name) => Some(self.declare_local(ctx, name)?),
                None => None,
            };
            let slot = self.try_error_slot(ctx, label, binding, index)?;
            if let (Some(slot), Some(owner)) = (binding, except.binding) {
                self.owner_slots.insert(owner, slot);
            }
            slots.push(slot);
        }
        for (slot, except) in slots.iter().zip(handlers) {
            if let Some(ty) = except.error_ty {
                self.type_slot(ctx, *slot, ty.0);
            }
        }
        if handlers.is_empty() {
            let slot = self.try_error_slot(ctx, label, None, 0)?;
            if let Some(ty) = node.binding_ty {
                self.type_slot(ctx, slot, ty.0);
            }
            slots.push(slot);
        }
        let op = try_op(ctx, label, &slots).get_operation();
        let target = TryTarget {
            label,
            slots: slots.clone(),
            routes: routes.clone(),
        };
        self.guarded_part(ctx, op, target, |this, ctx| this.try_suite(ctx, body))?;
        for (index, except) in handlers.iter().enumerate() {
            self.try_part(ctx, (op, FIRST_HANDLER_REGION + index), |this, ctx| {
                this.try_suite(ctx, &except.body)
            })?;
        }
        match orelse {
            Some(orelse) => {
                self.try_part(ctx, (op, ELSE_REGION), |this, ctx| {
                    this.try_suite(ctx, orelse)
                })?;
            }
            None => self.terminated_region::<TryYieldOp>(ctx, (op, ELSE_REGION)),
        }
        match finalbody {
            Some(finalbody) => {
                self.try_part(ctx, (op, FINALLY_REGION), |this, ctx| {
                    this.try_suite(ctx, finalbody)
                })?;
            }
            None => self.terminated_region::<UnreachableOp>(ctx, (op, FINALLY_REGION)),
        }
        if handlers.is_empty() {
            let reraises = finalbody.is_some() && raises_to(ctx, op, label);
            self.in_region(ctx, (op, FIRST_HANDLER_REGION), |this, ctx| {
                if reraises {
                    return this.reraising_handler(ctx, slots[0], reraise_conversion.as_deref());
                }
                this.end_block::<UnreachableOp>(ctx);
                Ok(())
            })?;
        }
        self.define(ctx, op, &[]);
        Ok(())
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
            None if index == 0 => self.declare_local(ctx, &format!("$try_error{}", label.0))?,
            None => self.declare_local(ctx, &format!("$try_error{}_{index}", label.0))?,
        };
        let op = VarDeclareOp::new(ctx, self.slot(slot)?).get_operation();
        self.define(ctx, op, &[]);
        Ok(slot)
    }

    /// The body of `try` op `op`, whose raises enter `target`, built by
    /// `body`; each error slot it left untyped is then typed.
    pub fn guarded_part(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        target: TryTarget,
        body: impl FnOnce(&mut Self, &mut Context) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        let slots = target.slots.clone();
        let enclosing = self.raise_target.replace(target);
        let built = self.try_part(ctx, (op, TRY_REGION), body);
        self.raise_target = enclosing;
        built?;
        for slot in slots {
            let ty = self.slot_ty(ctx, slot);
            self.type_slot(ctx, slot, ty);
        }
        Ok(())
    }

    /// A part of a `try`, into region `region`, built by `part`
    /// ([`Self::try_part_in`]).
    pub fn try_part(
        &mut self,
        ctx: &mut Context,
        region: (Ptr<Operation>, usize),
        part: impl FnOnce(&mut Self, &mut Context) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        let block = region_block(ctx, region);
        self.try_part_in(ctx, block, part)
    }

    /// A part of a `try`, into its block `block`, built by `part`: what its
    /// statements record of the slots reached through references, and of
    /// the loans the slots' values hold, goes out of scope with it.
    pub fn try_part_in(
        &mut self,
        ctx: &mut Context,
        block: Ptr<BasicBlock>,
        part: impl FnOnce(&mut Self, &mut Context) -> Result<(), EmitError>,
    ) -> Result<(), EmitError> {
        let runtime_aliases = self.runtime_aliases.clone();
        let aliases = self.aliases.clone();
        let aggregate_loans = self.aggregate_loans.clone();
        let anchors_allowed = std::mem::replace(&mut self.anchors_allowed, false);
        let built = self.in_block(ctx, block, part);
        self.anchors_allowed = anchors_allowed;
        self.runtime_aliases = runtime_aliases;
        self.aliases = aliases;
        self.aggregate_loans = aggregate_loans;
        built
    }

    /// Region `region` as a block holding the terminator `T` alone, as a
    /// `lit.try` without an `else` or a `finally` has it.
    pub fn terminated_region<T: Op>(&mut self, ctx: &mut Context, region: (Ptr<Operation>, usize)) {
        self.in_region(ctx, region, |this, ctx| {
            let terminator = terminator_op::<T>(ctx);
            this.terminate(ctx, terminator);
        });
    }

    /// Suite `body`, one part of a `try`, then `lit.try_yield`.
    fn try_suite(&mut self, ctx: &mut Context, body: &[CheckedStmtId]) -> Result<(), EmitError> {
        self.suite(ctx, body)?;
        self.end_block::<TryYieldOp>(ctx);
        Ok(())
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
        let ty = self.slot_ty(ctx, error);
        let span = self.first_stores.get(&error).map(|(span, _)| span.clone());
        let value = match conversion {
            Some(conversion) => {
                let site = span.unwrap_or_else(|| SourceSpan::new(None, DUMMY_SPAN));
                self.converted_error(ctx, (error, ty), conversion, &site)?
            }
            None => self.move_out_of(
                ctx,
                (error, ty),
                span.as_ref().map(|span| (span, Some(error))),
            )?,
        };
        let exit = self.raise_exit(ctx, value, Some(ty))?;
        self.terminate(ctx, exit);
        Ok(())
    }
}

/// The `lit.try` `label` with one handler for each of its error `slots`, its
/// regions empty.
pub fn try_op(ctx: &mut Context, label: TryLabel, slots: &[VarId]) -> TryOp {
    let slots = slots.iter().map(|slot| PayloadErrorSlot::Var(*slot));
    TryOp::new(ctx, label, Vec::new(), TryErrorSlotsAttr(slots.collect()))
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
