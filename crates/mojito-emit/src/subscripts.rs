//! Subscript reads through an accessor, the counterpart of upstream's
//! subscript emission: `a[i]` is the `kgen.call` of the `__getitem__` the
//! check selected, its receiver operand 0, as the method call
//! `a.__getitem__(i)` is ([`crate::methods`]), and `v[T]` the call of its
//! `__getitem_param__[T]`. A call through a trait bound is the
//! `kgen.call_param` of the requirement's witness, as a method call's is.
//!
//! An accessor taking no run-time index (`__getitem_param__[i: Int]`) is
//! passed no index operand: its call carries the index as a compile-time
//! argument, with the expression the index denotes
//! ([`index_parameter`]), and the index's definition
//! goes while nothing else reads it and it has no effect.
//!
//! Two Mojito-only shapes are kept here: a subscript's result is never
//! produced in place ([`Emitter::subscript_calls`]), and a compile-time index
//! whose evaluation has an effect is still evaluated. Both are divergences on
//! `docs/roadmap.md`'s `mojo-shape` track. A keyword subscript (`s[byte=0:1]`)
//! evaluates its arguments in source order and passes each keyword one at the
//! parameter its contract binds it to, as a call's are. A compile-time index
//! the check recorded no argument for is refused by label.

use mojito_ast::call::CompileTimeParam;
use mojito_checked::ast_type::AstType;
use mojito_dialect::kgen::declared_params::DeclaredParams;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::value::{is_function_or_memory, is_symbolic};
use mojito_dialect::kgen::pog::DeclExtra;
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::types::PayloadTyArg;
use pliron::context::Context;
use pliron::linked_list::ContainsLinkedList;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::{DefiningEntity, Value};

use crate::expr_tree::ExprTree;
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallContract, CheckedExpr, CheckedNodeId, CheckedOp,
    CheckedParamArg, CheckedSubscriptArg, ConversionMaterialization,
};
use mojito_common::token::SourceSpan;
use mojito_dialect::call_contract::{CallShape, CalleeSignature};
use mojito_dialect::effects::would_be_trivially_dead;
use mojito_dialect::mojito::call::{OptionalParam, PayloadParamArg, optional_name};
use mojito_dialect::type_facts::literal_materializes_to;

use crate::call_defaults::DefaultBindings;
use crate::call_shape::{resolve_callee, subscript_keyword_names};
use crate::calls::{
    CallInvalidation, CallTail, CollectorOperand, RaiseEdge, binding, child, raise_conversion,
};
use crate::collectors::{Element, owns_elements};
use crate::defaults::FilledCall;
use crate::emitter::{EmitError, Emitter};
use crate::methods::{MethodCallee, instantiated_args};

/// How an accessor call's result register is reserved
/// ([`Emitter::accessor`]).
pub enum ResultRegister {
    /// Fresh at the call's location.
    Fresh,
    /// Numbered after the body's values at a span of its own
    /// ([`Emitter::late`]): a store's setter call, at its receiver's span.
    Late(SourceSpan),
}

/// A subscript's accessor call built from its operands
/// ([`Emitter::accessor`]): the contract the check selected, its shape,
/// the receiver, and the written operands, its indexes in source order,
/// then a setter's value, and where its raise edge is made.
pub struct AccessorCall<'c> {
    pub contract: &'c CheckedCallContract,
    pub shape: AccessorShape,
    pub receiver: Value,
    pub written: Vec<Written>,
    pub edge: AccessorEdge<'c>,
}

/// A written operand of an accessor, as it takes it.
pub enum Written {
    /// What it passes.
    Value(Value),
    /// What the accessor's `*args` collects.
    Element(Element),
}

impl Written {
    /// Its value, when the accessor passes one.
    pub const fn value(&self) -> Option<Value> {
        match self {
            Self::Value(value) => Some(*value),
            Self::Element(_) => None,
        }
    }
}

