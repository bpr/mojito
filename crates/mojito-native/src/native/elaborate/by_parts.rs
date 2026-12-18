//! The elaborator's destroys by parts: a destroy through `Deinitable`'s
//! witness of storage whose type names no destructor yet runs code
//! (`Variant` storage), which `mono` leaves in place
//! ([`mojito_mir::mir::DestroyLowering::Stays`]) and then writes as the
//! destroys of its parts (`expand_by_type_drops`): the storage read, and per
//! alternative whose destroy runs code a `variant.is` test whose arm
//! destroys the payload through its pointer.
//!
//! The ops are `mono`'s own ([`Specializer::destroy_storage_by_parts`],
//! [`mojito_mir::mir::destroy_storage_by_parts`]), built once every destroy
//! of the instance is lowered and before its drops, where `mono` expands
//! them, and imported in each destroy's place. Upstream has no destroy by
//! type: `_DefaultVariantStorage.__deinit__` makes the same tests in
//! library code, which its elaborator concretizes like any other body. The
//! gap is the bundled `Variant`'s intrinsic storage (R3206).

use std::collections::HashMap;

use mojito_dialect::PatternRewriter;
use mojito_dialect::export::value_register;
use mojito_dialect::kgen::call::{
    CallOp, CallOpInterface, CallParamOp, FuncSymbolAttr, RaiseEdgeInterface,
};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::mojito::call::CallAttr;
use mojito_dialect::pliron::context::Context;
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::operation::Operation;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::pliron::r#type::Typed;
use mojito_dialect::pliron::value::Value;
use mojito_dialect::types::export_type;
use mojito_mir::mir::Reg;
use mojito_types::types::Ty;

use super::{Construct, Instantiation, locate_imported, nested_ops};
use crate::native::mono::{MonoError, StorageDestroy, StorageDestruction};

impl Instantiation<'_, '_, '_, '_> {
    /// Destroy each of `destroys`, in MIR's order, by its parts, as `mono`
    /// does once its first `lower_instance_consumes` is done: the ops it
    /// writes for each imported before the destroy, at its location, each
    /// destructor call naming its instance, and the destroy erased. The
    /// registers count from the rewriter's next, which resumes past them.
    pub(super) fn destroy_by_parts(
        &mut self,
        rewriter: &mut PatternRewriter<'_>,
        destroys: Vec<(CallParamOp, Ty)>,
    ) -> Result<(), MonoError> {
        let mut sites = Vec::with_capacity(destroys.len());
        for (call, element) in destroys {
            match self.storage_destroy(call, element) {
                Ok(site) => sites.push((call, site)),
                Err(detail) => self.refuse(Construct::NotAGeneratorOp, detail),
            }
        }
        if sites.is_empty() {
            return Ok(());
        }
        let (calls, sites): (Vec<CallParamOp>, Vec<StorageDestroy>) = sites.into_iter().unzip();
        let first = rewriter.next_register().unwrap_or(0);
        let template = self.template.clone();
        let destructions = match self.answered(|specializer| {
            specializer.destroy_storage_by_parts(&template, &sites, first)
        })? {
            Ok(destructions) => destructions,
            Err((construct, detail)) => {
                self.refuse(construct, format!("destroying by its parts: {detail}"));
                return Ok(());
            }
        };
        for ((call, site), destruction) in calls.into_iter().zip(&sites).zip(destructions) {
            let Some(destruction) = destruction else {
                self.refuse(
                    Construct::NotAGeneratorOp,
                    format!(
                        "destroying `{}` by its parts reaches a part naming nothing",
                        site.element
                    ),
                );
                continue;
            };
            rewriter.resume_numbering_at(destruction.fragment.n_regs);
            self.import_destruction(call, site, destruction);
        }
        Ok(())
    }

    /// The destroy `call` of an `element`, as `mono` destroys it by its
    /// parts; the detail of one whose result is read or whose reference
    /// does not export.
    fn storage_destroy(&self, call: CallParamOp, element: Ty) -> Result<StorageDestroy, String> {
        let ctx = &*self.ctx;
        let shown = |error: mojito_dialect::pliron::result::Error| error.disp(ctx).to_string();
        if call
            .value_result(ctx)
            .is_some_and(|result| result.num_uses(ctx) > 0)
        {
            return Err(format!("a destroy of `{element}` whose result is read"));
        }
        let reference = reference(call, ctx)
            .ok_or_else(|| format!("a destroy of `{element}` without its reference"))?;
        Ok(StorageDestroy {
            pointer: (
                Reg(value_register(ctx, reference).map_err(shown)?),
                export_type(ctx, self.params, reference.get_type(ctx)).map_err(shown)?,
            ),
            element,
        })
    }

    /// Import `destruction` in place of the destroy `call` of `site`: its
    /// ops before `call` at `call`'s location, each call naming the
    /// destructor instance it demands, and `call` erased.
    fn import_destruction(
        &mut self,
        call: CallParamOp,
        site: &StorageDestroy,
        StorageDestruction { fragment, callees }: StorageDestruction,
    ) {
        let op = call.get_operation();
        let Some(reference) = reference(call, self.ctx) else {
            return;
        };
        let operands = HashMap::from([(site.pointer.0.0, reference)]);
        let imported = match self.shared.generators.import_ops(
            self.ctx,
            &self.template,
            &fragment,
            op,
            &operands,
        ) {
            Ok(imported) => imported,
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                return;
            }
        };
        let ctx = &mut *self.ctx;
        locate_imported(ctx, &imported.ops, op, None);
        let calls: Vec<CallOp> = imported
            .ops
            .iter()
            .flat_map(|&new| std::iter::once(new).chain(nested_ops(ctx, new)))
            .filter_map(|new| Operation::get_op::<CallOp>(new, ctx))
            .collect();
        if calls.len() != callees.len() {
            self.refuse(
                Construct::NotAGeneratorOp,
                format!(
                    "a destroy by parts making {} calls of {} destructors",
                    calls.len(),
                    callees.len()
                ),
            );
            return;
        }
        for (call, instance) in calls.into_iter().zip(callees) {
            let (Some(callee), Some(gap)) = (call.callee(ctx), call.gap(ctx)) else {
                continue;
            };
            call.set_callee(
                ctx,
                FuncSymbolAttr {
                    symbol: instance.clone(),
                    arguments: Vec::new(),
                    signature: callee.signature,
                },
                CallAttr {
                    receiver: OptionalType::Absent,
                    spread: gap.spread,
                    param_args: Vec::new(),
                },
            );
            self.calls.push((call, instance));
        }
        Operation::erase(op, ctx);
    }
}

/// The reference the destroy `call` destroys through, its leading operand.
fn reference(call: CallParamOp, ctx: &Context) -> Option<Value> {
    call.call_operands(ctx)
        .and_then(|operands| operands.leading)
}
