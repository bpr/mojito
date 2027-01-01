//! The check's emitted nodes: one per statement and expression occurrence,
//! allocated when the check enters the statement that holds it, or the
//! construction it spells, or a match test or condition it plans, each
//! holding its op and carrying the facts the check decides there, as
//! upstream's emitters create each op when they emit it and set each
//! decided fact on it as an attribute. A fact that names another operation
//! (a spelled sugar's construction, a match plan's commands) holds that
//! operation's node, as an op names its operands' values.
//!
//! A node's op is set when the node is allocated, from its syntax, with its
//! operands the nodes allocated for its operands (`ops`), and never changes:
//! what the check decides later is a fact on the node, and the seal wraps
//! the node in a node per implicit operation those facts, and its consumer's
//! use, decide on its value (`CheckedOp::Implicit`), so lowering sees each as
//! an op. So a probe's roll-back drops the nodes it allocated, ops and all, and
//! restores only records.
//!
//! An index finds an occurrence's node. An occurrence no node holds yet
//! keeps a pending record, which moves onto the node when one is allocated
//! for it; a span is never in both.
//!
//! Syntax the check types only to evaluate it (a compile-time operator's
//! dunder call, an origin alias's construction, a `rebind` target) is typed
//! inside an evaluation (`open_evaluation`/`close_evaluation`), as
//! upstream's parameter evaluator emits speculatively, reads the callee and
//! type off the ops it emitted, folds them into an attribute, and erases
//! them: closing it erases every record the evaluation created on syntax no
//! node holds. So nothing is pending when the check ends, and every fact
//! handed off is an attribute on an emitted op.
//!
//! The emitter journals as the fact stores do (`fact_store`): a probe's
//! writes and allocations are undone when it rolls back.
//!
//! The seal reads a declaration's nodes before the first body and a body's
//! where its check ends ([`Emitter::close`]). A node it has read takes no fact
//! from then on, which a debug build asserts, as upstream's ops are final when
//! their body's emission ends. A probe may still set one and roll it back.
//!
//! A statement is final sooner, when its own check ends
//! ([`Emitter::end_statement`]), as the ops of one upstream has parsed are: a
//! later statement may type its syntax again and record what it holds, but
//! changes no fact of it, which a debug build asserts too. An expression is
//! final when its own check ends, but for the facts its consumer still writes
//! (`checks`).
//!
//! What a consumer makes of a value (its conversion, a copy or a borrow of it,
//! the constant it reads it as) is held beside the value's node
//! ([`EmittedNodes::uses`]), and erased where its record is.
//!
//! The syntax of each construction the check spelled stays here, beside
//! its node, for the check's own reads of it, as upstream's parser keeps
//! its tree while the ops name values: it never crosses the handoff.

mod checks;
mod ops;

use checks::{Checks, ChecksProbe};
use mojito_ast::ast::{Expr, Stmt, StmtKind};
use mojito_ast::visit::{self, Visitor};
use mojito_checked::ast_type::AstType;
use mojito_checked::checked::{CheckedNodeId, CheckedStmtId, InteriorInvalidation, NodeFacts};
use mojito_checked::emitted::{
    EmittedDesugar, EmittedExpr, EmittedNodes, EmittedSlot, EmittedStmt,
};
use mojito_checked::fact_store::{FactMap, ProbeMark};
use mojito_common::timing;
use mojito_common::token::SourceSpan;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The statement and expression nodes the check has allocated, the index
/// from occurrence to node, and the pending records.
#[derive(Debug, Default)]
pub struct Emitter {
    nodes: EmittedNodes,
    /// The nodes sealed: their body's check has ended.
    sealed: HashSet<EmittedSlot>,
    /// The nodes of the statements whose check has ended, in a debug build.
    ended: HashSet<EmittedSlot>,
    /// Each kept write of an ended node since the last statement ended, with
    /// the record it displaced, oldest first.
    late: Vec<(EmittedSlot, Option<Box<NodeFacts>>)>,
    /// The expressions whose check has ended, in a debug build.
    checks: Checks,
    pending: FactMap<SourceSpan, NodeFacts>,
    /// Each probed node write's slot and the record it displaced, oldest
    /// first.
    undo: Vec<(EmittedSlot, Option<Box<NodeFacts>>)>,
    probes: u32,
    /// The syntax of each spelled construction, by its root's node.
    constructions: BTreeMap<CheckedNodeId, Expr>,
    /// Each probed respelling's construction node and the spelling it
    /// displaced, oldest first.
    respellings: Vec<(CheckedNodeId, Expr)>,
    /// The evaluations open.
    evaluations: u32,
    /// Each occurrence an open evaluation created a pending record or a use at,
    /// oldest first.
    evaluated: Vec<SourceSpan>,
}

impl Emitter {
    /// The record at `at`: its node's when one holds the occurrence, its
    /// pending record otherwise.
    pub fn get(&self, at: &SourceSpan) -> Option<&NodeFacts> {
        match self.nodes.index.get(at) {
            Some(slot) => self.facts(*slot),
            None => self.pending.get(at),
        }
    }

    /// The type of the value at `at`: a spelled sugar's is its construction's,
    /// which its consumer may spell after the sugar was typed.
    pub(super) fn type_at(&self, at: &SourceSpan) -> Option<AstType> {
        let facts = self.get(at)?;
        match facts.spelled_construction {
            Some(CheckedNodeId(construction)) if !facts.has_operation_record() => {
                self.type_at(&self.nodes.expressions[construction as usize].at)
            }
            _ => facts.ty,
        }
    }

