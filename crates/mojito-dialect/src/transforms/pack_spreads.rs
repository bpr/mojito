//! An instance's packs expanded once its types are concrete.
//!
//! Each `kgen.struct_concat` of closed literal structs, each
//! `kgen.struct_load_indirect` of a struct of pointers, and each pack an
//! LLVM intrinsic call spreads is expanded.
//!
//! The first two are upstream's `LowerCallingConventions` rewrites
//! (`LowerCallingConventions.cpp:247-272`): the `kgen.struct_extract` of
//! every element of every operand and the `kgen.struct_create` of them, and
//! the `pop.load` through each extracted pointer and the
//! `kgen.struct_create` of the values. The third is the operand expansion
//! `LowerPOPToLLVM` makes of an `expandPackOperandIdx` operand
//! (`LowerPOPToLLVM.cpp:1907`, `getCallLikeOperands`): the intrinsic takes
//! the pack's elements. Any other call passes its pack whole.
//!
//! Upstream runs them after elaboration. Here they run on each instance
//! before its rebinds are discharged, as [`spread_expansion`] and
//! [`concat_operand_elements`] decide; the gap is R3325.

use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use crate::export::ordered_ops;
use crate::kgen::aggregate::{
    StructConcatOp, StructCreateOp, StructExtractOp, StructLoadIndirectOp,
};
use crate::kgen::call::{CallIndirectOp, CallOp, CallParamOp};
use crate::kgen::param::ParamAttr;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::pog::OptionalNumber;
use crate::kgen::types::{PointerType, StructType};
use crate::mojito::IndexType;
use crate::mojito::call::CallMethodOp;
use crate::pack_spreads::{SpreadExpansion, concat_operand_elements, spread_expansion};
use crate::pop::call::CallLlvmIntrinsicOp;
use crate::pop::memory::LoadOp;
use crate::rewriter::PatternRewriter;
use crate::types::dyn_cast;

/// Why an instance's packs were not expanded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unexpanded {
    /// The construct the instance fails for: a spread pack its bindings
    /// leave open.
    Unsupported(&'static str),
    /// A pack element whose position no `index` holds: which.
    Refused(String),
}

/// Expand the packs of `function`, whose types are closed: every
/// concatenation, then every indirect load, then every intrinsic call's
/// spread, each in source order.
///
/// New values are named by `rewriter` in that order. Returns the intrinsic
/// calls whose spread was expanded, which take their elements now.
///
/// # Errors
///
/// A spread pack still open, or an element whose position no `index` holds.
pub fn expand_pack_spreads(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
) -> Result<Vec<CallLlvmIntrinsicOp>, Unexpanded> {
    for op in ordered_ops(ctx, function) {
        if Operation::is_op::<StructConcatOp>(op, ctx) {
            expand_struct_concat(ctx, rewriter, op)?;
        }
    }
    for op in ordered_ops(ctx, function) {
        if let Some(load) = Operation::get_op::<StructLoadIndirectOp>(op, ctx) {
            expand_struct_load_indirect(ctx, rewriter, load)?;
        }
    }
    let mut expanded = Vec::new();
    for op in ordered_ops(ctx, function) {
        if let Some(call) = expand_pack_operand(ctx, rewriter, op)? {
            expanded.push(call);
        }
    }
    Ok(expanded)
}

/// The `kgen.struct_extract` of element `index` of `container`, typed
/// `element`, before `site`, at its location, its result with the span of
/// `like`.
fn extract_before(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    site: Ptr<Operation>,
    (container, index, element): (Value, usize, TypeHandle),
    like: Value,
) -> Result<Value, Unexpanded> {
    let position = i64::try_from(index).map_err(|_| {
        Unexpanded::Refused(format!("a pack's element {index} does not fit an `index`"))
    })?;
    let index = PayloadValue::Int(position);
    let index = ParamAttr::constant(ctx, IndexType::get(ctx).into(), index).into();
    let made = StructExtractOp::new(ctx, container, index, element).get_operation();
    let value = rewriter.define_like(ctx, site, made, like);
    made.insert_before(ctx, site);
    Ok(value)
}

/// Put the `kgen.struct_create` of `fields` where `op` stands, giving it
/// `op`'s result, and erase `op`.
fn create_in_place(
    ctx: &mut Context,
    rewriter: &PatternRewriter<'_>,
    op: Ptr<Operation>,
    fields: Vec<Value>,
) {
    let result = op.deref(ctx).get_result(0);
    let made = StructCreateOp::new(ctx, fields, result.get_type(ctx)).get_operation();
    rewriter.replace_result(ctx, op, result, made);
    made.insert_before(ctx, op);
    Operation::erase(op, ctx);
}

