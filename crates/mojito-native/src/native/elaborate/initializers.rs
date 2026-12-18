//! The elaborator's initializer witnesses: a `kgen.call_param` of an
//! initializer's witness, which takes no receiver (`T()`, `Ts[i]()`,
//! `T(copy=x)`), folded into the bound type's construction by the code
//! `mono` folds it with ([`Specializer::construct_initializer`]): a
//! scalar's zero, the `kgen.call` of the member the conformance records,
//! or a value copy, reading an addressed source first.
//!
//! The fold runs where `mono`'s does, whose text each instance is checked
//! against: once before the walk, over the whole body, for every call the
//! instance's bindings close, its reads numbered past the template's
//! registers and the destroy constants, untaken arms and `comptime for`
//! bodies included; then once per `comptime for` clone, after its walk and
//! before its constructions are minted, for each call its iteration closes.
//! A call left unfolded fails the run in `mono`'s words. Upstream instead
//! concretizes the call where `processCallOp` reaches it
//! (`Elaborator.cpp:913`), making it the `kgen.call` of the witness's member
//! (`KGENOps.cpp:769`), a scalar's `__init__` among them (R3324).

use std::collections::HashMap;

use mojito_dialect::export::{mir_ordered_ops, value_register};
use mojito_dialect::kgen::call::{CallOp, CallParamOp, RaiseEdgeInterface};
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::named_register_bound;
use mojito_dialect::pliron::context::{Context, Ptr};
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::operation::Operation;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::pliron::r#type::Typed;
use mojito_dialect::pliron::value::Value;
use mojito_dialect::types::export_type;
use mojito_mir::mir::{MirWitness, Reg, is_destroy_requirement};
use mojito_types::types::Ty;

use super::{Construct, Instantiation, PendingInitializer, locate_imported};
use crate::native::mono::{Bindings, InitializerSite, MonoError, Specializer};

impl Instantiation<'_, '_, '_, '_> {
    /// Fold each initializer witness call of `instance` that `bindings`
    /// close, in MIR's order, before the walk, as `mono` folds each at
    /// template time (`default_construct_parameters`): the reads take the
    /// registers past the template's and the destroy constants, and every
    /// register the walk counts follows them. The walk then meets the
    /// imported ops as it meets any of the template's.
    pub(super) fn fold_initializers(
        &mut self,
        instance: Ptr<Operation>,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let calls: Vec<CallParamOp> = mir_ordered_ops(self.ctx, instance)
            .into_iter()
            .filter_map(|op| initializer_witness(self.ctx, op))
            .collect();
        if calls.is_empty() {
            return Ok(());
        }
        let mut next = named_register_bound(self.ctx, instance).unwrap_or(0);
        for call in calls {
            if let Some(folded) = self.construct_at(call, bindings, next)? {
                next = folded.n_regs;
            }
        }
        Ok(())
    }

    /// Fold each initializer witness call a clone's walk met under its
    /// iteration's bindings, as `mono` folds a clone's once its nested
    /// loops are unrolled: the reads count from the instance's running
    /// count, each member call is bound and its instance demanded, and each
    /// value copy joins the lifecycle sites where the call stood.
    pub(super) fn fold_clone_initializers(
        &mut self,
        pending: Vec<PendingInitializer>,
    ) -> Result<(), MonoError> {
        let mut inserted = 0;
        for PendingInitializer { call, bindings, at } in pending {
            let first = self.next_register.unwrap_or(0);
            let Some(Folded { ops, n_regs }) = self.construct_at(call, &bindings, first)? else {
                continue;
            };
            self.next_register = Some(n_regs);
            for op in ops {
                if let Some(call) = Operation::get_op::<CallOp>(op, self.ctx) {
                    self.bind_call(call, &bindings)?;
                } else if Operation::is_op::<ValueCopyOp>(op, self.ctx) {
                    self.lifecycle.insert(at + inserted, op);
                    inserted += 1;
                }
            }
        }
        Ok(())
    }

    /// Fail the run on the first initializer witness call `instance` still
    /// holds once its walk ends, as `mono` rejects a call no fold closed
    /// (`reject_unconstructed`).
    pub(super) fn reject_unconstructed(&self, instance: Ptr<Operation>) -> Result<(), MonoError> {
        let left = mir_ordered_ops(self.ctx, instance)
            .into_iter()
            .filter_map(|op| initializer_witness(self.ctx, op))
            .find_map(|call| self.witness(call).ok());
        left.map_or(Ok(()), |witness| {
            Err(Specializer::unconstructed(&self.template, &witness))
        })
    }

