//! The elaborator's destroys and copies by parts, of storage whose type
//! names no lifecycle member yet runs code (`Variant` storage).
//!
//! - A destroy through `Deinitable`'s witness that its lowering leaves in
//!   place ([`mojito_mir::mir::DestroyLowering::Stays`]) is written as the
//!   destroys of its parts ([`mojito_mir::mir::destroy_storage_by_parts`]):
//!   the storage read, and per alternative whose destroy runs code a
//!   `variant.is` test whose arm destroys the payload through its pointer.
//! - A `mojito.value_copy` naming no constructor is written as the copies
//!   of its alternatives' payloads
//!   ([`mojito_mir::mir::copy_storage_by_parts`]): a `variant.is` switch
//!   whose arm per alternative is that payload's `variant.copy`, naming its
//!   copy constructor.
//!
//! The ops are the shared specializer's
//! ([`Specializer::destroy_storage_by_parts`],
//! [`Specializer::copy_storage_by_parts`]), built once every destroy of the
//! instance is lowered and before its drops, the destroys first, and
//! imported in each site's place. Upstream has no
//! destroy or copy by type: `_DefaultVariantStorage.__deinit__` and
//! `__init__(copy=)` make the same tests in library code, which its
//! elaborator concretizes like any other body. The gap is the bundled
//! `Variant`'s intrinsic storage (R3206).
//!
//! [`Specializer::destroy_storage_by_parts`]: crate::native::mono::Specializer::destroy_storage_by_parts
//! [`Specializer::copy_storage_by_parts`]: crate::native::mono::Specializer::copy_storage_by_parts

use std::collections::HashMap;

use mojito_dialect::PatternRewriter;
use mojito_dialect::export::value_register;
use mojito_dialect::kgen::call::{
    CallOp, CallOpInterface, CallParamOp, FuncSymbolAttr, RaiseEdgeInterface,
};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::location::{fused_location, locate_imported, value_location};
use mojito_dialect::mojito::call::CallAttr;
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::mojito::variant::{VariantCopyOp, set_constructor};
use mojito_dialect::pliron::context::Context;
use mojito_dialect::pliron::location::Location;
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::operation::Operation;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::pliron::r#type::Typed;
use mojito_dialect::pliron::value::{DefiningEntity, Value};
use mojito_dialect::types::export_type;
use mojito_mir::mir::Reg;
use mojito_types::types::Ty;

use super::{Construct, Instantiation, member_symbol, nested_ops};
use crate::native::mono::{ByParts, MonoError, StorageCopy, StorageDestroy};

