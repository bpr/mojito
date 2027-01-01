//! The check's emitted nodes as the handoff carries them.
//!
//! Each statement and expression node the check allocated holds the op it
//! was given when it was allocated, as upstream's emitters create each op
//! when they emit it.
//!
//! An op's operands are other emitted nodes, numbered by their position in
//! [`EmittedNodes`], not by the checked tables' ids. A field the check
//! decides after allocation (a declaration's symbol and signature, a call's
//! parameter grouping, a match's plan, a destructuring's leaf bindings) is
//! left empty in the op and stands as a fact on the node, as an attribute
//! on an op: every fact the handoff carries sits on a node. The seal
//! ([`Sealing`]), which the check runs over every declaration before the first
//! body and then over each statement as its check ends, composes each op with
//! its node's facts into the checked tables, and rejects an occurrence the check
//! emitted no node for ([`Unsealed`]).

mod seal;

pub use seal::{OpenStmt, SealSource, Sealing};

use crate::ast_type::{AstType, TableParam};
use crate::checked::{
    CheckedNodeId, CheckedOp, CheckedStmtId, CheckedSubscriptStore, CheckedSubscriptWriteBack,
    CheckedTruthinessCall, ImplicitConstruct, ImplicitOp, InteriorInvalidation,
    MaterializedTemporary, NodeFacts, RebindAssertion, occurrence_record,
};
use crate::fact_store::FactMap;
use mojito_common::owner::OwnerId;
use mojito_common::token::SourceSpan;
use std::collections::HashMap;

/// Every node the check emitted, and the index from occurrence to node.
#[derive(Debug, Clone, Default)]
pub struct EmittedNodes {
    pub expressions: Vec<EmittedExpr>,
    pub statements: Vec<EmittedStmt>,
    pub index: HashMap<SourceSpan, EmittedSlot>,
    /// The check's desugars, keyed as it keys them: a `with` statement's
    /// and a sequence destructuring's by the statement, a loop target's by
    /// the target.
    pub desugars: HashMap<SourceSpan, EmittedDesugar>,
    /// What the consumer of an expression makes of its value, keyed by the
    /// occurrence, since a module constant's initializer is consumed before its
    /// statement has a node.
    pub uses: FactMap<SourceSpan, ValueUse>,
}

impl EmittedNodes {
    /// The slot a root or body statement takes when no statement node
    /// holds its occurrence: the seal rejects it.
    pub const MISSING: CheckedStmtId = CheckedStmtId(u32::MAX);

    /// The expression node emitted for the occurrence `at`.
    pub fn expression(&self, at: &SourceSpan) -> Option<&EmittedExpr> {
        match self.index.get(at)? {
            EmittedSlot::Expression(id) => self.expressions.get(id.0 as usize),
            EmittedSlot::Statement(_) => None,
        }
    }

    /// The statement node emitted for the occurrence `at`.
    pub fn statement(&self, at: &SourceSpan) -> Option<&EmittedStmt> {
        match self.index.get(at)? {
            EmittedSlot::Statement(id) => self.statements.get(id.0 as usize),
            EmittedSlot::Expression(_) => None,
        }
    }

    /// The use of the value at `at`, the default where its consumer makes
    /// nothing of it.
    pub fn value_use(&self, at: &SourceSpan) -> &ValueUse {
        self.uses.get(at).unwrap_or(&ValueUse::EMPTY)
    }

    /// Every record the check left, by occurrence: the statements' facts,
    /// then the expressions'.
    pub fn records(&self) -> impl Iterator<Item = (&SourceSpan, &NodeFacts)> {
        self.statements
            .iter()
            .filter_map(|node| Some((&node.at, node.facts.as_deref()?)))
            .chain(
                self.expressions
                    .iter()
                    .filter_map(|node| Some((&node.at, node.facts.as_deref()?))),
            )
    }
}

