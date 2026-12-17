//! MLIR's `FoldUtils`: the one place a pass leaves the constants it folds
//! to, for `canonicalize` and `sccp` alike, as `OperationFolder` is for the
//! greedy driver and `SCCP`.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::table::{HMap, HSet};
use pliron::value::Value;

use super::trivial_types::TrivialTypes;
use crate::hlcf::ops::{ComptimeForOp, ComptimeIfOp};
use crate::kgen::constant::{Constant, ParamConstantOp};
use crate::rewriter::region_blocks;

/// The one op of each constant of a function: MLIR's `OperationFolder`.
///
/// It keeps each constant at the entry of its insertion region, the
/// innermost `hlcf.comptime_if` arm or `hlcf.comptime_for` region holding it
/// (which upstream's `shouldMaterializeInto` claims) or else the body, and
/// erases every other constant of that value and type there. Only a
/// register-passable trivial constant takes part, as upstream's parser holds
/// no other in an SSA value, and of those only the ones a pass that names its
/// own created.
pub struct OperationFolder<'a> {
    types: &'a TrivialTypes,
    /// The constants that take part; every one when absent.
    only: Option<&'a HSet<Ptr<Operation>>>,
    /// The constant holding each value in each insertion region.
    known: HMap<(Ptr<BasicBlock>, Constant, TypeHandle), Value>,
    /// The last of the constants leading each insertion region.
    entry: HMap<Ptr<BasicBlock>, Ptr<Operation>>,
    /// The kept constants not among those, each with its insertion region.
    moved: Vec<(Ptr<Operation>, Ptr<BasicBlock>)>,
    /// The others, each with the kept one of its value.
    duplicates: Vec<(Ptr<Operation>, Value)>,
}

impl<'a> OperationFolder<'a> {
    /// Leave each constant of `function`, or each of `only`, once, at its
    /// insertion region's entry, in walk order; returns how many moved or
    /// went.
    ///
    /// The greedy driver's `insertKnownConstant` takes every constant.
    /// `SCCP`'s folder uniques only those it creates.
    pub fn materialize(
        ctx: &mut Context,
        function: Ptr<Operation>,
        types: &'a TrivialTypes,
        only: Option<&'a HSet<Ptr<Operation>>>,
    ) -> Result<usize> {
        let mut constants = Self {
            types,
            only,
            known: HMap::default(),
            entry: HMap::default(),
            moved: Vec::new(),
            duplicates: Vec::new(),
        };
        for block in region_blocks(ctx, function) {
            constants.gather(ctx, block, block)?;
        }
        let changed = constants.moved.len() + constants.duplicates.len();
        for (op, kept) in constants.duplicates {
            let duplicate = op.deref(ctx).get_result(0);
            duplicate.replace_all_uses_with(ctx, &kept);
            Operation::erase(op, ctx);
        }
        for (op, scope) in constants.moved {
            op.unlink(ctx);
            match constants.entry.insert(scope, op) {
                Some(last) => op.insert_after(ctx, last),
                None => op.insert_at_front(scope, ctx),
            }
        }
        Ok(changed)
    }

    /// Gather the constants of `block` and its regions, whose insertion
    /// region's block is `scope`.
    fn gather(
        &mut self,
        ctx: &Context,
        block: Ptr<BasicBlock>,
        scope: Ptr<BasicBlock>,
    ) -> Result<()> {
        let mut leading = block == scope;
        let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
        for op in ops {
            let Some(constant) = self.movable(ctx, op)? else {
                leading = false;
                let claims = Operation::is_op::<ComptimeIfOp>(op, ctx)
                    || Operation::is_op::<ComptimeForOp>(op, ctx);
                for inner in region_blocks(ctx, op) {
                    self.gather(ctx, inner, if claims { inner } else { scope })?;
                }
                continue;
            };
            let value = op.deref(ctx).get_result(0);
            let key = (scope, constant, value.get_type(ctx));
            if let Some(kept) = self.known.get(&key) {
                self.duplicates.push((op, *kept));
                continue;
            }
            self.known.insert(key, value);
            if leading {
                self.entry.insert(scope, op);
            } else {
                self.moved.push((op, scope));
            }
        }
        Ok(())
    }

    /// The constant `op` is, when its type lets it take part.
    fn movable(&self, ctx: &Context, op: Ptr<Operation>) -> Result<Option<Constant>> {
        let Some(constant) = Operation::get_op::<ParamConstantOp>(op, ctx) else {
            return Ok(None);
        };
        let takes_part = self.only.is_none_or(|only| only.contains(&op));
        let ty = op.deref(ctx).get_type(0);
        Ok(if takes_part && self.types.copy_is_identity(ctx, ty)? {
            constant.constant(ctx)
        } else {
            None
        })
    }
}
