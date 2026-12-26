//! The patterns upstream's `Canonicalizer` adds to those the ops declare
//! (`Canonicalizer.cpp`), all of them over an `hlcf.if` without elifs.
//!
//! `IndexifyComparison`, `InvertComparison`, and `SimplifyCompareSelect` are
//! not ported (R3300).
//!
//! A `pop.select` holds only a register-passable trivial value, as upstream's
//! SSA values are, and takes its condition as `!kgen.scalar<bool>`, which the
//! `if`'s is converted to ([`condition_storage`]). The `if` that hands on the
//! error of a raising op keeps its shape ([`is_raise_flag`]).

use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_types::types::TyKind;

use crate::effects::op_effects;
use crate::hlcf::canonicalizers::yielded_alone;
use crate::hlcf::interfaces::region_index_holding;
use crate::hlcf::ops::YieldOp;
use crate::kgen::call::RaiseEdgeInterface;
use crate::kgen::constant::bool_scalar;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::variant::VariantGetOp;
use crate::mojito::aggregate::FieldGetOp;
use crate::pop::scalar::{CastFromBuiltinOp, SelectOp};
use crate::rewriter::{
    Pattern, PatternRewriter, operands, region_block, remove_operands, remove_results, results,
    terminator,
};

/// `ConditionPropagation`, which upstream tries right after the static
/// conditions (`benefit` 9).
pub const CONDITION_PATTERNS: &[Pattern] = &[("propagated_conditions", propagate_condition)];

/// The patterns that make a `pop.select`.
pub const SELECT_PATTERNS: &[Pattern] = &[
    ("empty_ifs_to_selects", empty_if_to_select),
    ("ifs_to_selects", if_to_select),
    ("if_yield_selects", if_yield_select),
];

/// `ConditionPropagation`: the condition is true inside the `then` arm and
/// false inside the `else`, so each read there reads a constant, made right
/// before the `if`.
fn propagate_condition(
    rewriter: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let cond = op.deref(ctx).get_operand(0);
    if op.deref(ctx).num_regions() != 2 || rewriter.constant_bool(ctx, cond).is_some() {
        return false;
    }
    let mut arms = [Vec::new(), Vec::new()];
    for using in cond.uses(ctx) {
        if let Some(arm) = region_index_holding(ctx, using.user_op(), op) {
            arms[arm].push(using);
        }
    }
    let mut changed = false;
    for (uses, value) in arms.into_iter().zip([true, false]) {
        if uses.is_empty() {
            continue;
        }
        let Some(constant) = rewriter.constant_before(ctx, op, PayloadValue::Bool(value), cond)
        else {
            continue;
        };
        for using in uses {
            cond.replace_use_with(ctx, using, &constant);
        }
        changed = true;
    }
    changed
}

/// `EmptyIfToSelect`: an `if` whose arms only yield is one `pop.select` per
/// result.
fn empty_if_to_select(
    rewriter: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    let results = results(ctx, op);
    if results.is_empty() || op.deref(ctx).num_regions() != 2 {
        return false;
    }
    let arms = [0, 1].map(|index| yielded_alone(ctx, op, index));
    let [Some(on_true), Some(on_false)] = arms else {
        return false;
    };
    if !selects(ctx, rewriter, op) {
        return false;
    }
    for result in &results {
        if !selectable(ctx, rewriter, *result) {
            return false;
        }
    }
    let condition = condition_storage(ctx, rewriter, op);
    condition.insert_before(ctx, op);
    for (result, cases) in results.into_iter().zip(on_true.into_iter().zip(on_false)) {
        let select = select(ctx, rewriter, op, condition, result, cases);
        select.insert_before(ctx, op);
    }
    Operation::erase(op, ctx);
    true
}

/// `IfToSelect`: an `if` of one result whose arms each yield that of their
/// one pure op, or hold none, is a `pop.select` after those ops, which then
/// run whatever the condition is.
fn if_to_select(rewriter: &mut PatternRewriter<'_>, ctx: &mut Context, op: Ptr<Operation>) -> bool {
    let [result] = results(ctx, op)[..] else {
        return false;
    };
    if op.deref(ctx).num_regions() != 2 {
        return false;
    }
    let arms = [0, 1].map(|index| speculated_arm(ctx, op, index));
    let [Some((then, on_true)), Some((orelse, on_false))] = arms else {
        return false;
    };
    if then.or(orelse).is_none()
        || !selects(ctx, rewriter, op)
        || !selectable(ctx, rewriter, result)
    {
        return false;
    }
    for hoisted in [then, orelse].into_iter().flatten() {
        hoisted.unlink(ctx);
        hoisted.insert_before(ctx, op);
    }
    let condition = condition_storage(ctx, rewriter, op);
    condition.insert_before(ctx, op);
    let select = select(ctx, rewriter, op, condition, result, (on_true, on_false));
    select.insert_before(ctx, op);
    Operation::erase(op, ctx);
    true
}

