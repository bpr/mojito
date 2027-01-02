//! Subscript reads through an accessor, the counterpart of upstream's
//! subscript emission: `a[i]` is the `kgen.call` of the `__getitem__` the
//! check selected, its receiver operand 0, as the method call
//! `a.__getitem__(i)` is ([`crate::methods`]), and `v[T]` the call of its
//! `__getitem_param__[T]`. A call through a trait bound is the
//! `kgen.call_param` of the requirement's witness, as a method call's is.
//!
//! An index is an operand only where its accessor takes it as one, which the
//! accessor's name decides before anything is emitted, as upstream's
//! `emitGetterSetterAccess` decides it: a `__getitem_param__` takes its index
//! as a compile-time argument, so `v[T]` is built as the method call it is
//! ([`Emitter::member_call`]), and the absent index of `p[]` passes nothing.
//!
//! One Mojito-only shape is kept here: the result of a subscript read through
//! `__getitem__` is never produced in place ([`Emitter::subscript_calls`]), a
//! divergence on `docs/roadmap.md`'s `mojo-shape` track. A keyword subscript
//! (`s[byte=0:1]`) evaluates its arguments in source order and passes each
//! keyword one at the parameter its contract binds it to, as a call's are.

use mojito_ast::call::CompileTimeParam;
use mojito_dialect::kgen::declared_params::DeclaredParams;
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::types::PayloadTyArg;
use pliron::context::Context;
use pliron::linked_list::ContainsLinkedList;
use pliron::r#type::TypeHandle;
use pliron::value::{DefiningEntity, Value};

use crate::expr_tree::ExprTree;
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallContract, CheckedExpr, CheckedNodeId, CheckedOp,
    CheckedParamArg, CheckedSubscriptArg, ConversionMaterialization,
};
use mojito_common::token::SourceSpan;
use mojito_dialect::call_contract::CallShape;
use mojito_dialect::mojito::call::{OptionalParam, PayloadParamArg, optional_name};

use crate::arguments::Argument;
use crate::call_defaults::DefaultBindings;
use crate::call_shape::{resolve_callee, subscript_keyword_names};
use crate::calls::{CallInvalidation, CallTail, CollectorOperand, child, raise_conversion};
use crate::collectors::{Element, owns_elements};
use crate::defaults::FilledCall;
use crate::dlvalues::WriteBacks;
use crate::emitter::{EmitError, Emitter};
use crate::methods::{MethodCallee, instantiated_args};
use crate::operand_bindings::OperandBinding;
use crate::pair_reads::LoadedOperands;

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
/// then a setter's value; how the error it raises converts; and what it stores
/// back once it has returned.
pub struct AccessorCall<'c> {
    pub contract: &'c CheckedCallContract,
    pub shape: AccessorShape,
    pub receiver: Value,
    pub written: Vec<Written>,
    pub conversion: Option<&'c ConversionMaterialization>,
    pub write_backs: WriteBacks<'c>,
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
    /// Whether the accessor's collector owns what it gathers.
    pub fn owns_elements(&self) -> bool {
        (self.collects.as_ref()).is_some_and(|(shape, _)| owns_elements(shape))
    }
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

impl<'a> Emitter<'a> {
    /// Subscript read `node`, which `expression` evaluates, through the
    /// accessor the check selected: the receiver, read at the call's setup
    /// when the accessor reads it by value; the indexes in source order, each
    /// as the parameter it binds takes it, a keyword one passed at its
    /// parameter ([`Self::place_subscript_operands`]), a variadic accessor's
    /// overflow in a collector ([`crate::collectors`]); the call's raise flag,
    /// numbered before its result; and the call of the accessor over the
    /// receiver and the indexes, making each index's interior
    /// invalidations, keyword ones included, then the subscript's, its error
    /// region after it when it raises. A `__getitem_param__` is called as a
    /// method with no operand ([`Self::member_call`]).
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

