//! How a checked call binds its operands, as its contract says.
//!
//! Each operand binds the parameter its callee declares for it
//! ([`OperandBinding`]), its receiver read by value or passed by address
//! ([`receiver_by_address`]). What a callee's declaration alone decides is
//! [`mojito_dialect::call_bindings`]'s.

use mojito_ast::ast::ArgConvention;
use mojito_checked::checked::{CheckedCallArgumentSource, CheckedCallContract};
use mojito_dialect::lit::types::OriginMutSlot;

/// How a call operand binds the parameter its call's selected callee
/// declares for it.
///
/// Upstream's call emission reads each argument's convention off the
/// callee's signature. An operand no binding names (a
/// `mut`, `ref`, or `out` parameter's, or one no recorded signature covers)
/// is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperandBinding {
    /// A `read` parameter or receiver borrows the operand: a temporary is
    /// read in its storage, which the caller destroys once the call
    /// returns. `by_address` when the callee's declared parameter takes
    /// the operand's storage
    /// ([`mojito_checked::checked::CheckedArgumentConvention::by_address`]),
    /// so a retained place is passed as its address.
    Read { by_address: bool },
    /// A `var`/`deinit` parameter or receiver, or an owning collector, takes
    /// the operand's storage: a `^` transfer of a whole local hands its slot
    /// over without the move initializer.
    Owned,
}

impl OperandBinding {
    /// The binding of a parameter of effective convention `convention`,
    /// `by_address` as the check judged its declared parameter.
    #[must_use]
    pub const fn of(convention: Option<ArgConvention>, by_address: bool) -> Option<Self> {
        match convention {
            None | Some(ArgConvention::Imm) => Some(Self::Read { by_address }),
            Some(ArgConvention::Var | ArgConvention::Deinit) => Some(Self::Owned),
            Some(ArgConvention::Mut | ArgConvention::Ref | ArgConvention::Out) => None,
        }
    }

    /// The binding of the run-time argument `source` of the call
    /// `contract` selected ([`CheckedCallContract::arguments`]).
    #[must_use]
    pub fn of_argument(
        contract: &CheckedCallContract,
        source: CheckedCallArgumentSource,
    ) -> Option<Self> {
        contract
            .arguments
            .iter()
            .find(|argument| argument.source == source)
            .and_then(|argument| Self::of(argument.convention, argument.by_address))
    }
}

/// How the method call (or subscript accessor) bound by `contract`
/// receives its receiver by address.
///
/// The receiver is register-passable as `register_passable_read`
/// records. A declared `mut` or
/// `ref` receiver (`receiver_requires_place`, whatever its effective
/// access) as a mutable reference, which the place's own mutability
/// narrows, a `read` one the check did not prove register-passable as an
/// immutable one, as upstream's `lit.call` takes a `!lit.ref` of the
/// receiver's storage. An owned receiver and an elided one are `None`.
#[must_use]
pub const fn receiver_by_address(
    contract: &CheckedCallContract,
    register_passable_read: bool,
) -> Option<OriginMutSlot> {
    if contract.receiver_elided {
        return None;
    }
    if contract.receiver_requires_place {
        return Some(OriginMutSlot::Known(true));
    }
    match contract.receiver_convention {
        None | Some(ArgConvention::Imm) if !register_passable_read => {
            Some(OriginMutSlot::Known(false))
        }
        _ => None,
    }
}

/// Whether the dunder `contract` selected lends its receiver a `mut` or
/// `ref` place.
#[must_use]
pub const fn lends_receiver(contract: &CheckedCallContract) -> bool {
    matches!(
        contract.receiver_convention,
        Some(ArgConvention::Mut | ArgConvention::Ref)
    )
}

/// Whether the dunder `contract` selected lends its argument a `mut` or
/// `ref` parameter's place.
#[must_use]
pub fn lends_argument(contract: &CheckedCallContract) -> bool {
    contract.arguments.iter().any(|argument| {
        argument.source == CheckedCallArgumentSource::Positional(0)
            && matches!(
                argument.convention,
                Some(ArgConvention::Mut | ArgConvention::Ref)
            )
    })
}
