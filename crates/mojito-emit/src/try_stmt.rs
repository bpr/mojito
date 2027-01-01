//! A `try` statement, the counterpart of `parseTryStmt` and
//! `emitErrorForwardingHandlers` of upstream's `ParserStmts.cpp`: a `lit.try`
//! and its regions built from the checked statement. A `with` statement is
//! the statements the check desugars it to, its `try` among them.
//!
//! The body is built first, before its handlers are known. Each raise of it
//! stores its error, unconverted, into a slot of the error's own type
//! ([`RaiseContext`], upstream's). Then each handler, in source order, takes
//! the raises of the types the check lists for it ([`Emitter::take_raises`]):
//! it goes back to each, converts the error before the raise's terminator, and
//! names itself there. The `else` and the `finally` come last. A frame's exits
//! inside a part stay as they are. Each part is a suite, entered and left by the
//! steps of [`crate::suites`], but for the `try` around a loop's `__next__`
//! ([`crate::iteration`]), whose body is built whole.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use std::collections::{HashMap, HashSet};

use mojito_checked::checked::{
    CheckedExcept, CheckedForward, CheckedRaise, CheckedStmt, CheckedStmtOp,
};
use mojito_checked::steps::Suite;
use mojito_common::slot::VarId;
use mojito_common::token::{DUMMY_SPAN, SourceSpan};
use mojito_dialect::hlcf::ops::UnreachableOp;
use mojito_dialect::kgen::param::order::same_type;
use mojito_dialect::lit::ops::{
    ELSE_REGION, ErrorReturnOp, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp,
    TryRaiseOp, TryYieldOp,
};
use mojito_dialect::mojito::slot::VarDeclareOp;
use mojito_dialect::mojito::{PayloadErrorSlot, TryErrorSlotsAttr};
use mojito_dialect::place::{PlaceLoan, TryLabel};

use crate::emitter::{EmitError, Emitter, LeftBlock, region_block};
use crate::stmts::terminator_op;

/// What the raises of a `try`'s body leave through, upstream's `RaiseContext`:
/// an error slot for each type raised, and each raise, until a handler takes
/// it.
pub struct RaiseContext {
    label: TryLabel,
    /// The `try`, which its error slots are declared ahead of.
    op: TryOp,
    /// The location of the `try`.
    location: Option<SourceSpan>,
    slots: Vec<VarId>,
    sites: Vec<RaiseSite>,
}

impl RaiseContext {
    /// The slot of the one error type the body raises, as the one handler of a
    /// loop's step takes it.
    pub fn first_slot(&self) -> TryErrorSlotsAttr {
        error_slots(&[self.slots.first().copied()])
    }
}

/// An open `try` statement.
pub struct OpenTry {
    op: TryOp,
    part: TryPart,
    /// The slot of each handler built so far.
    slots: Vec<Option<VarId>>,
    /// Whether its `else` is built, and its `finally`.
    orelse: bool,
    finalbody: bool,
}

/// The body of a `try` being built ([`Emitter::open_guarded`]).
pub struct GuardedBody {
    op: TryOp,
    /// What a raise around the `try` leaves through.
    enclosing: Option<RaiseContext>,
    left: LeftPart,
}

/// What a part of a `try` was entered from, and what goes out of scope with the
/// part ([`Emitter::enter_part`]).
pub struct LeftPart {
    left: LeftBlock,
    runtime_aliases: HashSet<VarId>,
    aliases: HashMap<VarId, PlaceLoan>,
    aggregate_loans: HashMap<VarId, Vec<PlaceLoan>>,
    anchors_allowed: bool,
}