/// Expand the `kgen.struct_concat` `op` whose operands are closed literal
/// structs into the extract of every element of each, in order, and their
/// struct.
fn expand_struct_concat(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    op: Ptr<Operation>,
) -> Result<(), Unexpanded> {
    let operands: Vec<Value> = op.deref(ctx).operands().collect();
    let types: Vec<TypeHandle> = operands
        .iter()
        .map(|operand| operand.get_type(ctx))
        .collect();
    let Some(elements) = concat_operand_elements(ctx, &types) else {
        return Ok(());
    };
    let result = op.deref(ctx).get_result(0);
    let mut fields = Vec::new();
    for (operand, elements) in operands.into_iter().zip(elements) {
        for (index, element) in elements.into_iter().enumerate() {
            fields.push(extract_before(
                ctx,
                rewriter,
                op,
                (operand, index, element),
                result,
            )?);
        }
    }
    create_in_place(ctx, rewriter, op, fields);
    Ok(())
}

/// Expand the `kgen.struct_load_indirect` `load` of a struct of pointers
/// into the load through each pointer, extracted in turn, and the struct
/// of the values.
fn expand_struct_load_indirect(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    load: StructLoadIndirectOp,
) -> Result<(), Unexpanded> {
    let op = load.get_operation();
    let pack = load.get_operand(ctx);
    let Some(pointers) = pointer_elements(ctx, pack.get_type(ctx)) else {
        return Ok(());
    };
    let result = load.get_result(ctx);
    let mut values = Vec::with_capacity(pointers.len());
    for (index, (pointer, element)) in pointers.into_iter().enumerate() {
        let pointer = extract_before(ctx, rewriter, op, (pack, index, pointer), result)?;
        let made = LoadOp::new(ctx, pointer, element).get_operation();
        values.push(rewriter.define_like(ctx, op, made, result));
        made.insert_before(ctx, op);
    }
    create_in_place(ctx, rewriter, op, values);
    Ok(())
}

/// Expand the pack the call `op` spreads by [`spread_expansion`]'s decision: an
/// intrinsic call takes the pack's elements, extracted, or the fields of
/// the struct its block creates it as; any other call passes it whole.
/// Returns the intrinsic call when it was expanded.
fn expand_pack_operand(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    op: Ptr<Operation>,
) -> Result<Option<CallLlvmIntrinsicOp>, Unexpanded> {
    let intrinsic = Operation::get_op::<CallLlvmIntrinsicOp>(op, ctx);
    let Some(pack) = spread_pack(ctx, op, intrinsic) else {
        return Ok(None);
    };
    let create = pack
        .defining_op()
        .filter(|definer| definer.deref(ctx).get_parent_block() == op.deref(ctx).get_parent_block())
        .and_then(|definer| Operation::get_op::<StructCreateOp>(definer, ctx));
    let ty = pack.get_type(ctx);
    let expansion = spread_expansion(ctx, ty, intrinsic.is_some(), create.is_some())
        .map_err(Unexpanded::Unsupported)?;
    let (Some(call), elements) = (intrinsic, expansion) else {
        return Ok(None);
    };
    let values = match elements {
        SpreadExpansion::Whole => return Ok(None),
        SpreadExpansion::Extract(elements) => {
            let mut values = Vec::with_capacity(elements.len());
            for (index, element) in elements.into_iter().enumerate() {
                values.push(extract_before(
                    ctx,
                    rewriter,
                    op,
                    (pack, index, element),
                    pack,
                )?);
            }
            values
        }
        SpreadExpansion::Fields => create.map_or_else(Vec::new, |create| {
            create.get_operation().deref(ctx).operands().collect()
        }),
    };
    call.expand_pack_operand(ctx, &values);
    Ok(Some(call))
}

/// The type of each element of the `!kgen.struct` of pointers `ty`, beside
/// its pointee; `None` for any other type.
fn pointer_elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<(TypeHandle, TypeHandle)>> {
    dyn_cast::<StructType>(ctx, ty)?
        .0
        .iter()
        .map(|held| Some((*held, dyn_cast::<PointerType>(ctx, *held)?.element)))
        .collect()
}

/// The pack the call `op` spreads, `intrinsic` when it is an LLVM
/// intrinsic call; `None` for any other op, or a call spreading none.
fn spread_pack(
    ctx: &Context,
    op: Ptr<Operation>,
    intrinsic: Option<CallLlvmIntrinsicOp>,
) -> Option<Value> {
    if let Some(call) = intrinsic {
        let position = call.spread(ctx)?;
        return op.deref(ctx).operands().nth(position);
    }
    let (spread, leading) = if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
        (call.gap(ctx)?.spread, 0)
    } else if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
        let gap = call.gap(ctx)?;
        (gap.spread, usize::from(gap.receiver))
    } else if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
        (call.gap(ctx)?.spread, 1)
    } else {
        (
            Operation::get_op::<CallIndirectOp>(op, ctx)?
                .gap(ctx)?
                .spread,
            1,
        )
    };
    let OptionalNumber::Some(position) = spread else {
        return None;
    };
    op.deref(ctx)
        .operands()
        .nth(leading + usize::try_from(position).ok()?)
}
