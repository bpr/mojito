//! Checked semantic handoff between the frontend and lowering.

use mojito_ast::ast::{
    ArgConvention, BindingMode, CollectionKind, Expr, ExprKind, ImportNames, InfixOp,
    MethodProvenance, ParamKind, PrefixOp,
};
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_common::token::{SourceSpan, Span, SyntaxId};
use mojito_types::origin::{OriginParamId, OwnerId};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{SimdDtype, Ty};
use std::collections::HashMap;
use std::sync::Arc;

mod encoding;
mod rewrite_types;

/// Stable identity within one checked program. Unlike a source span this remains
/// unique for synthesized nodes and for multiple semantic nodes at one location.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct CheckedNodeId(pub u32);

/// How an expression participates in evaluation.
///
/// New categories can be added without changing source syntax; in particular,
/// future patterns and suspended computations can refer to nodes rather than
/// impersonating ordinary values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum ValueCategory {
    Value,
    Place,
    Type,
    CompileTime,
}

/// Extensible control/effect summary.
///
/// Suspension is deliberately independent from raising: future coroutines,
/// generators, and delimited continuations can introduce resume edges without
/// being encoded as exceptions or calls.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct EffectFacts {
    pub raises: Option<Ty>,
    pub may_suspend: bool,
    pub diverges: bool,
    /// The interior-reference generations evaluating the node makes stale,
    /// each rooted below a checked base origin: a call's, through a `mut`
    /// receiver or argument, or a write's, below the place it replaces, as
    /// an MLIR op reports the resources it writes through its memory
    /// effects.
    pub invalidations: Vec<InteriorInvalidation>,
}

/// One source argument after ordinary call binding selected a concrete method
/// parameter.
///
/// Keeping the source slot and effective convention together lets the HIR and
/// the emitter retain caller storage without rebuilding keyword/default
/// binding or origin-dependent `ref` mutability.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedCallArgument {
    pub source: CheckedCallArgumentSource,
    pub parameter_ty: Ty,
    /// The declared ABI requires a caller place even when origin solving turns
    /// an immutable `ref` into an effective read for conflict analysis.
    pub requires_place: bool,
    /// Effective access after parametric reference mutability is solved.
    pub convention: Option<mojito_ast::ast::ArgConvention>,
    /// See [`CheckedArgumentConvention::by_address`].
    #[serde(default)]
    pub by_address: bool,
}

/// One run-time argument of a call and the effective convention of the
/// parameter its selected callee binds it to
/// ([`CheckedCallee::conventions`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedArgumentConvention {
    pub source: CheckedCallArgumentSource,
    pub convention: Option<mojito_ast::ast::ArgConvention>,
    /// The callee receives the argument's storage, not a value: its
    /// parameter is declared `mut` or `ref`, or is a `read` whose declared
    /// type (before the call's substitution; a trait requirement's with
    /// `Self` bound to the receiver's type) the check did not prove
    /// register-passable. It is upstream's `!lit.ref` argument, which
    /// `LowerArgConventions` reads through once an instance proves the
    /// type register-passable. A collector's element is never by address.
    #[serde(default)]
    pub by_address: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CheckedCallArgumentSource {
    Positional(usize),
    Keyword(usize),
    Default,
}

/// One declared compile-time parameter of a selected call.
///
/// As [`CheckedParameter`] is to a checked call's op, and upstream's call
/// op holds one attribute per declared parameter: the bracket arguments the
/// call's binder bound to it, none for an omitted or inferred parameter and
/// one per element for a pack. A contract's list is in the order of its
/// callee's whole declared list, an origin argument in its binder's slot;
/// a bracket argument bound to no declaration follows those parameters.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedCallParameter {
    pub arguments: Vec<CheckedCallParameterArgument>,
}

/// One bracket argument a selected call binds to a declared parameter.
///
/// An argument the call carries as an attribute (a type, or a value the
/// check closed) has no run-time operand. Any other value argument names
/// its operand by the source occurrence lowering already evaluated, whose
/// register the call reuses, as [`CheckedCallArgumentBoundary::value_source`]
/// names a run-time argument's.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedCallParameterArgument {
    pub operand: Option<SourceSpan>,
}

/// One checker-selected adaptation of an already-evaluated call argument.
///
/// These are deliberately call-local: augmented subscripts may send the same
/// source value through different getter and setter parameter contracts.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CheckedCallValueAdjustment {
    ResolveCallable {
        target: String,
    },
    /// The implicit constructor `target`, applied at the conversion's own
    /// compile-time arguments (a literal source's `IntLiteral[v]`).
    ImplicitConversion {
        target: String,
        instantiated_args: Vec<mojito_types::types::TyArg>,
        /// Whether the constructor reads its source by address: it reads
        /// it ([`ConversionSource::Read`]), and the source's type is not
        /// proven register-passable, as
        /// [`ConversionMaterialization::by_address`].
        #[serde(default)]
        source_by_address: bool,
    },
    IndexNormalization {
        target: String,
    },
    MaterializeLiteral {
        target: Ty,
    },
    /// The materialization of a `@__nonmaterializable` source to its
    /// target, which the `ImplicitConversion` after it converts.
    MaterializeSource(Box<ConversionMaterialization>),
}

/// Call-boundary facts for one supplied argument.
///
/// `value_source` identifies the source occurrence which the emitter evaluates
/// once. Lowering must derive a separate per-call register by applying
/// `adjustments`, retain the original caller place when the corresponding
/// [`CheckedCallArgument`] requires it, and emit the invalidations immediately
/// at this call rather than at source evaluation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedCallArgumentBoundary {
    pub source: CheckedCallArgumentSource,
    pub value_source: SourceSpan,
    pub adjustments: Vec<CheckedCallValueAdjustment>,
    pub invalidations: Vec<InteriorInvalidation>,
}

/// Effects and value adaptations whose semantic location is one selected call.
///
/// Keeping this on the contract makes two calls over shared syntax independent:
/// the source operands are still evaluated once, but conversions and mutation
/// effects occur according to each callee's own signature.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct CheckedCallBoundary {
    pub arguments: Vec<CheckedCallArgumentBoundary>,
    /// Receiver/call-site generation changes, emitted at the call boundary.
    pub invalidations: Vec<InteriorInvalidation>,
}

/// A checker-proven adaptation applied at an abstract call boundary.
///
/// This is deliberately not inferred from the runtime value: a value-returning
/// method may itself produce a reference-valued element.  Execution consults
/// the retargeted declaration's ABI and performs this adapter only when that
/// declaration returns through the reference ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CheckedResultAdapter {
    /// Mojo permits `Iterator.__next__ -> Element` to be implemented as
    /// `__next__ -> ref[o] Element` when `Element: Copyable`.  An abstract call
    /// observes the promised value result, so it must read and lifecycle-copy
    /// the concrete reference return.
    CopyIteratorReference,
}

/// Canonical checker-to-lowering contract for one selected method-like call.
///
/// Nominal subscripts use this exact record rather than a reduced parallel
/// resolver. Future syntactic call forms can share it without teaching the
/// emitter overload resolution, origin solving, or effect inference.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedCallContract {
    pub target: String,
    pub raises: Option<Ty>,
    /// Executable result type of the selected call. Reference-returning calls
    /// carry the full instantiated `ref` type here; surface expression typing
    /// still exposes the referent as a place-like value.
    pub result_ty: Ty,
    /// Explicit adaptation needed after retargeting an abstract call to its
    /// concrete implementation. Concrete calls never carry an adapter.
    pub result_adapter: Option<CheckedResultAdapter>,
    pub receiver_requires_place: bool,
    /// The selected target declares no receiver: a `@staticmethod` reached
    /// through an instance (`value.static_method()`). The receiver is
    /// evaluated and discarded; the call passes only the arguments.
    pub receiver_elided: bool,
    /// Effective receiver access; `receiver_requires_place` independently
    /// retains the declared ABI handle requirement.
    pub receiver_convention: Option<mojito_ast::ast::ArgConvention>,
    pub arguments: Vec<CheckedCallArgument>,
    pub captures: Vec<mojito_types::origin::CaptureOrigin>,
    pub reference_result: Option<mojito_types::origin::RefTy>,
    /// The call's compile-time parameters, one per binder of the argument
    /// view of `param_decls` ([`CheckedCallParameter`]), as the method
    /// binder binds them.
    pub parameter_arguments: Vec<CheckedCallParameter>,
    /// The selected callee's whole declared list, origin binders in place.
    pub param_decls: Vec<mojito_types::types::ParamDecl>,
    /// The solved arguments over `param_decls`, one per declared binder, in
    /// the caller's binder scope, as a call's `instantiated_args`: the
    /// application the call carries. Empty when the callee declares none.
    #[serde(default)]
    pub instantiated_args: Vec<mojito_types::types::TyArg>,
    pub boundary: CheckedCallBoundary,
    /// The bound a call through an archetype receiver was selected by when
    /// it differs from what the receiver's type spells: a type parameter
    /// refined by the scope's `where` clauses or `comptime if` conditions,
    /// an associated projection, or an element of a pack still a parameter
    /// (`args[i]` of `*Ts: Writable`), whose bound the pack declares.
    /// Upstream rebinds such a receiver to
    /// the downcast type `downcast(T, Traits)` (`maybeRefineParamType`);
    /// later phases find the requirement the call names through it.
    #[serde(default)]
    pub refined_bound: Option<Vec<String>>,
}

/// The accessor pair a nominal subscript a store writes applies.
///
/// The subscript is the place of `receiver[index] OP= rhs`, or of
/// `receiver[index] = value` through a mutable-reference `__getitem__`, as
/// upstream's `SubscriptDLValue` holds its `__getitem__` and `__setitem__`.
///
/// A value-returning getter is followed by a setter, while a mutable-reference
/// getter writes the computed result directly through that handle and
/// therefore has no setter. In either case the receiver and indices are
/// evaluated only once. The in-place dunder an augmented store calls on the
/// element is the statement's own ([`CheckedStmtOp::AugAssign`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedSubscriptStore {
    pub getter: CheckedCallContract,
    /// Absent exactly when `getter.reference_result` is mutable and lowering
    /// finishes through the getter's handle instead of invoking `__setitem__`.
    /// Present, it receives the getter's updated result by its value
    /// parameter's convention: taken when owned, read in place when `read`.
    pub setter: Option<CheckedCallContract>,
    /// Ordinary value type read from the getter (the referent for `ref` results).
    pub operand_ty: Ty,
    pub result_ty: Ty,
}

/// The accessors a nominal subscript used as a place applies, its op's own
/// attribute ([`CheckedOp::subscript_lvalue`]), as upstream's
/// `SubscriptDLValue` is loaded and stored through them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CheckedSubscriptLValue {
    /// The place a store writes ([`CheckedSubscriptStore`]).
    Store(CheckedSubscriptStore),
    /// The place a value getter's result is written back to
    /// ([`CheckedSubscriptWriteBack`]).
    WriteBack(CheckedSubscriptWriteBack),
    /// The place a store writes through the op's selected `__setitem__`
    /// ([`CheckedCallee::contract`]), passing its value under
    /// `value_keyword`, as upstream's `SubscriptDLValue::emitStore` takes
    /// `setterValueName`.
    Set { value_keyword: String },
}

impl CheckedSubscriptLValue {
    /// Whether a store to the place calls its `__setitem__`.
    pub const fn stores_through_setter(&self) -> bool {
        match self {
            Self::Store(store) => store.setter.is_some(),
            Self::WriteBack(_) | Self::Set { .. } => true,
        }
    }
}

/// The accessor pair through which a value `__getitem__`'s result, used as
/// a mutable place, is written back, as upstream's `SubscriptDLValue` is
/// loaded, modified, and stored.
///
/// The place is the base of a store (`receiver[index].field = value`,
/// `receiver[i][j] = value`), a `mut self` receiver, or a `mut` argument.
/// Lowering calls the getter into a temporary, applies the operation to the
/// temporary, then passes it to the setter. The receiver and indices are
/// evaluated once.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedSubscriptWriteBack {
    /// The selected `__getitem__`, also the node's callee contract
    /// ([`CheckedCallee::contract`]).
    pub getter: CheckedCallContract,
    /// The selected `__setitem__`, over a value of the element type; it
    /// receives the temporary by its value parameter's convention.
    pub setter: CheckedCallContract,
    /// The keyword the setter takes its value under.
    pub value_keyword: String,
    /// The getter's result type, the temporary's.
    pub element: Ty,
}

/// Ownership mode selected for a checked iteration expression.
///
/// This is a semantic distinction, not a runtime guess: owned iteration must
/// dispatch to an `__iter__(var self)` implementation, while ordinary
/// iteration uses a borrowed receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum IterationMode {
    Borrowed,
    Owned,
}

/// Checker-proven adaptation from one raw `__next__` result into the loop
/// target's storage convention.
///
/// Source ownership is deliberately absent: [`IterationMode`] selects borrowed
/// versus consuming `__iter__`, while this enum describes only what the target
/// spelling does with each yielded item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum IterationBindingAction {
    /// Move a freshly yielded value into an explicit `var` target that owns it
    /// and may transfer it onward.
    MoveValue,
    /// Bind a freshly yielded rvalue into an immutable or `ref` target's own
    /// per-iteration storage, which the target cannot assign; an immutable
    /// target may still move it out, and what stays is dropped at the
    /// iteration's end. The value is stored directly (not aliased) because
    /// it has no external referent to borrow.
    BorrowValue,
    /// Read and lifecycle-copy a yielded reference into an owned `var` target.
    CopyReference,
    /// Preserve a yielded reference, possibly attenuating it to immutable for
    /// an implicit loop target.
    BorrowReference,
}

/// Complete checked plan for one loop/comprehension target.
///
/// `yielded_ty` is the exact result type of `__next__`; `binding_ty` is the
/// user-visible storage type. `mutable` is the loop variable's declared
/// mutability.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedIterationBinding {
    pub mode: mojito_ast::ast::BindingMode,
    pub action: IterationBindingAction,
    pub yielded_ty: Ty,
    pub binding_ty: Ty,
    pub mutable: bool,
}

impl CheckedIterationBinding {
    /// Whether `__next__` returns by its `ref` result convention, so the
    /// yield slot holding its result binds that reference.
    pub const fn yields_reference(&self) -> bool {
        matches!(
            self.action,
            IterationBindingAction::CopyReference | IterationBindingAction::BorrowReference
        )
    }
}

/// Exact checked contract for one iterator `__next__` call.
///
/// The result type is the type produced by the call itself, so a
/// reference-yielding iterator keeps its `TyKind::Ref` handle type rather than
/// collapsing to the referent.  The parallel reference fact carries the
/// executable origin/capability contract needed by lowering, while `raises`
/// records the selected exhaustion effect.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedIteratorCall {
    pub target: SymbolRef,
    pub result_ty: Ty,
    pub reference_result: Option<mojito_types::origin::RefTy>,
    pub raises: Option<Ty>,
    pub result_adapter: Option<CheckedResultAdapter>,
    /// The bound a call through a trait bound selects its requirement
    /// through, when it differs from what the iterator type spells
    /// ([`CheckedCallContract::refined_bound`]): an associated projection's
    /// declaring trait, or the standard `Iterator` a loop falls back to.
    #[serde(default)]
    pub refined_bound: Option<Vec<String>>,
    /// The selected `__next__`'s declared compile-time parameter list and
    /// the loop's solved arguments over it, as an ordinary method call's
    /// [`CheckedCallContract::param_decls`] and
    /// [`CheckedCallContract::instantiated_args`]; empty when it declares
    /// none.
    #[serde(default)]
    pub param_decls: Vec<mojito_types::types::ParamDecl>,
    #[serde(default)]
    pub instantiated_args: Vec<mojito_types::types::TyArg>,
}

impl CheckedIteratorCall {
    /// This `__next__` call as an ordinary method call's contract: the
    /// iterator received `mut`, no arguments, and the call's result,
    /// reference, adapter, and parameters carried over. Upstream's
    /// `emitForStmt` emits `__next__` as a member call, so a later phase
    /// builds it by the one method-call rule.
    pub fn contract(&self) -> CheckedCallContract {
        CheckedCallContract {
            target: self.target.as_str().to_string(),
            raises: self.raises.clone(),
            result_ty: self.result_ty.clone(),
            result_adapter: self.result_adapter,
            receiver_requires_place: false,
            receiver_elided: false,
            receiver_convention: Some(mojito_ast::ast::ArgConvention::Mut),
            arguments: Vec::new(),
            captures: Vec::new(),
            reference_result: self.reference_result.clone(),
            parameter_arguments: Vec::new(),
            param_decls: self.param_decls.clone(),
            instantiated_args: self.instantiated_args.clone(),
            boundary: CheckedCallBoundary::default(),
            refined_bound: self.refined_bound.clone(),
        }
    }
}

/// One resolved generic free-function application at a call site: the source
/// callee name and the compile-time arguments, in declaration order, exactly
/// as `resolve_use_params` returned them.
///
/// A construction records one too, under the struct's name: the struct's
/// arguments, then the selected constructor's own, in the layout the
/// constructor's declaration restates them (`Counter[4](1)` calls
/// `Counter[4].__init__`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericInstantiation {
    pub callee: String,
    pub arguments: Vec<mojito_types::types::TyArg>,
}

/// Fully resolved iterator protocol retained across the checked boundary.
///
/// `prepare` names the exact `__iter__` the loop calls, once, as upstream's
/// `emitForStmt` does, and `next` the `__next__` it calls on the iterator
/// each time round. Both carry exact symbols, so no later phase repeats
/// overload selection. `exhaustion` is the checked typed error `__next__`
/// raises when the iterator is spent.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IterationProtocol {
    pub mode: IterationMode,
    /// Target convention and result-category adaptation, filled once the
    /// checker has combined this source protocol with its loop target.
    pub binding: Option<Box<CheckedIterationBinding>>,
    /// Concrete borrowed collection storage retained by this iteration, a
    /// union where the source is a reference to one of several places. The
    /// checker records the canonical owner identity and interior generation;
    /// the HIR and the emitter use it both to avoid an accidental value copy
    /// and to keep the owner live while rejecting a use of an iterator after
    /// structural invalidation. Generic `Iterable` remains `None`: its
    /// abstract `Iterator.__next__` requirement yields `Element` values, so a
    /// `ref` loop target over a generic bound is rejected outright.
    pub borrowed_origin: Option<mojito_types::origin::Origin>,
    /// The declared interior projection of the yielded reference relative to
    /// the source origin (`__next__ -> ref[o._get_owned_interior["element"]]`
    /// leaves `[Interior("element")]`). Appended to the attached borrowed
    /// origin when the yielded reference names no place within the source,
    /// so the source loan carries the iterator's declared granularity;
    /// empty when the iterator declares no projection (whole-place loan) or
    /// the projection already resolved onto a concrete origin.
    pub yield_interior: Vec<mojito_types::origin::OriginSeg>,
    /// Whether the normalized iterator may refer to its source: its type
    /// carries an origin or its `__next__` returns a reference. Only then does
    /// the loop keep a split source live (and loaned) until the loop exits;
    /// otherwise the source dies as soon as `__iter__` returns, as upstream's
    /// ASAP destruction does.
    pub source_retained: bool,
    pub prepare: String,
    /// The error type the `prepare` `__iter__` raises, when it raises: the
    /// emitter calls that `__iter__` as an ordinary raising method call, as
    /// upstream's `emitForStmt` does, rather than inside the normalization.
    pub prepare_raises: Option<Ty>,
    /// How `prepare` receives a borrowed source by address: a `ref self`
    /// `__iter__` as a mutable reference, a `read self` one of a
    /// memory-only source as an immutable one, as upstream's `lit.call`
    /// takes a `!lit.ref` of the source's storage. `None` for an owned
    /// source and a register-passable `read` one.
    #[serde(default)]
    pub prepare_receiver: Option<mojito_types::origin::Mutability>,
    /// The bound a `prepare` through a trait bound selects its `__iter__`
    /// requirement through, when it differs from what the source type
    /// spells ([`CheckedCallContract::refined_bound`]).
    #[serde(default)]
    pub prepare_refined_bound: Option<Vec<String>>,
    /// The `prepare` `__iter__`'s declared compile-time parameter list and
    /// the arguments the loop's call solves over it, the receiver's
    /// clause (`ref[o] self`) binding its origin binders from the source's
    /// place, as an ordinary `source.__iter__()` call's
    /// [`CheckedCallContract::param_decls`] and
    /// [`CheckedCallContract::instantiated_args`]; empty when it declares
    /// none.
    #[serde(default)]
    pub prepare_param_decls: Vec<mojito_types::types::ParamDecl>,
    #[serde(default)]
    pub prepare_instantiated_args: Vec<mojito_types::types::TyArg>,
    /// The type of the iterator `prepare` produces: its `__iter__`
    /// result, resolved at the loop site (`_ListIter[Int,
    /// origin_of(xs)]`, or `C.IteratorType[origin_of(self)]` over a generic
    /// `C: Iterable`).
    pub iterator_ty: Ty,
    pub next: Box<CheckedIteratorCall>,
    pub exhaustion: Ty,
}

impl IterationProtocol {
    /// The `prepare` `__iter__` call as an ordinary method call's contract:
    /// the source received `var` when the loop owns it, no arguments, and
    /// the iterator as its result. Upstream's `emitForStmt` emits
    /// `__iter__` as a member call, so a later phase builds it by the one
    /// method-call rule.
    pub fn prepare_contract(&self) -> CheckedCallContract {
        CheckedCallContract {
            target: self.prepare.clone(),
            raises: self.prepare_raises.clone(),
            result_ty: self.iterator_ty.clone(),
            result_adapter: None,
            receiver_requires_place: false,
            receiver_elided: false,
            receiver_convention: (self.mode == IterationMode::Owned)
                .then_some(mojito_ast::ast::ArgConvention::Var),
            arguments: Vec::new(),
            captures: Vec::new(),
            reference_result: None,
            parameter_arguments: Vec::new(),
            param_decls: self.prepare_param_decls.clone(),
            instantiated_args: self.prepare_instantiated_args.clone(),
            boundary: CheckedCallBoundary::default(),
            refined_bound: self.prepare_refined_bound.clone(),
        }
    }
}

/// A checked mutation of an origin that owns interior storage.
///
/// `except` names the reference through which the mutation occurs, when there
/// is one: writing through `element` keeps that reference's generation valid
/// while still invalidating interiors nested below the element.
/// `include_base_generation` distinguishes defining a fresh named
/// owned-interior generation (which replaces that exact generation) from an
/// ordinary write through its storage.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InteriorInvalidation {
    pub base: mojito_types::origin::OriginPlace,
    pub except: Option<mojito_types::origin::OwnerId>,
    pub include_base_generation: bool,
}

/// A `comptime for` by upstream's iterator protocol, recorded on its
/// iterable.
///
/// The check spelled the iterable as its `__iter__()` call and named the
/// function the emitter lifts for it: `initial` is that function applied to
/// the binders the iterable reads, typed as the iterator, upstream's
/// `kgen.param.for` initial operand. `binder` is the iterator each step binds.
/// `has_next` and `next_iter` are the `paramfor_has_next`/`paramfor_next_iter`
/// applications over the binder, which the elaborator runs to step it; the
/// loop variable is an alias of `next_value`, the `paramfor_next_value`
/// application over it. The body is checked once with the binder symbolic;
/// `native::mono` unrolls it under each instance's bindings.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ComptimeIteration {
    pub binder: mojito_types::param_expr::ParamRef,
    pub initial: mojito_types::param_expr::ParamExpr,
    pub has_next: mojito_types::param_expr::ParamExpr,
    pub next_iter: mojito_types::param_expr::ParamExpr,
    pub next_value: mojito_types::param_expr::ParamExpr,
}

impl ComptimeIteration {
    /// The loop's index as a binder of its body's scope: a value binder of
    /// the iterator's type.
    pub fn index_declaration(&self) -> mojito_types::types::ParamDecl {
        mojito_types::types::ParamDecl::Value {
            id: self.binder.id.clone(),
            name: self.binder.name.to_string(),
            ty: self
                .initial
                .meta()
                .as_value()
                .cloned()
                .unwrap_or_else(Ty::int),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }
    }
}

/// What a `comptime for` iterates, as upstream's `kgen.param.for` steps an
/// iterator.
///
/// From `initial`, the iterable's `__iter__()`, while `has_next` over the
/// binder holds, the binder takes `next_iter` over it. The binder is the
/// iterator, and `next_value` over it the element each copy's variable
/// aliases.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ComptimeSequence {
    pub initial: mojito_types::param_expr::ParamExpr,
    pub has_next: mojito_types::param_expr::ParamExpr,
    pub next_iter: mojito_types::param_expr::ParamExpr,
    pub next_value: mojito_types::param_expr::ParamExpr,
}

impl ComptimeSequence {
    /// The meta-type of the loop's binder: the iterator.
    pub fn binder_meta(&self) -> mojito_types::param_expr::MetaTy {
        self.initial.meta().clone()
    }

    /// Every parameter expression the sequence holds.
    pub fn expressions(&self) -> Vec<&mojito_types::param_expr::ParamExpr> {
        vec![
            &self.initial,
            &self.has_next,
            &self.next_iter,
            &self.next_value,
        ]
    }
}

impl std::fmt::Display for ComptimeSequence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            initial,
            has_next,
            next_iter,
            next_value,
        } = self;
        write!(f, "iter({initial}; {has_next}; {next_iter}; {next_value})")
    }
}

/// What one link of a chained comparison dispatched.
///
/// It is what a lone operator records: the selected dunder's lowered symbol
/// (`None` for a built-in comparison), and, for a struct's dunder, that
/// method call's contract (`None` for a bound's requirement) and the
/// compile-time arguments a generic dunder's call solved. A middle
/// operand, evaluated once and unconverted, is adapted per link: its
/// `left_adjustments` where the link reads it as its left operand, its
/// `right_adjustments` where the link binds it as its argument. The
/// interior references the link's own call invalidates, through a `mut`
/// receiver or argument, are its `interior_invalidations`, which the link
/// carries as upstream's call carries its own effects. A `reflected` link
/// is answered by its right operand's mirrored comparison
/// (`0 < v` is `v.__gt__(0)`, [`InfixOp::reflected_comparison_dunder`]):
/// its call's receiver is the right operand and its argument the left. A
/// `read` receiver of a register-passable type is passed by value
/// (`receiver_by_value`), as each argument's convention in `call` says of
/// it: a middle operand is held for both of its links, so its own node
/// records no read of it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedCompareLink {
    pub target: Option<String>,
    pub call: Option<Box<CheckedCallContract>>,
    pub instantiated_args: Vec<mojito_types::types::TyArg>,
    pub reflected: bool,
    pub receiver_by_value: bool,
    pub left_adjustments: Vec<CheckedCallValueAdjustment>,
    pub right_adjustments: Vec<CheckedCallValueAdjustment>,
    pub interior_invalidations: Vec<InteriorInvalidation>,
}

/// The `__bool__` call a truthiness test makes of its operand.
///
/// It is the method call upstream's IR generation emits for `if x:`,
/// `not x`, and an `and`/`or` left operand, `x.__bool__()`, which has no
/// node of its own: the selected method's contract, the compile-time
/// arguments a generic `__bool__`'s call solved, and the conversion its
/// raised error takes to the error type the context propagates.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedTruthinessCall {
    pub call: Box<CheckedCallContract>,
    pub instantiated_args: Vec<mojito_types::types::TyArg>,
    pub raise_conversion: Option<Box<ConversionMaterialization>>,
}

/// An implicit operation the check applies to an operand's value.
///
/// Upstream's emitter emits each as an op on the operand's value when it
/// decides it; the seal makes each one a node of its own
/// ([`CheckedOp::Implicit`]) naming the operand's node, innermost first.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ImplicitOp {
    /// A reference to the operand's place, lent with `mutable`'s
    /// capability, where its context takes a reference rather than a value
    /// (a `ref` binding or result, a `mut`/`ref` argument, an auto-borrowed
    /// handle), as upstream's `emitBValue` emits the borrowed value of an
    /// lvalue. The value keeps its operand's type and place.
    Borrow { mutable: bool },
    /// An independent copy of the operand's place, run through its
    /// `__copyinit__`, where an owning context (a binding, an assignment, a
    /// return, a consuming argument or receiver) takes a value the check
    /// proved `Copyable`, as upstream's `emitCopyOfValue` copies an lvalue
    /// into an owned rvalue. The value keeps its operand's type and place.
    Copy,
    /// A compile-time initializer's projected result (a subscript's
    /// reference result, or a field of a temporary or a compile-time
    /// binding) loaded with no copy or move initializer, as upstream's
    /// `load_from_mem` reads it: the initializer's temporaries end without
    /// their destructors. The value keeps its operand's type and place.
    LoadNoCopy,
    /// An `@implicit` constructor's conversion of the operand's value to
    /// the constructed type, as upstream's `emitImplicitConversionToType`
    /// emits the constructor's call on it.
    Construct(Box<ImplicitConstruct>),
    /// A function's compile-time reference (`dbl`, `twice[4]`) binding a
    /// `def(...)` bound, inflated to `ty`: the struct its signature names,
    /// applied to the callee, as upstream binds `F` in `apply(dbl)` to
    /// `inflated$<signature>` with `#__CALL__#=dbl`
    /// (`getInflatedClosureTarget`). The value has no field: the emitter
    /// lowers it as an empty struct of `ty`, and declares the struct from
    /// `signature`, the callee's function type.
    Inflate { ty: Ty, signature: Ty },
    /// An `Indexer` normalized through the exact checked
    /// `__mlir_index__() -> Int` method `method` before a concrete indexing
    /// operation, as upstream's `emitIndex` calls `__index__`: the operand
    /// is evaluated once, and its `Int` index is the value.
    IndexOf { method: String },
    /// An exact, compile-time-only numeric literal materialized into its
    /// runtime scalar type `target`. Literal arithmetic is unbounded; the
    /// scalar has fixed-width semantics.
    Materialize { target: Ty },
    /// A temporary (non-place) value a borrow needs a place of, held in the
    /// hidden slot of the anonymous owner `owner` for as long as its
    /// borrower lives, as upstream's temporary lifetime extension holds an
    /// rvalue in a stack slot. `mutable` is the capability the slot is lent
    /// with. The value keeps its operand's type.
    MaterializeTemporary(MaterializedTemporary),
    /// `rebind[dest](x)` over an operand of type `operand`, which only a
    /// generator holds, as upstream's `emitRebindOpIfNeeded`: the emitter
    /// reads the operand as a value at `dest` through a value rebind, or
    /// retypes its place to `dest`, and the elaborator asserts the two types
    /// equal per instance.
    Rebind { operand: Ty, dest: Ty },
    /// A truthiness test (`if`/`while`/ternary/comprehension filter/case
    /// guard condition, `not`'s operand, an `and`/`or` left operand) of a
    /// value that is not a `Bool`, through `x.__bool__()`, the call it
    /// carries, as upstream's `emitScalarBool` emits it. A numeric
    /// scalar's or literal's test carries none: it is that
    /// `@always_inline("builtin")` method's folded `scalar.cast`.
    Truthy(Option<Box<CheckedTruthinessCall>>),
    /// A call's `read` argument (a `read` receiver, and the receiver of a
    /// truthiness test's `__bool__`, included) in the value category its
    /// convention emits it as, upstream's `emitBValue`. `in_place` when
    /// the call reads the argument's place where it lies, with no copy,
    /// since no exclusive access to it overlaps within the call.
    /// `by_address` unless the check proved its type register-passable,
    /// which upstream loads into a register and passes by value; a
    /// memory-only argument is passed by address, its place or its
    /// temporary's storage. The value keeps its operand's type and place.
    Read { in_place: bool, by_address: bool },
    /// A call's `mut` or `ref` argument, kept at its caller place through
    /// the call, as upstream's `emitLValue` emits the place's reference
    /// for the convention. The value keeps its operand's type and place.
    Retain,
    /// The referent of the reference a call returns by its `ref` result
    /// convention, `reference`, as upstream's call hands back the
    /// `!lit.ref` its expression reads through. The value keeps its
    /// operand's type (the referent's) and place: the referent where it
    /// lies, which a reference-valued consumer (a `ref` binding, a
    /// `mut`/`ref` argument, a receiver, a projection) takes as the handle,
    /// and a value consumer loads, as upstream's emitter takes an lvalue's
    /// reference or loads it by the category its consumer requests.
    ReadReference {
        reference: mojito_types::origin::RefTy,
    },
    /// A call's `deinit` receiver, which the call consumes, as upstream's
    /// call emission takes it owned: `by_address` for a memory-only type,
    /// a `!lit.ref` with the `DeinitMem` convention whose storage the call
    /// consumes, else an owned value taken out of its storage. The value
    /// keeps its operand's type and place.
    Consume { by_address: bool },
    /// Upstream's `kgen.param.assert` of a builtin the operand applies,
    /// judged per reached instance, ahead of the operand's own op: the
    /// `comptime assert` of a builtin `SIMD` dunder or constructor's body
    /// as the pin folds it inline at the call (the implicit `Bool` to
    /// `SIMD[DType.bool, n]` conversion's one-lane assertion), or a `pop`
    /// op's verifier over a dtype still a parameter. `value` is the
    /// assertion's `Bool` parameter value, its `i1` attribute, and
    /// `message` the string it fails with. A compile-time position folds
    /// the application and drops it, so the check records none there. The
    /// value is its operand's, where it lies.
    ParamAssert {
        value: mojito_types::param_expr::ParamExpr,
        message: String,
    },
}

impl ImplicitOp {
    /// The type of the value the operation leaves: `None` when it is its
    /// operand's.
    pub fn result_ty(&self) -> Option<Ty> {
        match self {
            Self::Construct(conversion) => Some(conversion.ty.clone()),
            Self::Inflate { ty, .. } | Self::Materialize { target: ty } => Some(ty.clone()),
            Self::IndexOf { .. } => Some(Ty::int()),
            Self::Rebind { dest, .. } => Some(dest.clone()),
            Self::Truthy(_) => Some(Ty::bool()),
            Self::Borrow { .. }
            | Self::Copy
            | Self::LoadNoCopy
            | Self::MaterializeTemporary(_)
            | Self::Read { .. }
            | Self::Retain
            | Self::Consume { .. }
            | Self::ReadReference { .. }
            | Self::ParamAssert { .. } => None,
        }
    }

