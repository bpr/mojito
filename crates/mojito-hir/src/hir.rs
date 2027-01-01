//! Stage 4: lower the checked statement and expression nodes into a
//! **region tree** of basic blocks, as upstream's parser and
//! `LowerSemanticCF` build `hlcf` ops.
//!
//! A straight-line statement is an [`HirStmt`], its checked node and the slots
//! it declares or writes, which the emitter builds from the node as upstream's
//! `StmtParser` does. The condition or iterable of a control-flow op stays a
//! *nested* expression over checked nodes ([`HirExpr`]).
//!
//! A [`Cfg`] is built per function body (or the top-level statement list) via
//! [`Cfg::build_checked_fn`]. Its [`Cfg::root`] region holds the body's
//! blocks, entry first; every block ends in exactly one [`Terminator`]. A
//! run-time `if` is an [`HirInstr::If`] (`hlcf.if`), a `while`/`for` a
//! labeled [`HirInstr::Loop`] (`hlcf.loop`), a `comptime if` an
//! [`HirInstr::ComptimeIf`] (`hlcf.comptime.if`), and a `comptime for` an
//! [`HirInstr::ComptimeFor`] (`hlcf.comptime.for`), and a `try` an
//! [`HirInstr::Try`] (`lit.try`), each holding its own regions;
//! `break`/`continue` are region terminators naming their loop, no
//! terminator jumps between blocks, and every region is one block. A
//! comprehension's clauses lower to the same loops and conditionals, a nest of
//! its own beside the statement that evaluates it ([`HirComprehension`]). Each
//! declaration's slot is numbered here and recorded by its checked binding in
//! [`Cfg::bindings`], by which the emitter resolves a name.

use mojito_checked::ast_type::{AstType, TableParam};
use mojito_checked::checked::{
    CaseCluster, CheckedCommand, CheckedComprehensionBinding, CheckedComprehensionClause,
    CheckedCondition, CheckedExpr, CheckedMatchCase, CheckedNodeId, CheckedOp, CheckedPathRead,
    CheckedStmtId, CheckedStmtOp, CheckedTables, Discard, EmittedArm, GepIndex, IterationProtocol,
    MatchEmission, ResidualCase,
};
use mojito_common::owner::OwnerId;
use mojito_common::slot::{SHADOW_SLOT_TAG, VarId};
use petgraph::stable_graph::{NodeIndex, StableGraph};
use pliron::context::Context;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// One checked expression as the CFG holds it: its node, which carries its
/// op and attributes, with its operands' trees and the storage it denotes.
#[derive(Debug, Clone)]
pub struct HirExpr {
    pub node: CheckedNodeId,
    /// The checked operands' trees, in [`CheckedOp::operands`] order.
    /// Downstream passes use these identities rather than recovering facts by
    /// comparing source spans.
    pub children: Vec<Self>,
    /// Fully checked place shape when this expression denotes storage. This is
    /// independent of runtime `VarId` assignment and survives name shadowing.
    pub place: Option<HirPlace>,
}

