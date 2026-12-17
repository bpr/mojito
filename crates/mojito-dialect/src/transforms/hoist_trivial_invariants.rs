//! `hoist-trivial-invariants`: upstream's `HoistTrivialInvariants`
//! (`lib/Transforms/HoistTrivialInvariants.cpp`), which the function
//! pipeline `AutomaticInline` nests runs after its first `CSEPass`.
//!
//! The walk visits a function's regions outside in. For each region of an
//! `hlcf.loop`, an `hlcf.if`, or a `lit.try`, each op directly in the region
//! that is pure and holds no region, and whose operands are all defined
//! outside the op holding the region, is moved to the earliest point its
//! operands allow: just after the definition of the operand every other
//! operand's definition dominates, or to the start of the block whose
//! argument that operand is, or to the function's entry when it has no
//! operand. A `pop.stack_allocation` allocates and a `pop.load` reads, so
//! neither moves; a `kgen.struct.gep` or `pop.pointer.bitcast` is pure and
//! moves. An op moved out of an inner region is not visited again for the
//! region it lands in, as upstream's pre-order walk has passed it; one moved
//! out first is an operand defined outside for those after it, so a chain
//! of invariants moves together.
//!
//! An op is pure when its effects ([`op_effects`]) are none and it cannot
//! trap, as `isPure` also asks an op to be speculatable: a division or
//! remainder, an LLVM intrinsic, or an element or lane access the backend
//! bounds-checks is not moved, since moving it out of an arm not taken, or
//! out of a loop that never runs, would trap where the program does not.
//!
//! A raising call's value results are those of MIR's call, which the
//! `hlcf.if` on its raise flag decides, so nothing moves to a point between
//! the two, where the exported call's results would be read undefined. MIR
//! names no register for the flag itself, so nothing reading it moves.
//!
//! As MIR's pass of the name does, an op moves only when its one result is
//! of a register-passable trivial type ([`TrivialTypes`]) or a `!lit.ref`,
//! as `cse` merges only such a result. The walk is MIR's pass's, so the two
//! leave the same program.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::utils::table::HMap;
use pliron::value::Value;

use mojito_common::timing;

use super::callees::Callees;
use super::trivial_types::TrivialTypes;
use crate::effects::op_effects;
use crate::hlcf::ops::{IfOp, LoopOp};
use crate::kgen::call::RaiseEdgeInterface;
use crate::lit::ops::TryOp;
use crate::lit::types::RefType;
use crate::rewriter::{arguments, operands, region_block, region_blocks, results, terminator};
use crate::types::read;

/// The pass's name, upstream's flag spelling.
pub const PASS_NAME: &str = "hoist-trivial-invariants";

/// `hoist-trivial-invariants` over one function op of a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct HoistTrivialInvariantsPass;

impl Pass for HoistTrivialInvariantsPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = op.deref(ctx).get_parent_op(ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a function of a `builtin.module`"
            );
        };
        let types = analyses.get_analysis::<TrivialTypes>(module, ctx)?;
        let mut walk = Walk {
            types: &types,
            points: HMap::default(),
            scope: Vec::new(),
            fresh: 0,
            hoisted: 0,
        };
        walk.block(ctx, region_block(ctx, op, 0), 0, false)?;
        timing::count("hoisted_instructions", walk.hoisted);
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(walk.hoisted > 0);
        result.set_preserved::<TrivialTypes>();
        result.set_preserved::<Callees>();
        Ok(result)
    }
}

/// Where a value is defined on the walk's path: the depth of the region
/// holding its definition (the function's body is 0), then the definition's
/// order within that region's block.
///
/// Every definition on the path dominates the walk's position, and of two,
/// the deeper one, or the later at one depth, is dominated by the other, so
/// the greatest point of an op's operands is the earliest one it may move
/// to.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Point {
    depth: usize,
    /// `[0]` is the block's start, where its arguments are defined; an op
    /// of the block in its original order is `[n]` from 1; one moved there
    /// just after the point `key` is `key` followed by a number greater than
    /// any before it, so it orders after that point, after what moved there
    /// before it, and before the next op.
    key: Vec<u32>,
}

/// An op moved out of its region, on its way to the block at the point it
/// lands after.
struct Hoisted {
    point: Point,
    op: Ptr<Operation>,
}

/// The walk's state.
struct Walk<'a> {
    types: &'a TrivialTypes,
    /// Where each value defined on the walk's path is defined.
    points: HMap<Value, Point>,
    /// The values added to `points`, in order, so a region's own are removed
    /// when the walk leaves it.
    scope: Vec<Value>,
    /// The last number a moved op's point was given.
    fresh: u32,
    /// How many ops moved.
    hoisted: u64,
}

