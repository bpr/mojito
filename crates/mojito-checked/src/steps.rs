//! A body taken a statement at a time, as upstream's parser takes it.
//!
//! A compound statement is a list of parts ([`CheckedStmtOp::parts`]), each an
//! expression it evaluates itself or a statement of one of its suites, in the
//! order their nodes are built. The seal ([`crate::emitted::Sealing`]), the
//! lift of closures ([`crate::closure_uses::ClosureLift`]), and the
//! declarations a body makes each take one part at once, and the statement's
//! own node closes them.
//!
//! What a statement of a suite declares depends on where the suite is reached
//! ([`Reach`]), which [`Suites`] tells of each as its statements are taken.
//!
//! The check takes a statement's parts as it checks them: those that govern a
//! suite ([`CheckedStmtOp::header`]), and then the suite's statements, suite
//! after suite ([`CheckedStmtOp::suites`]).

use crate::checked::{
    CheckedCondition, CheckedMatchCase, CheckedNodeId, CheckedStmtId, CheckedStmtOp, CheckedTables,
    EmittedArm, MatchEmission, NodeMap,
};
use crate::emitted::EmittedNodes;
use pliron::context::Context;
use std::collections::HashMap;

/// A suite of a compound statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Suite {
    /// The body of a loop, a `try`, a scope, or a nested `def`.
    Body,
    /// The body of the branch at this index of an `if` or a `comptime if`.
    Arm(usize),
    /// An `else`, a `guard`'s included.
    Else,
    /// The body of the `except` at this index.
    Handler(usize),
    Finally,
    /// The body of the case at this index.
    Case(usize),
}

/// One part of a compound statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StmtPart {
    /// An expression the statement evaluates itself.
    Expression(CheckedNodeId),
    /// A statement of suite `suite`, or one the pattern before it runs; `None`
    /// for the anchor of the value a `match` tests.
    Statement {
        id: CheckedStmtId,
        suite: Option<Suite>,
    },
}

impl StmtPart {
    /// Whether the check has emitted the part: a pattern's command is planned
    /// before its node is ([`CheckedNodeId::MISSING`]).
    pub const fn is_emitted(self) -> bool {
        match self {
            Self::Expression(id) => id.0 != CheckedNodeId::MISSING.0,
            Self::Statement { id, .. } => id.0 != EmittedNodes::MISSING.0,
        }
    }
}

impl CheckedStmtOp {
    /// Whether the statement holds suites of its own, which its parts are
    /// taken through. A struct or a trait is taken whole.
    pub fn is_compound(&self) -> bool {
        !matches!(self, Self::Struct(_) | Self::Trait(_)) && !self.bodies().is_empty()
    }

    /// The parts of a compound statement, in the order its nodes are built
    /// ([`Self::map_operands`]).
    pub fn parts(&self) -> Vec<StmtPart> {
        let suites = self.body_suites().into_iter().zip(self.bodies());
        let mut parts = Parts {
            suites: suites.flat_map(|(suite, body)| std::iter::repeat_n(suite, body.len())),
            found: Vec::new(),
        };
        let _ = self.map_operands(&mut parts);
        parts.found
    }

    /// The parts a compound statement takes before it enters `suite`, those
    /// that govern it, or before it enters any (`None`): a `comptime if` and a
    /// `comptime match` read every condition as they open, a `comptime for` its
    /// iterable, and a `def` its defaults and `where` clauses. A case of a `match` may test what a cluster read for it by
    /// another case's command, so its parts are every command the check has
    /// emitted so far.
    pub fn header(&self, suite: Option<Suite>) -> Vec<StmtPart> {
        match (self, suite) {
            (Self::If { branches, .. }, Some(Suite::Arm(arm))) => {
                condition_parts(&branches[arm].0, suite)
            }
            (Self::While { cond, .. }, Some(Suite::Body))
            | (Self::Guard { cond, .. }, Some(Suite::Else)) => condition_parts(cond, suite),
            (Self::For { iter, .. }, Some(Suite::Body))
            | (Self::ComptimeFor { iter, .. }, None) => {
                vec![StmtPart::Expression(*iter)]
            }
            (Self::ComptimeIf { branches, .. }, None) => (branches.iter())
                .flat_map(|(condition, _)| condition_parts(condition, None))
                .collect(),
            (Self::Def(def), None) => (def.params.iter().filter_map(|param| param.default))
                .chain(def.where_clauses.iter().copied())
                .map(StmtPart::Expression)
                .collect(),
            (Self::Match { anchor, .. }, None) => anchor_part(*anchor).collect(),
            (Self::ComptimeMatch { anchor, cases }, None) => anchor_part(*anchor)
                .chain((cases.iter()).filter_map(|case| case.condition.map(StmtPart::Expression)))
                .collect(),
            (Self::Match { cases, .. }, Some(Suite::Case(entered))) => (cases.iter().enumerate())
                .flat_map(|(case, held)| command_parts(held, Suite::Case(case)))
                .chain(cases[entered].guard.map(StmtPart::Expression))
                .collect(),
            (Self::ComptimeMatch { cases, .. }, Some(Suite::Case(entered))) => {
                command_parts(&cases[entered], Suite::Case(entered))
            }
            _ => Vec::new(),
        }
    }