/// `IfYieldSelect`: a result both arms yield a value from outside the `if`
/// for is a `pop.select` after it. Upstream's other half, for an `if` with
/// one yielding arm, is not ported (R3297).
fn if_yield_select(
    rewriter: &mut PatternRewriter<'_>,
    ctx: &mut Context,
    op: Ptr<Operation>,
) -> bool {
    if op.deref(ctx).num_regions() != 2 {
        return false;
    }
    let terms = [0, 1].map(|index| terminator(ctx, region_block(ctx, op, index)));
    if !terms
        .iter()
        .all(|term| Operation::is_op::<YieldOp>(*term, ctx))
    {
        return false;
    }
    let [on_true, on_false] = terms.map(|term| operands(ctx, term));
    let mut chosen = Vec::new();
    for (at, result) in results(ctx, op).into_iter().enumerate() {
        if result.is_used(ctx)
            && !defined_inside(ctx, op, on_true[at])
            && !defined_inside(ctx, op, on_false[at])
            && selectable(ctx, rewriter, result)
        {
            chosen.push(at);
        }
    }
    if chosen.is_empty() || !selects(ctx, rewriter, op) {
        return false;
    }
    let condition = condition_storage(ctx, rewriter, op);
    condition.insert_after(ctx, op);
    let mut last = condition;
    for at in &chosen {
        let result = op.deref(ctx).get_result(*at);
        let cases = (on_true[*at], on_false[*at]);
        let select = select(ctx, rewriter, op, condition, result, cases);
        select.insert_after(ctx, last);
        last = select;
    }
    for term in terms {
        remove_operands(ctx, term, &chosen);
    }
    remove_results(ctx, op, &chosen);
    true
}

/// The op region `index` of `op` holds beside its `hlcf.yield`, if any, and
/// the value it yields; `None` for a region `IfToSelect` does not hoist.
///
/// The op is pure, as MLIR's `isPure` asks, and the value its one result.
/// Upstream leaves a `kgen.variant.get` in its arm.
fn speculated_arm(
    ctx: &Context,
    op: Ptr<Operation>,
    index: usize,
) -> Option<(Option<Ptr<Operation>>, Value)> {
    if let Some(values) = yielded_alone(ctx, op, index) {
        return Some((None, values[0]));
    }
    let block = region_block(ctx, op, index);
    let term = terminator(ctx, block);
    let only = block.deref(ctx).get_head()?;
    if only.deref(ctx).get_next() != Some(term) || !Operation::is_op::<YieldOp>(term, ctx) {
        return None;
    }
    let value = term.deref(ctx).get_operand(0);
    (results(ctx, only) == [value]
        && !Operation::is_op::<VariantGetOp>(only, ctx)
        && op_effects(ctx, only).speculatable())
    .then_some((Some(only), value))
}

/// Whether the results of the `if` `op` can be `pop.select`s on its
/// condition: a `Bool` or an `i1`, and no raise flag its arms answer.
fn selects(ctx: &Context, rewriter: &PatternRewriter<'_>, op: Ptr<Operation>) -> bool {
    let cond = op.deref(ctx).get_operand(0);
    let ty = rewriter.adaptor.ty(ctx, cond);
    ty.is_some_and(|ty| ty.is_bool() || matches!(ty.kind(), TyKind::I1))
        && !is_raise_flag(ctx, op, cond)
}

/// Whether `cond` is the flag of a raising op in the block of `op`, whose
/// arms hand its error on.
fn is_raise_flag(ctx: &Context, op: Ptr<Operation>, cond: Value) -> bool {
    cond.defining_op().is_some_and(|defining| {
        let dynamic = Operation::get_op_dyn(defining, ctx);
        op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()).is_some_and(|call| call.raises(ctx))
            && cond.find_index(ctx) == 0
            && defining.deref(ctx).get_parent_block() == op.deref(ctx).get_parent_block()
    })
}

/// Whether a `pop.select` can hold `result`.
fn selectable(ctx: &Context, rewriter: &PatternRewriter<'_>, result: Value) -> bool {
    let types = rewriter.adaptor.types();
    types
        .copy_is_identity(ctx, result.get_type(ctx))
        .unwrap_or(false)
}

/// Whether `value` is defined in a region of `op`.
fn defined_inside(ctx: &Context, op: Ptr<Operation>, value: Value) -> bool {
    let holder = value
        .get_parent_block(ctx)
        .and_then(|block| block.deref(ctx).get_parent_op(ctx));
    holder.is_some_and(|holder| holder == op || region_index_holding(ctx, holder, op).is_some())
}

/// An op, in no block yet, that gives the condition of the `if` `op` as
/// `!kgen.scalar<bool>`: a `Bool`'s `_mlir_value`, or the
/// `pop.cast_from_builtin` of an `i1`.
fn condition_storage(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    op: Ptr<Operation>,
) -> Ptr<Operation> {
    let cond = op.deref(ctx).get_operand(0);
    let is_bool = rewriter
        .adaptor
        .ty(ctx, cond)
        .is_some_and(|ty| ty.is_bool());
    let storage = bool_scalar(ctx);
    let made = if is_bool {
        FieldGetOp::new(ctx, cond, "_mlir_value", storage).get_operation()
    } else {
        CastFromBuiltinOp::new(ctx, vec![cond], storage).get_operation()
    };
    rewriter.define_fresh(ctx, op, made, cond);
    made
}

/// A `pop.select`, in no block yet, of the `cases` of `result` on the result
/// of `condition`, which the readers of `result`, the `if` `op`'s, read.
fn select(
    ctx: &mut Context,
    rewriter: &PatternRewriter<'_>,
    op: Ptr<Operation>,
    condition: Ptr<Operation>,
    result: Value,
    (on_true, on_false): (Value, Value),
) -> Ptr<Operation> {
    let condition = condition.deref(ctx).get_result(0);
    let ty = result.get_type(ctx);
    let made = SelectOp::new(ctx, vec![condition, on_true, on_false], ty).get_operation();
    rewriter.replace_result(ctx, op, result, made);
    made
}