    /// Whether the operation denotes its operand's value where it lies, so the
    /// node keeps its operand's category and place: a borrow, a copy, an
    /// uncopied load, a temporary's slot, how a call passes an argument, a
    /// reference result's referent, or an assertion ahead of the operand. The
    /// emitter lowers each where its consumer takes the operand, and an
    /// assertion where the operand's own op is lowered.
    pub const fn is_use(&self) -> bool {
        matches!(
            self,
            Self::Borrow { .. }
                | Self::Copy
                | Self::LoadNoCopy
                | Self::MaterializeTemporary(_)
                | Self::Read { .. }
                | Self::Retain
                | Self::Consume { .. }
                | Self::ReadReference { .. }
                | Self::ParamAssert { .. }
        )
    }

    /// Whether the operation is its consumer's use of the operand's
    /// value, which applies to whatever produces that value: a borrow, a
    /// temporary's slot, or how a call passes an argument. A lifted
    /// expression's parameter constant sits under these, as upstream's
    /// consumer borrows or passes the rvalue `kgen.param.constant`
    /// produces. The other uses ([`Self::is_use`]) are how the value
    /// itself is produced: a reference result's referent and an assertion
    /// belong to the operand's own op, and a copy or an uncopied
    /// compile-time load is how an expression designating a place yields
    /// the owned value its lifted function returns.
    pub const fn is_consumer_use(&self) -> bool {
        matches!(
            self,
            Self::Borrow { .. }
                | Self::MaterializeTemporary(_)
                | Self::Read { .. }
                | Self::Retain
                | Self::Consume { .. }
        )
    }
}

/// The hidden slot a temporary is held in ([`ImplicitOp::MaterializeTemporary`]):
/// the anonymous owner the check minted for it, and the capability its
/// borrowers need.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MaterializedTemporary {
    pub owner: mojito_types::origin::OwnerId,
    /// Whether the slot is lent mutably. Materializing does not change what
    /// a loan permits: a read receiver (`String("a").codepoints()`) lends
    /// the slot immutably, so a second view of the same temporary coexists
    /// with the first as it would over a named local.
    pub mutable: bool,
}

/// An `@implicit` constructor conversion ([`ImplicitOp::Construct`]).
///
/// Upstream's `emitImplicitConversionToType` calls the target's selected
/// `@implicit` constructor on the source: its symbol, the constructed type
/// `ty`, the struct and own arguments the constructor takes, the error it
/// raises, and how it takes its source. A numeric-literal source is first
/// materialized at the constructor's parameter `source_literal`
/// (`#pop.int_literal_convert`), and a `@__nonmaterializable` source at
/// its `materialization` target.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ImplicitConstruct {
    pub constructor: SymbolRef,
    pub ty: Ty,
    pub instantiated_args: Vec<mojito_types::types::TyArg>,
    pub raises: Option<Ty>,
    pub source_literal: Option<Ty>,
    pub materialization: Option<ConversionMaterialization>,
    pub source: ConversionSource,
    /// Whether the constructor returns the converted value through memory,
    /// as [`ResultConvention::Slot`] answers for a call: its
    /// type is memory-only or its constructor raises.
    pub indirect_result: bool,
}

impl ImplicitConstruct {
    /// The conversion through `constructor` to the struct it constructs,
    /// named by the constructor's symbol, taking its source as an owned
    /// value: a run-time materialization's conversion
    /// (`Checker::materialize_at`), which records no type of its own.
    pub fn named(constructor: &str) -> Self {
        let constructed = constructor.split(".__init__").next().unwrap_or(constructor);
        Self {
            constructor: SymbolRef::new(constructor),
            ty: mojito_types::types::TyKind::Struct(SymbolRef::new(constructed), Vec::new()).into(),
            instantiated_args: Vec::new(),
            raises: None,
            source_literal: None,
            materialization: None,
            source: ConversionSource::Owned,
            indirect_result: false,
        }
    }
}

/// How an `@implicit` constructor takes its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ConversionSource {
    /// Consumed, or read as a register-passable value.
    Owned,
    /// Bound to a `read` parameter neither consuming it nor borrowing it
    /// through a `ref [origin]` parameter, its type memory-only, so
    /// upstream passes the source's address: a place source is read where
    /// it lies and a memory-only temporary in its call-result slot, which
    /// the caller destroys once the constructor returns.
    Read,
    /// Bound to a `ref [origin]` parameter (a view construction): the
    /// result borrows the source expression's place, refining the
    /// temporary's origin to its source, as an explicit construction's
    /// borrowed argument does ([`CheckedCallee::borrowed_arguments`]).
    Borrow { mutable: bool },
}

/// The field a `reflect[T].field_ref[idx](s)` reference selects.
///
/// It is named once its subject and index are closed, or still the index
/// while either is a parameter, which the elaborator closes per instance
/// ([`CheckedOp::FieldRef`]).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ReflectedFieldStep {
    Named(String),
    At(mojito_types::param_expr::ParamExpr),
}

/// The op the check decided an occurrence is, without its operands.
///
/// The seal installs it as the node's op in place of the op its syntax
/// gave it, over the syntax op's operands, as upstream's emitter emits the
/// op it resolved the occurrence to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DecidedOp {
    /// A builtin MLIR op ([`CheckedOp::Mlir`]) over the call's arguments,
    /// or over a member read's object.
    Mlir(MlirOpKind),
    /// An address or storage builtin ([`CheckedOp::Address`]) over the
    /// call's arguments, a method's receiver first.
    Address(AddressOp),
    /// A variant storage op ([`CheckedOp::Variant`]) over the operands
    /// [`VariantOp::operands`] takes from its syntax op.
    Variant(VariantOp),
    /// An operator answered by its right operand's reflected dunder
    /// ([`CheckedOp::Reflected`]) over the operator's two operands.
    Reflected(InfixOp),
    /// A compile-time value read as a run-time value
    /// ([`CheckedOp::ParamConstant`]), over no value operand of its syntax
    /// op: the seal installs it with the lifted applications under the
    /// syntax it replaces ([`Self::operands`] answers none, and the seal
    /// never consults it for this op).
    ParamConstant {
        value: mojito_types::param_expr::ParamExpr,
        /// The type a literal value (`comptime K = 3`) converts to where it
        /// is used (`SIMD[dt, w](1) * K`): upstream's implicit literal
        /// conversion applies at the use, and the alias stays the literal.
        literal_target: Option<Ty>,
    },
}

impl DecidedOp {
    /// The op over `operands`, the syntax op's operands it takes
    /// ([`Self::operands`]), returning its fresh value by the syntax op's
    /// `result` convention.
    pub fn install(
        &self,
        operands: Vec<CheckedNodeId>,
        result: Option<ResultConvention>,
    ) -> CheckedOp {
        match self {
            Self::Mlir(op) => CheckedOp::Mlir {
                op: op.clone(),
                operands,
                result,
            },
            Self::Address(op) => CheckedOp::Address {
                op: op.clone(),
                operands,
                result,
            },
            Self::Variant(op) => CheckedOp::Variant {
                op: op.clone(),
                operands,
                result: result.filter(|_| !matches!(op, VariantOp::Project { .. })),
            },
            Self::Reflected(op) => {
                let [left, right] = operands.as_slice() else {
                    unreachable!("a reflected operator is installed over an operator's operands")
                };
                CheckedOp::Reflected(
                    *op,
                    *left,
                    *right,
                    result.unwrap_or(ResultConvention::Direct),
                    None,
                )
            }
            Self::ParamConstant {
                value,
                literal_target,
            } => CheckedOp::ParamConstant {
                value: value.clone(),
                literal_target: literal_target.clone(),
                applications: operands,
                lifted: None,
            },
        }
    }

    /// The operands of syntax op `syntax` the decided op takes: a call's
    /// arguments, a member read's object, and a method call's arguments,
    /// after its receiver for a storage builtin, whose receiver is the
    /// storage it works on. A variant op takes its own
    /// ([`VariantOp::operands`]); `member_object` is the object of the
    /// member read an invocation's callee is. `None` for a syntax op no
    /// decided op replaces.
    pub fn operands(
        &self,
        syntax: &CheckedOp,
        member_object: impl Fn(CheckedNodeId) -> Option<CheckedNodeId>,
    ) -> Option<Vec<CheckedNodeId>> {
        match self {
            Self::Variant(op) => return op.operands(syntax, member_object),
            Self::ParamConstant { .. } => return Some(Vec::new()),
            _ => {}
        }
        match syntax {
            CheckedOp::MethodCall { object, args, .. } if matches!(self, Self::Address(_)) => Some(
                std::iter::once(*object)
                    .chain(args.iter().copied())
                    .collect(),
            ),
            CheckedOp::Call { args, .. }
            | CheckedOp::Invoke { args, .. }
            | CheckedOp::MethodCall { args, .. } => Some(args.clone()),
            CheckedOp::Member { object, .. } => Some(vec![*object]),
            CheckedOp::Infix(_, left, right, ..) if matches!(self, Self::Reflected(_)) => {
                Some(vec![*left, *right])
            }
            _ => None,
        }
    }
}

/// An address or storage builtin.
///
/// Upstream's parser emits `__get_mvalue_as_litref`,
/// `__get_litref_as_mvalue`, and the `__get_address_as_*` builtins as
/// builtin nodes. An address builtin's operand is the place, `!lit.ref`,
/// or `!kgen.pointer` it is spelled over.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AddressOp {
    /// `__get_mvalue_as_litref(place)`: the `!lit.ref` of the place, under the
    /// origin the check inferred for it, `mutable` when the place's owner is.
    /// The emitter lowers it as a `ref.make` of the place, erasing the origin
    /// the checked type keeps.
    MvalueAsLitRef { mutable: bool },
    /// `__get_litref_as_mvalue(r)`: the place the `!lit.ref` `r` refers
    /// to, which is the reference `r` already is. The node's
    /// [`ImplicitOp::ReadReference`] is built from `r`'s type; lowering
    /// retypes `r`'s register to that `ref` handle.
    LitRefAsMvalue,
    /// `__get_address_as_owned_value(k)`: move the pointee out of the
    /// `!kgen.pointer` `k`, leaving it uninitialized, and transfer it as a
    /// `var` holding it would be.
    OwnedValue { element: Ty },
    /// `_ = __get_address_as_owned_value(k)`: the owned value a discard
    /// ends is destroyed where it lies, with no move out of the address,
    /// leaving the pointee uninitialized.
    DestroyOwnedValue { element: Ty },
    /// `__get_address_as_uninit_lvalue(k)`, the place of an assignment:
    /// the assigned value initializes the pointee of the `!kgen.pointer`
    /// `k`, destroying nothing first.
    UninitLvalue { element: Ty },
}

/// A variant storage op, as upstream's `!kgen.variant` storage is worked
/// by `kgen.variant.*` ops rather than by method calls.
///
/// The storage is the compiler-private `__VariantStorage[*Ts]` the bundled
/// `Variant` holds, or the `__EnumStorage[*Ts]` an `enum` or `union`
/// holds. `alternatives` are the storage's alternatives; an index selects
/// one, or is a parameter expression each instance closes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum VariantOp {
    /// `__VariantStorage[*Ts](value^)` or `__EnumStorage[*Ts](payload,
    /// index=i)`: storage holding the moved payload as alternative
    /// `index`. Its operand is the payload.
    Make {
        alternatives: Vec<Ty>,
        index: mojito_types::types::VariantIndex,
    },
    /// `__VariantStorage[*Ts](init_with=factory)`: placement construction.
    /// The zero-parameter factory's result, of type `payload`, becomes the
    /// payload of alternative `index` (no `Movable` requirement). Its
    /// operand is the factory.
    MakeInitWith {
        alternatives: Vec<Ty>,
        index: mojito_types::types::VariantIndex,
        payload: Ty,
    },
    /// `storage.get_discriminant()`: the index of the active alternative.
    Tag { alternatives: Vec<Ty> },
    /// `storage.isa[T]()`: whether alternative `index` is active.
    Is {
        alternatives: Vec<Ty>,
        index: mojito_types::types::VariantIndex,
    },
    /// `storage[T]`, or an enum storage's `storage[id]`: the place of
    /// alternative `index`'s payload inside the storage, the storage's
    /// `value` interior region where the check recorded one.
    Project {
        alternatives: Vec<Ty>,
        index: mojito_types::types::VariantIndex,
        interior: Option<mojito_types::origin::OriginPlace>,
    },
    /// `storage.unsafe_get[T]()`: the payload of alternative `index`, read
    /// where it lies; as a place, the payload's place.
    Get {
        alternatives: Vec<Ty>,
        index: mojito_types::types::VariantIndex,
    },
    /// `storage^.unwrap[T]()`: consume the storage and move out alternative
    /// `index`'s payload, whatever the active tag, as upstream's
    /// `_VariantStorage.unwrap` takes the pointee. `Variant.unwrap` tests
    /// the tag first.
    Take {
        alternatives: Vec<Ty>,
        index: mojito_types::types::VariantIndex,
    },
}

impl VariantOp {
    /// The operands of syntax op `syntax` the op takes: a construction's
    /// payload, or its `init_with=` factory; otherwise the storage, the
    /// object of the method call's receiver or of the subscript, then the
    /// call's arguments. `member_object` is the object
    /// of the member read an invocation's callee is. `None` for a syntax op
    /// no variant op replaces.
    pub fn operands(
        &self,
        syntax: &CheckedOp,
        member_object: impl Fn(CheckedNodeId) -> Option<CheckedNodeId>,
    ) -> Option<Vec<CheckedNodeId>> {
        match (self, syntax) {
            (Self::Make { .. }, CheckedOp::Call { args, .. }) => Some(args.clone()),
            (Self::MakeInitWith { .. }, CheckedOp::Call { kwargs, .. }) => {
                Some(kwargs.iter().map(|kwarg| kwarg.value).collect())
            }
            (Self::Make { .. } | Self::MakeInitWith { .. }, _) => None,
            (Self::Project { .. }, CheckedOp::Index { object, .. }) => Some(vec![*object]),
            (_, CheckedOp::MethodCall { object, args, .. }) => Some(
                std::iter::once(*object)
                    .chain(args.iter().copied())
                    .collect(),
            ),
            (_, CheckedOp::Invoke { callee, args, .. }) => Some(
                std::iter::once(member_object(*callee)?)
                    .chain(args.iter().copied())
                    .collect(),
            ),
            _ => None,
        }
    }

    /// The compile-time attributes the op's spelling names: a
    /// construction's storage type arguments (`__VariantStorage[*Ts]`), and
    /// each alternative an operation selects (`isa[T]`, `storage[T]`), a
    /// symbolic one as the parameter expression each instance closes.
    pub fn attributes(&self) -> (Vec<&Ty>, Vec<&mojito_types::param_expr::ParamExpr>) {
        let alternatives = self.alternatives();
        let selected: Vec<&mojito_types::types::VariantIndex> = match self {
            Self::Make { alternatives, .. } | Self::MakeInitWith { alternatives, .. } => {
                return (alternatives.iter().collect(), Vec::new());
            }
            Self::Tag { .. } => Vec::new(),
            Self::Is { index, .. }
            | Self::Project { index, .. }
            | Self::Get { index, .. }
            | Self::Take { index, .. } => vec![index],
        };
        let mut types = Vec::new();
        let mut exprs = Vec::new();
        for index in selected {
            match index {
                mojito_types::types::VariantIndex::Known(known) => {
                    types.extend(alternatives.get(*known));
                }
                mojito_types::types::VariantIndex::Expr(expr) => exprs.push(expr),
            }
        }
        (types, exprs)
    }

    /// The alternatives of the storage the op works on.
    pub fn alternatives(&self) -> &[Ty] {
        match self {
            Self::Make { alternatives, .. }
            | Self::MakeInitWith { alternatives, .. }
            | Self::Tag { alternatives }
            | Self::Is { alternatives, .. }
            | Self::Project { alternatives, .. }
            | Self::Get { alternatives, .. }
            | Self::Take { alternatives, .. } => alternatives,
        }
    }
}

/// A builtin MLIR op with the attributes the check decided for it, as
/// upstream's `__mlir_op.X[attributes](operands)` emits op `X`.
///
/// An attribute is a closed value or a template's parameter expression,
/// which the elaborator closes per instance.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MlirOpKind {
    /// A `pop` or `index` op over `!kgen.simd` storage or `index` values
    /// (``__mlir_op.`pop.add`(a, b)``). The emitter lowers it to the op
    /// [`mojito_types::mlir::MlirOp::lowering`] names. `fastmath` is its
    /// `fastmathFlags` attribute, which only
    /// [`mojito_types::mlir::MlirOp::takes_fastmath_flags`] ops carry.
    Pop {
        op: mojito_types::mlir::MlirOp,
        fastmath: Option<mojito_types::param_expr::ParamExpr>,
    },
    /// An op over a `!kgen.pointer` or a `!lit.ref`
    /// (``__mlir_op.`lit.ref.to_pointer`(r)``,
    /// ``__mlir_op.`pop.load`[…](p)``), as upstream's `Pointer` bodies spell
    /// them. The emitter lowers the conversions to a `lit.ref_to_pointer` or a
    /// `mojito.pointer_convert`, the bitcast to `pop.pointer_bitcast`, the
    /// offset to `pop.offset`, the address to `pop.pointer_to_index`, and the
    /// load and store to a `lit.ref_load` and a `lit.ref_store` through the
    /// address.
    Pointer(mojito_types::mlir::PointerOp),
    /// An atomic op (``__mlir_op.`pop.atomic.rmw`[…](p, v)``, or a `pop.load`
    /// or `pop.store` carrying an `ordering`), as `std.atomic` spells them.
    /// `ordering` is the op's `ordering` (a cmpxchg's `success_ordering`),
    /// `failure_ordering` a cmpxchg's, and `syncscope` the `!kgen.string`
    /// scope. The emitter emits it as its `pop` atomic op through the address.
    Atomic {
        op: mojito_types::mlir::AtomicOp,
        ordering: mojito_types::param_expr::ParamExpr,
        failure_ordering: Option<mojito_types::param_expr::ParamExpr>,
        syncscope: Option<mojito_types::param_expr::ParamExpr>,
    },
    /// ``__mlir_op.`pop.call_llvm_intrinsic`[intrin=…, _type=…,
    /// hasSideEffects=…](operands)``: a call of the LLVM intrinsic `intrinsic`
    /// names (a `!kgen.string`), with the `Bool` side-effect flag. `spread` is
    /// the position of an operand that is a heterogeneous collector
    /// (upstream's loaded `!kgen.pack`), whose elements the instance passes in
    /// its place. The emitter emits it as `pop.call_llvm_intrinsic`.
    LlvmIntrinsic {
        intrinsic: mojito_types::param_expr::ParamExpr,
        has_side_effect: mojito_types::param_expr::ParamExpr,
        spread: Option<usize>,
    },
    /// ``__mlir_op.`kgen.struct.extract`[index=i.__mlir_index__()](s)``:
    /// element `index` (the compile-time `Int` the attribute casts) of the
    /// literal struct `s`, upstream's `!kgen.struct`, which Mojito holds as
    /// compiler-private tuple storage. The emitter reads it as that storage's
    /// element. ``__mlir_op.`lit.ref.pack.extract`[index=…](p)`` is one too:
    /// element reference `index` of the reference pack `p`, upstream's
    /// `!lit.ref.pack`, read the same way.
    StructExtract {
        index: mojito_types::param_expr::ParamExpr,
    },
    /// ``__mlir_op.`kgen.struct.load_indirect`(p)``: the literal struct of the
    /// values the `!kgen.struct` of `!kgen.pointer`s `p` addresses, as the
    /// bundled `VariadicPack` loads its elements. The emitter emits it as
    /// `kgen.struct_load_indirect`.
    StructLoadIndirect,
    /// ``__mlir_op.`kgen.rebind`[_type=T](v)``: `v` read at `T`, the body of
    /// upstream's by-value `rebind`. The emitter emits it as `kgen.rebind`,
    /// whose two types each instance asserts equal.
    Rebind,
    /// ``__mlir_op.`kgen.source_loc`[inlineCount=n.__mlir_index__(),
    /// _type=…]()``: the `(line, column, file)` of the call site
    /// `inline_count` (the compile-time `Int` the attribute casts) inlined
    /// frames out from the op. The emitter emits it as `kgen.source_loc`.
    SourceLoc {
        inline_count: mojito_types::param_expr::ParamExpr,
    },
    /// ``__mlir_op.`pop.simd.shuffle`[mask=…, _type=…](a, b)``: the lanes of
    /// `a` followed by those of `b`, gathered by the `mask` attribute's
    /// indices into the `_type` vector. The emitter emits it as a two-operand
    /// `pop.simd_shuffle`.
    SimdShuffle { mask: mojito_types::types::LaneMask },
    /// ``__mlir_op.`pop.array.repeat`[_type=…](v)``: the `_type` `!pop.array`
    /// holding `v` in every element. The emitter emits it as
    /// `pop.array_repeat`.
    ArrayRepeat,
    /// ``__mlir_op.`pop.array.get`[_type=…, index=i.__mlir_index__()](a)``:
    /// element `index` (an `index`-valued expression) of the `!pop.array` `a`.
    /// The emitter emits it as `pop.array_get`.
    ArrayGet {
        index: mojito_types::param_expr::ParamExpr,
    },
    /// ``__mlir_op.`pop.array.replace`[_type=…, index=…](v, a)``: the
    /// `!pop.array` `a` with element `index` replaced by `v`. The emitter
    /// emits it as `pop.array_replace`.
    ArrayReplace {
        index: mojito_types::param_expr::ParamExpr,
    },
    /// ``__mlir_op.`pop.array.gep`(p, i)``: the `!kgen.pointer` to element `i`
    /// (a run-time `!kgen.scalar<index>` operand) of the `!pop.array` the
    /// `!kgen.pointer` `p` addresses. The emitter emits it as `pop.array_gep`.
    ArrayGep,
    /// `external_call[callee, return_type, ...](args)`: upstream's
    /// `pop.external_call[func = callee]` over the loaded arguments, which its
    /// `external_call` body emits. `symbol` is the callee, a row of the closed
    /// libc table (`mojito_types::ffi`); the result is the declared return
    /// type. The emitter emits it as `pop.external_call`.
    ExternalCall { symbol: String },
    /// ``__mlir_op.`pop.global_constant`[value=v]()``: the static, read-only
    /// address of the compile-time value `v`, a `!kgen.pointer` to its type,
    /// laid out once per program (upstream's `global_constant` body). The
    /// emitter emits it as `pop.global_constant` over `v`, which an instance
    /// closes.
    GlobalConstant {
        value: mojito_types::param_expr::ParamExpr,
    },
    /// `DType.<name>` read as a runtime value, or the `dtype` of a `SIMD`
    /// type or value (`Int32.dtype`, `v.dtype`): upstream's
    /// `kgen.param.constant` of the lane-dtype parameter, lowered as a
    /// dtype constant when known and as a read of its binder in a
    /// generator. Its operand is the member's object, a value receiver of
    /// which still lowers for its effects.
    DtypeConstant { dtype: SimdDtype },
    /// A parameter of a value's type, or a compile-time member of it, read
    /// through the value: `v.length` on a SIMD value or type (its
    /// `SIMDLength`), or `make().n` on a call result. Upstream emits the
    /// receiver and then the `kgen.param.constant` of the member, so it is
    /// lowered as that parameter value after the receiver. Its operand is
    /// the member's object, a value receiver of which still lowers for its
    /// effects.
    ParamMember {
        value: mojito_types::param_expr::ParamExpr,
    },
    /// ``__mlir_op.`lit.ownership.mark_initialized`(__get_mvalue_as_litref(place))``:
    /// the place is initialized from here, with nothing written, so a
    /// constructor may write its storage through pointers (`Tuple.__init__`).
    /// Its operand is the `__get_mvalue_as_litref` call, whose argument is the
    /// place. The emitter emits it as `lit.ownership_mark_initialized` over
    /// the place.
    MarkInitialized,
    /// ``__mlir_op.`lit.ownership.mark_destroyed`(__get_mvalue_as_litref(place))``:
    /// the place's value ends with nothing destroyed, after its storage was
    /// moved out through pointers (`Tuple.consume_elements`). The emitter
    /// emits it as `lit.ownership_mark_destroyed` over the place.
    MarkDestroyed,
}

impl MlirOpKind {
    /// The parameter expressions among the op's attributes, which a
    /// template's instance closes: what the op reads of its enclosing
    /// declaration's binders.
    pub fn attributes(&self) -> Vec<&mojito_types::param_expr::ParamExpr> {
        match self {
            Self::Pop { fastmath, .. } => fastmath.iter().collect(),
            Self::Atomic {
                ordering,
                failure_ordering,
                syncscope,
                ..
            } => std::iter::once(ordering)
                .chain(failure_ordering)
                .chain(syncscope)
                .collect(),
            Self::LlvmIntrinsic {
                intrinsic,
                has_side_effect,
                ..
            } => vec![intrinsic, has_side_effect],
            Self::StructExtract { index }
            | Self::ArrayGet { index }
            | Self::ArrayReplace { index } => vec![index],
            Self::SourceLoc { inline_count } => vec![inline_count],
            Self::GlobalConstant { value } => vec![value],
            Self::ParamMember { value } => vec![value],
            Self::SimdShuffle {
                mask: mojito_types::types::LaneMask::Attribute(mask),
            } => vec![mask],
            Self::DtypeConstant {
                dtype: SimdDtype::Expr(dtype),
            } => vec![dtype],
            Self::Pointer(_)
            | Self::StructLoadIndirect
            | Self::Rebind
            | Self::ArrayRepeat
            | Self::ArrayGep
            | Self::ExternalCall { .. }
            | Self::SimdShuffle { .. }
            | Self::DtypeConstant { .. }
            | Self::MarkInitialized
            | Self::MarkDestroyed => Vec::new(),
        }
    }
}

/// A conversion through one `@implicit` constructor.
///
/// It is the materialization an implicit conversion applies to its
/// `@__nonmaterializable(T)` source before its converting constructor, or
/// a raised error's conversion to the error type its context propagates
/// ([`CheckedCallee::raise_conversion`]).
///
/// Upstream materializes the value to `T` and then converts the `T`: the
/// target's `@implicit` constructor from the source, the target type, and
/// the struct and own arguments that constructor takes. `reads` is set
/// when the converting constructor reads the materialized value rather
/// than consuming it, so a memory-only one is passed from its storage.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConversionMaterialization {
    pub constructor: String,
    pub ty: Ty,
    pub instantiated_args: Vec<mojito_types::types::TyArg>,
    pub reads: bool,
    /// Whether the constructor that reads the value takes it by address:
    /// it `reads` it, and the value's type is not proven register-passable
    /// or the constructor takes it as an element of a `read` collector,
    /// whose reference upstream's call takes where the value lies.
    #[serde(default)]
    pub by_address: bool,
}

/// How a `^` transfer takes its source, as upstream's `emitTransfer`
/// decides it once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TransferVerdict {
    /// An owned rvalue: the `^` has no effect.
    PassThrough,
    /// A trivial register value, copied: the `^` has no effect, and the
    /// source stays initialized.
    TrivialCopy,
    /// A move out of tracked storage.
    PlaceMove,
    /// The receiver of an explicit destructor call (`x^.finish()`), whose
    /// `deinit self` consumes the source's storage where it lies, as
    /// upstream's call consumes a `DeinitMem` operand's address: the call
    /// takes the source's place, and no move happens before it.
    Destroy,
}

/// What a construction applies: the type it builds and the initializer
/// it builds the type through.
///
/// It is an attribute of the op's callee ([`CheckedCallee::construction`]),
/// as upstream emits a display as its constructor's call
/// (`List(a, b, __list_literal__=None)`) and `T()` over a type parameter as
/// the call of the initializer `T`'s witness provides.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CheckedConstruction {
    /// A comprehension resolved to a nominal constructor and insertion
    /// protocol. The emitter lowers it as ordinary construction plus exact
    /// method calls; it must not reconstruct a native collection from syntax.
    Collection(Box<CollectionConstruction>),
    /// The construction of a type the check left symbolic through the
    /// initializer it selected: `T()`, `Self.T()`, `Ts[i]()`, `FT()` over a
    /// reflected field type, or `T(copy=x)`.
    Initializer(Box<CheckedInitializer>),
}

/// An initializer's witness ([`CheckedConstruction::Initializer`]).
///
/// It names the type a construction builds, the trait declaring the
/// initializer requirement it calls, and that requirement's dispatch
/// symbol, as upstream's sema calls `#kgen.get_witness<T, @Trait,
/// "__init__">`.
///
/// The type is a type parameter, a pack element's dependent selection
/// (`Ts[i]`), or the type a compile-time expression denotes; the trait is
/// the one among its bounds, or the traits they refine, declaring a
/// nullary `__init__` for `T()`, `Defaultable` where only a conformance
/// proves it, and `Copyable` for `T(copy=x)`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedInitializer {
    pub ty: Ty,
    pub trait_name: String,
    pub requirement: SymbolRef,
}

impl CheckedInitializer {
    /// `T(copy=x)`'s witness at `ty`: `Copyable`'s `__init__(out self, *,
    /// copy: Self)` ([`crate::declaration::TraitDeclaration::copy_initializer`]).
    pub fn copy(ty: Ty) -> Self {
        Self {
            ty,
            trait_name: "Copyable".to_string(),
            requirement: SymbolRef::new(
                crate::declaration::TraitDeclaration::copy_initializer()
                    .dispatch
                    .as_str(),
            ),
        }
    }
}

/// A comprehension's construction ([`CheckedConstruction::Collection`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CollectionConstruction {
    pub target: Ty,
    /// The insertion method (`append`, `add`, or `__setitem__`), called
    /// once per element on the empty collection `constructor` builds, as
    /// upstream's `emitComprehension` does.
    pub insert: String,
    /// The exact lowered empty `__init__` overload the comprehension
    /// builds from.
    pub constructor: String,
}

/// One element of a tuple being destructured: how it is read from the
/// tuple, and, when the target nests a tuple at that position, the plan
/// for its own elements.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedTupleUnpackElement {
    pub ty: Ty,
    pub accessor: Option<String>,
    /// The accessor's own compile-time parameters, which the element's
    /// index binds (`Tuple.__getitem_param__[index: Int]`).
    pub param_decls: Vec<mojito_types::types::ParamDecl>,
    /// The accessor's application, one argument per binder of
    /// `param_decls`, as [`CheckedCallContract::instantiated_args`]: the
    /// element's index in the accessor's argument binder.
    #[serde(default)]
    pub instantiated_args: Vec<mojito_types::types::TyArg>,
    /// The owner of the hidden slot an unpacked temporary lives in while
    /// its elements are read through references into it.
    pub temporary: Option<mojito_types::origin::OwnerId>,
    pub reference: Option<mojito_types::origin::RefTy>,
    /// The element's storage carries owner loans (a view or other
    /// origin-bearing value), so its binding inherits the unpacked value's
    /// loans the way an ordinary binding of the whole value does.
    pub carries_loans: bool,
    /// The element is taken out of the owned tuple rather than copied
    /// through its reference, as upstream's `TupleNode::getConsumedElements`
    /// steals each element of an rvalue tuple whose target level binds no
    /// reference: the element's owner becomes its target, a discard
    /// destroys it, and the tuple's own storage is then marked destroyed.
    #[serde(default)]
    pub consumed: bool,
    /// The plan for the element's own elements when the target nests a
    /// tuple there; empty for a leaf target.
    #[serde(default)]
    pub elements: Vec<Self>,
}

/// A destructuring statement's declared leaf: the binding it introduces and
/// that binding's storage type, as an upstream op holds its results'
/// attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredLeaf {
    pub binding: Option<mojito_types::origin::OwnerId>,
    pub binding_ty: Option<Ty>,
}

/// One expression in the typed semantic arena.
///
/// A node holds its own operation, as an upstream op does: its opcode and
/// attributes, with each operand the node of a child expression, never a
/// copy of the child's syntax. Its location is its own occurrence.
///
/// It encodes as an MLIR bytecode op does: an encoding mask naming the
/// attributes it holds, then its operation and location, then those
/// attributes alone (see `encoding`).
#[derive(Debug, Clone)]
pub struct CheckedExpr {
    /// Its index in its tables, which an encoding leaves to its position.
    pub id: CheckedNodeId,
    pub op: CheckedOp,
    pub span: Span,
    pub source: Option<String>,
    pub syntax_id: SyntaxId,
    pub ty: Option<Ty>,
    /// Type physically stored at this place. For a reference-valued field this
    /// is `TyKind::Ref`, while `ty` is the referent produced by an ordinary read.
    pub place_ty: Option<Ty>,
    /// Resolved destination type when this expression initializes an annotated
    /// or inferred binding. Lowering must not re-resolve its source annotation.
    pub binding_ty: Option<Ty>,
    pub category: ValueCategory,
    pub binding: Option<mojito_types::origin::OwnerId>,
    pub effects: EffectFacts,
    /// Stable identities and storage types for generator binders introduced by
    /// a collection comprehension. Entries are in source `for`-clause order.
    /// Keeping these on the checked node prevents the emitter from
    /// accidentally interning a binder by its spelling and aliasing an outer
    /// local.
    pub comprehension_bindings: Vec<CheckedComprehensionBinding>,
    /// The caller-substituted loan transfers of the call this node is.
    pub call_transfers: Vec<CheckedCallTransfer>,
}

impl CheckedExpr {
    /// The occurrence this node was checked at.
    pub fn location(&self) -> SourceSpan {
        SourceSpan::syntax(self.source.clone(), self.span, self.syntax_id)
    }

    /// The instance a static call's spelled receiver names (`Pair[Int]`),
    /// when this node is that receiver: its type, a struct other than
    /// `SIMD` with arguments. Inside a static method of a
    /// value-parameterized struct the receiver may spell that struct's
    /// binders (`W[Self.k]`), which the elaborator substitutes as it does
    /// any binder of the body.
    pub fn static_receiver(&self) -> Option<Ty> {
        self.ty.clone().filter(|ty| {
            ty.kind()
                .as_non_simd_struct()
                .is_some_and(|(_, arguments)| !arguments.is_empty())
        })
    }

