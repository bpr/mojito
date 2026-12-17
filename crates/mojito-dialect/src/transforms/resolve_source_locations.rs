//! `resolve-source-locations`: each `kgen.source_loc` folds to the line,
//! column, and file of the call site it reports.
//!
//! Upstream folds the op where its canonicalizer meets it
//! (`SourceLocOp::fold`, `KGENOpsFolders.cpp`), reading the op's own
//! location chain once inlining has built it. Here it is a pass of its own,
//! run where MIR's `resolve_source_locations` runs, over the chain the op
//! keeps as its `mojito_source_sites`.

use pliron::builtin::op_interfaces::OneResultInterface;
use pliron::context::{Context, Ptr};
use pliron::graph::walkers::{
    IRNode, WALKCONFIG_PREORDER_FORWARD, uninterruptible::immutable::walk_op,
};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_mir::mir::{Const, SourcePoint, inline_frames};
use mojito_types::ct::CtValue;

use crate::kgen::aggregate::StructCreateOp;
use crate::kgen::constant::{ParamConstantOp, SourceLocOp, export_constant, import_constant};
use crate::kgen::types::StructType as LiteralStructType;
use crate::lit::types::StructType;
use crate::types::{ExportContext, PayloadTyArg, read};

/// The pass's name.
pub const PASS_NAME: &str = "resolve-source-locations";

/// `resolve-source-locations`: fold every `kgen.source_loc` nested in the
/// op it runs on ([`fold_source_loc`]).
#[derive(Debug, Default, Clone, Copy)]
pub struct ResolveSourceLocationsPass;

impl Pass for ResolveSourceLocationsPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let mut located = Vec::new();
        walk_op(
            ctx,
            &mut located,
            &WALKCONFIG_PREORDER_FORWARD,
            op,
            |ctx, located: &mut Vec<SourceLocOp>, node| {
                if let IRNode::Operation(op) = node {
                    located.extend(Operation::get_op::<SourceLocOp>(op, ctx));
                }
            },
        );
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(!located.is_empty());
        for op in located {
            fold_source_loc(ctx, op)?;
        }
        Ok(result)
    }
}

/// Replace `op` with the `(line, column, file)` tuple of its site.
///
/// The site is the one `inlineCount` frames out along the op's chain, the
/// walk stopping at the outermost, as upstream's does. One no source text
/// places reports [`SourcePoint::unknown`].
///
/// The tuple is built as MIR's `resolve_source_locations` builds it: a
/// constant of each element, gathered into the `!kgen.struct` its
/// `storage` field holds.
pub fn fold_source_loc(ctx: &mut Context, op: SourceLocOp) -> Result<()> {
    let (Some(count), Some(sites)) = (op.inline_count(ctx), op.sites(ctx)) else {
        return input_err!(
            op.loc(ctx),
            "`kgen.source_loc` carries its `inlineCount` and its `mojito_source_sites`"
        );
    };
    let count = export_constant(ctx, &ExportContext::default(), &count)?;
    let outermost = sites.0.len().saturating_sub(1);
    let point = sites
        .0
        .get(inline_frames(&count).min(outermost))
        .map_or_else(SourcePoint::unknown, |site| site.point.reported());
    let result = op.result_type(ctx);
    let elements = element_types(ctx, result);
    let CtValue::Tuple(values) = point.value() else {
        unreachable!("a source location is a tuple")
    };
    let mut items = Vec::with_capacity(values.len());
    for (ty, value) in elements.iter().zip(values) {
        let constant = import_constant(ctx, &Const::Value(value), *ty)?;
        let constant = ParamConstantOp::new(ctx, constant, *ty);
        items.push(place(ctx, op, constant.get_operation()));
    }
    let storage = LiteralStructType::get(ctx, elements).into();
    let storage = StructCreateOp::new(ctx, items, storage);
    let storage = place(ctx, op, storage.get_operation());
    let tuple = StructCreateOp::new(ctx, vec![storage], result);
    let tuple = place(ctx, op, tuple.get_operation());
    op.get_result(ctx).replace_all_uses_with(ctx, &tuple);
    Operation::erase(op.get_operation(), ctx);
    Ok(())
}

/// The element types of the `Tuple` application `tuple`.
fn element_types(ctx: &Context, tuple: TypeHandle) -> Vec<TypeHandle> {
    read::<StructType>(ctx, tuple)
        .into_iter()
        .flat_map(|tuple| tuple.args)
        .filter_map(|argument| match argument {
            PayloadTyArg::Ty(ty) => Some(ty),
            _ => None,
        })
        .collect()
}

/// `made`, put ahead of `op` at its location, and its one result.
fn place(ctx: &Context, op: SourceLocOp, made: Ptr<Operation>) -> Value {
    made.deref_mut(ctx).set_loc(op.loc(ctx));
    made.insert_before(ctx, op.get_operation());
    made.deref(ctx).get_result(0)
}

#[cfg(test)]
mod tests;