/// The callee an accessor call calls and where it passes the written
/// operands ([`Emitter::accessor_shape`]), with, for a variadic accessor
/// (`__getitem__(self, *idx: Int)`), its shape and what the collector of its
/// overflow closes over ([`Emitter::written_collector`]).
pub struct AccessorShape {
    pub callee: MethodCallee,
    pub filled: FilledCall,
    pub collects: Option<(CallShape, DefaultBindings)>,
}

impl AccessorShape {
    /// Whether the accessor's collector owns the written operand `written` it
    /// gathers.
    pub fn takes(&self, written: usize) -> bool {
        self.filled.gathers(written) && self.owns_elements()
    }

    /// Whether the accessor's collector owns what it gathers.
    pub fn owns_elements(&self) -> bool {
        (self.collects.as_ref()).is_some_and(|(shape, _)| owns_elements(shape))
    }
}

/// Where an accessor call's raise edge is made, which numbers its flag.
pub enum AccessorEdge<'c> {
    /// At the call, before its result, its error converted so.
    AtCall(Option<&'c ConversionMaterialization>),
    /// When a setter opened ([`Emitter::open_setter`]), before a
    /// destructured value: the edge, when the setter raises.
    Opened(Option<Box<RaiseEdge>>),
}

/// The compile-time arguments the check solved for accessor `contract`
/// of subscript `node`, none when the accessor declares no parameters.
pub fn accessor_arguments(node: &CheckedExpr, contract: &CheckedCallContract) -> Vec<PayloadTyArg> {
    if contract.param_decls.is_none() {
        Vec::new()
    } else if !contract.instantiated_args.is_empty() {
        contract.instantiated_args.clone()
    } else {
        instantiated_args(node)
    }
}