    /// The receiver and the indexes of subscript `target`, whose core is `node`,
    /// each written as its getter, bound by `getter`, takes it, in the getter's
    /// shape.
    pub fn write_getter<'e>(
        &mut self,
        ctx: &mut Context,
        (target, node): (&'e ExprTree, &CheckedExpr),
        getter: &CheckedCallContract,
    ) -> Result<(AccessorShape, Vec<Argument<'e>>), EmitError>
    where
        'a: 'e,
    {
        let (object, indexes, sources) = self.subscript_operands(node)?;
        let Some(receiver) = child(target, object) else {
            return self.refuse("call.operand");
        };
        let shape = self.accessor_shape(ctx, target, (node, getter), &sources)?;
        let lends = self.accessor_lends(&shape, getter)?;
        let mut arguments = vec![self.write_receiver(ctx, getter, receiver, lends)?];
        for (index, source) in indexes.iter().zip(&sources) {
            let Some(operand) = child(target, *index) else {
                return self.refuse("call.operand");
            };
            let binding = OperandBinding::of_argument(getter, *source);
            arguments.push(self.write_argument(ctx, operand, binding)?);
        }
        Ok((shape, arguments))
    }

    /// The operands of the getter of subscript `target`, whose core is `node`, as
    /// the getter, bound by `getter`, takes them: those of a read being loaded
    /// ([`Self::load_pair_read`]), else evaluated here; and what the call stores
    /// back.
    pub fn getter_operands<'e>(
        &mut self,
        ctx: &mut Context,
        (target, node): (&'e ExprTree, &CheckedExpr),
        getter: &CheckedCallContract,
    ) -> Result<(LoadedOperands, WriteBacks<'e>), EmitError>
    where
        'a: 'e,
    {
        if let Some(loaded) = self.loaded_operands.remove(&node.id) {
            return Ok((loaded, Vec::new()));
        }
        let (shape, arguments) = self.write_getter(ctx, (target, node), getter)?;
        let (receiver, written, write_backs) = self.accessor_operands(ctx, arguments, &shape)?;
        let loaded = LoadedOperands {
            shape,
            receiver,
            written,
        };
        Ok((loaded, write_backs))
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
    /// `invalidations`, its error region after it when it raises.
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
            conversion,
            write_backs,
        } = call;
        let AccessorShape {
            callee,
            filled,
            collects,
        } = shape;
        let (_, indexes, _) = self.subscript_operands(node)?;
        let arguments = accessor_arguments(node, contract);
        let param_args = bound_parameters(ctx, contract);
        let count = filled.placed.len();
        let spread = collects.as_ref().and_then(|_| filled.collector_position());
        // A declared accessor's `kgen.call` passes its receiver as operand
        // 0; a witness's call carries it apart.
        let leading = usize::from(matches!(callee, MethodCallee::Direct(_)));
        let location = node.location();
        let edge = self.raise_edge(
            ctx,
            (contract.raises.map(TypeHandle::from), conversion),
            &location,
        )?;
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
        let written: Vec<Option<Value>> = written.iter().map(Written::value).collect();
        let Some(operands) = filled.operands(&written, &defaults) else {
            return self.refuse("call.operand");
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
                write_backs,
            },
        )?;
        if let DefiningEntity::Op(call) = value.defining_entity() {
            self.subscript_calls.insert(call);
        }
        if matches!(result, ResultRegister::Late(_)) {
            self.define_late(ctx, value);
        }
        Ok(value)
    }

    /// The receiver, the index nodes, and the argument sources they serve
    /// of subscript `node`, an index or a multi-index, `p[]` having no index;
    /// one whose index is an attribute is refused.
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
                Some(value) if self.is_empty_subscript(value) => {
                    Ok((*object, Vec::new(), Vec::new()))
                }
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

    /// Whether `index` is the absent index of `p[]`, which passes no operand.
    fn is_empty_subscript(&self, index: CheckedNodeId) -> bool {
        (self.tables.expression(index))
            .is_some_and(|index| matches!(index.op, CheckedOp::EmptySubscript))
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
    /// indexes, taken as a method call's operands are; then [`Self::accessor`]
    /// making each index's interior invalidations and the subscript's own. A
    /// `__getitem_param__` is the method call `a.__getitem_param__[i]()`.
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
            let Some(receiver) = child(expression, *object) else {
                return self.refuse("call.operand");
            };
            return self.member_call(ctx, (expression, node), (receiver, &[]), (false, result));
        }
        self.refuse_call_shapes(node, result)?;
        let (loaded, write_backs) = self.getter_operands(ctx, (expression, node), contract)?;
        let LoadedOperands {
            shape,
            receiver,
            written,
        } = loaded;
        let (_, indexes, _) = self.subscript_operands(node)?;
        let Some(ty) = result.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        let call = AccessorCall {
            contract,
            shape,
            receiver,
            written,
            conversion: raise_conversion(node),
            write_backs,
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

/// The parameters a call bound by `contract` binds arguments to, one per
/// argument, each named by its declaration's keyword.
pub fn bound_parameters(ctx: &Context, contract: &CheckedCallContract) -> Vec<PayloadParamArg> {
    let list = (contract.param_decls).and_then(|list| list.dyn_cast::<GeneratorType>(ctx));
    let declared = (list.as_deref()).map(|list| DeclaredParams::new(ctx, list));
    let declared = (declared.as_ref()).map_or(&[][..], DeclaredParams::params);
    (contract.parameter_arguments.iter().enumerate())
        .flat_map(|(position, parameter)| {
            let argument = PayloadParamArg {
                name: optional_name(declared.get(position).map(CompileTimeParam::keyword)),
                value: false,
                expr: OptionalParam::Absent,
            };
            std::iter::repeat_n(argument, parameter.arguments)
        })
        .collect()
}
