//! Method calls, the counterpart of upstream's call emission of a member
//! (`emitCall` over a method's `kgen.call`, `IREmitter.cpp`): a call of the
//! method the check resolved, its receiver operand 0; and an operator a
//! struct's dunder answers, the call of that dunder on its left operand, or on
//! its right one for a reflected dunder, as upstream's `emitBinOpCall` makes
//! `a + b` the call `a.__add__(b)`.
//!
//! A receiver is operand 0 of the call, written, converted, and loaded with its
//! arguments ([`crate::receivers`]). A static method's call, on a type or
//! through a value whose receiver the check elided, is the call of the declared
//! function, the instance the spelled type names carried beside.
//!
//! A call through a trait bound is the `kgen.call_param` of the
//! requirement's `#kgen.get_witness`, as upstream's `emitCall` emits it at the
//! call site, its witness found by
//! [`mojito_dialect::call_contract::method_witness`]; an initializer witness's
//! construction (`T()`, `T(copy=x)`) is one with no receiver
//! ([`Emitter::initializer_witness_call`]). A membership test over a nominal
//! container is the call of its `__contains__`, negated for `not in`; an
//! integer literal's `__mlir_index__` is its `Int`'s storage cast to `index`.
//! A truthiness test's `x.__bool__()` is the call of the `__bool__` the check
//! recorded, its receiver built as any method's ([`Emitter::bool_call`]). A
//! `def(...)` bound's `__call__`, an unresolved call, and a receiver no slice
//! builds yet are refused by label.

use mojito_checked::ast_type::AstType;
use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use crate::expr_tree::ExprTree;

use mojito_ast::ast::{ArgConvention, PrefixOp};
use mojito_checked::checked::{
    CheckedCallContract, CheckedConstruction, CheckedExpr, CheckedKwArg, CheckedNodeId, CheckedOp,
    CheckedTruthinessCall,
};
use mojito_common::token::SourceSpan;
use mojito_dialect::call_bindings::{lends_receiver_immutably, passes_receiver};
use mojito_dialect::call_contract::{CallShape, CalleeSignature, method_witness, no_binders};
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::library_names::MLIR_VALUE_FIELD;
use mojito_dialect::lit::types::{RefType, StructType};
use mojito_dialect::mojito::aggregate::FieldGetOp;
use mojito_dialect::mojito::call::{
    CallParamAttr, OptionalConvention, PayloadParamArg, PayloadResultAdapter, import_spread,
};
use mojito_dialect::pop::scalar::CastToBuiltinOp;
use mojito_dialect::type_facts::simd_storage;
use mojito_dialect::types::{PayloadTyArg, dyn_cast};
use mojito_dialect::value::ResultAdapter;
use mojito_symbol::symbol::{is_trait_dispatch_symbol, requirement_method, split_method_symbol};
use mojito_symbol::symbol_ref::SymbolRef;

use crate::call_defaults::DefaultBindings;
use crate::call_shape::resolve_callee;
use crate::calls::{
    CallTail, CallTarget, FunctionCall, child, raise_conversion, unnamed_param_args, written,
};
use crate::defaults::FilledCall;
use crate::emitter::{EmitError, Emitter};
use crate::origin_loans::anchors_call_arguments;
use crate::subscripts::bound_parameters;
use crate::values::Uses;