impl Emitter<'_> {
    /// Subscript read `node`, which `expression` evaluates, through the
    /// accessor the check selected: the receiver, read at the call's setup
    /// when the accessor reads it by value; the indexes in source order, each
    /// as the parameter it binds takes it, a keyword one passed at its
    /// parameter ([`Self::place_subscript_operands`]), a variadic accessor's
    /// overflow in a collector ([`crate::collectors`]); the call's raise flag,
    /// numbered before its result; and the call of the accessor over the
    /// receiver and the indexes, making each index's interior
    /// invalidations, keyword ones included, then the subscript's, its error
    /// region after it when it raises. An accessor taking no run-time
    /// index is passed none ([`Self::compile_time_index`]). A type-keyed read
    /// (`v[T]`, or a literal compile-time index the check closed) is
    /// [`Self::type_keyed_read`]'s.
    pub fn subscript_call(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        self.subscript_call_returning(ctx, expression, node, None)
    }

    /// [`Self::subscript_call`], its call's result typed `result` when
    /// given, else as the node: an accessor returning a reference
    /// ([`Emitter::reference_handle`]) yields the `!lit.ref` its result
    /// convention returns, of which the node's value is the referent.
    pub fn subscript_call_returning(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        node: &CheckedExpr,
        result: Option<TypeHandle>,
    ) -> Result<Value, EmitError> {
        self.accessor_call(ctx, (expression, node), result)
    }

    /// The callee accessor `contract` of subscript `node`, which
    /// `expression` evaluates, calls, and where it passes the written
    /// operands serving `sources` ([`Self::place_subscript_operands`]).
    pub fn accessor_shape(
        &self,
        ctx: &Context,
        expression: &ExprTree,
        (node, contract): (&CheckedExpr, &CheckedCallContract),
        sources: &[CheckedCallArgumentSource],
    ) -> Result<AccessorShape, EmitError> {
        let (object, _, _) = self.subscript_operands(node)?;
        let Some(receiver) = child(expression, object) else {
            return self.refuse("call.operand");
        };
        let callee = self.method_callee(&contract.target)?;
        let arguments = accessor_arguments(node, contract);
        let (filled, collects) =
            self.place_subscript_operands(ctx, &callee, receiver, contract, sources, &arguments)?;
        Ok(AccessorShape {
            callee,
            filled,
            collects,
        })
    }

    /// Whether the call of the accessor `shape`, bound by `contract`, lends
    /// its receiver immutably ([`Self::method_lends`]).
    pub fn accessor_lends(
        &self,
        shape: &AccessorShape,
        contract: &CheckedCallContract,
    ) -> Result<bool, EmitError> {
        let operands = (shape.filled.placed.len(), shape.collects.is_some());
        self.method_lends(&shape.callee, contract, operands)
    }

    /// The call `call` of an accessor of subscript `node`, typed `ty`, its
    /// result reserved by `result`: the compile-time arguments it carries; its
    /// raise flag, numbered before its result; the defaults it fills, then the
    /// collector of a variadic accessor's indexes, a setter's spanned at its
    /// value's span and located where its call is, as the fill builds a
    /// store's; then the call over the receiver and the operands, making
    /// `invalidations`, its error region after it when it raises. An accessor taking no run-time index is passed none
    /// ([`Self::compile_time_index`]).
    pub fn accessor(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        call: AccessorCall<'_>,
        (result, ty): (ResultRegister, TypeHandle),
        invalidations: Vec<CallInvalidation>,
    ) -> Result<Value, EmitError> {
        let AccessorCall {
            contract,
            shape,
            receiver,
            written,
            edge,
        } = call;
        let AccessorShape {
            callee,
            filled,
            collects,
        } = shape;
        let (_, indexes, _) = self.subscript_operands(node)?;
        let arguments = accessor_arguments(node, contract);
        let mut operands: Vec<Value> = filled
            .placed
            .iter()
            .filter_map(|&index| written.get(index)?.value())
            .collect();
        let compile_time = matches!(node.op, CheckedOp::Index { .. })
            && written.len() == 1
            && self.takes_no_index(ctx, &callee, receiver, contract)?;
        let param_args = self.subscript_param_args(ctx, node, contract, (&indexes, &operands))?;
        let unpassed = if compile_time {
            if !filled.defaults.is_empty() {
                return self.refuse("call.omitted");
            }
            std::mem::take(&mut operands)
        } else {
            Vec::new()
        };
        let count = if compile_time { 0 } else { filled.placed.len() };
        let spread = collects.as_ref().and_then(|_| filled.collector_position());
        // A declared accessor's `kgen.call` passes its receiver as operand
        // 0; a witness's call carries it apart.
        let leading = usize::from(matches!(callee, MethodCallee::Direct(_)));
        let location = node.location();
        let edge = match edge {
            AccessorEdge::Opened(edge) => edge.map(|edge| *edge),
            AccessorEdge::AtCall(conversion) => self.raise_edge(
                ctx,
                (contract.raises.map(TypeHandle::from), conversion),
                &location,
            )?,
        };
        let mut target = self.method_call_target(
            ctx,
            (contract, &arguments),
            callee,
            (receiver, count, spread),
            ty,
        )?;
        target.set_param_args(param_args);
        let dest = match &result {
            ResultRegister::Fresh => self.fresh(&location, None),
            ResultRegister::Late(span) => Self::late(span),
        };
        let stored = written
            .last()
            .filter(|_| matches!(result, ResultRegister::Late(_)))
            .and_then(Written::value)
            .and_then(|value| self.value_spans.get(&value))
            .map(|(span, _)| span.clone());
        // A store's setter lies at the store, unless its raise flag, which
        // its call defines first, locates it at the subscript.
        let placed = (stored.is_none() || edge.is_some()).then(|| location.clone());
        let tail = self.block().deref(ctx).get_tail();
        let enclosing = std::mem::replace(&mut self.appended_after, tail);
        let mut defaults = match &stored {
            Some(span) => self.filled_defaults_spanned(ctx, &filled.defaults, span)?,
            None => self.filled_defaults(ctx, &filled.defaults, &location)?,
        };
        let collector = match (collects, spread) {
            (Some((shape, bindings)), Some(position)) => {
                let span = stored.as_ref().unwrap_or(&location);
                let (collector, postlude) = self.written_collector(
                    ctx,
                    (&indexes, &written),
                    (&filled, &shape, &bindings),
                    span,
                )?;
                defaults.push(collector);
                Some(CollectorOperand {
                    position: position + leading,
                    postlude,
                    span: span.clone(),
                    location: placed.clone(),
                })
            }
            _ => None,
        };
        let mark = std::mem::replace(&mut self.appended_after, enclosing);
        if stored.is_some() {
            self.at(placed, |this| this.locate_appended(ctx, mark));
        }
        let operands = if compile_time {
            operands
        } else {
            let written: Vec<Option<Value>> = written.iter().map(Written::value).collect();
            let Some(operands) = filled.operands(&written, &defaults) else {
                return self.refuse("call.operand");
            };
            operands
        };
        let operands = std::iter::once(receiver).chain(operands).collect();
        let captures = self.captured_accesses(ctx, &contract.captures);
        let value = self.collecting_call_op(
            ctx,
            (target, operands, collector),
            (dest, ty),
            CallTail {
                invalidations,
                edge: edge.as_ref(),
                captures,
            },
        )?;
        if let DefiningEntity::Op(call) = value.defining_entity() {
            self.subscript_calls.insert(call);
        }
        if matches!(result, ResultRegister::Late(_)) {
            self.define_late(ctx, value);
        }
        for index in unpassed {
            self.retire_unpassed(ctx, index);
        }
        Ok(value)
    }

    /// The receiver, the index nodes, and the argument sources they serve
    /// of subscript `node`, an index or a multi-index; one whose index is
    /// an attribute is refused.
    pub fn subscript_operands(
        &self,
        node: &CheckedExpr,
    ) -> Result<
        (
            CheckedNodeId,
            Vec<CheckedNodeId>,
            Vec<CheckedCallArgumentSource>,
        ),
        EmitError,
    > {
        match &node.op {
            CheckedOp::Index { object, index, .. } => match index_value(index) {
                Some(value) => Ok((
                    *object,
                    vec![value],
                    vec![CheckedCallArgumentSource::Positional(0)],
                )),
                None => self.refuse("access.accessor_call"),
            },
            CheckedOp::MultiIndex { object, args, .. } => Ok((
                *object,
                args.iter().map(CheckedSubscriptArg::value).collect(),
                argument_sources(args),
            )),
            _ => self.refuse("access.accessor_call"),
        }
    }

    /// The order a subscript of `target` on `receiver`, bound by
    /// `contract`, at compile-time arguments `arguments`, passes its
    /// written operands in, by their indexes in source order, each serving
    /// its argument source among `sources`, and the defaults it fills
    /// ([`Emitter::place_filled`]): each keyword operand at the parameter
    /// its contract binds that keyword to
    /// ([`crate::call_shape::subscript_keyword_names`]); with, for a
    /// variadic accessor, that callee's shape and the bindings its collector
    /// closes over. A subscript without keywords of an accessor that does not resolve
    /// passes them as written; one with keywords is refused (`call.keywords`),
    /// as is an accessor collecting `**kwargs` (`call.variadic.keywords`).
    pub fn place_subscript_operands(
        &self,
        ctx: &Context,
        target: &MethodCallee,
        receiver: &ExprTree,
        contract: &CheckedCallContract,
        sources: &[CheckedCallArgumentSource],
        arguments: &[PayloadTyArg],
    ) -> Result<(FilledCall, Option<(CallShape, DefaultBindings)>), EmitError> {
        let keywords = sources
            .iter()
            .filter(|source| matches!(source, CheckedCallArgumentSource::Keyword(_)))
            .count();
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
            return if keywords == 0 {
                let as_written = (0..sources.len()).collect();
                Ok((FilledCall::as_written(as_written), None))
            } else {
                self.refuse("call.keywords")
            };
        };
        let shape = self.shape(ctx, &callee)?;
        if shape.kw_variadic().is_some() {
            return self.refuse("call.variadic.keywords");
        }
        let Some(names) = subscript_keyword_names(&contract.arguments, &shape, keywords) else {
            return self.refuse("call.keywords");
        };
        let mut positional = Vec::new();
        let mut named = Vec::new();
        for (index, source) in sources.iter().enumerate() {
            match source {
                CheckedCallArgumentSource::Keyword(keyword) => {
                    named.push((names[*keyword].as_str(), index));
                }
                _ => positional.push(index),
            }
        }
        let bindings =
            || self.callee_bindings(ctx, (&resolved, &callee, &shape), receiver_ty, arguments);
        let filled = self.place_filled(ctx, &shape, bindings, (positional, named))?;
        let bindings = filled.collected.as_ref().map(|_| bindings()).transpose()?;
        Ok((filled, bindings.map(|bindings| (shape, bindings))))
    }

    /// [`Self::subscript_call_returning`]'s call: the receiver and the
    /// indexes, taken as a method call's operands are; then [`Self::accessor`] making each index's
    /// interior invalidations and the subscript's own.
    fn accessor_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
        result: Option<TypeHandle>,
    ) -> Result<Value, EmitError> {
        let Some(contract) = node.op.selected_call() else {
            return self.refuse("access.accessor_call");
        };
        if let CheckedOp::Index {
            object,
            index: CheckedParamArg::Attribute { .. },
            ..
        } = &node.op
        {
            return self.type_keyed_read(ctx, (expression, node), (*object, contract), result);
        }
        let (object, indexes, sources) = self.subscript_operands(node)?;
        let Some(receiver) = child(expression, object) else {
            return self.refuse("call.operand");
        };
        self.refuse_call_shapes(node, result)?;
        let shape = self.accessor_shape(ctx, expression, (node, contract), &sources)?;
        let lends_immutably = self.accessor_lends(&shape, contract)?;
        let mut arguments = vec![self.write_receiver(ctx, contract, receiver, lends_immutably)?];
        for (index, source) in indexes.iter().zip(&sources) {
            let Some(operand) = child(expression, *index) else {
                return self.refuse("call.operand");
            };
            arguments.push(self.write_argument(ctx, operand, binding(node, *source))?);
        }
        let (receiver, written) = self.accessor_operands(ctx, arguments, &shape)?;
        let Some(ty) = result.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        let call = AccessorCall {
            contract,
            shape,
            receiver,
            written,
            edge: AccessorEdge::AtCall(raise_conversion(node)),
        };
        let invalidations = indexes
            .iter()
            .filter_map(|index| self.evaluation_invalidation(child(expression, *index)?))
            .chain([CallInvalidation {
                facts: node.effects.invalidations.clone(),
                site: node.location(),
            }])
            .collect();
        self.accessor(ctx, node, call, (ResultRegister::Fresh, ty), invalidations)
    }

    /// Type-keyed subscript read `node`, `object[T]`, which `expression`
    /// evaluates: the receiver where written, the result, the raise flag, then
    /// the call of the accessor `contract` selected at the compile-time
    /// arguments the check solved, with no run-time argument, making the
    /// receiver's interior invalidations, unless the receiver is a call that
    /// has made its own, then its own, its result typed `result` when given. A
    /// literal compile-time index the check closed (`Grid(5)[1]`) is read this
    /// way too. It is a method call, whose result a binding stored next is
    /// produced in place.
    fn type_keyed_read(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
        (object, contract): (CheckedNodeId, &CheckedCallContract),
        result: Option<TypeHandle>,
    ) -> Result<Value, EmitError> {
        let Some(receiver) = child(expression, object) else {
            return self.refuse("call.operand");
        };
        self.refuse_call_shapes(node, result)?;
        let target = self.method_target(node)?;
        let lends_immutably = self.method_lends(&target, contract, (0, false))?;
        let receiver_value = self.receiver(ctx, contract, receiver, lends_immutably)?;
        let Some(ty) = result.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        let location = node.location();
        let dest = self.fresh(&location, None);
        let invalidations = self
            .evaluation_invalidation(receiver)
            .into_iter()
            .chain([CallInvalidation {
                facts: node.effects.invalidations.clone(),
                site: node.location(),
            }])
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
        let target = self.method_call_target(
            ctx,
            (contract, &instantiated_args(node)),
            target,
            (receiver_value, 0, None),
            ty,
        )?;
        let captures = self.captured_accesses(ctx, &contract.captures);
        self.call_op(
            ctx,
            target,
            vec![receiver_value],
            (dest, ty),
            CallTail {
                invalidations,
                edge: edge.as_ref(),
                captures,
            },
        )
    }

    /// Whether the accessor `target` a subscript bound by `contract` calls on
    /// `receiver` takes no run-time index, by its declared operand layout: a
    /// declared accessor's, or the requirement's a call through a bound
    /// selects.
    fn takes_no_index(
        &self,
        ctx: &Context,
        target: &MethodCallee,
        receiver: Value,
        contract: &CheckedCallContract,
    ) -> Result<bool, EmitError> {
        let (MethodCallee::Direct(symbol) | MethodCallee::Bound(symbol)) = target;
        let module = self.types.module();
        let receiver = self.value_tys.get(&receiver).copied();
        let operands = match self.callee(ctx, symbol)? {
            Some(callee) => Some(callee.operands.clone()),
            None => module
                .call_requirement(ctx, symbol, receiver, contract.refined_bound.as_deref())
                .map_err(|error| self.failed(&error))?
                .and_then(|requirement| CalleeSignature::of_requirement(ctx, requirement)),
        };
        Ok(operands.is_some_and(|operands| operands.layout.is_empty()))
    }

    /// The compile-time arguments subscript `node`'s call, bound by
    /// `contract`, carries: one per argument the contract binds, named by its
    /// declaration's keyword. An argument a compile-time index passes, whose
    /// operand is among `indexes`, evaluated to `operands`, carries the
    /// expression the index denotes ([`Self::compile_time_index`]); one that
    /// would convert at its parameter's type is refused
    /// (`access.index_conversion`).
    fn subscript_param_args(
        &self,
        ctx: &Context,
        node: &CheckedExpr,
        contract: &CheckedCallContract,
        (indexes, operands): (&[CheckedNodeId], &[Value]),
    ) -> Result<Vec<PayloadParamArg>, EmitError> {
        let index_location = indexes
            .first()
            .filter(|_| matches!(node.op, CheckedOp::Index { .. }))
            .and_then(|index| self.tables.expression(*index))
            .map(CheckedExpr::location);
        let list = contract
            .param_decls
            .and_then(|list| list.dyn_cast::<GeneratorType>(ctx));
        let declared = (list.as_deref()).map(|list| DeclaredParams::new(ctx, list));
        let declared = (declared.as_ref()).map_or(&[][..], DeclaredParams::params);
        let mut arguments = Vec::new();
        let mut passed = None;
        for (position, parameter) in contract.parameter_arguments.iter().enumerate() {
            let declaration = declared.get(position);
            let name = optional_name(declaration.map(CompileTimeParam::keyword));
            for argument in &parameter.arguments {
                if argument.operand.is_some() && argument.operand == index_location {
                    passed = Some((position, declaration));
                }
                arguments.push(PayloadParamArg {
                    name: name.clone(),
                    value: false,
                    expr: OptionalParam::Absent,
                });
            }
        }
        if let Some((position, declaration)) = passed {
            if let Some((param, operand)) = declaration.zip(operands.first())
                && matches!(param.decl, DeclExtra::Value { .. })
                && !param.is_variadic()
                && !AstType(param.input).is_symbolic(ctx)
                && let Some(found) = self.value_tys.get(operand)
                && literal_materializes_to(ctx, *found, param.input)
            {
                return self.refuse("access.index_conversion");
            }
            if let [argument] = arguments.as_mut_slice() {
                let own = (position, declared.len());
                if let Some(index) = self.compile_time_index(ctx, node, indexes, own)? {
                    argument.expr = OptionalParam::Some(index);
                }
            }
        }
        Ok(arguments)
    }

    /// The expression the compile-time index `indexes` of subscript
    /// `node` denotes, at its parameter's position among the accessor's own
    /// (`own`) ([`index_parameter`]). One the check recorded no argument for
    /// is refused (`access.index_binder`).
    fn compile_time_index(
        &self,
        ctx: &Context,
        node: &CheckedExpr,
        indexes: &[CheckedNodeId],
        own: (usize, usize),
    ) -> Result<Option<ParamKey>, EmitError> {
        let literal_index = indexes
            .first()
            .and_then(|index| self.tables.expression(*index))
            .is_none_or(|index| matches!(index.op, CheckedOp::Int(_)));
        match index_parameter(ctx, &instantiated_args(node), own, literal_index) {
            IndexParameter::Solved(expr) => Ok(expr),
            IndexParameter::Rebuilt => self.refuse("access.index_binder"),
        }
    }

    /// Erase the definition of `value`, a compile-time index its call does
    /// not pass, while nothing uses it and it has no effect, then, in turn, of
    /// each register only such a definition read. The registers stay numbered,
    /// their numbers left as gaps.
    fn retire_unpassed(&mut self, ctx: &mut Context, value: Value) {
        let mut pending = vec![value];
        while let Some(value) = pending.pop() {
            if !self.value_regs.contains_key(&value) || value.is_used(ctx) {
                continue;
            }
            let DefiningEntity::Op(op) = value.defining_entity() else {
                continue;
            };
            let results: Vec<Value> = op.deref(ctx).results().collect();
            if results.iter().any(|result| result.is_used(ctx)) || !would_be_trivially_dead(ctx, op)
            {
                continue;
            }
            pending.extend(op.deref(ctx).operands());
            for result in results {
                self.value_regs.remove(&result);
                self.value_spans.remove(&result);
                self.value_tys.remove(&result);
            }
            Operation::erase(op, ctx);
        }
    }
}