occurrence_record! {
    /// What the consumer of a value makes of it, as upstream's consumer builds a
    /// value of its own over its operand's: no fact of the operand. The seal
    /// applies them in one order (`implicit_ops`).
    ValueUse
    facts {
        /// The parameter value the expression is read as. Most are the application
        /// of a function the check lifts the expression as: a compile-time `Int` or
        /// `Bool` expression of a body that it compiles to no parameter expression
        /// (`h(L[0])`, `n > 2`), written in a type or a parameter argument or bound
        /// by a local `comptime`, applies the function the emitter lifts over the
        /// binders it reads, by the name the check gave it. Two spellings of one
        /// expression over the same bindings carry one application, as the pin
        /// identifies them by structure. The seal makes it the outermost
        /// [`CheckedOp::ParamConstant`] over the occurrence.
        constant: TableParam,
        /// The construction the consumer makes of a display, an initializer list,
        /// a slice literal, a tuple, or a receiver it converts, at the type it takes
        /// the value at, as upstream's `InitializerUValue::emitAsCValue` emits the
        /// constructor call over the operands it kept. The seal hands its node over
        /// in the value's place.
        construction: CheckedNodeId,
        /// What the compile-time application of a direct call, a construction, or
        /// a static call applies, as upstream's `emitCallInParamContext` wraps the
        /// call its `CallEmitter` bound in `#pop.apply`. The check alone reads it:
        /// a run-time call is lowered from its node's own facts.
        applied_call: Box<crate::checked::CheckedCallContract>,
        /// The `@implicit` constructor's conversion of the value
        /// ([`ImplicitOp::Construct`]). A value is converted or normalized to an
        /// index, never both: recording either replaces the other.
        implicit_conversion: Box<ImplicitConstruct>,
        /// The exact `__mlir_index__` method an `Indexer` value is normalized
        /// through ([`ImplicitOp::IndexOf`]).
        index_normalization: String,
        /// The conversion that calls no constructor: a literal's materialization,
        /// a literal parameter constant's included, or a function's inflation.
        implicit_operation: Box<ImplicitOp>,
        /// The hidden slot a borrow holds the temporary in
        /// ([`ImplicitOp::MaterializeTemporary`]).
        materialized_temporary: MaterializedTemporary,
        /// A reference to the value's place: whether it is writable
        /// ([`ImplicitOp::Borrow`]).
        borrowed: bool,
        /// The type the value is read at, equal to its own per instance
        /// ([`ImplicitOp::Rebind`]).
        rebind_assertion: RebindAssertion,
        /// The interiors the consumer's write to the value's place ends: a
        /// store's, a `mut` argument's, or an in-place operator's. The seal puts
        /// them after those the expression's own evaluation ends
        /// ([`EffectFacts::invalidations`](crate::checked::EffectFacts::invalidations)).
        written: Vec<InteriorInvalidation>,
        /// The accessor pair a store or an augmented assignment writes the
        /// subscript's place through ([`CheckedSubscriptLValue::Store`]). The
        /// seal reads no value of the place then, and leaves out of its effects
        /// those of the getter's call, as it does for
        /// [`Self::subscript_write_back`].
        ///
        /// [`CheckedSubscriptLValue::Store`]: crate::checked::CheckedSubscriptLValue::Store
        subscript_store: Box<CheckedSubscriptStore>,
        /// The accessor pair a mutable borrow of the subscript's place is loaded
        /// and written back through ([`CheckedSubscriptLValue::WriteBack`]).
        ///
        /// [`CheckedSubscriptLValue::WriteBack`]: crate::checked::CheckedSubscriptLValue::WriteBack
        subscript_write_back: Box<CheckedSubscriptWriteBack>,
        /// The `__bool__` call a truthiness test of the value makes
        /// ([`ImplicitOp::Truthy`]).
        truthiness_call: Box<CheckedTruthinessCall>,
        /// The `Bool` parameter value a compile-time test of the condition takes,
        /// which the seal installs as the testing op's attribute
        /// ([`CheckedStmtOp::ComptimeIf`]'s `values`,
        /// [`CheckedStmtOp::ComptimeAssert`]'s `value`,
        /// [`CheckedMatchCase::condition_value`], [`CheckedOp::IfExpr`]'s
        /// `comptime`).
        ///
        /// [`CheckedStmtOp::ComptimeIf`]: crate::checked::CheckedStmtOp::ComptimeIf
        /// [`CheckedStmtOp::ComptimeAssert`]: crate::checked::CheckedStmtOp::ComptimeAssert
        /// [`CheckedMatchCase::condition_value`]: crate::checked::CheckedMatchCase::condition_value
        comptime_condition: TableParam,
        /// The `comptime assert`s of the builtin constructors a conversion of
        /// the value applies, as [`NodeFacts::instance_assertions`] holds those
        /// of the value's own op.
        conversion_assertions: Vec<(TableParam, String)>,
    }
    flags {
        /// See [`ImplicitOp::LoadNoCopy`].
        loaded,
        /// A condition tested for its truth, which is no `Bool`
        /// ([`ImplicitOp::Truthy`]).
        truthiness_condition,
        /// A place copied into an owning context, or as the receiver a call
        /// consumes ([`ImplicitOp::Copy`]).
        copied,
        /// A `^` value an explicit destructor call ends
        /// ([`TransferVerdict::Destroy`](crate::checked::TransferVerdict::Destroy)).
        destroyed,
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
        /// See [`ImplicitOp::Read`].
        register_passable_read,
        /// See [`ImplicitOp::Consume`].
        register_passable_consume,
    }
}

impl ValueUse {
    /// The anonymous owner the temporary materializes as
    /// ([`Self::materialized_temporary`]).
    pub fn materialized_owner(&self) -> Option<OwnerId> {
        self.materialized_temporary
            .as_ref()
            .map(|temporary| temporary.owner)
    }

