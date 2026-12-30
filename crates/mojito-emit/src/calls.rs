//! Calls, the counterpart of upstream's call emission (`emitCall`,
//! `IREmitter.cpp`): a direct call of a function the check selected, its
//! operands in source order, its `kgen.call`, and the error region a
//! throwing call is followed by (`addErrorRegions`); an `external_call`,
//! its `pop.external_call` over operands bound as a call's are; a scalar's
//! nullary construction, its zero; a `copy=` construction, the call of
//! the struct's copy initializer, or its fieldwise copy when it declares
//! none; and a construction through an initializer's witness, the
//! `kgen.call_param` of that witness ([`Emitter::initializer_witness_call`]).
//! A call op is a `kgen.call`, a `kgen.call_param`, or, of a function
//! value, a `kgen.call_indirect` or a `mojito.call_method`
//! ([`CallTarget`], [`crate::callables`]).
//!
//! An operand is built as upstream's call emission builds it for the
//! parameter it binds ([`OperandBinding`]): a `mut` or `ref` argument is its
//! place's mutable `!lit.ref`; a `read` of a place is read where the place
//! lies at the call's setup, after the other operands, or passed as the
//! place's immutable `!lit.ref` when the check judged it by address; a
//! temporary its producer returns through memory, or a constant owning
//! droppable storage, is held in a call-result slot
//! (`$call_result_tmp_r<N>`, upstream's `__call_result_tmp__`) that a
//! `read` parameter reads, or lends when it takes the temporary by
//! address, and an owning one takes; a `^` transfer of a
//! whole local is forwarded at the setup, after every read. An
//! `@implicit` conversion is its temporary ([`crate::conversions`]); a
//! by-address `read` of a temporary no storage holds passes a hidden
//! `$mat_r<N>` slot's reference, and of a loan-carrying result its
//! call-result slot's, which holds the loans; a temporary the check
//! materialized passes its owner's slot. A temporary borrowing caller
//! storage is anchored for the call ([`Emitter::flush_anchors`]): in its
//! call-result slot when it returns through memory, else in a hidden
//! `$arg_loan_r<N>` slot holding its loans, kept alive until the
//! construct consuming it ends, as upstream keeps a temporary argument
//! live until its call returns. A call whose reference result is read
//! returns its `!lit.ref` handle ([`Emitter::call_returning`]), which
//! [`crate::references`] holds; a reference result read as a value is
//! read at its consumer's setup, after the setup's other reads
//! ([`AwaitedSetup`]), and a place below one is retained or passed by
//! address through its handle. A display or an initializer list bound to a
//! parameter is typed by it, so it is built as the argument's conversion,
//! at its consumer's setup: its elements' lvalue work where written, then
//! its element reads, its construction, and its temporary's binding and
//! forward at the setup ([`Emitter::bound_operand`]); one a receiver or an
//! operator takes is built where written. A call's transfers of its
//! arguments' loans into a destination follow its `kgen.call`, before its
//! error region ([`Emitter::call_op`]).
//!
//! A call's written arguments are evaluated in source order, a keyword
//! one after the positional ones, and passed one per declared parameter
//! in parameter order, each keyword operand at the parameter it names, as
//! upstream's call emission passes them ([`crate::call_shape`]); the setup
//! ranks its reads and forwards by parameter ([`CallSetup::rank`]). Each
//! default a call leaves out is built right before its call op and passed at
//! its parameter ([`crate::defaults`]), and the collector of a call's `*args`
//! right after them ([`crate::collectors`]). A call whose error the check
//! converts to its context's error type raises through a slot of its own, and
//! its error region converts the error into the nearest error slot
//! ([`Emitter::converted_error`]), as upstream's `emitRaise` converts a raised
//! value to its error slot's type. A pack a call unpacks among its arguments
//! (`show(0, *args)`) is read where it is written
//! ([`Emitter::unpacked_operand`]) and becomes its callee's collector, or a
//! segment of it ([`crate::collectors`]). A `**kwargs` callee is refused by
//! label. A call records the accesses it makes to the owners the closures it
//! reaches capture ([`crate::closure_storage`]).

use mojito_checked::ast_type::AstType;
use mojito_dialect::call_contract::{CallShape, no_binders};
use mojito_dialect::kgen::module::Callee;
use mojito_dialect::kgen::param::type_attrs::GetWitnessAttr;
use mojito_dialect::kgen::param::type_value::type_expr;
use mojito_dialect::lit::origin::single_place;
use mojito_dialect::mojito::{RuntimePackType, VariadicPackType};
use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::{DefiningEntity, Value};

use crate::operand_bindings::OperandBinding;
use mojito_ast::ast::{ArgConvention, InfixOp};
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallContract, CheckedConstruction, CheckedExpr, CheckedKwArg,
    CheckedNodeId, CheckedOp, CheckedParameter, CheckedTables, ConversionMaterialization,
    ImplicitOp, InteriorInvalidation, MlirOpKind, TransferVerdict, VariantOp,
};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::declaration::ResultConvention;
use mojito_dialect::hlcf::ops::{IfOp, YieldOp, new_op};
use mojito_dialect::import::pointer_conversion;
use mojito_dialect::kgen::call::{CallIndirectOp, CallOp, CallParamOp, FuncSymbolAttr};
use mojito_dialect::kgen::declared_params::DeclaredParams;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::kgen::types::{
    GeneratorType, ParamType, StructType as LiteralStructType, VariantType,
};
use mojito_dialect::lifecycle_rules::initializer_arguments;
use mojito_dialect::lit::ops::{ErrorReturnOp, TryRaiseOp};
use mojito_dialect::lit::ownership::MarkInitializedOp;
use mojito_dialect::lit::type_decl_info::is_trivially_register_passable_leaf;
use mojito_dialect::lit::types::{OriginMutSlot, RefType, StructType};
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp, VarDeclOp};
use mojito_dialect::location::RegSpan;
use mojito_dialect::mojito::call::{
    CallAttr, CallIndirectAttr, CallMethodOp, CallParamAttr, CapturesAttr, MethodCallAttr,
    OptionalConvention, OptionalParam, PayloadParamArg, PayloadResultAdapter, import_spread,
    optional_name, set_captures,
};
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::mojito::slot::{PayloadUseMode, RefMakeOp, VarStoreAttr, VarUseAttr, referent};
use mojito_dialect::named_types::ScalarKind;
use mojito_dialect::place::{Place, Proj, StoredHandle, UseMode, place_handle_ty, stored_handle};
use mojito_dialect::pop::call::ExternalCallOp;
use mojito_dialect::pop::memory::pointer_struct;
use mojito_dialect::slots::{ARG_LOAN_SLOT, CALL_RESULT_SLOT};
use mojito_dialect::type_facts::owns_droppable_storage;
use mojito_dialect::types::{PayloadTyArg, dyn_cast, isa};
use mojito_dialect::value::Const;
use mojito_dialect::variadic_list::bind_collector_origin;
use mojito_hir::hir::HirExpr;
use mojito_symbol::symbol::{OverloadLookup, struct_template};

use crate::call_defaults::DefaultBindings;
use crate::call_shape::ShapedCallee;
use crate::closure_analysis::NestedInfo;
use crate::closure_storage::CapturedAccesses;
use crate::collector_rules::pack_value_type;
use crate::collectors::{Gathered, Postlude};
use crate::conversions::owned_temporary;
use crate::defaults::FilledCall;
use crate::emitter::{EmitError, Emitter, yields_nothing};
use crate::exprs::Uses;
use crate::loans::TransferRoots;
use crate::origin_loans::anchors_call_arguments;
use crate::places::read_origin;
use crate::thunks::crossing;

/// The reads and forwards a call's setup holds until its last operand is
/// evaluated, as upstream's call emission reads every `read` place and
/// takes every owned operand at the call: a read of a place no reference
/// reaches, and the forward of an operand the call consumes, which every
/// read precedes. Each is held with the argument source it serves
/// ([`CallSetup::serve`]), `None` for a receiver's or an operator's
/// operand, by which a call's setup ranks them ([`Emitter::close_setup`]).
#[derive(Default)]
pub struct CallSetup {
    reads: Vec<(Option<CheckedCallArgumentSource>, Ptr<Operation>)>,
    forwards: Vec<(Option<CheckedCallArgumentSource>, Ptr<Operation>)>,
    serving: Option<CheckedCallArgumentSource>,
}

impl CallSetup {
    /// Hold what is deferred from now on as serving the argument
    /// `source`, `None` for a receiver's or an operator's operand.
    pub const fn serve(&mut self, source: Option<CheckedCallArgumentSource>) {
        self.serving = source;
    }

    /// Move the ops `emitter` appended to its block after its first
    /// `before` ops to the setup: every one of them when the operand is
    /// read at the setup (`read`), else its last when it forwards a slot's
    /// value out of it.
    pub fn defer(&mut self, emitter: &Emitter<'_>, ctx: &Context, before: usize, read: bool) {
        let ops: Vec<Ptr<Operation>> = emitter.block().deref(ctx).iter(ctx).skip(before).collect();
        if read {
            for op in &ops {
                op.unlink(ctx);
            }
            self.reads
                .extend(ops.into_iter().map(|op| (self.serving, op)));
        } else if let Some(last) = ops.last().filter(|last| forwards_slot(ctx, **last)) {
            last.unlink(ctx);
            self.forwards.push((self.serving, *last));
        }
    }

    /// Move the ops `emitter` appended to its block after `after` (from the
    /// block's head when `None`) to the setup ahead of every other, since a
    /// call's receiver ranks first: every one of them but a slot's declaration
    /// when the receiver is read at the setup (`read`), else its last when it
    /// forwards a slot's value out of it.
    pub fn defer_first(
        &mut self,
        emitter: &Emitter<'_>,
        ctx: &Context,
        after: Option<Ptr<Operation>>,
        read: bool,
    ) {
        let mut receiver = Self::default();
        let tail = emitter.block().deref(ctx).get_tail();
        if read {
            receiver.defer_after(emitter, ctx, after);
        } else if let Some(last) =
            tail.filter(|last| Some(*last) != after && forwards_slot(ctx, *last))
        {
            last.unlink(ctx);
            receiver.forwards.push((None, last));
        }
        receiver.reads.append(&mut self.reads);
        receiver.forwards.append(&mut self.forwards);
        receiver.serving = self.serving;
        *self = receiver;
    }

    /// Move every op `emitter` appended to its block after `after` (from the
    /// block's head when `None`) to the setup's reads; a slot's declaration
    /// stays at the head.
    pub fn defer_after(
        &mut self,
        emitter: &Emitter<'_>,
        ctx: &Context,
        after: Option<Ptr<Operation>>,
    ) {
        let ops: Vec<Ptr<Operation>> = emitter
            .block()
            .deref(ctx)
            .iter(ctx)
            .skip_while(|op| after.is_some_and(|after| *op != after))
            .skip(usize::from(after.is_some()))
            .filter(|op| !Operation::is_op::<VarDeclOp>(*op, ctx))
            .collect();
        for op in &ops {
            op.unlink(ctx);
        }
        self.reads
            .extend(ops.into_iter().map(|op| (self.serving, op)));
    }

    /// Rank the setup's reads and its forwards each by the parameter order
    /// `contract` binds the arguments they serve in, a receiver's first, as
    /// upstream's call setup reads its operands and its call consumes them;
    /// the sort is stable, and an argument `contract` names no parameter
    /// for goes last.
    pub fn rank(&mut self, contract: &CheckedCallContract) {
        let rank = |source: &Option<CheckedCallArgumentSource>| {
            source.map_or(0, |source| {
                contract
                    .arguments
                    .iter()
                    .position(|argument| argument.source == source)
                    .map_or(usize::MAX, |slot| slot + 1)
            })
        };
        self.reads.sort_by_key(|(source, _)| rank(source));
        self.forwards.sort_by_key(|(source, _)| rank(source));
    }

    /// Append the setup's reads, then its forwards, to `emitter`'s block.
    pub fn close(self, emitter: &Emitter<'_>, ctx: &Context) {
        for (_, op) in self.reads.into_iter().chain(self.forwards) {
            op.insert_at_back(emitter.block(), ctx);
        }
    }
}

/// A call's, an accessor's, or a method's reference result its
/// consumer's setup reads: the call, and, once its read begins, where.
pub struct AwaitedSetup {
    call: CheckedNodeId,
    start: AwaitedStart,
}

/// Where an awaited reference result's read begins in its block: not yet
/// known, at the block's head, or after an op.
#[derive(Clone, Copy)]
pub enum AwaitedStart {
    Unbuilt,
    Head,
    After(Ptr<Operation>),
}

/// The conversion the error call `node` raises takes to the error type
/// its context propagates ([`CheckedCallee::raise_conversion`]).
pub fn raise_conversion(node: &CheckedExpr) -> Option<&ConversionMaterialization> {
    node.op.callee()?.raise_conversion.as_deref()
}

/// A raising call's edge: the flag it defines, the error slot it writes,
/// the error's type, and the conversion of the error to its context's
/// error type, with the site it is located at.
pub struct RaiseEdge {
    flag: (u32, RegSpan),
    slot: VarId,
    ty: TypeHandle,
    conversion: Option<(ConversionMaterialization, SourceSpan)>,
}

/// What a call of a declared function carries beside its positional
/// operands ([`Emitter::function_call`]): the closure whose lifted body it
/// calls by name, on its storage when it has one
/// ([`Emitter::closure_receiver`]), its keyword arguments, whether
/// a lone `copy=` keyword over a simple place is read as a copy
/// construction's source ([`Emitter::copy_source`]), its compile-time
/// arguments, its parameter arguments, the instance a static call's
/// spelled type names, the type its result is read as when not the
/// node's, whether its positional arguments may anchor the temporaries
/// borrowing caller storage, and whether it installs the loan transfers its
/// check recorded, which a static method call does not.
pub struct FunctionCall {
    pub closure: Option<NestedInfo>,
    pub keywords: Vec<CheckedKwArg>,
    pub copies: bool,
    pub arguments: Vec<PayloadTyArg>,
    pub param_args: Vec<PayloadParamArg>,
    pub receiver: Option<AstType>,
    pub result: Option<TypeHandle>,
    pub anchors: bool,
    pub transfers: bool,
}