    /// The instance a static member read as a value is a member of, when
    /// this node is the read's object (`P[Int].st`, `Int.__add__`'s
    /// `SIMD[DType.int, 1]`): its [`Self::static_receiver`], or its type
    /// when that is a `SIMD`.
    pub fn static_value_receiver(&self) -> Option<Ty> {
        self.static_receiver()
            .or_else(|| self.ty.clone().filter(|ty| ty.kind().is_simd()))
    }
}

/// How an op that produces a fresh value returns it: in registers, or
/// through a slot its caller provides.
///
/// Upstream's signature synthesizes
/// a `ByRefResult` argument for a memory-only result and a raising
/// callee's non-`None` one, and its `hlcf.if` stores a result not proven
/// register-passable into a slot each arm moves its value into.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ResultConvention {
    #[default]
    Direct,
    /// Through a hidden slot at the op, upstream's `__call_result_tmp__`.
    Slot,
}

impl ResultConvention {
    /// [`Self::Slot`] for a result passed in memory, else [`Self::Direct`].
    pub const fn slot_if(in_memory: bool) -> Self {
        if in_memory { Self::Slot } else { Self::Direct }
    }
}

/// The callee a call-shaped op applies, with what the check selected for
/// it.
///
/// It is upstream's `kgen.call @callee<…>`, which carries its callee
/// symbol and parameter application as the op's own attributes.
///
/// A call, an invocation, and a method call carry one; so does each op
/// upstream emits as a call (an operator's dunder, a subscript's
/// accessor, a display's constructor) and a function or method named as a
/// value, which applies its symbol. The seal sets it from the facts the
/// check recorded at the op ([`CheckedOp::callee`]). Every field is what
/// the check decided; an absent one is a decision the check did not make
/// for this callee.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedCallee {
    /// The callable the check resolved the op to.
    pub target: Option<String>,
    /// The complete selected method or subscript contract, authoritative
    /// over `target` when both are present.
    pub contract: Option<Box<CheckedCallContract>>,
    /// Every compile-time argument the call solved, in declaration order
    /// ([`GenericInstantiation::arguments`]), those it inferred from its
    /// arguments' types (`size(Counter[4](1))` binds `n = 4`) included: the
    /// emitter carries them as compile-time data, so the elaborator binds a
    /// parameter no run-time parameter or result spells.
    pub instantiated_args: Option<Vec<mojito_types::types::TyArg>>,
    /// The declared parameters of a parameterized method applied in place
    /// (`receiver.method[parameters](arguments)`, an `Invoke` of a
    /// `Member`): lowering emits an ordinary method call rather than a
    /// bound method value.
    pub param_decls: Option<Vec<mojito_types::types::ParamDecl>>,
    /// The monomorphic contract a generic callable value takes under its
    /// explicit compile-time arguments, with the complete arguments in
    /// declaration order, defaults included: the substitution witness an
    /// indirect call's op keeps.
    pub callable_contract: Option<(Ty, Vec<mojito_types::types::TyArg>)>,
    /// The function whose declared defaults fill the arguments a call through a
    /// function value leaves out, as the value's type names it
    /// ([`FuncTy::defaults`](mojito_types::types::FuncTy::defaults)).
    pub callable_defaults: Option<Box<mojito_types::ct::FuncSymbolRef>>,
    /// The effective conventions the callee binds the call's run-time
    /// arguments by, one per argument, a `*args` collector's elements
    /// included, for a call that records no `contract` (whose
    /// [`CheckedCallContract::arguments`] carry them): a free function's,
    /// a construction's, or a builtin's, as upstream's call emission reads
    /// each argument's convention off the callee's signature.
    pub conventions: Option<Vec<CheckedArgumentConvention>>,
    /// The concrete owner accesses a callable environment performs during the
    /// call, from the selected callable and its non-escaping callable
    /// arguments, for a call that records no `contract`: the emitter
    /// translates their owners to function-local slots, and loan analysis
    /// treats them as the call's effects.
    pub capture_accesses: Option<Vec<mojito_types::origin::CaptureOrigin>>,
    /// The conversion the error this raising call raises takes, in its
    /// error region, to the error type its context propagates, as
    /// upstream's `emitRaise` converts a raised value to its error slot's
    /// type.
    pub raise_conversion: Option<Box<ConversionMaterialization>>,
    /// The arguments a view construction binds to origin-solving `ref`
    /// parameters, each with whether its loan is mutable: the constructed
    /// aggregate borrows each one's place, so the binding's loans keep the
    /// source alive, a keyword argument lending exactly as a positional one
    /// does. Upstream's result type names these origins.
    pub borrowed_arguments: Option<Vec<(CheckedCallArgumentSource, bool)>>,
    /// Present when the call's or subscript's result is itself a borrowed
    /// view (a `Span` sub-slice, a view-returning method), whose binding
    /// inherits its receiver's and lending arguments' loans: the
    /// owned-interior tags the callee's return origin names below its
    /// receiver (`s.rstrip()` names `bytes`), empty when the result's
    /// origin is the receiver itself.
    pub view_result: Option<Vec<String>>,
    /// The method call's result is a value of its receiver's own type (a
    /// `-> Self` method such as `copy()`), so its type names exactly the
    /// origins the receiver's value names: the result carries the loans
    /// the receiver's value holds, and lends no place of the receiver, as
    /// upstream keeps alive only the storage a value's type names.
    pub receiver_value_result: bool,
    /// The call is the construction a display was spelled as: a list
    /// display at a type declaring a `__list_literal__` initializer
    /// (`T(a, b, __list_literal__=None)`), or a brace display or
    /// initializer list (`T(a, b)`, `T(a, kw=b)`). Like any display, it is
    /// built as its consumer's argument conversion, at that call's setup,
    /// where a construction written as a call (`List[Int](a, b,
    /// __list_literal__=None)`) is built where written.
    pub display: bool,
    /// The named owned-interior region of a container the reference the call
    /// returns points into (`xs[i]` into `xs`'s `element`), as the origin of
    /// upstream's `!lit.ref` result. The full stable path is a checker fact;
    /// the emitter does not reconstruct it from indexing syntax.
    pub interior_reference: Option<mojito_types::origin::OriginPlace>,
    /// The type a construction builds and the initializer it builds it
    /// through: a display's or comprehension's constructor, or a
    /// construction of a type the check left symbolic (a type parameter, a
    /// pack element, a reflected field type).
    pub construction: Option<Box<CheckedConstruction>>,
}

impl CheckedCallee {
    /// Whether the check selected nothing for this callee.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The function the callee names: its contract's target, else the
    /// callable the check resolved it to.
    pub fn function(&self) -> Option<&str> {
        self.contract
            .as_deref()
            .map(|contract| contract.target.as_str())
            .or(self.target.as_deref())
    }

    /// Point the callee at `target`, the callable its call selects.
    pub fn retarget(&mut self, target: &str) {
        if let Some(contract) = &mut self.contract {
            contract.target = target.to_string();
        }
        if self.target.is_some() || self.contract.is_none() {
            self.target = Some(target.to_string());
        }
    }
}

/// A checked expression's own operation.
///
/// It is the node's [`ExprKind`], with each child expression replaced by
/// the child's node. A type operand is the check's resolved attribute
/// ([`CheckedParamArg::Attribute`]), never the annotation as written. A
/// lambda names its hidden `def`'s statement node, as upstream's closure
/// names the function it closes over; the node's `binding` is that
/// function's identity.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedOp {
    Int(IntLiteral),
    Float(FloatLiteral),
    Bool(bool),
    Str(String),
    None,
    Uninitialized,
    EmptySubscript,
    /// `__is_run_in_comptime_interpreter`, a run-time `Bool`.
    IsRunInComptimeInterpreter,
    /// A name, and the callee it applies when it names a function or
    /// method as a value.
    Identifier(String, Option<Box<CheckedCallee>>),
    /// A function or generator type in value position, as the check resolved it (`None` where
    /// the check resolved none), with the nodes of the applications the
    /// check lifted out of it, chosen from the emitted candidates
    /// ([`crate::emitted::EmittedExpr::applications`]).
    TypeValue {
        ty: Option<Ty>,
        applications: Vec<CheckedNodeId>,
    },
    /// A compile-time value read as a run-time value, as upstream's
    /// `kgen.param.constant`: `Ts.length`, `len(Ts)`, a module constant, a
    /// value binder, or a field chain of a compile-time binding (`q.a` in `def
    /// f[q: Q]()`, upstream's struct extract on the parameter attribute, never
    /// a read of the whole struct). `value` is its attribute, which the
    /// elaborator folds per instance; `literal_target` is
    /// [`DecidedOp::ParamConstant`]'s. It has no value operand: `applications`
    /// are the outermost lifted applications under the syntax it replaced,
    /// whose thunks `value` applies (the emitter lifts them; it never lowers
    /// them as values), as [`Self::TypeValue`]'s are.
    ///
    /// `lifted` is the expression the check lifted to the function `value`
    /// applies, as upstream's `kgen.param.constant` of a `#pop.apply`: the
    /// seal makes the constant the op over the expression's implicit
    /// operations but its consumer's uses, which apply to the constant's
    /// result ([`ImplicitOp::is_consumer_use`]), and the thunk the emitter
    /// lifts for it returns its value. It is the op's one value operand.
    /// `None` for a read of a compile-time value.
    ParamConstant {
        value: mojito_types::param_expr::ParamExpr,
        literal_target: Option<Ty>,
        applications: Vec<CheckedNodeId>,
        lifted: Option<CheckedNodeId>,
    },
    /// A prefix operator, how its result returns, and the dunder it
    /// calls.
    Prefix(
        PrefixOp,
        CheckedNodeId,
        ResultConvention,
        Option<Box<CheckedCallee>>,
    ),
    /// An infix operator, and how its result returns: a dunder's call
    /// result, or the value an `and`/`or` merges across its arms; and the
    /// dunder it calls.
    Infix(
        InfixOp,
        CheckedNodeId,
        CheckedNodeId,
        ResultConvention,
        Option<Box<CheckedCallee>>,
    ),
    /// `left op right` answered by the right operand's reflected dunder
    /// (`1 + m` is `m.__radd__(1)`), as the check decided it
    /// ([`DecidedOp::Reflected`]): the call on `right` with `left` its
    /// argument, `left` evaluated first, as upstream evaluates both
    /// operands before it resolves the call. Its fields are an
    /// [`Self::Infix`]'s.
    Reflected(
        InfixOp,
        CheckedNodeId,
        CheckedNodeId,
        ResultConvention,
        Option<Box<CheckedCallee>>,
    ),
    /// A call by name. `param_args` holds one entry per declared
    /// compile-time parameter of the callee, in declaration order, as
    /// upstream's op carries one attribute per declared parameter
    /// ([`CheckedParameter`]).
    Call {
        name: String,
        param_args: Vec<CheckedParameter>,
        args: Vec<CheckedNodeId>,
        kwargs: Vec<CheckedKwArg>,
        result: ResultConvention,
        selected: Option<Box<CheckedCallee>>,
    },
    /// A call of a callee expression, its `param_args` as a
    /// [`CheckedOp::Call`]'s.
    Invoke {
        callee: CheckedNodeId,
        param_args: Vec<CheckedParameter>,
        args: Vec<CheckedNodeId>,
        kwargs: Vec<CheckedKwArg>,
        result: ResultConvention,
        selected: Option<Box<CheckedCallee>>,
    },
    /// A member read, and the callee it applies when it names a method as
    /// a value.
    Member {
        object: CheckedNodeId,
        field: String,
        selected: Option<Box<CheckedCallee>>,
    },
    MethodCall {
        object: CheckedNodeId,
        method: String,
        args: Vec<CheckedNodeId>,
        kwargs: Vec<CheckedKwArg>,
        result: ResultConvention,
        selected: Option<Box<CheckedCallee>>,
    },
    /// A subscript. Its key is the run-time index node, or, for a
    /// type-keyed subscript (`v[Int]` on the bundled `Variant`), the
    /// attribute the check bound as its accessor's compile-time argument,
    /// as upstream's `v.__getitem_param__[Int]()` carries it.
    ///
    /// `lvalue` is the accessor pair a nominal subscript used as a place
    /// applies, as upstream's `SubscriptDLValue` carries its accessors.
    Index {
        object: CheckedNodeId,
        index: CheckedParamArg,
        result: ResultConvention,
        selected: Option<Box<CheckedCallee>>,
        lvalue: Option<Box<CheckedSubscriptLValue>>,
    },
    Spread(CheckedNodeId),
    /// A `^` of `value`, as upstream's `emitTransfer`: how it takes its
    /// source, by the check's one verdict. `None` when the check bound it
    /// to a read parameter or receiver, which lends the source's place and
    /// does not move it.
    Transfer {
        value: CheckedNodeId,
        verdict: Option<TransferVerdict>,
    },
    /// A list display, how its constructed result returns, and the
    /// constructor it calls.
    ListLit(
        Vec<CheckedNodeId>,
        ResultConvention,
        Option<Box<CheckedCallee>>,
    ),
    /// A set or dict display, how its constructed result returns, and the
    /// constructor it calls.
    BraceLit(
        Vec<(CheckedNodeId, Option<CheckedNodeId>)>,
        ResultConvention,
        Option<Box<CheckedCallee>>,
    ),
    /// An initializer list with a keyword entry, kept only where the check
    /// spelled no construction for it.
    InitializerList {
        args: Vec<CheckedNodeId>,
        kwargs: Vec<CheckedKwArg>,
        result: ResultConvention,
    },
    /// A comprehension, how its constructed result returns, and the
    /// constructor it builds the empty collection by.
    Comprehension {
        kind: CollectionKind,
        key: Option<CheckedNodeId>,
        value: CheckedNodeId,
        clauses: Vec<CheckedComprehensionClause>,
        result: ResultConvention,
        selected: Option<Box<CheckedCallee>>,
    },
    Lambda {
        def: CheckedStmtId,
    },
    /// A tuple display, how its constructed result returns, and the
    /// constructor it calls.
    TupleLit(
        Vec<CheckedNodeId>,
        ResultConvention,
        Option<Box<CheckedCallee>>,
    ),
    /// A walrus `target := value`, its target an lvalue as an
    /// assignment's is. It `yields_value` when the check proved its type
    /// register-passable: it is the value stored, as upstream's `emitWalrus`
    /// loads one, where a memory type's is its destination.
    Named {
        target: CheckedNodeId,
        value: CheckedNodeId,
        yields_value: bool,
    },
    /// A conditional expression. Its `result` is [`ResultConvention::Direct`]
    /// when the check proved it register-passable, so the arms yield it as
    /// the `if`'s value, as upstream's `mergeCValuesAcrossIfLikeOp` does.
    /// `comptime` is the `Bool` parameter value of a parameter-valued
    /// condition, the `i1` attribute of upstream's `hlcf.comptime.if`, so
    /// the elaborator keeps the live arm alone; `None` for a run-time
    /// `hlcf.if` on `cond`'s value.
    IfExpr {
        cond: CheckedNodeId,
        then_branch: CheckedNodeId,
        else_branch: CheckedNodeId,
        result: ResultConvention,
        comptime: Option<mojito_types::param_expr::ParamExpr>,
    },
    /// A chained comparison `a < b < c`, and the dunder each link calls,
    /// in link order, as the check selected it: each link is its lone
    /// operator's call ([`CheckedCompareLink`]).
    Compare {
        first: CheckedNodeId,
        rest: Vec<(InfixOp, CheckedNodeId)>,
        links: Vec<CheckedCompareLink>,
    },
    /// A slice literal `lower:upper:step`, an operand of its subscript, as
    /// upstream's `SliceLiteralNode`. It is sugar: the check spells it as
    /// the construction of its bound parameter's type `T` it emits,
    /// `T(lower, upper, stride, __slice_literal__=None)`, and the seal hands
    /// that call's node over in its place ([`NodeFacts::spelled_construction`]).
    SliceLiteral {
        lower: Option<CheckedNodeId>,
        upper: Option<CheckedNodeId>,
        step: Option<CheckedNodeId>,
    },
    /// A multi-argument subscript; `lvalue` as [`CheckedOp::Index`]'s.
    MultiIndex {
        object: CheckedNodeId,
        args: Vec<CheckedSubscriptArg>,
        result: ResultConvention,
        selected: Option<Box<CheckedCallee>>,
        lvalue: Option<Box<CheckedSubscriptLValue>>,
    },
    TString {
        parts: Vec<CheckedTStringPart>,
        raw: bool,
    },
    /// `reflect[T].field_ref[idx](s)`: the reference to field `step` of
    /// `base`'s place, `s`, as upstream's `field_ref` body applies
    /// `lit.ref.struct.ger` to the reference to `s`. The check reads it
    /// through ([`ImplicitOp::ReadReference`]), its origin and mutability
    /// `s`'s.
    FieldRef {
        base: CheckedNodeId,
        step: ReflectedFieldStep,
    },
    /// A builtin MLIR op over `operands`, as upstream's `__mlir_op.X(…)`
    /// emits op `X`: the op an `__mlir_op` call, a `pop.array` or
    /// `kgen.struct` builtin, an LLVM intrinsic call, or a SIMD type's
    /// parameter read resolved to ([`DecidedOp::Mlir`]). Its operands are
    /// the call's arguments, or the member read's object. `result` is how
    /// the call returns its fresh value ([`ResultConvention`]); a
    /// parameter read has none.
    Mlir {
        op: MlirOpKind,
        operands: Vec<CheckedNodeId>,
        result: Option<ResultConvention>,
    },
    /// An address or storage builtin over `operands`, as upstream's parser
    /// emits `__get_address_as_owned_value(k)` as a builtin node: the op a
    /// builtin's call, or a storage method's call, resolved to
    /// ([`DecidedOp::Address`]). `result` is how the call returns its
    /// fresh value ([`ResultConvention`]).
    Address {
        op: AddressOp,
        operands: Vec<CheckedNodeId>,
        result: Option<ResultConvention>,
    },
    /// A variant storage op over `operands`, as upstream works its
    /// `!kgen.variant` storage by `kgen.variant.*` ops: the op a storage
    /// construction, a storage method's call, or a storage subscript
    /// resolved to ([`DecidedOp::Variant`]). `result` is how the call
    /// returns its fresh value ([`ResultConvention`]); a projection, a
    /// place, has none.
    Variant {
        op: VariantOp,
        operands: Vec<CheckedNodeId>,
        result: Option<ResultConvention>,
    },
    /// An implicit operation the check applied to `operand`'s value, as
    /// upstream's emitter emits an op on the operand's value. The seal
    /// allocates it after its operand, at its operand's location, typed by
    /// the operation's result ([`ImplicitOp::result_ty`]).
    Implicit {
        op: ImplicitOp,
        operand: CheckedNodeId,
    },
}

impl CheckedOp {
    /// How the op returns the fresh value it produces
    /// ([`ResultConvention`]): `None` for an op that produces none.
    pub const fn result(&self) -> Option<ResultConvention> {
        match self {
            Self::Prefix(_, _, result, _)
            | Self::Infix(_, _, _, result, _)
            | Self::ListLit(_, result, _)
            | Self::BraceLit(_, result, _)
            | Self::TupleLit(_, result, _)
            | Self::Reflected(_, _, _, result, _)
            | Self::Call { result, .. }
            | Self::Invoke { result, .. }
            | Self::MethodCall { result, .. }
            | Self::Index { result, .. }
            | Self::MultiIndex { result, .. }
            | Self::InitializerList { result, .. }
            | Self::Comprehension { result, .. }
            | Self::IfExpr { result, .. } => Some(*result),
            Self::Mlir { result, .. }
            | Self::Address { result, .. }
            | Self::Variant { result, .. } => *result,
            _ => None,
        }
    }

    /// The op returning its fresh value by `convention`; an op that
    /// produces none unchanged.
    #[must_use]
    pub const fn with_result(mut self, convention: ResultConvention) -> Self {
        match &mut self {
            Self::Prefix(_, _, result, _)
            | Self::Infix(_, _, _, result, _)
            | Self::ListLit(_, result, _)
            | Self::BraceLit(_, result, _)
            | Self::TupleLit(_, result, _)
            | Self::Reflected(_, _, _, result, _)
            | Self::Call { result, .. }
            | Self::Invoke { result, .. }
            | Self::MethodCall { result, .. }
            | Self::Index { result, .. }
            | Self::MultiIndex { result, .. }
            | Self::InitializerList { result, .. }
            | Self::Comprehension { result, .. }
            | Self::IfExpr { result, .. }
            | Self::Mlir {
                result: Some(result),
                ..
            }
            | Self::Address {
                result: Some(result),
                ..
            }
            | Self::Variant {
                result: Some(result),
                ..
            } => *result = convention,
            _ => {}
        }
        self
    }

    /// The callee the op applies, as the check selected it
    /// ([`CheckedCallee`]): `None` for an op that applies none.
    pub fn callee(&self) -> Option<&CheckedCallee> {
        match self {
            Self::Identifier(_, selected)
            | Self::Prefix(_, _, _, selected)
            | Self::Infix(_, _, _, _, selected)
            | Self::Reflected(_, _, _, _, selected)
            | Self::ListLit(_, _, selected)
            | Self::BraceLit(_, _, selected)
            | Self::TupleLit(_, _, selected)
            | Self::Comprehension { selected, .. }
            | Self::Call { selected, .. }
            | Self::Invoke { selected, .. }
            | Self::Member { selected, .. }
            | Self::MethodCall { selected, .. }
            | Self::Index { selected, .. }
            | Self::MultiIndex { selected, .. } => selected.as_deref(),
            _ => None,
        }
    }

    /// Whether the op calls a method on a receiver: a method call, or an
    /// invocation of a member the check resolved as a method applied at
    /// explicit compile-time parameters (`recv.m[P](args)`,
    /// [`CheckedCallee::param_decls`]).
    pub fn is_method_call(&self) -> bool {
        match self {
            Self::MethodCall { .. } => true,
            Self::Invoke { selected, .. } => selected
                .as_ref()
                .is_some_and(|callee| callee.param_decls.is_some()),
            _ => false,
        }
    }

    /// The receiver and the arguments of the dunder an operator calls, as
    /// upstream's `emitBinOpCall` and `UnaryOpNode::emitArith` spell the
    /// operator as its method call: `a + b` is `a.__add__(b)`, a reflected
    /// `1 + m` is `m.__radd__(1)`, `x in c` is `c.__contains__(x)`, and
    /// `-v` is `v.__neg__()`. `None` for any other op, and for an operator
    /// the check selected no call for.
    pub fn operator_call(&self) -> Option<(CheckedNodeId, &[CheckedNodeId])> {
        self.selected_call()?;
        match self {
            Self::Prefix(_, operand, ..) => Some((*operand, &[])),
            Self::Infix(InfixOp::In | InfixOp::NotIn, value, container, ..) => {
                Some((*container, std::slice::from_ref(value)))
            }
            Self::Infix(_, left, right, ..) => Some((*left, std::slice::from_ref(right))),
            Self::Reflected(_, left, right, ..) => Some((*right, std::slice::from_ref(left))),
            _ => None,
        }
    }

    /// The positional and keyword arguments of a call, an invocation, a
    /// method call, or the dunder call an operator is
    /// ([`Self::operator_call`]): `None` for any other op.
    pub fn call_arguments(&self) -> Option<(&[CheckedNodeId], &[CheckedKwArg])> {
        match self {
            Self::Call { args, kwargs, .. }
            | Self::Invoke { args, kwargs, .. }
            | Self::MethodCall { args, kwargs, .. } => Some((args, kwargs)),
            _ => self.operator_call().map(|(_, args)| (args, &[][..])),
        }
    }

    /// The function the op names: its selected call's target, else the
    /// callable the check resolved it to ([`CheckedCallee::function`]).
    pub fn callable_target(&self) -> Option<&str> {
        self.callee()?.function()
    }

    /// The callable the check resolved the op to
    /// ([`CheckedCallee::target`]), whether or not it selected a call.
    pub fn resolved_callable(&self) -> Option<&str> {
        self.callee()?.target.as_deref()
    }

    /// The call the check selected for the op
    /// ([`CheckedCallee::contract`]).
    pub fn selected_call(&self) -> Option<&CheckedCallContract> {
        self.callee()?.contract.as_deref()
    }

    /// The callee record of an op that applies one, for the seal to fill.
    pub const fn callee_slot(&mut self) -> Option<&mut Option<Box<CheckedCallee>>> {
        match self {
            Self::Identifier(_, selected)
            | Self::Prefix(_, _, _, selected)
            | Self::Infix(_, _, _, _, selected)
            | Self::Reflected(_, _, _, _, selected)
            | Self::ListLit(_, _, selected)
            | Self::BraceLit(_, _, selected)
            | Self::TupleLit(_, _, selected)
            | Self::Comprehension { selected, .. }
            | Self::Call { selected, .. }
            | Self::Invoke { selected, .. }
            | Self::Member { selected, .. }
            | Self::MethodCall { selected, .. }
            | Self::Index { selected, .. }
            | Self::MultiIndex { selected, .. } => Some(selected),
            _ => None,
        }
    }

    /// The op a variant projection is, in the owned-interior region
    /// `interior`; any other op unchanged.
    #[must_use]
    pub fn with_projected_interior(
        mut self,
        interior: Option<&mojito_types::origin::OriginPlace>,
    ) -> Self {
        if let Self::Variant {
            op: VariantOp::Project { interior: slot, .. },
            ..
        } = &mut self
        {
            *slot = interior.cloned();
        }
        self
    }

    /// The op applying `callee`, which the check selected for it; an op
    /// that applies none unchanged.
    #[must_use]
    pub fn with_callee(mut self, callee: Option<Box<CheckedCallee>>) -> Self {
        if let Some(selected) = self.callee_slot() {
            *selected = callee;
        }
        self
    }

    /// The accessor pair a subscript used as a place applies
    /// ([`CheckedSubscriptLValue`]).
    pub fn subscript_lvalue(&self) -> Option<&CheckedSubscriptLValue> {
        match self {
            Self::Index { lvalue, .. } | Self::MultiIndex { lvalue, .. } => lvalue.as_deref(),
            _ => None,
        }
    }

    /// The subscript applying `accessors` as a place; any other op
    /// unchanged.
    #[must_use]
    pub fn with_subscript_lvalue(mut self, accessors: Option<Box<CheckedSubscriptLValue>>) -> Self {
        if let Self::Index { lvalue, .. } | Self::MultiIndex { lvalue, .. } = &mut self {
            *lvalue = accessors;
        }
        self
    }

    /// The operand nodes, in evaluation order: a comprehension's clauses
    /// before its key and value, a call's callee before its compile-time
    /// value arguments, its arguments, and its keyword arguments.
    pub fn operands(&self) -> Vec<CheckedNodeId> {
        let mut operands = Vec::new();
        let kwargs = |operands: &mut Vec<CheckedNodeId>, kwargs: &[CheckedKwArg]| {
            operands.extend(kwargs.iter().map(|kwarg| kwarg.value));
        };
        match self {
            Self::Int(_)
            | Self::Float(_)
            | Self::Bool(_)
            | Self::Str(_)
            | Self::None
            | Self::Uninitialized
            | Self::EmptySubscript
            | Self::IsRunInComptimeInterpreter
            | Self::Identifier(..)
            | Self::TypeValue { .. }
            | Self::ParamConstant { lifted: None, .. }
            | Self::Lambda { .. } => {}
            Self::Prefix(_, value, ..)
            | Self::ParamConstant {
                lifted: Some(value),
                ..
            }
            | Self::Transfer { value, .. }
            | Self::Spread(value)
            | Self::Member { object: value, .. }
            | Self::FieldRef { base: value, .. }
            | Self::Implicit { operand: value, .. } => operands.push(*value),
            Self::Mlir {
                operands: values, ..
            }
            | Self::Address {
                operands: values, ..
            }
            | Self::Variant {
                operands: values, ..
            } => operands.extend(values),
            Self::Infix(_, left, right, ..)
            | Self::Reflected(_, left, right, ..)
            | Self::Named {
                target: left,
                value: right,
                yields_value: _,
            } => operands.extend([*left, *right]),
            Self::Index { object, index, .. } => {
                operands.push(*object);
                index.operands(&mut operands);
            }
            Self::Call {
                param_args,
                args,
                kwargs: keywords,
                ..
            } => {
                for argument in bracket_arguments(param_args) {
                    argument.operands(&mut operands);
                }
                operands.extend(args);
                kwargs(&mut operands, keywords);
            }
            Self::Invoke {
                callee,
                param_args,
                args,
                kwargs: keywords,
                ..
            } => {
                operands.push(*callee);
                for argument in bracket_arguments(param_args) {
                    argument.operands(&mut operands);
                }
                operands.extend(args);
                kwargs(&mut operands, keywords);
            }
            Self::MethodCall {
                object,
                args,
                kwargs: keywords,
                ..
            } => {
                operands.push(*object);
                operands.extend(args);
                kwargs(&mut operands, keywords);
            }
            Self::ListLit(values, ..) | Self::TupleLit(values, ..) => operands.extend(values),
            Self::BraceLit(entries, ..) => {
                for (key, value) in entries {
                    operands.push(*key);
                    operands.extend(value);
                }
            }
            Self::InitializerList {
                args,
                kwargs: keywords,
                ..
            } => {
                operands.extend(args);
                kwargs(&mut operands, keywords);
            }
            Self::Comprehension {
                key,
                value,
                clauses,
                ..
            } => {
                for clause in clauses {
                    match clause {
                        CheckedComprehensionClause::For { iter, unpack, .. } => {
                            operands.push(*iter);
                            if let Some(unpack) = unpack {
                                operands.extend(unpack.target.expressions());
                                operands.push(unpack.value);
                            }
                        }
                        CheckedComprehensionClause::If(condition) => operands.push(*condition),
                    }
                }
                operands.extend(key);
                operands.push(*value);
            }
            Self::IfExpr {
                cond,
                then_branch,
                else_branch,
                ..
            } => operands.extend([*cond, *then_branch, *else_branch]),
            Self::Compare { first, rest, .. } => {
                operands.push(*first);
                operands.extend(rest.iter().map(|(_, value)| *value));
            }
            Self::SliceLiteral { lower, upper, step } => {
                operands.extend([lower, upper, step].into_iter().flatten());
            }
            Self::MultiIndex { object, args, .. } => {
                operands.push(*object);
                operands.extend(args.iter().map(CheckedSubscriptArg::value));
            }
            Self::TString { parts, .. } => {
                operands.extend(parts.iter().filter_map(|part| match part {
                    CheckedTStringPart::Expr(value) => Some(*value),
                    CheckedTStringPart::Literal(_) => None,
                }));
            }
        }
        operands
    }

    /// The nodes the op holds in source order: its operands, with the
    /// lifted applications of each type it spells where the type is written.
    fn reached(&self) -> Vec<CheckedNodeId> {
        let mut nodes = Vec::new();
        match self {
            Self::TypeValue { applications, .. } => nodes.extend(applications),
            Self::ParamConstant {
                applications,
                lifted,
                ..
            } => {
                nodes.extend(applications);
                nodes.extend(lifted);
            }
            Self::Call {
                param_args,
                args,
                kwargs,
                ..
            }
            | Self::Invoke {
                param_args,
                args,
                kwargs,
                ..
            } => {
                if let Self::Invoke { callee, .. } = self {
                    nodes.push(*callee);
                }
                for argument in bracket_arguments(param_args) {
                    argument.reached(&mut nodes);
                }
                nodes.extend(args);
                nodes.extend(kwargs.iter().map(|kwarg| kwarg.value));
            }
            Self::Index { object, index, .. } => {
                nodes.push(*object);
                index.reached(&mut nodes);
            }
            _ => nodes = self.operands(),
        }
        nodes
    }

