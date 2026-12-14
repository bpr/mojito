//! Gaps of the atomic, external-call, and LLVM-intrinsic ops.
//!
//! - `mojito_ordering_form`, `mojito_failure_ordering_form`,
//!   `mojito_syncscope_form`, `mojito_intrin_form`, and
//!   `mojito_has_side_effects_form` are an attribute constant's MIR form,
//!   where its value alone reads as another
//!   ([`crate::mojito::constant::ConstFormAttr`]).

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