/// Interior invalidations a call makes, reported at `site`
/// ([`Emitter::invalidate_after_call`]).
pub struct CallInvalidation {
    pub facts: Vec<InteriorInvalidation>,
    pub site: SourceSpan,
}

/// What follows a call's op beside its collector's postlude
/// ([`Emitter::collecting_call_op`]): the interior invalidations it makes,
/// the raise edge it raises through, its call node with the roots its
/// transfers name, and what the closures it reaches add to it.
#[derive(Default)]
pub struct CallTail<'a> {
    pub invalidations: Vec<CallInvalidation>,
    pub edge: Option<&'a RaiseEdge>,
    pub transfers: Option<(&'a CheckedExpr, &'a TransferRoots)>,
    pub captures: CapturedAccesses,
}

impl<'a>
    From<(
        Option<&'a RaiseEdge>,
        Option<(&'a CheckedExpr, &'a TransferRoots)>,
    )> for CallTail<'a>
{
    fn from(
        (edge, transfers): (
            Option<&'a RaiseEdge>,
            Option<(&'a CheckedExpr, &'a TransferRoots)>,
        ),
    ) -> Self {
        Self {
            edge,
            transfers,
            ..Self::default()
        }
    }
}

/// What a call calls, as upstream's call emission picks its op: a
/// declared function's `kgen.call`, at its compile-time parameters
/// `param_args`, the instance a static call's spelled type names
/// `receiver` carried beside; a requirement's `kgen.call_param` of a
/// witness, through a trait bound or of an initializer, carrying `gap`; or
/// the value operand 0 is ([`crate::callables`]), a function value's
/// `kgen.call_indirect` or, through a `def(...)` bound, its `__call__`'s
/// `mojito.call_method`.
pub enum CallTarget {
    Function {
        callee: FuncSymbolAttr,
        param_args: Vec<PayloadParamArg>,
        receiver: Option<AstType>,
    },
    Witness {
        witness: GetWitnessAttr,
        gap: CallParamAttr,
    },
    Value(CallIndirectAttr),
    Bound(MethodCallAttr),
}

impl CallTarget {
    /// The `kgen.call` of `callee`, with no parameter arguments or static
    /// receiver.
    pub const fn function(callee: FuncSymbolAttr) -> Self {
        Self::Function {
            callee,
            param_args: Vec::new(),
            receiver: None,
        }
    }

    /// Call the target at the parameter arguments `param_args`.
    pub fn set_param_args(&mut self, param_args: Vec<PayloadParamArg>) {
        let held = match self {
            Self::Function {
                param_args: held, ..
            } => held,
            Self::Witness { gap, .. } => &mut gap.param_args,
            Self::Value(gap) => &mut gap.param_args,
            Self::Bound(gap) => &mut gap.param_args,
        };
        *held = param_args;
    }

    /// The operand the positions of the target's arguments count from: a
    /// function's receiver is its first argument, where any other target
    /// carries its receiver, or the value it calls, ahead of them.
    fn arguments_start(&self) -> usize {
        match self {
            Self::Function { .. } => 0,
            Self::Witness { gap, .. } => usize::from(gap.receiver),
            Self::Value(_) | Self::Bound(_) => 1,
        }
    }

    /// Give the target's parameters for its collector's origin the one of the
    /// collector of the type `passed` ([`bind_collector_origin`]).
    fn bind_collector_origin(&mut self, ctx: &Context, passed: TypeHandle) {
        let (params, arguments) = match self {
            Self::Function { callee, .. } => (callee.signature, &mut callee.arguments),
            Self::Witness { gap, .. } => (gap.param_decls, &mut gap.instantiated_args),
            Self::Value(gap) => (gap.param_decls, &mut gap.instantiated_args),
            Self::Bound(gap) => (gap.param_decls, &mut gap.instantiated_args),
        };
        bind_collector_origin(ctx, params, arguments, passed);
    }
}

/// The collector a call passes its callee's `*args`
/// ([`Emitter::collecting_call_op`]): its operand position, and the
/// postlude keeping its referents live, its values spanned at the call's
/// `span`, its ops at the call's `location`, the construct's when `None`.
pub struct CollectorOperand {
    pub position: usize,
    pub postlude: Postlude,
    pub span: SourceSpan,
    pub location: Option<SourceSpan>,
}

impl<'a> Emitter<'a> {
    /// The direct call `node`, which `expression` evaluates, of `name`: a
    /// scalar's nullary construction is its zero, a `copy=` construction the
    /// struct's copy ([`Self::copy_construction`]), and a construction through
    /// an initializer's witness that witness's call
    /// ([`Self::initializer_witness_call`]); any other call is its operands,
    /// the interior invalidations the call makes, its `kgen.call` of the
    /// function the check selected, and, when it raises, its error region.
    pub fn call(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        name: &str,
    ) -> Result<Value, EmitError> {
        if let Some(operand) = crossing(expression, node) {
            return self.crossing_operand(ctx, operand);
        }
        self.call_returning(ctx, expression, node, (name, None))
    }

    /// [`Self::call`], its `kgen.call`'s result typed `result` when given,
    /// else as the node: a call returning a reference
    /// ([`Emitter::reference_handle`]) yields the `!lit.ref` its result
    /// convention returns, of which the node's value is the referent.
    pub fn call_returning(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        (name, result): (&str, Option<TypeHandle>),
    ) -> Result<Value, EmitError> {
        let CheckedOp::Call {
            param_args,
            args,
            kwargs,
            selected,
            ..
        } = &node.op
        else {
            return self.refuse("expr.Call");
        };
        let callee = selected.as_deref();
        if callee
            .and_then(|callee| callee.construction.as_deref())
            .is_some_and(|construction| matches!(construction, CheckedConstruction::Initializer(_)))
        {
            return self.initializer_witness_call(ctx, expression, node);
        }
        if let Some(info) = self.closure(node.binding).cloned() {
            return self.nested_call(ctx, (expression, node), &info, result);
        }
        if param_args.is_empty()
            && args.is_empty()
            && kwargs.is_empty()
            && let Some(zero) = self.scalar_zero(ctx, node, name)?
        {
            return Ok(zero);
        }
        if self.names_value(ctx, node, name) {
            return self.named_value_call(ctx, (expression, node), name, result);
        }
        if name == "__RuntimeTuple" && kwargs.is_empty() && !self.overloads.is_function(name) {
            return self.refuse("call.runtime_tuple");
        }
        let constructs_itself = node.ty.as_ref().is_some_and(|ty| {
            ty.dyn_cast::<StructType>(ctx)
                .is_some_and(|constructed| constructed.symbol == name)
        });
        if let [keyword] = kwargs.as_slice()
            && keyword.name == "copy"
            && args.is_empty()
            && constructs_itself
            && node.op.callable_target().is_none()
            && let Some(source) = child(expression, keyword.value)
        {
            return self.copy_construction(ctx, (expression, node), (source, keyword));
        }
        self.refuse_call_shapes(node, result)?;
        let target = match node.op.callable_target() {
            Some(target) => target.to_string(),
            None if self.overloads.function_is_overloaded(name, args.len()) => {
                return self.refuse("call.unresolved");
            }
            None => name.to_string(),
        };
        let constructs_own_type = node
            .ty
            .as_ref()
            .and_then(|ty| ty.non_simd_struct(ctx))
            .is_some_and(|constructed| constructed.symbol == name);
        let param_args = unnamed_param_args(param_args);
        self.function_call(
            ctx,
            (expression, node),
            args,
            &target,
            FunctionCall {
                closure: None,
                keywords: kwargs.clone(),
                copies: args.is_empty() && constructs_itself,
                arguments: callee
                    .and_then(|callee| callee.instantiated_args.clone())
                    .unwrap_or_default(),
                param_args,
                receiver: None,
                result,
                anchors: !constructs_own_type && anchors_call_arguments(node),
                transfers: true,
            },
        )
    }