    /// The op with each node it names replaced by `map`'s, visited in the
    /// order the check's nodes are built: operands first, then a lambda's
    /// hidden `def`.
    #[must_use]
    pub fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        let values = |map: &mut dyn NodeMap, values: &[CheckedNodeId]| -> Vec<CheckedNodeId> {
            values.iter().map(|value| map.expression(*value)).collect()
        };
        let optional = |map: &mut dyn NodeMap, value: &Option<CheckedNodeId>| {
            value.map(|value| map.expression(value))
        };
        let kwargs = |map: &mut dyn NodeMap, kwargs: &[CheckedKwArg]| {
            kwargs
                .iter()
                .map(|kwarg| CheckedKwArg {
                    name: kwarg.name.clone(),
                    value: map.expression(kwarg.value),
                })
                .collect()
        };
        let param_args = |map: &mut dyn NodeMap, parameters: &[CheckedParameter]| {
            parameters
                .iter()
                .map(|parameter| CheckedParameter {
                    declaration: parameter.declaration.clone(),
                    arguments: parameter
                        .arguments
                        .iter()
                        .map(|argument| argument.map_operands(map))
                        .collect(),
                })
                .collect()
        };
        match self {
            Self::Int(_)
            | Self::Float(_)
            | Self::Bool(_)
            | Self::Str(_)
            | Self::None
            | Self::Uninitialized
            | Self::EmptySubscript
            | Self::IsRunInComptimeInterpreter
            | Self::Identifier(..) => self.clone(),
            Self::TypeValue { ty, applications } => Self::TypeValue {
                ty: ty.clone(),
                applications: values(map, applications),
            },
            Self::ParamConstant {
                value,
                literal_target,
                applications,
                lifted,
            } => Self::ParamConstant {
                value: value.clone(),
                literal_target: literal_target.clone(),
                applications: values(map, applications),
                lifted: lifted.map(|lifted| map.expression(lifted)),
            },
            Self::Prefix(op, value, result, selected) => {
                Self::Prefix(*op, map.expression(*value), *result, selected.clone())
            }
            Self::Transfer { value, verdict } => Self::Transfer {
                value: map.expression(*value),
                verdict: *verdict,
            },
            Self::Spread(value) => Self::Spread(map.expression(*value)),
            Self::Implicit { op, operand } => Self::Implicit {
                op: op.clone(),
                operand: map.expression(*operand),
            },
            Self::FieldRef { base, step } => Self::FieldRef {
                base: map.expression(*base),
                step: step.clone(),
            },
            Self::Mlir {
                op,
                operands,
                result,
            } => Self::Mlir {
                op: op.clone(),
                operands: map_ids(map, operands),
                result: *result,
            },
            Self::Address {
                op,
                operands,
                result,
            } => Self::Address {
                op: op.clone(),
                operands: map_ids(map, operands),
                result: *result,
            },
            Self::Variant {
                op,
                operands,
                result,
            } => Self::Variant {
                op: op.clone(),
                operands: map_ids(map, operands),
                result: *result,
            },
            Self::Named {
                target,
                value,
                yields_value,
            } => {
                let target = map.expression(*target);
                Self::Named {
                    target,
                    value: map.expression(*value),
                    yields_value: *yields_value,
                }
            }
            Self::Infix(op, left, right, result, selected) => {
                let left = map.expression(*left);
                Self::Infix(*op, left, map.expression(*right), *result, selected.clone())
            }
            Self::Reflected(op, left, right, result, selected) => {
                let left = map.expression(*left);
                Self::Reflected(*op, left, map.expression(*right), *result, selected.clone())
            }
            Self::Index {
                object,
                index,
                result,
                selected,
                lvalue,
            } => {
                let object = map.expression(*object);
                Self::Index {
                    object,
                    index: index.map_operands(map),
                    result: *result,
                    selected: selected.clone(),
                    lvalue: lvalue.clone(),
                }
            }
            Self::Call {
                name,
                param_args: arguments,
                args,
                kwargs: keywords,
                result,
                selected,
            } => Self::Call {
                name: name.clone(),
                param_args: param_args(map, arguments),
                args: values(map, args),
                kwargs: kwargs(map, keywords),
                result: *result,
                selected: selected.clone(),
            },
            Self::Invoke {
                callee,
                param_args: arguments,
                args,
                kwargs: keywords,
                result,
                selected,
            } => Self::Invoke {
                callee: map.expression(*callee),
                param_args: param_args(map, arguments),
                args: values(map, args),
                kwargs: kwargs(map, keywords),
                result: *result,
                selected: selected.clone(),
            },
            Self::Member {
                object,
                field,
                selected,
            } => Self::Member {
                object: map.expression(*object),
                field: field.clone(),
                selected: selected.clone(),
            },
            Self::MethodCall {
                object,
                method,
                args,
                kwargs: keywords,
                result,
                selected,
            } => Self::MethodCall {
                object: map.expression(*object),
                method: method.clone(),
                args: values(map, args),
                kwargs: kwargs(map, keywords),
                result: *result,
                selected: selected.clone(),
            },
            Self::ListLit(items, result, selected) => {
                Self::ListLit(values(map, items), *result, selected.clone())
            }
            Self::TupleLit(items, result, selected) => {
                Self::TupleLit(values(map, items), *result, selected.clone())
            }
            Self::BraceLit(entries, result, selected) => Self::BraceLit(
                entries
                    .iter()
                    .map(|(key, value)| (map.expression(*key), optional(map, value)))
                    .collect(),
                *result,
                selected.clone(),
            ),
            Self::InitializerList {
                args,
                kwargs: keywords,
                result,
            } => Self::InitializerList {
                args: values(map, args),
                kwargs: kwargs(map, keywords),
                result: *result,
            },
            Self::Comprehension {
                kind,
                key,
                value,
                clauses,
                result,
                selected,
            } => {
                let clauses = clauses
                    .iter()
                    .map(|clause| clause.map_operands(map))
                    .collect();
                Self::Comprehension {
                    kind: *kind,
                    key: optional(map, key),
                    value: map.expression(*value),
                    clauses,
                    result: *result,
                    selected: selected.clone(),
                }
            }
            Self::IfExpr {
                cond,
                then_branch,
                else_branch,
                result,
                comptime,
            } => Self::IfExpr {
                cond: map.expression(*cond),
                then_branch: map.expression(*then_branch),
                else_branch: map.expression(*else_branch),
                result: *result,
                comptime: comptime.clone(),
            },
            Self::Compare { first, rest, links } => Self::Compare {
                first: map.expression(*first),
                rest: rest
                    .iter()
                    .map(|(op, value)| (*op, map.expression(*value)))
                    .collect(),
                links: links.clone(),
            },
            Self::SliceLiteral { lower, upper, step } => Self::SliceLiteral {
                lower: optional(map, lower),
                upper: optional(map, upper),
                step: optional(map, step),
            },
            Self::MultiIndex {
                object,
                args,
                result,
                selected,
                lvalue,
            } => Self::MultiIndex {
                result: *result,
                selected: selected.clone(),
                lvalue: lvalue.clone(),
                object: map.expression(*object),
                args: args
                    .iter()
                    .map(|argument| argument.map_operands(map))
                    .collect(),
            },
            Self::TString { parts, raw } => Self::TString {
                parts: parts
                    .iter()
                    .map(|part| match part {
                        CheckedTStringPart::Literal(text) => {
                            CheckedTStringPart::Literal(text.clone())
                        }
                        CheckedTStringPart::Expr(value) => {
                            CheckedTStringPart::Expr(map.expression(*value))
                        }
                    })
                    .collect(),
                raw: *raw,
            },
            Self::Lambda { def } => Self::Lambda {
                def: map.statement(*def),
            },
        }
    }
}

/// A compile-time parameter argument of a checked call or type application.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedParamArg {
    /// A bracket argument written in type position, as the check resolved
    /// it: a type, a compile-time value the spelling names (`Self.n`, a
    /// value-pack spread, a display element `L[0]`), or an origin; `None`
    /// where the check resolved none. Or one written as a value and bound
    /// to a type or an origin (`List[String]`, `Pointer[Int, origin_of(x)]`),
    /// or, at an instantiated call, to a closed value its value parameter
    /// takes (`s[1 + 2]()`, `tup[(1, Tag(8, "x"))]()`), which the call carries
    /// as Mojo's carries a parameter attribute, with no run-time form.
    /// With the nodes of the applications the check lifted out of it, or
    /// of the lambda it is, whose hidden `def` its scope declares.
    Attribute {
        value: Option<mojito_types::types::TyArg>,
        applications: Vec<CheckedNodeId>,
    },
    Value(CheckedNodeId),
    Named {
        name: String,
        value: Box<Self>,
    },
}

impl CheckedParamArg {
    fn operands(&self, operands: &mut Vec<CheckedNodeId>) {
        match self {
            Self::Attribute { .. } => {}
            Self::Value(value) => operands.push(*value),
            Self::Named { value, .. } => value.operands(operands),
        }
    }

    fn reached(&self, nodes: &mut Vec<CheckedNodeId>) {
        match self {
            Self::Attribute { applications, .. } => nodes.extend(applications),
            Self::Value(value) => nodes.push(*value),
            Self::Named { value, .. } => value.reached(nodes),
        }
    }

    fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        match self {
            Self::Attribute {
                value,
                applications,
            } => Self::Attribute {
                value: value.clone(),
                applications: applications
                    .iter()
                    .map(|application| map.expression(*application))
                    .collect(),
            },
            Self::Value(value) => Self::Value(map.expression(*value)),
            Self::Named { name, value } => Self::Named {
                name: name.clone(),
                value: Box::new(value.map_operands(map)),
            },
        }
    }
}

/// One declared compile-time parameter of a checked call.
///
/// Upstream's call op holds one attribute per declared parameter; this
/// holds the bracket arguments the call's binder bound to it, none for an
/// omitted or inferred parameter and one per element for a pack. A call's
/// list is in its callee's declaration order; an origin argument of a
/// function, whose list declares no origin binder, follows the declared
/// parameters, and so does a bracket argument the check bound to no
/// declaration (an element invocation's re-dispatched subscript operands,
/// `objs[0](3)`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CheckedParameter {
    /// The name of the declared parameter this is, `None` for an argument
    /// bound to no declaration.
    pub declaration: Option<String>,
    pub arguments: Vec<CheckedParamArg>,
}

/// Every bracket argument of a call's declared `parameters`, in
/// declaration order.
pub fn bracket_arguments(
    parameters: &[CheckedParameter],
) -> impl Iterator<Item = &CheckedParamArg> {
    parameters.iter().flat_map(|parameter| &parameter.arguments)
}

/// What the binder of a call or type application bound its bracket
/// arguments to, keyed by declaration.
///
/// As upstream's binder fills the op's parameter list: per declared
/// parameter, in declaration order, each bracket argument bound to it
/// ([`BracketBound`]).
#[derive(Debug, Clone, Default)]
pub struct BracketBinding {
    pub slots: Vec<Vec<BracketBound>>,
    /// The name of each slot's declared parameter, `None` for a slot the
    /// binder keyed by no declaration.
    pub declarations: Vec<Option<String>>,
}

impl BracketBinding {
    /// The attributes laid out by the bracket arguments' source positions,
    /// `None` for a run-time value and for a position bound to nothing.
    pub fn source_order(&self) -> Vec<Option<mojito_types::types::TyArg>> {
        let len = self
            .slots
            .iter()
            .flatten()
            .map(|bound| bound.position + 1)
            .max()
            .unwrap_or(0);
        let mut attributes = vec![None; len];
        for bound in self.slots.iter().flatten() {
            attributes[bound.position].clone_from(&bound.attribute);
        }
        attributes
    }

    /// Whether no argument bound to an attribute: each is a run-time value.
    pub fn is_runtime(&self) -> bool {
        self.slots
            .iter()
            .flatten()
            .all(|bound| bound.attribute.is_none())
    }

    /// Set the attribute of the argument at source `position`, bound in
    /// declared slot `index` when no slot holds it yet.
    pub fn set(
        &mut self,
        index: usize,
        position: usize,
        attribute: Option<mojito_types::types::TyArg>,
    ) {
        if let Some(bound) = self
            .slots
            .iter_mut()
            .flatten()
            .find(|bound| bound.position == position)
        {
            bound.attribute = attribute;
            return;
        }
        if self.slots.len() <= index {
            self.slots.resize(index + 1, Vec::new());
        }
        self.slots[index].push(BracketBound {
            position,
            attribute,
        });
    }

    /// Name slot `index`'s declared parameter `declaration` where the
    /// binding names none yet.
    pub fn declare(&mut self, index: usize, declaration: Option<&str>) {
        if self.declarations.len() <= index {
            self.declarations.resize(index + 1, None);
        }
        if self.declarations[index].is_none() {
            self.declarations[index] = declaration.map(str::to_string);
        }
    }
}

/// One bracket argument a binder bound to a declared parameter.
///
/// It holds where the argument sits in the source bracket, which only the
/// check's own node-building reads, and its attribute
/// ([`CheckedParamArg::Attribute`]), `None` for a run-time value, which is
/// a node of its own.
#[derive(Debug, Clone)]
pub struct BracketBound {
    pub position: usize,
    pub attribute: Option<mojito_types::types::TyArg>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedKwArg {
    pub name: String,
    pub value: CheckedNodeId,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedSubscriptArg {
    Index(CheckedNodeId),
    Keyword { name: String, value: CheckedNodeId },
}

impl CheckedSubscriptArg {
    /// The argument's index node.
    pub const fn value(&self) -> CheckedNodeId {
        match self {
            Self::Index(value) | Self::Keyword { value, .. } => *value,
        }
    }

    /// Whether the argument is spelled by keyword.
    pub const fn is_keyword(&self) -> bool {
        matches!(self, Self::Keyword { .. })
    }

    /// The argument with each node it names replaced by `map`'s.
    #[must_use]
    pub fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        match self {
            Self::Index(value) => Self::Index(map.expression(*value)),
            Self::Keyword { name, value } => Self::Keyword {
                name: name.clone(),
                value: map.expression(*value),
            },
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedComprehensionClause {
    /// `for var in iter`; a destructuring target binds the hidden `var`
    /// and `unpack` distributes it to the target's leaves. `protocol` is
    /// the iteration protocol the check resolved for `iter`, as a `for`
    /// statement's ([`CheckedStmtOp::For`]).
    For {
        var: String,
        binding: BindingMode,
        iter: CheckedNodeId,
        unpack: Option<CheckedComprehensionUnpack>,
        protocol: Option<Box<IterationProtocol>>,
    },
    If(CheckedNodeId),
}

impl CheckedComprehensionClause {
    /// The clause with each operand node replaced by `map`'s.
    #[must_use]
    pub fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        match self {
            Self::For {
                var,
                binding,
                iter,
                unpack,
                protocol,
            } => Self::For {
                var: var.clone(),
                binding: *binding,
                iter: map.expression(*iter),
                unpack: unpack.as_ref().map(|unpack| CheckedComprehensionUnpack {
                    target: unpack.target.map_operands(map),
                    value: map.expression(unpack.value),
                    elements: unpack.elements.clone(),
                }),
                protocol: protocol.clone(),
            },
            Self::If(condition) => Self::If(map.expression(*condition)),
        }
    }
}

/// A comprehension clause's destructuring of its hidden binder: the
/// `Destructure` the checker synthesized for the clause's target.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedComprehensionUnpack {
    pub target: CheckedTarget,
    pub value: CheckedNodeId,
    /// As [`CheckedStmtOp::Destructure`]'s `elements`.
    pub elements: Vec<CheckedTupleUnpackElement>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedTStringPart {
    Literal(String),
    Expr(CheckedNodeId),
}

/// One statement in the typed semantic arena.
///
/// A statement is an op too: it holds its own operation, with each child
/// expression its node and each body a list of statement nodes, so control
/// flow stays structured as upstream's `hlcf` keeps it. Its location is its
/// own occurrence. It encodes as [`CheckedExpr`] does, behind an encoding
/// mask.
#[derive(Debug, Clone)]
pub struct CheckedStmt {
    /// Its index in its tables, which an encoding leaves to its position.
    pub id: CheckedStmtId,
    pub op: CheckedStmtOp,
    pub span: Span,
    pub module: Option<String>,
    pub syntax_id: SyntaxId,
    /// The binding the statement introduces, or the one an assignment to a
    /// name writes.
    pub binding: Option<mojito_types::origin::OwnerId>,
    /// The checked type of a binding the statement introduces.
    pub binding_ty: Option<Ty>,
}

impl CheckedStmt {
    /// The occurrence this node was checked at.
    pub fn location(&self) -> SourceSpan {
        SourceSpan::syntax(self.module.clone(), self.span, self.syntax_id)
    }
}

/// Stable identity of a statement within one checked program.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct CheckedStmtId(pub u32);

/// A checked statement's own operation.
///
/// It is the statement's [`StmtKind`](mojito_ast::ast::StmtKind), with each
/// child expression replaced by its node and each child statement list by
/// its statements' nodes. A declaration holds what the check resolved for
/// it, as upstream's function op holds its symbol and its resolved
/// function type: its symbol and its [`CheckedSignature`], and a struct
/// its fields' checked types. A binding's type is the statement's
/// [`CheckedStmt::binding_ty`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedStmtOp {
    VarDecl {
        name: String,
        /// The nodes of the applications the check lifted out of `ty`.
        applications: Vec<CheckedNodeId>,
        value: CheckedNodeId,
    },
    RefDecl {
        name: String,
        value: CheckedNodeId,
    },
    /// `name = value`. `invalidations` are the store's write effects: the
    /// interior generations replacing the binding's value (or, through a
    /// `ref` binding, its referent's) makes stale, which take effect after
    /// the value is evaluated, as upstream's store follows its value.
    Assign {
        name: String,
        value: CheckedNodeId,
        invalidations: Vec<InteriorInvalidation>,
    },
    /// `place OP= value`. `inplace` is the in-place dunder the check
    /// selected on a user-defined value (`counter += 2` is
    /// `counter.__iadd__(2)`, `c[i] += v` the element's), the call upstream's
    /// `emitAugAssign` makes on the loaded lvalue: it carries the `mut self`
    /// receiver, argument conventions and conversions, effects, and raising
    /// type. `None` for a native scalar, which keeps the builtin operator's
    /// read-modify-write.
    AugAssign {
        place: CheckedNodeId,
        op: InfixOp,
        value: CheckedNodeId,
        inplace: Option<Box<CheckedCallContract>>,
    },
    /// A destructuring assignment: the value's pieces go to the target's
    /// leaves. `elements` is the exact per-element extraction the check
    /// selected for the value: the unpack syntax has no `Index` node per
    /// element, so each element's synthetic result type, accessor, and
    /// reference-return contract is the statement's own.
    Destructure {
        target: CheckedTarget,
        value: CheckedNodeId,
        elements: Vec<CheckedTupleUnpackElement>,
    },
    SetPlace {
        place: CheckedNodeId,
        value: CheckedNodeId,
    },
    Def(Box<CheckedDef>),
    Struct(Box<CheckedStruct>),
    Trait(Box<CheckedTrait>),
    Comptime {
        name: String,
        where_clauses: Vec<CheckedNodeId>,
        value: CheckedNodeId,
        /// The application a local binding denotes, as upstream's alias
        /// attribute: the binding has no storage, and each read is a
        /// materialization of it.
        denotes: Option<mojito_types::param_expr::ParamExpr>,
        /// The sequence a local display binding denotes (`comptime L = [n, n +
        /// 1]`), typed and not closed by the check, as upstream's alias holds
        /// its value as its attribute: a list of the elements of the
        /// application of the function the emitter lifts from `value`, by the
        /// name the check gave it, to the binders in scope. The emitter binds
        /// it at the head of each function lifted for a compile-time
        /// expression that reads it; a loop over the name iterates it, and a
        /// type or a parameter argument reading an element or the length
        /// carries it.
        display: Option<mojito_types::param_expr::ParamExpr>,
    },
    /// `comptime if`, upstream's `hlcf.comptime.if`: `values` holds each
    /// branch's `Bool` parameter value, in branch order, the `i1` attribute
    /// its case takes, which the elaborator decides per instance (`None`
    /// for a condition the check recorded no value for).
    ComptimeIf {
        branches: Vec<(CheckedCondition, Vec<CheckedStmtId>)>,
        values: Vec<Option<mojito_types::param_expr::ParamExpr>>,
        orelse: Option<Vec<CheckedStmtId>>,
    },
    /// `comptime for`, upstream's `hlcf.comptime.for`: `iteration` is the
    /// iterator protocol the check stepped the construction spelled for
    /// `iter` by, the loop op's attributes, which the elaborator unrolls
    /// (`None` for an iterable the check recorded no protocol for).
    ComptimeFor {
        var: String,
        iter: CheckedNodeId,
        body: Vec<CheckedStmtId>,
        iteration: Option<Box<ComptimeIteration>>,
    },
    /// `comptime assert cond[, message]`, upstream's `kgen.param.assert`:
    /// `value` is the condition's `Bool` parameter value, the op's `i1`
    /// attribute, judged per instance by the elaborator (`None` for a
    /// condition the check recorded no value for). `denotes` is the
    /// parameter expression the message's node
    /// denotes, its constant or the application of the function lifted for
    /// it, which the elaborator evaluates for an instance the assertion
    /// fails. `fails` is the check's verdict that the condition folds to
    /// `False` over no parameter: no instance completes past the
    /// assertion, which ends its path as the pin's constraint-failure
    /// terminator does.
    ComptimeAssert {
        cond: CheckedNodeId,
        message: Option<CheckedNodeId>,
        value: Option<mojito_types::param_expr::ParamExpr>,
        denotes: Option<mojito_types::param_expr::ParamExpr>,
        fails: bool,
    },
    /// `comptime match`, upstream's `hlcf.comptime.if` over its cases: the
    /// statement anchoring the subject (`comptime $match<id> = subject`),
    /// none when the subject is a compile-time name, then each case's
    /// pattern nodes, bindings, compile-time condition, and body. A case's
    /// guard is a conjunct of its condition.
    ComptimeMatch {
        anchor: Option<CheckedStmtId>,
        cases: Vec<CheckedMatchCase>,
    },
    If {
        branches: Vec<(CheckedCondition, Vec<CheckedStmtId>)>,
        orelse: Option<Vec<CheckedStmtId>>,
    },
    /// `guard cond else: orelse`, upstream's one-case `hlcf.match` whose
    /// case region tests the condition and whose else region is the `else`
    /// block, which does not fall through. A `case` condition's bindings
    /// belong to the enclosing block, whose later statements are the
    /// guard's continuation.
    Guard {
        cond: CheckedCondition,
        orelse: Vec<CheckedStmtId>,
    },
    While {
        cond: CheckedCondition,
        body: Vec<CheckedStmtId>,
        orelse: Option<Vec<CheckedStmtId>>,
    },
    /// `match`: the statement anchoring the subject (`ref $match<id> =
    /// subject`, the check's own declaration, evaluated once), then each
    /// case's pattern nodes, commands, guard, and body, and how the cases
    /// are emitted. `None` when the check recorded no plan.
    Match {
        anchor: Option<CheckedStmtId>,
        cases: Vec<CheckedMatchCase>,
        emission: MatchEmission,
    },
    /// `for var in iter`, and the iteration protocol the check resolved
    /// for `iter` (`None` only on an emitted op the seal has not shaped),
    /// as upstream's `emitForStmt` calls the `__iter__` and `__next__` it
    /// selected.
    For {
        var: String,
        binding: BindingMode,
        iter: CheckedNodeId,
        body: Vec<CheckedStmtId>,
        orelse: Option<Vec<CheckedStmtId>>,
        protocol: Option<Box<IterationProtocol>>,
    },
    Return(Option<CheckedNodeId>),
    /// `raise value`. `raised` is the type the operand raises before its
    /// conversion to the error its context takes, which a handling `try`
    /// routes the raise by ([`CheckedRaiseRoute`]).
    Raise {
        value: CheckedNodeId,
        raised: Option<Ty>,
    },
    Import {
        path: Vec<String>,
        alias: Option<String>,
    },
    FromImport {
        level: usize,
        path: Vec<String>,
        names: ImportNames,
    },
    With {
        items: Vec<CheckedWithItem>,
        body: Vec<CheckedStmtId>,
    },
    /// `lit.try`: `body`, its `except` clauses as `handlers` in source
    /// order, `orelse`, and `finalbody`. `routes` names the handler each
    /// raised type enters when there are several. A `try` without `except`
    /// inside a handling `try` body re-raises its body's errors, unified to
    /// the statement's `binding_ty`, converted by `reraise_conversion`, as
    /// upstream's `parseTryStmt` records its synthesized handler's raise.
    Try {
        body: Vec<CheckedStmtId>,
        handlers: Vec<CheckedExcept>,
        orelse: Option<Vec<CheckedStmtId>>,
        finalbody: Option<Vec<CheckedStmtId>>,
        routes: Vec<CheckedRaiseRoute>,
        reraise_conversion: Option<Box<ConversionMaterialization>>,
    },
    Scope(Vec<CheckedStmtId>),
    Pass,
    Break,
    Continue,
    Expr(CheckedNodeId),
}

impl CheckedStmtOp {
    /// The statement's own expression operands, in checked order; a nested
    /// body's are its statements'.
    pub fn expressions(&self) -> Vec<CheckedNodeId> {
        let params = |params: &[CheckedFnParam]| {
            params
                .iter()
                .filter_map(|param| param.default)
                .collect::<Vec<_>>()
        };
        match self {
            Self::VarDecl { value, .. }
            | Self::RefDecl { value, .. }
            | Self::Assign { value, .. }
            | Self::Raise { value, .. }
            | Self::Expr(value) => vec![*value],
            Self::AugAssign { place, value, .. } | Self::SetPlace { place, value } => {
                vec![*place, *value]
            }
            Self::Destructure { target, value, .. } => {
                target.expressions().into_iter().chain([*value]).collect()
            }
            Self::Match { cases, .. } => cases
                .iter()
                .flat_map(CheckedMatchCase::expressions)
                .collect(),
            Self::ComptimeMatch { cases, .. } => cases
                .iter()
                .flat_map(CheckedMatchCase::expressions)
                .collect(),
            Self::Comptime {
                where_clauses,
                value,
                ..
            } => where_clauses.iter().copied().chain([*value]).collect(),
            Self::Def(def) => {
                let mut operands = params(&def.params);
                operands.extend(&def.where_clauses);
                operands
            }
            Self::Struct(declaration) => {
                let mut operands: Vec<_> = declaration
                    .conformance_conditions
                    .iter()
                    .map(|(_, value)| *value)
                    .chain(declaration.where_clauses.iter().copied())
                    .collect();
                for member in &declaration.associated {
                    operands.extend(&member.where_clauses);
                    operands.push(member.value);
                }
                for method in &declaration.methods {
                    operands.extend(params(&method.params));
                    operands.extend(&method.where_clauses);
                }
                operands
            }
            Self::Trait(declaration) => {
                let mut operands = Vec::new();
                for method in &declaration.methods {
                    operands.extend(params(&method.params));
                    operands.extend(&method.where_clauses);
                }
                for member in &declaration.comptime_members {
                    operands.extend(&member.where_clauses);
                }
                operands
            }
            Self::ComptimeIf { branches, .. } | Self::If { branches, .. } => branches
                .iter()
                .flat_map(|(condition, _)| condition.expressions())
                .collect(),
            Self::ComptimeFor { iter, .. } | Self::For { iter, .. } => vec![*iter],
            Self::ComptimeAssert { cond, message, .. } => {
                std::iter::once(*cond).chain(*message).collect()
            }
            Self::While { cond, .. } | Self::Guard { cond, .. } => cond.expressions(),
            Self::Return(value) => value.iter().copied().collect(),
            Self::With { items, .. } => items.iter().map(|item| item.context).collect(),
            Self::Import { .. }
            | Self::FromImport { .. }
            | Self::Try { .. }
            | Self::Scope(_)
            | Self::Pass
            | Self::Break
            | Self::Continue => Vec::new(),
        }
    }

    /// The statement's nested statement lists, in source order: a `def`'s
    /// body, a struct's method bodies, a trait's defaults' bodies, a
    /// branch, loop, `with`, `try`, or scope body.
    pub fn bodies(&self) -> Vec<&[CheckedStmtId]> {
        match self {
            Self::Def(def) => vec![def.body.as_slice()],
            Self::Struct(declaration) => declaration
                .methods
                .iter()
                .map(|method| method.body.as_slice())
                .collect(),
            Self::Trait(declaration) => declaration
                .methods
                .iter()
                .filter_map(|method| Some(method.default.as_ref()?.body.as_slice()))
                .collect(),
            Self::ComptimeIf {
                branches, orelse, ..
            }
            | Self::If { branches, orelse } => branches
                .iter()
                .flat_map(|(condition, body)| {
                    condition
                        .statements()
                        .into_iter()
                        .chain(std::iter::once(body.as_slice()))
                })
                .chain(orelse.as_deref())
                .collect(),
            Self::While { cond, body, orelse } => cond
                .statements()
                .into_iter()
                .chain(std::iter::once(body.as_slice()))
                .chain(orelse.as_deref())
                .collect(),
            Self::Guard { cond, orelse } => cond
                .statements()
                .into_iter()
                .chain(std::iter::once(orelse.as_slice()))
                .collect(),
            Self::For { body, orelse, .. } => std::iter::once(body.as_slice())
                .chain(orelse.as_deref())
                .collect(),
            Self::Match { anchor, cases, .. } | Self::ComptimeMatch { anchor, cases } => anchor
                .iter()
                .map(std::slice::from_ref)
                .chain(cases.iter().flat_map(|case| {
                    case.statements()
                        .into_iter()
                        .chain(std::iter::once(case.body.as_slice()))
                }))
                .collect(),
            Self::Try {
                body,
                handlers,
                orelse,
                finalbody,
                ..
            } => std::iter::once(body.as_slice())
                .chain(handlers.iter().map(|handler| handler.body.as_slice()))
                .chain(orelse.as_deref())
                .chain(finalbody.as_deref())
                .collect(),
            Self::ComptimeFor { body, .. } | Self::With { body, .. } | Self::Scope(body) => {
                vec![body.as_slice()]
            }
            Self::VarDecl { .. }
            | Self::RefDecl { .. }
            | Self::Assign { .. }
            | Self::AugAssign { .. }
            | Self::Destructure { .. }
            | Self::SetPlace { .. }
            | Self::Comptime { .. }
            | Self::ComptimeAssert { .. }
            | Self::Return(_)
            | Self::Raise { .. }
            | Self::Import { .. }
            | Self::FromImport { .. }
            | Self::Pass
            | Self::Break
            | Self::Continue
            | Self::Expr(_) => Vec::new(),
        }
    }

    /// The statement lists of [`Self::bodies`] lowering builds: all of them
    /// but a `comptime if` arm no instance takes
    /// ([`CheckedTables::comptime_arms_taken`]), a case earlier ones cover,
    /// and a `comptime match`'s cases after the one that always matches.
    pub fn lowered_bodies(&self) -> Vec<&[CheckedStmtId]> {
        fn case_bodies(case: &CheckedMatchCase) -> impl Iterator<Item = &[CheckedStmtId]> {
            case.statements()
                .into_iter()
                .chain(std::iter::once(case.body.as_slice()))
        }
        match self {
            Self::ComptimeIf {
                branches,
                values,
                orelse,
            } => {
                let (taken, orelse_taken) = CheckedTables::comptime_arms_taken(values);
                branches
                    .iter()
                    .zip(taken)
                    .flat_map(|((condition, body), taken)| {
                        condition
                            .statements()
                            .into_iter()
                            .chain(taken.then_some(body.as_slice()))
                    })
                    .chain(orelse.as_deref().filter(|_| orelse_taken))
                    .collect()
            }
            Self::Match { anchor, cases, .. } => anchor
                .iter()
                .map(std::slice::from_ref)
                .chain(
                    cases
                        .iter()
                        .filter(|case| !case.unreachable)
                        .flat_map(case_bodies),
                )
                .collect(),
            Self::ComptimeMatch { anchor, cases } => {
                let mut bodies: Vec<_> = anchor.iter().map(std::slice::from_ref).collect();
                for case in cases.iter().filter(|case| !case.unreachable) {
                    bodies.extend(case_bodies(case));
                    if case.condition.is_none() {
                        break;
                    }
                }
                bodies
            }
            _ => self.bodies(),
        }
    }

    /// The op with each node it names replaced by `map`'s, visited in the
    /// order the check's nodes are built: a statement's expressions before
    /// the bodies that follow them, each member in turn.
    #[must_use]
    pub fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        let values = |map: &mut dyn NodeMap, values: &[CheckedNodeId]| -> Vec<CheckedNodeId> {
            values.iter().map(|value| map.expression(*value)).collect()
        };
        let block = |map: &mut dyn NodeMap, body: &[CheckedStmtId]| -> Vec<CheckedStmtId> {
            body.iter()
                .map(|statement| map.statement(*statement))
                .collect()
        };
        let optional_block = |map: &mut dyn NodeMap, body: &Option<Vec<CheckedStmtId>>| {
            body.as_ref().map(|body| block(map, body))
        };
        let branches =
            |map: &mut dyn NodeMap, branches: &[(CheckedCondition, Vec<CheckedStmtId>)]| {
                branches
                    .iter()
                    .map(|(condition, body)| (condition.map_operands(map), block(map, body)))
                    .collect::<Vec<_>>()
            };
        let cases = |map: &mut dyn NodeMap, cases: &[CheckedMatchCase]| {
            cases
                .iter()
                .map(|case| case.map_operands(map))
                .collect::<Vec<_>>()
        };
        match self {
            Self::VarDecl {
                name,
                applications,
                value,
            } => Self::VarDecl {
                name: name.clone(),
                applications: values(map, applications),
                value: map.expression(*value),
            },
            Self::RefDecl { name, value } => Self::RefDecl {
                name: name.clone(),
                value: map.expression(*value),
            },
            Self::Assign {
                name,
                value,
                invalidations,
            } => Self::Assign {
                name: name.clone(),
                value: map.expression(*value),
                invalidations: invalidations.clone(),
            },
            Self::AugAssign {
                place,
                op,
                value,
                inplace,
            } => Self::AugAssign {
                place: map.expression(*place),
                op: *op,
                value: map.expression(*value),
                inplace: inplace.clone(),
            },
            Self::Destructure {
                target,
                value,
                elements,
            } => Self::Destructure {
                target: target.map_operands(map),
                value: map.expression(*value),
                elements: elements.clone(),
            },
            Self::SetPlace { place, value } => Self::SetPlace {
                place: map.expression(*place),
                value: map.expression(*value),
            },
            Self::Def(def) => Self::Def(Box::new(CheckedDef {
                params: map_params(map, &def.params),
                where_clauses: values(map, &def.where_clauses),
                body: block(map, &def.body),
                ..(**def).clone()
            })),
            Self::Struct(declaration) => {
                let conformance_conditions = declaration
                    .conformance_conditions
                    .iter()
                    .map(|(name, value)| (name.clone(), map.expression(*value)))
                    .collect();
                let where_clauses = values(map, &declaration.where_clauses);
                let associated = declaration
                    .associated
                    .iter()
                    .map(|member| CheckedStructComptime {
                        name: member.name.clone(),
                        where_clauses: values(map, &member.where_clauses),
                        value: map.expression(member.value),
                    })
                    .collect();
                let methods = declaration
                    .methods
                    .iter()
                    .map(|method| method.map_operands(map))
                    .collect();
                Self::Struct(Box::new(CheckedStruct {
                    name: declaration.name.clone(),
                    conforms: declaration.conforms.clone(),
                    conformance_conditions,
                    where_clauses,
                    fields: declaration.fields.clone(),
                    associated,
                    methods,
                    fieldwise_init: declaration.fieldwise_init,
                    transparent_wrapper: declaration.transparent_wrapper,
                }))
            }
            Self::Trait(declaration) => {
                let methods = declaration
                    .methods
                    .iter()
                    .map(|method| method.map_operands(map))
                    .collect();
                let comptime_members = declaration
                    .comptime_members
                    .iter()
                    .map(|member| CheckedTraitComptime {
                        name: member.name.clone(),
                        where_clauses: values(map, &member.where_clauses),
                    })
                    .collect();
                Self::Trait(Box::new(CheckedTrait {
                    name: declaration.name.clone(),
                    refines: declaration.refines.clone(),
                    methods,
                    comptime_members,
                }))
            }
            Self::Comptime {
                name,
                where_clauses,
                value,
                denotes,
                display,
            } => Self::Comptime {
                name: name.clone(),
                where_clauses: values(map, where_clauses),
                value: map.expression(*value),
                denotes: denotes.clone(),
                display: display.clone(),
            },
            Self::ComptimeIf {
                branches: arms,
                values,
                orelse,
            } => Self::ComptimeIf {
                branches: branches(map, arms),
                values: values.clone(),
                orelse: optional_block(map, orelse),
            },
            Self::If {
                branches: arms,
                orelse,
            } => Self::If {
                branches: branches(map, arms),
                orelse: optional_block(map, orelse),
            },
            Self::ComptimeFor {
                var,
                iter,
                body,
                iteration,
            } => Self::ComptimeFor {
                var: var.clone(),
                iter: map.expression(*iter),
                body: block(map, body),
                iteration: iteration.clone(),
            },
            Self::ComptimeAssert {
                cond,
                message,
                value,
                denotes,
                fails,
            } => Self::ComptimeAssert {
                cond: map.expression(*cond),
                message: message.map(|message| map.expression(message)),
                value: value.clone(),
                denotes: denotes.clone(),
                fails: *fails,
            },
            Self::While { cond, body, orelse } => Self::While {
                cond: cond.map_operands(map),
                body: block(map, body),
                orelse: optional_block(map, orelse),
            },
            Self::Guard { cond, orelse } => Self::Guard {
                cond: cond.map_operands(map),
                orelse: block(map, orelse),
            },
            Self::Match {
                anchor,
                cases: arms,
                emission,
            } => Self::Match {
                anchor: anchor.map(|anchor| map.statement(anchor)),
                cases: cases(map, arms),
                emission: emission.clone(),
            },
            Self::ComptimeMatch {
                anchor,
                cases: arms,
            } => Self::ComptimeMatch {
                anchor: anchor.map(|anchor| map.statement(anchor)),
                cases: cases(map, arms),
            },
            Self::For {
                var,
                binding,
                iter,
                body,
                orelse,
                protocol,
            } => Self::For {
                var: var.clone(),
                binding: *binding,
                iter: map.expression(*iter),
                body: block(map, body),
                orelse: optional_block(map, orelse),
                protocol: protocol.clone(),
            },
            Self::Return(value) => Self::Return(value.map(|value| map.expression(value))),
            Self::Raise { value, raised } => Self::Raise {
                value: map.expression(*value),
                raised: raised.clone(),
            },
            Self::Expr(value) => Self::Expr(map.expression(*value)),
            Self::With { items, body } => Self::With {
                items: items
                    .iter()
                    .map(|item| CheckedWithItem {
                        context: map.expression(item.context),
                        var: item.var.clone(),
                    })
                    .collect(),
                body: block(map, body),
            },
            Self::Try {
                body,
                handlers,
                orelse,
                finalbody,
                routes,
                reraise_conversion,
            } => Self::Try {
                body: block(map, body),
                handlers: handlers
                    .iter()
                    .map(|handler| CheckedExcept {
                        body: block(map, &handler.body),
                        ..handler.clone()
                    })
                    .collect(),
                orelse: optional_block(map, orelse),
                finalbody: optional_block(map, finalbody),
                routes: routes.clone(),
                reraise_conversion: reraise_conversion.clone(),
            },
            Self::Scope(body) => Self::Scope(block(map, body)),
            Self::Import { .. }
            | Self::FromImport { .. }
            | Self::Pass
            | Self::Break
            | Self::Continue => self.clone(),
        }
    }

    /// The statement kind's name, for diagnostics.
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::VarDecl { .. } => "VarDecl",
            Self::RefDecl { .. } => "RefDecl",
            Self::Assign { .. } => "Assign",
            Self::AugAssign { .. } => "AugAssign",
            Self::Destructure { .. } => "Destructure",
            Self::SetPlace { .. } => "SetPlace",
            Self::Def(_) => "Def",
            Self::Struct(_) => "Struct",
            Self::Trait(_) => "Trait",
            Self::Comptime { .. } => "Comptime",
            Self::ComptimeIf { .. } => "ComptimeIf",
            Self::ComptimeFor { .. } => "ComptimeFor",
            Self::ComptimeAssert { .. } => "ComptimeAssert",
            Self::ComptimeMatch { .. } => "ComptimeMatch",
            Self::If { .. } => "If",
            Self::Guard { .. } => "Guard",
            Self::While { .. } => "While",
            Self::Match { .. } => "Match",
            Self::For { .. } => "For",
            Self::Return(_) => "Return",
            Self::Raise { .. } => "Raise",
            Self::Import { .. } => "Import",
            Self::FromImport { .. } => "FromImport",
            Self::With { .. } => "With",
            Self::Try { .. } => "Try",
            Self::Scope(_) => "Scope",
            Self::Pass => "Pass",
            Self::Break => "Break",
            Self::Continue => "Continue",
            Self::Expr(_) => "Expr",
        }
    }
}

