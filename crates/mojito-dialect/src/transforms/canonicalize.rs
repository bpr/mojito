//! `canonicalize`: MLIR's `Canonicalizer`, which upstream nests on each
//! `kgen.generator` and each `kgen.func`.
//!
//! MLIR's greedy driver folds, rewrites, and erases ops until none changes.
//! This one does so in the rounds MIR's pass of the name runs, so the two
//! leave the same program:
//!
//! - each op whose fold ([`FoldInterface`](crate::fold::FoldInterface)) is a
//!   constant becomes one, and each constant moves to its region's entry,
//!   once per value ([`Constants`]), as the driver's `OperationFolder` leaves
//!   it;
//! - each op whose fold is a value gives its readers that value, unless one
//!   of them holds the result to a type the value does not have
//!   ([`holds_type`]);
//! - the rewrites of one op ([`Canonicalize`]) run: a drop that runs no code
//!   and an assertion of `True` go first, then a load right after a store
//!   through its pointer, a call through a known function value, and a store
//!   of no bytes;
//! - the field reads of a `@__transparent_wrapper` value become one, right
//!   where the value is defined ([`hoist_wrapper_fields`]);
//! - each op with no effect but reading goes when nothing reads its results.
//!
//! The patterns of the `hlcf` region ops are not here: MIR's pass alone
//! holds them.

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::OneResultInterface;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::table::{HMap, HSet};
use pliron::value::{DefiningEntity, Value};

use mojito_common::timing;
use mojito_mir::mir::Const;
use mojito_types::types::pointer_struct_pointees;

use super::callees::Callees;
use super::trivial_types::TrivialTypes;
use crate::effects::would_be_trivially_dead;
use crate::export::value_register;
use crate::fold::{
    Canonicalize, FoldAdaptor, FoldResult, defined_by, defining_constant, fold,
    materialize_constant,
};
use crate::hlcf::interfaces::is_branch_input;
use crate::hlcf::ops::{ComptimeForOp, ComptimeIfOp, IfOp};
use crate::kgen::call::{CallIndirectOp, RaiseEdgeInterface};
use crate::kgen::comptime::ParamAssertOp;
use crate::kgen::constant::{Constant, ParamConstantOp};
use crate::kgen::pog::OptionalNumber;
use crate::lit::ops::{ErrorReturnOp, TryOp};
use crate::lit::pointer::{RefToPointerOp, is_reference_pointer};
use crate::mojito::aggregate::FieldGetOp;
use crate::mojito::lifecycle::{DropRegOp, ValueCopyOp};
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr};
use crate::pop::memory::{LoadOp, StoreOp};

/// The pass's name, MLIR's.
pub const PASS_NAME: &str = "canonicalize";

/// `canonicalize` over one function op of a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct CanonicalizePass;

impl Pass for CanonicalizePass {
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
        analyses.compute_analysis::<TrivialTypes>(module, ctx)?;
        analyses.compute_analysis::<Callees>(module, ctx)?;
        let mut result = PassResult::default();
        if let (Some(types), Some(callees)) = (
            analyses.try_get_analysis::<TrivialTypes>(module),
            analyses.try_get_analysis::<Callees>(module),
        ) {
            let constants = |ctx: &Context, value| defining_constant(ctx, &types, value);
            let driver = Driver {
                function: op,
                types: &types,
                adaptor: FoldAdaptor::new(&types, &callees, &constants),
            };
            result.ir_changed = IRStatus::from(driver.run(ctx)?);
        }
        result.set_preserved::<TrivialTypes>();
        result.set_preserved::<Callees>();
        Ok(result)
    }
}

/// The greedy driver over one function.
struct Driver<'a> {
    function: Ptr<Operation>,
    types: &'a TrivialTypes,
    adaptor: FoldAdaptor<'a>,
}

