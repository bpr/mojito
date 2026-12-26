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
//! its last op its terminator. An observer is also handed each region op
//! the walk enters and each block it reaches, and a scan applies a region
//! op's own effects where its regions' normal flow leaves it
//! ([`ForwardScan::leave_op`]): the hooks drop elaboration's register-loan
//! facts read ([`super::register_loans`]).
//!
//! The backward walk ([`walk_backward`]) is `DestructorInsertion`'s shape over
//! the same regions: a terminator leaving a region op reads the set its frame
//! holds for it, a loop is dry-run until its continue set is stable and then
//! replayed once, and a `lit.try` walks its handlers and `else` before its
//! body, a raise naming it keeping live what the handler it enters reads. A
//! scan is also handed what drop elaboration's liveness reads
//! ([`super::destructors`]): a terminator's own reads, a `lit.try` part's
//! entry, a loop body's entry, a region op's defines and uses, and a region's
//! arguments; and a recorder each block's live-in and live-out. A `lit.try`'s
//! stub `else`, which stands for none, is not walked: the body continues to
//! the `try`'s live-out.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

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
    /// Apply the effects of the region op `op` to the state its regions'
    /// normal flow leaves it with.
    fn leave_op(&self, _state: &mut Self::State, _op: Ptr<Operation>) {}
    /// Apply what the region op `op` does to its own operands, before its
    /// regions are entered.
    fn enter_op(&self, _state: &mut Self::State, _op: Ptr<Operation>) {}
    /// Define the arguments of `block`, as each entry of it does.
    fn enter_block(&self, _state: &mut Self::State, _block: Ptr<BasicBlock>) {}
    /// Apply what the terminator `op` does to its operands.
    fn terminate(&self, _state: &mut Self::State, _op: Ptr<Operation>) {}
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
/// transfers, every region op it enters, and every block it reaches, each
/// exactly once.
pub trait ForwardObserver<T> {
    /// An op the walk transfers, with the state reaching it.
    fn op(&mut self, state: &T, op: Ptr<Operation>) -> Result<(), OwnershipError>;
    /// A region op the walk enters, with the state reaching it.
    fn region_op(&mut self, _state: &T, _op: Ptr<Operation>) -> Result<(), OwnershipError> {
        Ok(())
    }
    /// A block's terminator, with the state reaching it.
    fn terminator(&mut self, _state: &T, _op: Ptr<Operation>) -> Result<(), OwnershipError> {
        Ok(())
    }
    /// A block the walk reaches, with its entry state and the state at
    /// its terminator (`None` when that is unreachable).
    fn block(&mut self, _entry: &T, _end: Option<&T>, _block: Ptr<BasicBlock>) {}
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

/// A backward analysis the walk carries through regions.
pub trait BackwardScan {
    /// The facts live at one program point; `Default` is nothing live.
    type State: Clone + PartialEq + Default;
    /// Add `other`'s facts to `state`.
    fn join(&self, state: &mut Self::State, other: &Self::State);
    /// Undo `op`: kill what it defines, then add what it uses (a region op
    /// the walk enters is walked instead).
    fn transfer(&self, state: &mut Self::State, op: Ptr<Operation>);
    /// Add to `live`, the state live after the terminator `terminator`,
    /// what the terminator itself reads.
    fn terminate(&self, _live: &mut Self::State, _terminator: Ptr<Operation>) {}
    /// `live`, the live-in of the `lit.try` part `part`, as the `try` sees
    /// it at the part's entry.
    fn enter(&self, _live: &mut Self::State, _part: Ptr<BasicBlock>) {}
    /// `live`, a loop body's live-in in a dry run, as the loop's entry sees
    /// it: `checkLoopOp` counts the continue point reached even when no
    /// path through the body leaves the loop.
    fn loop_entry(&self, _live: &mut Self::State) {}
    /// Whether a path to an exit reaches `live`, upstream's sentinel slot 0.
    /// A loop's continue set is a placeholder until one does. A scan without
    /// the sentinel has no placeholder.
    fn reached(&self, _live: &Self::State) -> bool {
        true
    }
    /// Kill in `live`, the state live after the region op `op`, what the op
    /// defines once its regions are done: its results, and a raising
    /// call's results at its raise-edge `hlcf.if`, so no region sees them.
    fn op_defines(&self, _live: &mut Self::State, _op: Ptr<Operation>) {}
    /// Add to `live`, the region op `op`'s live-in, what the op itself
    /// uses: a loop's operands.
    fn op_uses(&self, _live: &mut Self::State, _op: Ptr<Operation>) {}
    /// Kill in `live`, a region's live-in, the arguments `args` its entry
    /// defines, as upstream's `ValueSet` numbers a region's block
    /// arguments.
    fn region_args(&self, _live: &mut Self::State, _args: &[Value]) {}
}

/// What a backward walk reports on its final replay, each event once. A
/// closure over `(op, state)` records the ops alone.
pub trait BackwardRecorder<T> {
    /// An op with the state live just before it; a region op is reported
    /// once its regions are walked.
    fn op(&mut self, op: Ptr<Operation>, live: &T);
    /// A block with the states live entering it and after its terminator.
    fn block(&mut self, _block: Ptr<BasicBlock>, _live: BlockLiveness<'_, T>) {}
}

/// The states live around one block, as [`BackwardRecorder::block`]
/// reports them.
pub struct BlockLiveness<'a, T> {
    pub live_in: &'a T,
    pub live_out: &'a T,
}

impl<T, F: FnMut(Ptr<Operation>, &T)> BackwardRecorder<T> for F {
    fn op(&mut self, op: Ptr<Operation>, live: &T) {
        self(op, live);
    }
}

/// Walk a function body, its entry block `block`, backward from its exits,
/// handing `recorder` each op with the state live just before it exactly
/// once, and returning the body's live-in. A raise naming a `lit.try`
/// keeps live what its handler reads, and a return or a raise out of the
/// function nothing.
pub fn walk_backward<S, R>(
    ctx: &Context,
    scan: &S,
    block: Ptr<BasicBlock>,
    recorder: &mut R,
) -> S::State
where
    S: BackwardScan,
    R: BackwardRecorder<S::State>,
{
    let mut walk = BackWalk {
        ctx,
        scan,
        frames: Vec::new(),
        enclosing_continue_unknown: false,
    };
    walk.region(block, &S::State::default(), Some(recorder))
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

/// Whether `op` leaves to its node's frame, and to which set: `Some(true)`
/// for its resume set (a `continue`, a `comptime_for_continue`, a
/// `match_next`), `Some(false)` for its leave set (a `break`, a
/// `comptime_for_break`, a `match_complete`).
pub fn frame_exit(ctx: &Context, op: Ptr<Operation>) -> Option<bool> {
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

/// Whether `op` ends its region by falling off it normally: a yield of an
/// `if` or `match` arm, a `try` part, a `comptime if` arm, or an elif's
/// condition.
pub fn normal_terminator(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<YieldOp>(op, ctx)
        || Operation::is_op::<TryYieldOp>(op, ctx)
        || Operation::is_op::<ComptimeYieldOp>(op, ctx)
        || Operation::is_op::<IfElifCondYieldOp>(op, ctx)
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
        mut observer: Option<&mut O>,
    ) -> Result<Flow<S::State>, OwnershipError> {
        let Some(mut entry) = entry else {
            return Ok(Flow::unreachable());
        };
        self.scan.enter_block(&mut entry, block);
        let ctx = self.ctx;
        let mut flow = Flow::unreachable();
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        let Some((&terminator, body)) = ops.split_last() else {
            return Ok(flow);
        };
        let observed_entry = observer.is_some().then(|| entry.clone());
        let end = self.block(entry, body, &mut flow, observer.as_deref_mut())?;
        if let (Some(observer), Some(entry)) = (observer, &observed_entry) {
            observer.block(entry, end.as_ref(), block);
            if let Some(end) = &end {
                observer.terminator(end, terminator)?;
            }
        }
        let Some(mut state) = end else {
            return Ok(flow);
        };
        let scan = self.scan;
        scan.terminate(&mut state, terminator);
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
                if let Some(observer) = observer.as_deref_mut() {
                    observer.region_op(&state, op)?;
                }
                self.scan.enter_op(&mut state, op);
                let nested = self.region_op(state, op, observer.as_deref_mut())?;
                flow.absorb_abnormal(self.scan, &nested);
                current = nested.normal.map(|mut state| {
                    self.scan.leave_op(&mut state, op);
                    state
                });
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
    /// which passes the body's on. A `try` still holding its `finally` is
    /// refused: `lower-semantic-cf` copies it first, as upstream's
    /// `LowerSemanticCF` runs ahead of `CheckLifetimes`.
    fn try_op<O: ForwardObserver<S::State>>(
        &mut self,
        entry: S::State,
        op: Ptr<Operation>,
        mut observer: Option<&mut O>,
    ) -> Result<Flow<S::State>, OwnershipError> {
        if Operation::get_op::<TryOp>(op, self.ctx).is_some_and(|op| op.has_finally(self.ctx)) {
            return Err(OwnershipError::InvalidInput(
                "a `lit.try` still holds its `finally`, which `lower-semantic-cf` copies \
                 before `check-lifetimes` runs"
                    .to_string(),
            ));
        }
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

/// A frame of the backward walk: the states live where the terminators
/// leaving to `node` go.
struct BackFrame<T> {
    node: Ptr<Operation>,
    /// A loop's break set; a `match` case's complete set.
    leave: T,
    /// A loop's continue set; a `match` case's next set.
    resume: T,
    /// A `lit.try`'s handlers' live-ins, by the index a raise names.
    handlers: Vec<T>,
}

/// One backward walk: the frames of the region ops enclosing the region
/// being walked, a `lit.try` body's frame holding the live-in of each of
/// its handlers.
struct BackWalk<'a, S: BackwardScan> {
    ctx: &'a Context,
    scan: &'a S,
    frames: Vec<BackFrame<S::State>>,
    /// Whether some enclosing loop's continue set is still the unreached
    /// placeholder its dry runs start from, upstream's
    /// `enclosingContinueSetUnknown`. A set walked in this state can be
    /// unreached only because it leads to that placeholder, and the enclosing
    /// loop walks it again.
    enclosing_continue_unknown: bool,
}

impl<S: BackwardScan> BackWalk<'_, S> {
    /// Walk one region, its block `block`, from its terminator back, `exit`
    /// the state its normal terminator continues to, returning its live-in.
    fn region<R: BackwardRecorder<S::State>>(
        &mut self,
        block: Ptr<BasicBlock>,
        exit: &S::State,
        mut recorder: Option<&mut R>,
    ) -> S::State {
        let ctx = self.ctx;
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        let Some((&terminator, body)) = ops.split_last() else {
            return exit.clone();
        };
        let out = self.live_out(terminator, exit);
        let mut live = out.clone();
        self.scan.terminate(&mut live, terminator);
        for &op in body.iter().rev() {
            if region_op(ctx, op) {
                self.scan.op_defines(&mut live, op);
                live = self.op(op, &live, recorder.as_deref_mut());
                self.scan.op_uses(&mut live, op);
            } else {
                self.scan.transfer(&mut live, op);
            }
            if let Some(recorder) = recorder.as_deref_mut() {
                recorder.op(op, &live);
            }
        }
        if let Some(recorder) = recorder {
            recorder.block(
                block,
                BlockLiveness {
                    live_in: &live,
                    live_out: &out,
                },
            );
        }
        live
    }

    /// The state live after `terminator`: `exit` after a normal
    /// terminator, nothing after a return, a raise out of the function, or
    /// `hlcf.unreachable`, the live-in of the handler a `lit.try_raise`
    /// enters, and the set of the frame a frame exit leaves to.
    fn live_out(&self, terminator: Ptr<Operation>, exit: &S::State) -> S::State {
        let ctx = self.ctx;
        if normal_terminator(ctx, terminator) {
            return exit.clone();
        }
        if let Some(raise) = Operation::get_op::<TryRaiseOp>(terminator, ctx) {
            let (Some(found), Some(handler)) = (raise.matching_try(ctx), raise.handler(ctx)) else {
                return S::State::default();
            };
            let node = found.get_operation();
            return self
                .frame(node)
                .zip(usize::try_from(handler).ok())
                .and_then(|(frame, handler)| frame.handlers.get(handler))
                .cloned()
                .unwrap_or_default();
        }
        if let Some(resume) = frame_exit(ctx, terminator)
            && let Some(frame) = parent_node(ctx, terminator).and_then(|node| self.frame(node))
        {
            return if resume {
                frame.resume.clone()
            } else {
                frame.leave.clone()
            };
        }
        S::State::default()
    }

    /// The innermost frame of `node`.
    fn frame(&self, node: Ptr<Operation>) -> Option<&BackFrame<S::State>> {
        self.frames.iter().rev().find(|frame| frame.node == node)
    }

    /// The live-in of the region op `op` whose live-out is `exit`.
    ///
    /// - An `hlcf.if` (`checkIfOp`): the else arm (region 1) from `exit`,
    ///   then each elif in reverse, its arm (2k + 1) from `exit` and its
    ///   condition (2k) from the join of that arm's live-in and the rest's;
    ///   the then arm's (region 0) live-in joins the rest's.
    /// - An `hlcf.comptime_if` (`checkIfLikeOp`): the join of every arm's.
    /// - An `hlcf.loop` or `hlcf.comptime_for`: see [`Self::looped`].
    /// - An `hlcf.match` (`checkMatchOp`): the else region (0) from `exit`,
    ///   outside this match's frame, then each case in reverse under a
    ///   frame whose next set is the following case's live-in and whose
    ///   complete set is `exit`.
    /// - A `lit.try`: see [`Self::tried`].
    fn op<R: BackwardRecorder<S::State>>(
        &mut self,
        op: Ptr<Operation>,
        exit: &S::State,
        mut recorder: Option<&mut R>,
    ) -> S::State {
        let ctx = self.ctx;
        let block = |index| region_block(ctx, op, index);
        if let Some(if_op) = Operation::get_op::<IfOp>(op, ctx) {
            let mut rest = self.region(block(1), exit, recorder.as_deref_mut());
            self.scan.region_args(&mut rest, &arguments(ctx, block(1)));
            for elif in (1..=if_op.elifs(ctx)).rev() {
                let arm = self.region(block(2 * elif + 1), exit, recorder.as_deref_mut());
                self.scan.join(&mut rest, &arm);
                rest = self.region(block(2 * elif), &rest, recorder.as_deref_mut());
            }
            let mut live = self.region(block(0), exit, recorder);
            self.scan.join(&mut live, &rest);
            return live;
        }
        if Operation::is_op::<TryOp>(op, ctx) {
            return self.tried(op, exit, recorder);
        }
        if Operation::is_op::<LoopOp>(op, ctx) || Operation::is_op::<ComptimeForOp>(op, ctx) {
            return self.looped(op, exit, recorder);
        }
        if Operation::is_op::<MatchOp>(op, ctx) {
            let mut next = self.region(block(0), exit, recorder.as_deref_mut());
            self.scan.region_args(&mut next, &arguments(ctx, block(0)));
            for case in (1..op.deref(ctx).num_regions()).rev() {
                self.frames.push(BackFrame {
                    node: op,
                    leave: exit.clone(),
                    resume: next,
                    handlers: Vec::new(),
                });
                next = self.region(block(case), &S::State::default(), recorder.as_deref_mut());
                self.scan
                    .region_args(&mut next, &arguments(ctx, block(case)));
                self.frames.pop();
            }
            return next;
        }
        let mut live = S::State::default();
        for index in 0..op.deref(ctx).num_regions() {
            let arm = self.region(block(index), exit, recorder.as_deref_mut());
            self.scan.join(&mut live, &arm);
        }
        live
    }

    /// The live-in of an `hlcf.loop` or an `hlcf.comptime_for` whose
    /// live-out is `exit`, as `checkLoopOp` walks it: the body (region 0)
    /// is dry-run under a frame whose break set is `exit` and whose
    /// continue set starts empty, until the continue set (the body's
    /// live-in, less the arguments its entry defines) is stable, then
    /// replayed once for `recorder`. The body's entry counts as reached
    /// ([`BackwardScan::loop_entry`]) only once every enclosing continue set
    /// is known: before, it would join as a path that uses nothing and so
    /// destroys every value whole.
    fn looped<R: BackwardRecorder<S::State>>(
        &mut self,
        op: Ptr<Operation>,
        exit: &S::State,
        recorder: Option<&mut R>,
    ) -> S::State {
        let args = arguments(self.ctx, region_block(self.ctx, op, 0));
        let mut resume = S::State::default();
        let enclosing_unknown = self.enclosing_continue_unknown;
        loop {
            self.enclosing_continue_unknown = enclosing_unknown || !self.scan.reached(&resume);
            let mut next = self.framed(op, exit, resume.clone(), None::<&mut R>);
            self.scan.region_args(&mut next, &args);
            if !enclosing_unknown {
                self.scan.loop_entry(&mut next);
            }
            self.scan.join(&mut next, &resume);
            if next == resume {
                break;
            }
            resume = next;
        }
        if recorder.is_some() {
            self.framed(op, exit, resume.clone(), recorder);
        }
        self.enclosing_continue_unknown = enclosing_unknown;
        resume
    }

    /// Walk the body of the loop `op` under a frame whose break set is
    /// `exit` and whose continue set is `resume`.
    fn framed<R: BackwardRecorder<S::State>>(
        &mut self,
        op: Ptr<Operation>,
        exit: &S::State,
        resume: S::State,
        recorder: Option<&mut R>,
    ) -> S::State {
        self.frames.push(BackFrame {
            node: op,
            leave: exit.clone(),
            resume,
            handlers: Vec::new(),
        });
        let live = self.region(
            region_block(self.ctx, op, 0),
            &S::State::default(),
            recorder,
        );
        self.frames.pop();
        live
    }

    /// The live-in of the `lit.try` `op` whose live-out is `exit`, as
    /// `checkTryOp` walks it: each handler and a real `else` from `exit`,
    /// then the body from the `else`'s live-in (or `exit`, past upstream's
    /// stub) under a frame holding each handler's live-in, which a raise
    /// entering it keeps live.
    fn tried<R: BackwardRecorder<S::State>>(
        &mut self,
        op: Ptr<Operation>,
        exit: &S::State,
        mut recorder: Option<&mut R>,
    ) -> S::State {
        let ctx = self.ctx;
        let regions = op.deref(ctx).num_regions();
        let mut handlers = Vec::new();
        for index in FIRST_HANDLER_REGION..regions {
            let block = region_block(ctx, op, index);
            let mut live = self.region(block, exit, recorder.as_deref_mut());
            self.scan.region_args(&mut live, &arguments(ctx, block));
            self.scan.enter(&mut live, block);
            handlers.push(live);
        }
        let stub = Operation::get_op::<TryOp>(op, ctx).is_some_and(|op| op.has_stub_else(ctx));
        let else_in = (!stub).then(|| {
            let else_block = region_block(ctx, op, ELSE_REGION);
            let mut live = self.region(else_block, exit, recorder.as_deref_mut());
            self.scan
                .region_args(&mut live, &arguments(ctx, else_block));
            self.scan.enter(&mut live, else_block);
            live
        });
        self.frames.push(BackFrame {
            node: op,
            leave: S::State::default(),
            resume: S::State::default(),
            handlers,
        });
        let body = region_block(ctx, op, TRY_REGION);
        let mut live = self.region(body, else_in.as_ref().unwrap_or(exit), recorder);
        self.frames.pop();
        self.scan.enter(&mut live, body);
        live
    }
}

/// The arguments of `block`, which its region's entry defines.
fn arguments(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<Value> {
    block.deref(ctx).arguments().collect()
}

/// Join a channel state into `target` (unreachable contributes nothing).
fn add_state<S: ForwardScan>(scan: &S, target: &mut Option<S::State>, source: Option<&S::State>) {
    match (target.as_mut(), source) {
        (_, None) => {}
        (None, Some(source)) => *target = Some(source.clone()),
        (Some(target), Some(source)) => *target = scan.join(target, source),
    }
}
