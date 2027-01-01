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

use crate::checked::{CheckedNodeId, CheckedStmtId, CheckedStmtOp, CheckedTables, NodeMap};
use pliron::context::Context;

/// One part of a compound statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StmtPart {
    /// An expression the statement evaluates itself.
    Expression(CheckedNodeId),
    /// A statement of suite `suite`, by its place among
    /// [`CheckedStmtOp::bodies`].
    Statement { id: CheckedStmtId, suite: usize },
}

impl CheckedStmtOp {
    /// Whether the statement holds suites of its own, which its parts are
    /// taken through. A declaration is taken whole.
    pub fn is_compound(&self) -> bool {
        !matches!(self, Self::Def(_) | Self::Struct(_) | Self::Trait(_))
            && !self.bodies().is_empty()
    }

    /// The parts of a compound statement, in the order its nodes are built
    /// ([`Self::map_operands`]).
    pub fn parts(&self) -> Vec<StmtPart> {
        struct Parts<S> {
            /// The suite of each statement to come.
            suites: S,
            found: Vec<StmtPart>,
        }
        impl<S: Iterator<Item = usize>> NodeMap for Parts<S> {
            fn expression(&mut self, id: CheckedNodeId) -> CheckedNodeId {
                self.found.push(StmtPart::Expression(id));
                id
            }
            fn statement(&mut self, id: CheckedStmtId) -> CheckedStmtId {
                let suite = self.suites.next();
                self.found
                    .extend(suite.map(|suite| StmtPart::Statement { id, suite }));
                id
            }
        }
        let bodies = self.bodies();
        let mut parts = Parts {
            suites: (bodies.iter().enumerate())
                .flat_map(|(suite, body)| std::iter::repeat_n(suite, body.len())),
            found: Vec::new(),
        };
        let _ = self.map_operands(&mut parts);
        parts.found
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
}

/// How the next statement of each suite of a compound statement, or of a body,
/// is reached.
#[derive(Debug, Clone)]
pub struct Suites(Vec<Reach>);

impl Suites {
    /// The one suite of a body.
    pub fn body() -> Self {
        Self(vec![Reach::BODY])
    }

    /// Those of the compound statement `op`, reached as `at`.
    pub fn of(ctx: &Context, op: &CheckedStmtOp, at: Reach) -> Self {
        let lowered = op.lowered_suites(ctx).into_iter();
        Self(
            lowered
                .map(|lowered| Reach {
                    lowered: at.lowered && lowered,
                    ..at
                })
                .collect(),
        )
    }

    /// How the next statement of suite `suite` is reached.
    pub fn reach(&self, suite: usize) -> Reach {
        self.0[suite]
    }

    /// Take statement `id` of suite `suite`, whose node is closed: one that
    /// ends its block leaves the rest of the suite dead.
    pub fn take(&mut self, ctx: &Context, tables: &CheckedTables, suite: usize, id: CheckedStmtId) {
        let reach = &mut self.0[suite];
        reach.live = reach.live && !tables.ends_block(ctx, id);
    }
}
