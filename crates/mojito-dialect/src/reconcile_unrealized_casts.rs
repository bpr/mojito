//! `reconcile-unrealized-casts`, MLIR's pass of that name over
//! [`UnrealizedConversionCastOp`], upstream's `LowerToLLVMPipeline`'s last
//! step.
//!
//! The pass collects every cast under the op it runs on and reconciles
//! them as MLIR's `reconcileUnrealizedCasts` does: bottom to top, a cast
//! no value reads is erased, and a cast whose output types are the input
//! types of a cast up its chain (itself included) is replaced by that
//! cast's inputs. A cast that survives is refused by name, where MLIR
//! leaves it for LLVM translation to reject.

use std::collections::HashSet;

use pliron::context::{Context, Ptr};
use pliron::graph::walkers::{
    IRNode, WALKCONFIG_PREORDER_FORWARD, uninterruptible::immutable::walk_op,
};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::irfmt::printers::list_with_sep;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::printable::{ListSeparator, Printable};
use pliron::result::Result;

use crate::mojito::cast::UnrealizedConversionCastOp;

/// The pass's name, MLIR's.
pub const PASS_NAME: &str = "reconcile-unrealized-casts";

/// `reconcile-unrealized-casts`: reconcile every cast nested in the op it
/// runs on, then refuse the first that survives.
#[derive(Debug, Default, Clone, Copy)]
pub struct ReconcileUnrealizedCastsPass;

impl Pass for ReconcileUnrealizedCastsPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let casts = nested_casts(ctx, op);
        let count = casts.len();
        let remaining = reconcile_unrealized_casts(ctx, casts);
        if let Some(cast) = remaining.first() {
            return input_err!(
                cast.loc(ctx),
                "`mojito.unrealized_conversion_cast` from ({}) to ({}) survives `{PASS_NAME}`: no cast up its chain takes its output types",
                list_with_sep(&cast.input_types(ctx), ListSeparator::CharSpace(',')).disp(ctx),
                list_with_sep(&cast.output_types(ctx), ListSeparator::CharSpace(',')).disp(ctx)
            );
        }
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(count != remaining.len());
        Ok(result)
    }
}

/// Reconcile `casts` as MLIR's `reconcileUnrealizedCasts` does, and return
/// the ones that survive, in their given order.
///
/// A worklist, seeded with `casts` and processed last first, erases a cast
/// no value reads, and replaces a cast's outputs with the inputs of the
/// nearest cast up its chain whose input types are its output types: the
/// cast itself when its input and output types agree, else the cast that
/// defines all its inputs in order, and so on up. Each erased cast queues
/// the casts that define its inputs, which may have lost their last read.
pub fn reconcile_unrealized_casts(
    ctx: &mut Context,
    casts: Vec<UnrealizedConversionCastOp>,
) -> Vec<UnrealizedConversionCastOp> {
    let mut worklist = Worklist::default();
    for cast in &casts {
        worklist.insert(*cast);
    }
    let mut erased = HashSet::new();
    while let Some(cast) = worklist.pop() {
        let op = cast.get_operation();
        let replacement = if op.deref(ctx).has_use() {
            let outputs = cast.output_types(ctx);
            let Some(source) = std::iter::successors(Some(cast), |next| input_cast(ctx, *next))
                .find(|next| next.input_types(ctx) == outputs)
            else {
                continue;
            };
            Some(source.inputs(ctx))
        } else {
            None
        };
        for input in cast.inputs(ctx) {
            if let Some(defining) = input
                .defining_op()
                .and_then(|defining| Operation::get_op::<UnrealizedConversionCastOp>(defining, ctx))
            {
                worklist.insert(defining);
            }
        }
        if let Some(inputs) = replacement {
            for (output, input) in cast.outputs(ctx).iter().zip(&inputs) {
                output.replace_all_uses_with(ctx, input);
            }
        }
        erased.insert(op);
        Operation::erase(op, ctx);
    }
    casts
        .into_iter()
        .filter(|cast| !erased.contains(&cast.get_operation()))
        .collect()
}

/// A worklist that holds each cast once, as MLIR's `SetVector` does.
#[derive(Default)]
struct Worklist {
    order: Vec<UnrealizedConversionCastOp>,
    queued: HashSet<Ptr<Operation>>,
}

impl Worklist {
    fn insert(&mut self, cast: UnrealizedConversionCastOp) {
        if self.queued.insert(cast.get_operation()) {
            self.order.push(cast);
        }
    }

    fn pop(&mut self) -> Option<UnrealizedConversionCastOp> {
        let cast = self.order.pop()?;
        self.queued.remove(&cast.get_operation());
        Some(cast)
    }
}

/// Every cast nested in `root`, in a forward preorder walk.
fn nested_casts(ctx: &Context, root: Ptr<Operation>) -> Vec<UnrealizedConversionCastOp> {
    let mut casts = Vec::new();
    walk_op(
        ctx,
        &mut casts,
        &WALKCONFIG_PREORDER_FORWARD,
        root,
        |ctx, casts, node| {
            if let IRNode::Operation(op) = node
                && let Some(cast) = Operation::get_op::<UnrealizedConversionCastOp>(op, ctx)
            {
                casts.push(cast);
            }
        },
    );
    casts
}

/// The cast that defines all of `cast`'s inputs, in order, if one does.
fn input_cast(
    ctx: &Context,
    cast: UnrealizedConversionCastOp,
) -> Option<UnrealizedConversionCastOp> {
    let inputs = cast.inputs(ctx);
    let defining = inputs.first()?.defining_op()?;
    let source = Operation::get_op::<UnrealizedConversionCastOp>(defining, ctx)?;
    (source.outputs(ctx) == inputs).then_some(source)
}

#[cfg(test)]
mod tests;
