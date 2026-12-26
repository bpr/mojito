//! Upstream LIT's `lit.ref.to_pointer` (`LITOps.td`), spelled
//! `lit.ref_to_pointer`: the `!kgen.pointer` a `!lit.ref` is, as
//! `LowerLIT` exposes a reference's address.
//!
//! The conversion of a reference to its pointer is this op; the others are the
//! `mojito.pointer_convert` gap ([`crate::mojito::memory`]).

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::op::Op;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use super::types::RefType;
use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult};
use crate::hlcf::ops::new_op;
use crate::kgen::types::PointerType;
use crate::mojito::memory::fold_conversion;
use crate::pop::memory::accessible_as;
use crate::types::{dyn_cast, isa};
use mojito_ir::effects::Effects;

/// `lit.ref.to_pointer`: the `!kgen.pointer` its `!lit.ref` operand is.
#[pliron_op(
    name = "lit.ref_to_pointer",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct RefToPointerOp;

impl RefToPointerOp {
    /// The pointer `reference` is, typed `result`.
    pub fn new(ctx: &mut Context, reference: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![reference], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for RefToPointerOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

#[op_interface_impl]
impl SideEffects for RefToPointerOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

#[op_interface_impl]
impl FoldInterface for RefToPointerOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        fold_conversion(ctx, self.get_operation(), adaptor)
    }
}

/// Upstream's `RefPointerType` constraint: the result is the operand's
/// `getAsPointerType()`, origins aside ([`accessible_as`]). Upstream's
/// lowered types hold no origins, so a promoted value of the reference's
/// type with other origins (`mem-2-reg`) is the same pointer.
impl Verify for RefToPointerOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let reference = self.get_operand(ctx).get_type(ctx);
        let pointer = self.result_type(ctx);
        if !isa::<RefType>(ctx, reference) {
            return verify_err!(
                self.loc(ctx),
                "`lit.ref_to_pointer` takes a `!lit.ref`, not {}",
                reference.disp(ctx)
            );
        }
        let as_pointer = dyn_cast::<RefType>(ctx, reference).map(|reference| {
            PointerType::get(ctx, reference.referent, reference.address_space.clone()).to_handle()
        });
        if !as_pointer.is_some_and(|as_pointer| accessible_as(ctx, pointer, as_pointer)) {
            return verify_err!(
                self.loc(ctx),
                "`lit.ref_to_pointer` of {} yields its `!kgen.pointer`, not {}",
                reference.disp(ctx),
                pointer.disp(ctx)
            );
        }
        Ok(())
    }
}

/// Whether `pointer` is the `!kgen.pointer` the `!lit.ref` `reference`
/// is: its referent in its address space (upstream's
/// `RefType::getAsPointerType`).
pub fn is_reference_pointer(ctx: &Context, reference: TypeHandle, pointer: TypeHandle) -> bool {
    dyn_cast::<RefType>(ctx, reference).is_some_and(|reference| {
        PointerType::get(ctx, reference.referent, reference.address_space.clone()).to_handle()
            == pointer
    })
}