/// A checked `def`: its symbol and checked signature, its parameter
/// defaults and constraints as nodes, its body, and its captures.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedDef {
    pub name: String,
    /// The symbol it lowers to: signature-qualified when a module `def`'s
    /// name is overloaded; a nested `def`'s lifted name under the symbol
    /// of the body declaring it, which the check's last step gives it
    /// ([`CheckedProgram::collect_closure_uses`]).
    pub symbol: String,
    pub signature: CheckedSignature,
    pub params: Vec<CheckedFnParam>,
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    pub raises: bool,
    pub where_clauses: Vec<CheckedNodeId>,
    pub body: Vec<CheckedStmtId>,
    /// The explicit captures the check resolved in its enclosing scope, as
    /// upstream's closure op holds its captured values; default captures
    /// are found from its body's checked bindings.
    pub captures: Vec<CheckedCapture>,
    /// Whether it declares a capture list (`{...}`), for which upstream's
    /// `constructClosure` builds a closure storage struct.
    pub capture_list: bool,
    /// The storage struct its closure is, for a capture-list `def` or a
    /// capturing lambda that captures, as upstream's `liftClosure`
    /// declares it in the front end.
    pub storage: Option<CheckedClosureStorage>,
    /// The level its inline decorator names, as upstream's function op
    /// records it.
    pub inline: crate::declaration::InlineLevel,
    /// Whether it is `@unavailable`: a signature with no body to lower.
    pub unavailable: bool,
}

/// A declaration's checked signature, as the check recorded it at the
/// declaration's sites: as upstream's function op holds its resolved
/// function type and its parameter list.
///
/// A type is absent where the check recorded none, which lowering reports
/// as a broken invariant.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CheckedSignature {
    /// Its own compile-time parameters, its [`GenericSite`] row: the whole
    /// declared list, its origin binders in place. A call binds
    /// [`Self::argument_binders`] by position.
    pub parameters: Vec<mojito_types::types::ParamDecl>,
    /// Each declared parameter's checked type, in declaration order (the
    /// receiver excluded), aligned with the declaration's parameters.
    pub params: Vec<Option<Ty>>,
    /// Aligned with `params`: the type each default solves the binders its
    /// parameter's type names to, where it solves any
    /// ([`AnnotationSite::FunctionParamDefault`]).
    pub defaults: Vec<Option<Ty>>,
    pub result: Option<Ty>,
    pub effect: Option<DeclarationEffect>,
    /// A method's receiver type where argument 0 declares one other than
    /// `Self`: a custom receiver's (`@__allow_legacy_custom_self_type`) or
    /// a refined `out self`'s (`out self: Scalar[target_dtype]`); `None`
    /// for `Self` and for a free function.
    pub receiver: Option<Ty>,
}

impl CheckedSignature {
    /// The parameters a call binds by position
    /// ([`mojito_types::types::ParamDecl::argument_binders`]): a call
    /// infers the origins from places.
    pub fn argument_binders(&self) -> impl Iterator<Item = &mojito_types::types::ParamDecl> {
        mojito_types::types::ParamDecl::argument_binders(&self.parameters)
    }

    /// The checked type of the declared parameter at `index`.
    pub fn param(&self, index: usize) -> Option<&Ty> {
        self.params.get(index)?.as_ref()
    }

    /// The type the default of the declared parameter at `index` is
    /// evaluated at: the type it solves the parameter's binders to, else
    /// the parameter's own.
    pub fn default_param(&self, index: usize) -> Option<&Ty> {
        self.defaults
            .get(index)
            .and_then(Option::as_ref)
            .or_else(|| self.param(index))
    }
}

/// A function parameter whose default is a node; its type is its
/// declaration's [`CheckedSignature`]'s.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedFnParam {
    pub name: String,
    pub default: Option<CheckedNodeId>,
    pub kind: ParamKind,
    pub convention: Option<ArgConvention>,
}

impl mojito_ast::ast::DeclaredParam for CheckedFnParam {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> ParamKind {
        self.kind
    }

    fn convention(&self) -> Option<ArgConvention> {
        self.convention
    }

    fn has_default(&self) -> bool {
        self.default.is_some()
    }
}

/// A checked `struct`: its members, with their bodies and constraints as
/// nodes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedStruct {
    pub name: String,
    pub conforms: Vec<String>,
    pub conformance_conditions: Vec<(String, CheckedNodeId)>,
    pub where_clauses: Vec<CheckedNodeId>,
    pub fields: Vec<CheckedField>,
    pub associated: Vec<CheckedStructComptime>,
    pub methods: Vec<CheckedMethod>,
    pub fieldwise_init: bool,
    /// Whether the struct carries `@__transparent_wrapper`
    /// ([`crate::declaration::StructDeclaration::transparent_wrapper`]).
    #[serde(default)]
    pub transparent_wrapper: bool,
}

/// A struct's stored field: its name and checked type.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedField {
    pub name: String,
    /// Absent where the check recorded none.
    pub ty: Option<Ty>,
    /// The convention of the field's parameter in the struct's synthesized
    /// fieldwise `__init__` ([`ConformanceFacts::fieldwise_conventions`]);
    /// absent for a read, and for a struct with no such constructor.
    pub fieldwise_convention: Option<ArgConvention>,
}

/// A struct's associated `comptime` member.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedStructComptime {
    pub name: String,
    pub where_clauses: Vec<CheckedNodeId>,
    pub value: CheckedNodeId,
}

/// A struct method: its registered name, symbol, and checked signature,
/// with its body as statement nodes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedMethod {
    pub name: String,
    /// The name it is registered and counted under: a copy or move
    /// constructor's lifecycle name, as
    /// [`mojito_symbol::symbol::lifecycle_method_name`] names its syntax.
    pub registered: String,
    /// The symbol it lowers to: signature-qualified when overloaded.
    pub symbol: String,
    pub signature: CheckedSignature,
    pub has_self: bool,
    pub self_convention: Option<ArgConvention>,
    pub params: Vec<CheckedFnParam>,
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    pub raises: bool,
    pub where_clauses: Vec<CheckedNodeId>,
    pub body: Vec<CheckedStmtId>,
    pub provenance: MethodProvenance,
    /// The level its inline decorator names.
    pub inline: crate::declaration::InlineLevel,
}

impl CheckedMethod {
    /// The method with each node it names replaced by `map`'s, in the
    /// order its nodes are built: its parameters' defaults, its
    /// constraints, its body.
    fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        let params = map_params(map, &self.params);
        let where_clauses = self
            .where_clauses
            .iter()
            .map(|clause| map.expression(*clause))
            .collect();
        Self {
            params,
            where_clauses,
            body: self
                .body
                .iter()
                .map(|statement| map.statement(*statement))
                .collect(),
            ..self.clone()
        }
    }
}

/// A checked `trait`: its requirements, a default's body as statement
/// nodes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedTrait {
    pub name: String,
    pub refines: Vec<String>,
    pub methods: Vec<CheckedTraitMethod>,
    pub comptime_members: Vec<CheckedTraitComptime>,
}

/// A trait method requirement, and its default's member node when it has
/// one.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedTraitMethod {
    pub name: String,
    /// The trait function it declares (`Trait.method`, or an overload's
    /// symbol), as upstream names every trait function: a default's member
    /// lowers to it, and a requirement's parameter defaults lift under it.
    pub symbol: String,
    /// Its checked signature at its trait's method sites, as upstream's
    /// trait declares each requirement's function type: over the abstract
    /// `Self` for a requirement, over the trait's `_Self` binder (the one
    /// its receiver binds) for a default.
    pub signature: CheckedSignature,
    pub self_convention: Option<ArgConvention>,
    pub params: Vec<CheckedFnParam>,
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    pub raises: bool,
    pub where_clauses: Vec<CheckedNodeId>,
    /// Its default, its trait's member ([`CheckedProgram::trait_members`]),
    /// when the method declares one, as upstream's trait holds its member
    /// function.
    pub default: Option<CheckedTraitDefault>,
}

impl CheckedTraitMethod {
    /// The method with each node it names replaced by `map`'s, in the
    /// order its nodes are built: its parameters' defaults, its
    /// constraints, its default's body.
    fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        let params = map_params(map, &self.params);
        let where_clauses = self
            .where_clauses
            .iter()
            .map(|clause| map.expression(*clause))
            .collect();
        Self {
            params,
            where_clauses,
            default: self.default.as_ref().map(|default| CheckedTraitDefault {
                body: default
                    .body
                    .iter()
                    .map(|statement| map.statement(*statement))
                    .collect(),
                ..default.clone()
            }),
            ..self.clone()
        }
    }
}

/// A trait default as its trait's method: its body; its signature and
/// symbol are its method's.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedTraitDefault {
    pub body: Vec<CheckedStmtId>,
    /// The level its inline decorator names.
    pub inline: crate::declaration::InlineLevel,
}

/// A trait's `comptime` member requirement.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedTraitComptime {
    pub name: String,
    pub where_clauses: Vec<CheckedNodeId>,
}

/// One `except` clause of a checked `try`, `lit.try`'s except region:
/// the name it binds the caught error to, that binding's owner, the type
/// of its error slot, and its handler body.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedExcept {
    pub name: Option<String>,
    pub binding: Option<mojito_types::origin::OwnerId>,
    pub error_ty: Option<Ty>,
    pub body: Vec<CheckedStmtId>,
}

/// The handler a raise of `raised`, its type before conversion, enters.
///
/// A `try` with several `except` clauses routes each raise to the first
/// handler whose type it converts to, as upstream's
/// `finalizeErrorSlotsForHandler` stamps each raise site with its index.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedRaiseRoute {
    pub raised: Ty,
    pub handler: u32,
}

/// What the check decided about a handling `try` statement: its clauses,
/// in source order, and the routes of its raises ([`CheckedStmtOp::Try`]).
#[derive(Debug, Clone, Default)]
pub struct TryHandling {
    pub handlers: Vec<HandlerFacts>,
    pub routes: Vec<CheckedRaiseRoute>,
}

/// What the check decided about one `except` clause: the name it binds
/// (`None` for a bare `except NAME:` that names a struct), that binding's
/// owner, and the type of its error slot.
#[derive(Debug, Clone)]
pub struct HandlerFacts {
    pub name: Option<String>,
    pub binding: Option<mojito_types::origin::OwnerId>,
    pub error_ty: Ty,
}

/// One `with` item: its context as a node.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedWithItem {
    pub context: CheckedNodeId,
    pub var: Option<String>,
}

/// An `if`/`elif`/`while` condition: a boolean node, or a `case` test of a
/// value's node by a pattern.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedCondition {
    Expr(CheckedNodeId),
    /// `case pattern = value`: the value's node, the anchor declaring the
    /// hidden subject the check synthesized over it, and the pattern's
    /// commands and path reads, as a `match` case's; a failed test takes
    /// the branch's else path.
    Case {
        pattern: CheckedPattern,
        value: CheckedNodeId,
        anchor: Option<CheckedStmtId>,
        commands: Vec<CheckedCommand>,
        reads: Vec<CheckedPathRead>,
    },
}

impl CheckedCondition {
    /// The boolean node of an expression condition.
    pub const fn boolean(&self) -> Option<CheckedNodeId> {
        match self {
            Self::Expr(value) => Some(*value),
            Self::Case { .. } => None,
        }
    }

    /// The condition's nodes in checked order: the value, then a
    /// pattern's embedded expressions, then its commands'.
    pub fn expressions(&self) -> Vec<CheckedNodeId> {
        match self {
            Self::Expr(value) => vec![*value],
            Self::Case {
                pattern,
                value,
                commands,
                ..
            } => std::iter::once(*value)
                .chain(pattern.expressions())
                .chain(commands.iter().flat_map(CheckedCommand::expressions))
                .collect(),
        }
    }

    /// The statements a pattern condition runs: its anchor and its
    /// commands' element reads and bindings, each a statement of its own.
    pub fn statements(&self) -> Vec<&[CheckedStmtId]> {
        match self {
            Self::Expr(_) => Vec::new(),
            Self::Case {
                anchor,
                commands,
                reads,
                ..
            } => anchor
                .iter()
                .map(std::slice::from_ref)
                .chain(reads.iter().map(CheckedPathRead::statement))
                .chain(commands.iter().flat_map(CheckedCommand::statements))
                .collect(),
        }
    }

    pub(crate) fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        match self {
            Self::Expr(value) => Self::Expr(map.expression(*value)),
            Self::Case {
                pattern,
                value,
                anchor,
                commands,
                reads,
            } => {
                let value = map.expression(*value);
                let pattern = pattern.map_operands(map);
                let anchor = anchor.map(|anchor| map.statement(anchor));
                let reads = reads.iter().map(|read| read.map_operands(map)).collect();
                Self::Case {
                    pattern,
                    value,
                    anchor,
                    commands: commands
                        .iter()
                        .map(|command| command.map_operands(map))
                        .collect(),
                    reads,
                }
            }
        }
    }
}

/// One `case` arm of a `match`: its pattern, the commands the check
/// compiled it to and the path reads they make, its guard, and its body.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedMatchCase {
    pub pattern: CheckedPattern,
    /// The case's command list in pattern order, as upstream's: each test,
    /// which advances to the next case when it fails, and each binding,
    /// whose declaration is made once every test has passed. A `comptime
    /// match` case's is its bindings alone.
    pub commands: Vec<CheckedCommand>,
    /// The case's path reads (sequence elements, enum payloads), which its
    /// commands name by index: each is made when the first command needing
    /// its path runs, as upstream's per-path values are.
    pub reads: Vec<CheckedPathRead>,
    pub guard: Option<CheckedNodeId>,
    /// A `comptime match` case's compile-time condition: the conjunction of
    /// its tests and its guard, recorded as a `comptime if` condition is;
    /// none for a runtime case and for one that always matches.
    pub condition: Option<CheckedNodeId>,
    /// The `Bool` parameter value of `condition`, the `i1` attribute
    /// upstream's `hlcf.comptime.if` takes for the case: none when the case
    /// has no compile-time condition or the check recorded no value for it.
    pub condition_value: Option<mojito_types::param_expr::ParamExpr>,
    pub body: Vec<CheckedStmtId>,
    /// Whether earlier cases cover every value the case matches: it is
    /// checked, and sealed unreached, as upstream's `hlcf.unreachable`.
    pub unreachable: bool,
}

impl CheckedMatchCase {
    /// The arm's nodes in checked order: the pattern's, the tests', the
    /// guard, then the compile-time condition.
    pub fn expressions(&self) -> Vec<CheckedNodeId> {
        self.pattern
            .expressions()
            .into_iter()
            .chain(self.commands.iter().flat_map(CheckedCommand::expressions))
            .chain(self.guard)
            .chain(self.condition)
            .collect()
    }

    /// The statements the case runs before its body (path reads, enum
    /// discriminants, and bindings), each a statement of its own.
    pub fn statements(&self) -> Vec<&[CheckedStmtId]> {
        self.reads
            .iter()
            .map(CheckedPathRead::statement)
            .chain(self.commands.iter().flat_map(CheckedCommand::statements))
            .collect()
    }

    /// The case with each node it names replaced by `map`'s, in the order
    /// the case's nodes are built: the pattern's, the reads', the
    /// commands', the guard, the condition, then the body.
    fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        let pattern = self.pattern.map_operands(map);
        let reads = self
            .reads
            .iter()
            .map(|read| read.map_operands(map))
            .collect();
        let commands = self
            .commands
            .iter()
            .map(|command| command.map_operands(map))
            .collect();
        let guard = self.guard.map(|guard| map.expression(guard));
        let condition = self.condition.map(|condition| map.expression(condition));
        let body = self
            .body
            .iter()
            .map(|statement| map.statement(*statement))
            .collect();
        Self {
            pattern,
            commands,
            reads,
            guard,
            condition,
            condition_value: self.condition_value.clone(),
            body,
            unreachable: self.unreachable,
        }
    }
}

/// One path read of a case: the match-wide id of the path it reads, and
/// the declaration the check synthesized for it.
///
/// The declaration is `ref $elem<id> = parent[i]` or `ref $elem<id> =
/// parent._unsafe_get_union_payload[case]()` over a reference result, and
/// `var $elem<id> = parent[i]` over an owned one; later reads of the path
/// name it, as upstream's `PatternEmitState::getPathValue` memoizes it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedPathRead {
    pub path: u32,
    pub declaration: CheckedStmtId,
}

impl CheckedPathRead {
    /// The read's declaration, a statement of its own.
    pub const fn statement(&self) -> &[CheckedStmtId] {
        std::slice::from_ref(&self.declaration)
    }

    fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        Self {
            path: self.path,
            declaration: map.statement(self.declaration),
        }
    }
}

/// One step of a case's program, as upstream's `PatternCommand`, with the
/// chain of the case's path reads (indices into
/// [`CheckedMatchCase::reads`], outermost first) its path needs.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedCommand {
    /// Compare the subject through the `__eq__` the check selected: the
    /// node of the comparison it synthesized (`$match<id> == value`), whose
    /// `Bool` selects; `False` advances to the next case.
    Equal {
        test: CheckedNodeId,
        reads: Vec<u32>,
    },
    /// Test a sequence pattern's subject length: the node of the call the
    /// check synthesized to `std.builtin._stubs.list_length_matches`
    /// (`list_length_matches($match<id>, arity, True)`), whose `Bool`
    /// selects; `False` advances to the next case before any element is
    /// read.
    ListLength {
        test: CheckedNodeId,
        reads: Vec<u32>,
    },
    /// Test an enum-like subject's case, as upstream's `EnumTag` on the
    /// path: the declaration of the discriminant the check synthesized
    /// (`var $tag<id> = $match<id>._get_sum_discriminant()`), then the
    /// node of its comparison (`$tag<id> == case`), whose `Bool` selects.
    EnumTag {
        tag: CheckedStmtId,
        test: CheckedNodeId,
        case: usize,
        reads: Vec<u32>,
    },
    /// Bind a name to the subject: the declaration the check synthesized
    /// for it (`ref name = $match<id>`, `var name = $match<id>`), or the
    /// assignment a later `|` alternative makes to the first's binding.
    Bind {
        declaration: CheckedStmtId,
        reads: Vec<u32>,
    },
    /// Take an owned rvalue tuple subject apart once its case has matched,
    /// as upstream's `getConsumedBindingValues` does for an unguarded case
    /// whose bindings are all `var`: the declaration the check synthesized
    /// (`var ($own<id>_0, _, ...) = $match<id>^`) takes each element out of
    /// the subject through `TupleNode::getConsumedElements`'s plan, into a
    /// hidden owner when a binding is under it and destroyed otherwise.
    /// It runs first among the case's bindings, each of which then reads
    /// its element's owner: a whole element moves (`var x =
    /// $own<id>_0^`), and anything under one is copied out of it.
    Consume { declaration: CheckedStmtId },
    /// The alternatives of a `|` pattern, each a command list of its own
    /// that reads what it needs afresh, from the reads made before the
    /// `|`: the first whose tests all pass selects, and the case advances
    /// when none does.
    Alternatives(Vec<Vec<Self>>),
}

impl CheckedCommand {
    /// The command's expression nodes in checked order, alternatives'
    /// included.
    pub fn expressions(&self) -> Vec<CheckedNodeId> {
        match self {
            Self::Equal { test, .. }
            | Self::ListLength { test, .. }
            | Self::EnumTag { test, .. } => {
                vec![*test]
            }
            Self::Bind { .. } | Self::Consume { .. } => Vec::new(),
            Self::Alternatives(alternatives) => alternatives
                .iter()
                .flatten()
                .flat_map(Self::expressions)
                .collect(),
        }
    }

    /// The statements the command runs (discriminants and bindings),
    /// alternatives' included.
    pub fn statements(&self) -> Vec<&[CheckedStmtId]> {
        match self {
            Self::Bind { declaration, .. }
            | Self::Consume { declaration }
            | Self::EnumTag {
                tag: declaration, ..
            } => {
                vec![std::slice::from_ref(declaration)]
            }
            Self::Equal { .. } | Self::ListLength { .. } => Vec::new(),
            Self::Alternatives(alternatives) => alternatives
                .iter()
                .flatten()
                .flat_map(Self::statements)
                .collect(),
        }
    }

    /// The chain of path reads the command's path needs; a `|`'s
    /// alternatives make their own.
    pub fn reads(&self) -> &[u32] {
        match self {
            Self::Equal { reads, .. }
            | Self::ListLength { reads, .. }
            | Self::EnumTag { reads, .. }
            | Self::Bind { reads, .. } => reads,
            Self::Consume { .. } | Self::Alternatives(_) => &[],
        }
    }

    /// The node of the command's `Bool` test: an equality, a length test,
    /// or an enum case's; none for a binding or a `|`.
    pub const fn test(&self) -> Option<CheckedNodeId> {
        match self {
            Self::Equal { test, .. }
            | Self::ListLength { test, .. }
            | Self::EnumTag { test, .. } => Some(*test),
            Self::Bind { .. } | Self::Consume { .. } | Self::Alternatives(_) => None,
        }
    }

    /// Whether the command is a binding (or the case's consuming
    /// destructure, which its bindings follow), which cannot fail.
    pub const fn is_bind(&self) -> bool {
        matches!(self, Self::Bind { .. } | Self::Consume { .. })
    }

    fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        match self {
            Self::Equal { test, reads } => Self::Equal {
                test: map.expression(*test),
                reads: reads.clone(),
            },
            Self::ListLength { test, reads } => Self::ListLength {
                test: map.expression(*test),
                reads: reads.clone(),
            },
            Self::EnumTag {
                tag,
                test,
                case,
                reads,
            } => Self::EnumTag {
                tag: map.statement(*tag),
                test: map.expression(*test),
                case: *case,
                reads: reads.clone(),
            },
            Self::Bind { declaration, reads } => Self::Bind {
                declaration: map.statement(*declaration),
                reads: reads.clone(),
            },
            Self::Consume { declaration } => Self::Consume {
                declaration: map.statement(*declaration),
            },
            Self::Alternatives(alternatives) => Self::Alternatives(
                alternatives
                    .iter()
                    .map(|commands| {
                        commands
                            .iter()
                            .map(|command| command.map_operands(map))
                            .collect()
                    })
                    .collect(),
            ),
        }
    }
}

/// How one list of a `match`'s case entries is emitted, upstream's
/// `emitCases`.
///
/// The arms are each a case tested alone or a cluster of neighboring
/// cases sharing a leading test; `concluding` says whether some entry of
/// the list concludes it, so that nothing falls through.
///
/// A list holding one case whose commands all bind is emitted inline, one
/// holding a single cluster as that cluster's `hlcf.if`, and any other as
/// an `hlcf.match` with one case region per arm.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct MatchEmission {
    pub arms: Vec<EmittedArm>,
    pub concluding: bool,
}

/// One arm of a [`MatchEmission`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum EmittedArm {
    Case(ResidualCase),
    Cluster(CaseCluster),
}

/// One case entry as a list emits it: the case and the commands it still
/// runs, in order.
///
/// `case` indexes the statement's cases and `commands` that case's command
/// list. A cluster's member runs the residual of its commands: the shared
/// leading test dropped and the tests that remain ahead of the bindings, as
/// upstream's `internResidualCommandList`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ResidualCase {
    pub case: usize,
    pub commands: Vec<usize>,
}

/// Neighboring cases whose first command tests one path for a literal or
/// an enum case, upstream's `emitCaseCluster`.
///
/// The leading value is read once, its discriminant too for an enum, then
/// one `hlcf.if` arm per distinct literal spelling or case index, in that
/// order, runs its members' residuals, and the else arm runs the trailing
/// complement, when there is one.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CaseCluster {
    /// The first tested member's leading command, whose path value (and
    /// discriminant) the arms compare.
    pub tested: CommandRef,
    pub groups: Vec<ClusterGroup>,
    /// The trailing members that need no test of their own: a case that
    /// always matches, or the members a concluding case's key closes.
    pub complement: Option<MatchEmission>,
    /// Whether some member concludes the cluster: the else arm, absent a
    /// complement, is never reached, nor is the code after the `hlcf.if`.
    pub concluding: bool,
}

/// One arm of a [`CaseCluster`]: its first member's leading test, and its
/// members' residuals.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClusterGroup {
    pub test: CommandRef,
    pub residuals: MatchEmission,
}

/// One command of one case: indices into the statement's cases and that
/// case's command list.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct CommandRef {
    pub case: usize,
    pub command: usize,
}

/// The check's plan for one `match`, recorded at the statement.
///
/// It holds the declaration anchoring the subject, each case's commands
/// and path reads, how the cases are emitted, and whether the cases cover
/// every value of the subject, so that nothing falls through. A `comptime
/// match`'s plan also holds each case's compile-time condition. Each
/// operand is the emitted node the check made for it, as upstream's
/// `PatternCommand`s hold values.
#[derive(Debug, Clone)]
pub struct MatchPlan {
    /// `ref $match<id> = subject` or `var $match<id> = subject`; for a
    /// `comptime match`, `comptime $match<id> = subject`, or none when the
    /// subject is a compile-time name the cases read directly.
    pub anchor: Option<CheckedStmtId>,
    /// Per case, its command list; a `comptime match` case's is its
    /// bindings alone (`comptime name = path`), its tests being its
    /// condition.
    pub cases: Vec<Vec<CheckedCommand>>,
    /// Per case, its path reads, which its commands name by index.
    pub reads: Vec<Vec<CheckedPathRead>>,
    /// How a runtime `match`'s cases are emitted; empty for a `comptime
    /// match` and a `case` condition.
    pub emission: MatchEmission,
    /// Per `comptime match` case, the conjunction of its tests and its
    /// guard, a compile-time `Bool` (none when the case always matches);
    /// empty for a runtime `match`.
    pub conditions: Vec<Option<CheckedNodeId>>,
    pub concluded: bool,
    /// Per case, whether earlier cases cover every value it matches, so
    /// that it is never reached (empty for a `case` condition).
    pub unreachable: Vec<bool>,
}

impl MatchPlan {
    /// The plan with every node it names replaced through `map`.
    #[must_use]
    pub fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        Self {
            anchor: self.anchor.map(|anchor| map.statement(anchor)),
            cases: self
                .cases
                .iter()
                .map(|commands| {
                    commands
                        .iter()
                        .map(|command| command.map_operands(map))
                        .collect()
                })
                .collect(),
            reads: self
                .reads
                .iter()
                .map(|reads| reads.iter().map(|read| read.map_operands(map)).collect())
                .collect(),
            emission: self.emission.clone(),
            conditions: self
                .conditions
                .iter()
                .map(|condition| condition.map(|condition| map.expression(condition)))
                .collect(),
            concluded: self.concluded,
            unreachable: self.unreachable.clone(),
        }
    }
}

/// A nonfatal diagnostic the check recorded at a source location: the
/// program still compiles and runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub message: String,
    pub span: SourceSpan,
}

/// A checked `case` pattern: the source pattern
/// ([`MatchPattern`](mojito_ast::ast::MatchPattern)) with each embedded
/// expression replaced by its node.
///
/// The names it binds are definitions the pattern facts of the statement
/// describe, not nodes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedPattern {
    pub kind: CheckedPatternKind,
    pub span: Span,
    #[serde(with = "mojito_common::token::node_syntax")]
    pub syntax_id: SyntaxId,
}

impl CheckedPattern {
    /// The pattern's nodes in checked order.
    pub fn expressions(&self) -> Vec<CheckedNodeId> {
        let mut out = Vec::new();
        self.collect_expressions(&mut out);
        out
    }

    fn collect_expressions(&self, out: &mut Vec<CheckedNodeId>) {
        match &self.kind {
            CheckedPatternKind::Literal(value)
            | CheckedPatternKind::Equal(value)
            | CheckedPatternKind::Head(value) => out.push(*value),
            CheckedPatternKind::As { pattern, .. } => pattern.collect_expressions(out),
            CheckedPatternKind::Tuple(items) | CheckedPatternKind::Or(items) => {
                for item in items {
                    item.collect_expressions(out);
                }
            }
            CheckedPatternKind::Sequence(items) => {
                for item in items {
                    item.pattern().collect_expressions(out);
                }
            }
            CheckedPatternKind::Call { head, args, kwargs } => {
                out.push(*head);
                for pattern in args {
                    pattern.collect_expressions(out);
                }
                for (_, pattern) in kwargs {
                    pattern.collect_expressions(out);
                }
            }
            CheckedPatternKind::Fields(fields) => {
                for (_, pattern) in fields {
                    pattern.collect_expressions(out);
                }
            }
            CheckedPatternKind::Wildcard | CheckedPatternKind::Bind { .. } => {}
        }
    }

