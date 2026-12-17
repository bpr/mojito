//! `cse`: MLIR's `CSE`, which upstream nests on each `kgen.generator` in its
//! last pre-elaboration round and on each `kgen.func` after it elaborates.
//!
//! The walk keeps a scoped table of the ops available where it stands. An op
//! free of effects that matches one in the table ([`operation_eq`]: the same
//! op, attributes, operands, and result types) is erased, and the available
//! op's result takes its result's uses. A region sees what is available at
//! its op, and what it makes available ends with it, so sibling regions never
//! share an op. Every region of a function holds one block, whose dominator
//! tree is itself.
//!
//! What an op does is the effects it declares ([`op_effects`]), as MLIR asks
//! `MemoryEffectOpInterface`:
//!
//! - one free of effects matches any available op. It may trap: the one it
//!   matches traps first;
//! - one that only reads ([`would_be_trivially_dead`]) matches only an op of
//!   its own block with no write between the two. One that misses is what the
//!   reads after it match;
//! - an allocation is never merged, and is no write;
//! - a region op does what its regions do, but a `lit.try`, which writes;
//! - any other op may write. A terminator is not counted: it writes nothing
//!   an op after it in its block could read.
//!
//! As MIR's pass of the name does, it merges only a result whose type is
//! register-passable trivial ([`TrivialTypes`]) or a `!lit.ref`. A value of
//! any other type may own what its reader takes, and upstream keeps it in
//! memory. MLIR's pass also erases an op nothing reads, which neither copy
//! does: `canonicalize` runs before each of them.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::irbuild::cloning::IrMapping;
use pliron::irbuild::equivalence::{EqResult, IGNORE_LOC_NAMES, operation_eq, operation_hash};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::utils::table::HMap;

use mojito_common::timing;
use mojito_mir::mir::core::Effects;

use super::callees::Callees;
use super::trivial_types::TrivialTypes;
use crate::effects::{op_effects, would_be_trivially_dead};
use crate::lit::ops::TryOp;
use crate::lit::types::RefType;
use crate::mojito::lifecycle::ValueCopyOp;
use crate::mojito::variant::VariantCopyOp;
use crate::types::read;

/// The pass's name, MLIR's.
pub const PASS_NAME: &str = "cse";

/// `cse` over one function op of a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct CsePass;

impl Pass for CsePass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let module = op.deref(ctx).get_parent_op(ctx);
        let Some(module) = module else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a function of a `builtin.module`"
            );
        };
        let types = analyses.get_analysis::<TrivialTypes>(module, ctx)?;
        let mut table = Table {
            types: &types,
            available: HMap::default(),
            scope: Vec::new(),
            duplicates: Vec::new(),
            writes: 0,
        };
        table.regions(ctx, op)?;
        let duplicates = table.duplicates;
        timing::count("erased_instructions", duplicates.len() as u64);
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(!duplicates.is_empty());
        result.set_preserved::<TrivialTypes>();
        result.set_preserved::<Callees>();
        for duplicate in duplicates {
            Operation::erase(duplicate, ctx);
        }
        Ok(result)
    }
}

/// The scoped table of the ops available where the walk stands.
struct Table<'a> {
    types: &'a TrivialTypes,
    /// The available ops under each [`operation_hash`], the last the
    /// innermost.
    available: HMap<u64, Vec<Available>>,
    /// The hash of each op the walk made available, in order, so a region's
    /// own end with it.
    scope: Vec<u64>,
    /// The ops nothing reads any more, whose results another's replaced.
    duplicates: Vec<Ptr<Operation>>,
    /// How many ops that may write the walk has passed.
    writes: u64,
}

