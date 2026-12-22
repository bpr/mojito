//! Method calls, the counterpart of upstream's call emission of a member
//! (`emitCall` over a method's `kgen.call`, `IREmitter.cpp`): a call of
//! the method the check resolved, its receiver operand 0, as the MIR
//! lowering's `call.method` is once `call_resolved_methods` has named it;
//! and an operator a struct's dunder answers, the call of that dunder on
//! its left operand, or on its right one for a reflected dunder, as
//! upstream's `emitBinOpCall` makes `a + b` the call `a.__add__(b)`.
//!
//! A receiver is built as upstream's call emission builds operand 0
//! (`receiver`): a receiver the method reads or owns by value
//! is read at the call's setup, before its arguments' reads; a `mut` or
//! `ref` one binds its place where written. A place's receiver is the
//! place's `lit.ref.load`, or its `mojito.ref_make` when the method takes
//! it by address (a `read` one of a type the check did not prove
//! register-passable, an immutable one; a `mut` or `ref` one, as mutable
//! as the place allows, and immutable for a `ref self` the call does not
//! write through). A temporary receiver is held in its call-result slot
//! when it returns through memory, and one carrying loans is anchored in
//! a hidden `$view_recv_r<N>` slot holding them. A static, an
//! elided-receiver, a consuming, a trait-bound, and an unresolved call,
//! and a receiver no slice builds yet, are refused by label.

use pliron::context::Context;
use pliron::linked_list::ContainsLinkedList;
use pliron::value::Value;

use mojito_ast::ast::ArgConvention;
use mojito_checked::checked::{
    CheckedCallContract, CheckedConstruction, CheckedExpr, CheckedNodeId, CheckedOp, ImplicitOp,
};
use mojito_hir::hir::HirExpr;
use mojito_ir::call_bindings::{
    lends_receiver_immutably, passes_receiver, reads_receiver_by_value, receiver_by_address,
};
use mojito_ir::slots::VIEW_RECEIVER_SLOT;
use mojito_ir::{MirPlace, StoredHandle, place_holds_reference, place_value_ty, stored_handle};
use mojito_symbol::symbol::is_trait_dispatch_symbol;
use mojito_types::origin::Mutability;
use mojito_types::types::{Ty, TyKind, builtin_copy_is_value_read};

use crate::calls::{CallSetup, child};
use crate::emitter::{EmitError, Emitter};

