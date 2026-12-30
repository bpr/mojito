//! The elaborator's destroys and copies by parts, of storage whose type
//! names no lifecycle member yet runs code (`Variant` storage).
//!
//! - A destroy through `Deinitable`'s witness that its lowering leaves in
//!   place ([`mojito_dialect::consumes::DestroyLowering::Stays`]) is written as the
//!   destroys of its parts (`Specializer::storage_destruction`): the storage
//!   read, and per alternative whose destroy runs code a `kgen.variant_is`
//!   test whose arm destroys the payload through its pointer.
//! - A `mojito.value_copy` naming no constructor is written as the copies of
//!   its alternatives' payloads (`Specializer::payload_constructors`): a
//!   `kgen.variant_is` switch whose arm per alternative is that payload's
//!   `mojito.variant_copy`, naming its copy constructor.
//!
//! The specializer names the member instances, demanding each, and
//! [`mojito_dialect::transforms::storage_parts`] writes the ops in the
//! site's place, once every destroy of the instance is lowered and before
//! its drops, the destroys first. Upstream has no destroy or copy by type:
//! `_DefaultVariantStorage.__deinit__` and `__init__(copy=)` make the same
//! tests in library code, which its elaborator concretizes like any other
//! body. The gap is the bundled `Variant`'s intrinsic storage (R3206).

use mojito_dialect::PatternRewriter;
use mojito_dialect::kgen::call::{CallParamOp, RaiseEdgeInterface};
use mojito_dialect::kgen::param::domain::spelled_type;
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::pliron::r#type::Typed;
use mojito_dialect::transforms::storage_parts::{copy_storage, destroy_storage};

use super::{Construct, Instantiation};
use crate::native::mono::MonoError;

impl Instantiation<'_, '_, '_, '_> {
    /// Destroy each of `destroys`, in source order, by its parts, once the
    /// instance's destroys are lowered, each destructor call made one of the
    /// instance's calls.
    pub(super) fn destroy_by_parts(
        &mut self,
        rewriter: &mut PatternRewriter<'_>,
        destroys: Vec<CallParamOp>,
    ) -> Result<(), MonoError> {
        let template = self.template.clone();
        for call in destroys {
            let Some(storage) = call
                .callee(self.ctx)
                .map(|witness| witness.subject(self.ctx))
            else {
                continue;
            };
            if call
                .value_result(self.ctx)
                .is_some_and(|result| result.num_uses(self.ctx) > 0)
            {
                self.refuse(
                    Construct::NotAGeneratorOp,
                    format!(
                        "a destroy of `{}` whose result is read",
                        spelled_type(self.ctx, storage)
                    ),
                );
                continue;
            }
            let destruction = match self.answered(|ctx, specializer| {
                specializer.storage_destruction(ctx, &template, storage)
            })? {
                Ok(Some(destruction)) => destruction,
                Ok(None) => {
                    self.refuse(
                        Construct::NotAGeneratorOp,
                        format!(
                            "destroying `{}` by its parts reaches a part naming nothing",
                            spelled_type(self.ctx, storage)
                        ),
                    );
                    continue;
                }
                Err((construct, detail)) => {
                    self.refuse(construct, format!("destroying by its parts: {detail}"));
                    continue;
                }
            };
            match destroy_storage(self.ctx, rewriter, call, (storage, &destruction)) {
                Ok(calls) => self.calls.extend(
                    calls
                        .into_iter()
                        .map(|(call, destructor)| (call, destructor.to_string())),
                ),
                Err(error) => {
                    let detail = error.disp(self.ctx).to_string();
                    self.refuse(Construct::NotAGeneratorOp, detail);
                }
            }
        }
        Ok(())
    }

    /// Copy each of `copies`, in source order, by its parts, once its destroys
    /// by parts are lowered, each copy constructor a payload's copy names one
    /// of the instance's references. A copy one of whose alternatives names
    /// nothing stays.
    pub(super) fn copy_by_parts(
        &mut self,
        rewriter: &mut PatternRewriter<'_>,
        copies: Vec<ValueCopyOp>,
    ) -> Result<(), MonoError> {
        let template = self.template.clone();
        for copy in copies {
            let storage = copy
                .get_operation()
                .deref(self.ctx)
                .get_result(0)
                .get_type(self.ctx);
            let constructors = match self.answered(|ctx, specializer| {
                specializer.payload_constructors(ctx, &template, storage)
            })? {
                Ok(Some(constructors)) => constructors,
                Ok(None) => continue,
                Err((construct, detail)) => {
                    self.refuse(construct, format!("copying by its parts: {detail}"));
                    continue;
                }
            };
            match copy_storage(self.ctx, rewriter, copy, &constructors) {
                Ok(()) => self.references.extend(
                    constructors
                        .into_iter()
                        .flatten()
                        .map(|constructor| constructor.to_string()),
                ),
                Err(error) => {
                    let detail = error.disp(self.ctx).to_string();
                    self.refuse(Construct::NotAGeneratorOp, detail);
                }
            }
        }
        Ok(())
    }
}