impl Instantiation<'_, '_, '_, '_> {
    /// Destroy each of `destroys`, in MIR's order, by its parts, once the
    /// instance's destroys are lowered: the ops
    /// [`Specializer::destroy_storage_by_parts`] writes for each imported
    /// before the destroy, at its location, each destructor call naming its
    /// instance, and the destroy erased. The registers count from the
    /// rewriter's next, which resumes past them.
    ///
    /// [`Specializer::destroy_storage_by_parts`]: crate::native::mono::Specializer::destroy_storage_by_parts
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
            if let Some(reference) = reference(call, self.ctx) {
                let operands = HashMap::from([(site.pointer.0.0, reference)]);
                self.import_by_parts(call.get_operation(), &operands, destruction);
            }
        }
        Ok(())
    }

    /// Copy each of `copies`, in MIR's order, by its parts, once its
    /// destroys by parts are lowered: the ops
    /// [`Specializer::copy_storage_by_parts`] writes for each imported
    /// before the copy, at its location, each `variant.copy` naming its copy
    /// constructor's instance, and the copy's result theirs. A copy one of
    /// whose alternatives names nothing stays. The registers count from the
    /// rewriter's next, which resumes past them.
    ///
    /// [`Specializer::copy_storage_by_parts`]: crate::native::mono::Specializer::copy_storage_by_parts
    pub(super) fn copy_by_parts(
        &mut self,
        rewriter: &mut PatternRewriter<'_>,
        copies: Vec<(ValueCopyOp, Ty)>,
    ) -> Result<(), MonoError> {
        let mut sites = Vec::with_capacity(copies.len());
        for (copy, ty) in copies {
            match self.storage_copy(copy, ty) {
                Ok(site) => sites.push((copy, site)),
                Err(detail) => self.refuse(Construct::NotAGeneratorOp, detail),
            }
        }
        if sites.is_empty() {
            return Ok(());
        }
        let (copies, sites): (Vec<ValueCopyOp>, Vec<StorageCopy>) = sites.into_iter().unzip();
        let first = rewriter.next_register().unwrap_or(0);
        let template = self.template.clone();
        let copied = match self
            .answered(|specializer| specializer.copy_storage_by_parts(&template, &sites, first))?
        {
            Ok(copied) => copied,
            Err((construct, detail)) => {
                self.refuse(construct, format!("copying by its parts: {detail}"));
                return Ok(());
            }
        };
        for ((copy, site), copied) in copies.into_iter().zip(&sites).zip(copied) {
            let Some(copied) = copied else {
                continue;
            };
            rewriter.resume_numbering_at(copied.fragment.n_regs);
            let op = copy.get_operation();
            let (source, result) = {
                let operation = op.deref(self.ctx);
                (operation.get_operand(0), operation.get_result(0))
            };
            let span = value_location(self.ctx, result);
            let operands = HashMap::from([(site.source.0.0, source)]);
            if let Some(values) = self.import_by_parts(op, &operands, copied)
                && let Some(&value) = values.get(&site.dest.0)
            {
                // Each register the copy mints takes its result's span.
                for (_, &defined) in values.iter().filter(|(reg, _)| **reg != site.source.0.0) {
                    locate_value(self.ctx, defined, span.clone());
                }
                result.replace_all_uses_with(self.ctx, &value);
                Operation::erase(op, self.ctx);
            }
        }
        Ok(())
    }

    /// The destroy `call` of an `element`, as a site to destroy by its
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

    /// The copy `copy` of `Variant` storage of type `ty`, as a site to copy
    /// by its parts; the detail of one whose registers are unnamed.
    fn storage_copy(&self, copy: ValueCopyOp, ty: Ty) -> Result<StorageCopy, String> {
        let ctx = &*self.ctx;
        let shown = |error: mojito_dialect::pliron::result::Error| error.disp(ctx).to_string();
        let operation = copy.get_operation().deref(ctx);
        let (source, result) = (operation.get_operand(0), operation.get_result(0));
        Ok(StorageCopy {
            source: (Reg(value_register(ctx, source).map_err(shown)?), ty),
            dest: Reg(value_register(ctx, result).map_err(shown)?),
        })
    }

    /// Import `parts` before `op`, the site they stand for, `operands`
    /// giving the values of the registers they read from outside: at `op`'s
    /// location, each call naming the destructor instance it demands and
    /// each `variant.copy` the copy constructor's. A destroy's `op` is
    /// erased; the values the ops define are given, by register.
    fn import_by_parts(
        &mut self,
        op: mojito_dialect::pliron::context::Ptr<Operation>,
        operands: &HashMap<u32, Value>,
        ByParts { fragment, members }: ByParts,
    ) -> Option<HashMap<u32, Value>> {
        let imported = match self.shared.generators.import_ops(
            self.ctx,
            &self.template,
            &fragment,
            op,
            operands,
        ) {
            Ok(imported) => imported,
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                return None;
            }
        };
        let ctx = &mut *self.ctx;
        locate_imported(ctx, &imported.ops, op, None);
        let sites: Vec<_> = imported
            .ops
            .iter()
            .flat_map(|&new| std::iter::once(new).chain(nested_ops(ctx, new)))
            .filter(|&new| {
                Operation::is_op::<CallOp>(new, ctx)
                    || Operation::get_op::<VariantCopyOp>(new, ctx)
                        .is_some_and(|copied| copied.constructor(ctx).is_some())
            })
            .collect();
        if sites.len() != members.len() {
            self.refuse(
                Construct::NotAGeneratorOp,
                format!(
                    "ops by parts naming {} members of {}",
                    sites.len(),
                    members.len()
                ),
            );
            return None;
        }
        for (site, instance) in sites.into_iter().zip(members) {
            let Some(call) = Operation::get_op::<CallOp>(site, ctx) else {
                set_constructor(ctx, site, Some(member_symbol(ctx, &instance)));
                self.references.push(instance);
                continue;
            };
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
        if Operation::is_op::<CallParamOp>(op, ctx) {
            Operation::erase(op, ctx);
        }
        Some(imported.values)
    }
}

/// Give `value`, an op's result, the span `span`, which its op's location
/// fuses.
fn locate_value(ctx: &Context, value: Value, span: Location) {
    let DefiningEntity::Op(op) = value.defining_entity() else {
        return;
    };
    let index = value.find_index(ctx);
    let location = op.deref(ctx).loc().clone();
    let count = op.deref(ctx).get_num_results();
    let mut spans = match &location {
        Location::Fused {
            metadata: None,
            locations,
        } if locations.len() == count + 1 => locations[1..].to_vec(),
        _ => vec![Location::Unknown; count],
    };
    spans[index] = span;
    op.deref_mut(ctx).set_loc(fused_location(&location, spans));
}

/// The reference the destroy `call` destroys through, its leading operand.
fn reference(call: CallParamOp, ctx: &Context) -> Option<Value> {
    call.call_operands(ctx)
        .and_then(|operands| operands.leading)
}