impl Driver<'_> {
    /// Fold, rewrite, and erase until nothing changes; returns whether
    /// anything did.
    ///
    /// A fold can expose another, a forwarded value among them, and an
    /// erased op can leave a load right after a store.
    fn run(&self, ctx: &mut Context) -> Result<bool> {
        let mut constants = 0;
        let mut forwarded = 0;
        let mut callees = 0;
        let mut erased = 0;
        let mut patterns = self.rewrite::<DropRegOp>(ctx)? + self.rewrite::<ParamAssertOp>(ctx)?;
        loop {
            loop {
                constants += self.fold_constants(ctx)?;
                patterns += Constants::materialize(ctx, self.function, self.types)?;
                let before = forwarded;
                loop {
                    let round = self.forward(ctx)
                        + self.rewrite::<LoadOp>(ctx)?
                        + hoist_wrapper_fields(ctx, self.function, self.types)?;
                    if round == 0 {
                        break;
                    }
                    forwarded += round;
                }
                if forwarded == before {
                    break;
                }
            }
            callees += self.rewrite::<CallIndirectOp>(ctx)?;
            patterns += self.rewrite::<StoreOp>(ctx)?;
            erased += self.erase_dead(ctx)?;
            patterns += Constants::materialize(ctx, self.function, self.types)?;
            let loads = self.rewrite::<LoadOp>(ctx)?;
            if loads == 0 {
                break;
            }
            forwarded += loads;
        }
        timing::count("folded_constants", constants as u64);
        timing::count("forwarded_copies", forwarded as u64);
        timing::count("folded_callees", callees as u64);
        timing::count("erased_instructions", erased as u64);
        Ok(constants + forwarded + callees + erased + patterns > 0)
    }

    /// Run the rewrite of each `T` of the function; returns how many it
    /// changed.
    fn rewrite<T: Canonicalize>(&self, ctx: &mut Context) -> Result<usize> {
        let mut rewritten = 0;
        for op in nested_ops(ctx, self.function) {
            if let Some(op) = Operation::get_op::<T>(op, ctx) {
                rewritten += usize::from(op.canonicalize(ctx, &self.adaptor)?);
            }
        }
        Ok(rewritten)
    }

    /// Replace each op that folds to a constant by it, where the op stands,
    /// until none does; returns how many went.
    fn fold_constants(&self, ctx: &mut Context) -> Result<usize> {
        let mut folded = 0;
        loop {
            let mut round = 0;
            for op in nested_ops(ctx, self.function) {
                if let Some(FoldResult::Constant(k)) = fold(ctx, op, &self.adaptor) {
                    replace_by_constant(ctx, op, &k)?;
                    round += 1;
                }
            }
            if round == 0 {
                return Ok(folded);
            }
            folded += round;
        }
    }

    /// Give the readers of each op that folds to a value that value, chains
    /// of folds followed to their end, and erase the op; returns how many
    /// went.
    ///
    /// Every fold is asked before any applies, so each counts the readers
    /// of one program. An op whose result an error slot names stays.
    fn forward(&self, ctx: &mut Context) -> usize {
        let slots = ErrorSlots::of(ctx, self.function);
        let mut folds = HMap::default();
        let mut retyped = Vec::new();
        let mut forwarded = Vec::new();
        for op in nested_ops(ctx, self.function) {
            let operand = match fold(ctx, op, &self.adaptor) {
                Some(FoldResult::Operand(operand)) => operand,
                Some(FoldResult::RetypedOperand(operand)) => {
                    retyped.push((operand, op.deref(ctx).get_type(0)));
                    operand
                }
                Some(FoldResult::Constant(_)) | None => continue,
            };
            let result = op.deref(ctx).get_result(0);
            if !slots.name(ctx, result) {
                folds.insert(result, operand);
                forwarded.push((op, result));
            }
        }
        for (value, ty) in retyped {
            if !folds.contains_key(&value) {
                value.set_type(ctx, ty);
            }
        }
        // A fold whose value takes another type than the result's, as an
        // address under another origin does, stays where a reader holds the
        // result to its type. One that stays ends the chains through it.
        loop {
            let before = forwarded.len();
            let erased: HSet<_> = forwarded.iter().map(|(op, _)| *op).collect();
            let held: Vec<_> = forwarded
                .iter()
                .map(|(_, result)| *result)
                .filter(|result| {
                    let root = fold_root(&folds, *result);
                    result.uses(ctx).iter().any(|using| {
                        let reader = using.user_op();
                        !erased.contains(&reader) && holds_type(ctx, reader, *result, root)
                    })
                })
                .collect();
            for result in held {
                folds.remove(&result);
            }
            forwarded.retain(|(_, result)| folds.contains_key(result));
            if forwarded.len() == before {
                break;
            }
        }
        for (_, result) in &forwarded {
            result.replace_all_uses_with(ctx, &fold_root(&folds, *result));
        }
        for (op, _) in &forwarded {
            Operation::erase(*op, ctx);
        }
        forwarded.len()
    }

    /// Erase each op with no effect but reading whose results nothing
    /// reads, until none is left; returns how many went.
    fn erase_dead(&self, ctx: &mut Context) -> Result<usize> {
        let mut erased = 0;
        loop {
            let slots = ErrorSlots::of(ctx, self.function);
            let mut round = 0;
            for op in nested_ops(ctx, self.function).into_iter().rev() {
                let unread = op
                    .deref(ctx)
                    .results()
                    .all(|result| !result.is_used(ctx) && !slots.name(ctx, result));
                if unread && self.only_reads(ctx, op)? {
                    Operation::erase(op, ctx);
                    round += 1;
                }
            }
            if round == 0 {
                return Ok(erased);
            }
            erased += round;
        }
    }

    /// Whether `op` has no effect but reading. A copy runs the
    /// `__copyinit__` its instance's type decides, but for one of a type
    /// whose copy is its bits.
    fn only_reads(&self, ctx: &Context, op: Ptr<Operation>) -> Result<bool> {
        if !Operation::is_op::<ValueCopyOp>(op, ctx) {
            return Ok(would_be_trivially_dead(ctx, op));
        }
        let copied = op.deref(ctx).get_operand(0).get_type(ctx);
        Ok(self.types.copy_is_identity(ctx, copied)?
            || pointer_struct_pointees(&self.types.export(ctx, copied)?).is_some())
    }
}

