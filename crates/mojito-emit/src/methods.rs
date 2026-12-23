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
//! a hidden `$view_recv_r<N>` slot holding them; a temporary the check
//! materialized is held in its owner's slot, and a `rebind` over a
//! receiver rebinds its place or its value. An owned `var` receiver is
//! the owned operand an owned argument is, and a `deinit` one the
//! storage the call consumes, its `DeinitMem` operand, or the value moved
//! out of it when register-passable; a field the check copies for a `var`
//! one, its read, copied when a struct other than `SIMD`. A static
//! method's call, on a type or through a value whose receiver the check
//! elided, is the call of the declared function, the instance the spelled
//! type names carried beside.
//!
//! A call through a trait bound is the `kgen.call_param` of the
//! requirement's `#kgen.get_witness`, as upstream's `emitCall` emits it at
//! the call site, its witness found by the rule the lowering's
//! `call_witnesses` shares ([`mojito_ir::call_contract::method_witness`]);
//! an initializer witness's construction (`T()`, `T(copy=x)`) is one with
//! no receiver ([`Emitter::initializer_witness_call`]). A membership test
//! over a nominal container is the call of its `__contains__`, negated for
//! `not in`; an integer literal's `__mlir_index__` is its `Int`'s storage
//! cast to `index`. A truthiness test's `x.__bool__()` is the call of the
//! `__bool__` the check recorded, its receiver built as any method's
//! ([`Emitter::bool_call`]). A `def(...)` bound's `__call__`, an
//! unresolved call, and a receiver no slice builds yet are refused by
//! label.

use pliron::context::Context;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::value::Value;

use mojito_ast::ast::{ArgConvention, PrefixOp};
use mojito_checked::checked::{
    CheckedCallContract, CheckedConstruction, CheckedExpr, CheckedKwArg, CheckedNodeId, CheckedOp,
    CheckedTruthinessCall, ImplicitOp, VariantOp,
};
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::func::import_generator;
use mojito_dialect::kgen::types::NoneType;
use mojito_dialect::mojito::aggregate::FieldGetOp;
use mojito_dialect::mojito::call::{
    CallParamAttr, OptionalConvention, PayloadParamArg, PayloadResultAdapter, import_spread,
};
use mojito_dialect::pop::scalar::CastToBuiltinOp;
use mojito_dialect::types::{import_ty_args, import_type};
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::call_bindings::{
    OperandBinding, lends_receiver_immutably, passes_receiver, reads_receiver_by_value,
    receiver_by_address,
};
use mojito_ir::call_contract::method_witness;
use mojito_ir::call_defaults::DefaultBindings;
use mojito_ir::call_shape::{ShapedCallee, resolve_callee};
use mojito_ir::move_lattice::owns_droppable_storage;
use mojito_ir::origin_loans::anchors_call_arguments;
use mojito_ir::slots::VIEW_RECEIVER_SLOT;
use mojito_ir::value::MirResultAdapter;
use mojito_ir::{
    MirLoan, MirPlace, StoredHandle, place_holds_reference, place_value_ty, stored_handle,
};
use mojito_symbol::symbol::{
    is_trait_dispatch_symbol, requirement_method, specialization_template, split_method_symbol,
};
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::origin::Mutability;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyArg, TyKind, builtin_copy_is_value_read, simd_storage};

use crate::calls::{
    AwaitedStart, CallSetup, CallTail, CallTarget, FunctionCall, child, raise_conversion,
    unnamed_param_args, written,
};
use crate::conversions::fresh_temporary;
use crate::defaults::FilledCall;
use crate::emitter::{EmitError, Emitter};
use crate::exprs::Uses;
use crate::loans::CalledOn;
use crate::write_backs::write_back;

impl<'a> Emitter<'a> {
    /// Method call `node`, which `expression` evaluates, as the lowering's
    /// `method_call_expr`, or, of a method called at explicit compile-time
    /// parameters (`recv.m[P](args)`), its `parameterized_method_call`,
    /// builds it: a built-in copyable value's `copy()`
    /// is its receiver's value; any other is the call of the method the
    /// check resolved on its receiver ([`Self::member_call`]), a static
    /// method's on a type ([`Self::static_method_call`]) or through a
    /// value whose receiver the check elided
    /// ([`Self::elided_receiver_call`]); an initializer witness's
    /// construction is its witness's call
    /// ([`Self::initializer_witness_call`]), and an integer literal's
    /// `__mlir_index__` its `Int`'s storage cast to `index`
    /// ([`Self::literal_index`]). Keyword arguments are passed at the
    /// parameters they name.
    pub fn method_call(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        self.method_call_returning(ctx, expression, node, None)
    }

    /// [`Self::method_call`], the call of a method the check resolved on
    /// its receiver typed `result` when given, else as the node: a method
    /// returning a reference ([`Emitter::reference_handle`]) yields the
    /// `!lit.ref` its result convention returns, of which the node's value
    /// is the referent. A static method's reference result is refused
    /// (`call.reference_result`). A call at explicit parameters names them
    /// beside its operands, unless the check selected a per-call clone,
    /// which has baked them and declares none.
    pub fn method_call_returning(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        result: Option<Ty>,
    ) -> Result<Value, EmitError> {
        let Some((args, kwargs)) = node.op.call_arguments() else {
            return self.refuse("expr.MethodCall");
        };
        let Some(receiver) = self.method_receiver(expression, node) else {
            return self.refuse("call.operand");
        };
        let CheckedOp::MethodCall { method, .. } = &node.op else {
            return self.parameterized_method_call(
                ctx,
                (expression, node),
                receiver,
                (args, kwargs),
                result,
            );
        };
        if node
            .op
            .callee()
            .and_then(|callee| callee.construction.as_deref())
            .is_some_and(|construction| matches!(construction, CheckedConstruction::Initializer(_)))
        {
            return self.initializer_witness_call(ctx, expression, node);
        }
        let receiver_ty = self
            .tables
            .expression(self.handled(receiver).node)
            .and_then(|node| node.ty.clone());
        if args.is_empty() && kwargs.is_empty() {
            if method == "__mlir_index__" && receiver_ty.as_ref().is_some_and(Ty::is_int_literal) {
                return self.literal_index(ctx, receiver, &node.location());
            }
            if method == "copy"
                && receiver_ty
                    .as_ref()
                    .is_some_and(|ty| builtin_copy_is_value_read(ty.kind()))
            {
                let uses = Uses {
                    copy: self.copies_value(receiver),
                    ..Uses::default()
                };
                return self.operand(ctx, self.handled(receiver), uses);
            }
        }
        if let Some(type_name) = self.type_receiver(receiver) {
            let target = node
                .op
                .callable_target()
                .map_or_else(|| format!("{type_name}.{method}"), str::to_string);
            let served = split_method_symbol(&target)
                .is_some_and(|(_, method)| specialization_template(method).is_none());
            let arguments = if served {
                instantiated_args(node)
            } else {
                Vec::new()
            };
            return self.static_method_call(
                ctx,
                (expression, node),
                receiver,
                (args, kwargs),
                (&target, arguments, Vec::new()),
                result,
            );
        }
        if let Some(contract) = node
            .op
            .selected_call()
            .filter(|contract| contract.receiver_elided)
        {
            return self.elided_receiver_call(
                ctx,
                (expression, node),
                (receiver, contract),
                (args, kwargs),
                result,
            );
        }
        self.member_call(ctx, (expression, node), (receiver, args), (false, result))
    }