    pub(crate) fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        let kind = match &self.kind {
            CheckedPatternKind::Wildcard => CheckedPatternKind::Wildcard,
            CheckedPatternKind::Bind { name, mode } => CheckedPatternKind::Bind {
                name: name.clone(),
                mode: *mode,
            },
            CheckedPatternKind::Literal(value) => {
                CheckedPatternKind::Literal(map.expression(*value))
            }
            CheckedPatternKind::Equal(value) => CheckedPatternKind::Equal(map.expression(*value)),
            CheckedPatternKind::Head(value) => CheckedPatternKind::Head(map.expression(*value)),
            CheckedPatternKind::Tuple(items) => {
                CheckedPatternKind::Tuple(items.iter().map(|item| item.map_operands(map)).collect())
            }
            CheckedPatternKind::Or(items) => {
                CheckedPatternKind::Or(items.iter().map(|item| item.map_operands(map)).collect())
            }
            CheckedPatternKind::Sequence(items) => CheckedPatternKind::Sequence(
                items
                    .iter()
                    .map(|item| match item {
                        CheckedSequencePattern::Element(pattern) => {
                            CheckedSequencePattern::Element(pattern.map_operands(map))
                        }
                        CheckedSequencePattern::Star(pattern) => {
                            CheckedSequencePattern::Star(pattern.map_operands(map))
                        }
                    })
                    .collect(),
            ),
            CheckedPatternKind::Call { head, args, kwargs } => CheckedPatternKind::Call {
                head: map.expression(*head),
                args: args.iter().map(|item| item.map_operands(map)).collect(),
                kwargs: kwargs
                    .iter()
                    .map(|(name, pattern)| (name.clone(), pattern.map_operands(map)))
                    .collect(),
            },
            CheckedPatternKind::Fields(fields) => CheckedPatternKind::Fields(
                fields
                    .iter()
                    .map(|(name, pattern)| (name.clone(), pattern.map_operands(map)))
                    .collect(),
            ),
            CheckedPatternKind::As { pattern, name } => CheckedPatternKind::As {
                pattern: Box::new(pattern.map_operands(map)),
                name: name.clone(),
            },
        };
        Self {
            kind,
            span: self.span,
            syntax_id: self.syntax_id,
        }
    }
}

/// The forms of a [`CheckedPattern`], one per
/// [`MatchPatternKind`](mojito_ast::ast::MatchPatternKind).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedPatternKind {
    Wildcard,
    Bind {
        name: String,
        mode: BindingMode,
    },
    Literal(CheckedNodeId),
    Equal(CheckedNodeId),
    Tuple(Vec<CheckedPattern>),
    Sequence(Vec<CheckedSequencePattern>),
    Call {
        head: CheckedNodeId,
        args: Vec<CheckedPattern>,
        kwargs: Vec<(String, CheckedPattern)>,
    },
    Head(CheckedNodeId),
    Fields(Vec<(String, CheckedPattern)>),
    Or(Vec<CheckedPattern>),
    As {
        pattern: Box<CheckedPattern>,
        name: String,
    },
}

/// One element of a checked sequence pattern.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedSequencePattern {
    Element(CheckedPattern),
    Star(CheckedPattern),
}

impl CheckedSequencePattern {
    pub const fn pattern(&self) -> &CheckedPattern {
        match self {
            Self::Element(pattern) | Self::Star(pattern) => pattern,
        }
    }
}

/// A checked destructuring target: the source target
/// ([`DestructureTarget`](mojito_ast::ast::DestructureTarget)) with each
/// place replaced by its node.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedTarget {
    pub kind: CheckedTargetKind,
    pub span: Span,
    #[serde(with = "mojito_common::token::node_syntax")]
    pub syntax_id: SyntaxId,
}

impl CheckedTarget {
    /// The target's place nodes in checked order.
    pub fn expressions(&self) -> Vec<CheckedNodeId> {
        let mut out = Vec::new();
        self.collect_expressions(&mut out);
        out
    }

    fn collect_expressions(&self, out: &mut Vec<CheckedNodeId>) {
        match &self.kind {
            CheckedTargetKind::Place(place) => out.push(*place),
            CheckedTargetKind::Tuple(items) => {
                for item in items {
                    item.collect_expressions(out);
                }
            }
            CheckedTargetKind::Sequence(items) => {
                for item in items {
                    match item {
                        CheckedSequenceTarget::Element(target)
                        | CheckedSequenceTarget::Star(target) => target.collect_expressions(out),
                    }
                }
            }
            CheckedTargetKind::Discard | CheckedTargetKind::Declare { .. } => {}
        }
    }

    /// The names the target declares, in source order.
    pub fn declared_names(&self) -> Vec<&str> {
        self.declared_bindings()
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }

    /// The names the target declares, each with its binding, in source order.
    pub fn declared_bindings(&self) -> Vec<(&str, Option<OwnerId>)> {
        let mut out = Vec::new();
        self.collect_declared(&mut out);
        out
    }

    fn collect_declared<'a>(&'a self, out: &mut Vec<(&'a str, Option<OwnerId>)>) {
        match &self.kind {
            CheckedTargetKind::Declare { name, binding, .. } => out.push((name, *binding)),
            CheckedTargetKind::Tuple(items) => {
                for item in items {
                    item.collect_declared(out);
                }
            }
            CheckedTargetKind::Sequence(items) => {
                for item in items {
                    match item {
                        CheckedSequenceTarget::Element(target)
                        | CheckedSequenceTarget::Star(target) => target.collect_declared(out),
                    }
                }
            }
            CheckedTargetKind::Discard | CheckedTargetKind::Place(_) => {}
        }
    }

    pub(crate) fn map_operands(&self, map: &mut dyn NodeMap) -> Self {
        let kind = match &self.kind {
            CheckedTargetKind::Discard => CheckedTargetKind::Discard,
            CheckedTargetKind::Declare {
                name,
                mode,
                binding,
                binding_ty,
            } => CheckedTargetKind::Declare {
                name: name.clone(),
                mode: *mode,
                binding: *binding,
                binding_ty: binding_ty.clone(),
            },
            CheckedTargetKind::Place(place) => CheckedTargetKind::Place(map.expression(*place)),
            CheckedTargetKind::Tuple(items) => {
                CheckedTargetKind::Tuple(items.iter().map(|item| item.map_operands(map)).collect())
            }
            CheckedTargetKind::Sequence(items) => CheckedTargetKind::Sequence(
                items
                    .iter()
                    .map(|item| match item {
                        CheckedSequenceTarget::Element(target) => {
                            CheckedSequenceTarget::Element(target.map_operands(map))
                        }
                        CheckedSequenceTarget::Star(target) => {
                            CheckedSequenceTarget::Star(target.map_operands(map))
                        }
                    })
                    .collect(),
            ),
        };
        Self {
            kind,
            span: self.span,
            syntax_id: self.syntax_id,
        }
    }
}

/// The forms of a [`CheckedTarget`], one per
/// [`DestructureTargetKind`](mojito_ast::ast::DestructureTargetKind).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedTargetKind {
    Discard,
    /// A declared leaf: the binding the check introduced for it and that
    /// binding's storage type (a `ref` leaf's is a reference type).
    Declare {
        name: String,
        mode: BindingMode,
        binding: Option<mojito_types::origin::OwnerId>,
        binding_ty: Option<Ty>,
    },
    Place(CheckedNodeId),
    Tuple(Vec<CheckedTarget>),
    Sequence(Vec<CheckedSequenceTarget>),
}

/// One element of a checked sequence target.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum CheckedSequenceTarget {
    Element(CheckedTarget),
    Star(CheckedTarget),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedComprehensionBinding {
    pub name: String,
    pub owner: mojito_types::origin::OwnerId,
    pub ty: Ty,
    pub plan: CheckedIterationBinding,
    /// Whether this binding's storage is droppable in the checked constraint
    /// environment at its introduction site. Conditional generic conformances
    /// cannot be reconstructed from the nominal type after checking.
    pub deinitable: bool,
}

/// The storage struct of a capture-list closure, as the check derived it
/// from the closure's captures: one field per capture, in capture order,
/// and the conformances upstream's `liftClosure` gives it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedClosureStorage {
    /// The struct's symbol, `<lifted>$__storage` as upstream's
    /// `ClosureEmitter` names `fn::__storage`, which the check's last step
    /// names with its closure ([`CheckedProgram::collect_closure_uses`]).
    pub name: String,
    pub fields: Vec<CheckedStorageField>,
    /// The captured origin each reference field's origin parameter is
    /// applied to at the closure's value, in field order, as upstream's
    /// `emitClosureInstance` applies the promoted origins.
    pub origin_arguments: Vec<mojito_types::origin::Origin>,
    /// The closure trait the struct conforms to, as upstream's
    /// `emitClosure` declares the conformance: the closure's function
    /// type, its captures a `Capturing` environment.
    pub contract: Ty,
    /// The closure's positional collector (`*args`), whose name and
    /// declared convention its function type does not spell, as the
    /// storage's `__call__` declares them. `None` without one.
    pub collector: Option<CheckedCollector>,
    /// Whether a call of the body may write the storage: it owns a field,
    /// or a field is a mutable reference.
    pub writes: bool,
    /// Whether every moved capture's type is copyable, upstream's
    /// `allCopyable`.
    pub copyable: bool,
    /// How it passes, as upstream's `emitClosure` meets its captures'
    /// passabilities, a reference capture contributing its referent's.
    pub passability: StoragePassability,
    /// The enclosing binders its closure names, which the check's last
    /// step records ([`CheckedProgram::collect_closure_uses`]). `None`
    /// where it recorded none: a closure whose fields name a binder no
    /// enclosing declaration binds, or one no lowering unit reaches, which
    /// lowering reports as a broken invariant.
    pub uses: Option<CheckedClosureUses>,
    /// Whether its `__call__` witness passes each parameter of the
    /// closure's method, its receiver and any `out` result aside, by
    /// address: a `mut` or `ref` one, and a `read` one of a type not
    /// proven register-passable as declared
    /// ([`CheckedArgumentConvention::by_address`]); a collector forwards
    /// whole.
    #[serde(default)]
    pub parameters_by_address: Vec<bool>,
}

impl CheckedClosureStorage {
    /// Whether it is register-passable: a call passes it by value.
    pub fn register_passable(&self) -> bool {
        self.passability != StoragePassability::MemoryOnly
    }

    /// Whether it is trivially register-passable.
    pub fn trivially_register_passable(&self) -> bool {
        self.passability == StoragePassability::TriviallyRegisterPassable
    }

    /// The origin parameter each reference field refers through, as the
    /// struct `owner` declares it after `leading` parameters, in field
    /// order: upstream's `outlineAndPromoteOrigins` promotes each captured
    /// origin to one, its mutability fixed by the field's.
    pub fn origin_parameters(
        &self,
        owner: &str,
        leading: usize,
    ) -> Vec<mojito_types::types::ParamDecl> {
        self.fields
            .iter()
            .filter_map(|field| Some((field, field.reference.as_ref()?)))
            .map(|(field, reference)| {
                let position = leading + reference.origin.0 as usize;
                mojito_types::types::ParamDecl::Origin {
                    id: mojito_types::param_expr::ParamId::new(owner, position),
                    name: format!("__origin_{}", field.name),
                    origin: OriginParamId(position as u32),
                    mutability: mojito_types::types::OriginMutability::Fixed(
                        reference.mutability == mojito_types::origin::Mutability::Mutable,
                    ),
                    infer_only: false,
                    keyword_only: false,
                    lit: false,
                    mlir_origin: None,
                }
            })
            .collect()
    }
}

/// A closure's positional collector, as its declaration spells it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedCollector {
    pub name: String,
    pub convention: Option<ArgConvention>,
}

/// The enclosing binders a closure names, as upstream's `usesFromAbove`
/// collects them after its body is emitted.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedClosureUses {
    /// In scope order: the arguments its storage type is applied to.
    pub binders: Vec<mojito_types::types::ParamDecl>,
    /// The storage struct's whole declared list: `binders` declared as its
    /// own, position for position, as upstream's `liftClosure` declares
    /// them, reusing their spellings, then the origin parameter each
    /// reference field refers through
    /// ([`CheckedClosureStorage::origin_parameters`]), so the list matches
    /// the storage's instance argument for argument.
    pub parameters: Vec<mojito_types::types::ParamDecl>,
}

/// The passability of a [`CheckedClosureStorage`]: `TrivialRegisterPassable`
/// refines `RegisterPassable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StoragePassability {
    MemoryOnly,
    RegisterPassable,
    TriviallyRegisterPassable,
}

/// One field of a [`CheckedClosureStorage`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedStorageField {
    /// The capture's name.
    pub name: String,
    /// The value it holds, or a reference field's referent: a captured
    /// sibling closure's own type when the field refers to it.
    pub ty: Ty,
    /// A reference capture's field, `None` for an owned one (`var` or
    /// moved).
    pub reference: Option<StorageReference>,
    /// Whether the storage's `__init__` receives a `var` capture's value
    /// by address: its `read` parameter's type is not proven
    /// register-passable. False for a reference or moved capture.
    #[serde(default)]
    pub by_address: bool,
}

/// A reference field of a [`CheckedClosureStorage`]: `ref[origin]` over
/// the struct's own origin parameter, as upstream's
/// `outlineAndPromoteOrigins` promotes each captured origin to one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StorageReference {
    pub mutability: mojito_types::origin::Mutability,
    /// The struct's origin parameter the field refers through: its
    /// position among the reference fields, in capture order, which is its
    /// position in [`CheckedClosureStorage::origin_arguments`]. The lifted
    /// struct declares it after the enclosing binders it is applied to.
    pub origin: OriginParamId,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedCapture {
    pub name: String,
    pub binding: mojito_types::origin::OwnerId,
    /// Exact storage type at the captured binding. This is retained even when
    /// the capture is explicit but unused by the closure body, so forwarding
    /// through an intermediate lifted function remains fully typed.
    pub ty: Ty,
    pub kind: mojito_ast::ast::CaptureKind,
    /// Canonical outer-owner effects retained by this environment entry. Owned
    /// copy/move captures contribute only loans already stored in their value;
    /// read/ref/mut captures also contribute their source place.
    pub origins: Vec<mojito_types::origin::CaptureOrigin>,
    /// The captured binding is a `ref` declaration, whose slot holds the
    /// reference a read goes through.
    #[serde(default)]
    pub binds_reference: bool,
}

/// A node a [`CheckedTables::walk`] reaches.
#[derive(Clone, Copy)]
pub enum Walked<'a> {
    Statement(&'a CheckedStmt),
    Expression(&'a CheckedExpr),
}

/// What a [`CheckedTables::walk`] visitor asks of the node it was given, as
/// upstream's `WalkResult` does of an op.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WalkResult {
    /// Walk the node's operands and bodies.
    Advance,
    /// Walk the node's operands, but not its bodies: a statement's nested
    /// statement lists, a lambda's hidden `def`.
    SkipBodies,
    /// Walk neither the node's operands nor its bodies.
    Skip,
}

/// The whole program's checked expression and statement nodes.
///
/// Every function's HIR lowering and the emitter share them through one `Arc`:
/// lowering a function never copies program-wide tables. A package unit
/// encodes its own, less each node's identity, which [`Self::reindexed`]
/// gives back from its position.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct CheckedTables {
    /// Indexed by `CheckedNodeId`.
    pub expressions: Vec<CheckedExpr>,
    /// Indexed by `CheckedStmtId`.
    pub statements: Vec<CheckedStmt>,
    /// The module's root statement nodes, in order.
    roots: Vec<CheckedStmtId>,
    /// Each default wrapper's root statements, parallel to
    /// [`CheckedProgram::default_wrappers`].
    wrapper_roots: Vec<Vec<CheckedStmtId>>,
}

impl CheckedTables {
    /// The node `id`'s implicit operations apply to: `id` itself when it
    /// is no implicit operation ([`CheckedOp::Implicit`]).
    pub fn core(&self, mut id: CheckedNodeId) -> CheckedNodeId {
        while let Some(CheckedExpr {
            op: CheckedOp::Implicit { operand, .. },
            ..
        }) = self.expression(id)
        {
            id = *operand;
        }
        id
    }

    /// The expression the check lifted when `id` is its parameter
    /// constant ([`CheckedOp::ParamConstant`]'s `lifted`), or a
    /// consumer's use of one: `id` itself for any other node.
    pub fn unlifted(&self, id: CheckedNodeId) -> CheckedNodeId {
        match self.expression(self.core(id)).map(|node| &node.op) {
            Some(CheckedOp::ParamConstant {
                lifted: Some(operand),
                ..
            }) => *operand,
            _ => id,
        }
    }

    /// The node whose value the uses at `id` take where it lies: a
    /// borrow, a copy, an uncopied load, or a temporary's slot
    /// ([`ImplicitOp::is_use`]). `id` itself when it is none.
    pub fn held(&self, mut id: CheckedNodeId) -> CheckedNodeId {
        while let Some(CheckedExpr {
            op: CheckedOp::Implicit { op, operand },
            ..
        }) = self.expression(id)
            && op.is_use()
        {
            id = *operand;
        }
        id
    }

    /// The receiver of method call `op` ([`CheckedOp::is_method_call`]), a
    /// type for a static method's: its object, or, when it is called at
    /// explicit compile-time parameters, the object of the member it
    /// invokes; or that of the dunder call an operator is
    /// ([`CheckedOp::operator_call`]). `None` for any other op.
    pub fn method_receiver(&self, op: &CheckedOp) -> Option<CheckedNodeId> {
        match op {
            CheckedOp::MethodCall { object, .. } => Some(*object),
            CheckedOp::Invoke { callee, .. } if op.is_method_call() => {
                match &self.expression(self.held(*callee))?.op {
                    CheckedOp::Member { object, .. } => Some(*object),
                    _ => None,
                }
            }
            _ => op.operator_call().map(|(receiver, _)| receiver),
        }
    }

    /// The hidden slot node `id`'s temporary is held in: the
    /// [`ImplicitOp::MaterializeTemporary`] among `id` and the implicit
    /// operations under it.
    pub fn materialized_temporary(&self, mut id: CheckedNodeId) -> Option<MaterializedTemporary> {
        loop {
            match &self.expression(id)?.op {
                CheckedOp::Implicit {
                    op: ImplicitOp::MaterializeTemporary(temporary),
                    ..
                } => return Some(*temporary),
                CheckedOp::Implicit { operand, .. } => id = *operand,
                _ => return None,
            }
        }
    }

    pub fn expression(&self, id: CheckedNodeId) -> Option<&CheckedExpr> {
        self.expressions.get(id.0 as usize)
    }

    pub fn statement(&self, id: CheckedStmtId) -> Option<&CheckedStmt> {
        self.statements.get(id.0 as usize)
    }

    /// The module's root statement nodes, in order.
    pub fn roots(&self) -> &[CheckedStmtId] {
        &self.roots
    }

    /// The root statements of default wrapper `index`, parallel to
    /// [`CheckedProgram::default_wrappers`].
    pub fn wrapper_roots(&self, index: usize) -> &[CheckedStmtId] {
        self.wrapper_roots.get(index).map_or(&[][..], Vec::as_slice)
    }

    /// Visit the statement nodes `statements` and every node under them in
    /// source preorder: a statement, then its annotations' lifted
    /// applications and its expressions (an `if` condition before its own
    /// branch), then its bodies; an expression, then its operands, a type
    /// argument's lifted applications where the argument is written; a
    /// lambda's hidden `def` as a statement.
    pub fn walk(
        &self,
        statements: &[CheckedStmtId],
        visit: &mut dyn FnMut(Walked<'_>) -> WalkResult,
    ) {
        for id in statements {
            self.walk_statement(*id, visit);
        }
    }

    /// [`Self::walk`] from expression node `id`.
    pub fn walk_expression(
        &self,
        id: CheckedNodeId,
        visit: &mut dyn FnMut(Walked<'_>) -> WalkResult,
    ) {
        let Some(node) = self.expression(id) else {
            return;
        };
        let result = visit(Walked::Expression(node));
        if result == WalkResult::Skip {
            return;
        }
        if let CheckedOp::Lambda { def } = &node.op {
            if result == WalkResult::Advance {
                self.walk_statement(*def, visit);
            }
            return;
        }
        for operand in node.op.reached() {
            self.walk_expression(operand, visit);
        }
    }

    /// The live prefix of statement list `body`: its statements up to and
    /// including the first that ends the block — a `return`, `break`,
    /// `continue`, or `raise`, a `comptime assert` whose condition folds to
    /// `False`, an expression statement whose value is `Never`
    /// ([`Self::never_returns`]), a scope whose own live statements end that
    /// way, an `if` with an `else` every arm of which ends that way, or a
    /// `comptime if` every arm of which some instance can take
    /// ([`Self::comptime_arms_taken`]) ends that way. The rest is dead, and lowering erases it as `LowerSemanticCF`'s
    /// `eraseOpToEndOfBlock` erases the ops after a terminator, before an
    /// instance judges its assertions. A `while True` with no `break` of
    /// its own ends the block, as does a `with` whose body does and a
    /// `try` whose `finally` does, or whose normal path (its body, or the
    /// `else` after it) and every handler do; any other loop never does.
    pub fn live_statements<'a>(&self, body: &'a [CheckedStmtId]) -> &'a [CheckedStmtId] {
        body.iter()
            .position(|id| self.ends_block(*id))
            .map_or(body, |last| &body[..=last])
    }

    /// Which arms of a `comptime if` whose branch conditions have the
    /// parameter `values` some instance can take, each branch's in order
    /// and then the else arm's. A condition the check closed decides its
    /// arm before lowering, as `LowerSemanticCF`'s
    /// `markRegionDeadDueToConstantCond` does: one closed `False` is dead,
    /// and one closed `True` leaves every later arm dead. An arm over open
    /// conditions stays for the elaborator.
    pub fn comptime_arms_taken(
        values: &[Option<mojito_types::param_expr::ParamExpr>],
    ) -> (Vec<bool>, bool) {
        let mut decided = false;
        let taken = values
            .iter()
            .map(|value| {
                let closed = value
                    .as_ref()
                    .and_then(mojito_types::param_expr::ParamExpr::as_bool);
                let taken = !decided && closed != Some(false);
                decided |= closed == Some(true);
                taken
            })
            .collect();
        (taken, !decided)
    }

    /// Whether statement `id` is an expression statement whose checked
    /// value is `Never`: a call whose callee never returns, which ends its
    /// block as the pin's `!kgen.never` call does.
    pub fn never_returns(&self, id: CheckedStmtId) -> bool {
        self.statement(id)
            .and_then(|statement| match &statement.op {
                CheckedStmtOp::Expr(node) => self.expression(*node),
                _ => None,
            })
            .and_then(|node| node.ty.as_ref())
            .is_some_and(|ty| *ty == mojito_types::types::TyKind::Never)
    }

    /// The tables of one lowering unit: the statement `root` and every node
    /// under it, held as a struct member's unit holds its struct when
    /// `shell` says so, then the statements of a wrapper's `body`.
    ///
    /// The nodes are copied in the order the check builds them, children
    /// before their parent, each renumbered by its position in the copy:
    /// a unit is its program's subtree, as upstream's is an op of its
    /// module.
    pub(crate) fn extract(
        &self,
        root: CheckedStmtId,
        shell: Option<StructShell>,
        body: &[CheckedStmtId],
    ) -> Self {
        let mut copy = Extraction {
            source: self,
            expressions: Vec::new(),
            statements: Vec::new(),
        };
        let root = match (shell, self.statement(root)) {
            (Some(shell), Some(statement)) => copy.shell(statement, shell),
            _ => copy.statement(root),
        };
        let wrapper_roots = if body.is_empty() {
            Vec::new()
        } else {
            vec![
                body.iter()
                    .map(|statement| copy.statement(*statement))
                    .collect(),
            ]
        };
        Self::new(copy.expressions, copy.statements, vec![root], wrapper_roots)
    }

    /// The tables of `expressions` and `statements` under `roots` and each
    /// default wrapper's `wrapper_roots`.
    pub(crate) const fn new(
        expressions: Vec<CheckedExpr>,
        statements: Vec<CheckedStmt>,
        roots: Vec<CheckedStmtId>,
        wrapper_roots: Vec<Vec<CheckedStmtId>>,
    ) -> Self {
        Self {
            expressions,
            statements,
            roots,
            wrapper_roots,
        }
    }

    /// The tables with each node's identity its position.
    fn reindexed(mut self) -> Self {
        for (index, node) in self.expressions.iter_mut().enumerate() {
            node.id = CheckedNodeId(index as u32);
        }
        for (index, statement) in self.statements.iter_mut().enumerate() {
            statement.id = CheckedStmtId(index as u32);
        }
        self
    }

    fn walk_statement(&self, id: CheckedStmtId, visit: &mut dyn FnMut(Walked<'_>) -> WalkResult) {
        let Some(statement) = self.statement(id) else {
            return;
        };
        let result = visit(Walked::Statement(statement));
        if result == WalkResult::Skip {
            return;
        }
        let bodies = result == WalkResult::Advance;
        let walk = |body: &[CheckedStmtId], visit: &mut dyn FnMut(Walked<'_>) -> WalkResult| {
            if bodies {
                self.walk(body, visit);
            }
        };
        match &statement.op {
            CheckedStmtOp::VarDecl {
                applications,
                value,
                ..
            } => {
                for node in applications.iter().chain([value]) {
                    self.walk_expression(*node, visit);
                }
            }
            CheckedStmtOp::If { branches, orelse }
            | CheckedStmtOp::ComptimeIf {
                branches, orelse, ..
            } => {
                for (condition, body) in branches {
                    for node in condition.expressions() {
                        self.walk_expression(node, visit);
                    }
                    for statements in condition.statements() {
                        walk(statements, visit);
                    }
                    walk(body, visit);
                }
                walk(orelse.as_deref().unwrap_or_default(), visit);
            }
            CheckedStmtOp::Match { anchor, cases, .. }
            | CheckedStmtOp::ComptimeMatch { anchor, cases } => {
                if let Some(anchor) = anchor {
                    walk(std::slice::from_ref(anchor), visit);
                }
                for case in cases {
                    for node in case.pattern.expressions() {
                        self.walk_expression(node, visit);
                    }
                    if let Some(condition) = case.condition {
                        self.walk_expression(condition, visit);
                    }
                    for read in &case.reads {
                        walk(read.statement(), visit);
                    }
                    for command in &case.commands {
                        for node in command.expressions() {
                            self.walk_expression(node, visit);
                        }
                        for declaration in command.statements() {
                            walk(declaration, visit);
                        }
                    }
                    if let Some(guard) = case.guard {
                        self.walk_expression(guard, visit);
                    }
                    walk(&case.body, visit);
                }
            }
            op => {
                for node in op.expressions() {
                    self.walk_expression(node, visit);
                }
                for body in op.bodies() {
                    walk(body, visit);
                }
            }
        }
    }

    /// Whether statement `id` ends its block, per [`Self::live_statements`].
    fn ends_block(&self, id: CheckedStmtId) -> bool {
        self.statement(id)
            .is_some_and(|statement| match &statement.op {
                CheckedStmtOp::Return(_)
                | CheckedStmtOp::Break
                | CheckedStmtOp::Continue
                | CheckedStmtOp::Raise { .. } => true,
                CheckedStmtOp::ComptimeAssert { fails, .. } => *fails,
                CheckedStmtOp::Expr(_) => self.never_returns(id),
                CheckedStmtOp::Scope(body) | CheckedStmtOp::With { body, .. } => {
                    self.body_ends_block(body)
                }
                CheckedStmtOp::While {
                    cond: CheckedCondition::Expr(cond),
                    body,
                    ..
                } => {
                    self.expression(*cond)
                        .is_some_and(|node| matches!(node.op, CheckedOp::Bool(true)))
                        && !self.body_breaks_loop(body)
                }
                CheckedStmtOp::Try {
                    body,
                    handlers,
                    orelse,
                    finalbody,
                    ..
                } => {
                    finalbody
                        .as_deref()
                        .is_some_and(|finalbody| self.body_ends_block(finalbody))
                        || ((self.body_ends_block(body)
                            || orelse
                                .as_deref()
                                .is_some_and(|orelse| self.body_ends_block(orelse)))
                            && handlers
                                .iter()
                                .all(|handler| self.body_ends_block(&handler.body)))
                }
                CheckedStmtOp::If { branches, orelse } => orelse.as_deref().is_some_and(|orelse| {
                    self.body_ends_block(orelse)
                        && branches.iter().all(|(_, body)| self.body_ends_block(body))
                }),
                CheckedStmtOp::ComptimeIf {
                    branches,
                    values,
                    orelse,
                } => {
                    let (taken, orelse_taken) = Self::comptime_arms_taken(values);
                    branches
                        .iter()
                        .zip(taken)
                        .all(|((_, body), taken)| !taken || self.body_ends_block(body))
                        && (!orelse_taken
                            || orelse
                                .as_deref()
                                .is_some_and(|orelse| self.body_ends_block(orelse)))
                }
                _ => false,
            })
    }

    /// Whether the live statements of `body` end it.
    fn body_ends_block(&self, body: &[CheckedStmtId]) -> bool {
        self.live_statements(body)
            .last()
            .is_some_and(|last| self.ends_block(*last))
    }

    /// Whether a live `break` in `body` leaves the loop `body` belongs to:
    /// one not nested in an inner run-time loop's body, which owns it.
    fn body_breaks_loop(&self, body: &[CheckedStmtId]) -> bool {
        self.live_statements(body).iter().any(|id| {
            self.statement(*id)
                .is_some_and(|statement| match &statement.op {
                    CheckedStmtOp::Break => true,
                    CheckedStmtOp::While { orelse, .. } | CheckedStmtOp::For { orelse, .. } => {
                        orelse
                            .as_deref()
                            .is_some_and(|orelse| self.body_breaks_loop(orelse))
                    }
                    op => op
                        .bodies()
                        .into_iter()
                        .any(|body| self.body_breaks_loop(body)),
                })
        })
    }
}

/// One refinement rebind the check recorded at a use, upstream's
/// `maybeEmitRefinementRebind` or `emitZeroCostConvert`: the use's own
/// type, the type it is read at, and whether the rebind is by value.
///
/// The check takes `dest` on faith while `operand` is symbolic, so the
/// elaborator owes their equality per instance after substitution.
/// `by_value` holds for a trivially register-passable operand, which is
/// rebound as the register it is rather than through its address.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RebindAssertion {
    pub operand: Ty,
    pub dest: Ty,
    pub by_value: bool,
}

/// The wrapper a struct gets for a trait default it inherits and does not
/// spell.
///
/// As upstream's `StructEmitter::synthesizeDefaultTraitMethodWrapper` builds
/// it, it is a member over the default's resolved signature, whose parameter
/// and return types are the checked sites of its `method_index`, and whose
/// body is one call of the default's function with `Self` bound first and
/// every argument forwarded (`populateDefaultedTraitFunction`). It has no
/// syntax of its own: the struct's method list holds only what the struct
/// spells, and every wrapper's index follows them. Its parameters' defaults
/// are its member's, which the member's lowered declaration holds, as
/// `getTraitFunctionSignature` gives the wrapper its trait function's.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedDefaultWrapper {
    #[serde(with = "mojito_ast::ast::statement_module")]
    pub module: Option<String>,
    /// The struct that inherits the default.
    pub declaration: String,
    pub method: String,
    /// Its position among the struct's members, after every spelled method:
    /// the index of its `AnnotationSite::MethodParam`/`MethodReturn` and
    /// `GenericSite::Method` sites.
    pub method_index: usize,
    /// The symbol it lowers to: signature-qualified when the name is
    /// overloaded.
    pub lowered_name: String,
    /// The trait member it calls ([`CheckedTraitMember`]'s symbol).
    pub member: String,
    pub self_convention: Option<mojito_ast::ast::ArgConvention>,
    /// Every declared parameter but the receiver, in order.
    pub params: Vec<SignatureParam>,
    /// Its default's `/` and `*` markers, as indexes into `params`.
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    /// Its checked signature, read from its member sites by the seal.
    pub signature: CheckedSignature,
}

impl CheckedDefaultWrapper {
    /// A wrapper's inline level: `nodebug`, whatever its struct, as
    /// upstream's `synthesizeDefaultTraitMethodWrapper` sets it, so a
    /// statically resolved call holds the forwarding call instead of the
    /// wrapper.
    pub const INLINE: crate::declaration::InlineLevel = crate::declaration::InlineLevel::NoDebug;
}

/// A trait default as the check checked it: its trait's member.
///
/// As upstream emits a default inside its trait, it is a method of its
/// trait over the trait's `Self`, its first compile-time parameter `_Self`,
/// which its receiver binds, named by its member symbol (`Trait.method`,
/// signature-qualified when overloaded). Its checked sites are its trait's
/// `AnnotationSite::MethodParam`/`MethodReturn`/`MethodReceiver` and
/// `GenericSite::Method` at its position among the trait's methods, and its
/// trait's [`CheckedTraitMethod::default`] holds its body; a conformer's
/// wrapper calls it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckedTraitMember {
    #[serde(with = "mojito_ast::ast::statement_module")]
    pub module: Option<String>,
    pub trait_name: String,
    /// Its position among its trait's methods.
    pub method_index: usize,
    /// The member symbol it lowers to.
    pub symbol: String,
}

/// A parameter of a resolved signature as a call binds and a body declares
/// it: everything but its type, which the signature holds.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SignatureParam {
    pub name: String,
    pub kind: mojito_ast::ast::ParamKind,
    pub convention: Option<mojito_ast::ast::ArgConvention>,
}

impl mojito_ast::ast::DeclaredParam for SignatureParam {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> mojito_ast::ast::ParamKind {
        self.kind
    }

    fn convention(&self) -> Option<mojito_ast::ast::ArgConvention> {
        self.convention
    }

    /// None: a wrapper's defaults are its member's, which the member's
    /// declaration holds.
    fn has_default(&self) -> bool {
        false
    }
}

/// The program-level tables the check established beside its nodes:
/// [`CheckedProgram::new`]'s declaration-level input.
#[derive(Debug, Clone)]
pub struct DeclarationTables {
    pub explicit_destroy_types: HashMap<String, ExplicitDestroyInfo>,
    /// Each struct's named destructors (`deinit self` methods), by struct,
    /// beside whether each raises; a struct declaring none has no entry.
    pub struct_destructors: HashMap<String, HashMap<String, bool>>,
    /// Each struct's inherited trait defaults one of its own members
    /// provides, by struct, each method name and declared arity
    /// ([`crate::declaration::StructDeclaration::provided_defaults`]); a
    /// struct with none has no entry.
    pub provided_defaults: HashMap<String, Vec<(String, usize)>>,
    /// Each of the program's own structs' declaring module path, by struct.
    pub struct_modules: HashMap<String, String>,
    pub conformances: ConformanceFacts,
    /// The overload sets of every declaration the check knew: its own,
    /// and an imported package's, answered from the package's declarations.
    pub overloads: Arc<crate::package::ProgramOverloads>,
    /// The module integer constants the check folded: its own, and an
    /// imported package's, answered from the package's declarations.
    pub constants: Arc<crate::package::ProgramConstants>,
    /// Every inherited trait default's wrapper the check built, its
    /// signature set and its body taken by the seal.
    pub default_wrappers: Vec<CheckedDefaultWrapper>,
    /// Every trait default the check checked as its trait's member.
    pub trait_members: Vec<CheckedTraitMember>,
}