/// The registers the error slots of a function name by number: those its
/// `lit.try`s' handlers read, and its own while a `lit.error_return` hands
/// that to the caller.
struct ErrorSlots(HSet<u32>);

impl ErrorSlots {
    fn of(ctx: &Context, function: Ptr<Operation>) -> Self {
        let mut named = Vec::new();
        let mut returns_error = false;
        for op in nested_ops(ctx, function) {
            returns_error |= Operation::is_op::<ErrorReturnOp>(op, ctx);
            if let Some(slots) =
                Operation::get_op::<TryOp>(op, ctx).and_then(|op| op.error_slots(ctx))
            {
                named.extend(slots.0);
            }
        }
        if returns_error {
            let op = function.deref(ctx);
            let body = op.attributes.get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY);
            named.extend(body.map(|body| body.error_slot.clone()));
        }
        Self(
            named
                .into_iter()
                .filter_map(|slot| match slot {
                    OptionalNumber::Some(slot) => Some(slot),
                    OptionalNumber::Absent => None,
                })
                .collect(),
        )
    }

    /// Whether a slot is `value`.
    fn name(&self, ctx: &Context, value: Value) -> bool {
        !self.0.is_empty()
            && value_register(ctx, value).is_ok_and(|register| self.0.contains(&register))
    }
}

