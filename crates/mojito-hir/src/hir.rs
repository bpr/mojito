//! Stage 4: lower the checked statement and expression nodes into a
//! **region tree** of basic blocks, as upstream's parser and
//! `LowerSemanticCF` build `hlcf` ops.
//!
//! Expressions stay *nested* here (as checked nodes); Stage 5 flattens them to
//! A-Normal Form. Ownership and liveness analysis (Stages 6–7) run over the
//! flattened form, not this one.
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
//! terminator jumps between blocks, and every region is one block. A local name resolves to its slot once, here, recorded per node in
//! [`Cfg::slots`].

use mojito_checked::ast_type::{AstType, TableParam};
use mojito_checked::checked::{
    CaseCluster, CheckedCommand, CheckedComprehensionClause, CheckedCondition, CheckedExpr,
    CheckedMatchCase, CheckedNodeId, CheckedOp, CheckedPathRead, CheckedProgram, CheckedStmt,
    CheckedStmtId, CheckedStmtOp, CheckedTables, EmittedArm, GepIndex, ImplicitOp, MatchEmission,
    ResidualCase,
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

#[derive(Debug, Clone)]
pub struct HirPlace {
    pub owner: mojito_common::owner::OwnerId,
    pub root_ty: AstType,
    pub projections: Vec<HirPlaceProjection>,
    pub ty: AstType,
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

/// One opaque checked statement, lowered whole by Stage 5.
#[derive(Debug, Clone)]
pub struct HirStmt {
    pub node: CheckedStmtId,
    /// Checked roots directly owned by this opaque statement, in source
    /// order. Nested control-flow regions build their own CFGs.
    pub expressions: Vec<HirExpr>,
    /// The slots the statement declares, under HIR's runtime names for them:
    /// a `ref` declaration's one, or those of the leaves a destructuring's
    /// target declares, in source order.
    pub declared: Vec<VarId>,
}

pub type BlockId = NodeIndex;

/// One straight-line instruction inside a basic block. Control flow lives in the
/// block's [`Terminator`], never here.
#[derive(Debug, Clone)]
pub enum HirInstr {
    /// `var x: T` without an initializer: the slot exists, uninitialized,
    /// with no def. The first assignment initializes it.
    Declare {
        dest: VarId,
        ty: AstType,
        binding: Option<mojito_common::owner::OwnerId>,
    },
    /// A variable definition (`var x = e`, or a reassignment): a dataflow *def*.
    /// `binding_ty` is the resolved checked type for an initializing binding.
    /// Reassignments use `None` and retain the existing slot type.
    Bind {
        dest: VarId,
        expr: HirExpr,
        binding_ty: Option<AstType>,
        /// Stable checker identity introduced by this binding, when this is a
        /// declaration rather than a write to an existing slot.
        binding: Option<mojito_common::owner::OwnerId>,
        /// The write effects of an assignment's store
        /// ([`CheckedStmtOp::Assign`]), applied after `expr` is evaluated.
        invalidations: Vec<mojito_checked::checked::InteriorInvalidation>,
    },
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
    /// A bare expression evaluated for its effect/value (`f(x)`).
    Eval(HirExpr),
    /// A discard of a place, transferred or not (`_ = x.f^`): the place is
    /// used where it lies, and nothing is bound.
    Discard(HirExpr),
    /// Any other straight-line statement (assignment, member-write,
    /// declaration, …), kept whole for Stage 4 and refined by the emitter.
    Stmt(HirStmt),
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

/// The loop a `break`/`continue` leaves: a labeled [`HirInstr::Loop`] or
/// the innermost [`HirInstr::ComptimeFor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopTarget {
    Loop(u32),
    ComptimeFor,
}

/// One enclosing loop: the target its `break`/`continue` name, and the
/// values to destroy when a return bypasses its common exit (for a `for`,
/// the current element followed by the normalized iterator).
#[derive(Debug, Clone)]
pub struct EnclosingLoop {
    pub target: LoopTarget,
    pub cleanup: Vec<VarId>,
}

/// How a block hands control to its successor(s). Exactly one per block.
#[derive(Debug, Clone)]
pub enum Terminator {
    Return(Option<HirExpr>),
    /// A return nested in one or more iterator-driven loops. The value is
    /// evaluated before `cleanup` is destroyed (innermost iterator first), so
    /// moving or copying the current element into the result remains valid while
    /// residual owned iterator storage cannot leak past the function boundary.
    ReturnWithCleanup {
        value: Option<HirExpr>,
        cleanup: Vec<VarId>,
    },
    /// `lit.try.yield`: an [`HirInstr::Try`] part completed. Unlike
    /// `Return(None)` (an explicit bare `return`), the `try` continues to its
    /// `else`/`finally`, not out of the frame.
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
    /// A `raise` statement: leave every region for the nearest enclosing
    /// [`HirInstr::Try`]'s raise edge, or out of the function. The type is
    /// the one the value raises before its conversion, which the `try`
    /// routes it by.
    Raise(HirExpr, Option<AstType>),
    /// `hlcf.unreachable`: no execution reaches the region's end — a case
    /// earlier ones cover, the fall-through of a `match` whose cases cover
    /// its subject, or the rest of a block after a `comptime assert` whose
    /// condition folds to `False` or after a call whose result is `Never`.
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
/// The discard binds its value to the slot ([`HirInstr::Bind`]), which takes
/// the value's storage, so a `^` transfer hands its source's slot over
/// without the move initializer.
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
    /// The slot each local-name node (each `Identifier`) of
    /// this CFG's expressions reads, as resolved in its lexical scope: the
    /// value an upstream operand names.
    pub slots: HashMap<CheckedNodeId, VarId>,
    /// The slot of each checked binding this CFG declared or was seeded
    /// with, a comprehension clause's included: a local name node's
    /// [`Cfg::slots`] entry is its binding's slot.
    pub bindings: HashMap<OwnerId, VarId>,
    /// The checked bindings whose declarations a `match`'s emission did not
    /// run, each naming the slot that holds its value: another case's read
    /// of the same path, or a cluster's discriminant.
    pub aliases: HashMap<OwnerId, VarId>,
    /// The statement nodes of the body this CFG lowers.
    pub body: Vec<CheckedStmtId>,
    /// The next loop label free after this CFG's loops, from which the emitter
    /// numbers the loops it adds.
    pub labels: u32,
}

impl Cfg {
    /// Lower a function body whose `params` (in declaration order) seed the
    /// variable interner **first**, so `VarId`s `0..params.len()` are the
    /// parameters — the call ABI the emitter and the VM rely on to bind
    /// arguments. The final fall-through block gets an implicit `return None`.
    /// `ctx` holds the types `checked` was checked in.
    pub fn build_checked_fn(
        ctx: &Context,
        checked: &CheckedProgram,
        params: &[String],
        body: &[CheckedStmtId],
    ) -> Self {
        Self::build_fn_with_context(
            ctx,
            params,
            HashSet::new(),
            body,
            None,
            Arc::clone(checked.tables()),
        )
    }

    /// [`Cfg::build_checked_fn`] for a nested `def` whose immutable captures
    /// a body assignment shadows rather than writes.
    pub fn build_checked_fn_with_captures(
        ctx: &Context,
        checked: &CheckedProgram,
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
            Arc::clone(checked.tables()),
        )
    }

    /// [`Cfg::build_checked_fn`] for an expression thunk: the `prologue`
    /// statements, then `return value`.
    pub fn build_checked_thunk(
        ctx: &Context,
        checked: &CheckedProgram,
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
            Arc::clone(checked.tables()),
        )
    }

    /// The run-time spelling of name node `node`, written `written`: its
    /// slot's name, or as written for a name that reads no slot.
    pub fn spelling<'a>(&'a self, node: CheckedNodeId, written: &'a str) -> &'a str {
        self.slots
            .get(&node)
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
        let mut root_scope: HashMap<String, String> =
            params.iter().map(|n| (n.clone(), n.clone())).collect();
        let mut lower = Lower {
            ctx,
            g,
            cur: entry,
            loops: Vec::new(),
            next_label: 0,
            vars: Vec::new(),
            scopes: Vec::new(),
            captures: shadow_captures,
            checked,
            slots: HashMap::new(),
            bindings: HashMap::new(),
            aliases: HashMap::new(),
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
            if !root_scope.contains_key(&name) {
                vars.push(name.clone());
                root_scope.insert(name.clone(), name);
            }
        }
        lower.vars = vars;
        lower.scopes = vec![root_scope];
        for id in body {
            lower.stmt(*id);
        }
        if let Some(value) = returned.filter(|_| lower.g[lower.cur].term.is_none()) {
            lower.ret(Some(value));
        }
        lower.seal(Terminator::Return(None)); // implicit `return None` off the end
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
/// the path's value and its runtime name. A case region, a cluster's arm,
/// and a `|` alternative each start from a copy, so a read one makes is
/// not seen by its siblings.
#[derive(Clone, Default)]
struct PatternState {
    paths: HashMap<u32, (VarId, String)>,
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
    loops: Vec<EnclosingLoop>,
    /// The next loop label free in this function.
    next_label: u32,
    /// Interner: a variable name's first appearance assigns its `VarId`.
    vars: Vec<String>,
    scopes: Vec<HashMap<String, String>>,
    captures: HashSet<String>,
    /// The program's checked tables, shared with every other lowering.
    checked: Arc<CheckedTables>,
    /// The slot each local-name node resolved to.
    slots: HashMap<CheckedNodeId, VarId>,
    /// The slot of each checked binding declared so far.
    bindings: HashMap<OwnerId, VarId>,
    /// The bindings a `match`'s emission named by another declaration's
    /// slot.
    aliases: HashMap<OwnerId, VarId>,
    /// The statement being lowered, which each instruction pushed lowers.
    statement: Option<CheckedStmtId>,
}

impl Lower<'_> {
    fn checked_place(&self, node: &CheckedExpr) -> Option<HirPlace> {
        match &node.op {
            CheckedOp::Identifier(..) => Some(HirPlace {
                owner: node.binding?,
                root_ty: node.place_ty?,
                projections: Vec::new(),
                ty: node.place_ty?,
            }),
            CheckedOp::Member { object, field, .. } => {
                let base = self.checked.expression(*object)?;
                let mut place = self.checked_place(base)?;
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
                let base = self.checked.expression(*object)?;
                let mut place = self.checked_place(base)?;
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
                let base = self.checked.expression(*operands.first()?)?;
                let mut place = self.checked_place(base)?;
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
                self.checked_place(self.checked.expression(*operand)?)
            }
            _ => None,
        }
    }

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
            slots: self.slots,
            bindings: self.bindings,
            aliases: self.aliases,
            body,
            labels: self.next_label,
        }
    }

    fn resolved(&self, name: &str) -> String {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(name))
            .cloned()
            .unwrap_or_else(|| name.to_string())
    }

    fn declare_var(&mut self, name: &str) -> VarId {
        // A source name can denote several checker bindings even when their
        // lexical scopes are siblings rather than nested. Compile-time
        // unrolling makes that distinction observable when the cloned
        // declarations infer different types, so never recycle a slot that was
        // already assigned to an earlier declaration.
        let shadows_active_binding = self
            .scopes
            .iter()
            .rev()
            .skip(1)
            .any(|scope| scope.contains_key(name));
        let runtime =
            if shadows_active_binding || self.vars.iter().any(|candidate| candidate == name) {
                format!("{name}{SHADOW_SLOT_TAG}{}", self.vars.len())
            } else {
                name.to_string()
            };
        if self.scopes.is_empty() {
            self.scopes.push(HashMap::new());
        }
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), runtime.clone());
        }
        self.var(&runtime)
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

    /// Declare an `except` name's slot in the innermost scope: the slot the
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
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), runtime);
        }
        if let Some(binding) = binding {
            self.bindings.insert(binding, slot);
        }
        slot
    }

    /// Expression `id` evaluated in this frame: its names resolved to the
    /// slots in scope here, and its tree.
    fn expr(&mut self, id: CheckedNodeId) -> HirExpr {
        self.resolve_names(id);
        self.tree(id)
    }

    /// Record the slot each local name under `id` reads in this frame's
    /// scopes. Compile-time parameter arguments, t-string parts, and a
    /// lambda's `def` name no slot of this frame, so the walk skips them.
    fn resolve_names(&mut self, id: CheckedNodeId) {
        let checked = Arc::clone(&self.checked);
        let Some(node) = checked.expression(id) else {
            return;
        };
        let name = match &node.op {
            CheckedOp::Identifier(name, _) => Some(name),
            _ => None,
        };
        if let Some(name) = name
            && self.scopes.iter().any(|scope| scope.contains_key(name))
        {
            // A binding HIR gives no slot (a nested `def`'s, a `comptime`
            // one's) may shadow the spelling's slot in scope; the emitter
            // resolves it by its binding.
            let slot = node
                .binding
                .and_then(|binding| self.bindings.get(&binding).copied())
                .or_else(|| {
                    let slot = self.var(&self.resolved(name));
                    let shadowed = node.binding.is_some_and(|binding| {
                        self.bindings
                            .iter()
                            .any(|(owner, declared)| *declared == slot && *owner != binding)
                    });
                    (!shadowed).then_some(slot)
                });
            if let Some(slot) = slot {
                let recorded = *self.slots.entry(id).or_insert(slot);
                debug_assert_eq!(recorded, slot, "a node resolves to one slot per frame");
            }
        }
        if let CheckedOp::Comprehension {
            clauses,
            key,
            value,
            ..
        } = &node.op
        {
            self.comprehension_names(node, clauses, *key, *value);
            return;
        }
        for operand in named_operands(&node.op) {
            self.resolve_names(operand);
        }
    }

    /// [`Lower::resolve_names`] of comprehension `node`, as upstream's
    /// `emitComprehensionsAnd` nests its clauses: each `for` clause's target
    /// is declared in a scope of its own, which the later clauses and the
    /// element see and the clause's own iterable does not.
    fn comprehension_names(
        &mut self,
        node: &CheckedExpr,
        clauses: &[CheckedComprehensionClause],
        key: Option<CheckedNodeId>,
        value: CheckedNodeId,
    ) {
        let enclosing = self.scopes.len();
        let mut binders = node.comprehension_bindings.iter();
        for clause in clauses {
            match clause {
                CheckedComprehensionClause::For {
                    var, iter, unpack, ..
                } => {
                    self.resolve_names(*iter);
                    self.scopes.push(HashMap::new());
                    self.declare_binding(var, binders.next().map(|binder| binder.owner));
                    if let Some(unpack) = unpack {
                        for operand in unpack.target.expressions() {
                            self.resolve_names(operand);
                        }
                        self.resolve_names(unpack.value);
                        for (name, binding) in unpack.target.declared_bindings() {
                            self.declare_binding(name, binding);
                        }
                    }
                }
                CheckedComprehensionClause::If(condition) => self.resolve_names(*condition),
            }
        }
        for operand in key.into_iter().chain([value]) {
            self.resolve_names(operand);
        }
        self.scopes.truncate(enclosing);
    }

    /// Expression `id`'s tree: the node, its operands' trees, and the place
    /// it denotes.
    fn tree(&self, id: CheckedNodeId) -> HirExpr {
        let node = self
            .checked
            .expression(id)
            .expect("a checked operand names a node of its tables");
        HirExpr {
            node: id,
            children: node
                .op
                .operands()
                .into_iter()
                .map(|operand| self.tree(operand))
                .collect(),
            place: self.checked_place(node),
        }
    }

    /// Append statement `id` as an opaque one, which the emitter lowers whole.
    fn push_statement(&mut self, id: CheckedStmtId) {
        let expressions = self
            .checked
            .statement(id)
            .map_or_default(|node| checked_statement_roots(&node.op))
            .into_iter()
            .map(|expression| self.expr(expression))
            .collect();
        self.push(HirInstr::Stmt(HirStmt {
            node: id,
            expressions,
            declared: Vec::new(),
        }));
    }

    fn scoped_block(&mut self, body: &[CheckedStmtId]) {
        self.scopes.push(HashMap::new());
        self.block(body);
        self.scopes.pop();
    }

    fn block(&mut self, body: &[CheckedStmtId]) {
        let checked = Arc::clone(&self.checked);
        for s in checked.live_statements(self.ctx, body) {
            self.stmt(*s);
        }
    }

    fn ret(&mut self, value: Option<CheckedNodeId>) {
        let value = value.map(|value| self.expr(value));
        let cleanup = self
            .loops
            .iter()
            .rev()
            .flat_map(|frame| frame.cleanup.iter().copied())
            .collect::<Vec<_>>();
        self.seal(if cleanup.is_empty() {
            Terminator::Return(value)
        } else {
            Terminator::ReturnWithCleanup { value, cleanup }
        });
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
            CheckedStmtOp::Scope(body) => self.scoped_block(body),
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
            CheckedStmtOp::For { .. } => self.for_loop(s),
            CheckedStmtOp::Break => self.leave(id, true),
            CheckedStmtOp::Continue => self.leave(id, false),
            CheckedStmtOp::Return(value) => self.ret(*value),
            CheckedStmtOp::Raise { value, raised } => {
                let value = self.expr(*value);
                self.seal(Terminator::Raise(value, *raised));
            }

            CheckedStmtOp::VarDecl { name, value, .. }
                if checked
                    .expression(*value)
                    .is_some_and(|node| matches!(node.op, CheckedOp::Uninitialized)) =>
            {
                let Some(ty) = s.binding_ty else {
                    self.push_statement(id);
                    return;
                };
                let dest = self.declare_binding(name, s.binding);
                self.push(HirInstr::Declare {
                    dest,
                    ty,
                    binding: s.binding,
                });
            }
            CheckedStmtOp::VarDecl { name, value, .. } => {
                let binding_ty = checked.expression(*value).and_then(|node| node.binding_ty);
                let value = self.expr(*value);
                let v = self.declare_binding(name, s.binding);
                self.push(HirInstr::Bind {
                    dest: v,
                    expr: value,
                    binding_ty,
                    binding: s.binding,
                    invalidations: Vec::new(),
                });
            }
            CheckedStmtOp::RefDecl { name, value } => {
                let value = self.expr(*value);
                let runtime = self.declare_binding(name, s.binding);
                self.push(HirInstr::Stmt(HirStmt {
                    node: id,
                    expressions: vec![value],
                    declared: vec![runtime],
                }));
            }
            CheckedStmtOp::Destructure { target, .. } => {
                let expressions = checked_statement_roots(&s.op)
                    .into_iter()
                    .map(|root| self.expr(root))
                    .collect();
                let declared = target
                    .declared_bindings()
                    .into_iter()
                    .map(|(name, binding)| self.declare_binding(name, binding))
                    .collect();
                self.push(HirInstr::Stmt(HirStmt {
                    node: id,
                    expressions,
                    declared,
                }));
            }
            // A type or trait read as a value has no run-time form: its
            // discard, or its statement, lowers to nothing.
            CheckedStmtOp::Assign { name, value, .. }
                if name == "_" && is_metatype_value(self.ctx, &checked, *value) => {}
            CheckedStmtOp::Expr(value) if is_metatype_value(self.ctx, &checked, *value) => {}
            // `_ = __get_address_as_owned_value(k)` destroys the pointee
            // where it lies: the value is evaluated, and nothing is bound.
            CheckedStmtOp::Assign { name, value, .. }
                if name == "_" && is_pointee_destroy(&checked, *value) =>
            {
                let value = self.expr(*value);
                self.push(HirInstr::Eval(value));
            }
            // `_ = ` of a `pop.array` value op discards an op nothing reads,
            // which the pin erases with its result: the value is evaluated
            // for its operands, and nothing is bound.
            CheckedStmtOp::Assign { name, value, .. }
                if name == "_" && is_pop_array_value_op(&checked, *value) =>
            {
                let value = self.expr(*value);
                self.push(HirInstr::Eval(value));
            }
            // `_ = ` of a reference result discards the reference alone, as
            // upstream binds no variable for it: the value is evaluated, and
            // nothing is bound.
            CheckedStmtOp::Assign { name, value, .. }
                if name == "_" && is_reference_result(&checked, *value) =>
            {
                let value = self.expr(*value);
                self.push(HirInstr::Eval(value));
            }
            // `_ = x^` takes nothing out of the place `x`: upstream's
            // `DiscardDLValue` stores nothing.
            CheckedStmtOp::Assign { name, value, .. }
                if name == "_" && is_place(&checked, *value) =>
            {
                let value = self.expr(*value);
                self.push(HirInstr::Discard(value));
            }
            // `_` discards: each statement binds a fresh unnamed slot.
            CheckedStmtOp::Assign {
                name,
                value,
                invalidations,
            } if name == "_" => {
                let value = self.expr(*value);
                let dest = self.var(&format!("{DISCARD_SLOT}{}", self.vars.len()));
                self.push(HirInstr::Bind {
                    dest,
                    expr: value,
                    binding_ty: None,
                    binding: s.binding,
                    invalidations: invalidations.clone(),
                });
            }
            CheckedStmtOp::Assign {
                value,
                invalidations,
                ..
            } if let Some(dest) = s
                .binding
                .and_then(|binding| self.bindings.get(&binding).copied()) =>
            {
                let value = self.expr(*value);
                self.push(HirInstr::Bind {
                    dest,
                    expr: value,
                    binding_ty: None,
                    binding: s.binding,
                    invalidations: invalidations.clone(),
                });
            }
            CheckedStmtOp::Assign {
                name,
                value,
                invalidations,
            } => {
                let value = self.expr(*value);
                let captured = self.captures.remove(name);
                if !self.scopes.iter().any(|s| s.contains_key(name))
                    && let Some(scope) = self.scopes.last_mut()
                {
                    scope.insert(name.clone(), name.clone());
                }
                let v = if captured {
                    let runtime = format!("{name}{SHADOW_SLOT_TAG}{}", self.vars.len());
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.insert(name.clone(), runtime.clone());
                    }
                    self.var(&runtime)
                } else {
                    self.var(&self.resolved(name))
                };
                if let Some(binding) = s.binding {
                    self.bindings.insert(binding, v);
                }
                self.push(HirInstr::Bind {
                    dest: v,
                    expr: value,
                    binding_ty: None,
                    binding: s.binding,
                    invalidations: invalidations.clone(),
                });
            }
            CheckedStmtOp::Expr(e) => {
                let e = self.expr(*e);
                self.push(HirInstr::Eval(e));
                if checked.never_returns(self.ctx, id) {
                    self.seal(Terminator::Unreachable);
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

            // Everything else (member-write, aug-assign, declarations, imports, …)
            // is kept whole for Stage 4; Stage 5 refines it.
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
                self.scoped_block(orelse);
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
                self.scopes.push(HashMap::new());
                if let Some(anchor) = anchor {
                    self.stmt(*anchor);
                }
                let case = self.region(|this| {
                    this.scopes.push(HashMap::new());
                    this.case_commands(reads, commands, &mut PatternState::default());
                    this.block(body);
                    this.scopes.pop();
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
                self.scopes.pop();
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
            this.scoped_block(orelse);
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
                self.scopes.push(HashMap::new());
                self.emit_case(cases, entry, &mut state.clone(), in_case);
                self.scopes.pop();
            }
            [EmittedArm::Cluster(cluster)] => {
                self.emit_case_cluster(cases, cluster, state, in_case);
            }
            arms => {
                let regions = arms
                    .iter()
                    .map(|arm| {
                        self.region(|this| {
                            this.scopes.push(HashMap::new());
                            match arm {
                                EmittedArm::Case(entry) => {
                                    this.emit_case(cases, entry, &mut state.clone(), true);
                                }
                                EmittedArm::Cluster(cluster) => {
                                    this.emit_case_cluster(cases, cluster, state, true);
                                }
                            }
                            this.scopes.pop();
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
            if let (CheckedCommand::EnumTag { tag: own, .. }, Some((slot, runtime))) =
                (command, &tag)
            {
                self.alias_declaration(*own, *slot, runtime);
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
            this.scopes.push(HashMap::new());
            this.emit_cases(cases, residuals, state, in_case);
            this.scopes.pop();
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
            if let Some((slot, runtime)) = state.paths.get(&read.path) {
                let (slot, runtime) = (*slot, runtime.clone());
                self.alias_declaration(read.declaration, slot, &runtime);
            } else {
                self.stmt(read.declaration);
                if let Some(declared) = self.declared_slot(read.declaration) {
                    state.paths.insert(read.path, declared);
                }
            }
        }
    }

    /// The slot the declaration `declaration` declared, and its runtime
    /// name.
    fn declared_slot(&self, declaration: CheckedStmtId) -> Option<(VarId, String)> {
        let statement = self.checked.statement(declaration)?;
        let slot = statement
            .binding
            .and_then(|binding| self.bindings.get(&binding).copied())?;
        Some((slot, self.vars[slot as usize].clone()))
    }

    /// Make the declaration `declaration`'s binding name `slot`, whose
    /// runtime name is `runtime`, without running it: another case's read
    /// of the same path, or a cluster's discriminant, holds its value.
    fn alias_declaration(&mut self, declaration: CheckedStmtId, slot: VarId, runtime: &str) {
        let checked = Arc::clone(&self.checked);
        let Some(statement) = checked.statement(declaration) else {
            return;
        };
        let (CheckedStmtOp::RefDecl { name, .. } | CheckedStmtOp::VarDecl { name, .. }) =
            &statement.op
        else {
            return;
        };
        if let Some(binding) = statement.binding {
            self.bindings.insert(binding, slot);
            self.aliases.insert(binding, slot);
        }
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.clone(), runtime.to_string());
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
                    this.scopes.push(HashMap::new());
                    slot = handler
                        .name
                        .as_deref()
                        .map(|name| this.declare_handler(handler.binding, name));
                    this.block(&handler.body);
                    this.scopes.pop();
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
            this.scoped_block(body);
            Terminator::TryYield
        })
    }

    /// An `if` arm: `body` in its own scope, then `yield`.
    fn arm(&mut self, body: Option<&[CheckedStmtId]>) -> HirRegion {
        self.region(|this| {
            if let Some(body) = body {
                this.scoped_block(body);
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
                self.scopes.push(HashMap::new());
                self.comptime_case(case);
                self.scopes.pop();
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
                this.scopes.push(HashMap::new());
                this.comptime_case(case);
                this.scopes.pop();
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
                this.scoped_block(body);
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
        self.scopes.push(HashMap::new());
        self.loops.push(EnclosingLoop {
            target: LoopTarget::ComptimeFor,
            cleanup: Vec::new(),
        });
        let body = self.region(|this| {
            this.block(body);
            Terminator::ComptimeContinue
        });
        self.loops.pop();
        self.scopes.pop();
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
                this.loops.push(EnclosingLoop {
                    target: LoopTarget::Loop(label),
                    cleanup: Vec::new(),
                });
                this.scoped_block(body);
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
                this.scopes.push(HashMap::new());
                if let Some(anchor) = anchor {
                    this.stmt(*anchor);
                }
                let orelse = this.region(|this| {
                    if let Some(body) = orelse {
                        this.scoped_block(body);
                    }
                    Terminator::Break(label)
                });
                let case = this.region(|this| {
                    this.scopes.push(HashMap::new());
                    this.case_commands(reads, commands, &mut PatternState::default());
                    this.loops.push(EnclosingLoop {
                        target: LoopTarget::Loop(label),
                        cleanup: Vec::new(),
                    });
                    this.block(body);
                    this.loops.pop();
                    this.scopes.pop();
                    Terminator::MatchComplete
                });
                this.push(HirInstr::Match {
                    cases: vec![case],
                    orelse,
                });
                this.scopes.pop();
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
                this.scoped_block(body);
            }
            Terminator::Break(label)
        })
    }

    /// `for x in it: body else: orelse` — a while-shaped loop driving the
    /// iterator protocol: the iterable is evaluated once into an iterator
    /// slot before the loop. The loop body calls the iterator's raising
    /// `__next__` in a `try` whose handler runs `orelse` and breaks, then
    /// binds the loop variable.
    fn for_loop(&mut self, s: &CheckedStmt) {
        let CheckedStmtOp::For {
            var,
            binding: binding_mode,
            iter,
            body,
            orelse,
            protocol,
        } = &s.op
        else {
            return;
        };
        let checked_iter = self.expr(*iter);
        let protocol = (**protocol
            .as_ref()
            .expect("checked for-loop has an iteration protocol"))
        .clone();
        let binding_plan = *protocol
            .binding
            .clone()
            .expect("checked for-loop protocol has a binding plan");
        debug_assert_eq!(binding_plan.mode, *binding_mode);
        // Evaluate the iterable once into a fresh iterator variable. `$`
        // names can't be produced by the parser, so they never collide with
        // user variables; a monotone `vars.len()` suffix keeps them unique.
        let it_name = format!("$iter{}", self.vars.len());
        let it_var = self.var(&it_name);
        // The iterator `__iter__` returns is a value of its own type in a
        // slot of its own, apart from `it_var`, which holds either a
        // `BorrowIter` reference handle to the named source or the
        // `Bind`-bound owned temporary: a borrowing `__iter__` must not
        // clobber the source the iterator still refers to, and an owned
        // one (`__iter__(var self)`) consumes the source, whose slot is
        // empty from then on. A `BorrowIter`'d source (borrowed origin present) is a loan of
        // storage owned elsewhere; only a `Bind`'d borrowed temporary that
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
            self.push(HirInstr::Bind {
                dest: it_var,
                expr: checked_iter,
                binding_ty: None,
                binding: None,
                invalidations: Vec::new(),
            });
        }
        let iter_var = self.var(&format!("$iterobj{}", self.vars.len()));
        // Normalize the iterable to an iterator with its `__iter__`.
        self.push(HirInstr::GetIter {
            source: it_var,
            dest: iter_var,
            protocol: protocol.clone(),
        });

        self.scopes.push(HashMap::new());
        let binding = s
            .binding
            .expect("checked for-loop binding has a stable owner");
        let v = self.declare_binding(var, Some(binding));
        debug_assert!(
            s.binding_ty
                .is_some_and(|ty| ty.is_equal_canon(self.ctx, binding_plan.binding_ty))
        );
        let raw_var = self.var(&format!("$yield{}", self.vars.len()));
        let label = self.label();
        // The yielded slot is not listed: the binding always consumes it.
        let mut cleanup = vec![v, iter_var];
        if loop_owns_source {
            cleanup.push(it_var);
        }
        let body = self.region(|this| {
            // The loop variable is out of scope in the `else` body.
            let scope = this.scopes.pop();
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
                    iterable: *iter,
                });
                Terminator::TryYield
            });
            let except = HirExcept {
                binding: None,
                slot: None,
                error_ty: None,
                body: this.loop_exit(label, orelse.as_deref()),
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
            this.scopes.extend(scope);
            this.push(HirInstr::BindIteration {
                raw: raw_var,
                dest: v,
                iter: iter_var,
                plan: binding_plan,
                binding,
            });
            this.loops.push(EnclosingLoop {
                target: LoopTarget::Loop(label),
                cleanup,
            });
            this.block(body);
            this.loops.pop();
            Terminator::Continue(label)
        });
        self.scopes.pop();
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
        let Some(frame) = self.loops.last() else {
            self.push_statement(id);
            return;
        };
        self.seal(match (frame.target, exits) {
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

/// The expression roots an opaque statement owns, in source order: the
/// operands the emitter lowers it against. A nested body's are its own CFG's.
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
        CheckedStmtOp::Return(Some(value)) => vec![*value],
        CheckedStmtOp::With { items, .. } => items.iter().map(|item| item.context).collect(),
        // Structured statements and declarations are either decomposed by HIR or
        // rebuilt as independently checked nested CFGs; their nested expressions
        // are not roots of this opaque instruction.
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

/// Whether the expression `id` is the discarded take
/// `_ = __get_address_as_owned_value(k)`, which destroys the pointee where
/// it lies.
fn is_pointee_destroy(checked: &CheckedTables, id: CheckedNodeId) -> bool {
    checked.expression(id).is_some_and(|node| {
        matches!(
            node.op,
            CheckedOp::Address {
                op: mojito_checked::checked::AddressOp::DestroyOwnedValue { .. },
                ..
            }
        )
    })
}

/// Whether the expression `id`, under any implicit operation and transfer
/// over it, is spelled as a place: a name, a field, or a walrus.
fn is_place(checked: &CheckedTables, id: CheckedNodeId) -> bool {
    checked.expression(id).is_some_and(|node| match &node.op {
        CheckedOp::Transfer { value: operand, .. } | CheckedOp::Implicit { operand, .. } => {
            is_place(checked, *operand)
        }
        CheckedOp::Identifier(..) | CheckedOp::Member { .. } | CheckedOp::Named { .. } => true,
        _ => false,
    })
}

/// Whether the expression `id` is a `pop.array` value op (`repeat`,
/// `get`, `replace`).
fn is_pop_array_value_op(checked: &CheckedTables, id: CheckedNodeId) -> bool {
    checked.expression(id).is_some_and(|node| {
        matches!(
            node.op,
            CheckedOp::Mlir {
                op: mojito_checked::checked::MlirOpKind::ArrayRepeat
                    | mojito_checked::checked::MlirOpKind::ArrayGet { .. }
                    | mojito_checked::checked::MlirOpKind::ArrayReplace { .. },
                ..
            }
        )
    })
}

/// Whether the expression `id` is a reference result: the referent of the
/// reference a call returns by its `ref` result convention
/// ([`ImplicitOp::ReadReference`]), under any implicit operations over it.
fn is_reference_result(checked: &CheckedTables, id: CheckedNodeId) -> bool {
    checked.expression(id).is_some_and(|node| match &node.op {
        CheckedOp::Implicit {
            op: ImplicitOp::ReadReference { .. },
            ..
        } => true,
        CheckedOp::Implicit { .. } => node
            .op
            .operands()
            .first()
            .is_some_and(|operand| is_reference_result(checked, *operand)),
        op => op
            .callee()
            .and_then(|callee| callee.contract.as_deref())
            .is_some_and(|contract| contract.reference_result.is_some()),
    })
}

/// Whether the expression `id` is a type or a trait read as a value.
fn is_metatype_value(ctx: &Context, checked: &CheckedTables, id: CheckedNodeId) -> bool {
    checked
        .expression(id)
        .and_then(|node| node.ty)
        .is_some_and(|ty| ty.is_metatype(ctx))
}