    /// The type the literal converts to ([`ImplicitOp::Materialize`]).
    pub fn literal_materialization(&self) -> Option<AstType> {
        match self.implicit_operation.as_deref() {
            Some(ImplicitOp::Materialize { target }) => Some(*target),
            _ => None,
        }
    }

    /// Drop the literal's conversion ([`Self::literal_materialization`]), and
    /// no other operation.
    pub fn clear_literal_materialization(&mut self) {
        if self.literal_materialization().is_some() {
            self.implicit_operation = None;
        }
    }

    /// Put what the consumer's write ends ([`Self::written`]) after `ended`,
    /// what the expression's own evaluation does, each once.
    pub fn append_written(&self, ended: &mut Vec<InteriorInvalidation>) {
        for written in self.written.iter().flatten() {
            if !ended.contains(written) {
                ended.push(written.clone());
            }
        }
    }
}

/// One emitted expression node.
#[derive(Debug, Clone)]
pub struct EmittedExpr {
    pub at: SourceSpan,
    /// Set when the node is allocated and never changed; `None` only where
    /// an operand had no node, which the handoff counts
    /// (`emit.opless_nodes`) and the seal rejects.
    pub op: Option<CheckedOp>,
    /// For each operand position whose lifted applications the check
    /// decides (a call's bracket argument, a subscript key, a function
    /// type), the nodes under it in walk order: the candidates the
    /// applications are chosen from.
    pub applications: Vec<Vec<CheckedNodeId>>,
    /// A comprehension's clauses' written loop targets, `None` for an `if`
    /// clause: the occurrence a target's desugar is keyed by.
    pub loop_targets: Vec<Option<SourceSpan>>,
    /// The facts the check set on the node, as attributes on an op; `None`
    /// where it set none.
    pub facts: Option<Box<NodeFacts>>,
}

/// One emitted statement node.
#[derive(Debug, Clone)]
pub struct EmittedStmt {
    pub at: SourceSpan,
    /// As [`EmittedExpr::op`].
    pub op: Option<crate::checked::CheckedStmtOp>,
    /// A variable declaration's annotation's nodes in walk order, the
    /// candidates its lifted applications are chosen from.
    pub applications: Vec<CheckedNodeId>,
    /// A `for` statement's written loop target: the occurrence its
    /// desugar is keyed by.
    pub loop_target: Option<SourceSpan>,
    /// As [`EmittedExpr::facts`].
    pub facts: Option<Box<NodeFacts>>,
}

/// One desugar the check made: the nodes of the statements that replace
/// the statement, or, for a loop target, that run first in each iteration
/// of a loop binding `binder`.
#[derive(Debug, Clone)]
pub struct EmittedDesugar {
    pub statements: Vec<CheckedStmtId>,
    pub binder: Option<String>,
}

/// A node's arena and position in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmittedSlot {
    Statement(CheckedStmtId),
    Expression(CheckedNodeId),
}

/// The occurrences the seal found no emitted node or op for: how many,
/// and the first whose location it knew.
#[derive(Debug, Default)]
pub struct Unsealed {
    pub(crate) count: u64,
    pub(crate) first: Option<SourceSpan>,
}

impl Unsealed {
    /// One more occurrence with no node, at `at` where it is known.
    fn miss(&mut self, at: Option<&SourceSpan>) {
        self.count += 1;
        if let Some(at) = at {
            self.locate(at);
        }
    }

    /// `at` as the first located occurrence with no node, unless one is
    /// already known.
    fn locate(&mut self, at: &SourceSpan) {
        if self.first.is_none() {
            self.first = Some(at.clone());
        }
    }
}

impl std::fmt::Display for Unsealed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the check emitted no node for {} occurrence(s)",
            self.count
        )?;
        match &self.first {
            Some(at) => write!(
                f,
                ", the first at {}:{:?}",
                at.source.as_deref().unwrap_or("<main>"),
                at.span
            ),
            None => Ok(()),
        }
    }
}

/// Whether a sugar whose emitted op is `op` is one the sealed tables
/// replace by the construction the check spelled for it.
const fn substituted(op: &CheckedOp) -> bool {
    matches!(
        op,
        CheckedOp::BraceLit(..)
            | CheckedOp::InitializerList { .. }
            | CheckedOp::ListLit(..)
            | CheckedOp::TupleLit(..)
            | CheckedOp::TString { .. }
            | CheckedOp::Identifier(..)
            | CheckedOp::Member { .. }
            | CheckedOp::Call { .. }
            | CheckedOp::MethodCall { .. }
            | CheckedOp::Invoke { .. }
            | CheckedOp::Index { .. }
            | CheckedOp::MultiIndex { .. }
            | CheckedOp::SliceLiteral { .. }
            | CheckedOp::Int(_)
            | CheckedOp::Float(_)
            | CheckedOp::Bool(_)
            | CheckedOp::Str(_)
    )
}