/// The index node a subscript's bracket argument `argument` passes, a
/// keyword's included; none for an attribute.
fn index_value(argument: &CheckedParamArg) -> Option<CheckedNodeId> {
    match argument {
        CheckedParamArg::Value(value) => Some(*value),
        CheckedParamArg::Named { value, .. } => index_value(value),
        CheckedParamArg::Attribute { .. } => None,
    }
}

/// The argument source each of a subscript's bracket arguments `args`
/// serves, in source order: its positional ones and its keyword ones each
/// numbered apart, as the check binds them.
fn argument_sources(args: &[CheckedSubscriptArg]) -> Vec<CheckedCallArgumentSource> {
    let (mut positional, mut keyword) = (0, 0);
    args.iter()
        .map(|argument| {
            if argument.is_keyword() {
                keyword += 1;
                CheckedCallArgumentSource::Keyword(keyword - 1)
            } else {
                positional += 1;
                CheckedCallArgumentSource::Positional(positional - 1)
            }
        })
        .collect()
}

/// The expression a subscript's compile-time index denotes, as a call of
/// an accessor taking no run-time index carries it beside the solved
/// argument ([`index_parameter`]).
#[derive(Debug, Clone, PartialEq, Eq)]
enum IndexParameter {
    /// The expression the check's solved argument denotes, none when the
    /// attribute it is closes it.
    Solved(Option<ParamKey>),
    /// The expression the enclosing binders build, which the check
    /// records no argument for.
    Rebuilt,
}

