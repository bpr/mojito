//! Stage 4: what a body's emission reads beside its checked statements.
//!
//! The emitter builds a statement from its checked node, as upstream's
//! `StmtParser` does: every one but a compile-time `if`, `for`, `match`, and
//! `assert`. A [`Cfg`] holds the slot of every declaration of the body, numbered
//! in one walk of its statements ([`HirStmt::slots`], [`HirStmt::patterns`],
//! [`HirComprehension`]), and the **region tree** of each of those four
//! ([`HirStmt::lowered`]).
//!
//! A region tree holds basic blocks, as upstream's parser and `LowerSemanticCF`
//! build `hlcf` ops: a `comptime if` and a `comptime match` are each an
//! [`HirInstr::ComptimeIf`] (`hlcf.comptime.if`), and a `comptime for` an
//! [`HirInstr::ComptimeFor`] (`hlcf.comptime.for`). Every region is one block,
//! no terminator jumps between blocks, and a nested statement is its checked
//! node ([`HirInstr::Stmt`]). Each declaration's slot is recorded by its checked
//! binding in [`Cfg::bindings`], by which the emitter resolves a name.

use mojito_checked::ast_type::{AstType, TableParam};
use mojito_checked::checked::{
    CheckedCommand, CheckedComprehensionBinding, CheckedComprehensionClause, CheckedCondition,
    CheckedExpr, CheckedMatchCase, CheckedNodeId, CheckedOp, CheckedPathRead, CheckedStmt,
    CheckedStmtId, CheckedStmtOp, CheckedTables, Discard, EmittedArm, GepIndex, MatchEmission,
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

/// The slots of a `for` loop, in the order they are numbered: the iterable's,
/// its iterator's, the loop target's, and the one `__next__`'s result is
/// stored in.
pub type LoopSlots = [VarId; 4];

/// What HIR holds of one checked statement for the emitter, which builds the
/// statement from its node.
#[derive(Debug, Clone)]
pub struct HirStmt {
    pub node: CheckedStmtId,
    /// The slots the statement declares or writes, under HIR's runtime names
    /// for them: a declaration's or an assignment's one, a `_` discard's fresh
    /// one when it binds its value, those of the leaves a destructuring's
    /// target declares, in source order, a `for` loop's ([`LoopSlots`]), or
    /// those of a `try`'s named handlers, in source order.
    pub slots: Vec<VarId>,
    /// The declarations the patterns of a `match`, or of the `case` conditions
    /// of an `if`, a `while`, or a `guard`, make, in the order the emitter builds
    /// them: a path read, an enum's discriminant, and a binding. One built several
    /// times is here as often, with a slot of its own each time.
    pub patterns: Vec<Self>,
    /// The instructions of a compile-time statement, run in the block the
    /// statement stands in, which the block's terminator ends when it has one.
    pub lowered: Option<HirRegion>,
}

pub type BlockId = NodeIndex;

/// One straight-line instruction inside a basic block. Control flow lives in the
/// block's [`Terminator`], never here.
#[derive(Debug, Clone)]
pub enum HirInstr {
    /// A statement the emitter builds from its node.
    Stmt(HirStmt),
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
        iter: CheckedNodeId,
        iteration: Option<Box<mojito_checked::checked::ComptimeIteration>>,
        var: String,
        binding: Option<mojito_common::owner::OwnerId>,
        body: HirRegion,
        orelse: HirRegion,
    },
}

/// A region of a region op: its one block, a node of its [`Cfg::g`].
#[derive(Debug, Clone, Default)]
pub struct HirRegion {
    pub block: BlockId,
}

/// The slots of a comprehension, whose clauses the emitter builds from its
/// checked node: the collection's, and those of each `for` clause's loop, in
/// clause order.
#[derive(Debug, Clone, Default)]
pub struct HirComprehension {
    pub collection: VarId,
    pub loops: Vec<LoopSlots>,
}

/// How a block hands control to its successor(s), unless a statement of it has
/// ended it.
#[derive(Debug, Clone, Copy)]
pub enum Terminator {
    /// `hlcf.comptime.yield`: an [`HirInstr::ComptimeIf`] arm completed.
    ComptimeYield,
    /// `hlcf.comptime.for.break`: leave the innermost
    /// [`HirInstr::ComptimeFor`].
    ComptimeBreak,
    /// `hlcf.comptime.for.continue`: end this iteration of the innermost
    /// [`HirInstr::ComptimeFor`].
    ComptimeContinue,
    /// `hlcf.unreachable`: no execution reaches the region's end, a `comptime
    /// if` arm no instance takes or the rest of a block after a `comptime assert`
    /// whose condition folds to `False`.
    Unreachable,
}

