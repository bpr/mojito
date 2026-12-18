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
//! before its rebinds are discharged, as `mono`'s `expand_pack_spreads`
//! does, by the decision the two share ([`spread_expansion`],
//! [`concat_operand_elements`]); the gap is R3325.

use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_mir::mir::{
    Const, SpreadExpansion, SpreadRead, concat_operand_elements, spread_expansion,
};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, pointer_struct_pointees};

use crate::export::mir_ordered_ops;
use crate::kgen::aggregate::{
    StructConcatOp, StructCreateOp, StructExtractOp, StructLoadIndirectOp,
};
use crate::kgen::call::{CallIndirectOp, CallOp, CallParamOp};
use crate::kgen::constant::import_constant;
use crate::kgen::pog::OptionalNumber;
use crate::mojito::IndexType;
use crate::mojito::call::CallMethodOp;
use crate::pop::call::CallLlvmIntrinsicOp;
use crate::pop::memory::LoadOp;
use crate::rewriter::PatternRewriter;
use crate::types::{ExportContext, export_type, import_type};

/// Why an instance's packs were not expanded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unexpanded {
    /// The construct `mono` fails the instance for: a spread pack its
    /// bindings leave open.
    Unsupported(&'static str),
    /// A type that does not export or import: what it is.
    Refused(String),
}

/// Expand the packs of `function`, whose types are closed: every
/// concatenation, then every indirect load, then every intrinsic call's
/// spread, each in MIR's order, as `mono` expands them.
///
/// New values are named by `rewriter` in that order. Returns the intrinsic
/// calls whose spread was expanded, which take their elements now.
///
/// # Errors
///
/// A spread pack still open, or a type that does not export or import.
pub fn expand_pack_spreads(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
    params: &ExportContext,
) -> Result<Vec<CallLlvmIntrinsicOp>, Unexpanded> {
    for op in mir_ordered_ops(ctx, function) {
        if Operation::is_op::<StructConcatOp>(op, ctx) {
            expand_struct_concat(ctx, rewriter, op, params)?;
        }
    }
    for op in mir_ordered_ops(ctx, function) {
        if let Some(load) = Operation::get_op::<StructLoadIndirectOp>(op, ctx) {
            expand_struct_load_indirect(ctx, rewriter, load, params)?;
        }
    }
    let mut expanded = Vec::new();
    for op in mir_ordered_ops(ctx, function) {
        if let Some(call) = expand_pack_operand(ctx, rewriter, op, params)? {
            expanded.push(call);
        }
    }
    Ok(expanded)
}

/// The type `handle` exports to, or its refusal.
fn exported(ctx: &Context, params: &ExportContext, handle: TypeHandle) -> Result<Ty, Unexpanded> {
    export_type(ctx, params, handle).map_err(|error| {
        Unexpanded::Refused(format!(
            "a pack's type does not export: {}",
            error.disp(ctx)
        ))
    })
}

/// The type `ty` imports to, or its refusal.
fn imported(ctx: &Context, ty: &Ty) -> Result<TypeHandle, Unexpanded> {
    import_type(ctx, ty).map_err(|error| {
        Unexpanded::Refused(format!("`{ty}` does not import: {}", error.disp(ctx)))
    })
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
    let index = import_constant(ctx, &Const::Int(position), IndexType::get(ctx).into())
        .map_err(|error| Unexpanded::Refused(error.disp(ctx).to_string()))?;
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
    params: &ExportContext,
) -> Result<(), Unexpanded> {
    let operands: Vec<Value> = op.deref(ctx).operands().collect();
    let types = operands
        .iter()
        .map(|operand| exported(ctx, params, operand.get_type(ctx)))
        .collect::<Result<Vec<_>, _>>()?;
    let typed: Vec<Option<&Ty>> = types.iter().map(Some).collect();
    let Some(elements) = concat_operand_elements(&typed) else {
        return Ok(());
    };
    let result = op.deref(ctx).get_result(0);
    let mut fields = Vec::new();
    for (operand, elements) in operands.into_iter().zip(elements) {
        for (index, element) in elements.iter().enumerate() {
            let element = imported(ctx, element)?;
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
    params: &ExportContext,
) -> Result<(), Unexpanded> {
    let op = load.get_operation();
    let pack = load.get_operand(ctx);
    let Some(pointees) = pointer_struct_pointees(&exported(ctx, params, pack.get_type(ctx))?)
    else {
        return Ok(());
    };
    let result = load.get_result(ctx);
    let mut values = Vec::with_capacity(pointees.len());
    for (index, pointee) in pointees.into_iter().enumerate() {
        let pointer = imported(
            ctx,
            &Ty::kgen_pointer(pointee.clone(), AddressSpaceSlot::GENERIC),
        )?;
        let pointer = extract_before(ctx, rewriter, op, (pack, index, pointer), result)?;
        let element = imported(ctx, &pointee)?;
        let made = LoadOp::new(ctx, pointer, element).get_operation();
        values.push(rewriter.define_like(ctx, op, made, result));
        made.insert_before(ctx, op);
    }
    create_in_place(ctx, rewriter, op, values);
    Ok(())
}

/// Expand the pack the call `op` spreads by `mono`'s decision: an
/// intrinsic call takes the pack's elements, extracted, or the fields of
/// the struct its block creates it as; any other call passes it whole.
/// Returns the intrinsic call when it was expanded.
fn expand_pack_operand(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    op: Ptr<Operation>,
    params: &ExportContext,
) -> Result<Option<CallLlvmIntrinsicOp>, Unexpanded> {
    let intrinsic = Operation::get_op::<CallLlvmIntrinsicOp>(op, ctx);
    let Some(pack) = spread_pack(ctx, op, intrinsic) else {
        return Ok(None);
    };
    let ty = exported(ctx, params, pack.get_type(ctx))?;
    let create = pack
        .defining_op()
        .filter(|definer| definer.deref(ctx).get_parent_block() == op.deref(ctx).get_parent_block())
        .and_then(|definer| Operation::get_op::<StructCreateOp>(definer, ctx));
    let read = create.map(|_| SpreadRead::Create {
        tuple: matches!(ty.kind(), TyKind::Tuple(_)),
    });
    let expansion =
        spread_expansion(Some(&ty), intrinsic.is_some(), read).map_err(Unexpanded::Unsupported)?;
    let (Some(call), elements) = (intrinsic, expansion) else {
        return Ok(None);
    };
    let values = match elements {
        SpreadExpansion::Whole => return Ok(None),
        SpreadExpansion::Extract(elements) => {
            let mut values = Vec::with_capacity(elements.len());
            for (index, element) in elements.iter().enumerate() {
                let element = imported(ctx, element)?;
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
        SpreadExpansion::Collector(_) => {
            return Err(Unexpanded::Refused(
                "a spread reads a collector, which no instance's body holds".to_string(),
            ));
        }
    };
    call.expand_pack_operand(ctx, &values);
    Ok(Some(call))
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