    /// The call `node`, which `expression` evaluates, of declared function
    /// `target` over the positional `args` and `call`'s keyword arguments: its
    /// operands in source order, the positional ones' arguments anchored when
    /// `call` allows it, read at a setup ranked by parameter, then passed in
    /// parameter order, each keyword operand at the parameter it names, each
    /// default it leaves out built right before its call op
    /// ([`Emitter::place_filled`], [`Emitter::filled_defaults`]); the interior
    /// invalidations the call makes, its `kgen.call` at `call`'s compile-time
    /// arguments, parameter arguments, and static receiver, and, when it
    /// raises, its error region. Its `*args` and `**kwargs` are each gathered
    /// into a collector passed at their parameter
    /// ([`Self::written_collectors`]).
    pub fn function_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        args: &[CheckedNodeId],
        target: &str,
        call: FunctionCall,
    ) -> Result<Value, EmitError> {
        let Some(callee) = self.callee(ctx, target)? else {
            return self.refuse("call.undeclared");
        };
        let written = written(args, &call.keywords);
        let callee = ShapedCallee::Declared(callee);
        let shape = self.shape(ctx, &callee)?;
        let storage = call
            .closure
            .as_ref()
            .and_then(|info| info.storage.as_ref())
            .map(|storage| &storage.instance_ty);
        let receiver_ty = call
            .receiver
            .as_ref()
            .or(storage)
            .copied()
            .map(TypeHandle::from);
        let bindings =
            || self.callee_bindings(ctx, (target, &callee, &shape), receiver_ty, &call.arguments);
        let filled = self.place_filled_call(ctx, &shape, bindings, (args.len(), &call.keywords))?;
        let collects = filled.collects().then(bindings).transpose()?;
        let mut setup = CallSetup::default();
        let anchors = std::mem::replace(&mut self.anchors_allowed, call.anchors);
        let segments = self.concatenates(args, &filled, &shape);
        let positional =
            self.call_operands_into(ctx, (expression, node), (args, segments), &mut setup);
        self.anchors_allowed = anchors;
        let mut operands = positional?;
        operands.extend(self.keyword_operands(
            ctx,
            (expression, node),
            (&call.keywords, call.copies),
            &mut setup,
        )?);
        self.close_setup(ctx, node, setup);
        let placed: Vec<Option<CheckedNodeId>> = filled.operands(
            &written.iter().copied().map(Some).collect::<Vec<_>>(),
            &vec![None; filled.built()],
        );
        let callee = self.applied_symbol(ctx, target, call.arguments.clone())?;
        let location = node.location();
        let receiver = match &call.closure {
            Some(info) => self.closure_receiver(ctx, info, &location)?,
            None => None,
        };
        let dest = self.fresh(&location, None);
        let invalidations = self.call_invalidations(expression, node, &written);
        let edge = self.raise_edge(
            ctx,
            (
                node.effects.raises.map(TypeHandle::from),
                raise_conversion(node),
            ),
            &location,
        )?;
        let Some(ty) = call.result.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        let roots = if call.transfers {
            self.transfer_roots(ctx, expression, node, None, &placed)?
        } else {
            TransferRoots::default()
        };
        self.called.insert(node.id);
        self.call_sites.insert(location.clone().without_syntax());
        let mut defaults = self.filled_defaults(ctx, &filled.defaults, &location)?;
        let collector = if let Some(bindings) = &collects {
            self.written_collectors(
                ctx,
                (&written, &operands),
                (&call.keywords, &mut defaults),
                (&filled, &shape, bindings),
                (&location, usize::from(receiver.is_some())),
            )?
        } else {
            None
        };
        let operands = receiver
            .into_iter()
            .chain(filled.operands(&operands, &defaults))
            .collect();
        let captures = self.call_captures(ctx, node);
        self.collecting_call_op(
            ctx,
            (
                CallTarget::Function {
                    callee,
                    param_args: call.param_args,
                    receiver: call.receiver,
                },
                operands,
                collector,
            ),
            (dest, ty),
            CallTail {
                invalidations,
                edge: edge.as_ref(),
                transfers: call.transfers.then_some((node, &roots)),
                captures,
            },
        )
    }

    /// Build, after a call's `defaults` and onto them, each collector
    /// `filled` places for its callee of `shape`, under `bindings`, out of
    /// `operands`, the operands of its `written` arguments, the last of
    /// them its `keywords`', at `location`: the one of its `**kwargs`
    /// ([`Emitter::keyword_collector`]), then the one of its `*args`
    /// ([`Self::written_collector`]), which is returned at its position
    /// past the `leading` operands the call passes first.
    pub fn written_collectors(
        &mut self,
        ctx: &mut Context,
        (written, operands): (&[CheckedNodeId], &[Value]),
        (keywords, defaults): (&[CheckedKwArg], &mut Vec<Value>),
        (filled, shape, bindings): (&FilledCall, &CallShape, &DefaultBindings),
        (location, leading): (&SourceSpan, usize),
    ) -> Result<Option<CollectorOperand>, EmitError> {
        if let Some(gathered) = &filled.keywords {
            let positional = written.len() - keywords.len();
            let gathered: Vec<(&str, Value)> = gathered
                .operands
                .iter()
                .map(|&index| (keywords[index - positional].name.as_str(), operands[index]))
                .collect();
            defaults.push(self.keyword_collector(ctx, (shape, bindings), &gathered, location)?);
        }
        let Some(position) = filled.collector_position() else {
            return Ok(None);
        };
        let (pack, postlude) = self.written_collector(
            ctx,
            (written, operands),
            (filled, shape, bindings),
            location,
        )?;
        defaults.push(pack);
        Ok(Some(CollectorOperand {
            position: position + leading,
            postlude,
            span: location.clone(),
            location: Some(location.clone()),
        }))
    }

    /// The collector of the `*args` a call of a callee of `shape`, under
    /// `bindings`, gathers out of `operands`, the operands of its `written`
    /// arguments, as `filled` places them: each gathered operand with its
    /// checked type and whether it unpacks a pack, built at `location`
    /// ([`Emitter::collector`]), and what keeps its referents live after
    /// the call.
    pub fn written_collector(
        &mut self,
        ctx: &mut Context,
        (written, operands): (&[CheckedNodeId], &[Value]),
        (filled, shape, bindings): (&FilledCall, &CallShape, &DefaultBindings),
        location: &SourceSpan,
    ) -> Result<(Value, Postlude), EmitError> {
        let Some(gathered) = &filled.collected else {
            return self.refuse("call.variadic");
        };
        let elements: Vec<Gathered> = gathered
            .operands
            .iter()
            .map(|&index| {
                let argument = written.get(index).copied();
                Ok(Gathered {
                    value: operands[index],
                    ty: match argument {
                        Some(argument) => self.node_ty(argument),
                        None => None,
                    },
                    unpacked: argument.is_some_and(|argument| self.unpacks(argument)),
                })
            })
            .collect::<Result<_, EmitError>>()?;
        self.collector(ctx, (shape, bindings), &elements, location)
    }

    /// The operands of call `node`'s keyword arguments `keywords`, which
    /// `expression` evaluates, built in source order into `setup` after its
    /// positional ones, each as the parameter it binds takes it; when
    /// `copies`, a lone `copy=` keyword over a simple place the check does not
    /// convert is read as the source of a copy construction, outside the setup
    /// ([`Self::copy_source`]).
    pub fn keyword_operands(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        (keywords, copies): (&[CheckedKwArg], bool),
        setup: &mut CallSetup,
    ) -> Result<Vec<Value>, EmitError> {
        if copies
            && let [keyword] = keywords
            && keyword.name == "copy"
            && let Some(source) = child(expression, keyword.value)
            && self.simple_place(source)
            && !self.converts(source)
        {
            return Ok(vec![self.copy_source(ctx, node, source)?.0]);
        }
        let mut operands = Vec::with_capacity(keywords.len());
        for (index, keyword) in keywords.iter().enumerate() {
            let Some(operand) = child(expression, keyword.value) else {
                return self.refuse("call.operand");
            };
            let source = CheckedCallArgumentSource::Keyword(index);
            setup.serve(Some(source));
            let built = self.bound_operand(ctx, setup, operand, binding(node, source));
            setup.serve(None);
            operands.push(built?);
        }
        Ok(operands)
    }

    /// The construction `node`, which `expression` evaluates, through the
    /// initializer witness the check recorded (`T()`, `T(copy=x)`): the
    /// `kgen.call_param` of that witness, which takes no receiver, its `out
    /// self` the result, over a `copy=` source's read ([`Self::copy_source`]),
    /// or its value when no simple place holds it
    /// ([`Self::unplaced_copy_source`]). It makes no invalidations and raises
    /// nothing. Any other keyword is refused.
    pub fn initializer_witness_call(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        let (CheckedOp::Call { args, kwargs, .. }
        | CheckedOp::Invoke { args, kwargs, .. }
        | CheckedOp::MethodCall { args, kwargs, .. }) = &node.op
        else {
            return self.refuse("call.witness");
        };
        let Some(CheckedConstruction::Initializer(initializer)) = node
            .op
            .callee()
            .and_then(|callee| callee.construction.as_deref())
            .filter(|_| args.is_empty())
        else {
            return self.refuse("call.witness");
        };
        let operands = match kwargs.as_slice() {
            [] => Vec::new(),
            [keyword] if keyword.name == "copy" => {
                let Some(source) = child(expression, keyword.value) else {
                    return self.refuse("call.operand");
                };
                if self.simple_place(source) {
                    vec![self.copy_source(ctx, node, source)?.0]
                } else {
                    self.unplaced_copy_source(ctx, (expression, node), keyword)?
                }
            }
            _ => return self.refuse("call.keywords"),
        };
        let ty = initializer.ty;
        let type_value = ty.0;
        let witness = (type_value, initializer.trait_name.as_str());
        let gap = CallParamAttr {
            receiver: false,
            refresult: false,
            result_adapter: PayloadResultAdapter::Absent,
            recv_writes: false,
            receiver_convention: OptionalConvention::Absent,
            param_decls: no_binders(ctx),
            instantiated_args: Vec::new(),
            spread: import_spread(None).map_err(|error| self.failed(&error))?,
            param_args: Vec::new(),
        };
        let target = self.witness_call_target(ctx, witness, &initializer.requirement, gap)?;
        let dest = self.fresh(&node.location(), None);
        self.call_op(ctx, target, operands, (dest, ty.0), (None, None))
    }

    /// The callee `symbol` names at compile-time arguments `arguments`, each
    /// origin among them converted to its parameter's type, with the signature
    /// its declaration gives it.
    pub fn applied_symbol(
        &self,
        ctx: &Context,
        symbol: &str,
        mut arguments: Vec<PayloadTyArg>,
    ) -> Result<FuncSymbolAttr, EmitError> {
        let signature = self.signature(ctx, symbol)?;
        if let Some(generator) = dyn_cast::<GeneratorType>(ctx, signature) {
            DeclaredParams::new(ctx, &generator).convert_origins(ctx, &mut arguments);
        }
        Ok(FuncSymbolAttr {
            symbol: symbol.to_string(),
            arguments,
            signature,
        })
    }

    /// The function `symbol`, as its op declares it, and `None` for one no op
    /// declares.
    pub fn callee(&self, ctx: &Context, symbol: &str) -> Result<Option<&'a Callee>, EmitError> {
        self.types
            .module()
            .callee(ctx, symbol)
            .map_err(|error| self.failed(&error))
    }

    /// The `!kgen.generator` a call of `symbol` types its callee by; an
    /// undeclared one is refused.
    pub fn signature(&self, ctx: &Context, symbol: &str) -> Result<TypeHandle, EmitError> {
        self.callee(ctx, symbol)?.map_or_else(
            || self.refuse("call.undeclared"),
            |callee| Ok(callee.signature),
        )
    }

    /// The `kgen.call_param` callee of the witness of the requirement of the
    /// dispatch symbol `requirement` in the conformance of `subject` to the
    /// trait `trait_name` declaring it, carrying `gap`: its
    /// `#kgen.get_witness`, with the requirement's signature.
    pub fn witness_call_target(
        &self,
        ctx: &Context,
        (subject, trait_name): (TypeHandle, &str),
        requirement: &str,
        gap: CallParamAttr,
    ) -> Result<CallTarget, EmitError> {
        let Some(ty) = self
            .types
            .module()
            .witness_signature(ctx, trait_name, requirement)
            .map_err(|error| self.failed(&error))?
        else {
            return self.refuse("method.witness");
        };
        let witness = GetWitnessAttr {
            type_value: type_expr(ctx, subject),
            trait_symbol: trait_name.to_string(),
            witness_name: requirement.to_string(),
            ty,
        };
        Ok(CallTarget::Witness { witness, gap })
    }

    /// The call op of `target` over `operands` ([`CallTarget`]), defining
    /// its result, typed, after the flag of `tail`'s edge when it raises,
    /// the root slots of the captured owners it accesses its trailing
    /// operands; then what keeps the owners its closure arguments capture
    /// alive; given `tail`'s transfers, the loans its call node transfers
    /// into the destinations at its roots
    /// ([`Emitter::install_call_transfers`]); what keeps the called closure's
    /// owners alive; then its error region.
    pub fn call_op<'t>(
        &mut self,
        ctx: &mut Context,
        target: CallTarget,
        operands: Vec<Value>,
        result: ((u32, RegSpan), TypeHandle),
        tail: impl Into<CallTail<'t>>,
    ) -> Result<Value, EmitError> {
        self.collecting_call_op(ctx, (target, operands, None), result, tail)
    }

    /// [`Self::call_op`] of a call passing a collector of its callee's
    /// `*args` at operand `spread`, given, the postlude keeping its
    /// referents live built at the call's location right after the call op,
    /// ahead of its transfers and its error region ([`crate::collectors`]).
    pub fn collecting_call_op<'t>(
        &mut self,
        ctx: &mut Context,
        (mut target, operands, collector): (CallTarget, Vec<Value>, Option<CollectorOperand>),
        (dest, ty): ((u32, RegSpan), TypeHandle),
        tail: impl Into<CallTail<'t>>,
    ) -> Result<Value, EmitError> {
        let CallTail {
            invalidations,
            edge,
            transfers,
            captures,
        } = tail.into();
        let spread = collector.as_ref().map(|collector| collector.position);
        let passed = spread.and_then(|position| operands.get(target.arguments_start() + position));
        if let Some(passed) = passed {
            target.bind_collector_origin(ctx, passed.get_type(ctx));
        }
        let borrows = self.register_borrows(ctx, &operands)?;
        let mut values = operands;
        let mut types = Vec::new();
        let mut results = Vec::new();
        if let Some(edge) = edge {
            values.push(self.slot(edge.slot)?);
            types.push(AstType::bool(ctx).0);
            results.push(edge.flag.clone());
        }
        types.push(ty);
        results.push(dest);
        let mut accesses = Vec::with_capacity(captures.len());
        for (root, access) in captures {
            values.push(self.slot(root)?);
            accesses.push(access);
        }
        let op = match target {
            CallTarget::Function {
                callee,
                param_args,
                receiver,
            } => {
                let receiver = match receiver {
                    Some(receiver) => OptionalType::Some(receiver.0),
                    None => OptionalType::Absent,
                };
                let gap = CallAttr {
                    receiver,
                    spread: import_spread(spread).map_err(|error| self.failed(&error))?,
                    param_args,
                };
                CallOp::new(ctx, callee, gap, values, types).get_operation()
            }
            CallTarget::Witness { witness, gap } => {
                CallParamOp::new(ctx, witness, gap, values, types).get_operation()
            }
            CallTarget::Value(gap) => CallIndirectOp::new(ctx, gap, values, types).get_operation(),
            CallTarget::Bound(gap) => CallMethodOp::new(ctx, gap, values, types).get_operation(),
        };
        if !accesses.is_empty() {
            set_captures(ctx, op, CapturesAttr { accesses });
        }
        self.define(ctx, op, &results);
        let value = op.deref(ctx).get_result(results.len() - 1);
        self.value_tys.insert(value, ty);
        let mut kept: Vec<_> = self
            .invalidate_after_call(ctx, &invalidations)?
            .into_iter()
            .collect();
        if let Some(collector) = collector {
            let placed = (&collector.span, collector.location);
            kept.extend(self.postlude(ctx, collector.postlude, placed)?);
        }
        for (span, borrow) in borrows {
            kept.extend(self.postlude(ctx, borrow, (&span, None))?);
        }
        if let Some(last) = kept.last() {
            self.postludes.insert(op, *last);
        }
        if let Some((node, roots)) = transfers {
            self.install_call_transfers(ctx, node, roots)?;
        }
        if let Some(edge) = edge {
            let flag = op.deref(ctx).get_result(0);
            self.value_tys.insert(flag, AstType::bool(ctx).0);
            self.error_region(ctx, flag, (edge.slot, edge.ty), edge.conversion.as_ref())?;
        }
        Ok(value)
    }

    /// The `kgen.call` of `callee` a forwarding thunk is, over `operands`,
    /// the collector among them its operand `spread`, its result typed
    /// `ty`: numbered before the flag of a raising frame's call, which
    /// raises into the frame's own error slot, its error region after it,
    /// every op at no location.
    pub fn forwarding_call(
        &mut self,
        ctx: &mut Context,
        mut callee: FuncSymbolAttr,
        mut operands: Vec<Value>,
        (spread, ty): (Option<usize>, TypeHandle),
    ) -> Result<Value, EmitError> {
        if let Some(passed) = spread.and_then(|position| operands.get(position)) {
            let passed = passed.get_type(ctx);
            bind_collector_origin(ctx, callee.signature, &mut callee.arguments, passed);
        }
        let mut types = vec![ty];
        let mut registers = vec![self.next_register()];
        if let Some(slot) = self.error_slot {
            operands.push(self.slot(slot)?);
            let flag = AstType::bool(ctx).0;
            types.insert(0, flag);
            registers.insert(0, self.next_register());
        }
        let gap = CallAttr {
            receiver: OptionalType::Absent,
            spread: import_spread(spread).map_err(|error| self.failed(&error))?,
            param_args: Vec::new(),
        };
        let op = CallOp::new(ctx, callee, gap, operands, types).get_operation();
        self.define_unspanned(ctx, op, &registers);
        if let Some(slot) = self.error_slot {
            let Some(error) = self.slot_tys.get(&slot).copied() else {
                return self.refuse("slot.untyped");
            };
            let flag = op.deref(ctx).get_result(0);
            self.error_region(ctx, flag, (slot, error), None)?;
        }
        Ok(op.deref(ctx).get_result(registers.len() - 1))
    }

    /// The `external_call` `node`, of `symbol`, which `expression` evaluates:
    /// its operands bound as a call's, the interior invalidations the call
    /// makes, and the `pop.external_call`, its result typed as the node, then
    /// the loans the call transfers into its arguments, and a `None` constant
    /// when the node is `None`.
    pub fn external_call(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        (symbol, args): (&str, &[CheckedNodeId]),
    ) -> Result<Value, EmitError> {
        let anchors = std::mem::replace(&mut self.anchors_allowed, anchors_call_arguments(node));
        let operands = self.call_operands(ctx, expression, node, args);
        self.anchors_allowed = anchors;
        let operands = operands?;
        let Some(ty) = node.ty else {
            return self.refuse("expr.untyped");
        };
        let location = node.location();
        let returns = !yields_nothing(ctx, ty.0);
        let dest = returns.then(|| self.fresh(&location, None));
        let invalidations = self.call_invalidations(expression, node, args);
        let handle = ty.0;
        let op = ExternalCallOp::new(ctx, symbol, operands, dest.iter().map(|_| handle).collect())
            .get_operation();
        self.define(ctx, op, dest.as_slice());
        self.invalidate_after_call(ctx, &invalidations)?;
        let arguments: Vec<Option<CheckedNodeId>> = args.iter().copied().map(Some).collect();
        let roots = self.transfer_roots(ctx, expression, node, None, &arguments)?;
        self.install_call_transfers(ctx, node, &roots)?;
        self.called.insert(node.id);
        self.call_sites.insert(location.clone().without_syntax());
        let ty = ty.0;
        if returns {
            let value = op.deref(ctx).get_result(0);
            self.value_tys.insert(value, ty);
            return Ok(value);
        }
        self.constant_at(ctx, &location, (Some(ty), None), &Const::None)
    }

    /// The storage of `value`, the value of `expression` a consumer that
    /// brings no destination of its own takes: a result its call returns
    /// through memory, or a constant owning droppable storage, is bound to a
    /// call-result slot of its own, in place when a non-raising call has just
    /// produced it; any other value, and a slot's forward, stays in its
    /// register. A loan-carrying result is refused.
    pub fn result_storage(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        value: Value,
    ) -> Result<Option<VarId>, EmitError> {
        let Some(node) = self.tables.expression(expression.node) else {
            return self.refuse("expr.unchecked");
        };
        let Some(ty) = self
            .value_tys
            .get(&value)
            .copied()
            .or_else(|| node.ty.map(TypeHandle::from))
            .filter(|ty| {
                owns_droppable_storage(ctx, *ty) || is_trivially_register_passable_leaf(ctx, *ty)
            })
        else {
            return Ok(None);
        };
        let constant = defined_by::<mojito_dialect::kgen::constant::ParamConstantOp>(ctx, value);
        let indirect =
            self.indirect_result(expression) || (constant && owns_droppable_storage(ctx, ty));
        if !indirect || defined_by::<LoadConsumeOp>(ctx, value) && forwards_value(ctx, value) {
            return Ok(None);
        }
        if !self.aggregate_borrows(ctx, expression)?.is_empty() {
            return Ok(None);
        }
        let Some(reg) = self.value_regs.get(&value).copied() else {
            return self.refuse("expr.unnumbered");
        };
        self.call_result_slot(ctx, value, (reg, ty)).map(Some)
    }

    /// Bind `value`, register `reg` typed `ty`, which its producer returns
    /// through memory, to a call-result slot of its own
    /// (`$call_result_tmp_r<N>`): in place when a non-raising call has just
    /// produced it.
    pub fn call_result_slot(
        &mut self,
        ctx: &mut Context,
        value: Value,
        (reg, ty): (u32, TypeHandle),
    ) -> Result<VarId, EmitError> {
        let in_place = self.produced_in_place(ctx, value);
        let slot = self.typed_slot(ctx, &format!("{CALL_RESULT_SLOT}{reg}"), ty)?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(ty),
            in_place,
        });
        let op = RefStoreOp::new(ctx, value, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        if in_place {
            self.bind_ahead_of_postlude(ctx, value, op);
        }
        Ok(slot)
    }

    /// Whether `value` is the result of a non-raising call that is the
    /// last op of the block, so a binding stored next is the call's result
    /// storage: a `kgen.call`, a call of a function value, or a
    /// `kgen.call_param` of a method through a trait bound; neither an
    /// initializer's witness call nor a subscript's accessor call
    /// ([`Emitter::subscript_calls`]) is one.
    pub fn produced_in_place(&self, ctx: &Context, value: Value) -> bool {
        let DefiningEntity::Op(producer) = value.defining_entity() else {
            return false;
        };
        let tail = self.block().deref(ctx).get_tail();
        !self.subscript_calls.contains(&producer)
            && (Operation::is_op::<CallOp>(producer, ctx)
                || Operation::is_op::<CallIndirectOp>(producer, ctx)
                || Operation::is_op::<CallMethodOp>(producer, ctx)
                || Operation::get_op::<CallParamOp>(producer, ctx)
                    .and_then(|call| call.gap(ctx))
                    .is_some_and(|gap| gap.receiver))
            && (tail == Some(producer) || tail == self.postludes.get(&producer).copied())
    }

    /// Move `store`, the in-place binding of `value`'s producer's result
    /// just appended, right after its producer when a postlude follows the
    /// producer, so that the binding stays first.
    pub fn bind_ahead_of_postlude(&self, ctx: &Context, value: Value, store: Ptr<Operation>) {
        if let DefiningEntity::Op(producer) = value.defining_entity()
            && self.postludes.contains_key(&producer)
        {
            store.unlink(ctx);
            store.insert_after(ctx, producer);
        }
    }

    /// The raise edge of a call raising `raised` at `location`: a fresh
    /// flag numbered where it is made, after a call's result and
    /// invalidations, or before a subscript's result, and the
    /// error slot it writes, the handler's its `try` routes it to, else
    /// the frame's, else a fresh `$edge_error<N>` of its own, typed as the
    /// error where untyped. An error the check converts by `conversion` is
    /// written to a fresh `$edge_error<N>` instead, which the error region
    /// converts from.
    pub fn raise_edge(
        &mut self,
        ctx: &mut Context,
        (raised, conversion): (Option<TypeHandle>, Option<&ConversionMaterialization>),
        location: &SourceSpan,
    ) -> Result<Option<RaiseEdge>, EmitError> {
        let Some(ty) = raised else {
            return Ok(None);
        };
        let flag = self.fresh(location, None);
        let routed = match &self.raise_target {
            Some(target) => match target.handler(ctx, Some(ty)) {
                Some((_, slot)) => Some(slot),
                None => return self.refuse("call.raise_unrouted"),
            },
            None => self.error_slot,
        };
        let slot = match routed {
            Some(slot) => slot,
            None => self.typed_slot(ctx, &format!("$edge_error{}", flag.0), ty)?,
        };
        self.slot_tys.entry(slot).or_insert(ty);
        let Some(conversion) = conversion else {
            return Ok(Some(RaiseEdge {
                flag,
                slot,
                ty,
                conversion: None,
            }));
        };
        let slot = self.typed_slot(ctx, &format!("$edge_error{}", flag.0), ty)?;
        self.slot_tys.insert(slot, ty);
        Ok(Some(RaiseEdge {
            flag,
            slot,
            ty,
            conversion: Some((conversion.clone(), location.clone())),
        }))
    }

    /// The type of a reference to `place` as mutable as `wanted` and the place
    /// allow: a `read` parameter's storage, or a place reached through an
    /// immutable `ref` binding, lends an immutable one, and a place rooted at
    /// the frame's own `ref` parameter lends its origin binder's mutability.
    pub fn place_handle_ty(
        &self,
        ctx: &Context,
        place: &Place,
        wanted: OriginMutSlot,
    ) -> Result<TypeHandle, EmitError> {
        let binds_root = self.ref_bindings.contains(&place.root);
        let immutable_root = binds_root
            && place.root_ty.is_some_and(|ty| {
                dyn_cast::<RefType>(ctx, ty).is_some_and(|reference| {
                    reference.origin.mutability(ctx) == Some(OriginMutSlot::Known(false))
                })
            });
        let mutability = if self.read_params.contains(&place.root)
            || immutable_root
            || wanted == OriginMutSlot::Known(false)
        {
            OriginMutSlot::Known(false)
        } else {
            self.handle_binders
                .get(&place.root)
                .cloned()
                .unwrap_or(wanted)
        };
        match place_handle_ty(ctx, place, binds_root, Some(mutability)) {
            Some(ty) => Ok(ty),
            None => self.refuse("arg.untyped_place"),
        }
    }

    /// Whether the check keeps `expression` at its caller place, a `mut`
    /// or `ref` argument, under the uses over it.
    pub fn retains(&self, expression: &HirExpr) -> bool {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Retain,
                ..
            }) => true,
            Some(CheckedOp::Implicit {
                op:
                    ImplicitOp::Borrow { .. }
                    | ImplicitOp::Copy
                    | ImplicitOp::LoadNoCopy
                    | ImplicitOp::Read { .. }
                    | ImplicitOp::Consume { .. }
                    | ImplicitOp::MaterializeTemporary(_)
                    | ImplicitOp::ReadReference { .. }
                    | ImplicitOp::ParamAssert { .. },
                ..
            }) => expression
                .children
                .first()
                .is_some_and(|operand| self.retains(operand)),
            _ => false,
        }
    }

    /// Whether the value of `expression` returns through memory: an
    /// `@implicit` conversion's when its constructor's does; a call's, a
    /// conditional expression's, an operator's, or a subscript's through its
    /// accessor whose op returns it through a slot.
    pub fn indirect_result(&self, expression: &HirExpr) -> bool {
        if let Some((conversion, _)) = self.converted(expression) {
            return conversion.indirect_result;
        }
        let Some(node) = self.tables.expression(self.handled_call(expression).node) else {
            return false;
        };
        if matches!(node.op, CheckedOp::IfExpr { .. }) {
            return node.op.result() != Some(ResultConvention::Direct);
        }
        let fresh = matches!(
            node.op,
            CheckedOp::Call { .. }
                | CheckedOp::Invoke { .. }
                | CheckedOp::MethodCall { .. }
                | CheckedOp::Infix(..)
                | CheckedOp::Reflected(..)
                | CheckedOp::Prefix(..)
                | CheckedOp::Comprehension { .. }
                | CheckedOp::Mlir {
                    result: Some(_),
                    ..
                }
                | CheckedOp::Address {
                    result: Some(_),
                    ..
                }
                | CheckedOp::Variant {
                    result: Some(_),
                    ..
                }
        ) || (matches!(
            node.op,
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
        ) && node.op.selected_call().is_some());
        fresh
            && node
                .op
                .selected_call()
                .is_none_or(|contract| contract.reference_result.is_none())
            && node.op.result() == Some(ResultConvention::Slot)
    }

    /// The reference `ref` binding `place`'s slot holds, passed at `location`
    /// to a parameter that wants it as mutable as `wanted`: the stored
    /// handle's `mojito.ref_make` ([`mojito_dialect::place::stored_handle`]). It has no
    /// recorded place, since it is the slot's value rather than an address of
    /// the slot.
    pub fn stored_handle_operand(
        &mut self,
        ctx: &mut Context,
        (place, wanted): (&Place, OriginMutSlot),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let Some(StoredHandle {
            place: handle_place,
            handle,
        }) = stored_handle(ctx, place, true, wanted)
        else {
            return self.refuse("arg.untyped_place");
        };
        let made = self.fresh(location, Some(place.root));
        let (root, attr, steps) = self.place_operand(ctx, &handle_place)?;
        let op = RefMakeOp::new(ctx, root, attr, handle).get_operation();
        self.define_after_steps(ctx, steps, op, &[made]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, handle);
        Ok(value)
    }

    /// Whether `place` is the whole of one of the frame's reference
    /// parameters, reached through nothing.
    pub fn whole_reference_parameter(&self, place: &Place) -> bool {
        (place.root as usize) < self.n_params
            && place.is_whole_root()
            && place.through.is_none()
            && self.runtime_aliases.contains(&place.root)
    }

    /// The call-result slot of `value`, call operand `expression`, when its
    /// producer returns it through memory and it carries loans: the slot holds
    /// those loans, as upstream's `__call_result_tmp__` is the storage every
    /// borrower of the result sits on, so the consuming call uses the result
    /// where it was written. A materialized temporary, and a slot's forward,
    /// have none.
    pub fn loaned_call_result(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        value: Value,
    ) -> Result<Option<VarId>, EmitError> {
        let Some(node) = self.tables.expression(expression.node) else {
            return self.refuse("expr.unchecked");
        };
        if !self.indirect_result(expression)
            || self
                .tables
                .materialized_temporary(expression.node)
                .is_some()
            || forwards_value(ctx, value)
        {
            return Ok(None);
        }
        let Some(ty) = self
            .value_tys
            .get(&value)
            .copied()
            .or_else(|| node.ty.map(TypeHandle::from))
            .filter(|ty| owns_droppable_storage(ctx, *ty))
        else {
            return Ok(None);
        };
        let loans = self.aggregate_borrows(ctx, expression)?;
        if loans.is_empty() {
            return Ok(None);
        }
        let Some(reg) = self.value_regs.get(&value).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let slot = self.call_result_slot(ctx, value, (reg, ty))?;
        self.establish_loans(ctx, slot, &loans, &node.location())?;
        self.aggregate_loans.insert(slot, loans);
        Ok(Some(slot))
    }

    /// The scalar zero a nullary construction of a built-in scalar `name`,
    /// node `node`, is: `UInt`'s the literal `0` materialized: `None` for any
    /// other call.
    fn scalar_zero(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        name: &str,
    ) -> Result<Option<Value>, EmitError> {
        let Some(scalar) = ScalarKind::named(name)
            .filter(|scalar| node.ty.is_some_and(|ty| is_scalar(ctx, ty, *scalar)))
        else {
            return Ok(None);
        };
        let zero = match scalar {
            ScalarKind::Int => Const::Int(0),
            ScalarKind::UInt => {
                let value = self.constant(ctx, node, &Const::IntLiteral(0.into()))?;
                return self
                    .materialize(ctx, value, AstType::uint(ctx).0, &node.location())
                    .map(Some);
            }
            ScalarKind::Float64 => Const::Float(0.0),
            ScalarKind::Bool => Const::Bool(false),
            ScalarKind::IntLiteral | ScalarKind::FloatLiteral | ScalarKind::StringLiteral => {
                return Ok(None);
            }
        };
        self.constant(ctx, node, &zero).map(Some)
    }

    /// The `copy=` construction `node` of its type over `source`: the
    /// source's place read, or its immutable reference when the check binds it
    /// by address, then the struct's copy, a `mojito.value_copy` naming its
    /// `__copyinit__` of the value read through the reference, which is
    /// numbered after the body, or, when the struct declares a copy
    /// initializer of its own, the `kgen.call` of it over the source; a
    /// `Pointer`'s copy is its source retyped. A place a reference reaches is
    /// read or addressed fresh, originating in the place's root, and a `ref`
    /// binding's slot passes the reference it holds
    /// ([`mojito_dialect::place::stored_handle`]). A source no simple place holds is the
    /// call's keyword operand ([`Self::unplaced_copy_source`]).
    fn copy_construction(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        (source, keyword): (&HirExpr, &CheckedKwArg),
    ) -> Result<Value, EmitError> {
        let Some(ty) = node.ty else {
            return self.refuse("expr.untyped");
        };
        let handle = ty.0;
        let (read, place_ty, by_address) = if self.simple_place(source) {
            self.copy_source(ctx, node, source)?
        } else {
            let operands = self.unplaced_copy_source(ctx, (expression, node), keyword)?;
            let [read] = operands[..] else {
                return self.refuse("call.operand");
            };
            let read_ty = self.value_tys.get(&read).copied().unwrap_or(handle);
            let by_address = isa::<RefType>(ctx, read_ty);
            (read, read_ty, by_address)
        };
        let call_location = node.location();
        let dest = self.fresh(&call_location, None);
        let invalidations: Vec<_> = self
            .evaluation_invalidation(source)
            .into_iter()
            .chain([CallInvalidation {
                facts: node.effects.invalidations.clone(),
                site: call_location.clone(),
            }])
            .collect();
        self.call_sites
            .insert(call_location.clone().without_syntax());
        self.called.insert(node.id);
        if ty.is_pointer(ctx) {
            if by_address || pointer_struct(ctx, place_ty).is_none() {
                return self.refuse("call.copy_pointer");
            }
            let op = pointer_conversion(ctx, read, handle);
            self.define(ctx, op, &[dest]);
            self.invalidate_after_call(ctx, &invalidations)?;
            let value = op.deref(ctx).get_result(0);
            self.value_tys.insert(value, handle);
            return Ok(value);
        }
        let initializer = ty.dyn_cast::<StructType>(ctx).and_then(|copied| {
            self.declarations
                .lifecycle_member(struct_template(&copied.symbol), "__copyinit__")
        });
        if let Some(initializer) = initializer {
            let signature = self.signature(ctx, initializer)?;
            let callee = FuncSymbolAttr {
                symbol: initializer.to_string(),
                arguments: initializer_arguments(ctx, handle, signature),
                signature,
            };
            let gap = CallAttr {
                receiver: OptionalType::Absent,
                spread: import_spread(None).map_err(|error| self.failed(&error))?,
                param_args: Vec::new(),
            };
            let op = CallOp::new(ctx, callee, gap, vec![read], vec![handle]).get_operation();
            self.define(ctx, op, &[dest]);
            if let Some(last) = self.invalidate_after_call(ctx, &invalidations)? {
                self.postludes.insert(op, last);
            }
            let value = op.deref(ctx).get_result(0);
            self.value_tys.insert(value, handle);
            return Ok(value);
        }
        let copied = if by_address {
            let op = RefLoadOp::new(ctx, read, None, handle).get_operation();
            self.define_pending(ctx, op);
            op.deref(ctx).get_result(0)
        } else {
            read
        };
        let constructor = self.constructor(ctx, handle, UseMode::Copy)?;
        let op = ValueCopyOp::named(ctx, copied, handle, constructor).get_operation();
        self.define(ctx, op, &[dest]);
        self.invalidate_after_call(ctx, &invalidations)?;
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, handle);
        self.constructed_copies.insert(value);
        Ok(value)
    }

    /// The read of `copy=` construction `node`'s source `source`, a simple
    /// place: the place's `lit.ref.load`, or, when the check binds the source
    /// by address, its immutable reference, a `ref` binding's slot passing the
    /// reference it holds ([`mojito_dialect::place::stored_handle`]); with the place's
    /// value type, and whether it is read by address.
    fn copy_source(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        source: &HirExpr,
    ) -> Result<(Value, TypeHandle, bool), EmitError> {
        let Some(value_node) = self.tables.expression(source.node) else {
            return self.refuse("expr.unchecked");
        };
        let place = self.place(ctx, source)?;
        let by_address = matches!(
            binding(node, CheckedCallArgumentSource::Keyword(0)),
            Some(OperandBinding::Read { by_address: true })
        );
        let location = value_node.location();
        let value_ty = self.place_value_ty(ctx, &place);
        let Some(place_ty) = value_ty.or_else(|| value_node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        let read = if by_address {
            self.addressed_place(ctx, &place, &location)?
        } else {
            let value = self.load_place(ctx, &place, place_ty, (&location, place.root))?;
            self.value_tys.insert(value, place_ty);
            value
        };
        Ok((read, place_ty, by_address))
    }

    /// The immutable reference a by-address `read` of `place` takes at
    /// `location`: the handle a slot holding one stores, else the place's
    /// own.
    pub fn addressed_place(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let origin = (location, place.root);
        let binds_root = self.ref_bindings.contains(&place.root);
        if let Some(StoredHandle { place, handle }) =
            stored_handle(ctx, place, binds_root, OriginMutSlot::Known(false))
        {
            return self.place_reference(ctx, &place, handle, origin);
        }
        let handle_ty = self.place_handle_ty(ctx, place, OriginMutSlot::Known(false))?;
        self.place_reference(ctx, place, handle_ty, origin)
    }

    /// Whether `source` is a simple place, a name or a field, whose place a
    /// `copy=` construction reads.
    fn simple_place(&self, source: &HirExpr) -> bool {
        self.tables.expression(source.node).is_some_and(|node| {
            matches!(
                node.op,
                CheckedOp::Identifier(..) | CheckedOp::Member { .. }
            )
        })
    }

    /// Refuse the call `node` when another slice builds it: a reference
    /// result its call is not typed as (`result`).
    pub fn refuse_call_shapes(
        &self,
        node: &CheckedExpr,
        result: Option<TypeHandle>,
    ) -> Result<(), EmitError> {
        if result.is_none()
            && node
                .op
                .selected_call()
                .is_some_and(|contract| contract.reference_result.is_some())
        {
            return self.refuse("call.reference_result");
        }
        Ok(())
    }

    /// The operands of call `node`, which `expression` evaluates, its
    /// arguments `args`, built in source order, each as the parameter it binds
    /// takes it, then its setup's reads and forwards.
    fn call_operands(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        args: &[CheckedNodeId],
    ) -> Result<Vec<Value>, EmitError> {
        let mut setup = CallSetup::default();
        let operands =
            self.call_operands_into(ctx, (expression, node), (args, None), &mut setup)?;
        self.close_setup(ctx, node, setup);
        Ok(operands)
    }

    /// The operands of call `node`, which `expression` evaluates, its
    /// arguments `args`, built in source order into `setup`, each as the
    /// parameter it binds takes it ([`Self::call_operand`]); a pack one
    /// unpacks is read where it is written, outside the setup
    /// ([`Self::unpacked_operand`]), as a segment as mutable as `segments`
    /// when the call concatenates it ([`Self::concatenates`]).
    pub fn call_operands_into(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        (args, segments): (&[CheckedNodeId], Option<bool>),
        setup: &mut CallSetup,
    ) -> Result<Vec<Value>, EmitError> {
        let mut operands = Vec::new();
        for (position, argument) in args.iter().enumerate() {
            let Some(operand) = child(expression, *argument) else {
                return self.refuse("call.operand");
            };
            if self.unpacks(*argument) {
                operands.push(self.unpacked_operand(ctx, operand, segments)?);
                continue;
            }
            let source = CheckedCallArgumentSource::Positional(position);
            setup.serve(Some(source));
            let built = self.bound_operand(ctx, setup, operand, binding(node, source));
            setup.serve(None);
            operands.push(built?);
        }
        Ok(operands)
    }

    /// Whether a call of a callee of `shape` over the positional `args`, placed
    /// as `filled`, holds its elements mutably when it concatenates the packs
    /// `args` unpack with its other operands; `None` for a call that
    /// unpacks none, or forwards one whole.
    pub fn concatenates(
        &self,
        args: &[CheckedNodeId],
        filled: &FilledCall,
        shape: &CallShape,
    ) -> Option<bool> {
        let gathered = filled.collected.as_ref()?;
        (gathered.operands.len() > 1 && args.iter().any(|argument| self.unpacks(*argument)))
            .then(|| shape.variadic_convention() == Some(ArgConvention::Mut))
    }

    /// Close call `node`'s setup `setup`, its reads, then its forwards,
    /// after its last operand, each ranked by the parameter order its checked
    /// contract binds the arguments in ([`CallSetup::rank`]); a subscript's
    /// keeps source order. A direct call's reference result its consumer's
    /// setup awaits begins its read before them. Any other call's begins after
    /// its slot's loans ([`Self::reference_result_place`]).
    pub fn close_setup(&mut self, ctx: &Context, node: &CheckedExpr, mut setup: CallSetup) {
        if self.calls_function(ctx, node) {
            self.begin_awaited_setup_read(ctx, node.id);
        }
        if !matches!(
            node.op,
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
        ) && let Some(contract) = node.op.selected_call()
        {
            setup.rank(contract);
        }
        setup.close(self, ctx);
    }

    /// What keeps the source of each of a call's `operands` borrowed in a
    /// register live past the call, with the span the operand was read at, as
    /// upstream's `emitRegisterBorrowUses` uses each source once the call
    /// returns: a register-passable place loaded where it lies. A type whose
    /// copy is the identity needs none, since nothing moves out of its place.
    fn register_borrows(
        &self,
        ctx: &Context,
        operands: &[Value],
    ) -> Result<Vec<(SourceSpan, Postlude)>, EmitError> {
        let mut borrows = Vec::new();
        for value in operands {
            if defined_by::<RefLoadOp>(ctx, *value)
                && let Some(place) = self.value_places.get(value)
                && let Some(ty) = self.value_tys.get(value)
                && let Some((span, _)) = self.value_spans.get(value)
                && self.register_passable(ctx, *ty)?
                && !self
                    .types
                    .copy_is_identity(ctx, *ty)
                    .map_err(|error| self.failed(&error))?
            {
                borrows.push((span.clone(), Postlude::keeping(place.clone())));
            }
        }
        Ok(borrows)
    }

    /// Whether `argument` unpacks a pack (`*args`, `*args^`).
    fn unpacks(&self, argument: CheckedNodeId) -> bool {
        self.tables
            .expression(self.tables.held(argument))
            .is_some_and(|argument| matches!(argument.op, CheckedOp::Spread(_)))
    }

    /// The pack the argument `spread` unpacks: an owned one moved out of its
    /// binding (`*args^`), any other loaded, through the reference a capture
    /// holds it by. A concatenation of references `segment` calls mutable or not
    /// takes the pack's
    /// `_value`, its `!lit.ref.pack`, in the pack's stead, as upstream's
    /// `emitUnpackedPackSegment` reads it.
    fn unpacked_operand(
        &mut self,
        ctx: &mut Context,
        spread: &HirExpr,
        segment: Option<bool>,
    ) -> Result<Value, EmitError> {
        let Some(pack) = self.handled(spread).children.first() else {
            return self.refuse("call.operand");
        };
        let used = self.handled(pack);
        let Some(node) = self.tables.expression(used.node) else {
            return self.refuse("expr.unchecked");
        };
        if matches!(node.op, CheckedOp::Transfer { .. }) {
            return self.value(ctx, pack);
        }
        let mut place = self.place(ctx, used)?;
        let referent = place.ty.and_then(|ty| referent(ctx, ty));
        if let Some(referent) = referent {
            place.ty = Some(referent);
            place.through = Some(place.root);
        }
        if let Some(mutable) = segment {
            let Some(value) = place
                .ty
                .and_then(|pack| pack_value_type(ctx, pack, mutable))
            else {
                return self.refuse("collector.unpacked");
            };
            place.project(Proj::Field("_value".to_string()), value);
        }
        let Some(ty) = place.ty else {
            return self.refuse("expr.untyped");
        };
        let value = self.load_place(ctx, &place, ty, (&node.location(), place.root))?;
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// Whether `node` is a direct call of a declared function by name, rather
    /// than of a function value or a nested `def`.
    pub fn calls_function(&self, ctx: &Context, node: &CheckedExpr) -> bool {
        matches!(&node.op, CheckedOp::Call { name, .. } if !self.names_value(ctx, node, name))
            && self.closure(node.binding).is_none()
    }

    /// Whether the reference result `call` returns is the one its consumer's
    /// setup awaits, its read not yet begun.
    pub fn awaits_setup_read(&self, call: CheckedNodeId) -> bool {
        self.awaited_setup.as_ref().is_some_and(|awaited| {
            awaited.call == call && matches!(awaited.start, AwaitedStart::Unbuilt)
        })
    }

    /// Begin the read of the reference result `call` returns after the
    /// block's last op when its consumer's setup awaits it
    /// ([`Self::awaits_setup_read`]): what is built from now on moves to that
    /// setup.
    pub fn begin_awaited_setup_read(&mut self, ctx: &Context, call: CheckedNodeId) {
        let tail = self.block().deref(ctx).get_tail();
        if let Some(awaited) = self.awaited_setup.as_mut()
            && awaited.call == call
            && matches!(awaited.start, AwaitedStart::Unbuilt)
        {
            awaited.start = tail.map_or(AwaitedStart::Head, AwaitedStart::After);
        }
    }

    /// Move the start of the awaited reference result's read off `op`, about
    /// to be erased, to the op before it: the call the setup awaits keeps
    /// its place among its consumer's operands.
    pub fn move_awaited_start(&mut self, ctx: &Context, op: Ptr<Operation>) {
        if let Some(AwaitedSetup { start, .. }) = self.awaited_setup.as_mut()
            && matches!(start, AwaitedStart::After(after) if *after == op)
        {
            *start = op
                .deref(ctx)
                .get_prev()
                .map_or(AwaitedStart::Head, AwaitedStart::After);
        }
    }

    /// Build what `build` builds while the reference result `call` returns
    /// awaits its consumer's setup, and where its read began.
    pub fn awaiting_setup<R>(
        &mut self,
        call: CheckedNodeId,
        build: impl FnOnce(&mut Self) -> Result<R, EmitError>,
    ) -> Result<(R, AwaitedStart), EmitError> {
        let enclosing = self.awaited_setup.replace(AwaitedSetup {
            call,
            start: AwaitedStart::Unbuilt,
        });
        let built = build(self);
        let start = std::mem::replace(&mut self.awaited_setup, enclosing)
            .map_or(AwaitedStart::Unbuilt, |awaited| awaited.start);
        Ok((built?, start))
    }

    /// The operand `operand` binding `binding` ([`Self::call_operand_at`]); a
    /// call's reference result read as a value is read at the call's setup,
    /// from its own call's setup on, after the reads of the operands before
    /// it.
    pub fn call_operand(
        &mut self,
        ctx: &mut Context,
        setup: &mut CallSetup,
        operand: &HirExpr,
        binding: Option<OperandBinding>,
    ) -> Result<Value, EmitError> {
        self.store_walrus_root(ctx, operand)?;
        let Some(call) = self.setup_reference(ctx, operand, binding) else {
            return self.call_operand_at(ctx, setup, operand, binding);
        };
        self.awaited_operand(ctx, setup, (operand, call), binding)
    }

    /// The operand `operand` a parameter of `binding` binds, as
    /// [`Self::call_operand`] builds it, a display's construction built at
    /// the call's setup ([`Self::setup_display`]).
    pub fn bound_operand(
        &mut self,
        ctx: &mut Context,
        setup: &mut CallSetup,
        operand: &HirExpr,
        binding: Option<OperandBinding>,
    ) -> Result<Value, EmitError> {
        match self.setup_display(operand) {
            Some(call) => self.awaited_operand(ctx, setup, (operand, call), binding),
            None => self.call_operand(ctx, setup, operand, binding),
        }
    }

    /// The construction the check spelled a display or an initializer list
    /// as, when `operand` is one its consumer's parameter types, which the
    /// consumer's setup builds: under an `@implicit` conversion its source's,
    /// and none the check materialized or retains.
    fn setup_display(&self, operand: &HirExpr) -> Option<CheckedNodeId> {
        let source = match self.converted(operand) {
            Some((_, source)) => source,
            None if self.tables.materialized_temporary(operand.node).is_some() => return None,
            None => operand,
        };
        if self.retains(operand) {
            return None;
        }
        let (used, _) = self.used(source, "arg").ok()?;
        let node = self.tables.expression(used.node)?;
        node.op
            .callee()
            .is_some_and(|callee| callee.display)
            .then_some(node.id)
    }

    /// The operand `operand`, whose read its call's setup awaits from
    /// where `call` begins it: what is built from there on, `operand`'s
    /// own reads and forwards among it, moves to `setup` as one read. A
    /// `call` that never begins one, an initializer's witness, leaves them
    /// to `setup`.
    fn awaited_operand(
        &mut self,
        ctx: &mut Context,
        setup: &mut CallSetup,
        (operand, call): (&HirExpr, CheckedNodeId),
        binding: Option<OperandBinding>,
    ) -> Result<Value, EmitError> {
        let mut own = CallSetup {
            serving: setup.serving,
            ..CallSetup::default()
        };
        let (value, start) = self.awaiting_setup(call, |this| {
            this.call_operand_at(ctx, &mut own, operand, binding)
        })?;
        let after = match start {
            AwaitedStart::Unbuilt => {
                setup.reads.append(&mut own.reads);
                setup.forwards.append(&mut own.forwards);
                return Ok(value);
            }
            AwaitedStart::Head => None,
            AwaitedStart::After(after) => Some(after),
        };
        own.close(self, ctx);
        setup.defer_after(self, ctx, after);
        Ok(value)
    }

    /// The call, accessor, or method call whose reference result `operand`
    /// reads as a value when its call's setup reads it: not borrowed, not a
    /// temporary the check materialized, and not an origin-bearing pointer; an
    /// `@implicit` conversion's or a `rebind`'s, its source's; a direct call's
    /// not by address or retained, an accessor chain's rooted at a place
    /// ([`Self::chain_root_reads_place`]), an invoked value's always.
    pub fn setup_reference(
        &mut self,
        ctx: &Context,
        operand: &HirExpr,
        binding: Option<OperandBinding>,
    ) -> Option<CheckedNodeId> {
        if let Some(target) = self.written_back(operand) {
            return Some(target);
        }
        if self.tables.materialized_temporary(operand.node).is_some() {
            return None;
        }
        // The source is what a conversion's callee reads, whatever the
        // callee of the operand binds.
        if let Some((_, source)) = self.converted(operand) {
            return self.setup_reference(ctx, source, None);
        }
        let (borrowed, borrow) = self.used(unrebound(self.tables, operand), "arg").ok()?;
        let (_, call) = self.read_reference(borrowed)?;
        let node = self.tables.expression(call.node)?;
        if borrow.is_some() || node.ty.is_some_and(|ty| origin_bearing_pointer(ctx, ty)) {
            return None;
        }
        let reads = match node.op {
            CheckedOp::Call { .. } => {
                !matches!(binding, Some(OperandBinding::Read { by_address: true }))
                    && !self.retains(operand)
            }
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. } => {
                self.chain_root_reads_place(ctx, call)
            }
            CheckedOp::Address { .. } | CheckedOp::FieldRef { .. } => true,
            _ if node.op.is_method_call() => self.chain_root_reads_place(ctx, call),
            _ => matches!(node.op, CheckedOp::Invoke { .. }),
        };
        reads.then_some(node.id)
    }

    /// The operand `operand` binding `binding`: a retained place's mutable
    /// reference, a `mut` parameter's after its referent's read; a `read` of a
    /// place read where it lies, at the setup when no reference reaches it, or
    /// its immutable reference when the check judged it by address; any other
    /// value its temporary, held in its call-result slot when it needs
    /// storage, and passed by address when the parameter's binding takes it
    /// so, as `temporary_operand` reads the binding before the temporary's own
    /// read. A call's reference result is read where its call returns it, as
    /// an operand no call's setup awaits.
    pub fn call_operand_at(
        &mut self,
        ctx: &mut Context,
        setup: &mut CallSetup,
        operand: &HirExpr,
        binding: Option<OperandBinding>,
    ) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(operand.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        if let Some(temporary) = self.tables.materialized_temporary(operand.node)
            && !self.converts(operand)
        {
            if reads_by_value(node) && binding == Some(OperandBinding::Read { by_address: false }) {
                let value = self.handled(operand);
                return self.value(ctx, value);
            }
            let wanted = if self.retains(operand) {
                Some(OriginMutSlot::Known(true))
            } else {
                (binding == Some(OperandBinding::Read { by_address: true }))
                    .then_some(OriginMutSlot::Known(false))
            };
            return self.materialized_operand(ctx, operand, temporary, wanted);
        }
        match &node.op {
            CheckedOp::Implicit {
                op: ImplicitOp::Retain,
                ..
            } => self.retained_operand(ctx, operand, &location),
            CheckedOp::Implicit {
                op:
                    ImplicitOp::Read {
                        in_place: true,
                        by_address,
                    },
                ..
            } => {
                let Some(read) = operand.children.first() else {
                    return self.refuse("expr.implicit.Read");
                };
                let bound = match binding {
                    Some(OperandBinding::Read { by_address }) => Some(by_address),
                    _ => None,
                };
                if self.converts(read)
                    || self.unplaced_constant(read)
                    || self.type_constant(read)
                    || self.inflates(read)
                    || self.temporary_root(read)
                {
                    let by_address = bound.unwrap_or(*by_address);
                    return self.temporary_operand(
                        ctx,
                        setup,
                        (operand, read),
                        binding,
                        by_address,
                    );
                }
                let by_address = match bound {
                    Some(false)
                        if self.place(ctx, read).is_ok_and(|place| {
                            self.whole_reference_parameter(&place)
                                || (place.is_whole_root()
                                    && self.ref_bindings.contains(&place.root))
                        }) =>
                    {
                        false
                    }
                    bound => *by_address || bound == Some(true),
                };
                self.place_read(ctx, setup, (operand, read), (by_address, bound))
            }
            CheckedOp::Implicit {
                op: ImplicitOp::Read { .. },
                ..
            } => {
                let Some(read) = operand.children.first() else {
                    return self.refuse("expr.implicit.Read");
                };
                let by_address = match binding {
                    Some(OperandBinding::Read { by_address }) => by_address,
                    _ => !reads_by_value(node),
                };
                self.temporary_operand(ctx, setup, (operand, read), binding, by_address)
            }
            CheckedOp::Implicit {
                op: ImplicitOp::Borrow { .. } | ImplicitOp::Consume { .. },
                ..
            } => self.refuse("arg.borrow"),
            CheckedOp::Implicit {
                op: ImplicitOp::Construct(_),
                ..
            } => {
                let by_address = matches!(binding, Some(OperandBinding::Read { by_address: true }));
                self.temporary_operand(ctx, setup, (operand, operand), binding, by_address)
            }
            CheckedOp::Implicit {
                op: ImplicitOp::MaterializeTemporary(_),
                ..
            } => self.refuse("arg.materialized"),
            _ if self.call_setup_read(ctx, operand) => {
                let before = self.block().deref(ctx).iter(ctx).count();
                let value = self.value(ctx, operand)?;
                setup.defer(self, ctx, before, true);
                if matches!(binding, Some(OperandBinding::Read { by_address: true })) {
                    return self.refuse("arg.setup_by_address");
                }
                Ok(value)
            }
            _ => {
                let by_address = matches!(binding, Some(OperandBinding::Read { by_address: true }));
                self.temporary_operand(ctx, setup, (operand, operand), binding, by_address)
            }
        }
    }

    /// The operand a `mut` or `ref` argument `operand`, the caller place
    /// the check retains, passes: the reference a `ref` binding's slot holds
    /// ([`mojito_dialect::place::stored_handle`]); one below a call's
    /// reference result reached through the result's hidden slot
    /// ([`Emitter::lvalue`]); else the place's mutable reference, where
    /// its read would lie ([`read_origin`]).
    fn retained_operand(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        if self.reaches_reference_result(operand) || self.takes_ops(operand) {
            let place = self.lvalue(ctx, operand)?;
            let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(true))?;
            return self.place_reference(ctx, &place, handle_ty, (location, place.root));
        }
        let place = self.place(ctx, operand)?;
        let binds_root = self.ref_bindings.contains(&place.root);
        if let Some(StoredHandle {
            place: handle_place,
            handle,
        }) = stored_handle(ctx, &place, binds_root, OriginMutSlot::Known(true))
        {
            return self.place_reference(ctx, &handle_place, handle, (location, place.root));
        }
        let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(true))?;
        self.place_reference(ctx, &place, handle_ty, (location, read_origin(&place)))
    }

    /// The immutable reference a `read` parameter takes of `place` at
    /// `location`: the reference a `ref` binding's slot holds
    /// ([`Self::stored_handle_operand`]), else the place's own.
    pub fn addressed_read(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        if self.holds_reference(ctx, place) {
            return self.stored_handle_operand(ctx, (place, OriginMutSlot::Known(false)), location);
        }
        let handle_ty = self.place_handle_ty(ctx, place, OriginMutSlot::Known(false))?;
        self.place_reference(ctx, place, handle_ty, (location, read_origin(place)))
    }

    /// The name `operand` reads under the uses over it, when a reference
    /// reaches the place it names ([`Self::reference_reaches`]).
    pub fn reached_name<'e>(&mut self, ctx: &Context, operand: &'e HirExpr) -> Option<&'e HirExpr> {
        let read = self.handled(operand);
        let name = matches!(
            self.tables.expression(read.node)?.op,
            CheckedOp::Identifier(..)
        );
        (name && !self.unplaced_constant(read)).then_some(())?;
        let place = self.place(ctx, read).ok()?;
        self.reference_reaches(&place).then_some(read)
    }

    /// The name `operand` reads under the uses over it, when a by-value
    /// read of it is the name's ordinary value rather than its place's load: a
    /// slot's name [`Self::aggregate_name`] does not hold of.
    pub fn value_name<'e>(&mut self, ctx: &Context, operand: &'e HirExpr) -> Option<&'e HirExpr> {
        let read = self.handled(operand);
        let node = self.tables.expression(read.node)?;
        let name = matches!(node.op, CheckedOp::Identifier(..));
        (name && !self.unplaced_constant(read) && !self.comptime_name(ctx, node)).then_some(())?;
        self.place(ctx, read).ok()?;
        (!self.aggregate_name(ctx, read)).then_some(read)
    }

    /// Whether a reference reaches `place`: a `ref` binding it is reached
    /// through, or a root that is a `ref` binding or a reference
    /// parameter.
    fn reference_reaches(&self, place: &Place) -> bool {
        place.through.is_some()
            || self.aliases.contains_key(&place.root)
            || self.runtime_aliases.contains(&place.root)
    }

    /// The `read` of the place `read` designates, operand `operand` read in
    /// place: its immutable reference when it is passed `by_address`; else a
    /// whole aggregate local's `lit.ref.load`, any other place's read; each at
    /// the setup when no reference reaches the place and the check retains
    /// none, else where it lies ([`Self::addressed_read`]). A place the check
    /// retains passes its mutable reference ([`Self::retained_operand`]),
    /// which takes precedence over the `read`. A `^` transfer the check bound
    /// to the `read` lends its operand's place, as a plain read does. A copy
    /// read by address is refused. `bound` is the callee's binding of the
    /// operand, by address or not, when it binds it as a read.
    pub fn place_read(
        &mut self,
        ctx: &mut Context,
        setup: &mut CallSetup,
        (operand, read): (&HirExpr, &HirExpr),
        (by_address, bound): (bool, Option<bool>),
    ) -> Result<Value, EmitError> {
        let Some(mut node) = self.tables.expression(operand.node) else {
            return self.refuse("expr.unchecked");
        };
        let mut read = read;
        if let Some(CheckedOp::Transfer { verdict, .. }) =
            self.tables.expression(read.node).map(|node| &node.op)
            && *verdict != Some(TransferVerdict::TrivialCopy)
            && let Some(inner) = read.children.first()
            && let Some(inner_node) = self.tables.expression(inner.node)
        {
            read = inner;
            node = inner_node;
        }
        let retained = matches!(
            self.tables.expression(read.node).map(|node| &node.op),
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Retain,
                ..
            })
        );
        let at_setup = !retained
            && if by_address {
                self.place_setup_read(ctx, read)
            } else {
                self.call_setup_read(ctx, read)
            };
        let before = self.block().deref(ctx).iter(ctx).count();
        let copies = self.copies(read);
        let value = if retained {
            self.retained_operand(ctx, read, &node.location())?
        } else if by_address && !copies && self.takes_ops(read) {
            let place = self.lvalue(ctx, read)?;
            let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
            self.place_reference(
                ctx,
                &place,
                handle_ty,
                (&node.location(), read_origin(&place)),
            )?
        } else if by_address && !copies && self.reaches_reference_result(read) {
            let at = self
                .projects_reference(ctx, read, bound != Some(true))
                .then(|| node.location());
            let place = self.at(at, |this| this.lvalue(ctx, read))?;
            let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
            self.place_reference(ctx, &place, handle_ty, (&node.location(), place.root))?
        } else if by_address {
            if copies {
                return self.refuse("arg.read_copy");
            }
            let place = self.place(ctx, read)?;
            self.addressed_read(ctx, &place, &node.location())?
        } else if !copies && self.borrows_reference_result(ctx, read) {
            self.uncopied_reference_value(ctx, read)?
        } else if !copies && self.aggregate_name(ctx, read) {
            let place = self.place(ctx, read)?;
            let Some(ty) = place.ty.or_else(|| node.ty.map(TypeHandle::from)) else {
                return self.refuse("expr.untyped");
            };
            let value = self.load_place(ctx, &place, ty, (&node.location(), place.root))?;
            self.value_tys.insert(value, ty);
            value
        } else {
            self.value(ctx, read)?
        };
        setup.defer(self, ctx, before, at_setup);
        Ok(value)
    }

    /// Whether `expression` is a parameter constant with no slot of its own, or
    /// a literal one's materialization, a value an in-place read cannot read
    /// where it lies.
    fn unplaced_constant(&self, expression: &HirExpr) -> bool {
        self.tables
            .materialized_temporary(expression.node)
            .is_none()
            && self.tables.expression(expression.node).is_some_and(|node| {
                matches!(
                    node.op,
                    CheckedOp::ParamConstant { .. }
                        | CheckedOp::Implicit {
                            op: ImplicitOp::Materialize { .. },
                            ..
                        }
                )
            })
    }

    /// Whether `expression`, under the uses over it, is a constant read out
    /// of a type or a folded value (`Int32.dtype`, a parameter of a constant
    /// instance), which no place holds.
    fn type_constant(&self, expression: &HirExpr) -> bool {
        self.tables
            .expression(self.handled(expression).node)
            .is_some_and(|node| {
                matches!(
                    node.op,
                    CheckedOp::Mlir {
                        op: MlirOpKind::ParamMember { .. } | MlirOpKind::DtypeConstant { .. },
                        ..
                    }
                )
            })
    }

    /// Whether `expression`, under the uses over it, is a function inflated
    /// where it binds a `def(...)` bound, a value no place holds.
    fn inflates(&self, expression: &HirExpr) -> bool {
        self.tables
            .expression(self.handled(expression).node)
            .is_some_and(|node| {
                matches!(
                    node.op,
                    CheckedOp::Implicit {
                        op: ImplicitOp::Inflate { .. },
                        ..
                    }
                )
            })
    }

    /// The temporary operand `operand`, whose value `value` evaluates, read
    /// whole at the setup when it converts a place the setup reads: its value,
    /// held in a call-result slot when it needs storage
    /// ([`Self::result_storage`]), else anchored with the loans it carries
    /// ([`Self::anchor`]), which a `read` parameter reads, by its reference
    /// when it binds `by_address`, and an owning one takes, at the setup after
    /// every read; a transfer forwarded to an owning parameter, at the setup.
    pub fn temporary_operand(
        &mut self,
        ctx: &mut Context,
        setup: &mut CallSetup,
        (operand, value): (&HirExpr, &HirExpr),
        binding: Option<OperandBinding>,
        by_address: bool,
    ) -> Result<Value, EmitError> {
        let source = match self.converted(value) {
            Some((_, source)) => Some(source),
            None => self.materialized_literal(value),
        };
        let source_read = source.is_some_and(|source| self.call_setup_read(ctx, source));
        if !source_read {
            return self.temporary_operand_at(ctx, setup, (operand, value), binding, by_address);
        }
        let tail = self.block().deref(ctx).get_tail();
        let mut own = CallSetup::default();
        let built = self.temporary_operand_at(ctx, &mut own, (operand, value), binding, by_address);
        own.close(self, ctx);
        setup.defer_after(self, ctx, tail);
        built
    }

    /// [`Self::temporary_operand`] built where it lies, its forward
    /// deferred to `setup`.
    fn temporary_operand_at(
        &mut self,
        ctx: &mut Context,
        setup: &mut CallSetup,
        (operand, value): (&HirExpr, &HirExpr),
        binding: Option<OperandBinding>,
        by_address: bool,
    ) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(operand.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        // A payload read where it lies is passed by address as its reference.
        if by_address
            && self
                .tables
                .expression(self.handled(value).node)
                .is_some_and(|node| {
                    matches!(
                        node.op,
                        CheckedOp::Variant {
                            op: VariantOp::Get { .. },
                            ..
                        }
                    )
                })
            && self.lends_place(value)
        {
            let place = self.lvalue(ctx, value)?;
            let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
            return self.place_reference(ctx, &place, handle_ty, (&location, read_origin(&place)));
        }
        let before = self.block().deref(ctx).iter(ctx).count();
        let reads = match binding {
            Some(OperandBinding::Owned) => false,
            Some(OperandBinding::Read { .. }) => self.binds_temporary(value),
            None => false,
        };
        let slot = if let Some(slot) = self.own_result_slot(ctx, value)? {
            slot
        } else {
            let uses = Uses {
                owned: binding == Some(OperandBinding::Owned),
                addressed: by_address,
                ..Uses::default()
            };
            let built = self.operand(ctx, value, uses)?;
            let stored = match self.result_storage(ctx, value, built)? {
                Some(slot) => Some(slot),
                None => match self.anchor(ctx, value, built, reads && by_address)? {
                    Some(Anchor::Slot(slot)) => Some(slot),
                    Some(Anchor::Read(read)) => return Ok(read),
                    None => self.loaned_call_result(ctx, value, built)?,
                },
            };
            let Some(slot) = stored else {
                if by_address {
                    return self.materialize_operand(ctx, value, built);
                }
                setup.defer(self, ctx, before, false);
                return Ok(built);
            };
            slot
        };
        let ty = self.slot_ty(ctx, slot);
        let place = Place::root(slot, Some(ty));
        let taken = if !reads {
            if by_address {
                return self.refuse("arg.materialized");
            }
            self.slot_forward(ctx, slot, &location)?
        } else if by_address {
            let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
            self.place_reference(ctx, &place, handle_ty, (&location, slot))?
        } else {
            self.load_place(ctx, &place, ty, (&location, slot))?
        };
        self.value_tys.entry(taken).or_insert(ty);
        setup.defer(self, ctx, before, false);
        Ok(taken)
    }

    /// The slot `expression` builds its own result in, which is its storage
    /// and which a `read` reads in place: a conditional expression's or an
    /// `and`/`or`'s whose result is not register-passable and that no borrow
    /// is over, its arms moving their values into it, or a capturing lambda's
    /// ([`Self::lambda_slot`]). `None` for any other expression.
    pub fn own_result_slot(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
    ) -> Result<Option<VarId>, EmitError> {
        if let Some(node) = self.tables.expression(self.handled(expression).node)
            && let CheckedOp::Lambda { def } = node.op
        {
            return self.lambda_slot(ctx, node, def);
        }
        let Ok((used, borrow)) = self.used(expression, "arg") else {
            return Ok(None);
        };
        let Some(node) = self.tables.expression(used.node) else {
            return Ok(None);
        };
        if borrow.is_some() || node.op.result() == Some(ResultConvention::Direct) {
            return Ok(None);
        }
        match (&node.op, used.children.as_slice()) {
            (CheckedOp::IfExpr { comptime, .. }, [cond, then, orelse]) => self
                .conditional_into_slot(ctx, node, (cond, *comptime), (then, orelse))
                .map(Some),
            (CheckedOp::Infix(op @ (InfixOp::And | InfixOp::Or), ..), [left, right]) => self
                .short_circuit_into_slot(ctx, node, *op, (left, right))
                .map(Some),
            _ => Ok(None),
        }
    }

    /// The anchor of `value`, the temporary call operand `expression`
    /// evaluated, when it borrows caller storage: a call's, an operator's
    /// calling its dunder, an address builtin's, or a variant storage op's
    /// struct result (when the call being built anchors its arguments), or a
    /// subscript's view, carrying loans no conversion's slot holds. One
    /// returned through memory is bound to its call-result slot, which holds
    /// the loans; any other is stored in a hidden `$arg_loan_r<N>` slot
    /// holding them, read back as the operand, or passed as the slot's
    /// immutable reference when its parameter reads it by address
    /// (`addressed`), and kept alive until the construct consuming it ends
    /// ([`Self::flush_anchors`]).
    fn anchor(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        value: Value,
        addressed: bool,
    ) -> Result<Option<Anchor>, EmitError> {
        let Some(node) = self.tables.expression(self.handled(expression).node) else {
            return self.refuse("expr.unchecked");
        };
        let source = self
            .converted(expression)
            .map_or(expression, |(_, source)| source);
        let source = self.handled(source);
        let Some(core) = self.tables.expression(source.node) else {
            return self.refuse("expr.unchecked");
        };
        let subscript_view = matches!(
            core.op,
            CheckedOp::Index { .. }
                | CheckedOp::MultiIndex { .. }
                | CheckedOp::Variant {
                    op: VariantOp::Project { .. },
                    ..
                }
        );
        let call_temporary = self.anchors_allowed
            && (core.op.is_method_call()
                || core.op.operator_call().is_some()
                || matches!(
                    core.op,
                    CheckedOp::Call { .. }
                        | CheckedOp::Address { .. }
                        | CheckedOp::Variant {
                            op: VariantOp::Make { .. } | VariantOp::MakeInitWith { .. },
                            ..
                        }
                ));
        let anchored_by_conversion = self.converts(expression)
            && (self
                .tables
                .materialized_temporary(expression.node)
                .is_some()
                || self
                    .conversion_view_loans
                    .contains_key(&self.handled(expression).node));
        if !(call_temporary || subscript_view)
            || anchored_by_conversion
            || node
                .ty
                .as_ref()
                .is_none_or(|ty| ty.non_pointer_struct(ctx).is_none())
        {
            return Ok(None);
        }
        let loans = self.aggregate_borrows(ctx, expression)?;
        if loans.is_empty() {
            return Ok(None);
        }
        let location = node.location();
        let Some(reg) = self.value_regs.get(&value).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let value_ty = self.value_tys.get(&value).copied();
        let Some(ty) = value_ty.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        if self.indirect_result(expression) {
            let slot = self.call_result_slot(ctx, value, (reg, ty))?;
            self.establish_loans(ctx, slot, &loans, &location)?;
            self.aggregate_loans.insert(slot, loans);
            return Ok(Some(Anchor::Slot(slot)));
        }
        let slot = self.hidden_slot(ctx, value, (&format!("{ARG_LOAN_SLOT}{reg}"), ty))?;
        self.establish_loans(ctx, slot, &loans, &location)?;
        self.aggregate_loans.insert(slot, loans);
        let place = Place::root(slot, Some(ty));
        let read = if addressed {
            let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
            self.place_reference(ctx, &place, handle_ty, (&location, slot))?
        } else {
            let read = self.load_place(ctx, &place, ty, (&location, slot))?;
            self.value_tys.insert(read, ty);
            read
        };
        self.pending_anchors.push(slot);
        Ok(Some(Anchor::Read(read)))
    }

    /// The storage of `value`, by-address `read` operand `expression` that no
    /// storage holds: for a temporary the operand owns, a hidden slot it is
    /// materialized in, holding the operand's loans, passed as its reference
    /// ([`Self::materialize_in_slot`]), as upstream passes the `!lit.ref` of
    /// an anonymous temporary; a reference, a function's name, and a
    /// value read out of storage it does not own stay values. A read that
    /// lends its place has built that place's reference already
    /// ([`Self::place_use`]); one that loaded it is refused
    /// (`arg.materialized_load`).
    fn materialize_operand(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        value: Value,
    ) -> Result<Value, EmitError> {
        if defined_by::<RefLoadOp>(ctx, value) {
            return self.refuse("arg.materialized_load");
        }
        let Some(ty) = self.value_or_node_ty(value, expression.node) else {
            return Ok(value);
        };
        if !owned_temporary(ctx, value, Some(ty)) {
            return Ok(value);
        }
        self.materialize_in_slot(ctx, expression, value, ty)
    }

    /// The error region of a call raising an error of type `ty` into slot
    /// `slot`, its flag `flag`: an `hlcf.if` on the flag whose `then` marks
    /// the error slot initialized and raises to the `try` the call is in, or
    /// out of the function, through that slot, or, given the error's
    /// `conversion`, through the nearest error slot, which it stores the
    /// converted error into; and whose `else` yields.
    fn error_region(
        &mut self,
        ctx: &mut Context,
        flag: Value,
        (slot, ty): (VarId, TypeHandle),
        conversion: Option<&(ConversionMaterialization, SourceSpan)>,
    ) -> Result<(), EmitError> {
        let op = IfOp::new(ctx, flag, Vec::new(), 0).get_operation();
        self.in_region(ctx, (op, 0), |this, ctx| {
            let place = Place::root(slot, Some(ty));
            let (reference, attr, steps) = this.place_operand(ctx, &place)?;
            let marked = MarkInitializedOp::new(ctx, reference, attr).get_operation();
            this.define_after_steps(ctx, steps, marked, &[]);
            if let Some((conversion, site)) = conversion {
                let error = this.converted_error(ctx, (slot, ty), conversion, site)?;
                let exit = this.raise_exit(ctx, error, Some(ty))?;
                this.terminate(ctx, exit);
                return Ok(());
            }
            let exit = match &this.raise_target {
                Some(target) => {
                    let Some((handler, _)) = target.handler(ctx, Some(ty)) else {
                        return this.refuse("call.raise_unrouted");
                    };
                    TryRaiseOp::new(ctx, target.label, handler, Vec::new()).get_operation()
                }
                None => new_op::<ErrorReturnOp>(ctx, Vec::new(), Vec::new(), 0).get_operation(),
            };
            this.terminate(ctx, exit);
            Ok::<_, EmitError>(())
        })?;
        self.in_region(ctx, (op, 1), |this, ctx| {
            let yielded = new_op::<YieldOp>(ctx, Vec::new(), Vec::new(), 0).get_operation();
            this.terminate(ctx, yielded);
        });
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// The interior invalidations call `node`, which `expression` evaluates,
    /// makes: each argument's, unless its core is a call that has made its
    /// own, then the call's.
    pub fn call_invalidations(
        &self,
        expression: &HirExpr,
        node: &CheckedExpr,
        args: &[CheckedNodeId],
    ) -> Vec<CallInvalidation> {
        args.iter()
            .filter_map(|argument| self.evaluation_invalidation(child(expression, *argument)?))
            .chain([CallInvalidation {
                facts: node.effects.invalidations.clone(),
                site: node.location(),
            }])
            .collect()
    }

    /// The interior invalidations the boundary of a call bound by `contract`
    /// at `site` makes: each argument's at its value, then the call's own at
    /// `site`.
    pub fn call_boundary(
        contract: &CheckedCallContract,
        site: &SourceSpan,
    ) -> Vec<CallInvalidation> {
        contract
            .boundary
            .arguments
            .iter()
            .map(|argument| (&argument.invalidations, &argument.value_source))
            .chain([(&contract.boundary.invalidations, site)])
            .map(|(facts, site)| CallInvalidation {
                facts: facts.clone(),
                site: site.clone(),
            })
            .collect()
    }

    /// The interior invalidations evaluating `operand` makes, its core's, at
    /// `operand`, unless the core is a call that has made its own.
    pub fn evaluation_invalidation(&self, operand: &HirExpr) -> Option<CallInvalidation> {
        let core = self.tables.expression(self.core(operand).node)?;
        if self.called.contains(&core.id)
            || self.call_sites.contains(&core.location().without_syntax())
        {
            return None;
        }
        self.core_invalidation(operand)
    }

    /// The interior invalidations of `operand`'s core, at `operand`.
    pub fn core_invalidation(&self, operand: &HirExpr) -> Option<CallInvalidation> {
        let core = self.tables.expression(self.core(operand).node)?;
        Some(CallInvalidation {
            facts: core.effects.invalidations.clone(),
            site: self.tables.expression(operand.node)?.location(),
        })
    }

    /// Make `invalidations` right after the call op just appended, as
    /// upstream's `CheckLifetimes` checks a call's operands, then ends the
    /// interiors the call mutates, then defines its results; the last op
    /// made, if any.
    pub fn invalidate_after_call(
        &mut self,
        ctx: &mut Context,
        invalidations: &[CallInvalidation],
    ) -> Result<Option<Ptr<Operation>>, EmitError> {
        let call = self.block().deref(ctx).get_tail();
        for CallInvalidation { facts, site } in invalidations {
            self.invalidate(ctx, facts, site, None)?;
        }
        let last = self.block().deref(ctx).get_tail();
        Ok(last.filter(|_| last != call))
    }

    /// Make the interior invalidations of `operand`'s core here, at
    /// `operand`: those of a store or a read that is no call.
    pub fn interior_invalidations(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
    ) -> Result<(), EmitError> {
        match self.core_invalidation(operand) {
            Some(CallInvalidation { facts, site }) => self.invalidate(ctx, &facts, &site, None),
            None => Ok(()),
        }
    }

    /// Whether `operand`, under the uses over it, is a place the call reads at
    /// its setup: a name of a local or a field chain over one, read as a
    /// value, which no reference reaches.
    pub fn call_setup_read(&mut self, ctx: &Context, operand: &HirExpr) -> bool {
        let operand = self.materialized_literal(operand).unwrap_or(operand);
        let denoted = self
            .used(unrebound(self.tables, operand), "arg")
            .ok()
            .and_then(|(used, _)| self.tables.expression(used.node))
            .is_some_and(|node| self.denoted_name(ctx, node).is_some());
        !denoted && self.place_setup_read(ctx, operand)
    }

    /// The literal `operand` materializes at its parameter's type, which the
    /// call's setup reads where it lies.
    fn materialized_literal<'e>(&self, operand: &'e HirExpr) -> Option<&'e HirExpr> {
        let handled = self.handled(operand);
        match self.tables.expression(handled.node)?.op {
            CheckedOp::Implicit {
                op: ImplicitOp::Materialize { .. },
                ..
            } => handled.children.first(),
            _ => None,
        }
    }

    /// [`Self::call_setup_read`] of an operand its callee takes by address,
    /// which has storage whatever its name denotes.
    fn place_setup_read(&mut self, ctx: &Context, operand: &HirExpr) -> bool {
        let Ok((used, _)) = self.used(unrebound(self.tables, operand), "arg") else {
            return false;
        };
        let mut root = used;
        loop {
            let Some(node) = self.tables.expression(root.node) else {
                return false;
            };
            match &node.op {
                CheckedOp::Member { .. } => match root.children.first() {
                    Some(object) => match self.used(object, "arg") {
                        Ok((object, _)) => root = object,
                        Err(_) => return false,
                    },
                    None => return false,
                },
                CheckedOp::Named { .. } => {
                    return self.yields_destination(root, node)
                        && self
                            .walrus_destinations
                            .get(&node.id)
                            .is_none_or(|place| !self.reference_reaches(place));
                }
                CheckedOp::Identifier(name, _) => {
                    if self.function_name(node, name).is_some()
                        || self.named_closure(node).is_some()
                        || node.ty.as_ref().is_some_and(|ty| {
                            origin_bearing_pointer(ctx, *ty)
                                || ty.callable(ctx).is_some()
                                || ty.callable_bound(ctx).is_some()
                        })
                    {
                        return false;
                    }
                    let Ok(slot) = self.local_slot(node) else {
                        return false;
                    };
                    return !self.aliases.contains_key(&slot)
                        && !self.runtime_aliases.contains(&slot);
                }
                _ => return false,
            }
        }
    }

    /// Whether `expression` is the name of a local no reference reaches,
    /// whose type is an aggregate, a struct but a `SIMD`, a tuple, a pack, or
    /// a parameter, which an in-place read loads where it lies.
    fn aggregate_name(&mut self, ctx: &Context, expression: &HirExpr) -> bool {
        let Some(node) = self.tables.expression(expression.node) else {
            return false;
        };
        let CheckedOp::Identifier(name, _) = &node.op else {
            return false;
        };
        let aggregate = node.ty.as_ref().is_some_and(|ty| {
            !origin_bearing_pointer(ctx, *ty)
                && (ty.non_simd_struct(ctx).is_some()
                    || ty.isa::<LiteralStructType>(ctx)
                    || ty.isa::<RuntimePackType>(ctx)
                    || ty.isa::<VariadicPackType>(ctx)
                    || ty.isa::<VariantType>(ctx)
                    || (ty.isa::<ParamType>(ctx) && !ty.is_self_type(ctx)))
        });
        if !aggregate || self.function_name(node, name).is_some() {
            return false;
        }
        self.local_slot(node).is_ok_and(|slot| {
            !self.aliases.contains_key(&slot) && !self.runtime_aliases.contains(&slot)
        })
    }

    /// Whether a copy the check makes lies over the read `expression` is
    /// under the uses over it.
    pub fn copies_value(&self, expression: &HirExpr) -> bool {
        let handled = self.handled(expression).node;
        let mut at = expression;
        while at.node != handled {
            if self.copies(at) {
                return true;
            }
            let Some(next) = at.children.first() else {
                return false;
            };
            at = next;
        }
        false
    }

    /// The operand of copy construction `node`'s `copy=` argument `keyword`
    /// over a source no simple place holds, built in a setup of its own.
    fn unplaced_copy_source(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        keyword: &CheckedKwArg,
    ) -> Result<Vec<Value>, EmitError> {
        let mut setup = CallSetup::default();
        let operands = self.keyword_operands(
            ctx,
            (expression, node),
            (std::slice::from_ref(keyword), true),
            &mut setup,
        )?;
        self.close_setup(ctx, node, setup);
        Ok(operands)
    }

    /// Whether `expression` is a copy the check makes of a place.
    fn copies(&self, expression: &HirExpr) -> bool {
        matches!(
            self.tables.expression(expression.node).map(|node| &node.op),
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Copy,
                ..
            })
        )
    }

    /// Whether `expression` is a temporary its consumer binds rather than a
    /// place it names.
    fn binds_temporary(&self, expression: &HirExpr) -> bool {
        let Ok((used, _)) = self.used(expression, "arg") else {
            return true;
        };
        self.tables
            .expression(used.node)
            .is_some_and(|node| match &node.op {
                CheckedOp::Identifier(..) | CheckedOp::Member { .. } => false,
                CheckedOp::Transfer { .. } => false,
                CheckedOp::Variant {
                    op: VariantOp::Project { .. } | VariantOp::Get { .. },
                    ..
                } => false,
                CheckedOp::Index { .. } => node
                    .op
                    .selected_call()
                    .is_some_and(|contract| contract.reference_result.is_none()),
                _ => true,
            })
    }

    /// The node `expression` evaluates under the uses over it.
    fn handled_call<'e>(&self, expression: &'e HirExpr) -> &'e HirExpr {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Read { .. } | ImplicitOp::Copy,
                ..
            }) => expression
                .children
                .first()
                .map_or(expression, |operand| self.handled_call(operand)),
            _ => expression,
        }
    }
}