impl Walk<'_> {
    /// Walk `block`, a region's one block at `depth`: move each invariant op
    /// out when `hoists` (the region is one upstream hoists from), walk each
    /// op's regions, and put each op moved out of them that lands in this
    /// block in place. Returns the moved ops that land in an enclosing
    /// block.
    fn block(
        &mut self,
        ctx: &Context,
        block: Ptr<BasicBlock>,
        depth: usize,
        hoists: bool,
    ) -> Result<Vec<Hoisted>> {
        let mark = self.scope.len();
        for argument in arguments(ctx, block) {
            self.define(
                argument,
                Point {
                    depth,
                    key: vec![0],
                },
            );
        }
        let term = terminator(ctx, block);
        let mut keys: Vec<Vec<u32>> = Vec::new();
        let mut placed: Vec<Ptr<Operation>> = Vec::new();
        let mut undecided: HMap<Value, Vec<Value>> = HMap::default();
        let mut outward = Vec::new();
        let mut ordinal = 0;
        let mut next = block.deref(ctx).get_head();
        while let Some(op) = next.filter(|op| *op != term) {
            next = op.deref(ctx).get_next();
            if hoists && let Some((result, point)) = self.invariant(ctx, op, depth)? {
                op.unlink(ctx);
                self.fresh += 1;
                let mut key = point.key;
                key.push(self.fresh);
                let point = Point {
                    depth: point.depth,
                    key,
                };
                self.define(result, point.clone());
                self.hoisted += 1;
                outward.push(Hoisted { point, op });
                continue;
            }
            ordinal += 1;
            let arrived = self.regions(ctx, op, depth)?;
            let mut defined = results(ctx, op);
            if raises(ctx, op) {
                let flag = defined.remove(0);
                undecided.insert(flag, std::mem::take(&mut defined));
            } else if Operation::is_op::<IfOp>(op, ctx)
                && let Some(decided) = undecided.remove(&op.deref(ctx).get_operand(0))
            {
                defined.extend(decided);
            }
            for result in defined {
                self.define(
                    result,
                    Point {
                        depth,
                        key: vec![ordinal],
                    },
                );
            }
            keys.push(vec![ordinal]);
            placed.push(op);
            for hoisted in arrived {
                if hoisted.point.depth == depth {
                    let at = keys.partition_point(|key| *key < hoisted.point.key);
                    hoisted.op.insert_before(ctx, placed[at]);
                    keys.insert(at, hoisted.point.key);
                    placed.insert(at, hoisted.op);
                } else {
                    outward.push(hoisted);
                }
            }
        }
        for value in self.scope.drain(mark..) {
            self.points.remove(&value);
        }
        Ok(outward)
    }

    /// Walk each region of `op`, at `depth`, one deeper; returns what moved
    /// out of them.
    fn regions(&mut self, ctx: &Context, op: Ptr<Operation>, depth: usize) -> Result<Vec<Hoisted>> {
        let hoists = Operation::is_op::<LoopOp>(op, ctx)
            || Operation::is_op::<IfOp>(op, ctx)
            || Operation::is_op::<TryOp>(op, ctx);
        let mut arrived = Vec::new();
        for block in region_blocks(ctx, op) {
            arrived.extend(self.block(ctx, block, depth + 1, hoists)?);
        }
        Ok(arrived)
    }

    /// The result of `op`, directly in a region at `depth`, and the point it
    /// may move to, when it is invariant there: pure, its result one
    /// register-like value, and each operand defined on the walk's path
    /// outside the region's holder.
    fn invariant(
        &self,
        ctx: &Context,
        op: Ptr<Operation>,
        depth: usize,
    ) -> Result<Option<(Value, Point)>> {
        if op.deref(ctx).num_regions() > 0 || !op_effects(ctx, op).speculatable() {
            return Ok(None);
        }
        let [result] = results(ctx, op)[..] else {
            return Ok(None);
        };
        let ty = result.get_type(ctx);
        if read::<RefType>(ctx, ty).is_none() && !self.types.copy_is_identity(ctx, ty)? {
            return Ok(None);
        }
        let mut point = Point {
            depth: 0,
            key: vec![0],
        };
        for operand in operands(ctx, op) {
            let Some(defined) = self.points.get(&operand) else {
                return Ok(None);
            };
            if defined.depth >= depth {
                return Ok(None);
            }
            if *defined > point {
                point = defined.clone();
            }
        }
        Ok(Some((result, point)))
    }

    /// Record that `value` is defined at `point` on the walk's path.
    fn define(&mut self, value: Value, point: Point) {
        if self.points.insert(value, point).is_none() {
            self.scope.push(value);
        }
    }
}

/// Whether `op` is a call that raises, its first result its raise flag.
fn raises(ctx: &Context, op: Ptr<Operation>) -> bool {
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()).is_some_and(|call| call.raises(ctx))
}
