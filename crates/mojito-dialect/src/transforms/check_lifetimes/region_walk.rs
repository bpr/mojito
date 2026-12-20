//! The forward region walk of `CheckLifetimes`, upstream's
//! `UninitializedValueScan` shape over `hlcf` and `lit.try`, generic over
//! the state it carries.
//!
//! An `hlcf.if` joins its arms (`checkIfOp`), a loop iterates its body
//! until its continue set is stable (`checkLoopOp`), an `hlcf.match` case
//! starts from its predecessors' `hlcf.match_next` states (`checkMatchOp`),
//! and a `lit.try`'s handler starts from the states of the raises entering
//! it (`checkTryOp`). A terminator leaving a region op hands its state to
//! the frame of the node it belongs to ([`parent_node`]), and a
//! `lit.try_raise` to its matching `lit.try`'s. Every region is one block,
//! its last op its terminator.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_common::error::OwnershipError;

use crate::hlcf::interfaces::parent_node;
use crate::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeIfOp,
    ComptimeYieldOp, ContinueOp, IfElifCondYieldOp, IfOp, LoopOp, MatchCompleteOp, MatchNextOp,
    MatchOp, ReturnOp, UnreachableOp, YieldOp,
};
use crate::lit::ops::{
    ELSE_REGION, ErrorReturnOp, FIRST_HANDLER_REGION, TRY_REGION, TryOp, TryRaiseOp, TryYieldOp,
};
use crate::rewriter::region_block;

/// A forward analysis the walk carries through regions.
pub trait ForwardScan {
    /// The facts one program point holds.
    type State: Clone + PartialEq;
    /// The state where two paths meet.
    fn join(&self, state: &Self::State, other: &Self::State) -> Self::State;
    /// Apply `op`'s effects (a region op the walk enters is walked instead).
    fn transfer(&self, state: &mut Self::State, op: Ptr<Operation>);
    /// The state a raise hands the handler or the function's caller.
    fn raise_seed(&self, state: &Self::State) -> Self::State {
        state.clone()
    }
}

/// A region's states per exit channel: the normal fall-off, every raise
/// out of the function, and `hlcf.return` exits. `None` marks an
/// unreachable channel. The states a frame exit or a raise naming a
/// `lit.try` carries go to that op's frame instead.
pub struct Flow<T> {
    pub normal: Option<T>,
    pub raises: Option<T>,
    pub exits: Option<T>,
}

impl<T: Clone> Flow<T> {
    const fn unreachable() -> Self {
        Self {
            normal: None,
            raises: None,
            exits: None,
        }
    }

    /// Join every channel of `other` into this flow's.
    fn absorb<S: ForwardScan<State = T>>(&mut self, scan: &S, other: &Self) {
        add_state(scan, &mut self.normal, other.normal.as_ref());
        self.absorb_abnormal(scan, other);
    }

    /// Join the raising and exiting channels of `other` into this flow's.
    fn absorb_abnormal<S: ForwardScan<State = T>>(&mut self, scan: &S, other: &Self) {
        add_state(scan, &mut self.raises, other.raises.as_ref());
        add_state(scan, &mut self.exits, other.exits.as_ref());
    }
}

/// What a forward walk reports as it replays a body: every op it
/// transfers, with the state reaching it, exactly once.
pub trait ForwardObserver<T> {
    /// An op the walk transfers, with the state reaching it.
    fn op(&mut self, state: &T, op: Ptr<Operation>) -> Result<(), OwnershipError>;
}

impl<T, F> ForwardObserver<T> for F
where
    F: FnMut(&T, Ptr<Operation>) -> Result<(), OwnershipError>,
{
    fn op(&mut self, state: &T, op: Ptr<Operation>) -> Result<(), OwnershipError> {
        self(state, op)
    }
}

/// Walk a function body, its entry block `block`, forward from `entry`,
/// handing every op and the state reaching it, before its effects, to
/// `observer` exactly once.
pub fn walk_forward<S, O>(
    ctx: &Context,
    scan: &S,
    entry: S::State,
    block: Ptr<BasicBlock>,
    observer: &mut O,
) -> Result<Flow<S::State>, OwnershipError>
where
    S: ForwardScan,
    O: ForwardObserver<S::State>,
{
    let mut walk = Walk {
        ctx,
        scan,
        frames: Vec::new(),
    };
    walk.region(Some(entry), block, Some(observer))
}