    /// Emit `statement` and every statement and expression under it,
    /// unless the check entered it before: the statement's node either way,
    /// none only when an expression holds its occurrence.
    pub(super) fn enter_statement(&mut self, statement: &Stmt) -> Option<CheckedStmtId> {
        let at = statement.source_span();
        if !self.nodes.index.contains_key(&at) {
            let start = self.allocated();
            visit::walk_stmt(&mut Allocation(self), statement);
            visit::walk_stmt(
                &mut Operations {
                    emitter: self,
                    start,
                },
                statement,
            );
        }
        match self.nodes.index.get(&at)? {
            EmittedSlot::Statement(id) => Some(*id),
            EmittedSlot::Expression(_) => None,
        }
    }

    /// The nodes, as the seal reads them.
    pub(super) const fn nodes(&self) -> &EmittedNodes {
        &self.nodes
    }

    /// Hold `desugars` by their statements' nodes. A statement no node holds
    /// keeps [`EmittedNodes::MISSING`], which the seal rejects.
    pub(super) fn hold_desugars(
        &mut self,
        desugars: HashMap<SourceSpan, super::desugar::StatementDesugar>,
    ) {
        for (at, desugar) in desugars {
            let statements = (desugar.statements.iter())
                .map(
                    |statement| match self.nodes.index.get(&statement.source_span()) {
                        Some(EmittedSlot::Statement(id)) => *id,
                        _ => EmittedNodes::MISSING,
                    },
                )
                .collect();
            let binder = desugar.binder;
            let desugar = EmittedDesugar { statements, binder };
            self.nodes.desugars.insert(at, desugar);
        }
    }

    /// Hold `statement`'s nodes as final, in a debug build: its check, which
    /// entered it at the node counts `start`, has ended. They are those of its
    /// syntax and every one allocated since. A struct's or a trait's members
    /// are checked after it.
    pub(super) fn end_statement(&mut self, statement: &Stmt, start: Allocated) {
        self.assert_final();
        if !cfg!(debug_assertions)
            || matches!(
                statement.kind,
                StmtKind::Struct { .. } | StmtKind::Trait { .. }
            )
        {
            return;
        }
        self.assert_unchanged();
        visit::walk_stmt(&mut Ending(self), statement);
        let now = self.allocated();
        self.ended.extend(
            (start.statements..now.statements)
                .map(|position| EmittedSlot::Statement(CheckedStmtId(slot_position(position)))),
        );
        self.ended.extend(
            (start.expressions..now.expressions)
                .map(|position| EmittedSlot::Expression(CheckedNodeId(slot_position(position)))),
        );
    }

    /// Whether what the check records now may still be undone: a probe or an
    /// evaluation is open.
    pub(super) const fn speculates(&self) -> bool {
        self.probes > 0 || self.evaluations > 0
    }

    /// Both arenas' node counts: a node at or past them was allocated since.
    pub(super) const fn allocated(&self) -> Allocated {
        Allocated {
            statements: self.nodes.statements.len(),
            expressions: self.nodes.expressions.len(),
        }
    }

    /// Hold the nodes `sealed` as read: their body's check has ended.
    pub(super) fn close(&mut self, sealed: impl IntoIterator<Item = EmittedSlot>) {
        self.assert_final();
        self.assert_unchanged();
        self.sealed.extend(sealed);
    }

    /// Emit `expression` and every statement and expression under it that
    /// no node holds yet (a synthesized test or condition, a construction
    /// the check spelled): the expression's node, none only when a
    /// statement holds its occurrence.
    pub(super) fn enter_expression(&mut self, expression: &Expr) -> Option<CheckedNodeId> {
        let at = expression.source_span();
        if !self.nodes.index.contains_key(&at) {
            let start = self.allocated();
            visit::walk_expr(&mut Allocation(self), expression);
            visit::walk_expr(
                &mut Operations {
                    emitter: self,
                    start,
                },
                expression,
            );
        }
        match self.nodes.index.get(&at)? {
            EmittedSlot::Expression(id) => Some(*id),
            EmittedSlot::Statement(_) => None,
        }
    }

    /// Emit the construction the check spelled for a sugar, keeping its
    /// syntax beside its node: the node the sugar's record names. Overload
    /// ranking spells a sugar at each candidate's parameter under one
    /// identity (`Int(…)` under `*ts: Int`, `List[Int](…)` under `elements:
    /// List[Int]`) before the selected candidate binds it, so a respelling
    /// re-emits the construction's ops and the latest spelling is kept; a
    /// probe's roll-back restores the spelling it displaced.
    pub(super) fn enter_construction(&mut self, construction: Expr) -> Option<CheckedNodeId> {
        let id = self.enter_expression(&construction)?;
        if self
            .constructions
            .get(&id)
            .is_some_and(|spelled| *spelled != construction)
        {
            self.emit_spelling(&construction);
            if let Some(displaced) = self.constructions.insert(id, construction)
                && self.probes > 0
            {
                self.respellings.push((id, displaced));
            }
        } else {
            self.constructions.entry(id).or_insert(construction);
        }
        Some(id)
    }

    /// Whether the node at `construction`'s occurrence holds another
    /// spelling than `construction`: overload ranking spelled the sugar at
    /// another candidate's parameter there.
    pub(super) fn respelled(&self, construction: &Expr) -> bool {
        matches!(
            self.nodes.index.get(&construction.source_span()),
            Some(EmittedSlot::Expression(id))
                if self.constructions.get(id).is_some_and(|spelled| spelled != construction)
        )
    }

    /// The syntax of the construction the check spelled for the sugar at
    /// `sugar`, when it spelled one.
    pub(super) fn construction(&self, sugar: &SourceSpan) -> Option<&Expr> {
        let facts = self.get(sugar)?;
        (!facts.has_operation_record())
            .then_some(facts.spelled_construction?)
            .and_then(|construction| self.constructions.get(&construction))
    }