impl Emitter<'_> {
    /// Method call `node`, which `expression` evaluates, or, of a method
    /// called at explicit compile-time parameters (`recv.m[P](args)`), its
    /// `parameterized_method_call`, builds it: a built-in copyable value's
    /// `copy()` is its receiver's value; any other is the call of the method
    /// the check resolved on its receiver ([`Self::member_call`]), a static
    /// method's on a type ([`Self::static_method_call`]) or through a value
    /// whose receiver the check elided ([`Self::elided_receiver_call`]); an
    /// initializer witness's construction is its witness's call
    /// ([`Self::initializer_witness_call`]), and an integer literal's
    /// `__mlir_index__` its `Int`'s storage cast to `index`
    /// ([`Self::literal_index`]). Keyword arguments are passed at the
    /// parameters they name.
    pub fn method_call(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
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
        expression: &ExprTree,
        node: &CheckedExpr,
        result: Option<TypeHandle>,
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
            .and_then(|node| node.ty);
        if args.is_empty() && kwargs.is_empty() {
            if method == "__mlir_index__" && receiver_ty.is_some_and(|ty| ty.is_int_literal(ctx)) {
                return self.literal_index(ctx, receiver, &node.location());
            }
            if method == "copy"
                && receiver_ty
                    .as_ref()
                    .is_some_and(|ty| ty.builtin_copy_is_value_read(ctx))
            {
                let uses = Uses {
                    copy: self.copies_value(receiver),
                    ..Uses::default()
                };
                return self.operand(ctx, self.handled(receiver), uses);
            }
        }
        if let Some(type_name) = self.type_receiver(ctx, receiver) {
            let target = node
                .op
                .callable_target()
                .map_or_else(|| format!("{type_name}.{method}"), str::to_string);
            let arguments = if split_method_symbol(&target).is_some() {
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
        expression: &'e ExprTree,
        node: &CheckedExpr,
    ) -> Option<&'e ExprTree> {
        let receiver = self.tables.method_receiver(&node.op)?;
        match &node.op {
            CheckedOp::Invoke { callee, .. } => {
                child(self.handled(child(expression, *callee)?), receiver)
            }
            _ => child(expression, receiver),
        }
    }

    /// Operator `node`, which `expression` evaluates, a call of the dunder the
    /// check resolved ([`Self::member_call`]): a prefix operator's on its
    /// operand; an infix one's on its left operand, its right one the
    /// argument; a reflected one's on its right operand, its left one the
    /// argument, which is evaluated first.
    pub fn operator_call(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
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

    /// The call `node`, which `expression` evaluates, of the method the check
    /// resolved on `receiver` over `args` and its keyword arguments: the
    /// receiver, read at the call's setup when the method reads it by value,
    /// the arguments in source order, a reflected operator's before its
    /// receiver, each keyword operand passed at the parameter it names, and
    /// each default the call leaves out and each collector of a variadic callee
    /// built at its own parameter ([`Self::place_method_operands`],
    /// [`Emitter::convert_arguments`], [`Emitter::load_arguments`]), after the
    /// interior invalidations the receiver's evaluation and the call make; and
    /// the call over the receiver and the arguments, its error region after it when it raises: the
    /// `kgen.call` of a declared method, or, through a trait bound, the
    /// `kgen.call_param` of its witness ([`Self::witness_target`]), as
    /// upstream's `emitCall` picks the op at the call site; its result typed
    /// `result` when given.
    pub fn member_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
        (receiver, args): (&ExprTree, &[CheckedNodeId]),
        (reflected, result): (bool, Option<TypeHandle>),
    ) -> Result<Value, EmitError> {
        let Some(contract) = node.op.selected_call() else {
            return self.refuse("method.unresolved");
        };
        let target = self.method_target(node)?;
        self.refuse_call_shapes(node, result.as_ref().copied())?;
        let keywords = node
            .op
            .call_arguments()
            .map_or(&[][..], |(_, keywords)| keywords);
        let arguments = if contract.param_decls.is_none() {
            Vec::new()
        } else {
            instantiated_args(node)
        };
        let (filled, collects) = self.place_method_operands(
            ctx,
            &target,
            receiver,
            contract,
            (args, keywords),
            &arguments,
        )?;
        let lends_immutably = self.method_lends(
            &target,
            contract,
            (filled.placed.len(), filled.collected.is_some()),
        )?;
        let anchors = anchors_call_arguments(node);
        let segments = collects
            .as_ref()
            .and_then(|(shape, _)| self.concatenates(args, &filled, shape));
        let positional = (args, segments, anchors);
        let write = |this: &mut Self, ctx: &mut Context| {
            let enclosing = std::mem::replace(&mut this.anchors_allowed, anchors);
            let received = this.write_receiver(ctx, contract, receiver, lends_immutably);
            this.anchors_allowed = enclosing;
            received
        };
        let first = (!reflected).then(|| write(self, ctx)).transpose()?;
        let passed =
            self.write_arguments(ctx, (expression, node), positional, (keywords, false))?;
        let received = match first {
            Some(received) => received,
            None => write(self, ctx)?,
        };
        let location = node.location();
        // A declared method's `kgen.call` passes its receiver as operand 0; a
        // witness's call carries it apart.
        let leading = usize::from(matches!(target, MethodCallee::Direct(_)));
        let collects = (collects.as_ref()).map(|(shape, bindings)| (shape, bindings));
        let converted = self.convert_arguments(
            ctx,
            (Some(received), passed),
            keywords,
            (&filled, collects),
            (&location, leading),
        )?;
        let (operands, collector, write_backs) = self.load_arguments(ctx, converted)?;
        let receiver_value = operands[0];
        let written = written(args, keywords);
        let Some(ty) = result.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        let spread = filled.collector_position();
        let mut target = self.method_call_target(
            ctx,
            (contract, &arguments),
            target,
            (receiver_value, filled.placed.len(), spread),
            ty,
        )?;
        target.set_param_args(method_param_args(ctx, node));
        let dest = self.fresh(&location, None);
        let invalidations: Vec<_> = self
            .evaluation_invalidation(receiver)
            .into_iter()
            .chain(self.call_invalidations(expression, node, &written))
            .collect();
        let raised = contract.raises.as_ref().or(node.effects.raises.as_ref());
        let edge = self.raise_edge(
            ctx,
            (
                raised.copied().map(TypeHandle::from),
                raise_conversion(node),
            ),
            &location,
        )?;
        self.called.insert(node.id);
        self.call_sites.insert(location.clone().without_syntax());
        let captures = self.call_captures(ctx, node);
        self.collecting_call_op(
            ctx,
            (target, operands, collector),
            (dest, ty),
            CallTail {
                invalidations,
                edge: edge.as_ref(),
                captures,
                write_backs,
            },
        )
    }

    /// The order a method call of `target` on `receiver`, bound by
    /// `contract`, at compile-time arguments `arguments`, passes its
    /// written operands in, its positional `args` then its `keywords`, by
    /// their indexes among them, and the defaults it fills
    /// ([`Emitter::place_filled`]): against the declared method, the trait
    /// member a requirement with a body dispatches to, or the requirement the
    /// bound declares ([`crate::call_shape::resolve_callee`]); with, for a
    /// call building a collector of its callee's `*args` or `**kwargs`, that
    /// callee's shape and the bindings the collector closes over
    /// ([`Emitter::convert_arguments`]). A call without keywords of a callee
    /// that does not resolve passes them as written; one with keywords is
    /// refused (`call.keywords`).
    fn place_method_operands(
        &self,
        ctx: &Context,
        target: &MethodCallee,
        receiver: &ExprTree,
        contract: &CheckedCallContract,
        (args, keywords): (&[CheckedNodeId], &[CheckedKwArg]),
        arguments: &[PayloadTyArg],
    ) -> Result<(FilledCall, Option<(CallShape, DefaultBindings)>), EmitError> {
        let (MethodCallee::Direct(name) | MethodCallee::Bound(name)) = target;
        let receiver_ty = self.node_ty(self.handled(receiver).node);
        let Some((resolved, callee)) = resolve_callee(
            ctx,
            name,
            receiver_ty,
            contract.refined_bound.as_deref(),
            (self.types.module(), self.declarations),
        )
        .map_err(|error| self.failed(&error))?
        else {
            return if keywords.is_empty() {
                Ok((FilledCall::as_written((0..args.len()).collect()), None))
            } else {
                self.refuse("call.keywords")
            };
        };
        let shape = self.shape(ctx, &callee)?;
        let bindings =
            || self.callee_bindings(ctx, (&resolved, &callee, &shape), receiver_ty, arguments);
        let filled = self.place_filled_call(ctx, &shape, bindings, (args.len(), keywords))?;
        let bindings = filled.collects().then(bindings).transpose()?;
        Ok((filled, bindings.map(|bindings| (shape, bindings))))
    }

    /// Membership test `node`, `value in container` or, when `negated`,
    /// `value not in container`, over a nominal container, which `expression`
    /// evaluates: the argument, its setup closed at once, then the receiver,
    /// the interior invalidations the receiver's evaluation and the call make,
    /// and the call of the container's `__contains__` the check resolved
    /// ([`Self::method_call_target`]), its error region after it when it
    /// raises, then, for `not in`, its negation.
    pub fn contains_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
        container: &ExprTree,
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
        let mut arguments = self.write_arguments(
            ctx,
            (expression, node),
            (&[*value], None, anchors_call_arguments(node)),
            (&[], false),
        )?;
        let receiver = self.write_receiver(ctx, contract, container, lends_immutably)?;
        arguments.insert(0, receiver);
        let (operands, write_backs) = self.arguments_as_written(ctx, arguments)?;
        let receiver_value = operands[0];
        let target = self.method_call_target(
            ctx,
            (contract, &instantiated_args(node)),
            target,
            (receiver_value, 1, None),
            AstType::bool(ctx).0,
        )?;
        let location = node.location();
        let dest = self.fresh(&location, None);
        let invalidations: Vec<_> = self
            .evaluation_invalidation(container)
            .into_iter()
            .chain(self.call_invalidations(expression, node, &[*value]))
            .collect();
        let raised = contract.raises.as_ref().or(node.effects.raises.as_ref());
        let edge = self.raise_edge(
            ctx,
            (
                raised.copied().map(TypeHandle::from),
                raise_conversion(node),
            ),
            &location,
        )?;
        self.called.insert(node.id);
        self.call_sites.insert(location.clone().without_syntax());
        let captures = self.call_captures(ctx, node);
        let contains = self.call_op(
            ctx,
            target,
            operands,
            (dest, AstType::bool(ctx).0),
            CallTail {
                invalidations,
                edge: edge.as_ref(),
                captures,
                write_backs,
            },
        )?;
        if negated {
            return self.unary(ctx, node, (PrefixOp::Not, contains), AstType::bool(ctx).0);
        }
        Ok(contains)
    }

    /// The method `node` calls on its receiver: its resolved symbol, a
    /// declared method that takes its receiver, or a requirement's dispatch
    /// symbol, called through a bound. An unresolved call, a receiverless
    /// method, and an undeclared one are refused.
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

    /// Whether a call of `target`, bound by `contract`, over `count`
    /// arguments lends its receiver immutably: a declared method's `ref self`
    /// the call does not write through; never a call through a bound, whose
    /// receiver keeps its mutability. A declared method that is variadic where
    /// the call `collects` no `*args`, given fewer arguments than its layout
    /// holds, which the placement filling every default and `**kwargs` rules
    /// out, or returning a reference its contract adapts is refused.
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
        (contract, arguments): (&CheckedCallContract, &[PayloadTyArg]),
        target: MethodCallee,
        (receiver, count, spread): (Value, usize, Option<usize>),
        ty: TypeHandle,
    ) -> Result<CallTarget, EmitError> {
        let arguments = if contract.param_decls.is_none() {
            &[]
        } else {
            arguments
        };
        match target {
            MethodCallee::Direct(symbol) => Ok(CallTarget::function(self.applied_symbol(
                ctx,
                &symbol,
                arguments.to_vec(),
            )?)),
            MethodCallee::Bound(dispatch) => self.witness_target(
                ctx,
                contract,
                (receiver, &dispatch),
                (count, spread, arguments),
                ty,
            ),
        }
    }

    /// The truthiness test `truthiness` of `operand`, node `node`, the call
    /// `operand.__bool__()` the check recorded, its receiver built as any
    /// method's ([`Self::receiver`]), then the call ([`Self::bool_call_on`]).
    pub fn bool_call(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        truthiness: &CheckedTruthinessCall,
        operand: &ExprTree,
    ) -> Result<Value, EmitError> {
        let contract = &*truthiness.call;
        let callee = self.method_callee(&contract.target)?;
        let lends_immutably = self.method_lends(&callee, contract, (0, false))?;
        let location = self
            .tables
            .expression(self.tables.held(operand.node))
            .map_or_else(|| node.location(), CheckedExpr::location);
        let receiver = self.receiver(ctx, contract, operand, lends_immutably)?;
        self.bool_call_on(ctx, truthiness, (callee, receiver), &location)
    }

    /// The call `truthiness` records of `callee`, the tested operand's
    /// `__bool__`, on `receiver`, already built: its result typed `Bool` and
    /// numbered at `location`, then its boundary's interior invalidations,
    /// and its error region when it raises, converting its error as the check
    /// recorded.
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
            AstType::bool(ctx).0,
        )?;
        let dest = self.fresh(location, None);
        let edge = self.raise_edge(
            ctx,
            (
                contract.raises.map(TypeHandle::from),
                truthiness.raise_conversion.as_deref(),
            ),
            location,
        )?;
        self.call_op(
            ctx,
            target,
            vec![receiver],
            (dest, AstType::bool(ctx).0),
            CallTail {
                invalidations: Self::call_boundary(contract, location),
                edge: edge.as_ref(),
                ..CallTail::default()
            },
        )
    }

    /// Whether name node `node` reads a compile-time binding's value, a
    /// value the elaborator folds rather than a place: a binder of the
    /// enclosing declaration, or a `comptime for` variable or `comptime`
    /// value binding in scope.
    pub fn comptime_name(&self, ctx: &Context, node: &CheckedExpr) -> bool {
        let CheckedOp::Identifier(name, _) = &node.op else {
            return false;
        };
        self.binders.declares_value(ctx, name)
            || node.binding.is_some_and(|binding| {
                self.binders
                    .loop_bindings
                    .iter()
                    .any(|(owner, _)| *owner == binding)
                    || self.binders.comptime_value(binding).is_some()
                    || self.thunks.bound_value(binding).is_some()
            })
    }

    /// The struct `receiver`, under the uses over it, names when it is a type
    /// rather than a value: a bracket's base type name, `type_of(operand)`'s
    /// instance, or a name the check bound to nothing that is no binder of the
    /// enclosing declaration.
    pub fn type_receiver(&self, ctx: &Context, receiver: &ExprTree) -> Option<String> {
        let receiver = self.handled(receiver);
        let node = self.tables.expression(receiver.node)?;
        match &node.op {
            CheckedOp::Call { name, .. } if name == "type_of" => node
                .ty
                .as_ref()
                .and_then(|ty| ty.dyn_cast::<StructType>(ctx))
                .map(|instance| instance.symbol.clone()),
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. } => {
                let base = self.handled(receiver.children.first()?);
                self.type_name(ctx, self.tables.expression(base.node)?)
            }
            _ => self.type_name(ctx, node),
        }
    }

    /// The `kgen.call_param` of the witness a call bound by `contract`
    /// calls through a trait bound, resolved to `dispatch`, on `receiver`
    /// over `count` arguments, at compile-time arguments `arguments`, typed
    /// `ty`: the requirement the bound declares, looked up in the receiver
    /// type's conformance ([`mojito_dialect::call_contract::method_witness`]), with
    /// the contract's result adapter, its copy's constructor named, and the
    /// position `spread` of the `*args` collector among the arguments, when
    /// the call passes one. A `def(...)` bound's `__call__` and a dispatch
    /// symbol no bound declares (`method.dispatch`), a variadic requirement
    /// the call passes no collector, and fewer arguments than the
    /// requirement's layout holds, which the placement filling every default
    /// and `**kwargs` rules out, are refused.
    fn witness_target(
        &self,
        ctx: &Context,
        contract: &CheckedCallContract,
        (receiver, dispatch): (Value, &str),
        (count, spread, arguments): (usize, Option<usize>, &[PayloadTyArg]),
        ty: TypeHandle,
    ) -> Result<CallTarget, EmitError> {
        let Some(receiver_ty) = self.value_tys.get(&receiver) else {
            return self.refuse("expr.untyped");
        };
        let receiver_ty = *receiver_ty;
        let module = self.types.module();
        let mut declared = None;
        let witness = method_witness(
            ctx,
            receiver_ty,
            (requirement_method(dispatch), dispatch),
            contract.refined_bound.as_deref(),
            |bounds, dispatch| {
                let declaring = module.declaring_trait(ctx, bounds, dispatch)?;
                Ok(declaring.map(|(trait_name, signature)| {
                    declared = CalleeSignature::of_requirement(ctx, signature);
                    trait_name
                }))
            },
        )
        .map_err(|error| self.failed(&error))?;
        let Some(((ty_value, trait_name), requirement)) = witness.zip(declared) else {
            return self.refuse("method.dispatch");
        };
        if requirement.collector.is_some() && spread.is_none() {
            return self.refuse("call.variadic");
        }
        if count < requirement.layout.len() {
            return self.refuse("call.omitted");
        }
        let adapter = contract.result_adapter.map(|kind| {
            let mut adapter = ResultAdapter::new(kind);
            adapter.constructor = self
                .struct_member(ctx, ty, "__copyinit__")
                .map(SymbolRef::new);
            adapter
        });
        let gap = CallParamAttr {
            receiver: true,
            refresult: contract.reference_result.is_some(),
            result_adapter: PayloadResultAdapter::import(adapter.as_deref()),
            recv_writes: receiver_writes(contract),
            receiver_convention: OptionalConvention::import(contract.receiver_convention),
            param_decls: (contract.param_decls).map_or_else(|| no_binders(ctx), |list| list.0),
            instantiated_args: arguments.to_vec(),
            spread: import_spread(spread).map_err(|error| self.failed(&error))?,
            param_args: Vec::new(),
        };
        self.witness_call_target(ctx, (ty_value, &trait_name), dispatch, gap)
    }

    /// The call `node`, which `expression` evaluates, of a method on
    /// `receiver` at explicit compile-time parameters, over `args` and
    /// `kwargs`: a static method's on a type ([`Self::static_method_call`]) or
    /// through a value whose receiver the check elided
    /// ([`Self::elided_receiver_call`]), any other on its receiver
    /// ([`Self::member_call`]), each naming the parameters it is given
    /// ([`method_param_args`]); its result typed `result` when given.
    fn parameterized_method_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
        receiver: &ExprTree,
        (args, kwargs): (&[CheckedNodeId], &[CheckedKwArg]),
        result: Option<TypeHandle>,
    ) -> Result<Value, EmitError> {
        if self.type_receiver(ctx, receiver).is_some() {
            let Some(target) = node.op.callable_target() else {
                return self.refuse("method.unresolved");
            };
            let param_args = method_param_args(ctx, node);
            let arguments = if declares_parameters(ctx, node) {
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
    /// `target` on the type `receiver` names, over `args`: a call of the
    /// declared function, the instance the spelled type names carried beside,
    /// at the callee's compile-time `arguments`, none for a per-call clone,
    /// which has baked them, naming `param_args`, the ones it spells; its
    /// result typed `result` when given, a reference result's handle.
    fn static_method_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
        receiver: &ExprTree,
        (args, kwargs): (&[CheckedNodeId], &[CheckedKwArg]),
        (target, arguments, param_args): (&str, Vec<PayloadTyArg>, Vec<PayloadParamArg>),
        result: Option<TypeHandle>,
    ) -> Result<Value, EmitError> {
        self.refuse_call_shapes(node, result.as_ref().copied())?;
        let call = FunctionCall {
            closure: None,
            keywords: kwargs.to_vec(),
            copies: false,
            arguments,
            param_args,
            receiver: self.static_receiver(ctx, receiver),
            result,
            anchors: anchors_call_arguments(node),
        };
        self.function_call(ctx, (expression, node), args, target, call)
    }

    /// The call `node`, which `expression` evaluates, of a static method
    /// reached through the value `receiver`, its receiver elided by
    /// `contract`, over `args`: the receiver evaluated for its effect alone
    /// ([`Self::elided_receiver_call`]), then the call of the static method, the
    /// instance the receiver's type names carried beside, at the callee's
    /// compile-time arguments when it declares parameters of its own; its
    /// result typed `result` when given.
    fn elided_receiver_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
        (receiver, contract): (&ExprTree, &CheckedCallContract),
        (args, kwargs): (&[CheckedNodeId], &[CheckedKwArg]),
        result: Option<TypeHandle>,
    ) -> Result<Value, EmitError> {
        self.refuse_call_shapes(node, result.as_ref().copied())?;
        self.write_receiver(ctx, contract, receiver, false)?;
        let call = FunctionCall {
            closure: None,
            keywords: kwargs.to_vec(),
            copies: false,
            arguments: if contract.param_decls.is_none() {
                Vec::new()
            } else {
                instantiated_args(node)
            },
            param_args: method_param_args(ctx, node),
            receiver: self.static_receiver(ctx, receiver),
            result,
            anchors: anchors_call_arguments(node),
        };
        self.function_call(ctx, (expression, node), args, &contract.target, call)
    }

    /// The instance a static call's spelled receiver `receiver` names.
    fn static_receiver(&self, ctx: &Context, receiver: &ExprTree) -> Option<AstType> {
        self.tables
            .expression(self.handled(receiver).node)
            .and_then(|receiver| receiver.static_receiver(ctx))
    }

    /// An integer literal `receiver`'s `__mlir_index__()` at `location`,
    /// upstream's conversion of the literal to the builtin `index`: the
    /// literal materialized as an `Int`, its storage's `mojito.field_get`, and
    /// `Int.__mlir_index__`'s `pop.cast_to_builtin` of that storage.
    fn literal_index(
        &mut self,
        ctx: &mut Context,
        receiver: &ExprTree,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let value = self.value(ctx, receiver)?;
        let int = self.materialize_at(ctx, value, AstType::int(ctx).0, location)?;
        let Some(storage_ty) = simd_storage(ctx, AstType::int(ctx).0) else {
            return self.refuse("method.mlir_conversion");
        };
        let storage = self.fresh(location, None);
        let op = FieldGetOp::new(ctx, int, MLIR_VALUE_FIELD, storage_ty).get_operation();
        self.define(ctx, op, &[storage]);
        let field = op.deref(ctx).get_result(0);
        self.value_tys.insert(field, storage_ty);
        let index = AstType::index(ctx).0;
        let dest = self.fresh(location, None);
        let op = CastToBuiltinOp::new(ctx, vec![field], index).get_operation();
        self.define(ctx, op, &[dest]);
        let result = op.deref(ctx).get_result(0);
        self.value_tys.insert(result, index);
        Ok(result)
    }

    /// The type name node `node` reads: a name the check bound to nothing that
    /// is no binder of the enclosing declaration.
    fn type_name(&self, ctx: &Context, node: &CheckedExpr) -> Option<String> {
        let CheckedOp::Identifier(name, _) = &node.op else {
            return None;
        };
        (node.binding.is_none() && !self.binders.declares_value(ctx, name)).then(|| name.clone())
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
pub fn instantiated_args(node: &CheckedExpr) -> Vec<PayloadTyArg> {
    node.op
        .callee()
        .and_then(|callee| callee.instantiated_args.clone())
        .unwrap_or_default()
}

/// Whether `ty` is a reference its holder may write through.
pub fn lends_mutably(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<RefType>(ctx, ty).is_some_and(|reference| reference.is_mutable(ctx))
}

/// The compile-time parameters method call `node` is spelled at, a subscript's
/// index among them: none for a call inferring them all, or for one of a
/// per-call clone, which declares none.
fn method_param_args(ctx: &Context, node: &CheckedExpr) -> Vec<PayloadParamArg> {
    match &node.op {
        CheckedOp::Invoke { param_args, .. } if declares_parameters(ctx, node) => {
            unnamed_param_args(param_args)
        }
        CheckedOp::Index { .. } if declares_parameters(ctx, node) => (node.op.selected_call())
            .map_or_else(Vec::new, |contract| bound_parameters(ctx, contract)),
        _ => Vec::new(),
    }
}

/// Whether the method call `node` calls at explicit compile-time
/// parameters declares any, which a per-call clone does not.
fn declares_parameters(ctx: &Context, node: &CheckedExpr) -> bool {
    node.op
        .callee()
        .and_then(|callee| callee.param_decls?.dyn_cast::<GeneratorType>(ctx))
        .is_some_and(|list| !list.decls.is_empty())
}

/// Whether the call bound by `contract` writes through its receiver: a `mut`,
/// `ref`, `var`, or `deinit` effective receiver convention.
const fn receiver_writes(contract: &CheckedCallContract) -> bool {
    matches!(
        contract.receiver_convention,
        Some(ArgConvention::Mut | ArgConvention::Ref | ArgConvention::Var | ArgConvention::Deinit)
    )
}