impl HirExpr {
    /// Expression `id` of `tables`: the node, its operands' trees, and the
    /// place it denotes.
    ///
    /// # Panics
    ///
    /// When `id` is no node of `tables`.
    pub fn of(tables: &CheckedTables, id: CheckedNodeId) -> Self {
        let node = tables
            .expression(id)
            .expect("a checked operand names a node of its tables");
        Self {
            node: id,
            children: node
                .op
                .operands()
                .into_iter()
                .map(|operand| Self::of(tables, operand))
                .collect(),
            place: HirPlace::of(tables, node),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HirPlace {
    pub owner: mojito_common::owner::OwnerId,
    pub root_ty: AstType,
    pub projections: Vec<HirPlaceProjection>,
    pub ty: AstType,
}

impl HirPlace {
    /// The place checked expression `node` of `tables` denotes.
    fn of(tables: &CheckedTables, node: &CheckedExpr) -> Option<Self> {
        match &node.op {
            CheckedOp::Identifier(..) => Some(Self {
                owner: node.binding?,
                root_ty: node.place_ty?,
                projections: Vec::new(),
                ty: node.place_ty?,
            }),
            CheckedOp::Member { object, field, .. } => {
                let base = tables.expression(*object)?;
                let mut place = Self::of(tables, base)?;
                let ty = node.place_ty?;
                let base_ty = place.ty;
                place.projections.push(HirPlaceProjection {
                    kind: HirPlaceProjectionKind::Field(field.clone()),
                    base_ty,
                    ty,
                });
                place.ty = ty;
                Some(place)
            }
            CheckedOp::Index { object, index, .. } => {
                let base = tables.expression(*object)?;
                let mut place = Self::of(tables, base)?;
                let ty = node.place_ty?;
                let base_ty = place.ty;
                // A type-keyed accessor's key is an attribute: its place is
                // the accessor's reference result, never a projection.
                let mojito_checked::checked::CheckedParamArg::Value(index) = index else {
                    return None;
                };
                place.projections.push(HirPlaceProjection {
                    kind: HirPlaceProjectionKind::Index(*index),
                    base_ty,
                    ty,
                });
                place.ty = ty;
                Some(place)
            }
            // A storage's payload projection (`storage[T]` on a field,
            // `v[String]`) is the tagged payload place.
            CheckedOp::Variant {
                op: mojito_checked::checked::VariantOp::Project { index, .. },
                operands,
                ..
            } => {
                let base = tables.expression(*operands.first()?)?;
                let mut place = Self::of(tables, base)?;
                let ty = node.place_ty?;
                let base_ty = place.ty;
                place.projections.push(HirPlaceProjection {
                    kind: HirPlaceProjectionKind::Variant(*index),
                    base_ty,
                    ty,
                });
                place.ty = ty;
                Some(place)
            }
            // A `rebind` of a place denotes the place's storage; the emitter
            // retypes it to the rebind's target. A use of its operand's value
            // where it lies (a borrow, a copy, an uncopied load, a temporary's
            // slot) denotes the place its operand denotes.
            CheckedOp::Implicit { op, operand }
                if op.is_use()
                    || matches!(op, mojito_checked::checked::ImplicitOp::Rebind { .. }) =>
            {
                Self::of(tables, tables.expression(*operand)?)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HirPlaceProjection {
    pub kind: HirPlaceProjectionKind,
    pub base_ty: AstType,
    pub ty: AstType,
}

#[derive(Debug, Clone)]
pub enum HirPlaceProjectionKind {
    Field(String),
    Index(CheckedNodeId),
    Variant(GepIndex),
}

/// One straight-line checked statement, which the emitter builds from its node.
#[derive(Debug, Clone)]
pub struct HirStmt {
    pub node: CheckedStmtId,
    /// The slots the statement declares or writes, under HIR's runtime names
    /// for them: a declaration's or an assignment's one, a `_` discard's fresh
    /// one when it binds its value, or those of the leaves a destructuring's
    /// target declares, in source order.
    pub slots: Vec<VarId>,
}

pub type BlockId = NodeIndex;

/// One straight-line instruction inside a basic block. Control flow lives in the
/// block's [`Terminator`], never here.
#[derive(Debug, Clone)]
pub enum HirInstr {
    /// Hold an owned iterable in the slot `dest`, which its `__iter__` reads.
    HoldIterable { dest: VarId, expr: HirExpr },
    /// Bind a concrete borrowed collection place without invoking its
    /// value-copy lifecycle. `origin` names the checker-proven interior
    /// generation retained by the iterator. The emitter lowers this to an
    /// explicit place load plus a `mojito.loans_establish`; it is not a VM
    /// type-name special case.
    BorrowIter {
        dest: VarId,
        expr: HirExpr,
        origin: mojito_checked::checked::ParamKey,
        /// Whether the loop binds the yielded references mutably (`for ref x`
        /// over a mutable source): the retained loan is then exclusive against
        /// a whole-place loan of the same source, a value loop's is shared.
        mutable: bool,
    },
    /// A straight-line statement.
    Stmt(HirStmt),
    /// The innermost step of comprehension `comprehension`'s clauses: insert
    /// the element `value`, under `key` in a dictionary, into the slot
    /// `collection`, by the insertion method the check selected.
    InsertElement {
        comprehension: CheckedNodeId,
        collection: VarId,
        key: Option<HirExpr>,
        value: HirExpr,
    },
    /// `binding`, whose declaration a `match`'s emission does not run, names
    /// `slot`, which holds its value: another case's read of the same path, or
    /// a cluster's discriminant.
    Alias { binding: OwnerId, slot: VarId },
    /// A liveness anchor: `var` is read for analysis but not at runtime. Emitted at
    /// a loop exit to keep a split iteration source live through the loop (its only
    /// other use is `GetIter` before the loop), so ASAP-drop does not destroy it
    /// while a borrowing iterator still refers to its storage.
    KeepAlive(VarId),
    /// Iterator protocol: `dest = source.__iter__()`, the iterable in
    /// `source` normalized to the *iterator* in `dest`. `source` retains the
    /// live iterable (kept in its own slot and dropped after the loop) so a
    /// borrowing iterator does not clobber its only owner. Emitted once
    /// before the loop header.
    GetIter {
        source: VarId,
        dest: VarId,
        protocol: mojito_checked::checked::IterationProtocol,
    },
    /// Iterator protocol: `raw = iter.__next__()`, a call of the
    /// typed-raising `__next__` whose error leaves through the enclosing
    /// [`HirInstr::Try`], as upstream's `emitForStmt` calls it inside a
    /// `lit.try` whose handler leaves the loop.
    CallNext {
        iter: VarId,
        raw: VarId,
        /// Exact checker-selected reference/value result and effect contract.
        call: mojito_checked::checked::CheckedIteratorCall,
        /// The checked exhaustion type the call raises.
        error: AstType,
        /// The binding plan's yielded type `raw` holds.
        element_ty: AstType,
        /// The iterable, where the call is reported.
        iterable: CheckedNodeId,
    },
    /// Adapt one raw iterator result into the user-visible target. This executes
    /// only in the yielded body, so reference copies and value moves never run on
    /// the `StopIteration` edge. `iter` is the iterator-object slot whose source
    /// loans a borrowed reference binding re-establishes on itself.
    BindIteration {
        raw: VarId,
        dest: VarId,
        iter: VarId,
        plan: mojito_checked::checked::CheckedIterationBinding,
        binding: mojito_common::owner::OwnerId,
        /// The slots a `return` in the loop's body keeps live until its value
        /// is read: the current element, then the iterator, then an iterable
        /// the loop holds. The yielded slot is not listed, since the binding
        /// always consumes it.
        cleanup: Vec<VarId>,
    },
    /// `lit.try`: `body`, then the `except` handler a raise names when it
    /// raises, `orelse` when it completes, and `finalbody` on every exit.
    /// Every part that completes ends in [`Terminator::TryYield`]; a
    /// `break`/`continue` in a part names the enclosing loop it leaves.
    /// `routes` names the handler each raised type enters when there are
    /// several. A `try` without handlers that the check made re-raise its
    /// body's errors has `error_ty`, the type they unify to, and
    /// `reraise_conversion`, that error's conversion to the type its
    /// enclosing handler takes; otherwise the first raise types its slot.
    Try {
        body: HirRegion,
        handlers: Vec<HirExcept>,
        orelse: Option<HirRegion>,
        finalbody: Option<HirRegion>,
        routes: Vec<mojito_checked::checked::CheckedRaiseRoute>,
        error_ty: Option<AstType>,
        reraise_conversion: Option<Box<mojito_checked::checked::ConversionMaterialization>>,
    },
    /// `hlcf.if`: `then` when the checked condition `cond` holds, else each
    /// of `elifs` in order, else `orelse`. Every arm that completes ends in
    /// [`Terminator::Yield`].
    If {
        cond: HirExpr,
        then: HirRegion,
        elifs: Vec<HirElif>,
        orelse: HirRegion,
    },
    /// `hlcf.comptime.if`: one arm per condition in `values`, then
    /// `orelse`. Each condition is the `Bool` parameter value the check
    /// recorded, the op's `i1` attribute (`None` where it recorded none);
    /// every arm that completes ends in [`Terminator::ComptimeYield`]. The
    /// elaborator keeps one arm, after ownership has decided all of them.
    ComptimeIf {
        values: Vec<Option<TableParam>>,
        arms: Vec<HirRegion>,
        orelse: HirRegion,
    },
    /// `kgen.param.assert`: a compile-time assertion, its condition the
    /// `Bool` parameter value the check recorded (`None` where it recorded
    /// none), and its message the parameter expression the check recorded.
    /// The elaborator judges it per reached instance. One the check proved
    /// to fail ends its block in [`Terminator::Unreachable`].
    ComptimeAssert {
        value: Option<TableParam>,
        message: Option<TableParam>,
    },
    /// `hlcf.loop`, labeled `label` (unique in its function, as
    /// `LowerSemanticCF` numbers loops): `body` runs until a
    /// [`Terminator::Break`] names it, and [`Terminator::Continue`] starts
    /// the next iteration. A `while`/`for` body opens with an [`HirInstr::If`]
    /// on its condition or has-next flag whose else arm holds the loop's
    /// `else` body and then breaks.
    Loop { label: u32, body: HirRegion },
    /// `hlcf.comptime.for`: the iterable is a compile-time sequence the
    /// emitter lowers as parameter expressions, stepped by the iterator
    /// protocol `iteration` the check recorded, the op's attributes (`None`
    /// where it recorded none); the loop variable `var` is the checked binding
    /// `binding`, an alias of the element over the loop's iterator with no
    /// slot. `body` ends an iteration with [`Terminator::ComptimeContinue`]
    /// and leaves the loop with [`Terminator::ComptimeBreak`]. `orelse` is the
    /// arm taken when the iterator's `has_next` fails, ended by
    /// [`Terminator::ComptimeBreak`]: the emitter opens the body with that
    /// test, as `LowerSemanticCF` leaves it. The elaborator unrolls it.
    ComptimeFor {
        iter: HirExpr,
        iteration: Option<Box<mojito_checked::checked::ComptimeIteration>>,
        var: String,
        binding: Option<mojito_common::owner::OwnerId>,
        body: HirRegion,
        orelse: HirRegion,
    },
    /// `hlcf.match`: `cases` tried in order, each a region that tests its
    /// pattern and runs its body — a failed test or guard ends in
    /// [`Terminator::MatchNext`], a body that completes in
    /// [`Terminator::MatchComplete`] — then `orelse` when none matched,
    /// ended by [`Terminator::Yield`], or by [`Terminator::Unreachable`]
    /// when a case concludes the match. A `break`/`continue` in a case
    /// names the enclosing loop.
    Match {
        cases: Vec<HirRegion>,
        orelse: HirRegion,
    },
}

/// A region of a region op: its one block, a node of its [`Cfg::g`].
#[derive(Debug, Clone, Default)]
pub struct HirRegion {
    pub block: BlockId,
}

/// One `elif` arm: the region computing its condition, ended by
/// [`Terminator::ElifCond`], and the arm itself.
#[derive(Debug, Clone)]
pub struct HirElif {
    pub cond: HirRegion,
    pub then: HirRegion,
}

/// An [`HirInstr::Try`]'s `except` part: its handler's checked `binding`
/// and `slot` when it names the error, the type of its error slot, and its
/// region, whose scope the handler's name is declared in.
#[derive(Debug, Clone)]
pub struct HirExcept {
    pub binding: Option<OwnerId>,
    pub slot: Option<VarId>,
    pub error_ty: Option<AstType>,
    pub body: HirRegion,
}

/// A comprehension, as upstream's `emitComprehension` emits it.
///
/// The slot `collection` holds the collection it builds, and `clauses` is the
/// nest of `for` loops and `hlcf.if`s around the element's insertion
/// ([`HirInstr::InsertElement`]). Their block has no terminator: its
/// instructions run where the expression is evaluated, between the
/// collection's construction and its move out of its slot.
#[derive(Debug, Clone)]
pub struct HirComprehension {
    pub collection: VarId,
    pub clauses: HirRegion,
}

/// The loop a `break`/`continue` leaves: a labeled [`HirInstr::Loop`] or
/// the innermost [`HirInstr::ComptimeFor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopTarget {
    Loop(u32),
    ComptimeFor,
}

/// How a block hands control to its successor(s). Exactly one per block.
#[derive(Debug, Clone)]
pub enum Terminator {
    /// The end of the body: falls off it, or returns the value of a function
    /// lifted for one expression.
    End(Option<CheckedNodeId>),
    /// The block's last statement ends it: a `return`, a `raise`, or a call
    /// whose result is `Never`.
    Statement,
    /// `lit.try.yield`: an [`HirInstr::Try`] part completed, and the `try`
    /// continues to its `else`/`finally`.
    TryYield,
    /// `hlcf.yield`: an [`HirInstr::If`] arm completed.
    Yield,
    /// `hlcf.comptime.yield`: an [`HirInstr::ComptimeIf`] arm completed.
    ComptimeYield,
    /// `hlcf.if.elifcond.yield`: an elif condition region's `Bool`.
    ElifCond(HirExpr),
    /// `hlcf.break`: leave the [`HirInstr::Loop`] labeled so.
    Break(u32),
    /// `hlcf.continue`: start the next iteration of the loop labeled so.
    Continue(u32),
    /// `hlcf.comptime.for.break`: leave the innermost
    /// [`HirInstr::ComptimeFor`].
    ComptimeBreak,
    /// `hlcf.comptime.for.continue`: end this iteration of the innermost
    /// [`HirInstr::ComptimeFor`].
    ComptimeContinue,
    /// `hlcf.match.next`: the innermost [`HirInstr::Match`] case did not
    /// match; try the next.
    MatchNext,
    /// `hlcf.match.complete`: the innermost [`HirInstr::Match`] case ran;
    /// leave the op.
    MatchComplete,
    /// `hlcf.unreachable`: no execution reaches the region's end — a case
    /// earlier ones cover, the fall-through of a `match` whose cases cover
    /// its subject, or the rest of a block after a `comptime assert` whose
    /// condition folds to `False`.
    Unreachable,
}

#[derive(Debug, Default)]
pub struct BasicBlock {
    pub instrs: Vec<HirInstr>,
    /// The checked statement each of `instrs` lowers, at the same index, whose
    /// location the ops the emitter lowers it to take.
    pub statements: Vec<Option<CheckedStmtId>>,
    pub term: Option<Terminator>,
}

/// The name prefix of a `_ = value` discard's fresh slot.
///
/// The discard binds its value to the slot, which takes the value's storage,
/// so a `^` transfer hands its source's slot over without the move
/// initializer.
pub const DISCARD_SLOT: &str = "$discard_s";

/// The region tree for one function body / statement list: [`Cfg::g`] is the
/// block arena, and holds no edges.
#[derive(Debug)]
pub struct Cfg {
    pub g: StableGraph<BasicBlock, ()>,
    /// The body's region: its blocks, entry first. Region ops nest the rest.
    pub root: HirRegion,
    pub entry: BlockId,
    /// The variable interner table: `vars[id as usize]` is the name that `id`
    /// was assigned. Exposed so the emitter can seed its own interner and keep
    /// `VarId`s consistent across the two IRs.
    pub vars: Vec<String>,
    /// The number of leading `vars` that are the function's **parameters**, in
    /// declaration order (so `vars[0..n_params]` are the params). The call ABI: a
    /// caller binds its argument values to these var slots. `0` for the top-level
    /// block and for bodies built without a parameter list.
    pub n_params: usize,
    /// The program's typed semantic nodes and declarations, shared (not
    /// copied) with every other function's lowering. Kept by stable node id;
    /// a CFG is handed its body's statement ids and finds no node by location.
    pub checked: Arc<CheckedTables>,
    /// The slot of each checked binding this CFG declared or was seeded
    /// with, a comprehension clause's included.
    pub bindings: HashMap<OwnerId, VarId>,
    /// Each comprehension this CFG's expressions evaluate, by its node.
    pub comprehensions: HashMap<CheckedNodeId, HirComprehension>,
    /// The statement nodes of the body this CFG lowers.
    pub body: Vec<CheckedStmtId>,
}

impl Cfg {
    /// Lower a function body whose `params` (in declaration order) seed the
    /// variable interner **first**, so `VarId`s `0..params.len()` are the
    /// parameters — the call ABI the emitter and the VM rely on to bind
    /// arguments. The final fall-through block gets an implicit `return None`.
    /// `checked` holds the body's nodes, and `ctx` the types they were checked in.
    pub fn build_checked_fn(
        ctx: &Context,
        checked: &Arc<CheckedTables>,
        params: &[String],
        body: &[CheckedStmtId],
    ) -> Self {
        Self::build_fn_with_context(ctx, params, HashSet::new(), body, None, Arc::clone(checked))
    }

    /// [`Cfg::build_checked_fn`] for a nested `def` whose immutable captures
    /// a body assignment shadows rather than writes.
    pub fn build_checked_fn_with_captures(
        ctx: &Context,
        checked: &Arc<CheckedTables>,
        params: &[String],
        shadow_captures: HashSet<String>,
        body: &[CheckedStmtId],
    ) -> Self {
        Self::build_fn_with_context(
            ctx,
            params,
            shadow_captures,
            body,
            None,
            Arc::clone(checked),
        )
    }

    /// [`Cfg::build_checked_fn`] for an expression thunk: the `prologue`
    /// statements, then `return value`.
    pub fn build_checked_thunk(
        ctx: &Context,
        checked: &Arc<CheckedTables>,
        params: &[String],
        prologue: &[CheckedStmtId],
        value: CheckedNodeId,
    ) -> Self {
        Self::build_fn_with_context(
            ctx,
            params,
            HashSet::new(),
            prologue,
            Some(value),
            Arc::clone(checked),
        )
    }

    /// The run-time spelling of a read of `binding`, written `written`: its
    /// slot's name, or as written for a name that reads no slot.
    pub fn spelling<'a>(&'a self, binding: Option<OwnerId>, written: &'a str) -> &'a str {
        binding
            .and_then(|binding| self.bindings.get(&binding))
            .and_then(|slot| self.vars.get(*slot as usize))
            .map_or(written, String::as_str)
    }

    // --- Read-only accessors (so tests/analysis need not import `petgraph`) ---

    pub fn node_count(&self) -> usize {
        self.g.node_count()
    }
    pub fn edge_count(&self) -> usize {
        self.g.edge_count()
    }
    pub fn block(&self, b: BlockId) -> &BasicBlock {
        &self.g[b]
    }
    pub fn term(&self, b: BlockId) -> Option<&Terminator> {
        self.g[b].term.as_ref()
    }

    fn build_fn_with_context(
        ctx: &Context,
        params: &[String],
        shadow_captures: HashSet<String>,
        body: &[CheckedStmtId],
        returned: Option<CheckedNodeId>,
        checked: Arc<CheckedTables>,
    ) -> Self {
        let mut g = StableGraph::new();
        let entry = g.add_node(BasicBlock::default());
        let mut vars = params.to_vec();
        let mut lower = Lower {
            ctx,
            g,
            cur: entry,
            loops: Vec::new(),
            next_label: 0,
            vars: Vec::new(),
            captures: shadow_captures,
            checked,
            bindings: HashMap::new(),
            comprehensions: HashMap::new(),
            statement: None,
        };
        let checked = Arc::clone(&lower.checked);
        let body = checked.live_statements(ctx, body);
        let explicit = explicit_local_names(ctx, &checked, body);
        let mut implicit = HashSet::new();
        collect_function_implicit_names(ctx, &checked, body, &explicit, &mut implicit);
        let mut implicit: Vec<_> = implicit.into_iter().collect();
        implicit.sort();
        for name in implicit {
            if !vars.contains(&name) {
                vars.push(name);
            }
        }
        lower.vars = vars;
        for id in body {
            lower.stmt(*id);
        }
        lower.seal(Terminator::End(returned));
        lower.finish(entry, params.len(), body.to_vec())
    }
}

fn collect_function_implicit_names(
    ctx: &Context,
    checked: &CheckedTables,
    body: &[CheckedStmtId],
    explicit: &HashSet<String>,
    names: &mut HashSet<String>,
) {
    for statement in checked
        .live_statements(ctx, body)
        .iter()
        .filter_map(|id| checked.statement(*id))
    {
        let bodies: Vec<&[CheckedStmtId]> = match &statement.op {
            CheckedStmtOp::Assign { name, .. } => {
                if name != "_" && !explicit.contains(name) {
                    names.insert(name.clone());
                }
                Vec::new()
            }
            CheckedStmtOp::If { branches, orelse }
            | CheckedStmtOp::ComptimeIf {
                branches, orelse, ..
            } => branches
                .iter()
                .map(|(_, body)| body.as_slice())
                .chain(orelse.as_deref())
                .collect(),
            CheckedStmtOp::While { body, orelse, .. } | CheckedStmtOp::For { body, orelse, .. } => {
                std::iter::once(body.as_slice())
                    .chain(orelse.as_deref())
                    .collect()
            }
            CheckedStmtOp::Try {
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
            CheckedStmtOp::ComptimeFor { body, .. }
            | CheckedStmtOp::With { body, .. }
            | CheckedStmtOp::Scope(body) => vec![body.as_slice()],
            CheckedStmtOp::Match { .. }
            | CheckedStmtOp::ComptimeMatch { .. }
            | CheckedStmtOp::Guard { .. } => statement.op.bodies(),
            _ => Vec::new(),
        };
        for body in bodies {
            collect_function_implicit_names(ctx, checked, body, explicit, names);
        }
    }
}

/// What a pattern's emission has read, upstream's
/// `PatternEmitState::pathValues`: per match-wide path id, the slot holding
/// the path's value. A case region, a cluster's arm,
/// and a `|` alternative each start from a copy, so a read one makes is
/// not seen by its siblings.
#[derive(Clone, Default)]
struct PatternState {
    paths: HashMap<u32, VarId>,
}

/// What a `for` loop binds and iterates: a `for` statement's, or a
/// comprehension's `for` clause's.
struct ForHeader<'a> {
    var: &'a str,
    binding: OwnerId,
    iter: CheckedNodeId,
    protocol: Option<&'a IterationProtocol>,
}

/// The comprehension whose clauses are lowered, and the element its innermost
/// clause inserts.
struct ClauseNest {
    comprehension: CheckedNodeId,
    collection: VarId,
    key: Option<CheckedNodeId>,
    value: CheckedNodeId,
}

/// Lowering cursor: appends to the "current" block of the region being
/// built. Invariant: `cur` is the current insertion point; a block gets its
/// terminator exactly once, via [`Lower::seal`].
struct Lower<'c> {
    /// The context the checked types are held in.
    ctx: &'c Context,
    g: StableGraph<BasicBlock, ()>,
    cur: BlockId,
    /// Innermost-last stack of enclosing loops.
    loops: Vec<LoopTarget>,
    /// The next loop label free in this function.
    next_label: u32,
    /// Interner: a variable name's first appearance assigns its `VarId`.
    vars: Vec<String>,
    captures: HashSet<String>,
    /// The program's checked tables, shared with every other lowering.
    checked: Arc<CheckedTables>,
    /// The slot of each checked binding declared so far.
    bindings: HashMap<OwnerId, VarId>,
    /// The comprehensions lowered so far.
    comprehensions: HashMap<CheckedNodeId, HirComprehension>,
    /// The statement being lowered, which each instruction pushed lowers.
    statement: Option<CheckedStmtId>,
}

impl Lower<'_> {
    /// A region of its own: a fresh block that `build` lowers into, sealed
    /// with the terminator `build` returns unless a `return`, `break`, or
    /// `continue` sealed it already.
    fn region(&mut self, build: impl FnOnce(&mut Self) -> Terminator) -> HirRegion {
        let cur = self.cur;
        let block = self.g.add_node(BasicBlock::default());
        self.cur = block;
        let end = build(self);
        self.seal(end);
        self.cur = cur;
        HirRegion { block }
    }

    /// A fresh loop label.
    const fn label(&mut self) -> u32 {
        self.next_label += 1;
        self.next_label - 1
    }

    /// Append `i` to the current block. Dead statements are erased before
    /// they lower ([`CheckedTables::live_statements`]), and `push` still
    /// never appends to a sealed block: every region stays one block.
    fn push(&mut self, i: HirInstr) {
        let block = &mut self.g[self.cur];
        if block.term.is_none() {
            block.instrs.push(i);
            block.statements.push(self.statement);
        }
    }

    /// Give `cur` its terminator — but only if it isn't already sealed (a
    /// `break`/`continue`/`return` inside a body may have sealed it first, in
    /// which case this is a no-op).
    fn seal(&mut self, t: Terminator) {
        if self.g[self.cur].term.is_none() {
            self.g[self.cur].term = Some(t);
        }
    }

    /// Intern a variable name to a stable `VarId`.
    fn var(&mut self, name: &str) -> VarId {
        if let Some(i) = self.vars.iter().position(|n| n == name) {
            i as VarId
        } else {
            self.vars.push(name.to_string());
            (self.vars.len() - 1) as VarId
        }
    }

    fn finish(self, entry: BlockId, n_params: usize, body: Vec<CheckedStmtId>) -> Cfg {
        Cfg {
            g: self.g,
            root: HirRegion { block: entry },
            entry,
            vars: self.vars,
            n_params,
            checked: self.checked,
            bindings: self.bindings,
            comprehensions: self.comprehensions,
            body,
        }
    }

    /// A slot for a declaration of `name`. A source name can denote several
    /// checker bindings, in nested scopes or sibling ones, so a slot already
    /// assigned to an earlier declaration is never recycled.
    fn declare_var(&mut self, name: &str) -> VarId {
        if self.vars.iter().any(|candidate| candidate == name) {
            self.shadow_var(name)
        } else {
            self.var(name)
        }
    }

    /// A fresh slot for a binding of `name` another slot has the name of.
    fn shadow_var(&mut self, name: &str) -> VarId {
        self.var(&format!("{name}{SHADOW_SLOT_TAG}{}", self.vars.len()))
    }

    /// [`Lower::declare_var`] for a declaration of checked `binding`, whose
    /// slot later reads of the binding resolve to.
    fn declare_binding(&mut self, name: &str, binding: Option<OwnerId>) -> VarId {
        let slot = self.declare_var(name);
        if let Some(binding) = binding {
            self.bindings.insert(binding, slot);
        }
        slot
    }

    /// Declare an `except` name's slot: the slot the
    /// frame already gave its binding, else its own spelling unless a slot
    /// of the frame already has it, then one suffixed by its binding.
    fn declare_handler(&mut self, binding: Option<OwnerId>, name: &str) -> VarId {
        let declared = binding.and_then(|binding| self.bindings.get(&binding).copied());
        let runtime = match (declared, binding) {
            (Some(slot), _) => self.vars[slot as usize].clone(),
            (None, Some(binding)) if self.vars.iter().any(|candidate| candidate == name) => {
                format!("{name}$binding{}", binding.0)
            }
            _ => name.to_string(),
        };
        let slot = self.var(&runtime);
        if let Some(binding) = binding {
            self.bindings.insert(binding, slot);
        }
        slot
    }

    /// Expression `id` evaluated in this frame, its comprehensions lowered.
    fn expr(&mut self, id: CheckedNodeId) -> HirExpr {
        self.lower_comprehensions(id);
        HirExpr::of(&self.checked, id)
    }

    /// Lower the comprehensions under `id`. Compile-time parameter arguments,
    /// t-string parts, and a lambda's `def` are of no slot of this frame, so
    /// the walk skips them.
    fn lower_comprehensions(&mut self, id: CheckedNodeId) {
        let checked = Arc::clone(&self.checked);
        let Some(node) = checked.expression(id) else {
            return;
        };
        let CheckedOp::Comprehension {
            clauses,
            key,
            value,
            ..
        } = &node.op
        else {
            for operand in named_operands(&node.op) {
                self.lower_comprehensions(operand);
            }
            return;
        };
        let collection = self.var(&format!("$comprehension{}", self.vars.len()));
        let block = self.g.add_node(BasicBlock::default());
        let enclosing = std::mem::replace(&mut self.cur, block);
        let nest = ClauseNest {
            comprehension: id,
            collection,
            key: *key,
            value: *value,
        };
        self.clauses(&nest, clauses, &node.comprehension_bindings);
        self.cur = enclosing;
        let clauses = HirRegion { block };
        self.comprehensions.insert(
            id,
            HirComprehension {
                collection,
                clauses,
            },
        );
    }

    /// Clauses `clauses` in source order, each a `for` loop or an `hlcf.if`
    /// whose body is the rest of them, as upstream's `emitComprehensionsAnd`
    /// nests them, around the element's insertion. `bindings` holds the binder
    /// of each `for` clause left.
    fn clauses(
        &mut self,
        nest: &ClauseNest,
        clauses: &[CheckedComprehensionClause],
        bindings: &[CheckedComprehensionBinding],
    ) {
        let Some((clause, clauses)) = clauses.split_first() else {
            let key = nest.key.map(|key| self.expr(key));
            let value = self.expr(nest.value);
            self.push(HirInstr::InsertElement {
                comprehension: nest.comprehension,
                collection: nest.collection,
                key,
                value,
            });
            return;
        };
        match clause {
            CheckedComprehensionClause::For {
                var,
                iter,
                target,
                protocol,
                ..
            } => {
                let (binding, bindings) = bindings
                    .split_first()
                    .expect("checked comprehension clause has a binding");
                let header = ForHeader {
                    var,
                    binding: binding.owner,
                    iter: *iter,
                    protocol: protocol.as_deref(),
                };
                self.for_loop(&header, None, |this| {
                    this.block(target);
                    this.clauses(nest, clauses, bindings);
                });
            }
            CheckedComprehensionClause::If(condition) => {
                let cond = self.expr(*condition);
                let then = self.region(|this| {
                    this.clauses(nest, clauses, bindings);
                    Terminator::Yield
                });
                let orelse = self.arm(None);
                self.push(HirInstr::If {
                    cond,
                    then,
                    elifs: Vec::new(),
                    orelse,
                });
            }
        }
    }

    /// Append straight-line statement `id`, which the emitter builds from its
    /// node, with the slots it declares or writes.
    fn push_statement(&mut self, id: CheckedStmtId) {
        let slots = self.statement_slots(id);
        self.push(HirInstr::Stmt(HirStmt { node: id, slots }));
    }

    /// The slots statement `id` declares or writes ([`HirStmt::slots`]), after
    /// those of its expressions' comprehensions, which it lowers.
    fn statement_slots(&mut self, id: CheckedStmtId) -> Vec<VarId> {
        let checked = Arc::clone(&self.checked);
        let Some(statement) = checked.statement(id) else {
            return Vec::new();
        };
        for root in checked_statement_roots(&statement.op) {
            self.lower_comprehensions(root);
        }
        match &statement.op {
            CheckedStmtOp::VarDecl { name, .. } | CheckedStmtOp::RefDecl { name, .. } => {
                vec![self.declare_binding(name, statement.binding)]
            }
            CheckedStmtOp::Destructure { target, .. } => target
                .declared_bindings()
                .into_iter()
                .map(|(name, binding)| self.declare_binding(name, binding))
                .collect(),
            CheckedStmtOp::Assign { name, value, .. } if name == "_" => {
                match checked.discard(self.ctx, *value) {
                    Discard::Bound => {
                        vec![self.var(&format!("{DISCARD_SLOT}{}", self.vars.len()))]
                    }
                    Discard::Nothing | Discard::Place | Discard::Evaluated => Vec::new(),
                }
            }
            CheckedStmtOp::Assign { name, .. } => {
                vec![self.assigned_slot(name, statement.binding)]
            }
            _ => Vec::new(),
        }
    }

    /// The slot an assignment to `name`, its checked `binding`, writes: its
    /// binding's, else, at the first write of a parameter or a name no
    /// statement declares, the name's own, or a shadow of the immutable
    /// capture it names.
    fn assigned_slot(&mut self, name: &str, binding: Option<OwnerId>) -> VarId {
        if let Some(slot) = binding.and_then(|binding| self.bindings.get(&binding)) {
            return *slot;
        }
        let slot = if self.captures.remove(name) {
            self.shadow_var(name)
        } else {
            self.var(name)
        };
        if let Some(binding) = binding {
            self.bindings.insert(binding, slot);
        }
        slot
    }

    fn block(&mut self, body: &[CheckedStmtId]) {
        let checked = Arc::clone(&self.checked);
        for s in checked.live_statements(self.ctx, body) {
            self.stmt(*s);
        }
    }

    fn stmt(&mut self, id: CheckedStmtId) {
        let enclosing = self.statement.replace(id);
        self.stmt_op(id);
        self.statement = enclosing;
    }

    fn stmt_op(&mut self, id: CheckedStmtId) {
        let checked = Arc::clone(&self.checked);
        let s = checked
            .statement(id)
            .expect("a checked body names a statement node of its tables");
        match &s.op {
            CheckedStmtOp::If { branches, orelse } => {
                self.if_statement(id, branches, orelse.as_deref());
            }
            CheckedStmtOp::ComptimeIf {
                branches,
                values,
                orelse,
            } => {
                self.comptime_if(id, branches, values, orelse.as_deref());
            }
            CheckedStmtOp::Scope(body) => self.block(body),
            CheckedStmtOp::ComptimeAssert {
                value,
                denotes,
                fails,
                ..
            } => {
                self.push(HirInstr::ComptimeAssert {
                    value: *value,
                    message: *denotes,
                });
                if *fails {
                    self.seal(Terminator::Unreachable);
                }
            }
            CheckedStmtOp::ComptimeFor {
                var,
                iter,
                body,
                iteration,
            } => {
                self.comptime_for(var, (*iter, iteration.clone()), s.binding, body);
            }
            CheckedStmtOp::While { cond, body, orelse } => {
                self.while_loop(cond, body, orelse.as_deref());
            }
            CheckedStmtOp::Guard { cond, orelse } => self.guard(cond, orelse),
            CheckedStmtOp::Match {
                anchor: Some(anchor),
                cases,
                emission,
            } => self.match_statement(*anchor, cases, emission),
            CheckedStmtOp::ComptimeMatch { anchor, cases } => {
                self.comptime_match(*anchor, cases);
            }
            CheckedStmtOp::For {
                var,
                binding,
                iter,
                body,
                orelse,
                protocol,
            } => {
                debug_assert!(
                    (protocol.as_deref())
                        .and_then(|protocol| protocol.binding.as_deref())
                        .is_some_and(|plan| plan.mode == *binding
                            && s.binding_ty
                                .is_some_and(|ty| ty.is_equal_canon(self.ctx, plan.binding_ty)))
                );
                let header = ForHeader {
                    var,
                    binding: s
                        .binding
                        .expect("checked for-loop binding has a stable owner"),
                    iter: *iter,
                    protocol: protocol.as_deref(),
                };
                self.for_loop(&header, orelse.as_deref(), |this| this.block(body));
            }
            CheckedStmtOp::Break => self.leave(id, true),
            CheckedStmtOp::Continue => self.leave(id, false),
            CheckedStmtOp::Return(_) | CheckedStmtOp::Raise { .. } => {
                self.push_statement(id);
                self.seal(Terminator::Statement);
            }
            CheckedStmtOp::Expr(_) => {
                self.push_statement(id);
                if checked.never_returns(self.ctx, id) {
                    self.seal(Terminator::Statement);
                }
            }
            CheckedStmtOp::Try {
                body,
                handlers,
                orelse,
                finalbody,
                routes,
                reraise_conversion,
            } => self.try_statement(
                body,
                handlers,
                (orelse.as_deref(), finalbody.as_deref()),
                routes,
                (
                    handlers.is_empty().then_some(s.binding_ty).flatten(),
                    reraise_conversion.clone(),
                ),
            ),

            // Every other statement is straight-line.
            _ => self.push_statement(id),
        }
    }
    /// `if`/`elif`/`else` as `hlcf.if`: the first condition is the op's
    /// operand, evaluated here; each later one is an elif condition region.
    fn if_statement(
        &mut self,
        id: CheckedStmtId,
        branches: &[(CheckedCondition, Vec<CheckedStmtId>)],
        orelse: Option<&[CheckedStmtId]>,
    ) {
        let Some(((first, then), rest)) = branches.split_first() else {
            return;
        };
        // A chain holding a `case` condition is a chain of one-armed
        // conditionals, each branch's test in the previous one's else.
        if branches.iter().any(|(cond, _)| cond.boolean().is_none()) {
            self.conditional_chain(branches, orelse);
            return;
        }
        let Some(first) = first.boolean() else {
            self.push_statement(id);
            return;
        };
        let cond = self.expr(first);
        let then = self.arm(Some(then));
        let mut elifs = Vec::new();
        for (cond, body) in rest {
            let Some(cond) = cond.boolean() else {
                self.push_statement(id);
                return;
            };
            let cond = self.region(|this| Terminator::ElifCond(this.expr(cond)));
            elifs.push(HirElif {
                cond,
                then: self.arm(Some(body)),
            });
        }
        let orelse = self.arm(orelse);
        self.push(HirInstr::If {
            cond,
            then,
            elifs,
            orelse,
        });
    }

    /// An `if`/`elif`/`else` chain with a `case` condition, one branch at
    /// a time: a boolean branch is an `hlcf.if` whose else region holds
    /// the rest of the chain; a `case pattern = value` branch anchors the
    /// value — evaluated only when the branch is reached — and matches it
    /// as a one-case `hlcf.match` whose body is the branch's and whose else
    /// region holds the rest of the chain, so the bindings exist in the
    /// body alone.
    fn conditional_chain(
        &mut self,
        branches: &[(CheckedCondition, Vec<CheckedStmtId>)],
        orelse: Option<&[CheckedStmtId]>,
    ) {
        let Some(((cond, body), rest)) = branches.split_first() else {
            if let Some(orelse) = orelse {
                self.block(orelse);
            }
            return;
        };
        match cond {
            CheckedCondition::Expr(node) => {
                let cond = self.expr(*node);
                let then = self.arm(Some(body));
                let orelse = self.region(|this| {
                    this.conditional_chain(rest, orelse);
                    Terminator::Yield
                });
                self.push(HirInstr::If {
                    cond,
                    then,
                    elifs: Vec::new(),
                    orelse,
                });
            }
            CheckedCondition::Case {
                anchor,
                commands,
                reads,
                ..
            } => {
                if let Some(anchor) = anchor {
                    self.stmt(*anchor);
                }
                let case = self.region(|this| {
                    this.case_commands(reads, commands, &mut PatternState::default());
                    this.block(body);
                    Terminator::MatchComplete
                });
                let orelse = self.region(|this| {
                    this.conditional_chain(rest, orelse);
                    Terminator::Yield
                });
                self.push(HirInstr::Match {
                    cases: vec![case],
                    orelse,
                });
            }
        }
    }

    /// `guard`, as upstream's `parseGuardStmt` emits it: the anchor of a
    /// `case` condition declares the subject's slot in the enclosing scope,
    /// then one `hlcf.match` whose case region tests the condition — the
    /// pattern's commands, or the boolean's `hlcf.if { yield } else {
    /// match.next }` — and completes, and whose else region is the `else`
    /// block, ending unreachable since it does not fall through. The
    /// regions push no name scope, so the bindings the case region
    /// declares stay in the enclosing one for the continuation, as
    /// upstream's `installBindings` puts them.
    fn guard(&mut self, cond: &CheckedCondition, orelse: &[CheckedStmtId]) {
        let case = match cond {
            CheckedCondition::Expr(test) => self.region(|this| {
                this.case_test(*test);
                Terminator::MatchComplete
            }),
            CheckedCondition::Case {
                anchor,
                commands,
                reads,
                ..
            } => {
                if let Some(anchor) = anchor {
                    self.stmt(*anchor);
                }
                self.region(|this| {
                    this.case_commands(reads, commands, &mut PatternState::default());
                    Terminator::MatchComplete
                })
            }
        };
        let orelse = self.region(|this| {
            this.block(orelse);
            Terminator::Unreachable
        });
        self.push(HirInstr::Match {
            cases: vec![case],
            orelse,
        });
    }

    /// `match` as upstream's `emitCases` emits it: the anchor declares the
    /// subject's slot in the enclosing scope, then the cases are emitted as
    /// `emission` plans them, from a state that has read nothing yet.
    fn match_statement(
        &mut self,
        anchor: CheckedStmtId,
        cases: &[CheckedMatchCase],
        emission: &MatchEmission,
    ) {
        self.stmt(anchor);
        self.emit_cases(cases, emission, &PatternState::default(), false);
    }

    /// One list of case entries, upstream's `emitCases`: one case whose
    /// commands all bind inline, one cluster as its `hlcf.if`, any other
    /// list as an `hlcf.match` with one case region per arm, each from its
    /// own copy of `state`, whose else region yields the fall-through, or
    /// is unreachable when an entry concludes the list. Inside a case
    /// region (`in_case`) the list's failure advances the enclosing case
    /// and its success completes it: a nested match's else region is
    /// `match.next`, and `match.complete` follows the op.
    fn emit_cases(
        &mut self,
        cases: &[CheckedMatchCase],
        emission: &MatchEmission,
        state: &PatternState,
        in_case: bool,
    ) {
        match emission.arms.as_slice() {
            [EmittedArm::Case(entry)]
                if entry
                    .commands
                    .iter()
                    .all(|&command| cases[entry.case].commands[command].is_bind()) =>
            {
                self.emit_case(cases, entry, &mut state.clone(), in_case);
            }
            [EmittedArm::Cluster(cluster)] => {
                self.emit_case_cluster(cases, cluster, state, in_case);
            }
            arms => {
                let regions = arms
                    .iter()
                    .map(|arm| {
                        self.region(|this| {
                            match arm {
                                EmittedArm::Case(entry) => {
                                    this.emit_case(cases, entry, &mut state.clone(), true);
                                }
                                EmittedArm::Cluster(cluster) => {
                                    this.emit_case_cluster(cases, cluster, state, true);
                                }
                            }
                            Terminator::MatchComplete
                        })
                    })
                    .collect();
                let orelse = self.region(|_| match (emission.concluding, in_case) {
                    (true, _) => Terminator::Unreachable,
                    (false, true) => Terminator::MatchNext,
                    (false, false) => Terminator::Yield,
                });
                self.push(HirInstr::Match {
                    cases: regions,
                    orelse,
                });
                if in_case {
                    self.seal(Terminator::MatchComplete);
                }
            }
        }
    }

    /// A cluster of cases sharing a leading test, upstream's
    /// `emitCaseCluster`: the tested path's value read once (its
    /// discriminant too, for an enum case), then an `hlcf.if` whose arms
    /// test it against each group's key in order — every later group's
    /// test in an elif condition region — and run the group's residuals
    /// from a copy of the state; the else arm runs the complement, or
    /// yields, or is unreachable when a member concludes the cluster. A
    /// member's read of a path the state holds names the state's slot.
    /// Inside a case region the `hlcf.if` is followed by `match.next`, or
    /// by `hlcf.unreachable` when the cluster concludes.
    fn emit_case_cluster(
        &mut self,
        cases: &[CheckedMatchCase],
        cluster: &CaseCluster,
        state: &PatternState,
        in_case: bool,
    ) {
        let mut state = state.clone();
        let tested_case = &cases[cluster.tested.case];
        let tested = &tested_case.commands[cluster.tested.command];
        self.path_reads(&tested_case.reads, tested.reads(), &mut state);
        let tag = match tested {
            CheckedCommand::EnumTag { tag, .. } => {
                self.stmt(*tag);
                self.declared_slot(*tag)
            }
            _ => None,
        };
        // Each group's test is its first member's, naming the state's
        // value and the cluster's discriminant.
        let mut groups = Vec::new();
        for group in &cluster.groups {
            let case = &cases[group.test.case];
            let command = &case.commands[group.test.command];
            self.path_reads(&case.reads, command.reads(), &mut state);
            if let (CheckedCommand::EnumTag { tag: own, .. }, Some(slot)) = (command, tag) {
                self.alias_declaration(*own, slot);
            }
            if let Some(test) = command.test() {
                groups.push((test, group));
            }
        }
        let Some(((test, first), rest)) = groups.split_first() else {
            return;
        };
        let cond = self.expr(*test);
        let then = self.cluster_arm(cases, &first.residuals, &state, in_case);
        let elifs = rest
            .iter()
            .map(|(test, group)| HirElif {
                cond: self.region(|this| Terminator::ElifCond(this.expr(*test))),
                then: self.cluster_arm(cases, &group.residuals, &state, in_case),
            })
            .collect();
        let orelse = match &cluster.complement {
            Some(complement) => self.cluster_arm(cases, complement, &state, in_case),
            None if cluster.concluding => self.region(|_| Terminator::Unreachable),
            None => self.region(|_| Terminator::Yield),
        };
        self.push(HirInstr::If {
            cond,
            then,
            elifs,
            orelse,
        });
        if in_case {
            self.seal(if cluster.concluding {
                Terminator::Unreachable
            } else {
                Terminator::MatchNext
            });
        }
    }

    /// A cluster's arm: the list `residuals` in a scope of its own, from a
    /// copy of `state`, then `yield`.
    fn cluster_arm(
        &mut self,
        cases: &[CheckedMatchCase],
        residuals: &MatchEmission,
        state: &PatternState,
        in_case: bool,
    ) -> HirRegion {
        self.region(|this| {
            this.emit_cases(cases, residuals, state, in_case);
            Terminator::Yield
        })
    }

    /// One case entry: its commands as [`Self::case_commands`] emits them,
    /// then its guard and body. A case earlier ones cover runs nothing: its
    /// region is sealed unreachable, as upstream seals it. Inside a case
    /// region a failed guard advances and the body completes the case; at
    /// the top level the body runs under the guard's `hlcf.if` and falls
    /// through.
    fn emit_case(
        &mut self,
        cases: &[CheckedMatchCase],
        entry: &ResidualCase,
        state: &mut PatternState,
        in_case: bool,
    ) {
        let case = &cases[entry.case];
        if case.unreachable {
            self.seal(Terminator::Unreachable);
            return;
        }
        let commands: Vec<&CheckedCommand> = entry
            .commands
            .iter()
            .map(|&command| &case.commands[command])
            .collect();
        self.case_commands(&case.reads, commands, state);
        match (case.guard, in_case) {
            (Some(guard), true) => {
                self.case_test(guard);
                self.block(&case.body);
                self.seal(Terminator::MatchComplete);
            }
            (Some(guard), false) => {
                let cond = self.expr(guard);
                let then = self.region(|this| {
                    this.block(&case.body);
                    Terminator::Yield
                });
                let orelse = self.region(|_| Terminator::Yield);
                self.push(HirInstr::If {
                    cond,
                    then,
                    elifs: Vec::new(),
                    orelse,
                });
            }
            (None, true) => {
                self.block(&case.body);
                self.seal(Terminator::MatchComplete);
            }
            (None, false) => self.block(&case.body),
        }
    }

    /// A command list, upstream's `emitCommands` then
    /// `materializeBindings`: each test, after the path reads it needs, a
    /// branch whose failure advances (an enum case's after its
    /// discriminant), each binding's path read, and each `|` as an inner
    /// `hlcf.match` in the case's own scope — each alternative a case region
    /// from its own copy of `state` whose failed test advances to the next
    /// alternative and whose success completes to the commands after the
    /// `|`, and whose else region advances the enclosing case — then every
    /// binding's declaration, in order, once every test has passed. A
    /// binding the first alternative declares is the slot the later ones
    /// assign. A consuming case takes its subject apart before its
    /// bindings, which then read the taken elements afresh, so a binding
    /// after the `Consume` makes its path reads with its declaration.
    fn case_commands<'c>(
        &mut self,
        reads: &[CheckedPathRead],
        commands: impl IntoIterator<Item = &'c CheckedCommand> + Clone,
        state: &mut PatternState,
    ) {
        let mut consumed = false;
        for command in commands.clone() {
            consumed |= matches!(command, CheckedCommand::Consume { .. });
            if !(consumed && command.is_bind()) {
                self.path_reads(reads, command.reads(), state);
            }
            match command {
                CheckedCommand::Equal { test, .. } | CheckedCommand::ListLength { test, .. } => {
                    self.case_test(*test);
                }
                CheckedCommand::EnumTag { tag, test, .. } => {
                    self.stmt(*tag);
                    self.case_test(*test);
                }
                CheckedCommand::Bind { .. } | CheckedCommand::Consume { .. } => {}
                CheckedCommand::Alternatives(alternatives) => {
                    let cases = alternatives
                        .iter()
                        .map(|commands| {
                            self.region(|this| {
                                this.case_commands(reads, commands, &mut state.clone());
                                Terminator::MatchComplete
                            })
                        })
                        .collect();
                    let orelse = self.region(|_| Terminator::MatchNext);
                    self.push(HirInstr::Match { cases, orelse });
                }
            }
        }
        let mut consumed = false;
        for command in commands {
            match command {
                CheckedCommand::Consume { declaration } => {
                    consumed = true;
                    self.stmt(*declaration);
                }
                CheckedCommand::Bind {
                    declaration,
                    reads: chain,
                } => {
                    if consumed {
                        self.path_reads(reads, chain, state);
                    }
                    self.stmt(*declaration);
                }
                _ => {}
            }
        }
    }

    /// Make the path reads `chain` (indices into `reads`) of a command, as
    /// upstream's `getPathValue`: a path `state` holds is named by the
    /// read's declaration, and any other is read by it and noted.
    fn path_reads(&mut self, reads: &[CheckedPathRead], chain: &[u32], state: &mut PatternState) {
        for &index in chain {
            let Some(read) = reads.get(index as usize) else {
                continue;
            };
            if let Some(&slot) = state.paths.get(&read.path) {
                self.alias_declaration(read.declaration, slot);
            } else {
                self.stmt(read.declaration);
                if let Some(declared) = self.declared_slot(read.declaration) {
                    state.paths.insert(read.path, declared);
                }
            }
        }
    }

    /// The slot the declaration `declaration` declared.
    fn declared_slot(&self, declaration: CheckedStmtId) -> Option<VarId> {
        let statement = self.checked.statement(declaration)?;
        statement
            .binding
            .and_then(|binding| self.bindings.get(&binding).copied())
    }

    /// Make the declaration `declaration`'s binding name `slot` without running
    /// it: another case's read of the same path, or a cluster's discriminant,
    /// holds its value.
    fn alias_declaration(&mut self, declaration: CheckedStmtId, slot: VarId) {
        if let Some(binding) = self
            .checked
            .statement(declaration)
            .and_then(|statement| statement.binding)
        {
            self.bindings.insert(binding, slot);
            self.push(HirInstr::Alias { binding, slot });
        }
    }

    /// One test of a case: `hlcf.if` over `test`, whose else arm advances to
    /// the next case.
    fn case_test(&mut self, test: CheckedNodeId) {
        let cond = self.expr(test);
        let then = self.region(|_| Terminator::Yield);
        let orelse = self.region(|_| Terminator::MatchNext);
        self.push(HirInstr::If {
            cond,
            then,
            elifs: Vec::new(),
            orelse,
        });
    }

    /// `try`/`except`/`else`/`finally` as `lit.try`, each part a region of
    /// this walk; a named handler, its checked `binding`, is declared in its
    /// `except` region's scope.
    fn try_statement(
        &mut self,
        body: &[CheckedStmtId],
        handlers: &[mojito_checked::checked::CheckedExcept],
        (orelse, finalbody): (Option<&[CheckedStmtId]>, Option<&[CheckedStmtId]>),
        routes: &[mojito_checked::checked::CheckedRaiseRoute],
        (error_ty, reraise_conversion): (
            Option<AstType>,
            Option<Box<mojito_checked::checked::ConversionMaterialization>>,
        ),
    ) {
        let body = self.try_part(body);
        let handlers = handlers
            .iter()
            .map(|handler| {
                let mut slot = None;
                let body = self.region(|this| {
                    slot = handler
                        .name
                        .as_deref()
                        .map(|name| this.declare_handler(handler.binding, name));
                    this.block(&handler.body);
                    Terminator::TryYield
                });
                HirExcept {
                    binding: handler.name.as_ref().and(handler.binding),
                    slot,
                    error_ty: handler.error_ty,
                    body,
                }
            })
            .collect();
        let orelse = orelse.map(|body| self.try_part(body));
        let finalbody = finalbody.map(|body| self.try_part(body));
        self.push(HirInstr::Try {
            body,
            handlers,
            orelse,
            finalbody,
            routes: routes.to_vec(),
            error_ty,
            reraise_conversion,
        });
    }

    /// A `try` part: `body` in its own scope, then `try.yield`.
    fn try_part(&mut self, body: &[CheckedStmtId]) -> HirRegion {
        self.region(|this| {
            this.block(body);
            Terminator::TryYield
        })
    }

    /// An `if` arm: `body` in its own scope, then `yield`.
    fn arm(&mut self, body: Option<&[CheckedStmtId]>) -> HirRegion {
        self.region(|this| {
            if let Some(body) = body {
                this.block(body);
            }
            Terminator::Yield
        })
    }

    /// `comptime if`/`elif`/`else` as `hlcf.comptime.if`: every condition
    /// first, as the op's attributes, then one region per arm. An arm a
    /// closed condition rules out is a bare `unreachable`, as
    /// `markRegionDeadDueToConstantCond` leaves it, so the ownership checks
    /// never see its body ([`CheckedTables::comptime_arms_taken`]).
    fn comptime_if(
        &mut self,
        id: CheckedStmtId,
        branches: &[(CheckedCondition, Vec<CheckedStmtId>)],
        values: &[Option<TableParam>],
        orelse: Option<&[CheckedStmtId]>,
    ) {
        if branches.iter().any(|(cond, _)| cond.boolean().is_none()) {
            self.push_statement(id);
            return;
        }
        let (taken, orelse_taken) = CheckedTables::comptime_arms_taken(self.ctx, values);
        let arms = branches
            .iter()
            .zip(taken)
            .map(|((_, body), taken)| self.taken_comptime_arm(taken, Some(body)))
            .collect();
        let orelse = self.taken_comptime_arm(orelse_taken, orelse);
        self.push(HirInstr::ComptimeIf {
            values: values.to_vec(),
            arms,
            orelse,
        });
    }

    /// `comptime match` as upstream's `hlcf.comptime.if`: the anchor, then
    /// one arm per tested case a value reaches, its condition the case's,
    /// and the concluding case, whose condition the coverage proof
    /// dropped, the else arm; an arm runs its case's bindings, then its
    /// body. A case earlier ones cover lowers nothing, nor does any case
    /// after the else arm. With no tested case the else arm is inlined, as
    /// upstream emits a lone always-matching case.
    fn comptime_match(&mut self, anchor: Option<CheckedStmtId>, cases: &[CheckedMatchCase]) {
        if let Some(anchor) = anchor {
            self.stmt(anchor);
        }
        let reached: Vec<&CheckedMatchCase> =
            cases.iter().filter(|case| !case.unreachable).collect();
        let tested = reached
            .iter()
            .position(|case| case.condition.is_none())
            .unwrap_or(reached.len());
        let (tested, orelse) = (&reached[..tested], reached.get(tested).copied());
        if tested.is_empty() {
            if let Some(case) = orelse {
                self.comptime_case(case);
            }
            return;
        }
        let values = tested
            .iter()
            .filter(|case| case.condition.is_some())
            .map(|case| case.condition_value)
            .collect();
        let arms = tested
            .iter()
            .map(|case| self.comptime_case_arm(Some(case)))
            .collect();
        let orelse = self.comptime_case_arm(orelse);
        self.push(HirInstr::ComptimeIf {
            values,
            arms,
            orelse,
        });
    }

    /// A `comptime match` arm: `case`'s bindings and body in their own
    /// scope, then `comptime.yield`.
    fn comptime_case_arm(&mut self, case: Option<&CheckedMatchCase>) -> HirRegion {
        self.region(|this| {
            if let Some(case) = case {
                this.comptime_case(case);
            }
            Terminator::ComptimeYield
        })
    }

    /// A `comptime match` case's bindings, then its body.
    fn comptime_case(&mut self, case: &CheckedMatchCase) {
        for declarations in case.statements() {
            self.block(declarations);
        }
        self.block(&case.body);
    }

    /// A `comptime if` arm some instance can take, as [`Self::comptime_arm`],
    /// else a bare `unreachable`.
    fn taken_comptime_arm(&mut self, taken: bool, body: Option<&[CheckedStmtId]>) -> HirRegion {
        if taken {
            self.comptime_arm(body)
        } else {
            self.region(|_| Terminator::Unreachable)
        }
    }

    /// A `comptime if` arm: `body` in its own scope, then `comptime.yield`.
    fn comptime_arm(&mut self, body: Option<&[CheckedStmtId]>) -> HirRegion {
        self.region(|this| {
            if let Some(body) = body {
                this.block(body);
            }
            Terminator::ComptimeYield
        })
    }

    /// A `comptime for` as `hlcf.comptime.for`: the body is analyzed once
    /// with the trip count unknown, `break` and `continue` are the loop's,
    /// and the elaborator unrolls it.
    fn comptime_for(
        &mut self,
        var: &str,
        (iter, iteration): (
            CheckedNodeId,
            Option<Box<mojito_checked::checked::ComptimeIteration>>,
        ),
        binding: Option<OwnerId>,
        body: &[CheckedStmtId],
    ) {
        let iter = self.expr(iter);
        self.loops.push(LoopTarget::ComptimeFor);
        let body = self.region(|this| {
            this.block(body);
            Terminator::ComptimeContinue
        });
        self.loops.pop();
        let orelse = self.region(|_| Terminator::ComptimeBreak);
        self.push(HirInstr::ComptimeFor {
            iter,
            iteration,
            var: var.to_string(),
            binding,
            body,
            orelse,
        });
    }

    /// `while cond: body else: orelse` as a labeled `hlcf.loop` whose body
    /// tests `cond` first (`lowerLITLoop`).
    fn while_loop(
        &mut self,
        cond: &CheckedCondition,
        body: &[CheckedStmtId],
        orelse: Option<&[CheckedStmtId]>,
    ) {
        let label = self.label();
        let body = match cond {
            CheckedCondition::Expr(cond) => self.region(|this| {
                let cond = this.expr(*cond);
                this.loop_test(cond, label, orelse);
                this.loops.push(LoopTarget::Loop(label));
                this.block(body);
                this.loops.pop();
                Terminator::Continue(label)
            }),
            // `while case`: each visit of the header anchors the value
            // again and matches it; a failed match runs the loop's `else`
            // and leaves, as a false condition does, and the bindings exist
            // in the body alone.
            CheckedCondition::Case {
                anchor,
                commands,
                reads,
                ..
            } => self.region(|this| {
                if let Some(anchor) = anchor {
                    this.stmt(*anchor);
                }
                let orelse = this.region(|this| {
                    if let Some(body) = orelse {
                        this.block(body);
                    }
                    Terminator::Break(label)
                });
                let case = this.region(|this| {
                    this.case_commands(reads, commands, &mut PatternState::default());
                    this.loops.push(LoopTarget::Loop(label));
                    this.block(body);
                    this.loops.pop();
                    Terminator::MatchComplete
                });
                this.push(HirInstr::Match {
                    cases: vec![case],
                    orelse,
                });
                Terminator::Continue(label)
            }),
        };
        self.push(HirInstr::Loop { label, body });
    }

    /// A loop body's opening test: go on when `cond` holds, else run the
    /// loop's `orelse` body and break. The `else` body lowers outside this
    /// loop's frame, so its own `break`/`continue` name the enclosing loop,
    /// as `LowerSemanticCF` lowers it.
    fn loop_test(&mut self, cond: HirExpr, label: u32, orelse: Option<&[CheckedStmtId]>) {
        let then = self.region(|_| Terminator::Yield);
        let orelse = self.loop_exit(label, orelse);
        self.push(HirInstr::If {
            cond,
            then,
            elifs: Vec::new(),
            orelse,
        });
    }

    /// The region that leaves loop `label` through its `else` body: run
    /// `orelse`, then break.
    fn loop_exit(&mut self, label: u32, orelse: Option<&[CheckedStmtId]>) -> HirRegion {
        self.region(|this| {
            if let Some(body) = orelse {
                this.block(body);
            }
            Terminator::Break(label)
        })
    }

    /// `for x in it: body else: orelse` — a while-shaped loop driving the
    /// iterator protocol: the iterable is evaluated once into an iterator
    /// slot before the loop. The loop body calls the iterator's raising
    /// `__next__` in a `try` whose handler runs `orelse` and breaks, then
    /// binds the loop variable and runs what `body` lowers: a `for`
    /// statement's suite, or the clauses a comprehension's `for` clause is
    /// followed by.
    fn for_loop(
        &mut self,
        header: &ForHeader<'_>,
        orelse: Option<&[CheckedStmtId]>,
        body: impl FnOnce(&mut Self),
    ) {
        let checked_iter = self.expr(header.iter);
        let protocol = header
            .protocol
            .expect("checked for-loop has an iteration protocol")
            .clone();
        let binding_plan = *protocol
            .binding
            .clone()
            .expect("checked for-loop protocol has a binding plan");
        // Evaluate the iterable once into a fresh iterator variable. `$`
        // names can't be produced by the parser, so they never collide with
        // user variables; a monotone `vars.len()` suffix keeps them unique.
        let it_name = format!("$iter{}", self.vars.len());
        let it_var = self.var(&it_name);
        // The iterator `__iter__` returns is a value of its own type in a
        // slot of its own, apart from `it_var`, which holds either a
        // `BorrowIter` reference handle to the named source or the
        // owned temporary it holds: a borrowing `__iter__` must not
        // clobber the source the iterator still refers to, and an owned
        // one (`__iter__(var self)`) consumes the source, whose slot is
        // empty from then on. A `BorrowIter`'d source (borrowed origin present) is a loan of
        // storage owned elsewhere; only a held borrowed temporary that
        // the iterator may refer to is kept alive and dropped by the loop.
        let borrowed = protocol.borrowed_origin.is_some();
        let loop_owns_source = !borrowed
            && protocol.source_retained
            && protocol.mode == mojito_checked::checked::IterationMode::Borrowed;
        if let Some(origin) = protocol.borrowed_origin {
            self.push(HirInstr::BorrowIter {
                dest: it_var,
                expr: checked_iter,
                origin,
                mutable: binding_plan.action
                    == mojito_checked::checked::IterationBindingAction::BorrowReference
                    && binding_plan.mutable,
            });
        } else {
            self.push(HirInstr::HoldIterable {
                dest: it_var,
                expr: checked_iter,
            });
        }
        let iter_var = self.var(&format!("$iterobj{}", self.vars.len()));
        // Normalize the iterable to an iterator with its `__iter__`.
        self.push(HirInstr::GetIter {
            source: it_var,
            dest: iter_var,
            protocol: protocol.clone(),
        });

        let v = self.declare_binding(header.var, Some(header.binding));
        let raw_var = self.var(&format!("$yield{}", self.vars.len()));
        let label = self.label();
        let mut cleanup = vec![v, iter_var];
        if loop_owns_source {
            cleanup.push(it_var);
        }
        let body = self.region(|this| {
            // The typed-raising `__next__` is called in a `try` whose
            // handler leaves the loop through its `else`, as upstream's
            // `emitForStmt` does.
            let advance = this.region(|this| {
                this.push(HirInstr::CallNext {
                    iter: iter_var,
                    raw: raw_var,
                    call: (*protocol.next).clone(),
                    error: protocol.exhaustion,
                    element_ty: binding_plan.yielded_ty,
                    iterable: header.iter,
                });
                Terminator::TryYield
            });
            let except = HirExcept {
                binding: None,
                slot: None,
                error_ty: None,
                body: this.loop_exit(label, orelse),
            };
            this.push(HirInstr::Try {
                body: advance,
                handlers: vec![except],
                orelse: None,
                finalbody: None,
                routes: Vec::new(),
                error_ty: None,
                reraise_conversion: None,
            });
            this.push(HirInstr::BindIteration {
                raw: raw_var,
                dest: v,
                iter: iter_var,
                plan: binding_plan,
                binding: header.binding,
                cleanup,
            });
            this.loops.push(LoopTarget::Loop(label));
            body(this);
            this.loops.pop();
            Terminator::Continue(label)
        });
        self.push(HirInstr::Loop { label, body });
        // Lowering emits no drops: the synthetic iterator, defined by
        // `GetIter`, dies on every loop exit edge (`break` included),
        // where drop elaboration destroys it.
        if loop_owns_source {
            // An owned temporary source is used only by `GetIter` before
            // the loop, so a liveness anchor after it keeps it live
            // through the loop body, and elaboration destroys it exactly
            // once, after the loop. A source the iterator cannot refer to
            // dies right after `GetIter`, and a borrowed named source is
            // owned by the enclosing scope (dropped there), so the loop
            // anchors neither.
            self.push(HirInstr::KeepAlive(it_var));
        }
    }

    /// `break` (`exits`) or `continue`: a terminator naming the innermost
    /// enclosing loop; outside every loop, the statement the emitter rejects.
    fn leave(&mut self, id: CheckedStmtId, exits: bool) {
        let Some(&target) = self.loops.last() else {
            self.push_statement(id);
            return;
        };
        self.seal(match (target, exits) {
            (LoopTarget::Loop(label), true) => Terminator::Break(label),
            (LoopTarget::Loop(label), false) => Terminator::Continue(label),
            (LoopTarget::ComptimeFor, true) => Terminator::ComptimeBreak,
            (LoopTarget::ComptimeFor, false) => Terminator::ComptimeContinue,
        });
    }
}

fn explicit_local_names(
    ctx: &Context,
    checked: &CheckedTables,
    body: &[CheckedStmtId],
) -> HashSet<String> {
    fn walk(
        ctx: &Context,
        checked: &CheckedTables,
        body: &[CheckedStmtId],
        names: &mut HashSet<String>,
    ) {
        for statement in checked
            .live_statements(ctx, body)
            .iter()
            .filter_map(|id| checked.statement(*id))
        {
            match &statement.op {
                CheckedStmtOp::VarDecl { name, .. } | CheckedStmtOp::RefDecl { name, .. } => {
                    names.insert(name.clone());
                }
                CheckedStmtOp::If { branches, orelse }
                | CheckedStmtOp::ComptimeIf {
                    branches, orelse, ..
                } => {
                    for (_, body) in branches {
                        walk(ctx, checked, body, names);
                    }
                    if let Some(body) = orelse {
                        walk(ctx, checked, body, names);
                    }
                }
                CheckedStmtOp::While { body, .. }
                | CheckedStmtOp::For { body, .. }
                | CheckedStmtOp::ComptimeFor { body, .. }
                | CheckedStmtOp::With { body, .. }
                | CheckedStmtOp::Scope(body) => walk(ctx, checked, body, names),
                CheckedStmtOp::Match { .. }
                | CheckedStmtOp::ComptimeMatch { .. }
                | CheckedStmtOp::Guard { .. } => {
                    for body in statement.op.bodies() {
                        walk(ctx, checked, body, names);
                    }
                }
                CheckedStmtOp::Try {
                    body,
                    handlers,
                    orelse,
                    finalbody,
                    ..
                } => {
                    walk(ctx, checked, body, names);
                    for handler in handlers {
                        walk(ctx, checked, &handler.body, names);
                    }
                    if let Some(body) = orelse {
                        walk(ctx, checked, body, names);
                    }
                    if let Some(body) = finalbody {
                        walk(ctx, checked, body, names);
                    }
                }
                _ => {}
            }
        }
    }

    let mut names = HashSet::new();
    walk(ctx, checked, body, &mut names);
    names
}

/// The expressions a straight-line statement evaluates in this frame, in
/// source order. A nested body's are its own CFG's.
fn checked_statement_roots(statement: &CheckedStmtOp) -> Vec<CheckedNodeId> {
    match statement {
        CheckedStmtOp::VarDecl { value, .. }
        | CheckedStmtOp::RefDecl { value, .. }
        | CheckedStmtOp::Assign { value, .. }
        | CheckedStmtOp::Comptime { value, .. }
        | CheckedStmtOp::Expr(value) => vec![*value],
        CheckedStmtOp::SetPlace { place, value }
        | CheckedStmtOp::AugAssign { place, value, .. } => {
            vec![*place, *value]
        }
        CheckedStmtOp::Destructure { target, value, .. } => {
            target.expressions().into_iter().chain([*value]).collect()
        }
        CheckedStmtOp::Return(Some(value)) | CheckedStmtOp::Raise { value, .. } => vec![*value],
        CheckedStmtOp::With { items, .. } => items.iter().map(|item| item.context).collect(),
        // HIR takes a structured statement apart, and a declaration's body has a
        // CFG of its own.
        _ => Vec::new(),
    }
}

/// The operands of `op` whose local names this frame resolves: every operand
/// but a compile-time parameter argument's, a t-string part, and a lambda's
/// `def`.
fn named_operands(op: &CheckedOp) -> Vec<CheckedNodeId> {
    match op {
        CheckedOp::Call { args, kwargs, .. } => args
            .iter()
            .copied()
            .chain(kwargs.iter().map(|kwarg| kwarg.value))
            .collect(),
        CheckedOp::Invoke {
            callee,
            args,
            kwargs,
            ..
        } => std::iter::once(*callee)
            .chain(args.iter().copied())
            .chain(kwargs.iter().map(|kwarg| kwarg.value))
            .collect(),
        CheckedOp::TString { .. } | CheckedOp::Lambda { .. } => Vec::new(),
        _ => op.operands(),
    }
}