    /// The record at `at`, created if absent: the write path.
    pub(super) fn record(&mut self, at: SourceSpan) -> &mut NodeFacts {
        self.note_written(&at);
        if let Some(slot) = self.nodes.index.get(&at).copied() {
            return self.write(slot).get_or_insert_default();
        }
        self.note_evaluated(&at);
        self.pending.entry(at).or_default()
    }

    /// The record at `at` handed out for mutation; only an existing one
    /// counts as written.
    pub(super) fn get_mut(&mut self, at: &SourceSpan) -> Option<&mut NodeFacts> {
        self.note_written(at);
        match self.nodes.index.get(at).copied() {
            Some(slot) if self.facts(slot).is_some() => self.write(slot).as_deref_mut(),
            Some(_) => None,
            None => self.pending.get_mut(at),
        }
    }

    /// Take the record at `at` out, and erase the use of its value; a removal is
    /// journaled.
    pub(super) fn remove(&mut self, at: &SourceSpan) -> Option<NodeFacts> {
        self.forget_use(at);
        self.note_written(at);
        let Some(slot) = self.nodes.index.get(at).copied() else {
            return self.pending.remove(at);
        };
        if self.probes == 0 {
            self.assert_open(slot);
            self.note_late(slot);
        }
        let removed = self.facts_mut(slot).take();
        if self.probes > 0 && removed.is_some() {
            self.undo.push((slot, removed.clone()));
        }
        removed.map(|facts| *facts)
    }

    /// The interiors that end at `at`: those the occurrence's own evaluation
    /// ends, then those its consumer's write to it does, each once.
    pub(super) fn invalidations(&self, at: &SourceSpan) -> Vec<InteriorInvalidation> {
        let own = self
            .get(at)
            .and_then(|facts| facts.interior_invalidations.as_ref());
        let mut ended = own.cloned().unwrap_or_default();
        self.nodes.value_use(at).append_written(&mut ended);
        ended
    }

    /// Whether a node holds the occurrence at `at`.
    pub(super) fn holds(&self, at: &SourceSpan) -> bool {
        self.nodes.index.contains_key(at)
    }

    /// Start an evaluation: a pending record or use created from here until
    /// `close_evaluation(mark)` is erased then, unless a node holds its
    /// occurrence by that time. Evaluations nest.
    pub(super) const fn open_evaluation(&mut self) -> EvaluationMark {
        self.evaluations += 1;
        EvaluationMark(self.evaluated.len())
    }

    /// End the evaluation `mark` opened, erasing every record and use it
    /// created on syntax no node holds; the erasure is journaled, so a probe
    /// around the evaluation restores it when it rolls back.
    pub(super) fn close_evaluation(&mut self, mark: EvaluationMark) {
        for at in self.evaluated.split_off(mark.0) {
            if !self.nodes.index.contains_key(&at) {
                self.reopen(&at);
                self.pending.remove(&at);
                self.forget_use(&at);
            }
        }
        self.evaluations -= 1;
    }

    /// Erase the record and use of every occurrence in `expression` no node holds,
    /// and of each construction such an occurrence spelled: syntax that
    /// turned out, once typed, to have been typed only to evaluate it.
    pub(super) fn discard_unheld(&mut self, expression: &Expr) {
        let mut unheld = Unheld {
            emitter: self,
            constructions: Vec::new(),
        };
        visit::walk_expr(&mut unheld, expression);
        while let Some(construction) = unheld.constructions.pop() {
            visit::walk_expr(&mut unheld, &construction);
        }
    }

    /// Start journaling writes and allocations; `roll_back(mark)` undoes
    /// them.
    pub(super) const fn open_probe(&mut self) -> EmitProbe {
        self.probes += 1;
        EmitProbe {
            statements: self.nodes.statements.len(),
            expressions: self.nodes.expressions.len(),
            undo: self.undo.len(),
            respellings: self.respellings.len(),
            checks: self.checks.open_probe(),
            uses: self.nodes.uses.open_probe(),
            pending: self.pending.open_probe(),
        }
    }

    /// Undo every write since `mark` was opened, newest first, then drop
    /// the nodes allocated since, with their ops and index entries. A pending record a dropped node took is
    /// restored by the pending store's own roll-back.
    pub(super) fn roll_back(&mut self, mark: EmitProbe) {
        for (slot, previous) in self.undo.split_off(mark.undo).into_iter().rev() {
            *self.facts_mut(slot) = previous;
        }
        for at in self
            .nodes
            .statements
            .drain(mark.statements..)
            .map(|node| node.at)
            .chain(
                self.nodes
                    .expressions
                    .drain(mark.expressions..)
                    .map(|node| node.at),
            )
        {
            self.nodes.index.remove(&at);
        }
        self.constructions
            .split_off(&CheckedNodeId(slot_position(mark.expressions)));
        // A construction allocated before the probe and respelled inside it
        // takes back its spelling and that spelling's ops.
        for (id, displaced) in self
            .respellings
            .split_off(mark.respellings)
            .into_iter()
            .rev()
        {
            if (id.0 as usize) < mark.expressions {
                self.emit_spelling(&displaced);
                self.constructions.insert(id, displaced);
            }
        }
        self.checks.roll_back(mark.checks);
        self.nodes.uses.roll_back(mark.uses);
        self.pending.roll_back(mark.pending);
        self.probes -= 1;
    }

    /// End the innermost probe, keeping its writes and the nodes it
    /// allocated: a probe around it still undoes them.
    pub(super) fn keep_probed(&mut self) {
        self.checks.keep_probed();
        self.nodes.uses.keep_probed();
        self.pending.keep_probed();
        self.probes -= 1;
        if self.probes == 0 {
            for (slot, previous) in std::mem::take(&mut self.undo) {
                self.assert_open(slot);
                if self.is_late(slot) {
                    self.late.push((slot, previous));
                }
            }
            self.respellings.clear();
        }
    }