    /// The suites of a compound statement, in the order they are entered:
    /// source order, but for a `match`'s cases ([`MatchEmission::cases`]) and a
    /// `comptime match`'s, whose concluding case is its `else`.
    pub fn suites(&self) -> Vec<(Suite, &[CheckedStmtId])> {
        match self {
            Self::If { branches, orelse }
            | Self::ComptimeIf {
                branches, orelse, ..
            } => (branches.iter().enumerate())
                .map(|(index, (_, body))| (Suite::Arm(index), body.as_slice()))
                .chain(orelse.as_deref().map(otherwise))
                .collect(),
            Self::While { body, orelse, .. } | Self::For { body, orelse, .. } => {
                std::iter::once((Suite::Body, body.as_slice()))
                    .chain(orelse.as_deref().map(otherwise))
                    .collect()
            }
            Self::Guard { orelse, .. } => vec![(Suite::Else, orelse)],
            Self::Def(def) => vec![(Suite::Body, &def.body)],
            Self::ComptimeFor { body, .. } | Self::Scope(body) | Self::With { body, .. } => {
                vec![(Suite::Body, body)]
            }
            Self::Try {
                body,
                handlers,
                orelse,
                finalbody,
                ..
            } => std::iter::once((Suite::Body, body.as_slice()))
                .chain(
                    (handlers.iter().enumerate())
                        .map(|(index, handler)| (Suite::Handler(index), handler.body.as_slice())),
                )
                .chain(orelse.as_deref().map(otherwise))
                .chain(finalbody.as_deref().map(|body| (Suite::Finally, body)))
                .collect(),
            Self::Match {
                cases, emission, ..
            } => (emission.cases().into_iter())
                .map(|case| (Suite::Case(case), cases[case].body.as_slice()))
                .collect(),
            Self::ComptimeMatch { cases, .. } => {
                let (_, concluding) = CheckedMatchCase::comptime_arms(cases);
                ((0..cases.len()).filter(|case| concluding != Some(*case)))
                    .chain(concluding)
                    .map(|case| (Suite::Case(case), cases[case].body.as_slice()))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The suite each of a compound statement's [`Self::bodies`] is, or is run
    /// before ([`StmtPart::Statement`]).
    fn body_suites(&self) -> Vec<Option<Suite>> {
        let condition = |condition: &CheckedCondition, suite| {
            std::iter::repeat_n(Some(suite), condition.statements().len() + 1)
        };
        let orelse = |orelse: &Option<_>| orelse.is_some().then_some(Some(Suite::Else));
        match self {
            Self::If {
                branches,
                orelse: last,
            }
            | Self::ComptimeIf {
                branches,
                orelse: last,
                ..
            } => (branches.iter().enumerate())
                .flat_map(|(arm, (cond, _))| condition(cond, Suite::Arm(arm)))
                .chain(orelse(last))
                .collect(),
            Self::While {
                cond, orelse: last, ..
            } => condition(cond, Suite::Body).chain(orelse(last)).collect(),
            Self::Guard { cond, .. } => condition(cond, Suite::Else).collect(),
            Self::Match { anchor, cases, .. } | Self::ComptimeMatch { anchor, cases } => {
                (anchor.iter().map(|_| None))
                    .chain((cases.iter().enumerate()).flat_map(|(index, case)| {
                        std::iter::repeat_n(Some(Suite::Case(index)), case.statements().len() + 1)
                    }))
                    .collect()
            }
            _ => (self.suites().into_iter())
                .map(|(suite, _)| Some(suite))
                .collect(),
        }
    }
}

impl MatchEmission {
    /// The cases in the order they are emitted, as the lists and the clusters
    /// in them arrange them.
    pub fn cases(&self) -> Vec<usize> {
        fn list(emission: &MatchEmission, cases: &mut Vec<usize>) {
            for arm in &emission.arms {
                match arm {
                    EmittedArm::Case(entry) => cases.push(entry.case),
                    EmittedArm::Cluster(cluster) => (cluster.groups.iter())
                        .map(|group| &group.residuals)
                        .chain(&cluster.complement)
                        .for_each(|residuals| list(residuals, cases)),
                }
            }
        }
        let mut cases = Vec::new();
        list(self, &mut cases);
        cases
    }
}

/// How a statement is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reach {
    /// No statement before it ends its block
    /// ([`CheckedTables::live_statements`]). A dead statement declares nothing.
    pub live: bool,
    /// Every suite around it is one lowering builds
    /// ([`CheckedStmtOp::lowered_bodies`]). One it does not build lifts no
    /// compile-time expression, and its closures are declared all the same.
    pub lowered: bool,
}

impl Reach {
    /// How a body's first statement is reached.
    pub const BODY: Self = Self {
        live: true,
        lowered: true,
    };

    /// Whether the statement is one lowering builds.
    pub const fn is_built(self) -> bool {
        self.live && self.lowered
    }

    /// How the statement after `id`, which is reached so and whose node is
    /// closed, is reached: one that ends its block leaves the rest dead.
    #[must_use]
    pub fn past(self, ctx: &Context, tables: &CheckedTables, id: CheckedStmtId) -> Self {
        Self {
            live: self.live && !tables.ends_block(ctx, id),
            ..self
        }
    }
}

/// How the next statement of each suite of a compound statement is reached.
#[derive(Debug, Clone)]
pub struct Suites {
    /// How the statement itself is.
    at: Reach,
    suites: HashMap<Suite, Reach>,
}

impl Suites {
    /// Those of the compound statement `op`, reached as `at`. A nested `def` is
    /// a function of its own, lowered whatever the suites around it.
    pub fn of(ctx: &Context, op: &CheckedStmtOp, at: Reach) -> Self {
        let lowered = op.body_suites().into_iter().zip(op.lowered_suites(ctx));
        let suites = lowered.filter_map(|(suite, lowered)| {
            let lowered = matches!(op, CheckedStmtOp::Def(_)) || (at.lowered && lowered);
            Some((suite?, Reach { lowered, ..at }))
        });
        Self {
            at,
            suites: suites.collect(),
        }
    }

    /// How the next statement of `suite`, or a part no suite holds, is reached.
    pub fn reach(&self, suite: Option<Suite>) -> Reach {
        (suite.and_then(|suite| self.suites.get(&suite))).map_or(self.at, |reach| *reach)
    }

    /// Take statement `id` of `suite`, whose node is closed ([`Reach::past`]).
    pub fn take(
        &mut self,
        ctx: &Context,
        tables: &CheckedTables,
        suite: Option<Suite>,
        id: CheckedStmtId,
    ) {
        if let Some(reach) = suite.and_then(|suite| self.suites.get_mut(&suite)) {
            *reach = reach.past(ctx, tables, id);
        }
    }
}

/// The parts of an op, as [`CheckedStmtOp::map_operands`] visits them.
struct Parts<S> {
    /// The suite of each statement to come.
    suites: S,
    found: Vec<StmtPart>,
}

impl<S: Iterator<Item = Option<Suite>>> NodeMap for Parts<S> {
    fn expression(&mut self, id: CheckedNodeId) -> CheckedNodeId {
        self.found.push(StmtPart::Expression(id));
        id
    }

    fn statement(&mut self, id: CheckedStmtId) -> CheckedStmtId {
        let suite = self.suites.next().flatten();
        self.found.push(StmtPart::Statement { id, suite });
        id
    }
}

/// The parts of `condition`, which governs `suite`.
fn condition_parts(condition: &CheckedCondition, suite: Option<Suite>) -> Vec<StmtPart> {
    let mut parts = Parts {
        suites: std::iter::repeat(suite),
        found: Vec::new(),
    };
    let _ = condition.map_operands(&mut parts);
    parts.found
}

/// The path reads and the commands of `case`, which run before `suite`.
fn command_parts(case: &CheckedMatchCase, suite: Suite) -> Vec<StmtPart> {
    let mut parts = Parts {
        suites: std::iter::repeat(Some(suite)),
        found: Vec::new(),
    };
    for read in &case.reads {
        let _ = read.map_operands(&mut parts);
    }
    for command in &case.commands {
        let _ = command.map_operands(&mut parts);
    }
    parts.found
}

/// The declaration anchoring the value a `match` tests.
fn anchor_part(anchor: Option<CheckedStmtId>) -> impl Iterator<Item = StmtPart> {
    (anchor.into_iter()).map(|id| StmtPart::Statement { id, suite: None })
}

/// The suite the `else` body `body` is.
const fn otherwise(body: &[CheckedStmtId]) -> (Suite, &[CheckedStmtId]) {
    (Suite::Else, body)
}
