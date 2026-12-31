//! The slots a body's lowering names by convention: a call result's,
//! an argument anchor's, a binding's spelling, an initializer's
//! `out self`, and the owned variadic pack.

use crate::declaration::FunctionDeclaration;
use mojito_ast::ast::ArgConvention;
use mojito_ast::call::LayoutSlot;
use mojito_common::slot::{SHADOW_SLOT_TAG, VarId};

use crate::call_contract::CalleeSignature;

/// The name prefix of a call-result slot, upstream's synthesized
/// `__call_result_tmp__`.
///
/// A result its callee returns through memory (the checker's
/// `ResultConvention::Slot`) that no destination takes is bound to one such slot
/// at its call, in place when the call cannot raise, and each consumer
/// uses that storage by its own convention: a read parameter, receiver, or
/// operand reads it once, an owned one takes it by a forward at the call's
/// setup (so a raise in a later operand destroys it through the slot), a
/// field read projects it, and a discarded result's slot is dead at its
/// definition. When the result is a copy whose source dies there, copy
/// elision forwards or lends the source's storage instead.
pub const CALL_RESULT_SLOT: &str = "$call_result_tmp_r";

/// The prefix of the slot holding a `pop.store`'s operand (`$store_r<N>`),
/// whose bits the op copies and which dies after it.
pub const STORE_OPERAND_SLOT: &str = "$store_r";

/// The prefix of a call's reference-result slot (`$call_ref_r<N>`).
///
/// The `!lit.ref` a `ref`-returning call yields is stored there, named
/// after the call's register, as a `ref` binding holding the loans its
/// origin names; every value read, place, store, and borrow through the
/// result goes through the slot, so the call is evaluated once.
pub const CALL_REF_SLOT: &str = "$call_ref_r";

/// The prefix of a register-passable argument anchor's slot
/// (`$arg_loan_r<N>`).
///
/// A loan-carrying temporary a call reads in registers is stored there, named
/// after the register holding it, holding its loans, and read back as the
/// operand; a `lit.ownership_use` of the slot after the consuming statement
/// keeps the storage it borrows live across the call. A temporary returned
/// through memory anchors in its call-result slot.
pub const ARG_LOAN_SLOT: &str = "$arg_loan_r";

/// The prefix of a materialized temporary's hidden slot (`$mat_r<N>`).
///
/// A temporary no call-result slot holds is stored there, named after the
/// register holding it, where a reference to it is wanted: upstream's
/// `anonymous` materialization of a register-passable value.
pub const MATERIALIZED_SLOT: &str = "$mat_r";

/// The prefix of a borrowing method receiver's anchor slot
/// (`$view_recv_r<N>`).
///
/// A method call's receiver that is a call result or a constructed view
/// carrying loans is stored there, named after the register holding it,
/// holding its loans, so the storage it borrows outlives the chained call.
pub const VIEW_RECEIVER_SLOT: &str = "$view_recv_r";

/// The prefix of a view conversion's result slot (`$conv_view_r<N>`).
///
/// The slot carries the loan of the place the view constructor borrows
/// until the consuming expression's last use of the view.
pub const VIEW_SLOT: &str = "$conv_view_r";

/// The tag a slot's name carries after its binding's spelling when another
/// binding of the function already holds that spelling (`x$binding12`).
pub const BINDING_SLOT_TAG: &str = "$binding";

/// The source spelling of the binding a slot named `slot` holds: the name
/// without its [`BINDING_SLOT_TAG`] or HIR's [`SHADOW_SLOT_TAG`] suffix.
pub fn binding_slot_spelling(slot: &str) -> &str {
    [BINDING_SLOT_TAG, SHADOW_SLOT_TAG]
        .into_iter()
        .find_map(|tag| {
            slot.rsplit_once(tag).filter(|(spelling, id)| {
                !spelling.is_empty() && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
            })
        })
        .map_or(slot, |(spelling, _)| spelling)
}

/// The slot of the `out self` of the body `name`, whose first `params`
/// slots of those named `names` are its parameters, and whose signature is
/// `signature`.
///
/// It is the `byref_result` parameter when its declaration passes the
/// result in memory, else the first slot after the parameters, which every
/// exit returns. `None` for any function but an initializer.
#[must_use]
pub fn out_self_slot_of(
    name: &str,
    params: usize,
    names: &[String],
    signature: &CalleeSignature,
) -> Option<VarId> {
    if !mojito_symbol::symbol::is_initializer_symbol(name) {
        return None;
    }
    let slot = params.checked_sub(usize::from(signature.result.is_some()))?;
    (names.get(slot).map(String::as_str) == Some("self"))
        .then(|| VarId::try_from(slot).ok())
        .flatten()
}

/// Whether `declaration`, of the function `name`, is an initializer's,
/// whose `out self` is its result: an initializer symbol
/// ([`mojito_symbol::symbol::is_initializer_symbol`]) declaring no
/// receiver.
#[must_use]
pub fn returns_out_self(name: &str, declaration: &FunctionDeclaration) -> bool {
    mojito_symbol::symbol::is_initializer_symbol(name) && !declaration.has_receiver
}

/// [`returns_out_self`] of the function `name`, whose signature is
/// `signature`.
#[must_use]
pub fn signature_returns_out_self(name: &str, signature: &CalleeSignature) -> bool {
    mojito_symbol::symbol::is_initializer_symbol(name) && signature.receiver.is_none()
}

/// The variable slot holding the owning (`var`) positional collector of a
/// body of `signature`. Its elements are destroyed last to first, unlike a
/// `Tuple`'s storage.
#[must_use]
pub fn owned_pack_slot(signature: &CalleeSignature) -> Option<VarId> {
    signature
        .collector
        .filter(|collector| collector.convention == Some(ArgConvention::Var))?;
    let index = signature.layout.position(LayoutSlot::Variadic)?;
    VarId::try_from(usize::from(signature.receiver.is_some()) + index).ok()
}