    /// The emitted nodes, each holding the facts set on it, less any
    /// record a cleared fact left empty. Nothing is pending: every site
    /// types its evaluation-only syntax inside an evaluation, which erases
    /// what it created, so every record is on a node. The constructions'
    /// syntax does not cross the handoff.
    pub(super) fn into_nodes(mut self) -> EmittedNodes {
        let (mut on_nodes, mut opless) = (0u64, 0u64);
        let mut seal = |op: bool, facts: &mut Option<Box<NodeFacts>>| {
            opless += u64::from(!op);
            if facts.as_ref().is_some_and(|facts| facts.is_empty()) {
                *facts = None;
            }
            on_nodes += u64::from(facts.is_some());
        };
        for node in &mut self.nodes.statements {
            seal(node.op.is_some(), &mut node.facts);
        }
        for node in &mut self.nodes.expressions {
            seal(node.op.is_some(), &mut node.facts);
        }
        self.assert_final();
        self.assert_unchanged();
        debug_assert!(
            self.pending.is_empty(),
            "a record was left on syntax no node holds"
        );
        debug_assert!(
            (self.nodes.uses.keys()).all(|at| self.nodes.index.contains_key(at)),
            "a use was left on syntax no node holds"
        );
        timing::count("emit.node_records", on_nodes);
        timing::count("emit.opless_nodes", opless);
        self.nodes
    }

    /// Assert that no fact is kept on a sealed node: the seal has read it.
    fn assert_open(&self, slot: EmittedSlot) {
        debug_assert!(
            !self.sealed.contains(&slot),
            "a fact was set on a sealed node: {:?}",
            self.occurrence(slot)
        );
    }

    /// Assert that the writes of ended nodes since the last statement ended
    /// left each the facts it had.
    fn assert_unchanged(&mut self) {
        let mut seen = HashSet::new();
        for (slot, previous) in std::mem::take(&mut self.late) {
            if !seen.insert(slot) {
                continue;
            }
            let (previous, now) = (previous.unwrap_or_default(), self.facts(slot));
            let changed = previous.changed(now.unwrap_or(&NodeFacts::EMPTY), |_| true);
            debug_assert!(
                changed.is_empty(),
                "{} changed after its statement's check ended: {:?}",
                changed.join(", "),
                self.occurrence(slot)
            );
        }
    }

    /// Note the record of `slot` before a write that is kept, when its
    /// statement's check has ended.
    fn note_late(&mut self, slot: EmittedSlot) {
        if self.is_late(slot) {
            let previous = self.facts(slot).cloned().map(Box::new);
            self.late.push((slot, previous));
        }
    }

    fn is_late(&self, slot: EmittedSlot) -> bool {
        self.ended.contains(&slot)
    }

    fn occurrence(&self, slot: EmittedSlot) -> &SourceSpan {
        match slot {
            EmittedSlot::Statement(id) => &self.nodes.statements[id.0 as usize].at,
            EmittedSlot::Expression(id) => &self.nodes.expressions[id.0 as usize].at,
        }
    }

    fn facts(&self, slot: EmittedSlot) -> Option<&NodeFacts> {
        match slot {
            EmittedSlot::Statement(id) => self.nodes.statements[id.0 as usize].facts.as_deref(),
            EmittedSlot::Expression(id) => self.nodes.expressions[id.0 as usize].facts.as_deref(),
        }
    }

    fn facts_mut(&mut self, slot: EmittedSlot) -> &mut Option<Box<NodeFacts>> {
        match slot {
            EmittedSlot::Statement(id) => &mut self.nodes.statements[id.0 as usize].facts,
            EmittedSlot::Expression(id) => &mut self.nodes.expressions[id.0 as usize].facts,
        }
    }

    /// Allocate what `construction` names that no node holds, and set the
    /// ops of every node it names from its syntax, over the ops an earlier
    /// spelling under the same identities set.
    fn emit_spelling(&mut self, construction: &Expr) {
        visit::walk_expr(&mut Allocation(self), construction);
        visit::walk_expr(
            &mut Operations {
                emitter: self,
                start: Allocated::default(),
            },
            construction,
        );
    }

    /// Allocate a node for `at` unless one holds it, moving its pending
    /// record onto it; the node's slot either way.
    fn allocate(&mut self, at: SourceSpan, kind: ArenaKind) -> EmittedSlot {
        let vacant = match self.nodes.index.entry(at) {
            Entry::Occupied(occupied) => return *occupied.get(),
            Entry::Vacant(vacant) => vacant,
        };
        let facts = self.pending.remove(vacant.key()).map(Box::new);
        let at = vacant.key().clone();
        let slot = match kind {
            ArenaKind::Statement => {
                let id = CheckedStmtId(slot_position(self.nodes.statements.len()));
                self.nodes.statements.push(EmittedStmt {
                    at,
                    op: None,
                    applications: Vec::new(),
                    loop_target: None,
                    facts,
                });
                EmittedSlot::Statement(id)
            }
            ArenaKind::Expression => {
                let id = CheckedNodeId(slot_position(self.nodes.expressions.len()));
                self.nodes.expressions.push(EmittedExpr {
                    at,
                    op: None,
                    applications: Vec::new(),
                    loop_targets: Vec::new(),
                    facts,
                });
                EmittedSlot::Expression(id)
            }
        };
        *vacant.insert(slot)
    }

    /// Note the first pending record or use an open evaluation is about to
    /// create at `at`.
    fn note_evaluated(&mut self, at: &SourceSpan) {
        if self.evaluations > 0
            && !self.pending.contains_key(at)
            && !self.nodes.uses.contains_key(at)
        {
            self.evaluated.push(at.clone());
        }
    }