/// A call's written arguments in source order: its positional ones
/// `args`, then the values of its `keywords`.
pub fn written(args: &[CheckedNodeId], keywords: &[CheckedKwArg]) -> Vec<CheckedNodeId> {
    args.iter()
        .copied()
        .chain(keywords.iter().map(|keyword| keyword.value))
        .collect()
}

/// The `kgen.call` parameter arguments of a call's compile-time
/// arguments `param_args`: each argument a parameter declaration binds,
/// unvalued.
pub fn unnamed_param_args(param_args: &[CheckedParameter]) -> Vec<PayloadParamArg> {
    param_args
        .iter()
        .flat_map(|parameter| {
            parameter.arguments.iter().map(|_| PayloadParamArg {
                name: optional_name(parameter.declaration.as_deref()),
                value: false,
                expr: OptionalParam::Absent,
            })
        })
        .collect()
}

/// The child of `expression` evaluating node `id`.
pub fn child(expression: &HirExpr, id: CheckedNodeId) -> Option<&HirExpr> {
    expression.children.iter().find(|child| child.node == id)
}

/// How call `node` binds its run-time argument `source`, by the
/// effective convention its selected callee declares for it.
pub fn binding(node: &CheckedExpr, source: CheckedCallArgumentSource) -> Option<OperandBinding> {
    if let Some(contract) = node.op.selected_call() {
        return contract
            .arguments
            .iter()
            .find(|argument| argument.source == source)
            .and_then(|argument| OperandBinding::of(argument.convention, argument.by_address));
    }
    node.op
        .callee()?
        .conventions
        .as_ref()?
        .iter()
        .find(|argument| argument.source == source)
        .and_then(|argument| OperandBinding::of(argument.convention, argument.by_address))
}

