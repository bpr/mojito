//! The body under check, taken a statement at a time: each statement is sealed,
//! its closures lifted, what it nests declared, and its ops built, as its check
//! ends and before the next one's begins, as upstream's parser emits it.
//!
//! A compound statement is open while its suites are checked, as upstream's op
//! stands while the parser fills its regions. It is opened at its first suite,
//! each suite is entered once what governs it is checked, and it is closed as
//! its own check ends ([`BodyStep`]). Its node has its place in the tables all
//! along, and is published there with the parts sealed so far before each step
//! reads it.
//!
//! Not every statement the check runs is one of the suite being taken
//! ([`Place`]). Those a `with` or a sequence destructuring desugars to are, in
//! its stead ([`Checker::in_suite`]). A pattern's declarations, a comprehension
//! clause's target, and the statements of a lambda or a local struct are parts of
//! the one that holds them, and are taken with it. Nothing is taken in a probe or
//! an evaluation.
//!
//! A nested `def` is a compound statement whose one suite is the body of another
//! function ([`Checker::enter_def`]). Its statements are sealed, lifted,
//! declared, and built one at a time, each among its own closures and
//! declarations. Its storage is known as it closes
//! ([`Checker::close_def`]), and the body around it then stores the closure, as
//! upstream's `constructClosure` does past the nested body.

use super::Checker;
use mojito_checked::checked::{CheckedStmtId, CheckedStmtOp};
use mojito_checked::closure_uses::{BodyLift, ClosureLift, LiftedReferences};
use mojito_checked::emitted::OpenStmt;
use mojito_checked::steps::{Reach, StmtPart, Suite, Suites};
use mojito_emit::{BodyStep, DeclaredPart, OpenEmission, OpenUnit};

/// A body under check: what its lift, its declarations, and its ops know
/// between two of its statements.
pub(super) struct OpenBody {
    /// `None` once its parameters' defaults could not be lifted.
    pub(super) lift: Option<BodyLift>,
    /// `None` when the check emits nothing, or the body is not among the
    /// program's.
    pub(super) emission: Option<OpenEmission>,
    /// The functions it lowers to, those built so far.
    pub(super) unit: Option<OpenUnit>,
    /// Its statements taken so far.
    pub(super) sealed: Vec<CheckedStmtId>,
    pub(super) place: Place,
    /// How its next statement is reached.
    reach: Reach,
    /// The statements under check, outermost first.
    statements: Vec<UnderCheck>,
}

impl OpenBody {
    /// A body none of whose statements is checked, at `place`.
    pub(super) const fn new(
        lift: Option<BodyLift>,
        emission: Option<OpenEmission>,
        unit: Option<OpenUnit>,
        place: Place,
    ) -> Self {
        Self {
            lift,
            emission,
            unit,
            sealed: Vec::new(),
            place,
            reach: Reach::BODY,
            statements: Vec::new(),
        }
    }

    /// How the next statement of the suite being taken is reached.
    fn next_reach(&self) -> Reach {
        (self.statements.iter().rev())
            .find_map(|statement| statement.open.as_ref())
            .map_or(self.reach, |open| open.suites.reach(open.entered))
    }
}

/// Where the check stands in an open body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// Before its statements, in its signature.
    Signature,
    /// Between two statements of the suite being taken: the next one checked
    /// is the suite's next.
    Suite,
    /// In a statement of that suite.
    Statement,
    /// In a statement that is part of one of that suite.
    Part,
}

/// A statement under check of a suite being taken.
struct UnderCheck {
    slot: CheckedStmtId,
    /// `None` until a suite of its own is entered.
    open: Option<OpenSuites>,
}

/// An open compound statement.
struct OpenSuites {
    node: OpenStmt,
    /// How the statement is reached.
    reach: Reach,
    /// How the next statement of each of its suites is.
    suites: Suites,
    /// The suite being checked.
    entered: Option<Suite>,
}