    /// A node's record slot handed out for a write: journaled under a probe.
    fn write(&mut self, slot: EmittedSlot) -> &mut Option<Box<NodeFacts>> {
        if self.probes == 0 {
            self.assert_open(slot);
            self.note_late(slot);
        } else {
            let previous = self.facts(slot).cloned().map(Box::new);
            self.undo.push((slot, previous));
        }
        self.facts_mut(slot)
    }
}

/// An emitter's positions when a probe opened.
#[derive(Debug, Clone, Copy)]
pub(super) struct EmitProbe {
    statements: usize,
    expressions: usize,
    undo: usize,
    respellings: usize,
    checks: ChecksProbe,
    uses: ProbeMark,
    pending: ProbeMark,
}

/// An emitter's evaluated-record position when an evaluation opened.
#[derive(Debug, Clone, Copy)]
pub(super) struct EvaluationMark(usize);

#[derive(Debug, Clone, Copy)]
enum ArenaKind {
    Statement,
    Expression,
}

/// Both arenas' node counts at one moment.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Allocated {
    statements: usize,
    expressions: usize,
}

/// The walk that allocates a subtree.
struct Allocation<'a>(&'a mut Emitter);

impl Visitor for Allocation<'_> {
    fn visit_stmt(&mut self, statement: &Stmt) {
        self.0
            .allocate(statement.source_span(), ArenaKind::Statement);
    }

    fn visit_expr(&mut self, expr: &Expr) {
        self.0.allocate(expr.source_span(), ArenaKind::Expression);
    }
}

/// The walk that ends a subtree's nodes.
struct Ending<'a>(&'a mut Emitter);

impl Visitor for Ending<'_> {
    fn visit_stmt(&mut self, statement: &Stmt) {
        self.end(&statement.source_span());
    }

    fn visit_expr(&mut self, expr: &Expr) {
        self.end(&expr.source_span());
    }
}

impl Ending<'_> {
    fn end(&mut self, at: &SourceSpan) {
        if let Some(slot) = self.0.nodes.index.get(at) {
            self.0.ended.insert(*slot);
        }
    }
}

/// The walk that erases the pending record and use of every occurrence no node
/// holds, collecting the constructions those occurrences spelled.
struct Unheld<'a> {
    emitter: &'a mut Emitter,
    constructions: Vec<Expr>,
}

impl Visitor for Unheld<'_> {
    fn visit_expr(&mut self, expression: &Expr) {
        let at = expression.source_span();
        if let Some(construction) = self.emitter.construction(&at) {
            self.constructions.push(construction.clone());
        }
        if !self.emitter.holds(&at) {
            self.emitter.pending.remove(&at);
            self.emitter.forget_use(&at);
        }
    }
}

/// The walk that sets the op of every node of a subtree allocated since
/// `start`, once the subtree is allocated.
struct Operations<'a> {
    emitter: &'a mut Emitter,
    start: Allocated,
}

impl Visitor for Operations<'_> {
    fn visit_stmt(&mut self, statement: &Stmt) {
        let Some(&EmittedSlot::Statement(id)) =
            self.emitter.nodes.index.get(&statement.source_span())
        else {
            return;
        };
        let position = id.0 as usize;
        if position < self.start.statements {
            return;
        }
        let ops = ops::Ops {
            index: &self.emitter.nodes.index,
        };
        if let Ok(op) = ops.statement(statement) {
            let node = &mut self.emitter.nodes.statements[position];
            node.op = Some(op.op);
            node.applications = op.applications;
            node.loop_target = op.loop_target;
        }
    }

    fn visit_expr(&mut self, expression: &Expr) {
        let Some(&EmittedSlot::Expression(id)) =
            self.emitter.nodes.index.get(&expression.source_span())
        else {
            return;
        };
        let position = id.0 as usize;
        if position < self.start.expressions {
            return;
        }
        let ops = ops::Ops {
            index: &self.emitter.nodes.index,
        };
        if let Ok(op) = ops.expression(expression) {
            let node = &mut self.emitter.nodes.expressions[position];
            node.op = Some(op.op);
            node.applications = op.applications;
            node.loop_targets = op.loop_targets;
        }
    }
}

fn slot_position(position: usize) -> u32 {
    u32::try_from(position).expect("an emitter arena fits u32 slots")
}

#[cfg(test)]
mod tests {
    use super::Emitter;
    use mojito_ast::ast::{
        BindingMode, DestructureTarget, DestructureTargetKind, Expr, ExprKind, ParamArg, PrefixOp,
        Stmt, StmtKind,
    };
    use mojito_checked::checked::{CheckedNodeId, CheckedOp, CheckedParamArg};
    use mojito_checked::emitted::EmittedSlot;
    use mojito_common::token::{SourceSpan, Span};
    use std::collections::HashMap;

    fn truth() -> Expr {
        Expr::new(ExprKind::Bool(true), Span::default())
    }

    fn statement() -> Stmt {
        expression_statement(truth())
    }

    fn expression_statement(value: Expr) -> Stmt {
        Stmt::new(StmtKind::Expr(value), Span::default())
    }

    fn value(statement: &Stmt) -> &Expr {
        match &statement.kind {
            StmtKind::Expr(value) => value,
            _ => unreachable!("the test statement is an expression statement"),
        }
    }

    /// Every record the check can read, pending ones included.
    fn records(emitter: &Emitter) -> HashMap<SourceSpan, bool> {
        let statements = emitter
            .nodes
            .statements
            .iter()
            .map(|node| (&node.at, &node.facts));
        let expressions = emitter
            .nodes
            .expressions
            .iter()
            .map(|node| (&node.at, &node.facts));
        statements
            .chain(expressions)
            .filter_map(|(at, facts)| Some((at, facts.as_deref()?)))
            .chain(emitter.pending.iter())
            .map(|(at, facts)| (at.clone(), facts.truthiness_condition))
            .collect()
    }