impl Emitter<'_> {
    /// Whether `read` reads the reference an accessor or a call returns
    /// whose referent may own droppable storage or depends on a parameter,
    /// which is read where it lies, uncopied.
    fn borrows_reference_result(&self, ctx: &Context, read: &HirExpr) -> bool {
        self.used(read, "arg").is_ok_and(|(used, _)| {
            self.read_reference(used).is_some_and(|(reference, _)| {
                let ty = reference.referent;
                AstType(ty).expression(ctx).is_some() || owns_droppable_storage(ctx, ty)
            })
        })
    }

    /// Whether `read` projects a field out of a call's reference result
    /// whose receiver chain reads a temporary the check materialized, or out
    /// of `any_root`'s, a read built at the projection's own location: an
    /// operand its callee does not bind by address, as a collector's element.
    fn projects_reference(&mut self, ctx: &Context, read: &HirExpr, any_root: bool) -> bool {
        let mut expression = read;
        let mut projected = false;
        loop {
            if let Some((_, call)) = self.read_reference(expression) {
                return projected && (any_root || !self.chain_root_reads_place(ctx, call));
            }
            let Ok((used, _)) = self.used(expression, "arg") else {
                return false;
            };
            let member = self
                .tables
                .expression(used.node)
                .is_some_and(|node| matches!(node.op, CheckedOp::Member { .. }));
            match used.children.first() {
                Some(object) if member => {
                    projected = true;
                    expression = object;
                }
                _ => return false,
            }
        }
    }
}