/// The expression the compile-time index of a subscript denotes.
///
/// It is read from the compile-time arguments the check solved for the
/// accessor, `instantiated`, at the index parameter's `position` among
/// the accessor's own `count` parameters, which end `instantiated` (a
/// struct's parameters and a `ref self`'s binders come first). The index
/// is an integer literal when `literal_index`. A residual argument built
/// from the enclosing binders (`self[Self.Ts.length - 1 - i]`) is that
/// expression, which the elaborator evaluates per instance. A parameter
/// attribute the check closed from an operation (`t[N + 1]`) is its
/// value, as Mojo's call carries it. Any other index, and one the check
/// recorded no argument for, is rebuilt from its binders.
fn index_parameter(
    ctx: &Context,
    instantiated: &[PayloadTyArg],
    (position, count): (usize, usize),
    literal_index: bool,
) -> IndexParameter {
    let argument = instantiated
        .len()
        .checked_sub(count)
        .filter(|_| position < count)
        .and_then(|own| instantiated.get(own + position))
        .and_then(PayloadTyArg::as_key);
    match argument {
        Some(key) => {
            if key.is_constant(ctx) && literal_index {
                IndexParameter::Rebuilt
            } else if !key.is_aggregate(ctx) && !is_function_or_memory(ctx, key) {
                IndexParameter::Solved(Some(key))
            } else if !literal_index && PayloadTyArg::Val(key).is_parameter_attribute(ctx) {
                IndexParameter::Solved((!is_symbolic(ctx, key, false)).then_some(key))
            } else {
                IndexParameter::Rebuilt
            }
        }
        None => IndexParameter::Rebuilt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_dialect::kgen::param::PayloadBinder;
    use mojito_dialect::kgen::param::attrs::ParamDeclRefAttr;
    use mojito_dialect::kgen::param::binder::{ParamId, ParamRef};

    /// A read of the `Int` parameter `i` of the function `f`.
    fn residual(ctx: &Context) -> ParamKey {
        let binder = ParamRef {
            id: ParamId::new("f", 0),
            name: "i".into(),
        };
        ParamDeclRefAttr::get(ctx, PayloadBinder::from_ref(&binder), AstType::int(ctx).0)
    }

    /// The closed string argument `"a"`.
    fn attribute(ctx: &Context) -> PayloadTyArg {
        PayloadTyArg::Val(ParamKey::string_literal(ctx, "a"))
    }

    #[test]
    fn a_compile_time_index_reads_its_solved_residual() {
        let ctx = Context::new();
        let residual = residual(&ctx);
        let solved = [PayloadTyArg::Val(residual)];
        for literal_index in [false, true] {
            assert_eq!(
                index_parameter(&ctx, &solved, (0, 1), literal_index),
                IndexParameter::Solved(Some(residual))
            );
        }
    }

    #[test]
    fn a_compile_time_index_closed_from_an_operation_is_its_attribute() {
        let ctx = Context::new();
        let attribute = attribute(&ctx);
        assert!(attribute.is_parameter_attribute(&ctx));
        assert_eq!(
            index_parameter(&ctx, std::slice::from_ref(&attribute), (0, 1), false),
            IndexParameter::Solved(attribute.as_key())
        );
    }

    #[test]
    fn a_literal_or_unsolved_compile_time_index_is_rebuilt() {
        let ctx = Context::new();
        let int = PayloadTyArg::Ty(AstType::int(&ctx).0);
        assert_eq!(
            index_parameter(&ctx, &[attribute(&ctx)], (0, 1), true),
            IndexParameter::Rebuilt
        );
        assert_eq!(
            index_parameter(&ctx, &[], (0, 1), false),
            IndexParameter::Rebuilt
        );
        assert_eq!(
            index_parameter(&ctx, &[int.clone(), int], (0, 1), false),
            IndexParameter::Rebuilt
        );
    }

    #[test]
    fn a_compile_time_index_is_read_among_the_accessors_own_parameters() {
        let ctx = Context::new();
        let residual = residual(&ctx);
        let solved = [
            PayloadTyArg::Ty(AstType::int(&ctx).0),
            PayloadTyArg::Ty(AstType::bool(&ctx).0),
            PayloadTyArg::Val(residual),
        ];
        for own in [(0, 1), (1, 2)] {
            assert_eq!(
                index_parameter(&ctx, &solved, own, false),
                IndexParameter::Solved(Some(residual))
            );
        }
        for own in [(0, 2), (0, 4)] {
            assert_eq!(
                index_parameter(&ctx, &solved, own, false),
                IndexParameter::Rebuilt
            );
        }
    }
}