    #[test]
    fn a_probe_rolls_back_writes_allocations_and_moved_records() {
        let (entered, synthesized) = (statement(), statement());
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        emitter
            .record(value(&entered).source_span())
            .truthiness_condition = true;
        emitter
            .record(synthesized.source_span())
            .truthiness_condition = true;
        let mut before = Emitter::default();
        before.enter_statement(&entered);
        before
            .record(value(&entered).source_span())
            .truthiness_condition = true;
        before
            .record(synthesized.source_span())
            .truthiness_condition = true;

        let probe = emitter.open_probe();
        emitter
            .record(value(&entered).source_span())
            .truthiness_condition = false;
        emitter.enter_statement(&synthesized);
        emitter
            .record(value(&synthesized).source_span())
            .truthiness_condition = true;
        assert!(emitter.nodes.index.contains_key(&synthesized.source_span()));
        emitter.roll_back(probe);

        assert!(!emitter.nodes.index.contains_key(&synthesized.source_span()));
        assert!(
            !emitter
                .nodes
                .index
                .contains_key(&value(&synthesized).source_span())
        );
        assert_eq!(records(&emitter), records(&before));
    }

    #[test]
    fn nested_probes_roll_back_in_order() {
        let entered = statement();
        let at = value(&entered).source_span();
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        let outer = emitter.open_probe();
        emitter.record(at.clone()).truthiness_condition = true;
        let inner = emitter.open_probe();
        emitter.record(at.clone()).truthiness_condition = false;
        emitter.remove(&at);
        emitter.roll_back(inner);
        assert_eq!(
            emitter.get(&at).map(|facts| facts.truthiness_condition),
            Some(true)
        );
        emitter.roll_back(outer);
        assert!(emitter.get(&at).is_none());
    }

    #[test]
    fn a_kept_probe_keeps_its_writes_until_the_one_around_it_rolls_back() {
        let entered = statement();
        let at = value(&entered).source_span();
        let written = |emitter: &Emitter| {
            emitter
                .get(&at)
                .is_some_and(|facts| facts.truthiness_condition)
        };
        let mut emitter = Emitter::default();
        let _ = emitter.open_probe();
        emitter.enter_statement(&entered);
        emitter.record(at.clone()).truthiness_condition = true;
        emitter.keep_probed();
        assert!(written(&emitter));

        let outer = emitter.open_probe();
        let _ = emitter.open_probe();
        emitter.record(at.clone()).truthiness_condition = false;
        emitter.keep_probed();
        assert!(!written(&emitter));
        emitter.roll_back(outer);
        assert!(written(&emitter));
    }