impl Table<'_> {
    /// Walk each region of `op` in a scope of its own.
    fn regions(&mut self, ctx: &Context, op: Ptr<Operation>) -> Result<()> {
        let regions: Vec<_> = op.deref(ctx).regions().collect();
        for region in regions {
            let mark = self.scope.len();
            let blocks: Vec<_> = region.deref(ctx).iter(ctx).collect();
            for block in blocks {
                self.block(ctx, block)?;
            }
            for hash in self.scope.drain(mark..) {
                self.available.get_mut(&hash).and_then(Vec::pop);
            }
        }
        Ok(())
    }

    /// Match or record each op of `block` in order, its regions first, and
    /// count each that may write.
    fn block(&mut self, ctx: &Context, block: Ptr<BasicBlock>) -> Result<()> {
        let mut next = block.deref(ctx).get_head();
        while let Some(op) = next {
            next = op.deref(ctx).get_next();
            if next.is_none() {
                break;
            }
            self.regions(ctx, op)?;
            match self.effect(ctx, op)? {
                Effect::Free => self.match_or_record(ctx, op, None)?,
                Effect::Read => self.match_or_record(ctx, op, Some((block, self.writes)))?,
                Effect::Write => self.writes += 1,
                Effect::Nested => {}
            }
        }
        Ok(())
    }

    /// Give `op`'s uses to an available op that matches it, or make it the
    /// available one; `read` is the block and the write count a read is
    /// recorded at, which a read it matches must share.
    fn match_or_record(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        read: Option<(Ptr<BasicBlock>, u64)>,
    ) -> Result<()> {
        if !self.mergeable(ctx, op)? {
            return Ok(());
        }
        let hash = operation_hash(ctx, op, &IGNORE_LOC_NAMES);
        let available = self.available.entry(hash).or_default();
        let matched = available.iter().rev().find(|available| {
            operation_eq(
                ctx,
                &mut IrMapping::default(),
                available.op,
                op,
                &IGNORE_LOC_NAMES,
            ) == EqResult::Eq
        });
        match matched {
            Some(matched) if matched.read == read => {
                let result = matched.op.deref(ctx).get_result(0);
                let duplicate = op.deref(ctx).get_result(0);
                duplicate.replace_all_uses_with(ctx, &result);
                self.duplicates.push(op);
            }
            _ => {
                available.push(Available { op, read });
                self.scope.push(hash);
            }
        }
        Ok(())
    }

    /// Whether `op` has one result, of a type whose values merge.
    fn mergeable(&self, ctx: &Context, op: Ptr<Operation>) -> Result<bool> {
        let op = op.deref(ctx);
        if op.get_num_results() != 1 {
            return Ok(false);
        }
        let ty = op.get_result(0).get_type(ctx);
        Ok(read::<RefType>(ctx, ty).is_some() || self.types.copy_is_identity(ctx, ty)?)
    }

    /// What `op` may do to memory.
    fn effect(&self, ctx: &Context, op: Ptr<Operation>) -> Result<Effect> {
        if op.deref(ctx).num_regions() > 0 {
            return Ok(if Operation::is_op::<TryOp>(op, ctx) {
                Effect::Write
            } else {
                Effect::Nested
            });
        }
        // A copy runs the `__copyinit__` its instance's type decides.
        if Operation::is_op::<ValueCopyOp>(op, ctx) {
            let copied = op.deref(ctx).get_result(0).get_type(ctx);
            return Ok(if self.types.copy_is_identity(ctx, copied)? {
                Effect::Nested
            } else {
                Effect::Write
            });
        }
        if Operation::is_op::<VariantCopyOp>(op, ctx) {
            return Ok(Effect::Write);
        }
        let effects = op_effects(ctx, op);
        Ok(if effects.free_of_effects() {
            Effect::Free
        } else if effects == Effects::ALLOCATES {
            Effect::Nested
        } else if would_be_trivially_dead(ctx, op) {
            Effect::Read
        } else {
            Effect::Write
        })
    }
}

/// An op available to those after it, and for a read its block and the write
/// count when the walk passed it.
struct Available {
    op: Ptr<Operation>,
    read: Option<(Ptr<BasicBlock>, u64)>,
}

/// What an op may do to memory.
enum Effect {
    /// Nothing: it reads only its operands.
    Free,
    /// It reads memory, and writes nothing.
    Read,
    /// It may write.
    Write,
    /// Nothing of its own, besides what any region it holds does, which the
    /// walk counts.
    Nested,
}

#[cfg(test)]
mod tests;
