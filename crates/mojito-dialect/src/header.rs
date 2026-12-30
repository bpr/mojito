//! What a generator says outside its region: the part of a callee an
//! elaboration reads before it clones the callee's body.
//!
//! Upstream's symbol table finds a callee's `kgen.generator` and reads its
//! attributes and its signature. A package's is found so before its region
//! is there, since MLIR's bytecode reader loads an isolated op's region
//! only when it is materialized. A [`GeneratorHeader`] is that part, read
//! off the op: the program's own, or the one the package's context holds
//! ([`crate::package::PackageBodies::header`]) before the program clones it.

use std::rc::Rc;

use pliron::builtin::op_interfaces::IsTerminatorInterface;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::op_cast;
use pliron::operation::Operation;

use crate::export::{body_removals, ordered_regions};
use crate::kgen::ops::GeneratorOp;
use crate::kgen::param::binder::ParamId;
use crate::lit::ops::{ELSE_REGION, TryOp};

/// A generator's removals and parameter count, without its region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratorHeader {
    /// How many run-time parameters its entry block takes.
    pub n_params: usize,
    /// The compile-time parameters `remove-unused-params` removed.
    pub removed_params: Rc<[ParamId]>,
    /// The arguments `remove-unused-params` removed, by slot.
    pub removed_args: Rc<[u32]>,
}

impl GeneratorHeader {
    /// The header of the function op `op`; `None` when it is no
    /// `kgen.generator`, a declaration without a body.
    pub fn of(ctx: &Context, op: Ptr<Operation>) -> Option<Self> {
        let generator = Operation::get_op::<GeneratorOp>(op, ctx)?;
        let (removed_args, removed_params) = body_removals(ctx, op);
        Some(Self {
            n_params: generator.body(ctx).deref(ctx).arguments().count(),
            removed_params: removed_params.into(),
            removed_args: removed_args.into(),
        })
    }
}

/// The ops and the blocks of the function op `function`'s body, at any
/// depth.
///
/// Terminators are not counted, nor the `else` a `lit.try` does not have.
pub fn body_size(ctx: &Context, function: Ptr<Operation>) -> (usize, usize) {
    let stub = Operation::get_op::<TryOp>(function, ctx)
        .filter(|op| op.has_stub_else(ctx))
        .map(|_| function.deref(ctx).get_region(ELSE_REGION));
    let (mut ops, mut blocks) = (0, 0);
    for region in ordered_regions(ctx, function) {
        if Some(region) == stub {
            continue;
        }
        for block in region.deref(ctx).iter(ctx) {
            blocks += 1;
            for op in block.deref(ctx).iter(ctx) {
                let dynamic = Operation::get_op_dyn(op, ctx);
                if op_cast::<dyn IsTerminatorInterface>(dynamic.as_ref()).is_some() {
                    continue;
                }
                let (held_ops, held_blocks) = body_size(ctx, op);
                ops += 1 + held_ops;
                blocks += held_blocks;
            }
        }
    }
    (ops, blocks)
}
