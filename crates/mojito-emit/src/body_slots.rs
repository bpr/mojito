//! The slots of a body's declarations, numbered before its first op.
//!
//! The emitter builds every statement from its checked node, as upstream's
//! `StmtParser` does. A [`BodySlots`] holds the slot of every declaration of the
//! body, numbered in one walk of its statements ([`StmtSlots::slots`],
//! [`StmtSlots::patterns`], [`ComprehensionSlots`]). Each declaration's slot is
//! recorded by its checked binding in [`BodySlots::bindings`], by which the
//! emitter resolves a name.

use mojito_checked::checked::{
    CheckedCommand, CheckedComprehensionBinding, CheckedComprehensionClause, CheckedCondition,
    CheckedMatchCase, CheckedNodeId, CheckedOp, CheckedPathRead, CheckedStmt, CheckedStmtId,
    CheckedStmtOp, CheckedTables, Discard, EmittedArm, MatchEmission,
};
use mojito_common::owner::OwnerId;
use mojito_common::slot::{SHADOW_SLOT_TAG, VarId};
use pliron::context::Context;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The slots of a `for` loop, in the order they are numbered: the iterable's,
/// its iterator's, the loop target's, and the one `__next__`'s result is
/// stored in.
pub type LoopSlots = [VarId; 4];

/// The slots of one checked statement, which the emitter builds from its node.
#[derive(Debug, Clone)]
pub struct StmtSlots {
    pub node: CheckedStmtId,
    /// The slots the statement declares or writes, under their runtime
    /// names: a declaration's or an assignment's one, a `_` discard's fresh
    /// one when it binds its value, those of the leaves a destructuring's
    /// target declares, in source order, a `for` loop's ([`LoopSlots`]), or
    /// those of a `try`'s named handlers, in source order.
    pub slots: Vec<VarId>,
    /// The declarations the patterns of a `match`, or of the `case` conditions
    /// of an `if`, a `while`, or a `guard`, make, in the order the emitter builds
    /// them: a path read, an enum's discriminant, and a binding. One built several
    /// times is here as often, with a slot of its own each time.
    pub patterns: Vec<Self>,
}

/// The slots of a comprehension, whose clauses the emitter builds from its
/// checked node: the collection's, and those of each `for` clause's loop, in
/// clause order.
#[derive(Debug, Clone, Default)]
pub struct ComprehensionSlots {
    pub collection: VarId,
    pub loops: Vec<LoopSlots>,
}

/// The name prefix of a `_ = value` discard's fresh slot.
///
/// The discard binds its value to the slot, which takes the value's storage,
/// so a `^` transfer hands its source's slot over without the move
/// initializer.
pub const DISCARD_SLOT: &str = "$discard_s";

/// The slots of one function body or statement list.
#[derive(Debug)]
pub struct BodySlots {
    /// The variable interner table: `vars[id as usize]` is the name that `id`
    /// was assigned. The emitter's own table begins as a copy of it.
    pub vars: Vec<String>,
    /// The number of leading `vars` that are the function's **parameters**, in
    /// declaration order (so `vars[0..n_params]` are the params). The call ABI: a
    /// caller binds its argument values to these var slots. `0` for the top-level
    /// block and for bodies built without a parameter list.
    pub n_params: usize,
    /// The program's typed semantic nodes and declarations, shared (not
    /// copied) with every other body's. Kept by stable node id: a body is the
    /// ids of its statements, and no node is found by its location.
    pub checked: Arc<CheckedTables>,
    /// The slot of each checked binding the body declares, a comprehension clause's included.
    pub bindings: HashMap<OwnerId, VarId>,
    /// The slots of each comprehension the body evaluates, by its node.
    pub comprehensions: HashMap<CheckedNodeId, ComprehensionSlots>,
    /// The slots of each live statement of the suites the emitter walks:
    /// the body, and those nested in a statement it builds from its node.
    pub statements: HashMap<CheckedStmtId, StmtSlots>,
    /// The live statements of the body, in order.
    pub body: Vec<CheckedStmtId>,
}