    /// The receiver method call `node`, which `expression` evaluates, is
    /// spelled on, a type for a static method's: its object, or the object
    /// of the member a call at explicit compile-time parameters invokes.
    /// `None` for any other node.
    pub fn method_receiver<'e>(
        &self,
        expression: &'e HirExpr,
        node: &CheckedExpr,
    ) -> Option<&'e HirExpr> {
        let receiver = self.tables.method_receiver(&node.op)?;
        match &node.op {
            CheckedOp::Invoke { callee, .. } => {
                child(self.handled(child(expression, *callee)?), receiver)
            }
            _ => child(expression, receiver),
        }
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
                self.member_call(ctx, (expression, node), (operand, &[]), (false, None))
            }
            (CheckedOp::Infix(_, _, right, ..), [left, _]) => {
                self.member_call(ctx, (expression, node), (left, &[*right]), (false, None))
            }
            (CheckedOp::Reflected(op, left, ..), [_, right])
                if op.right_operand_dunder().is_some() =>
            {
                self.member_call(ctx, (expression, node), (right, &[*left]), (true, None))
            }
            (CheckedOp::Reflected(_, _, right, ..), [left, _]) => {
                self.member_call(ctx, (expression, node), (left, &[*right]), (false, None))
            }
            _ => self.refuse("operator.dunder"),
        }
    }

    /// The call `node`, which `expression` evaluates, of the method the
    /// check resolved on `receiver` over `args` and its keyword arguments,
    /// as the lowering's `ordinary_method_call`, `reflected_operator_call`,
    /// and `emit_method_call` build it, `call_resolved_methods` names it,
    /// and its argument fill places it: the receiver, read at the call's
    /// setup when the method reads it by value, the arguments in source
    /// order, a reflected operator's before its receiver, each keyword
    /// operand passed at the parameter it names, and each default the call
    /// leaves out built right before the call op, the collectors of a
    /// variadic callee's `**kwargs` and `*args` after them
    /// ([`Self::place_method_operands`], [`Emitter::filled_defaults`],
    /// [`Emitter::written_collectors`]), after the interior invalidations
    /// the receiver's evaluation and the call make; and the call over the
    /// receiver and the arguments, its error region after it when it
    /// raises: the `kgen.call` of a declared method, or, through a trait
    /// bound, the `kgen.call_param` of its witness
    /// ([`Self::witness_target`]), as upstream's `emitCall` picks the op at
    /// the call site; its result typed `result` when given.
    fn member_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        (receiver, args): (&HirExpr, &[CheckedNodeId]),
        (reflected, result): (bool, Option<Ty>),
    ) -> Result<Value, EmitError> {
        let Some(contract) = node.op.selected_call() else {
            return self.refuse("method.unresolved");
        };
        let target = self.method_target(node)?;
        self.refuse_call_shapes(node, result.as_ref())?;
        let keywords = node
            .op
            .call_arguments()
            .map_or(&[][..], |(_, keywords)| keywords);
        let arguments = if contract.param_decls.is_empty() {
            Vec::new()
        } else {
            instantiated_args(node)
        };
        let (filled, collects) =
            self.place_method_operands(&target, receiver, contract, (args, keywords), &arguments)?;
        let lends_immutably = self.method_lends(
            &target,
            contract,
            (filled.placed.len(), filled.collected.is_some()),
        )?;
        let by_value = reads_receiver_by_value(Some(contract));
        let anchors = std::mem::replace(&mut self.anchors_allowed, anchors_call_arguments(node));
        let mut setup = CallSetup::default();
        let segments = collects
            .as_ref()
            .and_then(|(callee, _)| self.concatenates(args, &filled, *callee));
        let positional = (args, segments);
        let built = if reflected {
            self.call_operands_into(ctx, (expression, node), positional, &mut setup)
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
                    self.call_operands_into(ctx, (expression, node), positional, &mut setup)?;
                Ok((receiver, operands))
            })
        };
        self.anchors_allowed = anchors;
        let (receiver_value, mut operands) = built?;
        operands.extend(self.keyword_operands(
            ctx,
            (expression, node),
            (keywords, false),
            &mut setup,
        )?);
        self.close_setup(ctx, node, setup);
        let written = written(args, keywords);
        let placed: Vec<Option<CheckedNodeId>> = filled.operands(
            &written.iter().copied().map(Some).collect::<Vec<_>>(),
            &vec![None; filled.built()],
        );
        let Some(ty) = result.or_else(|| node.ty.clone()) else {
            return self.refuse("expr.untyped");
        };
        let spread = filled.collector_position();
        let direct = matches!(target, MethodCallee::Direct(_));
        let mut target = self.method_call_target(
            ctx,
            (contract, &arguments),
            target,
            (receiver_value, filled.placed.len(), spread),
            &ty,
        )?;
        target.set_param_args(method_param_args(node));
        let location = node.location();
        let dest = self.fresh(&location, None);
        self.invalidate_argument(ctx, receiver)?;
        self.call_invalidations(ctx, expression, node, &written)?;
        let raised = contract.raises.as_ref().or(node.effects.raises.as_ref());
        let edge = self.raise_edge(ctx, (raised, raise_conversion(node)), &location)?;
        let roots =
            self.transfer_roots(expression, node, Some(CalledOn::Operand(receiver)), &placed)?;
        self.called.insert(node.id);
        self.call_sites.insert(location.clone().without_syntax());
        let mut defaults = self.filled_defaults(ctx, &filled.defaults, &location)?;
        let collector = if let Some((callee, bindings)) = &collects {
            self.written_collectors(
                ctx,
                (&written, &operands),
                (keywords, &mut defaults),
                (&filled, &callee.shape(), bindings),
                // A declared method's `kgen.call` passes its receiver as
                // operand 0; a witness's call carries it apart.
                (&location, usize::from(direct)),
            )?
        } else {
            None
        };
        let operands = std::iter::once(receiver_value)
            .chain(filled.operands(&operands, &defaults))
            .collect();
        let captures = self.call_captures(ctx, expression, node, &written)?;
        self.collecting_call_op(
            ctx,
            (target, operands, collector),
            (dest, ty),
            CallTail {
                edge: edge.as_ref(),
                transfers: Some((node, &roots)),
                captures,
            },
        )
    }

    /// The order a method call of `target` on `receiver`, bound by
    /// `contract`, at compile-time arguments `arguments`, passes its
    /// written operands in, its positional `args` then its `keywords`, by
    /// their indexes among them, and the defaults it fills
    /// ([`Emitter::place_filled`]): against the declared method, the trait
    /// member a requirement with a body dispatches to, or the requirement
    /// the bound declares ([`mojito_ir::call_shape::resolve_callee`]), as
    /// the lowering's fill places it; with, for a call building a collector of its
    /// callee's `*args` or `**kwargs`, that callee and the bindings the
    /// collector closes over ([`Emitter::written_collectors`]). A call
    /// without keywords of a callee that does not resolve passes them as
    /// written; one with keywords is refused (`call.keywords`).
    fn place_method_operands(
        &self,
        target: &MethodCallee,
        receiver: &HirExpr,
        contract: &CheckedCallContract,
        (args, keywords): (&[CheckedNodeId], &[CheckedKwArg]),
        arguments: &[TyArg],
    ) -> Result<(FilledCall, Option<(ShapedCallee<'a>, DefaultBindings)>), EmitError> {
        let (MethodCallee::Direct(name) | MethodCallee::Bound(name)) = target;
        let receiver_ty = self
            .tables
            .expression(self.handled(receiver).node)
            .and_then(|node| node.ty.as_ref());
        let Some((resolved, callee)) = resolve_callee(
            name,
            receiver_ty,
            contract.refined_bound.as_deref(),
            self.declarations,
        ) else {
            return if keywords.is_empty() {
                Ok((FilledCall::as_written((0..args.len()).collect()), None))
            } else {
                self.refuse("call.keywords")
            };
        };
        let bindings = || self.callee_bindings((&resolved, callee), receiver_ty, arguments);
        let filled = self.place_filled_call(callee, bindings, (args.len(), keywords))?;
        let collects = filled.collects().then(|| (callee, bindings()));
        Ok((filled, collects))
    }

    /// Membership test `node`, `value in container` or, when `negated`,
    /// `value not in container`, over a nominal container, which
    /// `expression` evaluates, as the lowering's `contains_call` builds
    /// it: the argument, its setup closed at once, then the receiver, the
    /// interior invalidations the receiver's evaluation and the call make,
    /// and the call of the container's `__contains__` the check resolved
    /// ([`Self::method_call_target`]), with no transfers, its error region
    /// after it when it raises, then, for `not in`, its negation.
    pub fn contains_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        container: &HirExpr,
        negated: bool,
    ) -> Result<Value, EmitError> {
        let CheckedOp::Infix(_, value, ..) = &node.op else {
            return self.refuse("operator.contains");
        };
        let Some(contract) = node.op.selected_call() else {
            return self.refuse("method.unresolved");
        };
        let target = self.method_target(node)?;
        self.refuse_call_shapes(node, None)?;
        let lends_immutably = self.method_lends(&target, contract, (1, false))?;
        let anchors = std::mem::replace(&mut self.anchors_allowed, anchors_call_arguments(node));
        let mut setup = CallSetup::default();
        let operands =
            self.call_operands_into(ctx, (expression, node), (&[*value], None), &mut setup);
        self.anchors_allowed = anchors;
        let operands = operands?;
        self.close_setup(ctx, node, setup);
        let receiver_value = self.receiver(ctx, contract, container, lends_immutably)?;
        let target = self.method_call_target(
            ctx,
            (contract, &instantiated_args(node)),
            target,
            (receiver_value, 1, None),
            &Ty::bool(),
        )?;
        let location = node.location();
        let dest = self.fresh(&location, None);
        self.invalidate_argument(ctx, container)?;
        self.call_invalidations(ctx, expression, node, &[*value])?;
        let raised = contract.raises.as_ref().or(node.effects.raises.as_ref());
        let edge = self.raise_edge(ctx, (raised, raise_conversion(node)), &location)?;
        self.called.insert(node.id);
        self.call_sites.insert(location.clone().without_syntax());
        let operands = std::iter::once(receiver_value).chain(operands).collect();
        let captures = self.call_captures(ctx, expression, node, &[*value])?;
        let contains = self.call_op(
            ctx,
            target,
            operands,
            (dest, Ty::bool()),
            CallTail {
                edge: edge.as_ref(),
                transfers: None,
                captures,
            },
        )?;
        if negated {
            return self.unary(ctx, node, (PrefixOp::Not, contains), &Ty::bool());
        }
        Ok(contains)
    }

    /// The method `node` calls on its receiver, as `call_resolved_methods`
    /// and `call_witnesses` name it: its resolved symbol, a declared
    /// method that takes its receiver, or a requirement's dispatch symbol,
    /// called through a bound. An unresolved call, a receiverless method,
    /// and an undeclared one are refused.
    pub fn method_target(&self, node: &CheckedExpr) -> Result<MethodCallee, EmitError> {
        let Some(target) = node.op.callable_target() else {
            return self.refuse("method.unresolved");
        };
        self.method_callee(target)
    }

    /// The method a call resolved to `target` calls on its receiver
    /// ([`Self::method_target`]): a declared method that takes its
    /// receiver, or a requirement's dispatch symbol, called through a
    /// bound. A receiverless method and an undeclared one are refused.
    pub fn method_callee(&self, target: &str) -> Result<MethodCallee, EmitError> {
        if is_trait_dispatch_symbol(target) {
            return Ok(MethodCallee::Bound(target.to_string()));
        }
        match self.declarations.function(target) {
            Some(declaration) if passes_receiver(declaration) => {
                Ok(MethodCallee::Direct(target.to_string()))
            }
            Some(_) => self.refuse("method.receiverless"),
            None => self.refuse("call.undeclared"),
        }
    }

    /// The receiver `receiver` of call `node`, bound by `contract`, as the
    /// lowering's `lower_setup_receiver` and `lower_open_setup_receiver`
    /// lower it ([`Self::receiver`]): an owned `var` one as the owned call
    /// operand an owned argument is, as `lower_method_receiver` takes it,
    /// and a field the check copies for it as `copy_consuming_receiver`
    /// copies it ([`Self::field_copy`]);
    /// read at `setup`, before the arguments' reads, when the method reads
    /// it `by_value` and it is a place no reference reaches, or, from
    /// after its slot's loans, a reference result the setup reads
    /// ([`Self::setup_reference`]); its forward out of a call-result slot
    /// when it ends in one; any other where written.
    pub fn setup_receiver(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        receiver: &HirExpr,
        (setup, by_value, lends_immutably): (&mut CallSetup, bool, bool),
    ) -> Result<Value, EmitError> {
        if contract.receiver_convention == Some(ArgConvention::Var) {
            if let Some(copy_node) = self.tables.expression(receiver.node).filter(|node| {
                matches!(
                    node.op,
                    CheckedOp::Implicit {
                        op: ImplicitOp::Copy,
                        ..
                    }
                )
            }) && let Some(source) = self.copied_field(receiver)
            {
                return self.field_copy(ctx, source, copy_node);
            }
            // `^` over a temporary transfers nothing: the owned receiver is
            // the temporary itself.
            let transferred = self.handled(receiver);
            let taken = match (
                self.tables
                    .expression(transferred.node)
                    .map(|node| &node.op),
                transferred.children.first(),
            ) {
                (Some(CheckedOp::Transfer { .. }), Some(inner))
                    if self
                        .tables
                        .expression(self.handled(inner).node)
                        .is_some_and(fresh_temporary) =>
                {
                    inner
                }
                _ => receiver,
            };
            return self.call_operand(ctx, setup, taken, Some(OperandBinding::Owned));
        }
        self.store_walrus_root(ctx, receiver)?;
        let tail = self.block().deref(ctx).get_tail();
        let awaited = self.written_back(receiver).or_else(|| {
            by_value
                .then(|| self.setup_reference(receiver, None))
                .flatten()
        });
        let (value, start) = match awaited {
            Some(call) => self.awaiting_setup(call, |this| {
                this.receiver(ctx, contract, receiver, lends_immutably)
            })?,
            None => (
                self.receiver(ctx, contract, receiver, lends_immutably)?,
                AwaitedStart::Unbuilt,
            ),
        };
        match start {
            AwaitedStart::Head => setup.defer_first(self, ctx, None, true),
            AwaitedStart::After(after) => setup.defer_first(self, ctx, Some(after), true),
            AwaitedStart::Unbuilt if by_value => {
                let read = self.call_setup_read(receiver);
                setup.defer_first(self, ctx, tail, read);
            }
            AwaitedStart::Unbuilt => {}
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
    /// hidden `$mat_r<N>` slot; a temporary the check materialized, its
    /// owner's slot; a field of an expression temporary or of a value
    /// walrus, its value; a
    /// `rebind`'s receiver ([`Self::rebound_receiver`]); a `^` lending its
    /// place to a reading method, its operand's; a `deinit` receiver,
    /// what the call consumes ([`Self::consuming_receiver`]). A copy under
    /// a convention that does not consume, and a receiver no slice builds
    /// yet, are refused.
    pub fn receiver(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        receiver: &HirExpr,
        lends_immutably: bool,
    ) -> Result<Value, EmitError> {
        match contract.receiver_convention {
            Some(ArgConvention::Deinit) => return self.consuming_receiver(ctx, receiver),
            Some(ArgConvention::Var) => return self.refuse("method.consuming"),
            _ => {}
        }
        let (core, uses) = self.receiver_core(receiver)?;
        if uses.copy {
            return self.refuse("receiver.copy");
        }
        let Some(core_node) = self.tables.expression(core.node) else {
            return self.refuse("expr.unchecked");
        };
        let wanted = receiver_by_address(contract, uses.by_value).map(|mutability| Address {
            mutability,
            lend_immutably: lends_immutably,
        });
        let location = core_node.location();
        if let Some(rebind) = uses.rebind {
            return self.rebound_receiver(
                ctx,
                (core, core_node),
                (rebind, uses.borrowed == Some(true)),
                wanted,
            );
        }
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
            _ if self.takes_ops(core) => {
                let place = self.lvalue(ctx, core)?;
                self.place_receiver(ctx, &place, (&location, core_node), wanted)
            }
            CheckedOp::Identifier(..)
            | CheckedOp::Member { .. }
            | CheckedOp::Variant {
                op: VariantOp::Project { .. } | VariantOp::Get { .. },
                ..
            } => {
                if self.reaches_reference_result(core) {
                    let place = self.lvalue(ctx, core)?;
                    return self.place_receiver(ctx, &place, (&location, core_node), wanted);
                }
                if self.rooted_at_unstored(core) {
                    let place = self.lvalue(ctx, core)?;
                    return self.place_receiver(ctx, &place, (&location, core_node), wanted);
                }
                if self.rooted_at_value_walrus(core) {
                    let value = self.value(ctx, core)?;
                    return self.addressed_value(ctx, core, value, wanted);
                }
                if self.rooted_at_temporary(core) {
                    if wanted.is_some() {
                        let at = Some(location.clone());
                        let place = self.at(at, |this| this.lvalue(ctx, core))?;
                        return self.place_receiver(ctx, &place, (&location, core_node), wanted);
                    }
                    let value = self.value(ctx, core)?;
                    return self.addressed_value(ctx, core, value, wanted);
                }
                let place = self.place(core)?;
                self.place_receiver(ctx, &place, (&location, core_node), wanted)
            }
            CheckedOp::Implicit {
                op: ImplicitOp::MaterializeTemporary(temporary),
                ..
            } => {
                let inner = self.handled(core);
                let value = self.value(ctx, inner)?;
                let slot = self.materialized_slot(ctx, (inner, value), *temporary, &location)?;
                if self
                    .value_tys
                    .get(&value)
                    .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)))
                {
                    return Ok(value);
                }
                let place = self.hidden_place(slot)?;
                self.place_receiver(ctx, &place, (&location, core_node), wanted)
            }
            CheckedOp::Implicit {
                op: ImplicitOp::ReadReference { .. },
                ..
            } => {
                let place =
                    self.reference_result_place(ctx, core, (false, uses.borrowed == Some(true)))?;
                self.place_receiver(ctx, &place, (&location, core_node), wanted)
            }
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if write_back(core_node).is_some() =>
            {
                let place = self.lvalue(ctx, core)?;
                self.place_receiver(ctx, &place, (&location, core_node), wanted)
            }
            CheckedOp::Transfer { .. } if uses.in_place => match core.children.first() {
                Some(operand) => self.receiver(ctx, contract, operand, lends_immutably),
                None => self.refuse("expr.unchecked"),
            },
            CheckedOp::Transfer { .. } => self.refuse("receiver.transfer"),
            _ => self.temporary_receiver(ctx, (core, core_node), (receiver, true), wanted),
        }
    }

    /// The receiver the place `place`, at `location` for node `node`,
    /// passes, as [`Self::receiver`] passes a place: its reference, as
    /// mutable as `wanted`, when the call takes it by address, else its
    /// read.
    pub fn receiver_of_place(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
        (location, node): (&SourceSpan, &CheckedExpr),
        wanted: Option<Mutability>,
    ) -> Result<Value, EmitError> {
        let wanted = wanted.map(|mutability| Address {
            mutability,
            lend_immutably: false,
        });
        self.place_receiver(ctx, place, (location, node), wanted)
    }

    /// The receiver `receiver` the setter `setter` of an augmented
    /// subscript store takes, its getter having taken it as `raw`, read
    /// from `place`, as the lowering's `setter_receiver` builds it: the
    /// place's reference afresh when the setter takes it by address, else
    /// `raw` read again from its place when the getter may have rebound it
    /// (`getter_mutates`) or `raw` is a reference, else `raw` itself.
    pub fn setter_receiver(
        &mut self,
        ctx: &mut Context,
        setter: &CheckedCallContract,
        receiver: &HirExpr,
        (raw, place): (Value, Option<&MirPlace>),
        getter_mutates: bool,
    ) -> Result<Value, EmitError> {
        let (_, uses) = self.receiver_core(receiver)?;
        let Some(node) = self.tables.expression(receiver.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        if let Some(place) = place.filter(|place| place.ty.is_some())
            && let Some(mutability) = receiver_by_address(setter, uses.by_value)
        {
            let wanted = Address {
                mutability,
                lend_immutably: false,
            };
            return self.place_receiver(ctx, place, (&location, node), Some(wanted));
        }
        let reload = getter_mutates
            || self
                .value_tys
                .get(&raw)
                .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)));
        match place.filter(|_| reload) {
            Some(place) => self.reload(ctx, place, &location),
            None => Ok(raw),
        }
    }

    /// Whether a call of `target`, bound by `contract`, over `count`
    /// arguments lends its receiver immutably: a declared method's `ref
    /// self` the call does not write through, as `call_resolved_methods`'
    /// `lend_immutably` retypes it; never a call through a bound, which
    /// `call_witnesses` leaves as it is. A declared method that is
    /// variadic where the call `collects` no `*args`, given fewer
    /// arguments than its layout holds, which the placement filling every
    /// default and `**kwargs` rules out, or returning a reference
    /// its contract adapts is refused.
    pub fn method_lends(
        &self,
        target: &MethodCallee,
        contract: &CheckedCallContract,
        (count, collects): (usize, bool),
    ) -> Result<bool, EmitError> {
        let MethodCallee::Direct(symbol) = target else {
            return Ok(false);
        };
        let Some(declaration) = self.declarations.function(symbol) else {
            return self.refuse("call.undeclared");
        };
        if declaration.variadic.is_some() && !collects {
            return self.refuse("call.variadic");
        }
        if count < declaration.call_layout().len() {
            return self.refuse("call.omitted");
        }
        if declaration.returns_reference && contract.result_adapter.is_some() {
            return self.refuse("method.result_adapter");
        }
        Ok(lends_receiver_immutably(
            declaration,
            receiver_writes(contract),
        ))
    }

    /// What a call bound by `contract` of `target` on `receiver` over
    /// `count` arguments, its `*args` collector at `spread` among them
    /// when it passes one, typed `ty`, calls, at `arguments`, the
    /// compile-time arguments the check solved, when the callee declares
    /// parameters: a declared method's `kgen.call`, or the
    /// `kgen.call_param` of a requirement's witness
    /// ([`Self::witness_target`]).
    pub fn method_call_target(
        &self,
        ctx: &Context,
        (contract, arguments): (&CheckedCallContract, &[TyArg]),
        target: MethodCallee,
        (receiver, count, spread): (Value, usize, Option<usize>),
        ty: &Ty,
    ) -> Result<CallTarget, EmitError> {
        let arguments = if contract.param_decls.is_empty() {
            &[]
        } else {
            arguments
        };
        match target {
            MethodCallee::Direct(symbol) => Ok(CallTarget::function(
                self.callee_symbol(ctx, &symbol, arguments)?,
            )),
            MethodCallee::Bound(dispatch) => self.witness_target(
                ctx,
                contract,
                (receiver, &dispatch),
                (count, spread, arguments),
                ty,
            ),
        }
    }

    /// The truthiness test `truthiness` of `operand`, node `node`, the
    /// call `operand.__bool__()` the check recorded, as the lowering's
    /// `truthiness_test` builds it over `truthiness_operand`'s receiver:
    /// a name a reference reaches, or one read by value whose type is no
    /// aggregate (`if v:` over a `SIMD`), read as a `read` argument is
    /// ([`Self::place_read`]), any other receiver built as any method's
    /// ([`Self::receiver`]), then the call ([`Self::bool_call_on`]).
    pub fn bool_call(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        truthiness: &CheckedTruthinessCall,
        operand: &HirExpr,
    ) -> Result<Value, EmitError> {
        let contract = &*truthiness.call;
        let by_value = self.tables.expression(operand.node).is_some_and(|node| {
            matches!(
                node.op,
                CheckedOp::Implicit {
                    op: ImplicitOp::Read {
                        by_address: false,
                        ..
                    },
                    ..
                }
            )
        });
        let callee = self.method_callee(&contract.target)?;
        let lends_immutably = self.method_lends(&callee, contract, (0, false))?;
        let location = self
            .tables
            .expression(self.tables.held(operand.node))
            .map_or_else(|| node.location(), CheckedExpr::location);
        let by_address = receiver_by_address(contract, by_value);
        let named = match by_address {
            None => self.value_name(operand),
            Some(Mutability::Immutable) => self.reached_name(operand),
            Some(_) => None,
        };
        let receiver = match named {
            Some(read) => {
                let by_address = by_address.is_some();
                let bound = (by_address, Some(by_address));
                let mut setup = CallSetup::default();
                let receiver = self.place_read(ctx, &mut setup, (operand, read), bound)?;
                setup.close(self, ctx);
                receiver
            }
            None => self.receiver(ctx, contract, operand, lends_immutably)?,
        };
        self.bool_call_on(ctx, truthiness, (callee, receiver), &location)
    }

    /// The call `truthiness` records of `callee`, the tested operand's
    /// `__bool__`, on `receiver`, already built, as `truthiness_test`
    /// builds it: its result typed `Bool` and numbered at `location`, then
    /// its error region when it raises, converting its error as the check
    /// recorded, with no transfers.
    pub fn bool_call_on(
        &mut self,
        ctx: &mut Context,
        truthiness: &CheckedTruthinessCall,
        (callee, receiver): (MethodCallee, Value),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let contract = &*truthiness.call;
        let target = self.method_call_target(
            ctx,
            (contract, &truthiness.instantiated_args),
            callee,
            (receiver, 0, None),
            &Ty::bool(),
        )?;
        let dest = self.fresh(location, None);
        let edge = self.raise_edge(
            ctx,
            (
                contract.raises.as_ref(),
                truthiness.raise_conversion.as_deref(),
            ),
            location,
        )?;
        self.call_op(
            ctx,
            target,
            vec![receiver],
            (dest, Ty::bool()),
            (edge.as_ref(), None),
        )
    }

    /// Whether name node `node` reads a compile-time binding's value, a
    /// value the elaborator folds rather than a place: a binder of the
    /// enclosing declaration, or a `comptime for` variable or `comptime`
    /// value binding in scope.
    pub fn comptime_name(&self, node: &CheckedExpr) -> bool {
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
                    || self.thunks.bound_value(binding).is_some()
            })
    }

    /// The struct `receiver`, under the uses over it, names when it is a
    /// type rather than a value, as the lowering's `type_receiver_name`
    /// names it: a bracket's base type name, `type_of(operand)`'s instance,
    /// or a name the check bound to nothing that is no binder of the
    /// enclosing declaration.
    pub fn type_receiver(&self, receiver: &HirExpr) -> Option<String> {
        let receiver = self.handled(receiver);
        let node = self.tables.expression(receiver.node)?;
        match &node.op {
            CheckedOp::Call { name, .. } if name == "type_of" => node
                .ty
                .as_ref()
                .and_then(mojito_types::types::nominal_parts)
                .map(|(name, _)| name.to_string()),
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. } => {
                let base = self.handled(receiver.children.first()?);
                self.type_name(self.tables.expression(base.node)?)
            }
            _ => self.type_name(node),
        }
    }

    /// The `kgen.call_param` of the witness a call bound by `contract`
    /// calls through a trait bound, resolved to `dispatch`, on `receiver`
    /// over `count` arguments, at compile-time arguments `arguments`,
    /// typed `ty`, as `call_witnesses` makes it of the lowering's
    /// `call.method`: the requirement the bound declares, looked up in
    /// the receiver type's conformance
    /// ([`mojito_ir::call_contract::method_witness`]), with the contract's
    /// result adapter, its copy's constructor named as `name_constructors`
    /// names it, and the position `spread` of the `*args` collector among
    /// the arguments, when the call passes one. A `def(...)` bound's
    /// `__call__` and a dispatch symbol no bound declares
    /// (`method.dispatch`), a variadic requirement the call passes no
    /// collector, and fewer arguments than the requirement's layout holds,
    /// which the placement filling every default and `**kwargs` rules out,
    /// are refused.
    fn witness_target(
        &self,
        ctx: &Context,
        contract: &CheckedCallContract,
        (receiver, dispatch): (Value, &str),
        (count, spread, arguments): (usize, Option<usize>, &[TyArg]),
        ty: &Ty,
    ) -> Result<CallTarget, EmitError> {
        let Some(receiver_ty) = self.value_tys.get(&receiver) else {
            return self.refuse("expr.untyped");
        };
        let Some(witness) = method_witness(
            receiver_ty,
            (requirement_method(dispatch), dispatch),
            contract.refined_bound.as_deref(),
            self.declarations,
        ) else {
            return self.refuse("method.dispatch");
        };
        let Some(requirement) = self
            .declarations
            .witness_requirement(&witness.trait_name, &witness.requirement)
        else {
            return self.refuse("method.witness");
        };
        if requirement.variadic.is_some() && spread.is_none() {
            return self.refuse("call.variadic");
        }
        if count < requirement.call_layout().len() {
            return self.refuse("call.omitted");
        }
        let adapter = contract.result_adapter.map(|kind| {
            let mut adapter = MirResultAdapter::new(kind);
            adapter.constructor = self
                .declarations
                .struct_member(ty, "__copyinit__")
                .map(SymbolRef::new);
            adapter
        });
        let gap = CallParamAttr {
            receiver: true,
            refresult: contract.reference_result.is_some(),
            result_adapter: PayloadResultAdapter::import(adapter.as_deref()),
            recv_writes: receiver_writes(contract),
            receiver_convention: OptionalConvention::import(contract.receiver_convention),
            param_decls: import_generator(ctx, &contract.param_decls, NoneType::get(ctx).into())
                .map_err(|error| self.failed(&error))?,
            instantiated_args: import_ty_args(ctx, arguments)
                .map_err(|error| self.failed(&error))?,
            spread: import_spread(spread).map_err(|error| self.failed(&error))?,
            param_args: Vec::new(),
        };
        self.witness_call_target(ctx, &witness, gap)
    }

    /// The call `node`, which `expression` evaluates, of a method on
    /// `receiver` at explicit compile-time parameters, over `args` and
    /// `kwargs`, as the lowering's `parameterized_method_call` builds it: a
    /// static method's on a type ([`Self::static_method_call`]) or through a
    /// value whose receiver the check elided
    /// ([`Self::elided_receiver_call`]), any other on its receiver
    /// ([`Self::member_call`]), each naming the parameters it is given
    /// ([`method_param_args`]); its result typed `result` when given.
    fn parameterized_method_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        receiver: &HirExpr,
        (args, kwargs): (&[CheckedNodeId], &[CheckedKwArg]),
        result: Option<Ty>,
    ) -> Result<Value, EmitError> {
        if self.type_receiver(receiver).is_some() {
            let Some(target) = node.op.callable_target() else {
                return self.refuse("method.unresolved");
            };
            let param_args = method_param_args(node);
            let arguments = if declares_parameters(node) {
                instantiated_args(node)
            } else {
                Vec::new()
            };
            return self.static_method_call(
                ctx,
                (expression, node),
                receiver,
                (args, kwargs),
                (target, arguments, param_args),
                result,
            );
        }
        if let Some(contract) = node
            .op
            .selected_call()
            .filter(|contract| contract.receiver_elided)
        {
            return self.elided_receiver_call(
                ctx,
                (expression, node),
                (receiver, contract),
                (args, kwargs),
                result,
            );
        }
        self.member_call(ctx, (expression, node), (receiver, args), (false, result))
    }

    /// The call `node`, which `expression` evaluates, of static method
    /// `target` on the type `receiver` names, over `args`, as the
    /// lowering's `static_method_call` builds it: a call of the declared
    /// function, the instance the spelled type names carried beside, at
    /// the callee's compile-time `arguments`, none for a per-call clone,
    /// which has baked them, naming `param_args`, the ones it spells; its
    /// result typed `result` when given, a reference result's handle.
    fn static_method_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        receiver: &HirExpr,
        (args, kwargs): (&[CheckedNodeId], &[CheckedKwArg]),
        (target, arguments, param_args): (&str, Vec<TyArg>, Vec<PayloadParamArg>),
        result: Option<Ty>,
    ) -> Result<Value, EmitError> {
        self.refuse_call_shapes(node, result.as_ref())?;
        let call = FunctionCall {
            closure: None,
            keywords: kwargs.to_vec(),
            copies: false,
            arguments,
            param_args,
            receiver: self.static_receiver(receiver),
            result,
            anchors: anchors_call_arguments(node),
            transfers: false,
        };
        self.function_call(ctx, (expression, node), args, target, call)
    }

    /// The call `node`, which `expression` evaluates, of a static method
    /// reached through the value `receiver`, its receiver elided by
    /// `contract`, over `args`, as the lowering's
    /// `lower_elided_receiver_call` builds it: the receiver evaluated for
    /// its effect alone ([`Self::elided_receiver`]), then the call of the
    /// static method, the instance the receiver's type names carried
    /// beside, at the callee's compile-time arguments when it declares
    /// parameters of its own; its result typed `result` when given.
    fn elided_receiver_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        (receiver, contract): (&HirExpr, &CheckedCallContract),
        (args, kwargs): (&[CheckedNodeId], &[CheckedKwArg]),
        result: Option<Ty>,
    ) -> Result<Value, EmitError> {
        self.refuse_call_shapes(node, result.as_ref())?;
        self.elided_receiver(ctx, contract, receiver)?;
        let call = FunctionCall {
            closure: None,
            keywords: kwargs.to_vec(),
            copies: false,
            arguments: if contract.param_decls.is_empty() {
                Vec::new()
            } else {
                instantiated_args(node)
            },
            param_args: method_param_args(node),
            receiver: self.static_receiver(receiver),
            result,
            anchors: anchors_call_arguments(node),
            transfers: false,
        };
        self.function_call(ctx, (expression, node), args, &contract.target, call)
    }

    /// Evaluate `receiver`, the value a static method bound by `contract` is
    /// reached through, for its effect alone: nothing for a name, a field
    /// of one, or a parameter constant, as upstream's call reads none of
    /// them; a temporary's value, held in no slot, unless it carries loans
    /// or is reached through a reference, which is built as any receiver is
    /// ([`Self::receiver`]). A parameter constant the check materialized as
    /// another receiver's storage is still read by nothing here.
    fn elided_receiver(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        receiver: &HirExpr,
    ) -> Result<(), EmitError> {
        let (core, _) = self.receiver_core(receiver)?;
        let Some(node) = self.tables.expression(core.node) else {
            return self.refuse("expr.unchecked");
        };
        let constant = self
            .tables
            .expression(self.handled(core).node)
            .is_some_and(|node| matches!(node.op, CheckedOp::ParamConstant { .. }));
        let placed = !self.reaches_reference_result(core) && !self.rooted_at_temporary(core);
        if constant || self.comptime_name(node) || (placed && self.names_place(core)) {
            return Ok(());
        }
        if placed && fresh_temporary(node) && self.aggregate_borrows(receiver)?.is_empty() {
            self.value(ctx, core)?;
            return Ok(());
        }
        self.receiver(ctx, contract, receiver, false)?;
        Ok(())
    }

    /// The instance a static call's spelled receiver `receiver` names, as
    /// the lowering's `static_receiver` reads it.
    fn static_receiver(&self, receiver: &HirExpr) -> Option<Ty> {
        self.tables
            .expression(self.handled(receiver).node)
            .and_then(CheckedExpr::static_receiver)
    }

    /// The receiver `place` passes, the place of node `node` at
    /// `location`, as the lowering's `lower_call_receiver` loads it and
    /// `address_receiver` turns that load into its reference: the
    /// `lit.ref.load` of the place, typed as the place's value; or, when
    /// the method takes it by address as mutable as `wanted`, the
    /// `mojito.ref_make` of the place in the load's stead, or, for a place
    /// holding a reference, of the place that reference is
    /// ([`mojito_ir::stored_handle`]).
    pub fn place_receiver(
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
                .filter(|ty| !ty.is_pointer())
                .or(node.ty.as_ref())
                .or_else(|| place_value_ty(place, binds_root))
                .cloned()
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
    /// ([`Self::addressed_value`]). A value with a result slot
    /// of its own ([`Self::own_result_slot`]) is received as
    /// that slot's place, as the lowering's receiver over `operand_expr_c`
    /// receives it.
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
        let location = core_node.location();
        if let Some(slot) = self.own_result_slot(ctx, core)? {
            let ty = self.slot_tys.get(&slot).cloned().unwrap_or_else(Ty::error);
            let place = MirPlace::root(slot, Some(ty));
            return self.place_receiver(ctx, &place, (&location, core_node), wanted);
        }
        let value = self.value(ctx, core)?;
        let loans = if anchored {
            self.aggregate_borrows(receiver)?
        } else {
            Vec::new()
        };
        let slot = if loans.is_empty() {
            self.result_storage(ctx, core, value)?
        } else {
            Some(self.anchored_receiver(ctx, (core, core_node), value, loans)?)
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

    /// The slot holding `value`, the value of receiver `core`, node
    /// `core_node`, with the `loans` it carries, as the lowering's
    /// `lower_method_receiver` anchors it: its call-result slot when its
    /// call returns it through memory, else a hidden `$view_recv_r<N>` one.
    fn anchored_receiver(
        &mut self,
        ctx: &mut Context,
        (core, core_node): (&HirExpr, &CheckedExpr),
        value: Value,
        loans: Vec<MirLoan>,
    ) -> Result<VarId, EmitError> {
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
        self.establish_loans(ctx, slot, &loans, &core_node.location())?;
        self.aggregate_loans.insert(slot, loans);
        Ok(slot)
    }

    /// The receiver `core`, node `core_node`, under `rebind[dest]` node
    /// `rebind`, passes, as the lowering's `lower_call_receiver` builds it
    /// through `Node::rebound_place` and `rebind_value`: a name's or
    /// field's place, a call's reference result's, lent as `written`
    /// says, or a storage subscript's followed by a rebind step to `dest`;
    /// a call's result,
    /// typed as the rebind's operand, rebound to `dest`, then held in its
    /// call-result slot when it returns through memory. The method takes
    /// either by address when `wanted`. Any other rebound receiver is
    /// refused.
    fn rebound_receiver(
        &mut self,
        ctx: &mut Context,
        (core, core_node): (&HirExpr, &CheckedExpr),
        (rebind, written): (CheckedNodeId, bool),
        wanted: Option<Address>,
    ) -> Result<Value, EmitError> {
        let Some(rebind) = self.tables.expression(rebind) else {
            return self.refuse("expr.unchecked");
        };
        let CheckedOp::Implicit {
            op: ImplicitOp::Rebind { dest, operand },
            ..
        } = &rebind.op
        else {
            return self.refuse("receiver.rebind");
        };
        let location = core_node.location();
        match &core_node.op {
            CheckedOp::Implicit {
                op: ImplicitOp::ReadReference { .. },
                ..
            } => {
                let place = self
                    .reference_result_place(ctx, core, (false, written))?
                    .rebound(dest);
                self.place_receiver(ctx, &place, (&location, core_node), wanted)
            }
            CheckedOp::Index { .. } if core_node.op.selected_call().is_none() => {
                let place = self.lvalue(ctx, core)?.rebound(dest);
                self.place_receiver(ctx, &place, (&location, core_node), wanted)
            }
            CheckedOp::Identifier(..) | CheckedOp::Member { .. } => {
                if self.reaches_reference_result(core) || self.rooted_at_temporary(core) {
                    return self.refuse("receiver.rebind");
                }
                let place = self.place(core)?.rebound(dest);
                self.place_receiver(ctx, &place, (&location, core_node), wanted)
            }
            CheckedOp::Call { name, .. } => {
                let value =
                    self.call_returning(ctx, core, core_node, (name, Some(operand.clone())))?;
                let value = self.rebound_value(ctx, value, (operand, dest), &rebind.location())?;
                match self.result_storage(ctx, core, value)? {
                    Some(slot) => {
                        let ty = self.slot_tys.get(&slot).cloned().unwrap_or_else(Ty::error);
                        let place = MirPlace::root(slot, Some(ty));
                        self.place_receiver(ctx, &place, (&location, core_node), wanted)
                    }
                    None => self.addressed_value(ctx, core, value, wanted),
                }
            }
            _ => self.refuse("receiver.rebind"),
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

    /// The receiver `receiver` a `deinit` method consumes, as the
    /// lowering's `lower_receiver_value` passes it under `deinit`
    /// (`consume_receiver`, `copy_consuming_receiver`, `consumed_copy`),
    /// as upstream's call takes a `DeinitMem` operand: a copy the check
    /// made, its value, held in a call-result slot passed as its mutable
    /// reference when it is a memory-only struct owning droppable storage;
    /// a name or field, its place's mutable reference when its type is
    /// memory-only, else its value moved out of that place; a temporary,
    /// its value, held as a memory-only temporary receiver is, and one
    /// passed by value moved out of the slot its call returned it through,
    /// or the one anchoring the loans it carries
    /// ([`Self::anchored_receiver`]).
    fn consuming_receiver(
        &mut self,
        ctx: &mut Context,
        receiver: &HirExpr,
    ) -> Result<Value, EmitError> {
        let mut expression = receiver;
        let mut by_value = false;
        loop {
            let Some(node) = self.tables.expression(expression.node) else {
                return self.refuse("expr.unchecked");
            };
            match &node.op {
                CheckedOp::Implicit {
                    op: ImplicitOp::Consume { by_address },
                    ..
                } => by_value |= !*by_address,
                CheckedOp::Implicit {
                    op: ImplicitOp::Copy,
                    ..
                } => return self.consumed_copy(ctx, expression, by_value),
                CheckedOp::Transfer { .. } => {}
                _ => break,
            }
            let Some(operand) = expression.children.first() else {
                return self.refuse("expr.unchecked");
            };
            expression = operand;
        }
        let Some(core_node) = self.tables.expression(expression.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = core_node.location();
        if !matches!(
            core_node.op,
            CheckedOp::Identifier(..) | CheckedOp::Member { .. }
        ) {
            if by_value {
                let value = self.value(ctx, expression)?;
                let loans = self.aggregate_borrows(receiver)?;
                let slot = if loans.is_empty() {
                    self.result_storage(ctx, expression, value)?
                } else {
                    Some(self.anchored_receiver(ctx, (expression, core_node), value, loans)?)
                };
                return match slot {
                    Some(slot) => self.slot_forward(ctx, slot, &location),
                    None => Ok(value),
                };
            }
            return self.temporary_receiver(
                ctx,
                (expression, core_node),
                (receiver, true),
                Some(Address::MUTABLE),
            );
        }
        if self.reaches_reference_result(expression) {
            return self.refuse("receiver.reference");
        }
        if self.rooted_at_temporary(expression) {
            return self.refuse("receiver.consumed_temporary_field");
        }
        let place = self.place(expression)?;
        if !by_value {
            return self.place_receiver(
                ctx,
                &place,
                (&location, core_node),
                Some(Address::MUTABLE),
            );
        }
        if place.proj.is_empty() && place.through.is_none() {
            return self.slot_forward(ctx, place.root, &location);
        }
        self.move_place(ctx, &place, core_node)
    }

    /// The copy `copy` the check made of a `deinit` receiver, as the
    /// lowering's `copy_consuming_receiver` and `consumed_copy` pass it:
    /// a field's read then copied, any other copy's value; held in a
    /// call-result slot passed as its mutable reference when it is a
    /// memory-only (not `by_value`) struct owning droppable storage, else
    /// passed as the value.
    fn consumed_copy(
        &mut self,
        ctx: &mut Context,
        copy: &HirExpr,
        by_value: bool,
    ) -> Result<Value, EmitError> {
        let Some(copy_node) = self.tables.expression(copy.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = copy_node.location();
        let value = match self.copied_field(copy) {
            Some(source) => self.field_copy(ctx, source, copy_node)?,
            None => self.value(ctx, copy)?,
        };
        let Some(ty) = self
            .value_tys
            .get(&value)
            .cloned()
            .or_else(|| copy_node.ty.clone())
        else {
            return self.refuse("expr.untyped");
        };
        if by_value || !ty.kind().is_non_simd_struct() || !owns_droppable_storage(&ty) {
            return Ok(value);
        }
        let Some(reg) = self.value_regs.get(&value).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let slot = self.call_result_slot(ctx, value, (reg, &ty))?;
        let place = MirPlace::root(slot, Some(ty));
        self.place_receiver(ctx, &place, (&location, copy_node), Some(Address::MUTABLE))
    }

    /// The field a copy `copy` the check made of a consuming receiver
    /// copies, when it is a field of no expression temporary.
    fn copied_field<'e>(&self, copy: &'e HirExpr) -> Option<&'e HirExpr> {
        copy.children.first().filter(|source| {
            self.tables
                .expression(source.node)
                .is_some_and(|source| matches!(source.op, CheckedOp::Member { .. }))
                && !self.rooted_at_temporary(source)
        })
    }

    /// The copy `copy_node` the check made of field `source`, a consuming
    /// receiver, as the lowering's `lower_method_receiver` reads it and
    /// `copy_consuming_receiver` copies it: the field's `lit.ref.load`,
    /// typed as the place's value, copied when that type is a struct other
    /// than `SIMD`.
    fn field_copy(
        &mut self,
        ctx: &mut Context,
        source: &HirExpr,
        copy_node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        let location = copy_node.location();
        let place = self.place(source)?;
        let Some(ty) = place_value_ty(&place, self.ref_bindings.contains(&place.root))
            .cloned()
            .or_else(|| copy_node.ty.clone())
        else {
            return self.refuse("expr.untyped");
        };
        let loaded = self.load_place(ctx, &place, &ty, (&location, place.root))?;
        self.value_tys.insert(loaded, ty.clone());
        if !ty.kind().is_non_simd_struct() {
            return Ok(loaded);
        }
        self.copy_read(ctx, loaded, &ty, (&location, None))
    }

    /// An integer literal `receiver`'s `__mlir_index__()` at `location`,
    /// as the lowering's `mlir_conversion` builds it, upstream's
    /// conversion of the literal to the builtin `index`: the literal
    /// materialized as an `Int`, its storage's `mojito.field_get`, and
    /// `Int.__mlir_index__`'s `pop.cast_to_builtin` of that storage.
    fn literal_index(
        &mut self,
        ctx: &mut Context,
        receiver: &HirExpr,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let value = self.value(ctx, receiver)?;
        let int = self.materialize_at(ctx, value, &Ty::int(), location)?;
        let Some(storage_ty) = simd_storage(&Ty::int()) else {
            return self.refuse("method.mlir_conversion");
        };
        let storage_handle = import_type(ctx, &storage_ty).map_err(|error| self.failed(&error))?;
        let storage = self.fresh(location, None);
        let op = FieldGetOp::new(ctx, int, MLIR_VALUE_FIELD, storage_handle).get_operation();
        self.define(ctx, op, &[storage]);
        let field = op.deref(ctx).get_result(0);
        self.value_tys.insert(field, storage_ty);
        let index_handle = import_type(ctx, &Ty::index()).map_err(|error| self.failed(&error))?;
        let dest = self.fresh(location, None);
        let op = CastToBuiltinOp::new(ctx, vec![field], index_handle).get_operation();
        self.define(ctx, op, &[dest]);
        let result = op.deref(ctx).get_result(0);
        self.value_tys.insert(result, Ty::index());
        Ok(result)
    }

    /// The node receiver `receiver` computes under the uses over it, and
    /// those uses: the borrow over it, whether the check copies it, whether
    /// it reads it by value or lends a `^` in place, and the `rebind` over
    /// it. A load with no copy, a consume, and an assertion over it are
    /// refused.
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
                ImplicitOp::Read {
                    by_address,
                    in_place,
                } => {
                    read = read.or(Some(!*by_address));
                    uses.in_place |= *in_place;
                }
                ImplicitOp::Retain => {}
                ImplicitOp::Borrow { mutable } => {
                    uses.borrowed = Some(uses.borrowed == Some(true) || *mutable);
                }
                ImplicitOp::LoadNoCopy => return self.refuse("receiver.load_no_copy"),
                ImplicitOp::Consume { .. } => return self.refuse("receiver.consume"),
                ImplicitOp::ParamAssert { .. } => return self.refuse("receiver.assert"),
                ImplicitOp::Rebind { .. } => uses.rebind = uses.rebind.or(Some(node.id)),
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

    /// The type name node `node` reads, as the lowering's `type_name`
    /// reads it: a name the check bound to nothing that is no binder of
    /// the enclosing declaration.
    fn type_name(&self, node: &CheckedExpr) -> Option<String> {
        let CheckedOp::Identifier(name, _) = &node.op else {
            return None;
        };
        (node.binding.is_none()
            && !self
                .binders
                .values
                .iter()
                .any(|(binder, _)| binder.name.as_ref() == name.as_str()))
        .then(|| name.clone())
    }
}

/// What a method call calls: a declared method taking its receiver, by
/// its symbol, or a requirement through a trait bound, by its dispatch
/// symbol.
pub enum MethodCallee {
    Direct(String),
    Bound(String),
}

/// The compile-time arguments the check solved for call `node`'s callee.
pub fn instantiated_args(node: &CheckedExpr) -> Vec<TyArg> {
    node.op
        .callee()
        .and_then(|callee| callee.instantiated_args.clone())
        .unwrap_or_default()
}

/// `handle`, a reference to a receiver, typed immutable when the call
/// lends it immutably and it is mutable.
pub fn lent(handle: Ty, lend_immutably: bool) -> Ty {
    match handle.kind() {
        TyKind::Ref(reference) if lend_immutably && reference.mutability == Mutability::Mutable => {
            let mut reference = reference.clone();
            reference.mutability = Mutability::Immutable;
            Ty::new(TyKind::Ref(reference))
        }
        _ => handle,
    }
}

/// The compile-time parameters method call `node` is spelled at, as the
/// lowering's `param_arg_regs` names them: none for a call inferring them
/// all, or for one of a per-call clone, which declares none.
fn method_param_args(node: &CheckedExpr) -> Vec<PayloadParamArg> {
    match &node.op {
        CheckedOp::Invoke { param_args, .. } if declares_parameters(node) => {
            unnamed_param_args(param_args)
        }
        _ => Vec::new(),
    }
}

/// Whether the method call `node` calls at explicit compile-time
/// parameters declares any, which a per-call clone does not.
fn declares_parameters(node: &CheckedExpr) -> bool {
    node.op
        .callee()
        .and_then(|callee| callee.param_decls.as_ref())
        .is_some_and(|decls| !decls.is_empty())
}

/// How a method takes its receiver by address: as mutable as
/// `mutability` and the place allow, and, for a `ref self` the call does
/// not write through (`lend_immutably`), a mutable reference typed
/// immutable, as `call_resolved_methods`' `lend_immutably` retypes it.
#[derive(Clone)]
pub struct Address {
    mutability: Mutability,
    lend_immutably: bool,
}

impl Address {
    /// A `read self`'s address.
    pub const IMMUTABLE: Self = Self {
        mutability: Mutability::Immutable,
        lend_immutably: false,
    };

    /// A consumed receiver's address: as mutable as its place allows.
    const MUTABLE: Self = Self {
        mutability: Mutability::Mutable,
        lend_immutably: false,
    };
}

/// The uses over a method call's receiver: whether the check copies it,
/// whether it reads it by value, its type proven register-passable,
/// whether a `^` under it lends its place to a reading method, and the
/// `rebind` over it.
#[derive(Clone, Copy, Default)]
struct ReceiverUses {
    /// The borrow over it, and whether that lends it mutably.
    borrowed: Option<bool>,
    copy: bool,
    by_value: bool,
    in_place: bool,
    rebind: Option<CheckedNodeId>,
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