impl Emitter<'_> {
    /// Method call `node`, which `expression` evaluates, as the lowering's
    /// `method_call_expr` builds it: a built-in copyable value's `copy()`
    /// is its receiver's value; any other is the call of the method the
    /// check resolved on its receiver ([`Self::member_call`]). An
    /// initializer witness's construction, an integer literal's
    /// `__mlir_index__`, a static method's call, an elided receiver's, and
    /// a keyword argument are refused.
    pub fn method_call(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        let CheckedOp::MethodCall {
            object,
            method,
            args,
            kwargs,
            ..
        } = &node.op
        else {
            return self.refuse("expr.MethodCall");
        };
        let Some(receiver) = child(expression, *object) else {
            return self.refuse("call.operand");
        };
        if node
            .op
            .callee()
            .and_then(|callee| callee.construction.as_deref())
            .is_some_and(|construction| matches!(construction, CheckedConstruction::Initializer(_)))
        {
            return self.refuse("call.witness");
        }
        let receiver_ty = self
            .tables
            .expression(self.handled(receiver).node)
            .and_then(|node| node.ty.clone());
        if args.is_empty() && kwargs.is_empty() {
            if method == "__mlir_index__" && receiver_ty.as_ref().is_some_and(Ty::is_int_literal) {
                return self.refuse("method.mlir_conversion");
            }
            if method == "copy"
                && receiver_ty
                    .as_ref()
                    .is_some_and(|ty| builtin_copy_is_value_read(ty.kind()))
            {
                return self.refuse("method.builtin_copy");
            }
        }
        if self.type_receiver(receiver) {
            return self.refuse("method.static");
        }
        if node
            .op
            .selected_call()
            .is_some_and(|contract| contract.receiver_elided)
        {
            return self.refuse("method.elided");
        }
        if !kwargs.is_empty() {
            return self.refuse("call.keywords");
        }
        self.member_call(ctx, (expression, node), receiver, args, false)
    }

    /// Operator `node`, which `expression` evaluates, a call of the dunder
    /// the check resolved, as the lowering's `infix_op` and `prefix_op`
    /// build it ([`Self::member_call`]): a prefix operator's on its
    /// operand; an infix one's on its left operand, its right one the
    /// argument; a reflected one's on its right operand, its left one the
    /// argument, which is evaluated first.
    pub fn operator_call(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        match (&node.op, expression.children.as_slice()) {
            (CheckedOp::Prefix(..), [operand]) => {
                self.member_call(ctx, (expression, node), operand, &[], false)
            }
            (CheckedOp::Infix(_, _, right, ..), [left, _]) => {
                self.member_call(ctx, (expression, node), left, &[*right], false)
            }
            (CheckedOp::Reflected(op, left, ..), [_, right])
                if op.right_operand_dunder().is_some() =>
            {
                self.member_call(ctx, (expression, node), right, &[*left], true)
            }
            (CheckedOp::Reflected(_, _, right, ..), [left, _]) => {
                self.member_call(ctx, (expression, node), left, &[*right], false)
            }
            _ => self.refuse("operator.dunder"),
        }
    }

    /// The call `node`, which `expression` evaluates, of the method the
    /// check resolved on `receiver` over `args`, as the lowering's
    /// `ordinary_method_call`, `reflected_operator_call`, and
    /// `emit_method_call` build it and `call_resolved_methods` names it:
    /// the receiver, read at the call's setup when the method reads it by
    /// value, the arguments, a reflected operator's before its receiver,
    /// then the interior invalidations the receiver's evaluation and the
    /// call make, and the `kgen.call` of the method over the receiver and
    /// the arguments, its error region after it when it raises.
    fn member_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        receiver: &HirExpr,
        args: &[CheckedNodeId],
        reflected: bool,
    ) -> Result<Value, EmitError> {
        let Some(contract) = node.op.selected_call() else {
            return self.refuse("method.unresolved");
        };
        let target = self.method_target(node, contract, receiver)?;
        self.refuse_call_shapes(node, node.op.callee())?;
        let Some(declaration) = self.declarations.function(&target) else {
            return self.refuse("call.undeclared");
        };
        if declaration.variadic.is_some() || declaration.kw_variadic.is_some() {
            return self.refuse("call.variadic");
        }
        if args.len() < declaration.param_names.len() {
            return self.refuse("call.omitted");
        }
        if declaration.returns_reference && contract.result_adapter.is_some() {
            return self.refuse("method.result_adapter");
        }
        let lends_immutably = lends_receiver_immutably(declaration, receiver_writes(contract));
        let by_value = reads_receiver_by_value(Some(contract));
        let anchors = std::mem::replace(
            &mut self.anchors_allowed,
            node.call_transfers.is_empty()
                && mojito_ir::origin_loans::borrowed_ref_arguments(&node.op).is_none(),
        );
        let mut setup = CallSetup::default();
        let built = if reflected {
            self.call_operands_into(ctx, (expression, node), args, &mut setup)
                .and_then(|operands| {
                    let receiver = self.setup_receiver(
                        ctx,
                        contract,
                        receiver,
                        (&mut setup, by_value, lends_immutably),
                    )?;
                    Ok((receiver, operands))
                })
        } else {
            self.setup_receiver(
                ctx,
                contract,
                receiver,
                (&mut setup, by_value, lends_immutably),
            )
            .and_then(|receiver| {
                let operands =
                    self.call_operands_into(ctx, (expression, node), args, &mut setup)?;
                Ok((receiver, operands))
            })
        };
        self.anchors_allowed = anchors;
        let (receiver_value, operands) = built?;
        self.close_setup(ctx, node, setup);
        let arguments = if contract.param_decls.is_empty() {
            Vec::new()
        } else {
            node.op
                .callee()
                .and_then(|callee| callee.instantiated_args.clone())
                .unwrap_or_default()
        };
        let callee = self.callee_symbol(ctx, &target, &arguments)?;
        let location = node.location();
        let dest = self.fresh(&location, None);
        self.invalidate_argument(ctx, receiver)?;
        self.call_invalidations(ctx, expression, node, args)?;
        let raised = contract.raises.as_ref().or(node.effects.raises.as_ref());
        let edge = self.raise_edge(ctx, raised, &location)?;
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        self.called.insert(node.id);
        self.call_sites.insert(location.clone().without_syntax());
        let operands = std::iter::once(receiver_value).chain(operands).collect();
        self.call_op(
            ctx,
            (callee, Vec::new()),
            operands,
            (dest, ty),
            edge.as_ref(),
        )
    }

    /// The method `node`, bound by `contract`, calls on `receiver`, as
    /// `call_resolved_methods` names it: its resolved symbol, a declared
    /// method that takes its receiver. A call through a trait bound
    /// (`method.witness`), a dispatch symbol no bound declares or a
    /// `def(...)` bound's `__call__` (`method.dispatch`), and an
    /// unresolved call are refused.
    fn method_target(
        &self,
        node: &CheckedExpr,
        contract: &CheckedCallContract,
        receiver: &HirExpr,
    ) -> Result<String, EmitError> {
        let Some(target) = node.op.callable_target() else {
            return self.refuse("method.unresolved");
        };
        if is_trait_dispatch_symbol(target) {
            let bounded = contract.refined_bound.is_some()
                || self
                    .tables
                    .expression(self.handled(receiver).node)
                    .and_then(|node| node.ty.as_ref())
                    .is_some_and(|ty| matches!(receiver_ty(ty).kind(), TyKind::Param { .. }));
            return self.refuse(if bounded {
                "method.witness"
            } else {
                "method.dispatch"
            });
        }
        let callable_bound = self
            .tables
            .expression(self.handled(receiver).node)
            .and_then(|node| node.ty.as_ref())
            .is_some_and(|ty| {
                matches!(
                    receiver_ty(ty).kind(),
                    TyKind::Param {
                        callable_bound: Some(_),
                        ..
                    }
                )
            });
        if callable_bound {
            return self.refuse("method.dispatch");
        }
        match self.declarations.function(target) {
            Some(declaration) if passes_receiver(declaration) => Ok(target.to_string()),
            Some(_) => self.refuse("method.static"),
            None => self.refuse("call.undeclared"),
        }
    }

    /// The receiver `receiver` of call `node`, bound by `contract`, as the
    /// lowering's `lower_setup_receiver` and `lower_open_setup_receiver`
    /// lower it ([`Self::receiver`]): read at `setup`, before the
    /// arguments' reads, when the method reads it `by_value` and it is a
    /// place no reference reaches; its forward out of a call-result slot
    /// when it ends in one; any other where written.
    fn setup_receiver(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        receiver: &HirExpr,
        (setup, by_value, lends_immutably): (&mut CallSetup, bool, bool),
    ) -> Result<Value, EmitError> {
        let tail = self.block().deref(ctx).get_tail();
        let value = self.receiver(ctx, contract, receiver, lends_immutably)?;
        if by_value {
            let read = self.call_setup_read(receiver);
            setup.defer_first(self, ctx, tail, read);
        }
        Ok(value)
    }

    /// The value receiver `receiver` of call `node`, bound by `contract`,
    /// passes, as the lowering's `lower_receiver_value`,
    /// `lower_method_receiver`, and `lower_call_receiver` build it: a
    /// place's `lit.ref.load`, or its reference when the method takes it
    /// by address ([`Self::place_receiver`]); a parameter constant's, a
    /// literal's materialization's, or a compile-time binding's value; a
    /// call's result, anchored with the loans it carries in a hidden
    /// `$view_recv_r<N>` slot, else held in its call-result slot when it
    /// returns through memory, then read there, or passed by its
    /// reference; a register temporary taken by address materialized in a
    /// hidden `$mat_r<N>` slot. A consuming receiver, a copied one, and a
    /// receiver no slice builds yet are refused.
    fn receiver(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        receiver: &HirExpr,
        lends_immutably: bool,
    ) -> Result<Value, EmitError> {
        if matches!(
            contract.receiver_convention,
            Some(ArgConvention::Var | ArgConvention::Deinit)
        ) {
            return self.refuse("method.consuming");
        }
        let (core, uses) = self.receiver_core(receiver)?;
        if uses.copy {
            return self.refuse("method.consuming");
        }
        let Some(core_node) = self.tables.expression(core.node) else {
            return self.refuse("expr.unchecked");
        };
        let wanted = receiver_by_address(contract, uses.by_value).map(|mutability| Address {
            mutability,
            lend_immutably: lends_immutably,
        });
        let location = core_node.location();
        if matches!(
            core_node.op,
            CheckedOp::ParamConstant { .. }
                | CheckedOp::Implicit {
                    op: ImplicitOp::Materialize { .. },
                    ..
                }
        ) || self.comptime_name(core_node)
        {
            return self.temporary_receiver(ctx, (core, core_node), (receiver, false), wanted);
        }
        match &core_node.op {
            CheckedOp::Identifier(..) | CheckedOp::Member { .. } => {
                if self.reaches_reference_result(core) {
                    return self.refuse("receiver.reference");
                }
                if self.rooted_at_temporary(core) {
                    return self.refuse("receiver.temporary_field");
                }
                let place = self.place(core)?;
                self.place_receiver(ctx, &place, (&location, core_node), wanted)
            }
            CheckedOp::Implicit {
                op: ImplicitOp::MaterializeTemporary(_),
                ..
            } => self.refuse("receiver.materialized"),
            CheckedOp::Implicit {
                op: ImplicitOp::ReadReference { .. },
                ..
            } => self.refuse("receiver.reference"),
            CheckedOp::Transfer { .. } => self.refuse("method.consuming"),
            _ => self.temporary_receiver(ctx, (core, core_node), (receiver, true), wanted),
        }
    }

    /// The receiver `place` passes, the place of node `node` at
    /// `location`, as the lowering's `lower_call_receiver` loads it and
    /// `address_receiver` turns that load into its reference: the
    /// `lit.ref.load` of the place, typed as the place's value; or, when
    /// the method takes it by address as mutable as `wanted`, the
    /// `mojito.ref_make` of the place in the load's stead, or, for a place
    /// holding a reference, of the place that reference is
    /// ([`mojito_ir::stored_handle`]).
    fn place_receiver(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
        (location, node): (&mojito_common::token::SourceSpan, &CheckedExpr),
        wanted: Option<Address>,
    ) -> Result<Value, EmitError> {
        let binds_root = self.ref_bindings.contains(&place.root);
        let Some(Address {
            mutability: wanted,
            lend_immutably,
        }) = wanted
        else {
            let Some(ty) = place_value_ty(place, binds_root)
                .cloned()
                .or_else(|| node.ty.clone())
            else {
                return self.refuse("expr.untyped");
            };
            let value = self.load_place(ctx, place, &ty, (location, place.root))?;
            self.value_tys.insert(value, ty);
            return Ok(value);
        };
        if place_holds_reference(place, binds_root) {
            let Some(StoredHandle {
                place: handle_place,
                handle,
            }) = stored_handle(place, binds_root, wanted)
            else {
                return self.refuse("arg.untyped_place");
            };
            let handle = lent(handle, lend_immutably);
            return self.place_reference(ctx, &handle_place, &handle, (location, place.root));
        }
        let handle_ty = lent(self.place_handle_ty(place, wanted)?, lend_immutably);
        self.place_reference(ctx, place, &handle_ty, (location, place.root))
    }

    /// The receiver a value `core`, node `core_node`, under the uses over
    /// it in `receiver`, passes, as the lowering's `lower_call_receiver`
    /// and `lower_method_receiver` build it: a call's result (`anchored`)
    /// anchored with the loans it carries in a hidden `$view_recv_r<N>`
    /// slot; it, or any other value, held in its call-result slot when it
    /// returns through memory, then that slot read, or its reference when
    /// the method takes it by address (`wanted`); a register value taken
    /// by address materialized in a hidden `$mat_r<N>` slot
    /// ([`Self::addressed_value`]).
    fn temporary_receiver(
        &mut self,
        ctx: &mut Context,
        (core, core_node): (&HirExpr, &CheckedExpr),
        (receiver, anchored): (&HirExpr, bool),
        wanted: Option<Address>,
    ) -> Result<Value, EmitError> {
        if core_node
            .op
            .selected_call()
            .is_some_and(|contract| contract.reference_result.is_some())
        {
            return self.refuse("receiver.reference");
        }
        let value = self.value(ctx, core)?;
        let location = core_node.location();
        let loans = if anchored {
            self.aggregate_borrows(receiver)?
        } else {
            Vec::new()
        };
        let slot = if loans.is_empty() {
            self.result_storage(ctx, core, value)?
        } else {
            let Some(reg) = self.value_regs.get(&value).copied() else {
                return self.refuse("expr.unnumbered");
            };
            let Some(ty) = self
                .value_tys
                .get(&value)
                .cloned()
                .or_else(|| core_node.ty.clone())
            else {
                return self.refuse("expr.untyped");
            };
            let slot = if self.indirect_result(core) {
                self.call_result_slot(ctx, value, (reg, &ty))?
            } else {
                self.hidden_slot(ctx, value, (&format!("{VIEW_RECEIVER_SLOT}{reg}"), &ty))?
            };
            self.establish_loans(ctx, slot, &loans, &location)?;
            self.aggregate_loans.insert(slot, loans);
            Some(slot)
        };
        match slot {
            Some(slot) => {
                let ty = self.slot_tys.get(&slot).cloned().unwrap_or_else(Ty::error);
                let place = MirPlace::root(slot, Some(ty));
                self.place_receiver(ctx, &place, (&location, core_node), wanted)
            }
            None => self.addressed_value(ctx, core, value, wanted),
        }
    }

    /// `value`, the value of receiver `expression`, passed by address when
    /// `wanted`: the lowering's `materialize_operand` of a temporary no
    /// storage holds, in a hidden `$mat_r<N>` slot passed as its reference.
    fn addressed_value(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        value: Value,
        wanted: Option<Address>,
    ) -> Result<Value, EmitError> {
        match wanted.map(|wanted| wanted.mutability) {
            None => Ok(value),
            Some(Mutability::Immutable) => {
                let Some(ty) = self.value_tys.get(&value).cloned().or_else(|| {
                    self.tables
                        .expression(expression.node)
                        .and_then(|node| node.ty.clone())
                }) else {
                    return Ok(value);
                };
                if matches!(ty.kind(), TyKind::Ref(_) | TyKind::Overload(_))
                    || !crate::conversions::owned_temporary(ctx, value, Some(&ty))
                {
                    return Ok(value);
                }
                self.materialize_in_slot(ctx, expression, value, &ty)
            }
            Some(_) => self.refuse("receiver.materialized_mut"),
        }
    }

    /// The node receiver `receiver` computes under the uses over it, and
    /// those uses: whether the check copies it, and whether it reads it by
    /// value. A borrow, a load with no copy, a consume, an assertion, and
    /// a `rebind` over it are refused.
    fn receiver_core<'e>(
        &self,
        receiver: &'e HirExpr,
    ) -> Result<(&'e HirExpr, ReceiverUses), EmitError> {
        let mut expression = receiver;
        let mut uses = ReceiverUses::default();
        let mut read = None;
        loop {
            let Some(node) = self.tables.expression(expression.node) else {
                return self.refuse("expr.unchecked");
            };
            let CheckedOp::Implicit { op, .. } = &node.op else {
                break;
            };
            match op {
                ImplicitOp::Copy => uses.copy = true,
                ImplicitOp::Read { by_address, .. } => {
                    read = read.or(Some(!*by_address));
                }
                ImplicitOp::Retain => {}
                ImplicitOp::Borrow { .. } => return self.refuse("receiver.borrow"),
                ImplicitOp::LoadNoCopy => return self.refuse("receiver.load_no_copy"),
                ImplicitOp::Consume { .. } => return self.refuse("method.consuming"),
                ImplicitOp::ParamAssert { .. } => return self.refuse("receiver.assert"),
                ImplicitOp::Rebind { .. } => return self.refuse("receiver.rebind"),
                _ => break,
            }
            let Some(operand) = expression.children.first() else {
                return self.refuse("expr.unchecked");
            };
            expression = operand;
        }
        uses.by_value = read == Some(true);
        Ok((expression, uses))
    }

    /// Whether `receiver`, under the uses over it, is a type rather than a
    /// value, as the lowering's `type_receiver_name` decides: a bracket
    /// over a type, `type_of(operand)`, or a name the check bound to
    /// nothing that is no binder of the enclosing declaration.
    fn type_receiver(&self, receiver: &HirExpr) -> bool {
        let receiver = self.handled(receiver);
        let Some(node) = self.tables.expression(receiver.node) else {
            return false;
        };
        match &node.op {
            CheckedOp::Call { name, .. } if name == "type_of" => node
                .ty
                .as_ref()
                .and_then(mojito_types::types::nominal_parts)
                .is_some(),
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. } => receiver
                .children
                .first()
                .is_some_and(|base| self.type_receiver(base)),
            CheckedOp::Identifier(name, _) => {
                node.binding.is_none()
                    && !self
                        .binders
                        .values
                        .iter()
                        .any(|(binder, _)| binder.name.as_ref() == name.as_str())
            }
            _ => false,
        }
    }

    /// Whether name node `node` reads a compile-time binding's value, a
    /// value the elaborator folds rather than a place: a binder of the
    /// enclosing declaration, or a `comptime for` variable or `comptime`
    /// value binding in scope.
    fn comptime_name(&self, node: &CheckedExpr) -> bool {
        let CheckedOp::Identifier(name, _) = &node.op else {
            return false;
        };
        self.binders
            .values
            .iter()
            .any(|(binder, _)| binder.name.as_ref() == name.as_str())
            || node.binding.is_some_and(|binding| {
                self.binders
                    .loop_bindings
                    .iter()
                    .any(|(owner, _)| *owner == binding)
                    || self.binders.comptime_value(binding).is_some()
            })
    }
}