/// `operand` under the `rebind`s over it and the uses between them, since a
/// rebound place is read where it lies.
fn unrebound<'e>(tables: &CheckedTables, operand: &'e HirExpr) -> &'e HirExpr {
    let mut expression = operand;
    let mut inner = operand;
    while let Some(CheckedOp::Implicit { op, .. }) =
        tables.expression(inner.node).map(|node| &node.op)
        && let Some(child) = inner.children.first()
    {
        match op {
            ImplicitOp::Rebind { .. } => expression = child,
            ImplicitOp::Copy
            | ImplicitOp::Read { .. }
            | ImplicitOp::Retain
            | ImplicitOp::LoadNoCopy
            | ImplicitOp::Consume { .. }
            | ImplicitOp::Borrow { .. } => {}
            _ => break,
        }
        inner = child;
    }
    expression
}

/// Where an argument anchor holds a temporary: the call-result slot the
/// operand is then taken from, or the hidden slot's read the operand is.
enum Anchor {
    Slot(VarId),
    Read(Value),
}

/// Whether `value` is defined by an op of `T`.
fn defined_by<T: Op>(ctx: &Context, value: Value) -> bool {
    match value.defining_entity() {
        DefiningEntity::Op(op) => Operation::is_op::<T>(op, ctx),
        DefiningEntity::Block(_) => false,
    }
}