impl BodySlots {
    /// The slots of the body `body` of a function whose `params`, in declaration
    /// order, take the leading ones: the call ABI, by which a caller binds its
    /// arguments to slots `0..params.len()`. `checked` holds the body's nodes, and
    /// `ctx` the types they were checked in.
    pub fn of(
        ctx: &Context,
        checked: &Arc<CheckedTables>,
        params: &[String],
        body: &[CheckedStmtId],
    ) -> Self {
        Self::capturing(ctx, checked, params, HashSet::new(), body)
    }

    /// [`Self::of`] for a nested `def` whose immutable captures, among `params`,
    /// an assignment of the body shadows rather than writes.
    pub fn capturing(
        ctx: &Context,
        checked: &Arc<CheckedTables>,
        params: &[String],
        shadow_captures: HashSet<String>,
        body: &[CheckedStmtId],
    ) -> Self {
        let body = checked.live_statements(ctx, body);
        let explicit = explicit_local_names(ctx, checked, body);
        let mut implicit = HashSet::new();
        collect_function_implicit_names(ctx, checked, body, &explicit, &mut implicit);
        let mut implicit: Vec<_> = implicit.into_iter().collect();
        implicit.sort();
        let mut vars = params.to_vec();
        for name in implicit {
            if !vars.contains(&name) {
                vars.push(name);
            }
        }
        let mut numbering = Numbering {
            ctx,
            vars,
            captures: shadow_captures,
            checked: Arc::clone(checked),
            bindings: HashMap::new(),
            comprehensions: HashMap::new(),
            statements: HashMap::new(),
        };
        numbering.suite(body);
        Self {
            vars: numbering.vars,
            n_params: params.len(),
            bindings: numbering.bindings,
            comprehensions: numbering.comprehensions,
            statements: numbering.statements,
            body: body.to_vec(),
            checked: numbering.checked,
        }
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
    pub fn held(&self) -> impl Iterator<Item = &StmtSlots> {
        self.statements
            .values()
            .flat_map(|held| std::iter::once(held).chain(&held.patterns))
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

/// The walk of a body that numbers the slots of each statement in order.
struct Numbering<'c> {
    /// The context the checked types are held in.
    ctx: &'c Context,
    /// Interner: a variable name's first appearance assigns its `VarId`.
    vars: Vec<String>,
    captures: HashSet<String>,
    /// The program's checked tables, shared with every other body's.
    checked: Arc<CheckedTables>,
    /// The slot of each checked binding declared so far.
    bindings: HashMap<OwnerId, VarId>,
    /// The slots of the comprehensions numbered so far.
    comprehensions: HashMap<CheckedNodeId, ComprehensionSlots>,
    /// The slots of each statement numbered so far.
    statements: HashMap<CheckedStmtId, StmtSlots>,
}

impl Numbering<'_> {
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

    /// [`Numbering::declare_var`] for a declaration of checked `binding`, whose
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
    fn comprehension_slots(&mut self, id: CheckedNodeId) {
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
                self.comprehension_slots(operand);
            }
            return;
        };
        let mut slots = ComprehensionSlots {
            collection: self.var(&format!("$comprehension{}", self.vars.len())),
            loops: Vec::new(),
        };
        self.clauses(&mut slots, clauses, &node.comprehension_bindings);
        for operand in key.iter().chain([value]) {
            self.comprehension_slots(*operand);
        }
        self.comprehensions.insert(id, slots);
    }

    /// Number the slots of `clauses` in source order, each `for` clause's loop
    /// into `slots`. `bindings` holds the binder of each `for` clause.
    fn clauses(
        &mut self,
        slots: &mut ComprehensionSlots,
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
                    self.comprehension_slots(*iter);
                    slots.loops.push(self.loop_slots(var, Some(binding.owner)));
                    self.suite(target);
                }
                CheckedComprehensionClause::If(condition) => self.comprehension_slots(*condition),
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
    /// those of its expressions' comprehensions.
    fn statement_slots(&mut self, statement: &CheckedStmt) -> Vec<VarId> {
        for root in checked_statement_roots(&statement.op) {
            self.comprehension_slots(root);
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

    /// The live statements of `body`, each held in [`BodySlots::statements`]: the
    /// emitter walks `body` itself.
    fn suite(&mut self, body: &[CheckedStmtId]) {
        let checked = Arc::clone(&self.checked);
        for id in checked.live_statements(self.ctx, body) {
            self.hold(*id);
        }
    }

    /// Hold statement `id` in [`BodySlots::statements`].
    fn hold(&mut self, id: CheckedStmtId) {
        let held = self.statement(id);
        let earlier = self.statements.insert(id, held);
        debug_assert!(earlier.is_none(), "a suite's statement is held once");
    }

    /// The slots of statement `id`, its nested ones numbered: its own,
    /// numbered in the order the emitter reaches them.
    fn statement(&mut self, id: CheckedStmtId) -> StmtSlots {
        let checked = Arc::clone(&self.checked);
        let statement = checked
            .statement(id)
            .expect("a checked body names a statement node of its tables");
        let mut held = StmtSlots {
            node: id,
            slots: Vec::new(),
            patterns: Vec::new(),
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
                self.comprehension_slots(*iter);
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
            CheckedStmtOp::ComptimeIf {
                branches,
                values,
                orelse,
            } => {
                // An arm no instance takes declares nothing.
                let (taken, orelse_taken) = CheckedTables::comptime_arms_taken(self.ctx, values);
                for ((_, body), _) in branches.iter().zip(taken).filter(|(_, taken)| *taken) {
                    self.suite(body);
                }
                if orelse_taken {
                    self.suite(orelse.as_deref().unwrap_or_default());
                }
            }
            CheckedStmtOp::ComptimeFor { iter, body, .. } => {
                self.comprehension_slots(*iter);
                self.suite(body);
            }
            CheckedStmtOp::ComptimeMatch { anchor, cases } => {
                if let Some(anchor) = anchor {
                    self.hold(*anchor);
                }
                let (tested, orelse) = CheckedMatchCase::comptime_arms(cases);
                for case in tested.into_iter().chain(orelse) {
                    for suite in case.suites() {
                        self.suite(suite);
                    }
                }
            }
            CheckedStmtOp::Scope(body) => self.suite(body),
            _ => held.slots = self.statement_slots(statement),
        }
        held
    }

    /// Number the slots of the value condition `cond` tests: a boolean's, or those of
    /// the anchor of a `case` condition.
    fn condition_subject(&mut self, cond: &CheckedCondition) {
        match cond {
            CheckedCondition::Expr(test) => self.comprehension_slots(*test),
            CheckedCondition::Case { subject, .. } => {
                if let Some(anchor) = subject.anchor() {
                    self.hold(*anchor);
                }
            }
        }
    }

    /// Number the slots of the commands of condition `cond`, when it is a `case`
    /// one, into `patterns`.
    fn condition_slots(&mut self, cond: &CheckedCondition, patterns: &mut Vec<StmtSlots>) {
        if let CheckedCondition::Case {
            commands, reads, ..
        } = cond
        {
            let commands: Vec<_> = commands.iter().collect();
            self.command_slots(reads, &commands, &mut PathSlots::new(), patterns);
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
        patterns: &mut Vec<StmtSlots>,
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
                        self.comprehension_slots(guard);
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
                            self.comprehension_slots(test);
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
        patterns: &mut Vec<StmtSlots>,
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
                self.comprehension_slots(test);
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
        patterns: &mut Vec<StmtSlots>,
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

/// The expressions a straight-line statement evaluates in this frame, in
/// source order. A nested body's are numbered with it.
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
        // A structured statement's are numbered where its parts are, and a
        // declaration's body has slots of its own.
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