/// Whether `op` is a terminator the walk knows, as [`Walk::region`]
/// dispatches it.
pub fn known_terminator(ctx: &Context, op: Ptr<Operation>) -> bool {
    normal_terminator(ctx, op)
        || frame_exit(ctx, op).is_some()
        || Operation::is_op::<ReturnOp>(op, ctx)
        || Operation::is_op::<ErrorReturnOp>(op, ctx)
        || Operation::is_op::<TryRaiseOp>(op, ctx)
        || Operation::is_op::<UnreachableOp>(op, ctx)
}

/// Whether `op` is a region op the walk enters, as `scanBlock` dispatches
/// it.
pub fn region_op(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<TryOp>(op, ctx)
        || Operation::is_op::<IfOp>(op, ctx)
        || Operation::is_op::<LoopOp>(op, ctx)
        || Operation::is_op::<ComptimeIfOp>(op, ctx)
        || Operation::is_op::<ComptimeForOp>(op, ctx)
        || Operation::is_op::<MatchOp>(op, ctx)
}

/// A region op a terminator inside it leaves to: upstream's break and
/// continue sets of a loop, the next and complete sets of a `match` case,
/// and the raise sets of a `try`'s handlers, the states joined at each of
/// its exits.
struct Frame<T> {
    node: Ptr<Operation>,
    /// A loop's break set; a `match` case's complete set.
    leave: Option<T>,
    /// A loop's continue set; a `match` case's next set.
    resume: Option<T>,
    /// A `try`'s raise set per handler, by the index a raise names.
    handlers: Vec<Option<T>>,
}

impl<T> Frame<T> {
    const fn new(node: Ptr<Operation>) -> Self {
        Self {
            node,
            leave: None,
            resume: None,
            handlers: Vec::new(),
        }
    }
}

/// A region's flow beside the frame its terminators filled.
type Framed<T> = (Flow<T>, Frame<T>);

/// One forward walk: the frames of the region ops enclosing the region
/// being walked.
struct Walk<'a, S: ForwardScan> {
    ctx: &'a Context,
    scan: &'a S,
    frames: Vec<Frame<S::State>>,
}