/// Whether `op` forwards a slot's value out of it.
fn forwards_slot(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<LoadConsumeOp>(op, ctx)
        && Access::carried(ctx, op).iter().any(|access| {
            matches!(
                access,
                Access::Use(VarUseAttr {
                    mode: PayloadUseMode::Forward,
                    ..
                })
            )
        })
}

/// Whether `value` is a slot's value forwarded out of it.
fn forwards_value(ctx: &Context, value: Value) -> bool {
    match value.defining_entity() {
        DefiningEntity::Op(op) => forwards_slot(ctx, op),
        DefiningEntity::Block(_) => false,
    }
}

/// Whether `ty` is a pointer whose origin names a single place, which a
/// call reads as a value rather than at its setup.
fn origin_bearing_pointer(ctx: &Context, ty: AstType) -> bool {
    ty.pointer_lit_ref(ctx)
        .is_some_and(|reference| single_place(ctx, reference.origin.uncast(ctx)))
}

/// Whether `ty` is the built-in scalar `scalar`, a literal type whatever its
/// value.
fn is_scalar(ctx: &Context, ty: AstType, scalar: ScalarKind) -> bool {
    match scalar {
        ScalarKind::Int => ty.is_int(ctx),
        ScalarKind::UInt => ty.is_uint(ctx),
        ScalarKind::Float64 => ty.is_float64(ctx),
        ScalarKind::Bool => ty.is_bool(ctx),
        ScalarKind::IntLiteral => ty.is_int_literal(ctx),
        ScalarKind::FloatLiteral => ty.is_float_literal(ctx),
        ScalarKind::StringLiteral => ty.is_string_literal(ctx),
    }
}

/// Whether the `read` implicit operation `node` is reads its operand by
/// value.
const fn reads_by_value(node: &CheckedExpr) -> bool {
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
}