/// The warnings a checked program keeps beside its nodes: every other
/// per-occurrence fact sits on its node as an adjustment.
#[derive(Debug, Clone, Default)]
pub struct OccurrenceIndex {
    /// Every warning the check recorded, in source order.
    warnings: Vec<Warning>,
}

impl OccurrenceIndex {
    /// The warnings read from the records the check left on its `emitted`
    /// nodes.
    pub fn recorded(emitted: &crate::emitted::EmittedNodes) -> Self {
        // Each statement's warnings in the order the check emitted them, the
        // statements in source order: an enclosing `match`'s come before a
        // nested one's, as upstream emits them.
        let mut warned: Vec<(&SourceSpan, &Vec<Warning>)> = emitted
            .records()
            .filter_map(|(at, facts)| Some((at, facts.statement_warnings.as_ref()?)))
            .collect();
        warned.sort_by_key(|(at, _)| (&at.source, at.span, at.syntax.map(|syntax| syntax.0)));
        Self {
            warnings: warned
                .into_iter()
                .flat_map(|(_, warnings)| warnings.iter().cloned())
                .collect(),
        }
    }
}

/// A successfully checked program plus semantic facts that downstream phases
/// previously recomputed from AST syntax or checker-private side tables.
#[derive(Debug, Clone)]
pub struct CheckedProgram {
    /// Every warning the check recorded, in source order.
    warnings: Vec<Warning>,
    checked_types: HashMap<AnnotationSite, Ty>,
    generic_parameters: HashMap<GenericSite, Vec<mojito_types::types::ParamDecl>>,
    tables: Arc<CheckedTables>,
    explicit_destroy_types: HashMap<String, ExplicitDestroyInfo>,
    struct_destructors: HashMap<String, HashMap<String, bool>>,
    provided_defaults: HashMap<String, Vec<(String, usize)>>,
    struct_modules: HashMap<String, String>,
    conformances: ConformanceFacts,
    declaration_effects: HashMap<AnnotationSite, DeclarationEffect>,
    overloads: Arc<crate::package::ProgramOverloads>,
    constants: Arc<crate::package::ProgramConstants>,
    default_wrappers: Vec<CheckedDefaultWrapper>,
    trait_members: Vec<CheckedTraitMember>,
}

/// What decides a conformance below the checker.
///
/// The program's own traits with their parents, and each of its own
/// structs' declared conformances and synthesized lifecycle rows. The
/// elaborator decides a struct's conformance from them when a clause asks
/// it; a package's structs and traits carry the same facts in its
/// declarations.
#[derive(Debug, Clone, Default)]
pub struct ConformanceFacts {
    /// Every trait the program declares, sorted by name. A compiler-known
    /// type conforms to none of them by its shape.
    pub traits: Vec<crate::declaration::TraitDeclaration>,
    /// Each struct's synthesized lifecycle rows; see
    /// [`crate::declaration::StructDeclaration::conformances`].
    pub structs: HashMap<String, Vec<StructConformance>>,
    /// Each struct's declared conformances; see
    /// [`crate::declaration::StructDeclaration::declared`].
    pub declared: HashMap<String, Vec<StructConformance>>,
    /// Each struct's unparameterized associated types (`Element` of `List`),
    /// sorted by member, each over the struct's own binders. The elaborator
    /// solves `C.Element` from them once `C` is bound to an instance.
    pub associated: HashMap<String, Vec<(String, mojito_types::types::Ty)>>,
    /// Each struct's parameterized associated types (`IteratorType[o]` of
    /// `List`), sorted by member; see
    /// [`crate::declaration::StructDeclaration::parameterized_associated_types`].
    pub parameterized_associated:
        HashMap<String, Vec<crate::declaration::ParameterizedAssociatedType>>,
    /// Each struct's compile-time value members (`K` of `comptime K = 7`),
    /// sorted by member, each a parameter expression over the struct's own
    /// binders (`Self.n + 1`). The elaborator answers `T.K` from them once
    /// `T` is bound to an instance.
    pub associated_values: HashMap<String, Vec<(String, mojito_types::param_expr::ParamExpr)>>,
    /// Each struct's parameterized compile-time value members (`get` of
    /// `comptime get[idx: Int]: Int`), sorted by member; see
    /// [`crate::declaration::StructDeclaration::parameterized_associated_values`].
    pub parameterized_values:
        HashMap<String, Vec<crate::declaration::ParameterizedAssociatedValue>>,
    /// Each own `@fieldwise_init` struct's synthesized `__init__`
    /// parameter conventions, one per field in order, as upstream's
    /// `StructEmitter::synthesizeFieldwiseInit` declares them from each
    /// field type's register passability: a read (`None`, upstream's
    /// `ImmReg`) for a register-passable-trivial field, and `var`
    /// (`OwnedMem`) for any other.
    pub fieldwise_conventions: HashMap<String, Vec<Option<ArgConvention>>>,
    /// Each own struct's witness tables; see
    /// [`crate::declaration::StructDeclaration::witness_tables`].
    pub witness_tables: HashMap<String, Vec<crate::declaration::WitnessTable>>,
}

/// One struct's conformance to one trait: it holds for the instances whose
/// arguments satisfy any of `conditions`, each over the struct's own binders.
/// No condition means no instance conforms.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StructConformance {
    pub trait_name: String,
    pub conditions: Vec<mojito_types::types::GenericConstraint>,
}

/// A struct's explicit-destruction obligation, which its declaration carries
/// for each struct that has one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExplicitDestroyInfo {
    /// The `@explicit_destroy` message, or the reason a `not Deinitable
    /// else "reason"` opt-out gives, or [`Self::default_message`].
    pub message: String,
    /// Whether `@explicit_destroy` or the opt-out declared `message`.
    pub declared: bool,
    #[serde(serialize_with = "sorted")]
    pub destructors: HashMap<String, bool>,
    /// Direct fields whose types carry their own explicit-destroy obligation.
    #[serde(serialize_with = "sorted")]
    pub fields: HashMap<String, String>,
}

impl ExplicitDestroyInfo {
    /// The message of a struct `name` that is not `Deinitable` without
    /// declaring `@explicit_destroy`.
    pub fn default_message(name: &str) -> String {
        let shown = mojito_types::types::unqualified_type_name(&Ty::new(
            mojito_types::types::TyKind::Struct(SymbolRef::new(name), Vec::new()),
        ));
        format!("type '{shown}' does not conform to 'Deinitable' and must be explicitly destroyed")
    }
}

/// The declaration-owned location of a source annotation. Unlike the
/// annotation expression itself, this identity preserves the scope in which syntax such as a
/// bare `T` was resolved.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AnnotationSite {
    FunctionParam {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: Span,
        syntax: mojito_common::token::SyntaxId,
        param: usize,
    },
    /// Struct-owned sites are identified by the struct's unique name, not its
    /// span: compile-time struct specializations share their template's span
    /// (correct provenance), so spans cannot distinguish the declarations.
    StructField {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: String,
        field: usize,
    },
    MethodParam {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: String,
        method: usize,
        param: usize,
    },
    /// The type a free function parameter's default solves the binders of
    /// the parameter's type to (`StringSpan[StaticConstantOrigin]` for `s:
    /// StringSpan[O] = StaticString("d")`), which a call leaving the
    /// argument out binds them from. Absent for a default that fits the
    /// parameter's type as declared.
    FunctionParamDefault {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: Span,
        syntax: mojito_common::token::SyntaxId,
        param: usize,
    },
    /// [`Self::FunctionParamDefault`] for a method or trait requirement
    /// parameter.
    MethodParamDefault {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: String,
        method: usize,
        param: usize,
    },
    /// The checked return type of a free function declaration.
    FunctionReturn {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: Span,
        syntax: mojito_common::token::SyntaxId,
    },
    /// The checked callable type of a free function declaration — the exact
    /// `Func`/`GenericFunc` type the checker binds the name to. Lowering uses
    /// it to type closure values without reconstructing signatures.
    FunctionType {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: Span,
        syntax: mojito_common::token::SyntaxId,
    },
    /// The checked return type of a struct method declaration.
    MethodReturn {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: String,
        method: usize,
    },
    /// The declared receiver type of a struct method whose argument 0 is
    /// not `Self`: a custom receiver's under
    /// `@__allow_legacy_custom_self_type` (`self: Pointer[U, _]`) or a
    /// refined `out self`'s (`out self: Scalar[target_dtype]`); absent for
    /// a `Self` receiver.
    MethodReceiver {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: String,
        method: usize,
    },
}

/// Declaration-owned identity for a checked compile-time parameter list.
/// Runtime reification consumes these already-resolved declarations instead of
/// reclassifying source bounds in the emitter or the VM.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum GenericSite {
    Function {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: Span,
        syntax: mojito_common::token::SyntaxId,
    },
    Struct {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: String,
    },
    Method {
        #[serde(with = "mojito_ast::ast::statement_module")]
        module: Option<String>,
        declaration: String,
        method: usize,
    },
}

/// A loan-transfer effect inferred from a callable's body: an accepted store
/// into an outliving destination (`self` or a parameter) whose loan roots at
/// another parameter or `self`.
///
/// Call sites replay the effect against their actuals, installing the
/// caller-side loan the callee's store implies.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TransferEffect {
    pub dest: mojito_types::origin::SigOrigin,
    pub src: mojito_types::origin::SigOrigin,
    /// Whether the loan roots at the source parameter's own (borrowed)
    /// storage — a `mut`/`ref` actual's place is loaned at the call — as
    /// opposed to loans merely carried by an owned value moving through.
    pub src_is_place: bool,
    pub mutable: bool,
}

/// A higher-order transfer residue.
///
/// The callable's body calls through one of its own callable parameters, whose
/// transfer effects are unknowable in the body (a `def(...)` annotation cannot
/// spell effects).
///
/// Each call site — which knows the concrete callable — translates that
/// callable's effects through the recorded argument mapping into effects of
/// THIS callable and replays them against its own actuals.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CallThroughEffect {
    pub callee: CallThroughCallee,
    /// Signature abstraction of each inner-call argument slot.
    pub args: Vec<CallThroughArg>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CallThroughCallee {
    /// An ordinary runtime parameter with a function type (its slot index).
    RuntimeParam(usize),
    /// A compile-time callable value parameter (its declaration name).
    ValueParam(String),
}

/// How one inner-call actual maps to the enclosing signature.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct CallThroughArg {
    /// The actual's own place, when rooted at the enclosing signature.
    pub place: Option<mojito_types::origin::SigOrigin>,
    /// Origins carried by the actual that abstract to the signature.
    pub carried: Vec<mojito_types::origin::SigOrigin>,
    /// Whether the actual's place or carried loans root at frame-local
    /// storage — an escape if the inner callee stores them outward.
    pub local: bool,
}

/// One caller-substituted transfer at a call site: which actual receives
/// loans rooted at which caller origins. The emitter installs the loans.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckedCallTransfer {
    pub dest: CheckedTransferDest,
    /// Interior path below the destination actual's root that receives the
    /// loans (empty = the whole root). Lowering turns a non-empty path into
    /// the `EstablishLoans` destination domain.
    pub dest_path: Vec<mojito_types::origin::OriginSeg>,
    pub sources: Vec<mojito_types::origin::Origin>,
    pub mutable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CheckedTransferDest {
    Receiver,
    Argument(usize),
    /// A concrete captured owner (a `Bound` destination): lowering resolves
    /// it through its owner-variable map, skipping owners that live in an
    /// ancestor frame — the verbatim-propagated effect installs those where
    /// the storage lives.
    Owner(mojito_types::origin::OwnerId),
}

/// the declaration returns a reference. Recorded per callable so lowering
/// never re-reads source `raises`/return annotations.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeclarationEffect {
    pub raises: bool,
    pub error: Option<Ty>,
    pub returns_reference: bool,
    /// A struct member's trailing `where` clauses, one entry per clause,
    /// over the owner's and the member's binders. A clause that does not
    /// hold under an instance's arguments leaves the member out of that
    /// instance.
    pub availability: Vec<mojito_types::types::GenericConstraint>,
    /// The `!lit.ref<T, o>` type each `ref` argument is declared at, as
    /// upstream types it, per runtime parameter, the receiver first when
    /// the declaration has one, `None` for every other convention. Its
    /// origin is the binder or origin the clause names (a bare `ref x`
    /// its implicit `x_is_origin`), and its mutability the clause's. Empty
    /// when no parameter is a `ref`.
    pub ref_arguments: Vec<Option<mojito_types::origin::RefTy>>,
}

impl DeclarationEffect {
    /// [`Self::ref_arguments`] from each parameter's type, empty when
    /// none is a `ref`.
    pub fn ref_arguments(
        arguments: impl IntoIterator<Item = Option<mojito_types::origin::RefTy>>,
    ) -> Vec<Option<mojito_types::origin::RefTy>> {
        let arguments: Vec<_> = arguments.into_iter().collect();
        if arguments.iter().all(Option::is_none) {
            return Vec::new();
        }
        arguments
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
/// Literal value retained after semantic checking for declaration metadata.
pub enum CheckedConst {
    Int(mojito_common::literal::IntLiteral),
    Float(mojito_common::literal::FloatLiteral),
    Bool(bool),
    String(String),
    None,
    /// A default that is an `@implicit` conversion of `arg`: the omitted-arg
    /// slot materializes by running the converting constructor `target` on the
    /// folded literal (e.g. a `None` default for an `Optional[T]` parameter runs
    /// the empty-Optional constructor). Produced only when the checker recorded
    /// an implicit conversion at the default expression's span.
    Construct {
        target: SymbolRef,
        arg: Box<Self>,
        /// The constructor parameter a numeric-literal `arg` materializes
        /// at before the call, as a written conversion's literal source
        /// does ([`ImplicitConstruct::source_literal`]).
        parameter: Option<Ty>,
        /// The compile-time application the checker recorded for the
        /// default's conversion call
        /// ([`ImplicitConstruct::instantiated_args`]), over
        /// the binders of the declaration holding the default, which each
        /// call that takes the slot substitutes, as upstream's default is an
        /// expression whose call carries its own parameter attributes. Empty
        /// for a constructor that declares no binders.
        #[serde(default)]
        instantiated_args: Vec<mojito_types::types::TyArg>,
    },
    /// A default that is neither a folded literal nor a conversion of one
    /// (`String("a")`, `TWO + 1`): the emitter lowers the expression as the
    /// zero-parameter function `function`, and each call that takes the slot
    /// materializes its compile-time application, which the elaborator
    /// evaluates once per instance, as upstream's call binding writes the
    /// default's parameter expression into the call.
    ///
    /// `arguments` applies the function's own compile-time parameters, in
    /// the order of its declaration, over the binders of the declaration
    /// holding the default: a conformer's wrapper reaches its trait member's
    /// default at the wrapper's instantiation of the member. Empty when the
    /// default's owner declares the function, whose binders it binds by
    /// identity.
    Evaluate {
        function: SymbolRef,
        arguments: Vec<mojito_types::types::TyArg>,
    },
}

impl CheckedConst {
    /// Convert an expression that is already a literal constant.
    pub fn from_expr(expr: &Expr) -> Option<Self> {
        match &expr.kind {
            ExprKind::Int(value) => Some(Self::Int(value.clone())),
            ExprKind::Float(value) => Some(Self::Float(value.clone())),
            ExprKind::Bool(value) => Some(Self::Bool(*value)),
            ExprKind::Str(value) => Some(Self::String(value.clone())),
            ExprKind::None => Some(Self::None),
            ExprKind::Prefix(PrefixOp::Neg, inner) => match Self::from_expr(inner)? {
                Self::Int(value) => Some(Self::Int(value.neg())),
                Self::Float(value) => Some(Self::Float(value.neg())),
                _ => None,
            },
            ExprKind::Prefix(PrefixOp::Pos, inner) => match Self::from_expr(inner)? {
                value @ (Self::Int(_) | Self::Float(_)) => Some(value),
                _ => None,
            },
            _ => None,
        }
    }

    /// [`Self::from_expr`] over the node `id` of `tables`, through the uses
    /// that take its value where it lies ([`CheckedTables::held`]).
    pub fn from_node(tables: &CheckedTables, id: CheckedNodeId) -> Option<Self> {
        match &tables.expression(tables.held(id))?.op {
            CheckedOp::Int(value) => Some(Self::Int(value.clone())),
            CheckedOp::Float(value) => Some(Self::Float(value.clone())),
            CheckedOp::Bool(value) => Some(Self::Bool(*value)),
            CheckedOp::Str(value) => Some(Self::String(value.clone())),
            CheckedOp::None => Some(Self::None),
            CheckedOp::Prefix(PrefixOp::Neg, inner, ..) => match Self::from_node(tables, *inner)? {
                Self::Int(value) => Some(Self::Int(value.neg())),
                Self::Float(value) => Some(Self::Float(value.neg())),
                _ => None,
            },
            CheckedOp::Prefix(PrefixOp::Pos, inner, ..) => match Self::from_node(tables, *inner)? {
                value @ (Self::Int(_) | Self::Float(_)) => Some(value),
                _ => None,
            },
            _ => None,
        }
    }

    /// The literal a conversion default converts, or the default itself.
    pub fn unconverted(&self) -> &Self {
        match self {
            Self::Construct { arg, .. } => arg.unconverted(),
            _ => self,
        }
    }
}

impl CheckedProgram {
    /// Every warning the check recorded, in source order: nonfatal
    /// diagnostics a program compiles and runs with.
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// The module the check sealed: its checked `tables`, already
    /// declared, beside the declaration `sites` they were sealed with, the
    /// `occurrences` lookups, and the `declarations` tables. Nothing is
    /// inferred or composed again.
    pub fn new(
        tables: CheckedTables,
        sites: DeclarationSites,
        occurrences: OccurrenceIndex,
        declarations: DeclarationTables,
    ) -> Self {
        let mut program = Self::assembled(tables, sites, occurrences, declarations);
        program.collect_closure_uses();
        program
    }

    /// The program of one package unit: its checked `tables` as the
    /// package holds them, its declaration-site facts `sites`, and the
    /// default `wrapper` when it is one.
    ///
    /// It holds the unit's nodes and no syntax, as upstream's package
    /// holds each body as its IR: no statements, and no wrapper's body,
    /// whose nodes are the tables'. Every per-occurrence fact is its
    /// node's attribute, and the unit records no warning.
    pub fn installed(
        tables: CheckedTables,
        sites: DeclarationSites,
        overloads: Arc<crate::package::ProgramOverloads>,
        constants: Arc<crate::package::ProgramConstants>,
        wrapper: Option<CheckedDefaultWrapper>,
    ) -> Self {
        Self::assembled(
            tables.reindexed(),
            sites,
            OccurrenceIndex::default(),
            DeclarationTables {
                explicit_destroy_types: HashMap::new(),
                struct_destructors: HashMap::new(),
                provided_defaults: HashMap::new(),
                struct_modules: HashMap::new(),
                conformances: ConformanceFacts::default(),
                overloads,
                constants,
                default_wrappers: wrapper.into_iter().collect(),
                trait_members: Vec::new(),
            },
        )
    }

    /// The wrapper of every trait default a struct of the program inherits
    /// and does not spell, as the check built it.
    pub fn default_wrappers(&self) -> &[CheckedDefaultWrapper] {
        &self.default_wrappers
    }

    /// Every trait default of the program, as the check checked it as its
    /// trait's member.
    pub fn trait_members(&self) -> &[CheckedTraitMember] {
        &self.trait_members
    }

    /// The overload sets of every declaration the check knew: the
    /// program's own and those of a package it imports.
    pub const fn overloads(&self) -> &Arc<crate::package::ProgramOverloads> {
        &self.overloads
    }

    /// The module integer constants the check folded, each its
    /// declaration's one value: the program's own and those of a package
    /// it imports. Every declaration's symbol spells a constant from here.
    pub const fn constants(&self) -> &Arc<crate::package::ProgramConstants> {
        &self.constants
    }

    pub fn checked_type_at(&self, site: &AnnotationSite) -> Option<&Ty> {
        self.checked_types.get(site)
    }

    /// The function type of the `def` whose statement node is `statement`.
    pub fn function_type(&self, statement: &CheckedStmt) -> Option<&Ty> {
        self.checked_type_at(&AnnotationSite::FunctionType {
            module: statement.module.clone(),
            declaration: statement.span,
            syntax: statement.syntax_id,
        })
    }

    pub fn generic_parameters_at(
        &self,
        site: &GenericSite,
    ) -> Option<&[mojito_types::types::ParamDecl]> {
        self.generic_parameters.get(site).map(Vec::as_slice)
    }

    /// Checked raising contract and reference-return fact for a callable
    /// declaration site.
    pub fn declaration_effect_at(&self, site: &AnnotationSite) -> Option<&DeclarationEffect> {
        self.declaration_effects.get(site)
    }

    pub fn expressions(&self) -> &[CheckedExpr] {
        &self.tables.expressions
    }

    /// Point the call at node `id` at `target`, the callable its callee
    /// selects. The check's tables must be unshared.
    pub(crate) fn retarget_call(&mut self, id: CheckedNodeId, target: &str) {
        let node = &mut Arc::get_mut(&mut self.tables)
            .expect("the check's tables are unshared while it retargets a call")
            .expressions[id.0 as usize];
        if let Some(selected) = node.op.callee_slot() {
            selected.get_or_insert_default().retarget(target);
        }
    }

    pub(crate) const fn tables_mut(&mut self) -> &mut Arc<CheckedTables> {
        &mut self.tables
    }

    /// The shared expression and statement tables that HIR lowering and the emitter
    /// borrow per function.
    pub const fn tables(&self) -> &Arc<CheckedTables> {
        &self.tables
    }

    pub fn expression(&self, id: CheckedNodeId) -> Option<&CheckedExpr> {
        self.tables.expression(id)
    }

    pub const fn explicit_destroy_types(&self) -> &HashMap<String, ExplicitDestroyInfo> {
        &self.explicit_destroy_types
    }

    /// Each struct's named destructors, beside whether each raises.
    pub const fn struct_destructors(&self) -> &HashMap<String, HashMap<String, bool>> {
        &self.struct_destructors
    }

    /// Each struct's inherited trait defaults one of its own members
    /// provides, each method name and declared arity.
    pub const fn provided_defaults(&self) -> &HashMap<String, Vec<(String, usize)>> {
        &self.provided_defaults
    }

    /// Each of the program's own structs' declaring module path
    /// (`std.collections.list`), by struct.
    pub const fn struct_modules(&self) -> &HashMap<String, String> {
        &self.struct_modules
    }

    pub const fn conformances(&self) -> &ConformanceFacts {
        &self.conformances
    }

    /// Module identity attached to a declaration or expression location.
    pub fn declaration_module<'a>(&self, location: &'a SourceSpan) -> Option<&'a str> {
        location.source.as_deref()
    }

    pub(crate) const fn checked_types(&self) -> &HashMap<AnnotationSite, Ty> {
        &self.checked_types
    }

    pub(crate) const fn generic_parameters(
        &self,
    ) -> &HashMap<GenericSite, Vec<mojito_types::types::ParamDecl>> {
        &self.generic_parameters
    }

    pub(crate) const fn declaration_effects(&self) -> &HashMap<AnnotationSite, DeclarationEffect> {
        &self.declaration_effects
    }

    /// The program of `tables` and its tables beside them, laid out flat.
    fn assembled(
        tables: CheckedTables,
        sites: DeclarationSites,
        occurrences: OccurrenceIndex,
        declarations: DeclarationTables,
    ) -> Self {
        let DeclarationSites {
            checked_types,
            generic_parameters,
            declaration_effects,
            declaration_symbols: _,
        } = sites;
        let OccurrenceIndex { warnings } = occurrences;
        let DeclarationTables {
            explicit_destroy_types,
            struct_destructors,
            provided_defaults,
            struct_modules,
            conformances,
            overloads,
            constants,
            default_wrappers,
            trait_members,
        } = declarations;
        Self {
            warnings,
            checked_types,
            generic_parameters,
            tables: Arc::new(tables),
            explicit_destroy_types,
            struct_destructors,
            provided_defaults,
            struct_modules,
            conformances,
            declaration_effects,
            overloads,
            constants,
            default_wrappers,
            trait_members,
        }
    }
}

/// The declaration-site tables a checked program reads: the whole
/// program's, which the seal reads its declarations' signatures from, or a
/// package unit's rows ([`CheckedProgram::installed`]).
#[derive(Debug, Default)]
pub struct DeclarationSites {
    pub checked_types: HashMap<AnnotationSite, Ty>,
    pub generic_parameters: HashMap<GenericSite, Vec<mojito_types::types::ParamDecl>>,
    pub declaration_effects: HashMap<AnnotationSite, DeclarationEffect>,
    /// The symbol each overloaded module `def` lowers to, as the check
    /// spelled it from the declaration's typed signature: what the seal
    /// names the declaration's op by. A package unit's nodes already hold
    /// theirs, so its sites have none.
    pub declaration_symbols: HashMap<GenericSite, String>,
}

/// How a struct member's unit holds the struct it is a member of: as
/// its name, holding no method but the member's own. Its compile-time
/// parameters are its declaration's.
#[derive(Debug, Clone, Copy)]
pub(crate) enum StructShell {
    /// A spelled method, at its position among the struct's node's
    /// methods.
    Method(usize),
    /// An inherited default's wrapper, whose body the unit holds beside.
    Wrapper,
    /// A synthesized lifecycle member (the struct's destructor, copy
    /// constructor, or move constructor), which has no checked body: its
    /// lowering reads the struct's fields alone.
    Synthesized,
    /// A trait's method, its trait's member, at its position among the
    /// trait's node's methods: the trait's shell holds that method alone.
    TraitDefault(usize),
}

/// What a node operand is replaced by when an op is copied.
///
/// [`CheckedOp::map_operands`] and [`CheckedStmtOp::map_operands`] call it
/// for a unit's extraction, and for the check's relocation of an emitted
/// op from one pass's nodes to the next's ([`crate::emitted`]).
pub trait NodeMap {
    fn expression(&mut self, id: CheckedNodeId) -> CheckedNodeId;
    fn statement(&mut self, id: CheckedStmtId) -> CheckedStmtId;
}

/// The lookups a declaration op's symbol and checked signature are read
/// from: the check's declaration sites, and the symbol it spelled each
/// overloaded declaration.
#[derive(Clone, Copy)]
pub(crate) struct Signatures<'a> {
    pub(crate) checked_types: &'a HashMap<AnnotationSite, Ty>,
    pub(crate) generic_parameters: &'a HashMap<GenericSite, Vec<mojito_types::types::ParamDecl>>,
    pub(crate) declaration_effects: &'a HashMap<AnnotationSite, DeclarationEffect>,
    pub(crate) fieldwise_conventions: &'a HashMap<String, Vec<Option<ArgConvention>>>,
    pub(crate) declaration_symbols: &'a HashMap<GenericSite, String>,
}

impl Signatures<'_> {
    /// The checked signature of the free `def` declared at `declaration`
    /// (with identity `syntax`) in `module`, of `arity` declared parameters.
    pub(crate) fn function(
        &self,
        module: Option<&String>,
        declaration: Span,
        syntax: SyntaxId,
        arity: usize,
    ) -> CheckedSignature {
        let result = AnnotationSite::FunctionReturn {
            module: module.cloned(),
            declaration,
            syntax,
        };
        CheckedSignature {
            parameters: self
                .generic_parameters
                .get(&GenericSite::Function {
                    module: module.cloned(),
                    declaration,
                    syntax,
                })
                .cloned()
                .unwrap_or_default(),
            params: (0..arity)
                .map(|param| {
                    self.checked_types
                        .get(&AnnotationSite::FunctionParam {
                            module: module.cloned(),
                            declaration,
                            syntax,
                            param,
                        })
                        .cloned()
                })
                .collect(),
            defaults: (0..arity)
                .map(|param| {
                    self.checked_types
                        .get(&AnnotationSite::FunctionParamDefault {
                            module: module.cloned(),
                            declaration,
                            syntax,
                            param,
                        })
                        .cloned()
                })
                .collect(),
            result: self.checked_types.get(&result).cloned(),
            effect: self.declaration_effects.get(&result).cloned(),
            receiver: None,
        }
    }

    /// The checked signature of the member `method` of struct
    /// `declaration`, of `arity` declared parameters.
    pub(crate) fn method(
        &self,
        module: Option<&String>,
        declaration: &str,
        method: usize,
        arity: usize,
    ) -> CheckedSignature {
        let result = AnnotationSite::MethodReturn {
            module: module.cloned(),
            declaration: declaration.to_string(),
            method,
        };
        CheckedSignature {
            parameters: self
                .generic_parameters
                .get(&GenericSite::Method {
                    module: module.cloned(),
                    declaration: declaration.to_string(),
                    method,
                })
                .cloned()
                .unwrap_or_default(),
            params: (0..arity)
                .map(|param| {
                    self.checked_types
                        .get(&AnnotationSite::MethodParam {
                            module: module.cloned(),
                            declaration: declaration.to_string(),
                            method,
                            param,
                        })
                        .cloned()
                })
                .collect(),
            defaults: (0..arity)
                .map(|param| {
                    self.checked_types
                        .get(&AnnotationSite::MethodParamDefault {
                            module: module.cloned(),
                            declaration: declaration.to_string(),
                            method,
                            param,
                        })
                        .cloned()
                })
                .collect(),
            result: self.checked_types.get(&result).cloned(),
            effect: self.declaration_effects.get(&result).cloned(),
            receiver: self
                .checked_types
                .get(&AnnotationSite::MethodReceiver {
                    module: module.cloned(),
                    declaration: declaration.to_string(),
                    method,
                })
                .cloned(),
        }
    }

    /// The symbol the `def` named `name`, declared at `declaration` (with
    /// identity `syntax`) in `module` inside `functions` function bodies,
    /// lowers to, as the check names its owner: a module `def`'s the check
    /// spelled from its typed signature when its name is overloaded, its
    /// own name otherwise.
    pub(crate) fn function_symbol(
        &self,
        functions: usize,
        module: Option<&String>,
        declaration: Span,
        syntax: SyntaxId,
        name: &str,
    ) -> String {
        if functions > 0 {
            return name.to_string();
        }
        self.declaration_symbols
            .get(&GenericSite::Function {
                module: module.cloned(),
                declaration,
                syntax,
            })
            .cloned()
            .unwrap_or_else(|| name.to_string())
    }

    /// The symbol method `position` of struct `structure` in `module`,
    /// registered as `registered`, lowers to: the one the check spelled
    /// from its typed signature when its name is overloaded,
    /// `Struct.method` otherwise.
    pub(crate) fn method_symbol(
        &self,
        module: Option<&String>,
        structure: &str,
        position: usize,
        registered: &str,
    ) -> String {
        self.declaration_symbols
            .get(&GenericSite::Method {
                module: module.cloned(),
                declaration: structure.to_string(),
                method: position,
            })
            .cloned()
            .unwrap_or_else(|| format!("{structure}.{registered}"))
    }

    /// The fields of struct `structure` in `module`, `declared` as written,
    /// with their checked types and fieldwise-initializer conventions.
    pub(crate) fn fields(
        &self,
        module: Option<&String>,
        structure: &str,
        declared: impl Iterator<Item = String>,
    ) -> Vec<CheckedField> {
        let conventions = self.fieldwise_conventions.get(structure);
        declared
            .enumerate()
            .map(|(field, name)| CheckedField {
                name,
                fieldwise_convention: conventions
                    .and_then(|conventions| conventions.get(field).copied().flatten()),
                ty: self
                    .checked_types
                    .get(&AnnotationSite::StructField {
                        module: module.cloned(),
                        declaration: structure.to_string(),
                        field,
                    })
                    .cloned(),
            })
            .collect()
    }
}

/// The node `id` of an expression whose op is `op`, located at `at`
/// (span, source, identity), with the facts `facts` the check recorded at
/// it. A bracket is classified by `bracket_base`, the name its written
/// base spells ([`Expr::bracket_application`]).
pub(crate) fn expression_node(
    id: CheckedNodeId,
    op: CheckedOp,
    at: (Span, Option<String>, SyntaxId),
    facts: &NodeFacts,
    bracket_base: Option<&str>,
) -> CheckedExpr {
    let (span, source, syntax_id) = at;
    let result = result_convention(facts, &op);
    let op = match op {
        CheckedOp::Named { target, value, .. } => CheckedOp::Named {
            target,
            value,
            yields_value: facts.register_passable_result,
        },
        op => op,
    };
    let op = op
        .with_result(result)
        .with_callee(node_callee(facts))
        .with_subscript_lvalue(node_subscript_lvalue(facts))
        .with_projected_interior(facts.interior_reference.as_ref());
    CheckedExpr {
        id,
        category: value_category(facts, &op, bracket_base),
        op,
        span,
        source,
        syntax_id,
        ty: facts.ty.clone(),
        place_ty: facts.place_ty.clone(),
        binding_ty: facts.binding_ty.clone(),
        binding: facts.binding,
        effects: EffectFacts {
            invalidations: facts.interior_invalidations.clone().unwrap_or_default(),
            ..facts.effects.clone().unwrap_or_default()
        },
        comprehension_bindings: facts.comprehension_bindings.clone().unwrap_or_default(),
        call_transfers: facts.call_transfers.clone().unwrap_or_default(),
    }
}