#[derive(Debug, Default)]
pub struct BasicBlock {
    pub instrs: Vec<HirInstr>,
    /// `None` for the block of a [`HirStmt`], which goes on past it.
    pub term: Option<Terminator>,
}

/// The name prefix of a `_ = value` discard's fresh slot.
///
/// The discard binds its value to the slot, which takes the value's storage,
/// so a `^` transfer hands its source's slot over without the move
/// initializer.
pub const DISCARD_SLOT: &str = "$discard_s";

/// What one function body / statement list lowers to: [`Cfg::g`] is the block
/// arena of its statements' region trees, and holds no edges.
#[derive(Debug)]
pub struct Cfg {
    pub g: StableGraph<BasicBlock, ()>,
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
    /// What HIR holds of each live statement of the suites the emitter walks:
    /// the body, and those nested in a statement it builds from its node.
    pub statements: HashMap<CheckedStmtId, HirStmt>,
    /// The live statements of the body this CFG lowers, in order.
    pub body: Vec<CheckedStmtId>,
    /// The value a function lifted for one expression returns.
    pub returned: Option<CheckedNodeId>,
}

impl Cfg {
    /// Lower a function body whose `params` (in declaration order) seed the
    /// variable interner **first**, so `VarId`s `0..params.len()` are the
    /// parameters — the call ABI the emitter and the VM rely on to bind
    /// arguments. `checked` holds the body's nodes, and `ctx` the types they were checked in.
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

    /// Every statement held, wherever it stands, a pattern's declarations
    /// included.
    pub fn held(&self) -> impl Iterator<Item = &HirStmt> {
        let nested = self.g.node_weights().flat_map(|block| &block.instrs);
        self.statements
            .values()
            .chain(nested.filter_map(|instruction| match instruction {
                HirInstr::Stmt(statement) => Some(statement),
                _ => None,
            }))
            .flat_map(|held| std::iter::once(held).chain(&held.patterns))
    }

    fn build_fn_with_context(
        ctx: &Context,
        params: &[String],
        shadow_captures: HashSet<String>,
        body: &[CheckedStmtId],
        returned: Option<CheckedNodeId>,
        checked: Arc<CheckedTables>,
    ) -> Self {
        let mut vars = params.to_vec();
        let mut lower = Lower {
            ctx,
            g: StableGraph::new(),
            cur: NodeIndex::end(),
            vars: Vec::new(),
            captures: shadow_captures,
            checked,
            bindings: HashMap::new(),
            comprehensions: HashMap::new(),
            statements: HashMap::new(),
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
        lower.suite(body);
        Self {
            g: lower.g,
            vars: lower.vars,
            n_params: params.len(),
            bindings: lower.bindings,
            comprehensions: lower.comprehensions,
            statements: lower.statements,
            body: body.to_vec(),
            returned,
            checked,
        }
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
            CheckedStmtOp::ComptimeFor { body, .. } | CheckedStmtOp::Scope(body) => {
                vec![body.as_slice()]
            }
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

/// The slot of each path a pattern's commands have read, by its match-wide id,
/// as the emitter keeps it while it builds them: a case region, a cluster's arm,
/// and a `|` alternative each start from a copy.
type PathSlots = HashMap<u32, VarId>;

/// Lowering cursor: numbers the slots of each statement in order, and appends
/// to the "current" block of the region being built, of which a block gets its
/// terminator at most once, via [`Lower::seal`].
struct Lower<'c> {
    /// The context the checked types are held in.
    ctx: &'c Context,
    g: StableGraph<BasicBlock, ()>,
    cur: BlockId,
    /// Interner: a variable name's first appearance assigns its `VarId`.
    vars: Vec<String>,
    captures: HashSet<String>,
    /// The program's checked tables, shared with every other lowering.
    checked: Arc<CheckedTables>,
    /// The slot of each checked binding declared so far.
    bindings: HashMap<OwnerId, VarId>,
    /// The comprehensions lowered so far.
    comprehensions: HashMap<CheckedNodeId, HirComprehension>,
    /// What is held of each statement lowered so far.
    statements: HashMap<CheckedStmtId, HirStmt>,
}

impl Lower<'_> {
    /// A region of its own: a fresh block that `build` lowers into, sealed
    /// with the terminator `build` returns unless a part of it sealed it
    /// already.
    fn region(&mut self, build: impl FnOnce(&mut Self) -> Terminator) -> HirRegion {
        self.instructions(|this| {
            let end = build(this);
            this.seal(end);
        })
    }

    /// The instructions `build` lowers, in a fresh block it may leave without a
    /// terminator.
    fn instructions(&mut self, build: impl FnOnce(&mut Self)) -> HirRegion {
        let block = self.g.add_node(BasicBlock::default());
        let enclosing = std::mem::replace(&mut self.cur, block);
        build(self);
        self.cur = enclosing;
        HirRegion { block }
    }

    /// Append `i` to the current block. Dead statements are erased before
    /// they lower ([`CheckedTables::live_statements`]), and `push` still
    /// never appends to a sealed block: every region stays one block.
    fn push(&mut self, i: HirInstr) {
        let block = &mut self.g[self.cur];
        if block.term.is_none() {
            block.instrs.push(i);
        }
    }

    /// Give `cur` its terminator, but only if it isn't already sealed.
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

    /// Number the slots of the comprehensions under `id`. Compile-time parameter arguments,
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
        let mut slots = HirComprehension {
            collection: self.var(&format!("$comprehension{}", self.vars.len())),
            loops: Vec::new(),
        };
        self.clauses(&mut slots, clauses, &node.comprehension_bindings);
        for operand in key.iter().chain([value]) {
            self.lower_comprehensions(*operand);
        }
        self.comprehensions.insert(id, slots);
    }

