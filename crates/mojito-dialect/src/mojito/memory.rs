//! The gap of the memory ops: `mojito.pointer_convert`, the address
//! retyping upstream spells with a `Pointer`'s `kgen.struct.create` and
//! `kgen.struct.extract`.
//!
//! `mojito.pointer_convert` ([`PointerConvertOp`]) retypes an address
//! among a `Pointer`, a `!kgen.pointer`, and a `!lit.ref`. Upstream's
//! `lit.ref.to_pointer` ([`crate::lit::pointer`]) is the one form an op
//! names; a `Pointer` is a one-field struct upstream builds and reads.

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

use crate::effects::{MemoryEffectsInterface, side_effects};
use crate::hlcf::ops::new_op;
use crate::lit::pointer::is_reference_pointer;
use crate::pop::memory::address_element;

/// `mojito.pointer_convert`: its operand's address retyped among a
/// `Pointer`, a `!kgen.pointer`, and a `!lit.ref` of one element, as MIR's
/// `pointer.convert` does, where no `lit.ref.to_pointer` stands for it.
#[pliron_op(
    name = "mojito.pointer_convert",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct PointerConvertOp;

impl PointerConvertOp {
    /// `value` retyped to `result`.
    pub fn new(ctx: &mut Context, value: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![value], 0)
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for PointerConvertOp {
    fn core_mnemonic(&self) -> &'static str {
        "pointer.convert"
    }
}

#[op_interface_impl]
impl SideEffects for PointerConvertOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        side_effects(self.effects())
    }
}

impl Verify for PointerConvertOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let from = self.get_operand(ctx).get_type(ctx);
        let to = self.result_type(ctx);
        if address_element(ctx, from).is_none() || address_element(ctx, to).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_convert` from {} to {} is not among `Pointer`, `!kgen.pointer`, and `!lit.ref`",
                from.disp(ctx),
                to.disp(ctx)
            );
        }
        if is_reference_pointer(ctx, from, to) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.pointer_convert` from {} to its pointer is `lit.ref_to_pointer`",
                from.disp(ctx)
            );
        }
        Ok(())
    }
}