impl OpenSuites {
    /// How many captures the node of a nested `def` holds, `None` for any other
    /// statement.
    fn captures(&self) -> Option<usize> {
        match &self.node.node().op {
            CheckedStmtOp::Def(def) => Some(def.captures.len()),
            _ => None,
        }
    }
}

impl Checker<'_> {
    /// Leave the signature of the body under check for its first statement.
    pub(super) fn enter_body(&mut self) {
        if let Some(body) = &mut self.open_body {
            body.place = Place::Suite;
        }
    }

    /// Start the check of the statement emitted at `slot`, which `settles` once
    /// it ends ([`Checker::settles_statements`]): where the check stood before.
    pub(super) fn start_statement(&mut self, slot: CheckedStmtId, settles: bool) -> Option<Place> {
        let body = self.open_body.as_mut()?;
        let before = body.place;
        match before {
            Place::Signature => {}
            Place::Suite if settles => {
                body.place = Place::Statement;
                body.statements.push(UnderCheck { slot, open: None });
            }
            Place::Suite | Place::Statement | Place::Part => body.place = Place::Part,
        }
        Some(before)
    }

    /// End the check of the statement started at `before`, which was `checked`
    /// or found an error: one of the suite being taken is taken.
    pub(super) fn finish_statement(&mut self, before: Option<Place>, checked: bool) {
        // A function's own statement ends after its body, which it leaves as it
        // is.
        let (Some(before @ (Place::Suite | Place::Statement | Place::Part)), Some(body)) =
            (before, &mut self.open_body)
        else {
            return;
        };
        let started = std::mem::replace(&mut body.place, before) == Place::Statement;
        if checked
            && started
            && before == Place::Suite
            && let Some(mut body) = self.open_body.take()
        {
            if let Some(statement) = body.statements.pop() {
                self.take_statement(&mut body, statement);
            }
            self.open_body = Some(body);
        }
    }

    /// Run `check`, the statements of which stand in the suite around the
    /// statement under check, or in the one it just entered.
    pub(super) fn in_suite<R>(&mut self, check: impl FnOnce(&mut Self) -> R) -> R {
        let suite = (self.open_body.as_mut()).filter(|body| body.place == Place::Statement);
        let taken = suite.map(|body| body.place = Place::Suite).is_some();
        let checked = check(self);
        if taken && let Some(body) = &mut self.open_body {
            body.place = Place::Statement;
        }
        checked
    }

    /// Enter `suite` of the statement under check, which the check has emitted
    /// what governs. The first one entered opens the statement.
    pub(super) fn open_suite(&mut self, suite: Suite) {
        let inside = |body: &mut Box<OpenBody>| body.place == Place::Statement;
        let Some(mut body) = self.open_body.take_if(inside) else {
            return;
        };
        if let Some(mut statement) = body.statements.pop() {
            statement.open = (statement.open)
                .or_else(|| self.open_statement(&mut body, statement.slot))
                .map(|mut open| {
                    self.seal_with(|sealing, source| sealing.reshape(source, &mut open.node));
                    let header = open.node.node().op.header(Some(suite));
                    self.take_parts(&mut body, &mut open, header);
                    self.publish(&mut body, &mut open);
                    let entered = BodyStep::Enter(open.node.node().id, suite);
                    self.take_step(&mut body, entered);
                    open.entered = Some(suite);
                    open
                });
            body.statements.push(statement);
        }
        self.open_body = Some(body);
    }

    /// Seal the statement emitted at `slot`, which holds no suite being taken and
    /// is reached as `reach`, lift its closures, and declare what it nests: all
    /// that its ops are built from.
    pub(super) fn take_part(
        &mut self,
        body: &mut OpenBody,
        slot: CheckedStmtId,
        reach: Reach,
    ) -> CheckedStmtId {
        let id = self.seal_with(|sealing, source| sealing.statement(source, slot));
        self.lift_part(body, |lift, lifting| {
            lift.statement(lifting, id, reach.live)
        });
        self.declare_part(body, (DeclaredPart::Statement(id), reach));
        id
    }

    /// Erase what is built of the bodies open when the check found an error.
    pub(super) fn erase_open_bodies(&mut self) {
        let open = self.open_body.take().into_iter();
        for body in open.chain(self.sealed.initializer.take()) {
            if let Some(unit) = body.unit {
                unit.erase(self.ctx);
            }
        }
    }

    /// Take `statement`, whose check has ended, as the next of its suite. One
    /// that was desugared has had its desugar's statements taken instead.
    fn take_statement(&mut self, body: &mut OpenBody, statement: UnderCheck) {
        let UnderCheck { slot, open } = statement;
        if self.seal_with(|_, source| source.is_desugared(slot)) {
            return;
        }
        let id = if let Some(open) = open.or_else(|| self.open_statement(body, slot)) {
            self.close_statement(body, open)
        } else {
            let id = self.take_part(body, slot, body.next_reach());
            self.take_step(body, BodyStep::Statement(id));
            id
        };
        let tables = self.sealed.sealing.tables();
        let around = (body.statements.iter_mut().rev()).find_map(|around| around.open.as_mut());
        if let Some(around) = around {
            around.node.hold(slot, id);
            (around.suites).take(self.ctx, tables, around.entered, id);
        } else {
            body.reach = body.reach.past(self.ctx, tables, id);
            body.sealed.push(id);
        }
    }

    /// Open the compound statement emitted at `slot`, the next of its suite;
    /// `None` for any other.
    fn open_statement(&mut self, body: &mut OpenBody, slot: CheckedStmtId) -> Option<OpenSuites> {
        let node = self.seal_with(|sealing, source| sealing.open(source, slot))?;
        let nests = matches!(node.node().op, CheckedStmtOp::Def(_));
        let reach = body.next_reach();
        if !nests {
            self.lift_part(body, |lift, lifting| {
                lift.open(lifting, node.node());
                Ok(())
            });
        }
        let mut open = OpenSuites {
            suites: Suites::of(self.ctx, &node.node().op, reach),
            node,
            reach,
            entered: None,
        };
        let header = open.node.node().op.header(None);
        self.take_parts(body, &mut open, header);
        self.publish(body, &mut open);
        if nests {
            self.enter_def(body, &mut open);
        }
        self.take_step(body, BodyStep::Open(open.node.node().id));
        Some(open)
    }

    /// Close the compound statement `open`, whose suites are all checked.
    fn close_statement(&mut self, body: &mut OpenBody, mut open: OpenSuites) -> CheckedStmtId {
        self.seal_with(|sealing, source| sealing.reshape(source, &mut open.node));
        let parts = open.node.node().op.parts();
        self.take_parts(body, &mut open, parts);
        if matches!(open.node.node().op, CheckedStmtOp::Def(_)) {
            return self.close_def(body, open);
        }
        self.lift_part(body, |lift, lifting| {
            lift.close(lifting, open.node.node_mut());
            Ok(())
        });
        if let Some(emission) = &mut body.emission {
            emission.close(open.node.node());
        }
        let id = self.seal_with(|sealing, _| sealing.close(open.node));
        self.take_step(body, BodyStep::Close(id));
        id
    }

    /// Enter the body of the nested `def` `open`, whose header is taken: what
    /// follows is lifted, declared, and built in it. Its node names it from here
    /// on.
    fn enter_def(&mut self, body: &mut OpenBody, open: &mut OpenSuites) {
        let id = open.node.node().id;
        self.lift_part(body, |lift, lifting| {
            if let CheckedStmtOp::Def(def) = &open.node.node().op {
                lift.enter_def(lifting, id, def);
            }
            Ok(())
        });
        self.publish(body, open);
        if let (Some(emission), CheckedStmtOp::Def(def)) =
            (&mut body.emission, &open.node.node().op)
        {
            self.with_emitter(|emitter, ctx, checked| {
                emitter.enter_def(ctx, checked, emission, (id, def, open.reach.live));
            });
        }
    }

    /// Close the nested `def` `open`, whose body is checked: its storage is
    /// lifted and declared, and its functions are ended and named
    /// ([`mojito_emit::ProgramEmitter::close_def`]).
    fn close_def(&mut self, body: &mut OpenBody, open: OpenSuites) -> CheckedStmtId {
        let live = open.reach.live;
        let id = self.seal_with(|sealing, _| sealing.close(open.node));
        let mut references = LiftedReferences::default();
        self.lift_part(body, |lift, lifting| {
            references = lift.close_def(lifting, id, live)?;
            Ok(())
        });
        if let Some(emission) = &mut body.emission {
            self.with_emitter(|emitter, ctx, checked| {
                emitter.close_def(
                    ctx,
                    checked,
                    (emission, body.unit.as_mut()),
                    (id, &references, live),
                );
            });
        }
        id
    }

    /// Take each of `parts` of `open` the check has emitted and that is not
    /// taken yet.
    fn take_parts(&mut self, body: &mut OpenBody, open: &mut OpenSuites, parts: Vec<StmtPart>) {
        for part in parts {
            if !part.is_emitted() || open.node.holds(part) {
                continue;
            }
            match part {
                StmtPart::Expression(slot) => {
                    let id = self.seal_with(|sealing, source| {
                        sealing.expression(source, &mut open.node, slot)
                    });
                    self.lift_part(body, |lift, lifting| {
                        lift.expression(lifting, open.node.node_mut(), id, open.reach.live)
                    });
                    let part = DeclaredPart::Expression(open.node.node(), id);
                    self.declare_part(body, (part, open.reach));
                }
                StmtPart::Statement { id: slot, suite } => {
                    let id = self.take_part(body, slot, open.suites.reach(suite));
                    open.node.hold(slot, id);
                }
            }
        }
    }

    /// Put the node of `open` in its place as far as its parts are taken, each
    /// closure lifted so far named.
    fn publish(&mut self, body: &mut OpenBody, open: &mut OpenSuites) {
        self.lift_part(body, |lift, lifting| {
            lift.rewrite_statement(lifting, open.node.node_mut());
            Ok(())
        });
        self.sealed.sealing.publish(&open.node);
    }

    /// Build `step` of `body`, which its innermost open `def` takes.
    fn take_step(&mut self, body: &mut OpenBody, step: BodyStep) {
        self.publish_captures(body);
        if let (Some(emission), Some(unit)) = (&body.emission, &mut body.unit) {
            self.with_emitter(|emitter, ctx, checked| {
                emitter.take(ctx, checked, (emission, unit), step);
            });
        }
    }

    /// Publish again each open nested `def` whose captures a statement of its body
    /// added to.
    fn publish_captures(&mut self, body: &mut OpenBody) {
        let mut statements = std::mem::take(&mut body.statements);
        for open in statements
            .iter_mut()
            .filter_map(|statement| statement.open.as_mut())
        {
            let held = open.captures();
            if held.is_none() {
                continue;
            }
            self.seal_with(|sealing, source| sealing.reshape(source, &mut open.node));
            if open.captures() > held {
                self.publish(body, open);
            }
        }
        body.statements = statements;
    }

    /// Lift one part of `body`. What the lift cannot type is the check's error.
    fn lift_part(
        &mut self,
        body: &mut OpenBody,
        lift: impl FnOnce(&mut ClosureLift<'_>, &mut BodyLift) -> Result<(), String>,
    ) {
        if let Some(lifting) = &mut body.lift {
            let lifted = self.with_lift(|closures| lift(closures, lifting));
            self.lifted(lifted);
        }
    }

    /// Declare what one part of `body` nests.
    fn declare_part(&mut self, body: &mut OpenBody, part: (DeclaredPart<'_>, Reach)) {
        if let Some(emission) = &mut body.emission {
            self.with_emitter(|emitter, ctx, checked| {
                emitter.declare(ctx, checked, emission, part);
            });
        }
    }
}