    /// Number the slots of `clauses` in source order, each `for` clause's loop
    /// into `slots`. `bindings` holds the binder of each `for` clause.
    fn clauses(
        &mut self,
        slots: &mut HirComprehension,
        clauses: &[CheckedComprehensionClause],
        bindings: &[CheckedComprehensionBinding],
    ) {
        let mut bindings = bindings.iter();
        for clause in clauses {
            match clause {
                CheckedComprehensionClause::For {
                    var, iter, target, ..
                } => {
                    let binding = bindings
                        .next()
                        .expect("checked comprehension clause has a binding");
                    self.lower_comprehensions(*iter);
                    slots.loops.push(self.loop_slots(var, Some(binding.owner)));
                    self.suite(target);
                }
                CheckedComprehensionClause::If(condition) => self.lower_comprehensions(*condition),
            }
        }
    }

    /// The slots of a `for` loop over `var`, its checked `binding`. `$` names
    /// can't be produced by the parser, so they never collide with user
    /// variables, and a monotone `vars.len()` suffix keeps them unique.
    fn loop_slots(&mut self, var: &str, binding: Option<OwnerId>) -> LoopSlots {
        let iterable = self.var(&format!("$iter{}", self.vars.len()));
        let iterator = self.var(&format!("$iterobj{}", self.vars.len()));
        let target = self.declare_binding(var, binding);
        let yielded = self.var(&format!("$yield{}", self.vars.len()));
        [iterable, iterator, target, yielded]
    }