/// How a method takes its receiver by address: as mutable as
/// `mutability` and the place allow, and, for a `ref self` the call does
/// not write through (`lend_immutably`), a mutable reference typed
/// immutable, as `call_resolved_methods`' `lend_immutably` retypes it.
#[derive(Clone)]
struct Address {
    mutability: Mutability,
    lend_immutably: bool,
}

/// `handle`, a reference to a receiver, typed immutable when the call
/// lends it immutably and it is mutable.
fn lent(handle: Ty, lend_immutably: bool) -> Ty {
    match handle.kind() {
        TyKind::Ref(reference) if lend_immutably && reference.mutability == Mutability::Mutable => {
            let mut reference = reference.clone();
            reference.mutability = Mutability::Immutable;
            Ty::new(TyKind::Ref(reference))
        }
        _ => handle,
    }
}

/// The uses over a method call's receiver: whether the check copies it,
/// and whether it reads it by value, its type proven register-passable.
#[derive(Clone, Copy, Default)]
struct ReceiverUses {
    copy: bool,
    by_value: bool,
}

/// Whether the call bound by `contract` writes through its receiver, as
/// the lowering's `receiver_writes` decides: a `mut`, `ref`, `var`, or
/// `deinit` effective receiver convention.
const fn receiver_writes(contract: &CheckedCallContract) -> bool {
    matches!(
        contract.receiver_convention,
        Some(ArgConvention::Mut | ArgConvention::Ref | ArgConvention::Var | ArgConvention::Deinit)
    )
}

/// The type a receiver of type `ty` is a value of, through any reference.
fn receiver_ty(ty: &Ty) -> &Ty {
    match ty.kind() {
        TyKind::Ref(reference) => &reference.referent,
        _ => ty,
    }
}