/// The implicit operations the check's `facts` at a node apply to its
/// value, innermost first: the `kgen.param.assert` of each builtin the node
/// applies, ahead of its own op, in application order; a reference
/// result's referent, read through
/// the reference its call returns; a literal's materialization; then the hidden
/// slot a borrowed temporary is held in; then an uncopied compile-time
/// load, a copy, or a borrow of the value; then an `@implicit` constructor's
/// conversion, a function's inflation, or an index normalization; then a
/// `rebind`; then how a call passes the value as its argument
/// ([`argument_ops`]); then a truthiness test, whose `__bool__` takes its
/// operand as an argument. A literal's materialization applies
/// only to a node of literal type that nothing else converts or borrows,
/// and a literal not materialized at its own node holds no temporary.
pub(crate) fn implicit_ops(facts: &NodeFacts) -> Vec<ImplicitOp> {
    let conversion = facts.implicit_conversion.clone().map(ImplicitOp::Construct);
    let index = facts.index_normalization.as_ref();
    let literal = matches!(
        facts.implicit_operation.as_deref(),
        Some(ImplicitOp::Materialize { .. })
    );
    let operation = facts
        .implicit_operation
        .as_deref()
        .filter(|operation| match operation {
            ImplicitOp::Materialize { .. } => {
                facts.ty.as_ref().is_some_and(Ty::is_numeric_literal)
                    && facts.implicit_conversion.is_none()
                    && facts.index_normalization.is_none()
                    && facts.reference_value_use.is_none()
            }
            _ => true,
        })
        .cloned();
    let (materialization, operation) = match operation {
        Some(materialize @ ImplicitOp::Materialize { .. }) => (Some(materialize), None),
        operation => (None, operation),
    };
    let temporary = facts
        .materialized_temporary
        .filter(|_| !literal || materialization.is_some())
        .map(ImplicitOp::MaterializeTemporary);
    let rebind = facts
        .rebind_assertion
        .as_ref()
        .filter(|assertion| assertion.operand != assertion.dest)
        .map(|assertion| ImplicitOp::Rebind {
            operand: assertion.operand.clone(),
            dest: assertion.dest.clone(),
        });
    let truthy = facts
        .truthiness_condition
        .then(|| ImplicitOp::Truthy(facts.truthiness_call.clone()));
    let load = facts.compile_time_load.then_some(ImplicitOp::LoadNoCopy);
    let copy = (facts.copy_place_value_use || facts.implicitly_copied_consuming_receiver)
        .then_some(ImplicitOp::Copy);
    let borrow = facts
        .reference_value_use
        .map(|mutable| ImplicitOp::Borrow { mutable });
    let read = facts
        .reference_result
        .clone()
        .map(|reference| ImplicitOp::ReadReference { reference });
    let assertions = facts
        .instance_assertions
        .iter()
        .flatten()
        .map(|(value, message)| ImplicitOp::ParamAssert {
            value: value.clone(),
            message: message.clone(),
        });
    assertions
        .chain(read)
        .chain(materialization)
        .chain(temporary)
        .chain(load)
        .chain(copy)
        .chain(borrow)
        .chain(conversion)
        .chain(operation)
        .chain(index.map(|method| ImplicitOp::IndexOf {
            method: method.clone(),
        }))
        .chain(rebind)
        .chain(argument_ops(facts))
        .chain(truthy)
        .collect()
}

/// How the call the check's `facts` at a node record it an argument of
/// passes its value, in the value category upstream's call emission emits
/// it as: a `mut` or `ref` argument kept at its place
/// ([`ImplicitOp::Retain`]), a `read` one by value or by address
/// ([`ImplicitOp::Read`]), and a `deinit` receiver consumed
/// ([`ImplicitOp::Consume`]).
fn argument_ops(facts: &NodeFacts) -> impl Iterator<Item = ImplicitOp> {
    let retain = facts.call_place_use.then_some(ImplicitOp::Retain);
    let read = (facts.borrowed_read_call_place
        || facts.read_temporary_argument
        || facts.read_place_receiver
        || facts.truthiness_condition
        || facts.register_passable_read)
        .then_some(ImplicitOp::Read {
            in_place: facts.borrowed_read_call_place,
            by_address: !facts.register_passable_read,
        });
    let consume = facts.consumed_receiver.then_some(ImplicitOp::Consume {
        by_address: !facts.register_passable_consume,
    });
    retain.into_iter().chain(read).chain(consume)
}

/// How an op whose `facts` these are returns the fresh value it
/// produces: a conditional expression's or a non-`Bool` `and`/`or`'s
/// merged value in registers when the check proved it register-passable,
/// and any other's through a slot when the check found its selected
/// callee returns it through memory.
fn result_convention(facts: &NodeFacts, op: &CheckedOp) -> ResultConvention {
    let merged = match op {
        CheckedOp::IfExpr { .. } => true,
        CheckedOp::Infix(InfixOp::And | InfixOp::Or, ..) => {
            !facts.ty.as_ref().is_some_and(|ty| ty.is_bool())
        }
        _ => false,
    };
    let slot = if merged {
        !facts.register_passable_result
    } else {
        facts.indirect_result
    };
    if slot {
        ResultConvention::Slot
    } else {
        ResultConvention::Direct
    }
}

/// The node `id` of implicit operation `op` on `operand`'s value, at the
/// operand's location ([`CheckedOp::Implicit`]). A `rebind` of a place is
/// the place retyped, and a use of the operand's value where it lies (a
/// borrow, a copy, an uncopied load, a temporary's slot) keeps the
/// operand's category and place ([`ImplicitOp::is_use`]). The binding a
/// value initializes is the one its operations' value initializes.
pub(crate) fn implicit_node(
    id: CheckedNodeId,
    op: ImplicitOp,
    operand: &CheckedExpr,
) -> CheckedExpr {
    let ty = op.result_ty().or_else(|| operand.ty.clone());
    let category = match (&op, operand.category) {
        (ImplicitOp::Rebind { .. }, ValueCategory::Place) => ValueCategory::Place,
        (op, category) if op.is_use() => category,
        _ => ValueCategory::Value,
    };
    let place_ty = if op.is_use() {
        operand.place_ty.clone()
    } else {
        (category == ValueCategory::Place)
            .then(|| ty.clone())
            .flatten()
    };
    CheckedExpr {
        id,
        op: CheckedOp::Implicit {
            op,
            operand: operand.id,
        },
        span: operand.span,
        source: operand.source.clone(),
        syntax_id: operand.syntax_id,
        category,
        place_ty,
        ty,
        binding_ty: operand.binding_ty.clone(),
        binding: None,
        effects: EffectFacts::default(),
        comprehension_bindings: Vec::new(),
        call_transfers: Vec::new(),
    }
}

/// The node `id` of the parameter constant whose value is `application`,
/// over `operand`, the expression the check lifted to the function the
/// application applies ([`CheckedOp::ParamConstant`]'s `lifted`): an
/// rvalue of the operand's type at the operand's occurrence.
pub(crate) fn lifted_node(
    id: CheckedNodeId,
    application: mojito_types::param_expr::ParamExpr,
    operand: &CheckedExpr,
) -> CheckedExpr {
    CheckedExpr {
        id,
        op: CheckedOp::ParamConstant {
            value: application,
            literal_target: None,
            applications: Vec::new(),
            lifted: Some(operand.id),
        },
        span: operand.span,
        source: operand.source.clone(),
        syntax_id: operand.syntax_id,
        category: ValueCategory::Value,
        place_ty: None,
        ty: operand.ty.clone(),
        binding_ty: operand.binding_ty.clone(),
        binding: None,
        effects: EffectFacts::default(),
        comprehension_bindings: Vec::new(),
        call_transfers: Vec::new(),
    }
}

/// The node `id` of a statement whose op is `op`, located at `at` (span,
/// module, identity), with the facts `facts` the check recorded at it.
pub(crate) fn statement_node(
    id: CheckedStmtId,
    op: CheckedStmtOp,
    at: (Span, Option<String>, SyntaxId),
    facts: &NodeFacts,
) -> CheckedStmt {
    let (span, module, syntax_id) = at;
    CheckedStmt {
        id,
        op,
        span,
        module,
        syntax_id,
        binding: facts.statement_binding,
        binding_ty: facts.binding_ty.clone(),
    }
}

/// The construction the check spelled for a sugar whose `facts` these are
/// ([`NodeFacts::spelled_construction`]). A compile-time value the check
/// read the sugar as after spelling it replaces the construction, as the
/// sugar's one operation record.
pub(crate) fn spelled_construction(facts: &NodeFacts) -> Option<CheckedNodeId> {
    facts
        .spelled_construction
        .filter(|_| facts.param_constant().is_none())
}

/// Give the node of a spelled sugar's construction what the sugar's
/// `facts` record of its use: a binding the sugar initializes is
/// initialized by its construction.
pub(crate) fn apply_spelled(constructed: &mut CheckedExpr, facts: &NodeFacts) {
    if constructed.binding_ty.is_none() {
        constructed.binding_ty.clone_from(&facts.binding_ty);
    }
}

/// A call's compile-time parameters as the binder `binding` laid out its
/// `count` written bracket arguments: per declared parameter, in
/// declaration order, its declaration and the source position and
/// attribute of each argument bound to it (an argument bound twice counts
/// at its first place), then one parameter bound to no declaration per
/// argument bound to none.
pub(crate) fn parameter_layout(
    binding: Option<&BracketBinding>,
    count: usize,
) -> Vec<ParameterLayout> {
    let mut placed = vec![false; count];
    let (slots, declarations) = binding.map_or((&[][..], &[][..]), |binding| {
        (&binding.slots, &binding.declarations)
    });
    let mut parameters: Vec<ParameterLayout> = slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let bound = slot
                .iter()
                .filter(|bound| {
                    bound.position < count && !std::mem::replace(&mut placed[bound.position], true)
                })
                .map(|bound| (bound.position, bound.attribute.clone()))
                .collect();
            (declarations.get(index).cloned().flatten(), bound)
        })
        .collect();
    parameters.extend(
        placed
            .iter()
            .enumerate()
            .filter(|(_, placed)| !**placed)
            .map(|(position, _)| (None, vec![(position, None)])),
    );
    parameters
}

/// One declared parameter's layout ([`parameter_layout`]).
pub(crate) type ParameterLayout = (
    Option<String>,
    Vec<(usize, Option<mojito_types::types::TyArg>)>,
);

/// The attribute a subscript whose `facts` these are binds as its key when
/// it is a type-keyed accessor call (`v[Int]`, upstream's
/// `v.__getitem_param__[Int]()`, whose one bracket argument the check
/// recorded at the subscript).
pub(crate) fn subscript_attribute(facts: &NodeFacts) -> Option<mojito_types::types::TyArg> {
    facts
        .selected_call
        .as_deref()
        .filter(|contract| {
            contract.arguments.is_empty() && contract.target.contains(".__getitem_param__")
        })
        .and(facts.parameter_attributes.as_ref())
        .and_then(|binding| match binding.source_order().as_slice() {
            [Some(attribute)] => Some(attribute.clone()),
            _ => None,
        })
}

/// Whether the check named a lifted function for the expression whose
/// `facts` these are ([`NodeFacts::lifted_application`]).
pub(crate) const fn lifted(facts: &NodeFacts) -> bool {
    facts.lifted_application.is_some()
}

/// The outermost of a walk's lifted applications, chosen in walk order:
/// one nested in an application already chosen is lowered with it.
#[derive(Default)]
pub(crate) struct Outermost {
    last: Option<Span>,
}

impl Outermost {
    /// Whether the expression at `span`, `lifted` or not, is chosen.
    pub(crate) fn admits(&mut self, span: Span, lifted: bool) -> bool {
        let nested = self
            .last
            .is_some_and(|outer| outer.0 <= span.0 && span.1 <= outer.1);
        let admitted = lifted && !nested;
        if admitted {
            self.last = Some(span);
        }
        admitted
    }
}

/// A unit's nodes being copied out of its program's tables
/// ([`CheckedTables::extract`]).
struct Extraction<'t> {
    source: &'t CheckedTables,
    expressions: Vec<CheckedExpr>,
    statements: Vec<CheckedStmt>,
}

impl Extraction<'_> {
    /// The struct `statement` as a member's unit holds it: its name, and
    /// the member's method when `shell` names one.
    fn shell(&mut self, statement: &CheckedStmt, shell: StructShell) -> CheckedStmtId {
        if let (CheckedStmtOp::Trait(declaration), StructShell::TraitDefault(member)) =
            (&statement.op, shell)
        {
            let methods = declaration
                .methods
                .get(member)
                .map(|method| method.map_operands(self))
                .into_iter()
                .collect();
            return self.push(CheckedStmt {
                op: CheckedStmtOp::Trait(Box::new(CheckedTrait {
                    name: declaration.name.clone(),
                    refines: Vec::new(),
                    methods,
                    comptime_members: Vec::new(),
                })),
                ..statement.clone()
            });
        }
        let CheckedStmtOp::Struct(declaration) = &statement.op else {
            return self.statement(statement.id);
        };
        let methods = match shell {
            StructShell::Method(member) => declaration
                .methods
                .get(member)
                .map(|method| method.map_operands(self))
                .into_iter()
                .collect(),
            StructShell::Wrapper | StructShell::Synthesized | StructShell::TraitDefault(_) => {
                Vec::new()
            }
        };
        let fields = match shell {
            StructShell::Synthesized => declaration.fields.clone(),
            StructShell::Method(_) | StructShell::Wrapper | StructShell::TraitDefault(_) => {
                Vec::new()
            }
        };
        self.push(CheckedStmt {
            op: CheckedStmtOp::Struct(Box::new(CheckedStruct {
                name: declaration.name.clone(),
                conforms: Vec::new(),
                conformance_conditions: Vec::new(),
                where_clauses: Vec::new(),
                fields,
                associated: Vec::new(),
                methods,
                fieldwise_init: false,
                transparent_wrapper: false,
            })),
            ..statement.clone()
        })
    }

    fn push(&mut self, statement: CheckedStmt) -> CheckedStmtId {
        let id = CheckedStmtId(self.statements.len() as u32);
        self.statements.push(CheckedStmt { id, ..statement });
        id
    }
}

impl NodeMap for Extraction<'_> {
    fn expression(&mut self, id: CheckedNodeId) -> CheckedNodeId {
        let source = self.source;
        let Some(node) = source.expression(id) else {
            return id;
        };
        let op = node.op.map_operands(self);
        let id = CheckedNodeId(self.expressions.len() as u32);
        self.expressions.push(CheckedExpr {
            id,
            op,
            ..node.clone()
        });
        id
    }

    fn statement(&mut self, id: CheckedStmtId) -> CheckedStmtId {
        let source = self.source;
        let Some(statement) = source.statement(id) else {
            return id;
        };
        let op = statement.op.map_operands(self);
        self.push(CheckedStmt {
            op,
            ..statement.clone()
        })
    }
}

/// The value category of a node whose op is `op`, from the `facts` the
/// check recorded at it. A bracket is classified by its base, as
/// upstream's `SubscriptNode` is: a type's application denotes the type,
/// recorded (when at all) as the base's own instance, a static receiver's
/// type; `bracket_base` is the name its written base spells.
fn value_category(facts: &NodeFacts, op: &CheckedOp, bracket_base: Option<&str>) -> ValueCategory {
    let bracket = matches!(op, CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. });
    let type_application = facts.binding.is_none()
        && facts.place_ty.is_none()
        && bracket_base.is_some_and(|name| {
            facts.ty.as_ref().is_none_or(|ty| {
                mojito_types::types::nominal_parts(ty).is_some_and(|(own, _)| own == name)
            })
        });
    match op {
        CheckedOp::Variant {
            op: VariantOp::Project { .. },
            ..
        } => ValueCategory::Place,
        _ if bracket && facts.overload_target.is_some() => ValueCategory::Value,
        _ if bracket && type_application => ValueCategory::Type,
        // Expressions retained only inside constraints, reflection, and
        // other erased parameter metadata are deliberately absent from
        // the runtime type/place maps. They still cross the checked
        // boundary as explicit compile-time nodes rather than being
        // mislabeled as untyped runtime places.
        _ if facts.ty.is_none() && facts.place_ty.is_none() && facts.binding.is_none() => {
            ValueCategory::CompileTime
        }
        CheckedOp::Identifier(..) | CheckedOp::Member { .. } | CheckedOp::Index { .. } => {
            ValueCategory::Place
        }
        _ => ValueCategory::Value,
    }
}

/// `params` with each default replaced by `map`'s node.
pub(crate) fn map_params(map: &mut dyn NodeMap, params: &[CheckedFnParam]) -> Vec<CheckedFnParam> {
    params
        .iter()
        .map(|param| CheckedFnParam {
            default: param.default.map(|default| map.expression(default)),
            ..param.clone()
        })
        .collect()
}

/// `ids` with each node replaced by `map`'s.
fn map_ids(map: &mut dyn NodeMap, ids: &[CheckedNodeId]) -> Vec<CheckedNodeId> {
    ids.iter().map(|id| map.expression(*id)).collect()
}

/// The callee the check's `facts` at a node record it applies, as the op's
/// own attribute ([`CheckedCallee`]): `None` when they record none.
fn node_callee(facts: &NodeFacts) -> Option<Box<CheckedCallee>> {
    let callee = CheckedCallee {
        target: facts.overload_target.clone(),
        contract: facts.selected_call.clone(),
        instantiated_args: facts
            .generic_instantiation
            .as_ref()
            .map(|instantiation| instantiation.arguments.clone())
            .or_else(|| facts.method_instantiation.clone())
            .or_else(|| facts.bound_instantiation.clone()),
        param_decls: facts.parameterized_method_call.clone(),
        callable_contract: facts.instantiated_callable_contract.clone(),
        callable_defaults: facts.callable_defaults.clone(),
        conventions: facts.call_conventions.clone(),
        capture_accesses: facts.call_capture_accesses.clone(),
        raise_conversion: facts.raise_conversion.clone(),
        borrowed_arguments: facts.borrowed_arguments.clone(),
        view_result: facts.view_result.clone(),
        receiver_value_result: facts.receiver_value_result,
        display: facts.display_construction,
        interior_reference: facts.interior_reference.clone(),
        construction: facts.construction.clone(),
    };
    (!callee.is_empty()).then(|| Box::new(callee))
}

/// The accessor pair the check's `facts` at a subscript record it applies
/// as a place, as the op's own attribute ([`CheckedSubscriptLValue`]).
fn node_subscript_lvalue(facts: &NodeFacts) -> Option<Box<CheckedSubscriptLValue>> {
    facts
        .subscript_store
        .as_deref()
        .cloned()
        .map(CheckedSubscriptLValue::Store)
        .or_else(|| {
            facts
                .subscript_write_back
                .as_deref()
                .cloned()
                .map(CheckedSubscriptLValue::WriteBack)
        })
        .or_else(|| {
            facts
                .setter_value_keyword
                .clone()
                .map(|value_keyword| CheckedSubscriptLValue::Set { value_keyword })
        })
        .map(Box::new)
}

/// Write `map` sorted by key, so a record encodes the same bytes in every
/// build.
fn sorted<V: serde::Serialize, S: serde::Serializer>(
    map: &HashMap<String, V>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(
        &map.iter().collect::<std::collections::BTreeMap<_, _>>(),
        serializer,
    )
}

macro_rules! node_facts {
    (
        facts { $($(#[$doc:meta])* $field:ident: $value:ty,)* }
        flags { $($(#[$flag_doc:meta])* $flag:ident,)* }
    ) => {
        /// Every fact the check recorded at one occurrence, as an op holds
        /// its own attributes.
        #[derive(Debug, Clone, Default)]
        pub struct NodeFacts {
            $($(#[$doc])* pub $field: Option<$value>,)*
            $($(#[$flag_doc])* pub $flag: bool,)*
        }

        impl NodeFacts {
            /// An occurrence the check recorded nothing at.
            pub const EMPTY: Self = Self {
                $($field: None,)*
                $($flag: false,)*
            };

            /// Whether the check recorded nothing here: every fact absent,
            /// every flag clear.
            pub const fn is_empty(&self) -> bool {
                true $(&& self.$field.is_none())* $(&& !self.$flag)*
            }
        }
    };
}

node_facts! {
    facts {
        /// The callable a call or name resolved to.
        overload_target: String,
        generic_instantiation: GenericInstantiation,
        /// The compile-time arguments of a call of a struct method that
        /// declares its own (`v.isa[Int]()`), in declaration order.
        method_instantiation: Vec<mojito_types::types::TyArg>,
        /// The compile-time arguments a call through a trait bound applies
        /// to its requirement's declared parameters, as upstream's call
        /// binds every parameter of the requirement function it applies.
        bound_instantiation: Vec<mojito_types::types::TyArg>,
        /// Caller-substituted loan transfers of a call.
        call_transfers: Vec<CheckedCallTransfer>,
        /// The `@implicit` constructor conversion of the occurrence's
        /// value ([`ImplicitOp::Construct`]).
        implicit_conversion: Box<ImplicitConstruct>,
        /// The exact `__mlir_index__` method an `Indexer` occurrence is
        /// normalized through ([`ImplicitOp::IndexOf`]).
        index_normalization: String,
        /// The conversion a raising call's error takes to the error type
        /// its context propagates.
        raise_conversion: Box<ConversionMaterialization>,
        ty: Ty,
        binding: mojito_types::origin::OwnerId,
        /// The binding a declaring statement introduces.
        statement_binding: mojito_types::origin::OwnerId,
        /// The application a local `comptime` binding denotes, which each
        /// of its reads materializes, or the parameter expression a
        /// `comptime assert` message denotes.
        comptime_value: Box<mojito_types::param_expr::ParamExpr>,
        /// A nested declaration's explicit captures.
        captures: Vec<CheckedCapture>,
        /// The storage struct a capture-list closure's captures make it.
        closure_storage: Box<CheckedClosureStorage>,
        comprehension_bindings: Vec<CheckedComprehensionBinding>,
        place_ty: Ty,
        binding_ty: Ty,
        effects: EffectFacts,
        selected_call: Box<CheckedCallContract>,
        /// See [`CheckedCallee::conventions`].
        call_conventions: Vec<CheckedArgumentConvention>,
        /// See [`CheckedCallee::capture_accesses`].
        call_capture_accesses: Vec<mojito_types::origin::CaptureOrigin>,
        /// See [`CheckedCallee::callable_contract`].
        instantiated_callable_contract: (Ty, Vec<mojito_types::types::TyArg>),
        /// See [`CheckedCallee::callable_defaults`].
        callable_defaults: Box<mojito_types::ct::FuncSymbolRef>,
        /// See [`CheckedSubscriptLValue::Set`].
        setter_value_keyword: String,
        /// See [`CheckedStmtOp::For`]'s `protocol`.
        iteration_protocol: Box<IterationProtocol>,
        /// The protocol a `comptime for` steps the construction spelled
        /// for its iterable by (`seq.__iter__()`), recorded on the iterable
        /// as written ([`CheckedStmtOp::ComptimeFor`]'s `iteration`).
        comptime_iteration: Box<ComptimeIteration>,
        /// See [`CheckedSubscriptLValue::WriteBack`].
        subscript_write_back: Box<CheckedSubscriptWriteBack>,
        /// See [`CheckedSubscriptLValue::Store`].
        subscript_store: Box<CheckedSubscriptStore>,
        /// The in-place dunder an augmented store's place takes
        /// ([`CheckedStmtOp::AugAssign`]'s `inplace`).
        augmented_in_place: Box<CheckedCallContract>,
        /// The application the check lifted the occurrence as: a compile-time
        /// `Int` or `Bool` expression of a body that the check compiles to no
        /// parameter expression (`h(L[0])`, `n > 2`), written in a type or a
        /// parameter argument or bound by a local `comptime`, applies the
        /// function the emitter lifts over the binders it reads, by the name
        /// the check gave it. Two spellings of one expression over the same
        /// bindings carry one application, as the pin identifies them by
        /// structure. The seal makes it the outermost
        /// [`CheckedOp::ParamConstant`] over the occurrence ([`lifted_node`]).
        lifted_application: Box<mojito_types::param_expr::ParamExpr>,
        /// The sequence a local display binding denotes, recorded on its
        /// statement ([`CheckedStmtOp::Comptime`]'s `display`).
        comptime_display: Box<mojito_types::param_expr::ParamExpr>,
        /// See [`CheckedCallee::construction`]. Like the operation record
        /// it stands beside, recording either replaces the other.
        construction: Box<CheckedConstruction>,
        /// The emitted node of the construction the check spelled for a
        /// sugar: an initializer list `{}` / `{a, b}` at the type its
        /// context expects (upstream's set-initializer literal, emitted as
        /// the construction `T(a, b)` of that type), a template string
        /// `t"…"` (emitted as the call of the bundled `__make_tstring` over
        /// its segments and interpolations), or another spelling the check
        /// rewrote to the call it stands for. The checker spells and checks
        /// the construction under an identity derived from the sugar's, so
        /// the sugar keeps the type its context sees and the construction
        /// its own facts; the seal hands the construction's node over in
        /// the sugar's place ([`spelled_construction`]).
        spelled_construction: CheckedNodeId,
        /// The op the check decided the occurrence is, which the seal
        /// installs in place of its syntax op ([`DecidedOp`]).
        operation: Box<DecidedOp>,
        /// The implicit operation the check decided on the occurrence's
        /// value as an operation of its own: a literal's materialization
        /// or a function's inflation ([`implicit_ops`]).
        implicit_operation: Box<ImplicitOp>,
        /// The hidden slot the occurrence's temporary is held in for a
        /// borrow of it ([`ImplicitOp::MaterializeTemporary`]).
        materialized_temporary: MaterializedTemporary,
        /// See [`CheckedCallee::param_decls`].
        parameterized_method_call: Vec<mojito_types::types::ParamDecl>,
        /// The field a `reflect[T].field_ref[idx](s)` call references,
        /// which the seal installs as its op ([`CheckedOp::FieldRef`]).
        reflected_field: ReflectedFieldStep,
        /// The reference a call returns by its `ref` result convention,
        /// which its value reads through ([`ImplicitOp::ReadReference`]).
        reference_result: mojito_types::origin::RefTy,
        /// See [`CheckedStmtOp::Destructure`]'s `elements`.
        tuple_unpack_plan: Vec<CheckedTupleUnpackElement>,
        /// A destructuring statement's declared leaves, in its target's
        /// pre-order.
        declared_leaves: Vec<DeclaredLeaf>,
        /// A `match` statement's anchor and commands.
        match_plan: MatchPlan,
        /// A statement's nonfatal diagnostics: a `match`'s coverage, a
        /// `try`'s unreachable `except` clauses, in source order.
        statement_warnings: Vec<Warning>,
        /// See [`TryHandling`].
        try_handling: TryHandling,
        /// See [`CheckedStmtOp::Raise`]'s `raised`.
        raised_error: Ty,
        /// See [`CheckedCallee::interior_reference`]; a variant
        /// projection's is its op's ([`VariantOp::Project`]).
        interior_reference: mojito_types::origin::OriginPlace,
        /// See [`EffectFacts::invalidations`].
        interior_invalidations: Vec<InteriorInvalidation>,
        /// See [`CheckedCallee::borrowed_arguments`].
        borrowed_arguments: Vec<(CheckedCallArgumentSource, bool)>,
        /// See [`CheckedCallee::view_result`].
        view_result: Vec<String>,
        /// A reference to the occurrence's place: whether it is writable
        /// ([`ImplicitOp::Borrow`]).
        reference_value_use: bool,
        rebind_assertion: RebindAssertion,
        /// The `Bool` parameter value of a compile-time test's condition,
        /// which the seal installs as its op's attribute
        /// ([`CheckedStmtOp::ComptimeIf`]'s `values`,
        /// [`CheckedStmtOp::ComptimeAssert`]'s `value`,
        /// [`CheckedMatchCase::condition_value`], [`CheckedOp::IfExpr`]'s
        /// `comptime`), beside the condition's own operation record.
        comptime_condition: mojito_types::param_expr::ParamExpr,
        /// The `comptime assert`s of the builtins the occurrence applies, in
        /// application order, each its `Bool` parameter value and message
        /// ([`ImplicitOp::ParamAssert`]).
        instance_assertions: Vec<(mojito_types::param_expr::ParamExpr, String)>,
        /// What the binder of a call or type application bound each bracket
        /// argument to, keyed by declaration: an attribute for a
        /// type-shaped one or a value-shaped one the check bound to a type,
        /// an origin, a closed value, or a raw parameter list
        /// (`*ParameterList[...]()`) ([`CheckedParamArg::Attribute`]),
        /// none for a run-time value, which is a node of its own.
        parameter_attributes: BracketBinding,
        /// The type a type in value position resolved to.
        type_operand: Ty,
        /// The dunder each link of a chained comparison selected, in link
        /// order.
        compare_links: Vec<CheckedCompareLink>,
        /// The checked callable type of the field a method-call spelling
        /// (`holder.callback(1)`) invokes rather than a declared method:
        /// the seal installs the invocation of the field's read in place
        /// of the method call.
        field_invocation: Ty,
        /// The selected callee's declared result type, its parameters
        /// abstract, which decides its result convention
        /// ([`ResultConvention`]).
        declared_result: Ty,
        /// How a `^` takes its source ([`CheckedOp::Transfer`]).
        transfer_verdict: TransferVerdict,
        /// The `__bool__` call a truthiness test of this operand makes
        /// ([`ImplicitOp::Truthy`]).
        truthiness_call: Box<CheckedTruthinessCall>,
    }
    flags {
        /// A `^` receiver of an explicit destructor call
        /// ([`TransferVerdict::Destroy`]).
        destroyed_transfer,
        /// A place copied into an owning context ([`ImplicitOp::Copy`]).
        copy_place_value_use,
        /// See [`ImplicitOp::LoadNoCopy`].
        compile_time_load,
        /// A `mut` or `ref` argument, kept at its caller place
        /// ([`ImplicitOp::Retain`]).
        call_place_use,
        /// A `read` argument whose place the call reads where it lies, no
        /// exclusive access to it overlapping within the call
        /// ([`ImplicitOp::Read`]'s `in_place`).
        borrowed_read_call_place,
        /// An owned temporary (a call result, a construction, a converted
        /// literal) bound to a read-convention parameter or receiver, which
        /// the caller destroys once the call returns: the check's own
        /// record, which decides [`ImplicitOp::Read`].
        read_temporary_argument,
        /// A temporary a read `*args` collector gathers whose pack origin
        /// the call's result borrows: the pack refers to the temporary in
        /// its owner's storage, as upstream's `!lit.ref.pack` does, so it
        /// is never passed by value
        /// ([`ImplicitOp::Read`]).
        pack_borrowed_temporary,
        /// A place receiver whose declared convention is a read, which a
        /// register-passable type passes by value
        /// ([`ImplicitOp::Read`]).
        read_place_receiver,
        /// A receiver whose declared convention is `deinit`, which a
        /// register-passable type passes by value
        /// ([`ImplicitOp::Consume`]).
        consumed_receiver,
        /// A consuming receiver place the call copies, its type being
        /// `ImplicitlyCopyable`, rather than consuming the caller's place
        /// ([`ImplicitOp::Copy`]).
        implicitly_copied_consuming_receiver,
        /// See [`CheckedCallee::receiver_value_result`].
        receiver_value_result,
        /// The construction a display sugar was spelled as
        /// ([`CheckedCallee::display`]).
        display_construction,
        truthiness_condition,
        /// A conditional expression's or `and`/`or`'s result proven
        /// register-passable ([`ResultConvention::Direct`]).
        register_passable_result,
        /// See [`ImplicitOp::Read`].
        register_passable_read,
        /// See [`ImplicitOp::Consume`].
        register_passable_consume,
        /// See [`ResultConvention`].
        indirect_result,
        /// A conditional expression whose condition is a parameter value:
        /// the seal installs its condition's value as the op's `comptime`
        /// ([`CheckedOp::IfExpr`]).
        comptime_conditional,
        /// An instance method called through its type with the receiver as
        /// its first argument (`List[Int].__len__(xs)`, current Mojo's
        /// `T.method(value, …)` spelling), which the check typed as
        /// `xs.__len__()`: the seal installs the method call on the first
        /// argument in place of the call through the type.
        receiver_from_first_argument,
        /// A `comptime assert` condition that folds to the constant
        /// `False`: no instance reaching the assertion completes past it,
        /// as the pin's constraint-failure terminator ends a return path.
        failing_assertion,
    }
}

impl NodeFacts {
    /// The anonymous owner the occurrence's temporary materializes as
    /// ([`Self::materialized_temporary`]).
    pub fn materialized_owner(&self) -> Option<mojito_types::origin::OwnerId> {
        self.materialized_temporary
            .as_ref()
            .map(|temporary| temporary.owner)
    }

    /// The compile-time value the occurrence reads as a run-time value,
    /// and its literal target ([`DecidedOp::ParamConstant`]).
    pub fn param_constant(&self) -> Option<(&mojito_types::param_expr::ParamExpr, Option<&Ty>)> {
        match self.operation.as_deref() {
            Some(DecidedOp::ParamConstant {
                value,
                literal_target,
            }) => Some((value, literal_target.as_ref())),
            _ => None,
        }
    }

    /// [`Self::param_constant`], to rewrite in place.
    pub fn param_constant_mut(
        &mut self,
    ) -> Option<(&mut mojito_types::param_expr::ParamExpr, &mut Option<Ty>)> {
        match self.operation.as_deref_mut() {
            Some(DecidedOp::ParamConstant {
                value,
                literal_target,
            }) => Some((value, literal_target)),
            _ => None,
        }
    }

    /// Whether the occurrence holds an operation record: the compile-time
    /// value it reads ([`Self::param_constant`]).
    pub fn has_operation_record(&self) -> bool {
        self.param_constant().is_some()
    }

    /// Clear the occurrence's one operation record: the compile-time value
    /// it reads ([`Self::param_constant`]), which a later record of the
    /// occurrence replaces.
    pub fn clear_operation_record(&mut self) {
        if self.param_constant().is_some() {
            self.operation = None;
        }
    }

    /// The target the check materializes the occurrence's literal to.
    pub fn literal_materialization(&self) -> Option<&Ty> {
        match self.implicit_operation.as_deref() {
            Some(ImplicitOp::Materialize { target, .. }) => Some(target),
            _ => None,
        }
    }

    /// Replace every node the facts name through `map`: a spelled sugar's
    /// construction, and a match plan's operands, as an op's operands are
    /// relocated with it.
    pub fn map_operands(&mut self, map: &mut dyn NodeMap) {
        if let Some(construction) = &mut self.spelled_construction {
            *construction = map.expression(*construction);
        }
        if let Some(plan) = &self.match_plan {
            self.match_plan = Some(plan.map_operands(map));
        }
    }
}