    /// The slots straight-line `statement` declares or writes, after
    /// those of its expressions' comprehensions, which it lowers.
    fn statement_slots(&mut self, statement: &CheckedStmt) -> Vec<VarId> {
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
                match self.checked.discard(self.ctx, *value) {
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

    /// Append statement `id` to the current block.
    fn stmt(&mut self, id: CheckedStmtId) {
        let held = self.statement(id);
        self.push(HirInstr::Stmt(held));
    }

    /// The live statements of `body`, each held in [`Cfg::statements`] and in no
    /// block: the emitter walks `body` itself.
    fn suite(&mut self, body: &[CheckedStmtId]) {
        let checked = Arc::clone(&self.checked);
        for id in checked.live_statements(self.ctx, body) {
            self.hold(*id);
        }
    }

    /// Hold statement `id` in [`Cfg::statements`].
    fn hold(&mut self, id: CheckedStmtId) {
        let held = self.statement(id);
        let earlier = self.statements.insert(id, held);
        debug_assert!(earlier.is_none(), "a suite's statement is held once");
    }

    /// What is held of statement `id`, its nested ones lowered: its slots,
    /// numbered in the order the emitter reaches them.
    fn statement(&mut self, id: CheckedStmtId) -> HirStmt {
        let checked = Arc::clone(&self.checked);
        let statement = checked
            .statement(id)
            .expect("a checked body names a statement node of its tables");
        let mut held = HirStmt {
            node: id,
            slots: Vec::new(),
            patterns: Vec::new(),
            lowered: None,
        };
        match &statement.op {
            CheckedStmtOp::If { branches, orelse } => {
                for (cond, body) in branches {
                    self.condition_subject(cond);
                    self.condition_slots(cond, &mut held.patterns);
                    self.suite(body);
                }
                self.suite(orelse.as_deref().unwrap_or_default());
            }
            CheckedStmtOp::While { cond, body, orelse } => {
                self.condition_subject(cond);
                self.suite(orelse.as_deref().unwrap_or_default());
                self.condition_slots(cond, &mut held.patterns);
                self.suite(body);
            }
            CheckedStmtOp::For {
                var,
                iter,
                body,
                orelse,
                ..
            } => {
                self.lower_comprehensions(*iter);
                held.slots = self.loop_slots(var, statement.binding).to_vec();
                self.suite(orelse.as_deref().unwrap_or_default());
                self.suite(body);
            }
            CheckedStmtOp::Guard { cond, orelse } => {
                self.condition_subject(cond);
                self.condition_slots(cond, &mut held.patterns);
                self.suite(orelse);
            }
            CheckedStmtOp::Try {
                body,
                handlers,
                orelse,
                finalbody,
                ..
            } => {
                self.suite(body);
                for handler in handlers {
                    if let Some(name) = &handler.name {
                        (held.slots).push(self.declare_handler(handler.binding, name));
                    }
                    self.suite(&handler.body);
                }
                self.suite(orelse.as_deref().unwrap_or_default());
                self.suite(finalbody.as_deref().unwrap_or_default());
            }
            CheckedStmtOp::Match {
                anchor: Some(anchor),
                cases,
                emission,
            } => {
                self.hold(*anchor);
                self.case_slots(cases, emission, &PathSlots::new(), &mut held.patterns);
            }
            CheckedStmtOp::Scope(body) => self.suite(body),
            _ if lowers(&statement.op) => {
                held.lowered = Some(self.instructions(|this| this.lower(statement)));
            }
            _ => held.slots = self.statement_slots(statement),
        }
        held
    }

    /// Lower the value condition `cond` tests: a boolean's comprehensions, or
    /// the anchor of a `case` condition.
    fn condition_subject(&mut self, cond: &CheckedCondition) {
        match cond {
            CheckedCondition::Expr(test) => self.lower_comprehensions(*test),
            CheckedCondition::Case { subject, .. } => {
                if let Some(anchor) = subject.anchor() {
                    self.hold(*anchor);
                }
            }
        }
    }

    /// Number the slots of the commands of condition `cond`, when it is a `case`
    /// one, into `patterns`.
    fn condition_slots(&mut self, cond: &CheckedCondition, patterns: &mut Vec<HirStmt>) {
        if let CheckedCondition::Case {
            commands, reads, ..
        } = cond
        {
            let commands: Vec<_> = commands.iter().collect();
            self.command_slots(reads, &commands, &mut PathSlots::new(), patterns);
        }
    }

    /// Lower `statement`, one that [`lowers`], into the current block.
    fn lower(&mut self, statement: &CheckedStmt) {
        match &statement.op {
            CheckedStmtOp::ComptimeIf {
                branches,
                values,
                orelse,
            } => self.comptime_if(branches, values, orelse.as_deref()),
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
            } => self.comptime_for(var, (*iter, iteration.clone()), statement.binding, body),
            CheckedStmtOp::ComptimeMatch { anchor, cases } => self.comptime_match(*anchor, cases),
            _ => {}
        }
    }

    /// Number the slots of the case entries `emission` lists, and of their bodies,
    /// in the order the emitter builds them: a case's commands, its guard, and its
    /// body, or a cluster's shared read and discriminant, then each group's test
    /// and residuals, and the complement. Each starts from its own copy of
    /// `paths`. The patterns' declarations go to `patterns`.
    fn case_slots(
        &mut self,
        cases: &[CheckedMatchCase],
        emission: &MatchEmission,
        paths: &PathSlots,
        patterns: &mut Vec<HirStmt>,
    ) {
        for arm in &emission.arms {
            let mut paths = paths.clone();
            match arm {
                EmittedArm::Case(entry) => {
                    let (case, commands) = entry.of(cases);
                    if case.unreachable {
                        continue;
                    }
                    self.command_slots(&case.reads, &commands, &mut paths, patterns);
                    if let Some(guard) = case.guard {
                        self.lower_comprehensions(guard);
                    }
                    self.suite(&case.body);
                }
                EmittedArm::Cluster(cluster) => {
                    let (case, tested) = cluster.tested.of(cases);
                    self.read_slots(&case.reads, tested.reads(), &mut paths, patterns);
                    let tag = match tested {
                        CheckedCommand::EnumTag { tag, .. } => {
                            patterns.push(self.statement(*tag));
                            self.declared_slot(*tag)
                        }
                        _ => None,
                    };
                    let mut tests = Vec::new();
                    for group in &cluster.groups {
                        let (case, command) = group.test.of(cases);
                        self.read_slots(&case.reads, command.reads(), &mut paths, patterns);
                        if let (CheckedCommand::EnumTag { tag: own, .. }, Some(slot)) =
                            (command, tag)
                        {
                            self.name_declaration(*own, slot);
                        }
                        tests.push((command.test(), &group.residuals));
                    }
                    for (test, residuals) in tests {
                        if let Some(test) = test {
                            self.lower_comprehensions(test);
                        }
                        self.case_slots(cases, residuals, &paths, patterns);
                    }
                    if let Some(complement) = &cluster.complement {
                        self.case_slots(cases, complement, &paths, patterns);
                    }
                }
            }
        }
    }

    /// Number the slots of a command list in the order the emitter builds it: each
    /// test after the path reads it needs, each binding's path read, and each `|`
    /// alternative from its own copy of `paths`, then every binding's declaration.
    /// A binding the first alternative declares is the slot the later ones assign.
    /// One after a `Consume` makes its path reads with its declaration.
    fn command_slots(
        &mut self,
        reads: &[CheckedPathRead],
        commands: &[&CheckedCommand],
        paths: &mut PathSlots,
        patterns: &mut Vec<HirStmt>,
    ) {
        let mut consumed = false;
        for command in commands {
            consumed |= matches!(command, CheckedCommand::Consume { .. });
            if !(consumed && command.is_bind()) {
                self.read_slots(reads, command.reads(), paths, patterns);
            }
            if let CheckedCommand::EnumTag { tag, .. } = command {
                patterns.push(self.statement(*tag));
            }
            if let Some(test) = command.test() {
                self.lower_comprehensions(test);
            }
            if let CheckedCommand::Alternatives(alternatives) = command {
                for commands in alternatives {
                    let commands: Vec<_> = commands.iter().collect();
                    self.command_slots(reads, &commands, &mut paths.clone(), patterns);
                }
            }
        }
        for command in commands {
            if let CheckedCommand::Bind { declaration, .. }
            | CheckedCommand::Consume { declaration } = command
            {
                self.read_slots(reads, command.reads(), paths, patterns);
                patterns.push(self.statement(*declaration));
            }
        }
    }

    /// Number the slots of the path reads `chain` (indices into `reads`) of a
    /// command: a path `paths` holds is named by the read's declaration, and any
    /// other is read by it and noted.
    fn read_slots(
        &mut self,
        reads: &[CheckedPathRead],
        chain: &[u32],
        paths: &mut PathSlots,
        patterns: &mut Vec<HirStmt>,
    ) {
        for read in chain.iter().filter_map(|index| reads.get(*index as usize)) {
            if let Some(&slot) = paths.get(&read.path) {
                self.name_declaration(read.declaration, slot);
            } else {
                patterns.push(self.statement(read.declaration));
                if let Some(declared) = self.declared_slot(read.declaration) {
                    paths.insert(read.path, declared);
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

    /// Make the binding of declaration `declaration`, which is not built, name
    /// `slot`, which holds its value: another command's read of the path, or a
    /// cluster's discriminant.
    fn name_declaration(&mut self, declaration: CheckedStmtId, slot: VarId) {
        let statement = self.checked.statement(declaration);
        if let Some(binding) = statement.and_then(|statement| statement.binding) {
            self.bindings.insert(binding, slot);
        }
    }

    /// `comptime if`/`elif`/`else` as `hlcf.comptime.if`: every condition
    /// first, as the op's attributes, then one region per arm. An arm a
    /// closed condition rules out is a bare `unreachable`, as
    /// `markRegionDeadDueToConstantCond` leaves it, so the ownership checks
    /// never see its body ([`CheckedTables::comptime_arms_taken`]).
    fn comptime_if(
        &mut self,
        branches: &[(CheckedCondition, Vec<CheckedStmtId>)],
        values: &[Option<TableParam>],
        orelse: Option<&[CheckedStmtId]>,
    ) {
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
        self.lower_comprehensions(iter);
        let body = self.region(|this| {
            this.block(body);
            Terminator::ComptimeContinue
        });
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

/// Whether `op` is lowered to instructions ([`HirStmt::lowered`]). A
/// `comptime if` with a `case` condition is refused by the emitter.
fn lowers(op: &CheckedStmtOp) -> bool {
    match op {
        CheckedStmtOp::ComptimeIf { branches, .. } => {
            branches.iter().all(|(cond, _)| cond.boolean().is_some())
        }
        CheckedStmtOp::ComptimeAssert { .. }
        | CheckedStmtOp::ComptimeFor { .. }
        | CheckedStmtOp::ComptimeMatch { .. } => true,
        _ => false,
    }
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