/// The one op of each constant of a function: MLIR's `OperationFolder`.
///
/// It keeps each constant at the entry of its insertion region, the
/// innermost `hlcf.comptime_if` arm or `hlcf.comptime_for` region holding it
/// (which upstream's `shouldMaterializeInto` claims) or else the body, and
/// erases every other constant of that value and type there. Only a
/// register-passable trivial constant takes part, as upstream's parser holds
/// no other in an SSA value.
struct Constants<'a> {
    types: &'a TrivialTypes,
    /// The constant holding each value in each insertion region.
    known: HMap<(Ptr<BasicBlock>, Constant, TypeHandle), Value>,
    /// The last of the constants leading each insertion region.
    entry: HMap<Ptr<BasicBlock>, Ptr<Operation>>,
    /// The kept constants not among those, each with its insertion region.
    moved: Vec<(Ptr<Operation>, Ptr<BasicBlock>)>,
    /// The others, each with the kept one of its value.
    duplicates: Vec<(Ptr<Operation>, Value)>,
}

impl<'a> Constants<'a> {
    /// Leave each constant of `function` once, at its insertion region's
    /// entry, in walk order; returns how many moved or went.
    fn materialize(
        ctx: &mut Context,
        function: Ptr<Operation>,
        types: &'a TrivialTypes,
    ) -> Result<usize> {
        let mut constants = Self {
            types,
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
        let ty = op.deref(ctx).get_type(0);
        Ok(if self.types.copy_is_identity(ctx, ty)? {
            constant.constant(ctx)
        } else {
            None
        })
    }
}

/// The value `folds` gives the readers of `value`, through every fold.
fn fold_root(folds: &HMap<Value, Value>, value: Value) -> Value {
    let mut root = value;
    while let Some(next) = folds.get(&root) {
        root = *next;
    }
    root
}

/// Whether `reader`, an op that reads `value`, requires its type where
/// `given`, the value to take its place, has another: along a control-flow
/// edge, or as the reference whose pointer `lit.ref_to_pointer` yields.
fn holds_type(ctx: &Context, reader: Ptr<Operation>, value: Value, given: Value) -> bool {
    let ty = given.get_type(ctx);
    if ty == value.get_type(ctx) {
        return false;
    }
    Operation::get_op::<RefToPointerOp>(reader, ctx).map_or_else(
        || is_branch_input(ctx, reader, value),
        |pointer| !is_reference_pointer(ctx, ty, pointer.result_type(ctx)),
    )
}

/// Every op in the regions of `op`, at any depth, each before those in its
/// own.
fn nested_ops(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    let mut ops = Vec::new();
    for block in region_blocks(ctx, op) {
        for inner in block.deref(ctx).iter(ctx) {
            ops.push(inner);
            ops.extend(nested_ops(ctx, inner));
        }
    }
    ops
}

/// The blocks of `op`'s regions, as the source orders them: the `else` of an
/// `hlcf.if`, its region 1, follows its elifs.
fn region_blocks(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<BasicBlock>> {
    let mut regions: Vec<_> = op.deref(ctx).regions().collect();
    if Operation::is_op::<IfOp>(op, ctx) {
        regions[1..].rotate_left(1);
    }
    regions
        .into_iter()
        .flat_map(|region| region.deref(ctx).iter(ctx).collect::<Vec<_>>())
        .collect()
}

/// Put the constant `k` where `op`, whose one result it is, stands.
fn replace_by_constant(ctx: &mut Context, op: Ptr<Operation>, k: &Const) -> Result<()> {
    let (result, loc) = (op.deref(ctx).get_result(0), op.deref(ctx).loc().clone());
    let constant = materialize_constant(ctx, k, result.get_type(ctx), &mut |ctx, made| {
        made.deref_mut(ctx).set_loc(loc.clone());
        made.insert_before(ctx, op);
    })?;
    constant.set_name(ctx, result.given_name(ctx));
    result.replace_all_uses_with(ctx, &constant);
    Operation::erase(op, ctx);
    Ok(())
}

/// Make the reads of each `@__transparent_wrapper` value's field one, right
/// where the value is defined; returns how many moved or went.
///
/// Upstream's `LowerLIT` replaces such a value by its one field
/// (`MirDeclarations::flattened_singleton`), so a read of the field is the
/// value itself: two are one value, and one in a region is no op of that
/// region. Only a read of a register-passable trivial field is one, and not
/// a read of a constant, which folds, nor of a raising call's result, which
/// a raise leaves unset. A value read once, in its own block, keeps that
/// read where it is.
fn hoist_wrapper_fields(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
) -> Result<usize> {
    let mut bases = Vec::new();
    let mut reads: HMap<Value, Vec<Ptr<Operation>>> = HMap::default();
    for op in nested_ops(ctx, function) {
        if let Some(base) = wrapper_read(ctx, op, types)? {
            let of_base = reads.entry(base).or_default();
            if of_base.is_empty() {
                bases.push(base);
            }
            of_base.push(op);
        }
    }
    // A read that another replaces leaves its own reads to the next round,
    // which finds them reads of that other.
    let mut moved = 0;
    let mut replaced = HSet::default();
    let mut kept: HMap<Value, Ptr<Operation>> = HMap::default();
    bases.retain(|base| {
        let of_base = &reads[base];
        let first = of_base[0].deref(ctx).get_parent_block();
        let hoists =
            !replaced.contains(base) && (of_base.len() > 1 || first != base.get_parent_block(ctx));
        if hoists {
            moved += of_base.len();
            kept.insert(*base, of_base[0]);
            replaced.extend(of_base[1..].iter().map(|op| op.deref(ctx).get_result(0)));
        }
        hoists
    });
    for base in &bases {
        let first = reads[base][0].deref(ctx).get_result(0);
        for read in &reads[base][1..] {
            let result = read.deref(ctx).get_result(0);
            result.replace_all_uses_with(ctx, &first);
            Operation::erase(*read, ctx);
        }
    }
    let hoisted: HSet<Value> = bases
        .iter()
        .map(|base| kept[base].deref(ctx).get_result(0))
        .collect();
    for base in &bases {
        kept[base].unlink(ctx);
    }
    // The values one op or one block defines take their reads in order.
    let mut last: HMap<DefiningEntity, Ptr<Operation>> = HMap::default();
    bases.retain(|base| !hoisted.contains(base));
    bases.sort_by_key(|base| base.find_index(ctx));
    for base in bases {
        let definition = base.defining_entity();
        let mut next = kept.get(&base).copied();
        while let Some(read) = next {
            match (last.insert(definition, read), definition) {
                (Some(before), _) | (None, DefiningEntity::Op(before)) => {
                    read.insert_after(ctx, before);
                }
                (None, DefiningEntity::Block(block)) => read.insert_at_front(block, ctx),
            }
            next = kept.get(&read.deref(ctx).get_result(0)).copied();
        }
    }
    Ok(moved)
}

/// The wrapper value whose field `op` reads, when the read is the value.
fn wrapper_read(ctx: &Context, op: Ptr<Operation>, types: &TrivialTypes) -> Result<Option<Value>> {
    if !Operation::is_op::<FieldGetOp>(op, ctx) {
        return Ok(None);
    }
    let (base, field) = (op.deref(ctx).get_operand(0), op.deref(ctx).get_type(0));
    let unset = base.defining_op().is_some_and(|op| {
        let dynamic = Operation::get_op_dyn(op, ctx);
        op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()).is_some_and(|call| call.raises(ctx))
    });
    if unset || defined_by::<ParamConstantOp>(ctx, base).is_some() {
        return Ok(None);
    }
    let wrapper = types.export(ctx, base.get_type(ctx))?;
    Ok((types.declarations().flattened_singleton(&wrapper)
        && types.copy_is_identity(ctx, field)?)
    .then_some(base))
}

#[cfg(test)]
mod tests;