    /// Fold the initializer witness `call` under `bindings` into the
    /// construction `mono` builds for it, a read counting from `first`: its
    /// ops imported before `call` at its location, `call`'s result replaced
    /// by the value they define, and `call` erased. The ops and the
    /// register count past them; `None` while the call stays open, or once
    /// it is refused.
    fn construct_at(
        &mut self,
        call: CallParamOp,
        bindings: &Bindings,
        first: u32,
    ) -> Result<Option<Folded>, MonoError> {
        let FoldSite {
            witness,
            dest,
            args,
            result,
        } = match self.fold_site(call) {
            Ok(site) => site,
            Err(detail) => {
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(None);
            }
        };
        let site = InitializerSite {
            witness: &witness,
            dest,
            args: &args,
            first_register: first,
        };
        let template = self.template.clone();
        let fragment = match self
            .answered(|specializer| specializer.construct_initializer(&template, &site, bindings))?
        {
            Ok(Some(fragment)) => fragment,
            Ok(None) => return Ok(None),
            Err((construct, detail)) => {
                self.refuse(
                    construct,
                    format!("constructing `{}`: {detail}", witness.ty),
                );
                return Ok(None);
            }
        };
        let op = call.get_operation();
        let operands: HashMap<u32, Value> = args
            .iter()
            .zip(call_arguments(self.ctx, call))
            .map(|((reg, _), value)| (reg.0, value))
            .collect();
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
                return Ok(None);
            }
        };
        let ctx = &mut *self.ctx;
        let Some(&value) = imported.values.get(&site.dest.0.0) else {
            self.refuse(
                Construct::NotAGeneratorOp,
                format!("a construction defines no `%r{}`", site.dest.0.0),
            );
            return Ok(None);
        };
        locate_imported(ctx, &imported.ops, op, Some((result, value)));
        result.replace_all_uses_with(ctx, &value);
        Operation::erase(op, ctx);
        Ok(Some(Folded {
            ops: imported.ops,
            n_regs: fragment.n_regs,
        }))
    }

    /// What `mono` folds of the initializer witness `call`, as its body
    /// holds it; the detail of what does not export.
    fn fold_site(&self, call: CallParamOp) -> Result<FoldSite, String> {
        let ctx = &*self.ctx;
        let shown = |error: mojito_dialect::pliron::result::Error| error.disp(ctx).to_string();
        let witness = self.witness(call)?;
        let typed = |value: Value| -> Result<(Reg, Ty), String> {
            Ok((
                Reg(value_register(ctx, value).map_err(shown)?),
                export_type(ctx, self.params, value.get_type(ctx)).map_err(shown)?,
            ))
        };
        let result = call
            .value_result(ctx)
            .ok_or_else(|| "an initializer witness call without its result".to_string())?;
        let args = call_arguments(ctx, call)
            .into_iter()
            .map(typed)
            .collect::<Result<_, _>>()?;
        Ok(FoldSite {
            witness,
            dest: typed(result)?,
            args,
            result,
        })
    }

    /// The witness the initializer witness `call` calls, as MIR holds it;
    /// the detail of one that does not export.
    fn witness(&self, call: CallParamOp) -> Result<MirWitness, String> {
        let ctx = &*self.ctx;
        call.callee(ctx)
            .ok_or_else(|| "an initializer witness call without its witness".to_string())?
            .export(ctx, self.params)
            .map_err(|error| error.disp(ctx).to_string())
    }
}

/// What a fold imported in place of its call: the ops, and the register
/// count past them.
struct Folded {
    ops: Vec<Ptr<Operation>>,
    n_regs: u32,
}

/// An initializer witness call as `mono` folds it, its registers and
/// types as the body holds them.
struct FoldSite {
    witness: MirWitness,
    /// The result's register and type.
    dest: (Reg, Ty),
    /// Each operand's register and type.
    args: Vec<(Reg, Ty)>,
    result: Value,
}

/// The `kgen.call_param` of an initializer's witness `op` is, which takes
/// no receiver; `None` for any other op.
fn initializer_witness(ctx: &Context, op: Ptr<Operation>) -> Option<CallParamOp> {
    Operation::get_op::<CallParamOp>(op, ctx).filter(|call| {
        call.gap(ctx).is_some_and(|gap| !gap.receiver)
            && call
                .callee(ctx)
                .is_some_and(|witness| !is_destroy_requirement(&witness.witness_name))
    })
}

/// The operands `call` passes its initializer.
fn call_arguments(ctx: &Context, call: CallParamOp) -> Vec<Value> {
    call.call_operands(ctx)
        .map_or_else(Vec::new, |operands| operands.arguments)
}