    #[test]
    fn an_entered_expression_takes_its_pending_record() {
        let construction = truth();
        let mut emitter = Emitter::default();
        emitter
            .record(construction.source_span())
            .truthiness_condition = true;
        let slot = emitter.enter_expression(&construction);
        assert!(matches!(
            emitter.nodes.index.get(&construction.source_span()),
            Some(EmittedSlot::Expression(id)) if Some(*id) == slot
        ));
        let nodes = emitter.into_nodes();
        assert!(
            nodes
                .expression(&construction.source_span())
                .and_then(|node| node.facts.as_deref())
                .is_some_and(|facts| facts.truthiness_condition)
        );
        assert!(matches!(
            nodes.expressions[0].op,
            Some(CheckedOp::Bool(true))
        ));
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "a record was left on syntax no node holds")]
    fn a_record_no_node_holds_fails_the_handoff() {
        let (entered, evaluated) = (statement(), truth());
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        emitter.record(evaluated.source_span()).truthiness_condition = true;
        emitter.into_nodes();
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "a fact was set on a sealed node")]
    fn a_sealed_node_takes_no_fact() {
        let entered = statement();
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        let sealed = emitter.nodes.index[&value(&entered).source_span()];
        emitter.close([sealed]);
        emitter
            .record(value(&entered).source_span())
            .truthiness_condition = true;
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "a fact was set on a sealed node")]
    fn a_sealed_node_takes_no_fact_a_probe_keeps() {
        let entered = statement();
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        let sealed = emitter.nodes.index[&value(&entered).source_span()];
        emitter.close([sealed]);
        emitter.open_probe();
        emitter
            .record(value(&entered).source_span())
            .truthiness_condition = true;
        emitter.keep_probed();
    }

    #[test]
    fn a_probe_that_rolls_back_may_write_a_sealed_node() {
        let entered = statement();
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        let sealed = emitter.nodes.index[&value(&entered).source_span()];
        emitter.close([sealed]);
        let probe = emitter.open_probe();
        emitter
            .record(value(&entered).source_span())
            .truthiness_condition = true;
        emitter.roll_back(probe);
        assert!(records(&emitter).is_empty());
    }

    /// An emitter holding `entered`, whose check has ended.
    fn ended(entered: &Stmt) -> Emitter {
        let mut emitter = Emitter::default();
        let start = emitter.allocated();
        emitter.enter_statement(entered);
        emitter
            .record(value(entered).source_span())
            .comptime_conditional = true;
        emitter.end_statement(entered, start);
        emitter
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "truthiness_condition changed after its statement's check ended")]
    fn an_ended_statement_takes_no_new_fact() {
        let entered = statement();
        let mut emitter = ended(&entered);
        emitter
            .record(value(&entered).source_span())
            .truthiness_condition = true;
        emitter.close([]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "truthiness_condition changed after its statement's check ended")]
    fn an_ended_statement_takes_no_new_fact_a_probe_keeps() {
        let entered = statement();
        let mut emitter = ended(&entered);
        emitter.open_probe();
        emitter
            .record(value(&entered).source_span())
            .truthiness_condition = true;
        emitter.keep_probed();
        emitter.close([]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "comptime_conditional changed after its statement's check ended")]
    fn an_ended_statement_loses_no_fact() {
        let entered = statement();
        let mut emitter = ended(&entered);
        emitter.remove(&value(&entered).source_span());
        emitter.close([]);
    }

    #[test]
    fn a_later_statement_may_record_what_an_ended_one_holds() {
        let entered = statement();
        let at = value(&entered).source_span();
        let mut emitter = ended(&entered);
        emitter.remove(&at);
        emitter.record(at.clone()).comptime_conditional = true;
        let probe = emitter.open_probe();
        emitter.record(at.clone()).truthiness_condition = true;
        emitter.roll_back(probe);
        emitter.close([]);
        assert!(
            emitter
                .get(&at)
                .is_some_and(|facts| facts.comptime_conditional && !facts.truthiness_condition)
        );
    }

    /// An emitter holding `entered`, whose value's check has ended.
    fn checked(entered: &Stmt) -> Emitter {
        let mut emitter = Emitter::default();
        emitter.enter_statement(entered);
        let at = value(entered).source_span();
        emitter.open_check(at.clone());
        emitter.record(at).comptime_conditional = true;
        emitter.close_check(true);
        emitter
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "failing_assertion changed after its expression's check ended")]
    fn an_ended_expression_takes_no_new_fact() {
        let entered = statement();
        let mut emitter = checked(&entered);
        emitter
            .record(value(&entered).source_span())
            .failing_assertion = true;
        emitter.close([]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "comptime_conditional changed after its expression's check ended")]
    fn an_ended_expression_loses_no_fact_a_probe_keeps() {
        let entered = statement();
        let mut emitter = checked(&entered);
        emitter.open_probe();
        emitter.remove(&value(&entered).source_span());
        emitter.keep_probed();
        emitter.close([]);
    }

    #[test]
    fn an_ended_expression_takes_what_it_holds_and_what_its_consumer_writes() {
        let entered = statement();
        let at = value(&entered).source_span();
        let mut emitter = checked(&entered);
        emitter.remove(&at);
        let record = emitter.record(at.clone());
        record.comptime_conditional = true;
        record.truthiness_condition = true;
        let probe = emitter.open_probe();
        emitter.record(at).failing_assertion = true;
        emitter.roll_back(probe);
        emitter.close([]);
    }

    #[test]
    fn an_expression_is_open_until_its_outermost_check_succeeds() {
        let entered = statement();
        let at = value(&entered).source_span();
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        emitter.open_check(at.clone());
        emitter.close_check(false);
        emitter.record(at.clone()).comptime_conditional = true;
        emitter.open_check(at.clone());
        emitter.open_check(at.clone());
        emitter.close_check(true);
        emitter.record(at).failing_assertion = true;
        emitter.close_check(true);
        emitter.close([]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "failing_assertion changed after its expression's check ended")]
    fn an_operand_with_no_check_ends_with_its_expression() {
        let operand = truth();
        let negated = Expr::new(
            ExprKind::Prefix(PrefixOp::Not, Box::new(operand.clone())),
            Span::default(),
        );
        let mut emitter = checked(&expression_statement(negated));
        emitter.record(operand.source_span()).failing_assertion = true;
        emitter.close([]);
    }

    #[test]
    fn a_construction_spelled_again_is_checked_again() {
        let entered = statement();
        let at = value(&entered).source_span();
        let mut emitter = checked(&entered);
        emitter.reopen(&at);
        emitter.record(at).failing_assertion = true;
        emitter.close([]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "the use of a value changed after its statement's check ended")]
    fn an_ended_statement_keeps_its_values_uses() {
        let entered = statement();
        let mut emitter = ended(&entered);
        emitter.load(value(&entered).source_span());
        emitter.close([]);
    }

    #[test]
    fn a_probe_rolls_back_a_values_use() {
        let entered = statement();
        let at = value(&entered).source_span();
        let mut emitter = ended(&entered);
        let probe = emitter.open_probe();
        emitter.load(at.clone());
        assert!(emitter.nodes().value_use(&at).loaded);
        emitter.roll_back(probe);
        emitter.close([]);
        assert!(!emitter.nodes().value_use(&at).loaded);
    }

    #[test]
    fn a_removed_record_takes_its_values_use() {
        let entered = statement();
        let at = value(&entered).source_span();
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        emitter.load(at.clone());
        let probe = emitter.open_probe();
        emitter.remove(&at);
        assert!(!emitter.nodes().value_use(&at).loaded);
        emitter.roll_back(probe);
        assert!(emitter.nodes().value_use(&at).loaded);
    }

    #[test]
    fn a_use_is_created_by_a_write_alone() {
        let entered = statement();
        let at = value(&entered).source_span();
        let mut emitter = ended(&entered);
        assert!(emitter.use_mut(&at).is_none());
        emitter.forget_use(&at);
        emitter.close([]);
        assert!(emitter.nodes().uses.is_empty());
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "a use was left on syntax no node holds")]
    fn a_use_no_node_holds_fails_the_handoff() {
        let (entered, evaluated) = (statement(), truth());
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        emitter.load(evaluated.source_span());
        emitter.into_nodes();
    }

    #[test]
    fn an_entered_call_holds_one_parameter_per_bracket_argument() {
        let (parameter, argument) = (
            Expr::new(ExprKind::Identifier("T".to_string()), Span::default()),
            truth(),
        );
        let call = Expr::new(
            ExprKind::Call {
                name: "x".to_string(),
                param_args: vec![ParamArg::Value(parameter.clone())],
                args: vec![argument.clone()],
                kwargs: Vec::new(),
            },
            Span::default(),
        );
        let mut emitter = Emitter::default();
        emitter.enter_statement(&expression_statement(call.clone()));
        let nodes = emitter.into_nodes();
        let node = nodes
            .expression(&call.source_span())
            .expect("the call was emitted");
        let slot = |expression: &Expr| match nodes.index.get(&expression.source_span()) {
            Some(EmittedSlot::Expression(id)) => *id,
            _ => unreachable!("every operand was emitted"),
        };
        let Some(CheckedOp::Call {
            param_args, args, ..
        }) = &node.op
        else {
            unreachable!("a call's op is a call")
        };
        assert_eq!(param_args.len(), 1);
        assert!(param_args[0].declaration.is_none());
        assert!(matches!(
            param_args[0].arguments.as_slice(),
            [CheckedParamArg::Value(id)] if *id == slot(&parameter)
        ));
        assert_eq!(args, &vec![slot(&argument)]);
        assert_eq!(node.applications, vec![vec![slot(&parameter)]]);
    }

    /// Record at `sugar` that it spells the construction at `slot`.
    fn spell(emitter: &mut Emitter, sugar: &Expr, slot: CheckedNodeId) {
        emitter.record(sugar.source_span()).spelled_construction = Some(slot);
    }

    #[test]
    fn a_rolled_back_construction_leaves_no_syntax_for_its_sugar() {
        let (entered, sugar, construction) = (statement(), truth(), truth());
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        let probe = emitter.open_probe();
        let slot = emitter
            .enter_construction(construction.clone())
            .expect("a construction is an expression");
        spell(&mut emitter, &sugar, slot);
        assert_eq!(
            emitter.construction(&sugar.source_span()),
            Some(&construction)
        );
        emitter.roll_back(probe);
        assert!(emitter.construction(&sugar.source_span()).is_none());
        assert!(emitter.constructions.is_empty());
    }

    fn for_statement(target: DestructureTarget) -> Stmt {
        Stmt::new(
            StmtKind::For {
                target,
                iter: Expr::new(ExprKind::Identifier("xs".to_string()), Span::default()),
                body: vec![statement()],
                orelse: None,
            },
            Span::default(),
        )
    }

    fn tuple_target() -> DestructureTarget {
        let leaf = |name: &str| {
            DestructureTarget::new(
                DestructureTargetKind::Declare {
                    name: name.to_string(),
                    mode: BindingMode::Immutable,
                },
                Span::default(),
            )
        };
        DestructureTarget::new(
            DestructureTargetKind::Tuple(vec![leaf("a"), leaf("b")]),
            Span::default(),
        )
    }

    #[test]
    fn an_entered_for_statement_holds_its_loop_targets_occurrence() {
        let target = tuple_target();
        let looped = for_statement(target.clone());
        let mut emitter = Emitter::default();
        emitter.enter_statement(&looped);
        let nodes = emitter.into_nodes();
        let node = nodes
            .statement(&looped.source_span())
            .expect("the loop was emitted");
        assert_eq!(node.loop_target, Some(target.source_span()));
    }

    #[test]
    fn an_evaluation_erases_only_the_unheld_records_it_created() {
        let (entered, existing, evaluated) = (statement(), truth(), truth());
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        emitter.record(existing.source_span()).truthiness_condition = true;
        let evaluation = emitter.open_evaluation();
        emitter
            .record(value(&entered).source_span())
            .truthiness_condition = true;
        emitter.record(existing.source_span()).truthiness_condition = false;
        emitter.record(evaluated.source_span()).truthiness_condition = true;
        emitter.close_evaluation(evaluation);
        assert!(emitter.get(&evaluated.source_span()).is_none());
        assert_eq!(
            emitter
                .get(&existing.source_span())
                .map(|facts| facts.truthiness_condition),
            Some(false)
        );
        assert_eq!(
            emitter
                .get(&value(&entered).source_span())
                .map(|facts| facts.truthiness_condition),
            Some(true)
        );
    }

    #[test]
    fn an_evaluation_erases_only_the_unheld_uses_it_created() {
        let (entered, existing, evaluated) = (statement(), truth(), truth());
        let mut emitter = Emitter::default();
        emitter.enter_statement(&entered);
        emitter.load(existing.source_span());
        let evaluation = emitter.open_evaluation();
        emitter.load(value(&entered).source_span());
        emitter.use_value(existing.source_span()).copied = true;
        emitter.load(evaluated.source_span());
        emitter.close_evaluation(evaluation);
        assert!(
            emitter
                .nodes()
                .value_use(&value(&entered).source_span())
                .loaded
        );
        assert!(emitter.nodes().value_use(&existing.source_span()).copied);
        assert!(!emitter.nodes().value_use(&evaluated.source_span()).loaded);
        emitter.discard_unheld(&existing);
        assert_eq!(emitter.nodes().uses.len(), 1);
    }

    #[test]
    fn a_probe_around_an_evaluation_rolls_its_erasure_back() {
        let (existing, evaluated) = (truth(), truth());
        let mut emitter = Emitter::default();
        emitter.record(existing.source_span()).truthiness_condition = true;
        let before = records(&emitter);
        let probe = emitter.open_probe();
        let evaluation = emitter.open_evaluation();
        emitter.record(evaluated.source_span()).truthiness_condition = true;
        emitter.close_evaluation(evaluation);
        emitter.discard_unheld(&existing);
        assert!(records(&emitter).is_empty());
        emitter.roll_back(probe);
        assert_eq!(records(&emitter), before);
    }

    #[test]
    fn a_probe_drops_the_nodes_and_ops_it_allocated() {
        let construction = truth();
        let mut emitter = Emitter::default();
        let probe = emitter.open_probe();
        emitter.enter_expression(&construction);
        assert!(
            emitter
                .nodes
                .index
                .contains_key(&construction.source_span())
        );
        emitter.roll_back(probe);
        assert!(
            !emitter
                .nodes
                .index
                .contains_key(&construction.source_span())
        );
        assert!(emitter.into_nodes().expressions.is_empty());
    }
}