impl<S: ForwardScan> Walk<'_, S> {
    /// Walk one region, its block `block`, from its entry state, handing
    /// every op and the state reaching it to `observer` when one is given.
    /// Region ops recurse through [`Self::region_op`], and the terminator
    /// hands its state to its channel or to the frame it names.
    fn region<O: ForwardObserver<S::State>>(
        &mut self,
        entry: Option<S::State>,
        block: Ptr<BasicBlock>,
        observer: Option<&mut O>,
    ) -> Result<Flow<S::State>, OwnershipError> {
        let Some(entry) = entry else {
            return Ok(Flow::unreachable());
        };
        let ctx = self.ctx;
        let mut flow = Flow::unreachable();
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        let Some((&terminator, body)) = ops.split_last() else {
            return Ok(flow);
        };
        let Some(state) = self.block(entry, body, &mut flow, observer)? else {
            return Ok(flow);
        };
        let scan = self.scan;
        if normal_terminator(ctx, terminator) {
            add_state(scan, &mut flow.normal, Some(&state));
        } else if Operation::is_op::<ReturnOp>(terminator, ctx) {
            add_state(scan, &mut flow.exits, Some(&state));
        } else if Operation::is_op::<ErrorReturnOp>(terminator, ctx) {
            let seed = scan.raise_seed(&state);
            add_state(scan, &mut flow.raises, Some(&seed));
        } else if let Some(raise) = Operation::get_op::<TryRaiseOp>(terminator, ctx) {
            let seed = scan.raise_seed(&state);
            if let (Some(found), Some(handler)) = (raise.matching_try(ctx), raise.handler(ctx)) {
                self.raise_to(found.get_operation(), handler, &seed);
            }
        } else if let Some(resume) = frame_exit(ctx, terminator)
            && let Some(node) = parent_node(ctx, terminator)
        {
            self.leave_to(node, resume, &state);
        }
        // `hlcf.unreachable` hands nothing on: no value reaches past it.
        Ok(flow)
    }

    /// Walk `ops`, a block's ops before its terminator, from `state`,
    /// collecting their nested ops' abnormal channels into `flow`. `None`
    /// when the block's end is unreachable (after a region op that never
    /// falls off).
    fn block<O: ForwardObserver<S::State>>(
        &mut self,
        state: S::State,
        ops: &[Ptr<Operation>],
        flow: &mut Flow<S::State>,
        mut observer: Option<&mut O>,
    ) -> Result<Option<S::State>, OwnershipError> {
        let mut current = Some(state);
        for &op in ops {
            let Some(mut state) = current.take() else {
                break;
            };
            if region_op(self.ctx, op) {
                let nested = self.region_op(state, op, observer.as_deref_mut())?;
                flow.absorb_abnormal(self.scan, &nested);
                current = nested.normal;
                continue;
            }
            if let Some(observer) = observer.as_deref_mut() {
                observer.op(&state, op)?;
            }
            self.scan.transfer(&mut state, op);
            current = Some(state);
        }
        Ok(current)
    }

    /// Walk one region op from `entry`, as `scanBlock` dispatches it.
    fn region_op<O: ForwardObserver<S::State>>(
        &mut self,
        entry: S::State,
        op: Ptr<Operation>,
        observer: Option<&mut O>,
    ) -> Result<Flow<S::State>, OwnershipError> {
        let ctx = self.ctx;
        if let Some(if_op) = Operation::get_op::<IfOp>(op, ctx) {
            return self.if_op(entry, op, if_op.elifs(ctx), observer);
        }
        if Operation::is_op::<TryOp>(op, ctx) {
            return self.try_op(entry, op, observer);
        }
        if Operation::is_op::<MatchOp>(op, ctx) {
            return self.match_op(entry, op, observer);
        }
        // A `comptime_for`'s else region is `hlcf.unreachable` once
        // `LowerSemanticCF` has run, so its body is all it walks.
        if Operation::is_op::<LoopOp>(op, ctx) || Operation::is_op::<ComptimeForOp>(op, ctx) {
            return self.loop_op(entry, op, observer);
        }
        let regions = op.deref(ctx).num_regions();
        self.arms(&entry, op, 0..regions, observer)
    }

    /// Join `state` into the frame of `node`, the innermost one: into its
    /// resume set when `resume`, else into its leave set.
    fn leave_to(&mut self, node: Ptr<Operation>, resume: bool, state: &S::State) {
        let scan = self.scan;
        if let Some(frame) = self
            .frames
            .iter_mut()
            .rev()
            .find(|frame| frame.node == node)
        {
            let set = if resume {
                &mut frame.resume
            } else {
                &mut frame.leave
            };
            add_state(scan, set, Some(state));
        }
    }

    /// Join `state` into the raise set of handler `handler` of the frame
    /// of `node`, a `lit.try`.
    fn raise_to(&mut self, node: Ptr<Operation>, handler: u64, state: &S::State) {
        let scan = self.scan;
        let Ok(index) = usize::try_from(handler) else {
            return;
        };
        if let Some(frame) = self
            .frames
            .iter_mut()
            .rev()
            .find(|frame| frame.node == node)
        {
            if frame.handlers.len() <= index {
                frame.handlers.resize_with(index + 1, || None);
            }
            add_state(scan, &mut frame.handlers[index], Some(state));
        }
    }

    /// Walk region `index` of `node` from `entry` under a fresh frame of
    /// `node`, returning the region's flow and the frame its terminators
    /// filled.
    fn framed<O: ForwardObserver<S::State>>(
        &mut self,
        entry: S::State,
        node: Ptr<Operation>,
        index: usize,
        observer: Option<&mut O>,
    ) -> Result<Framed<S::State>, OwnershipError> {
        let depth = self.frames.len();
        self.frames.push(Frame::new(node));
        let block = region_block(self.ctx, node, index);
        let flow = self.region(Some(entry), block, observer)?;
        Ok((flow, self.frames.remove(depth)))
    }

    /// Walk region `index` of `op` from `entry`.
    fn nested<O: ForwardObserver<S::State>>(
        &mut self,
        entry: Option<S::State>,
        op: Ptr<Operation>,
        index: usize,
        observer: Option<&mut O>,
    ) -> Result<Flow<S::State>, OwnershipError> {
        let block = region_block(self.ctx, op, index);
        self.region(entry, block, observer)
    }

    /// Walk an `hlcf.if` with `elifs` elif arms, as `checkIfOp`: the then
    /// arm (region 0) from `entry`, each elif's condition (region 2k) from
    /// the state the previous condition left and its arm (2k + 1) from the
    /// state after it, and the else arm (region 1) from the state the last
    /// condition left. Without elifs this is `checkIfLikeOp`. The live-out
    /// is the join of every arm's.
    fn if_op<O: ForwardObserver<S::State>>(
        &mut self,
        entry: S::State,
        op: Ptr<Operation>,
        elifs: usize,
        mut observer: Option<&mut O>,
    ) -> Result<Flow<S::State>, OwnershipError> {
        let scan = self.scan;
        let mut flow = self.nested(Some(entry.clone()), op, 0, observer.as_deref_mut())?;
        let mut rest = Some(entry);
        for elif in 1..=elifs {
            let cond = self.nested(rest, op, 2 * elif, observer.as_deref_mut())?;
            flow.absorb_abnormal(scan, &cond);
            let arm = self.nested(
                cond.normal.clone(),
                op,
                2 * elif + 1,
                observer.as_deref_mut(),
            )?;
            flow.absorb(scan, &arm);
            rest = cond.normal;
        }
        let arm = self.nested(rest, op, 1, observer)?;
        flow.absorb(scan, &arm);
        Ok(flow)
    }

    /// Walk each of `regions` of `op` from `entry`, as `checkIfLikeOp`
    /// walks an `hlcf.comptime_if`'s arms and its else: the live-out is
    /// the join of every arm's.
    fn arms<O: ForwardObserver<S::State>>(
        &mut self,
        entry: &S::State,
        op: Ptr<Operation>,
        regions: std::ops::Range<usize>,
        mut observer: Option<&mut O>,
    ) -> Result<Flow<S::State>, OwnershipError> {
        let mut flow = Flow::unreachable();
        for index in regions {
            let arm = self.nested(Some(entry.clone()), op, index, observer.as_deref_mut())?;
            flow.absorb(self.scan, &arm);
        }
        Ok(flow)
    }

    /// Walk an `hlcf.loop` or an `hlcf.comptime_for` as `checkLoopOp`: its
    /// continue set starts as `entry`, and the body (region 0) is walked
    /// from it until the states its continues join in stop changing; the
    /// break set is the live-out. Only the walk from the converged continue
    /// set is observed.
    fn loop_op<O: ForwardObserver<S::State>>(
        &mut self,
        entry: S::State,
        op: Ptr<Operation>,
        observer: Option<&mut O>,
    ) -> Result<Flow<S::State>, OwnershipError> {
        let scan = self.scan;
        let mut resume = entry;
        let (mut flow, mut frame) = loop {
            let (flow, frame) = self.framed(resume.clone(), op, 0, None::<&mut O>)?;
            let mut next = Some(resume.clone());
            add_state(scan, &mut next, frame.resume.as_ref());
            match next {
                Some(next) if next != resume => resume = next,
                _ => break (flow, frame),
            }
        };
        if observer.is_some() {
            (flow, frame) = self.framed(resume, op, 0, observer)?;
        }
        Ok(Flow {
            normal: frame.leave,
            ..flow
        })
    }

    /// Walk an `hlcf.match` as `checkMatchOp`: each case (regions 1, 2, …)
    /// from the states the previous case's `hlcf.match_next`s joined (the
    /// first from `entry`), and the else region (0) from the last case's,
    /// outside this match's frame so a `match_next` or `match_complete`
    /// there resolves to an enclosing one. The live-out is the join of
    /// every `match_complete` state and the else region's.
    fn match_op<O: ForwardObserver<S::State>>(
        &mut self,
        entry: S::State,
        op: Ptr<Operation>,
        mut observer: Option<&mut O>,
    ) -> Result<Flow<S::State>, OwnershipError> {
        let scan = self.scan;
        let mut flow = Flow::unreachable();
        let mut next = Some(entry);
        let regions = op.deref(self.ctx).num_regions();
        for case in 1..regions {
            let Some(entry) = next else {
                break;
            };
            let (case_flow, frame) = self.framed(entry, op, case, observer.as_deref_mut())?;
            flow.absorb_abnormal(scan, &case_flow);
            add_state(scan, &mut flow.normal, frame.leave.as_ref());
            next = frame.resume;
        }
        let else_flow = self.nested(next, op, 0, observer)?;
        flow.absorb(scan, &else_flow);
        Ok(flow)
    }

    /// Walk the regions of one `lit.try`, as `checkTryOp`: the body from
    /// `entry` under the frame its raises name, the `else` from the body's
    /// normal completion, and each handler from the states the raises
    /// entering it carry. The live-out is the join of the handlers' and the
    /// `else`'s fall-offs; a `try` without an `else` has upstream's stub,
    /// which passes the body's on.
    fn try_op<O: ForwardObserver<S::State>>(
        &mut self,
        entry: S::State,
        op: Ptr<Operation>,
        mut observer: Option<&mut O>,
    ) -> Result<Flow<S::State>, OwnershipError> {
        let scan = self.scan;
        let (body_flow, caught) = self.framed(entry, op, TRY_REGION, observer.as_deref_mut())?;
        let mut flow = Flow {
            normal: None,
            raises: body_flow.raises,
            exits: body_flow.exits,
        };
        let else_flow = self.nested(body_flow.normal, op, ELSE_REGION, observer.as_deref_mut())?;
        flow.absorb(scan, &else_flow);
        let handlers = op
            .deref(self.ctx)
            .num_regions()
            .saturating_sub(FIRST_HANDLER_REGION);
        let mut caught = caught.handlers.into_iter();
        for handler in 0..handlers {
            let raised = caught.next().flatten();
            let handler_flow = self.nested(
                raised,
                op,
                FIRST_HANDLER_REGION + handler,
                observer.as_deref_mut(),
            )?;
            flow.absorb(scan, &handler_flow);
        }
        Ok(flow)
    }
}