impl Emitter<'_> {
    /// Enter suite `suite` of `try` statement `node`, past the one before it.
    ///
    /// The `lit.try` is created with a region for each `except`, as upstream's
    /// `parseTryStmt` creates it. Its body comes first, each raise of which
    /// stores its error into a slot of the error's type; then each handler,
    /// which takes its raises and binds their error to the `except`'s name; then
    /// its `else` or a block passing on, and its `finally` or an `unreachable`
    /// block, as `lit.try` keeps it. A frame's exits inside any of its parts
    /// stay as they are.
    pub fn enter_try(
        &mut self,
        ctx: &mut Context,
        open: &mut Option<OpenTry>,
        node: &CheckedStmt,
        suite: Suite,
    ) -> Result<(), EmitError> {
        let CheckedStmtOp::Try { handlers, .. } = &node.op else {
            return self.refuse("stmt.Try");
        };
        let Some(open) = open else {
            let body = self.open_guarded(ctx, handlers.len().max(1));
            *open = Some(OpenTry {
                op: body.op,
                part: TryPart::Body(body),
                slots: Vec::new(),
                orelse: false,
                finalbody: false,
            });
            return Ok(());
        };
        let mut raises = self.end_try_part(ctx, open, node)?;
        let region = match suite {
            Suite::Handler(index) => {
                let slot = self.bind_handler(ctx, &mut raises, (&handlers[index], index))?;
                open.slots.push(Some(slot));
                FIRST_HANDLER_REGION + index
            }
            Suite::Finally => {
                self.pass_on(ctx, open);
                open.finalbody = true;
                FINALLY_REGION
            }
            _ => {
                open.orelse = true;
                ELSE_REGION
            }
        };
        let block = region_block(ctx, (open.op.get_operation(), region));
        open.part = TryPart::Handled(self.enter_part(block), raises);
        Ok(())
    }

    /// Close `try` statement `node`, past its last suite.
    pub fn close_try(
        &mut self,
        ctx: &mut Context,
        open: Option<OpenTry>,
        node: &CheckedStmt,
    ) -> Result<(), EmitError> {
        let Some(mut open) = open else {
            return self.refuse("stmt.Try");
        };
        let raises = self.end_try_part(ctx, &mut open, node)?;
        if !raises.sites.is_empty() {
            return self.refuse("raise.unrouted");
        }
        self.pass_on(ctx, &mut open);
        if !open.finalbody {
            self.terminated_region::<UnreachableOp>(ctx, (open.op.get_operation(), FINALLY_REGION));
        }
        open.op.set_error_slots(ctx, error_slots(&open.slots));
        Ok(())
    }

    /// Open a `try` with `handlers` handlers, numbered next, and enter its body,
    /// whose raises await them.
    pub fn open_guarded(&mut self, ctx: &mut Context, handlers: usize) -> GuardedBody {
        let label = TryLabel(self.next_try);
        self.next_try += 1;
        let op = TryOp::new(ctx, label, Vec::new(), handlers);
        self.define(ctx, op.get_operation(), &[]);
        let raises = RaiseContext {
            label,
            op,
            location: self.location(),
            slots: Vec::new(),
            sites: Vec::new(),
        };
        let block = region_block(ctx, (op.get_operation(), TRY_REGION));
        GuardedBody {
            op,
            enclosing: self.raise_context.replace(raises),
            left: self.enter_part(block),
        }
    }

    /// Leave the body `open`: its `try`, and the raises it makes, which the
    /// handlers take.
    pub fn close_guarded(&mut self, open: GuardedBody) -> Result<(TryOp, RaiseContext), EmitError> {
        self.leave_part(open.left);
        match std::mem::replace(&mut self.raise_context, open.enclosing) {
            Some(raises) => Ok((open.op, raises)),
            None => self.refuse("raise.no_context"),
        }
    }

    /// Enter a part of a `try`, in its block `block`, until
    /// [`Self::leave_part`]: what its statements record of the slots reached
    /// through references, and of the loans the slots' values hold, goes out of
    /// scope with it.
    pub fn enter_part(&mut self, block: Ptr<BasicBlock>) -> LeftPart {
        LeftPart {
            runtime_aliases: self.runtime_aliases.clone(),
            aliases: self.aliases.clone(),
            aggregate_loans: self.aggregate_loans.clone(),
            anchors_allowed: std::mem::replace(&mut self.anchors_allowed, false),
            left: self.enter_block(block),
        }
    }

    pub fn leave_part(&mut self, part: LeftPart) {
        self.leave_block(part.left);
        self.anchors_allowed = part.anchors_allowed;
        self.runtime_aliases = part.runtime_aliases;
        self.aliases = part.aliases;
        self.aggregate_loans = part.aggregate_loans;
    }

    /// The slot the innermost `try` keeps errors of type `ty` in
    /// ([`Self::slot_in`]).
    pub fn error_slot_of(&mut self, ctx: &mut Context, ty: TypeHandle) -> Result<VarId, EmitError> {
        let Some(mut raises) = self.raise_context.take() else {
            return self.refuse("raise.no_context");
        };
        let slot = self.slot_in(ctx, &mut raises, ty);
        self.raise_context = Some(raises);
        slot
    }

    /// What leaves through error slot `slot`, the error in it coming from
    /// `source`: a raise of the innermost `try`, which awaits its handler, as
    /// upstream's `recordRaiseSite` records it, or else the frame's error
    /// return.
    pub fn raise_from(
        &mut self,
        ctx: &mut Context,
        slot: Option<VarId>,
        source: Option<SourceSpan>,
    ) -> Ptr<Operation> {
        let location = self.location();
        let (Some(raises), Some(slot)) = (&mut self.raise_context, slot) else {
            return terminator_op::<ErrorReturnOp>(ctx);
        };
        let terminator = TryRaiseOp::new(ctx, raises.label, 0, Vec::new());
        raises.sites.push(RaiseSite {
            slot,
            terminator,
            source,
            location,
        });
        terminator.get_operation()
    }

    /// Region `region` as a block holding the terminator `T` alone, as a
    /// `lit.try` without an `else` or a `finally` has it.
    pub fn terminated_region<T: Op>(&mut self, ctx: &mut Context, region: (Ptr<Operation>, usize)) {
        self.in_region(ctx, region, |this, ctx| {
            let terminator = terminator_op::<T>(ctx);
            this.terminate(ctx, terminator);
        });
    }

    /// The error slot of `raises` of type `ty`, upstream's
    /// `getOrCreateErrorSlot`: the one there is, else a fresh
    /// `$try_error<N>`, declared ahead of the `try`.
    fn slot_in(
        &mut self,
        ctx: &mut Context,
        raises: &mut RaiseContext,
        ty: TypeHandle,
    ) -> Result<VarId, EmitError> {
        let known =
            raises.slots.iter().copied().find(|slot| {
                (self.slot_tys.get(slot)).is_some_and(|known| same_type(ctx, *known, ty))
            });
        if let Some(slot) = known {
            return Ok(slot);
        }
        let label = raises.label.0;
        let slot = match raises.slots.len() {
            0 => self.declare_local(ctx, &format!("$try_error{label}"))?,
            other => self.declare_local(ctx, &format!("$try_error{label}_{other}"))?,
        };
        self.type_slot(ctx, slot, ty);
        let declared = self.slot(slot)?;
        let op = VarDeclareOp::new(ctx, declared).get_operation();
        self.at(raises.location.clone(), |this| {
            this.define(ctx, op, &[]);
        });
        op.unlink(ctx);
        op.insert_before(ctx, raises.op.get_operation());
        raises.slots.push(slot);
        Ok(slot)
    }

    /// The raise of `listed`, those a handler takes, that `site` is, by the
    /// type of its error.
    fn raise_taken<'r>(
        &self,
        ctx: &Context,
        listed: &'r [CheckedRaise],
        site: &RaiseSite,
    ) -> Option<&'r CheckedRaise> {
        let ty = *self.slot_tys.get(&site.slot)?;
        listed
            .iter()
            .find(|raise| same_type(ctx, raise.raised.0, ty))
    }

    /// Route the raises of `raises` listed in `taken` to handler `index`, of
    /// errors of type `ty`, and answer its slot, as upstream's
    /// `finalizeErrorSlotsForHandler` and `finalizeErrorSlots` do. The handler
    /// owns the slot: only those a raise still pending writes stay, so a later
    /// handler of the same type gets one of its own.
    fn take_raises(
        &mut self,
        ctx: &mut Context,
        raises: &mut RaiseContext,
        (taken, ty): (&[CheckedRaise], TypeHandle),
        index: usize,
    ) -> Result<VarId, EmitError> {
        let Ok(handler) = u32::try_from(index) else {
            return self.refuse("except.count");
        };
        let slot = self.slot_in(ctx, raises, ty)?;
        for site in std::mem::take(&mut raises.sites) {
            let Some(raise) = self.raise_taken(ctx, taken, &site) else {
                raises.sites.push(site);
                continue;
            };
            if site.slot != slot {
                self.convert_raise(ctx, &site, raise, slot)?;
            }
            site.terminator.set_handler(ctx, handler);
        }
        let sites = &raises.sites;
        raises
            .slots
            .retain(|slot| sites.iter().any(|site| site.slot == *slot));
        Ok(slot)
    }

    /// End the part of `open` being built, and answer the raises no handler has
    /// taken. What follows the body is the handlers of a `try` without an
    /// `except`: one passing on each error its body raises, else one
    /// `unreachable` one.
    fn end_try_part(
        &mut self,
        ctx: &mut Context,
        open: &mut OpenTry,
        node: &CheckedStmt,
    ) -> Result<RaiseContext, EmitError> {
        self.end_block::<TryYieldOp>(ctx);
        let body = match std::mem::replace(&mut open.part, TryPart::Between) {
            TryPart::Body(body) => body,
            TryPart::Handled(left, raises) => {
                self.leave_part(left);
                return Ok(raises);
            }
            TryPart::Between => return self.refuse("stmt.Try"),
        };
        let (_, mut raises) = self.close_guarded(body)?;
        let CheckedStmtOp::Try {
            handlers, forwards, ..
        } = &node.op
        else {
            return self.refuse("stmt.Try");
        };
        // A raise the check lists may be dead, which is never built.
        let forwards: Vec<&CheckedForward> = forwards
            .iter()
            .filter(|forward| {
                let mut sites = raises.sites.iter();
                sites.any(|site| self.raise_taken(ctx, &forward.raises, site).is_some())
            })
            .collect();
        let op = open.op.get_operation();
        // How many errors the body passes on is known only now, where upstream's
        // `emitErrorForwardingHandlers` makes the op anew.
        for _ in 1..forwards.len() {
            Operation::add_region(op, ctx);
        }
        for (index, forward) in forwards.into_iter().enumerate() {
            let slot = self.forwarding_handler(ctx, &mut raises, forward, (op, index))?;
            open.slots.push(Some(slot));
        }
        if handlers.is_empty() && open.slots.is_empty() {
            self.terminated_region::<UnreachableOp>(ctx, (op, FIRST_HANDLER_REGION));
            open.slots.push(None);
        }
        Ok(raises)
    }

    /// Route the raises `except`, handler `index`, takes, and bind their error's
    /// slot, which is answered, to its name.
    fn bind_handler(
        &mut self,
        ctx: &mut Context,
        raises: &mut RaiseContext,
        (except, index): (&CheckedExcept, usize),
    ) -> Result<VarId, EmitError> {
        let Some(ty) = except.error_ty else {
            return self.refuse("except.untyped");
        };
        let slot = self.take_raises(ctx, raises, (&except.raises, ty.0), index)?;
        if let Some(name) = &except.name {
            self.rename_slot(ctx, slot, name)?;
        }
        if let Some(owner) = except.binding {
            self.owner_slots.insert(owner, slot);
        }
        Ok(slot)
    }

    /// Give `open`, past its handlers, an `else` passing on, when it has none.
    fn pass_on(&mut self, ctx: &mut Context, open: &mut OpenTry) {
        if !open.orelse {
            self.terminated_region::<TryYieldOp>(ctx, (open.op.get_operation(), ELSE_REGION));
            open.orelse = true;
        }
    }

    /// Convert the error of `site`, before its terminator, to the type of its
    /// handler's slot `slot`, as `raise` does ([`Emitter::converted_error`]),
    /// and store it there.
    fn convert_raise(
        &mut self,
        ctx: &mut Context,
        site: &RaiseSite,
        raise: &CheckedRaise,
        slot: VarId,
    ) -> Result<(), EmitError> {
        let Some(conversion) = &raise.conversion else {
            return self.refuse("raise.unconverted");
        };
        let terminator = site.terminator.get_operation();
        let Some(block) = terminator.deref(ctx).get_parent_block() else {
            return self.refuse("raise.unplaced");
        };
        let raised = (site.slot, self.slot_ty(ctx, site.slot));
        let source = (site.source.clone()).unwrap_or_else(|| SourceSpan::new(None, DUMMY_SPAN));
        terminator.unlink(ctx);
        self.in_block(ctx, block, |this, ctx| {
            this.at(site.location.clone(), |this| {
                let error = this.converted_error(ctx, raised, conversion, &source)?;
                this.store_error(ctx, error, slot)?;
                this.terminate(ctx, terminator);
                Ok(())
            })
        })
    }

    /// Handler `index` of `try` op `op`, which has no `except`, and its slot:
    /// it takes the raises `forward` lists and raises their error again outside
    /// the `try`, moved out of the slot, or converted to the type the function
    /// raises, at the first raise's source.
    fn forwarding_handler(
        &mut self,
        ctx: &mut Context,
        raises: &mut RaiseContext,
        forward: &CheckedForward,
        (op, index): (Ptr<Operation>, usize),
    ) -> Result<VarId, EmitError> {
        let source = raises
            .sites
            .iter()
            .find(|site| self.raise_taken(ctx, &forward.raises, site).is_some())
            .and_then(|site| site.source.clone());
        let ty = forward.error_ty.0;
        let slot = self.take_raises(ctx, raises, (&forward.raises, ty), index)?;
        self.in_region(ctx, (op, FIRST_HANDLER_REGION + index), |this, ctx| {
            let (error, ty) = if let Some(conversion) = &forward.conversion {
                let source = source.unwrap_or_else(|| SourceSpan::new(None, DUMMY_SPAN));
                let error = this.converted_error(ctx, (slot, ty), conversion, &source)?;
                (error, conversion.ty.0)
            } else {
                let located = source.as_ref().map(|source| (source, Some(slot)));
                (this.move_out_of(ctx, (slot, ty), located)?, ty)
            };
            let exit = this.raise_exit(ctx, error, Some(ty))?;
            this.terminate(ctx, exit);
            Ok(slot)
        })
    }
}

/// The part of an open `try` being built.
enum TryPart {
    Body(GuardedBody),
    /// A part after the body, and the raises no handler has taken.
    Handled(LeftPart, RaiseContext),
    /// None: one has ended, and the next is not entered.
    Between,
}

/// A raise no handler has taken yet, upstream's `RaiseSite`.
struct RaiseSite {
    /// The slot its error is in, of the error's own type.
    slot: VarId,
    terminator: TryRaiseOp,
    /// Where its error comes from.
    source: Option<SourceSpan>,
    /// The location of the construct raising it.
    location: Option<SourceSpan>,
}

/// The error slots of a `lit.try`'s handlers, a handler no raise reaches
/// having none.
fn error_slots(slots: &[Option<VarId>]) -> TryErrorSlotsAttr {
    let slots = slots
        .iter()
        .map(|slot| slot.map_or(PayloadErrorSlot::Absent, PayloadErrorSlot::Var));
    TryErrorSlotsAttr(slots.collect())
}
