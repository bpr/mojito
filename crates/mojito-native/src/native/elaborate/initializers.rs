//! The elaborator's initializer witnesses: a `kgen.call_param` of an
//! initializer's witness, which takes no receiver (`T()`, `Ts[i]()`,
//! `T(copy=x)`), folded into the bound type's construction
//! ([`Specializer::initializer_construction`]): a scalar's zero, the
//! `kgen.call` of the member the conformance records, or a value copy,
//! reading an addressed source first, which
//! [`mojito_dialect::transforms::initializers::construct`] writes in the
//! call's place, as it does for `inline-parametric`.
//!
//! The fold runs once before the walk, over the whole body, for every call
//! the instance's bindings close, its reads numbered past the template's
//! registers and the destroy constants, untaken arms and `comptime for`
//! bodies included; then once per `comptime for` clone, after its walk and
//! before its constructions are minted, for each call its iteration closes.
//! A call left unfolded fails the run ([`Specializer::unconstructed`]).
//! Upstream instead concretizes the call where `processCallOp` reaches it
//! (`Elaborator.cpp:913`), making it the `kgen.call` of the witness's member
//! (`KGENOps.cpp:769`), a scalar's `__init__` among them (R3324).

use mojito_dialect::export::mir_ordered_ops;
use mojito_dialect::kgen::call::{CallOp, CallParamOp};
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::pliron::context::Ptr;
use mojito_dialect::pliron::operation::Operation;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::transforms::initializers::{
    called_witness, construct, fold_site, initializer_witness,
};
use mojito_mir::mir::MirWitness;

use super::{Construct, Instantiation, PendingInitializer};
use crate::native::mono::{Bindings, MonoError, Specializer};

impl Instantiation<'_, '_, '_, '_> {
    /// Fold each initializer witness call of `instance` that `bindings`
    /// close, in MIR's order, before the walk: the reads take the registers
    /// past the template's and the destroy constants, and every register the
    /// walk counts follows them. The walk then meets the ops made as it
    /// meets any of the template's.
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
        self.prime_registers(instance);
        for call in calls {
            self.construct_at(call, bindings)?;
        }
        Ok(())
    }

    /// Fold each initializer witness call a clone's walk met under its
    /// iteration's bindings, once its nested loops are unrolled: the reads
    /// count from the instance's running count, each member call is bound
    /// and its instance demanded, and each value copy joins the lifecycle
    /// sites where the call stood.
    pub(super) fn fold_clone_initializers(
        &mut self,
        pending: Vec<PendingInitializer>,
    ) -> Result<(), MonoError> {
        let mut inserted = 0;
        for PendingInitializer { call, bindings, at } in pending {
            let Some(made) = self.construct_at(call, &bindings)? else {
                continue;
            };
            if let Some(call) = Operation::get_op::<CallOp>(made, self.ctx) {
                self.bind_call(call, &bindings)?;
            } else if Operation::is_op::<ValueCopyOp>(made, self.ctx) {
                self.lifecycle.insert(at + inserted, made);
                inserted += 1;
            }
        }
        Ok(())
    }

    /// Fail the run on the first initializer witness call `instance` still
    /// holds once its walk ends ([`Specializer::unconstructed`]).
    pub(super) fn reject_unconstructed(&self, instance: Ptr<Operation>) -> Result<(), MonoError> {
        let left = mir_ordered_ops(self.ctx, instance)
            .into_iter()
            .filter_map(|op| initializer_witness(self.ctx, op))
            .find_map(|call| self.witness(call).ok());
        left.map_or(Ok(()), |witness| {
            Err(Specializer::unconstructed(&self.template, &witness))
        })
    }

    /// Fold the initializer witness `call` under `bindings` into its type's
    /// construction ([`Specializer::initializer_construction`]), in its
    /// place. The op defining the value that stands for the call's result;
    /// `None` while the call stays open, or once it is refused.
    fn construct_at(
        &mut self,
        call: CallParamOp,
        bindings: &Bindings,
    ) -> Result<Option<Ptr<Operation>>, MonoError> {
        let site = match fold_site(self.ctx, self.params, call) {
            Ok(site) => site,
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(None);
            }
        };
        let (template, operands) = (self.template.clone(), site.args.len());
        let construction = match self.answered(|specializer| {
            specializer.initializer_construction(&template, (&site.witness, operands), bindings)
        })? {
            Ok(Some(construction)) => construction,
            Ok(None) => return Ok(None),
            Err((construct, detail)) => {
                self.refuse(
                    construct,
                    format!("constructing `{}`: {detail}", site.witness.ty),
                );
                return Ok(None);
            }
        };
        let declarations = self.specializer.source_declarations();
        let made = self.rewriting(|ctx, rewriter| {
            construct(ctx, rewriter, (call, &site), construction, declarations)
        });
        match made {
            Ok(made) => Ok(Some(made)),
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                Ok(None)
            }
        }
    }

    /// The witness the initializer witness `call` calls, as MIR holds it;
    /// the detail of one that does not export.
    fn witness(&self, call: CallParamOp) -> Result<MirWitness, String> {
        called_witness(self.ctx, self.params, call)
            .map_err(|error| error.disp(self.ctx).to_string())
    }
}
