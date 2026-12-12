//! Gaps of the atomic, external-call, and LLVM-intrinsic ops.
//!
//! - `mojito_none_result` is the `NoneType` register MIR's `atomic store`,
//!   `atomic fence`, `void` `external_call`, and result-less
//!   `llvm.intrinsic` define, where upstream's op yields nothing. The op
//!   carries the register's number; the register is one no value defines,
//!   which the body's gap keeps with its type and span, and which nothing
//!   reads.
//! - `mojito_ordering_form`, `mojito_failure_ordering_form`,
//!   `mojito_syncscope_form`, `mojito_intrin_form`, and
//!   `mojito_has_side_effects_form` are an attribute constant's MIR form,
//!   where its value alone reads as another
//!   ([`crate::mojito::constant::ConstFormAttr`]).

use pliron::builtin::attributes::IntegerAttr;
use pliron::context::{Context, Ptr};
use pliron::operation::Operation;

use mojito_mir::mir::Reg;

use crate::pop::memory::index_attr;

pliron::dict_key!(
    /// The key of the `NoneType` register an op that yields nothing
    /// defines in MIR ([`IntegerAttr`], `index`).
    ATTR_KEY_MOJITO_NONE_RESULT,
    "mojito_none_result"
);
pliron::dict_key!(
    /// The key of an `ordering` or a `success_ordering` constant's form.
    ATTR_KEY_MOJITO_ORDERING_FORM,
    "mojito_ordering_form"
);
pliron::dict_key!(
    /// The key of a `failure_ordering` constant's form.
    ATTR_KEY_MOJITO_FAILURE_ORDERING_FORM,
    "mojito_failure_ordering_form"
);
pliron::dict_key!(
    /// The key of a `syncscope` constant's form.
    ATTR_KEY_MOJITO_SYNCSCOPE_FORM,
    "mojito_syncscope_form"
);
pliron::dict_key!(
    /// The key of a `pop.call_llvm_intrinsic`'s `intrin` constant's form.
    ATTR_KEY_MOJITO_INTRIN_FORM,
    "mojito_intrin_form"
);
pliron::dict_key!(
    /// The key of a `pop.call_llvm_intrinsic`'s `hasSideEffects`
    /// constant's form.
    ATTR_KEY_MOJITO_HAS_SIDE_EFFECTS_FORM,
    "mojito_has_side_effects_form"
);

/// The `NoneType` register `op` defines in MIR though it yields nothing.
pub fn none_result(ctx: &Context, op: Ptr<Operation>) -> Option<Reg> {
    op.deref(ctx)
        .attributes
        .get::<IntegerAttr>(&ATTR_KEY_MOJITO_NONE_RESULT)
        .and_then(|attr| u32::try_from(attr.value().to_u64()).ok())
        .map(Reg)
}

/// Record `reg` as the `NoneType` register `op` defines in MIR.
pub fn set_none_result(ctx: &Context, op: Ptr<Operation>, reg: Reg) {
    let attr = index_attr(ctx, u64::from(reg.0));
    op.deref_mut(ctx)
        .attributes
        .set(ATTR_KEY_MOJITO_NONE_RESULT.clone(), attr);
}