/// Join a channel state into `target` (unreachable contributes nothing).
fn add_state<S: ForwardScan>(scan: &S, target: &mut Option<S::State>, source: Option<&S::State>) {
    match (target.as_mut(), source) {
        (_, None) => {}
        (None, Some(source)) => *target = Some(source.clone()),
        (Some(target), Some(source)) => *target = scan.join(target, source),
    }
}

/// Whether `op` ends its region by falling off it normally: a yield of an
/// `if` or `match` arm, a `try` part, a `comptime if` arm, or an elif's
/// condition.
fn normal_terminator(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<YieldOp>(op, ctx)
        || Operation::is_op::<TryYieldOp>(op, ctx)
        || Operation::is_op::<ComptimeYieldOp>(op, ctx)
        || Operation::is_op::<IfElifCondYieldOp>(op, ctx)
}

/// Whether `op` leaves to its node's frame, and to which set: `Some(true)`
/// for its resume set (a `continue`, a `comptime_for_continue`, a
/// `match_next`), `Some(false)` for its leave set (a `break`, a
/// `comptime_for_break`, a `match_complete`).
fn frame_exit(ctx: &Context, op: Ptr<Operation>) -> Option<bool> {
    if Operation::is_op::<ContinueOp>(op, ctx)
        || Operation::is_op::<ComptimeForContinueOp>(op, ctx)
        || Operation::is_op::<MatchNextOp>(op, ctx)
    {
        Some(true)
    } else if Operation::is_op::<BreakOp>(op, ctx)
        || Operation::is_op::<ComptimeForBreakOp>(op, ctx)
        || Operation::is_op::<MatchCompleteOp>(op, ctx)
    {
        Some(false)
    } else {
        None
    }
}
