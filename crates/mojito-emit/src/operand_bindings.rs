//! How a checked call binds its operands, as its contract says.
//!
//! Each operand binds the parameter its callee declares for it
//! ([`OperandBinding`]), its receiver read at the call's setup
//! ([`reads_receiver_by_value`]) or passed by address
//! ([`receiver_by_address`]). A chained comparison's link binds its operands
//! as its dunder's call does ([`chain_link_sides`]), and a middle operand
//! takes the binding both of its links agree on ([`chain_operand_binding`]).
//! What a callee's declaration alone decides is
//! [`mojito_dialect::call_bindings`]'s.

use mojito_ast::ast::ArgConvention;
use mojito_checked::checked::{CheckedCallArgumentSource, CheckedCallContract, CheckedCompareLink};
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

    /// The binding of method call `contract`'s receiver: its declared
    /// convention's, a `ref self` taking none whatever its effective
    /// access. A receiver's address is formed where the receiver is
    /// lowered, never from this binding.
    #[must_use]
    pub const fn of_receiver(contract: &CheckedCallContract) -> Option<Self> {
        if contract.receiver_requires_place {
            return None;
        }
        Self::of(contract.receiver_convention, false)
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

/// Whether the method call bound by `contract` reads or owns its receiver
/// by value.
///
/// Such a receiver is read at the call's setup, after its arguments are
/// evaluated, as Mojo's call setup reads it; a `mut`/`ref`/`deinit`
/// receiver binds its place where written. A call with no contract reads
/// its receiver by value.
#[must_use]
pub fn reads_receiver_by_value(contract: Option<&CheckedCallContract>) -> bool {
    contract.is_none_or(|contract| {
        matches!(
            contract.receiver_convention,
            None | Some(ArgConvention::Imm | ArgConvention::Var)
        )
    })
}

/// How a chained comparison's link binds its two operands, as its dunder's
/// call binds its receiver and its argument: a reflected link's receiver is
/// its right operand and its argument its left one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSides {
    /// Whether the dunder lends the left operand a `mut` or `ref` place.
    pub left_lends: bool,
    /// Whether the dunder lends the right operand a `mut` or `ref` place.
    pub right_lends: bool,
    /// How the dunder takes the left operand by address, if it does: a
    /// lent operand's mutable address, a memory-only `read` one's
    /// immutable address.
    pub left_by_address: Option<OriginMutSlot>,
    /// How the dunder takes the right operand by address, if it does.
    pub right_by_address: Option<OriginMutSlot>,
}

/// How chain link `link`, whose dunder `contract` selected, binds its
/// operands ([`LinkSides`]), its receiver register-passable as the link
/// records ([`CheckedCompareLink::receiver_by_value`]).
#[must_use]
pub fn chain_link_sides(link: &CheckedCompareLink, contract: &CheckedCallContract) -> LinkSides {
    let receiver_lent = lends_receiver(contract);
    let argument_lent = lends_argument(contract);
    let receiver_by_address = if receiver_lent {
        Some(OriginMutSlot::Known(true))
    } else {
        receiver_by_address(contract, link.receiver_by_value)
    };
    let argument_by_address = if argument_lent {
        Some(OriginMutSlot::Known(true))
    } else {
        (OperandBinding::of_argument(contract, CheckedCallArgumentSource::Positional(0))
            == Some(OperandBinding::Read { by_address: true }))
        .then_some(OriginMutSlot::Known(false))
    };
    if link.reflected {
        LinkSides {
            left_lends: argument_lent,
            right_lends: receiver_lent,
            left_by_address: argument_by_address,
            right_by_address: receiver_by_address,
        }
    } else {
        LinkSides {
            left_lends: receiver_lent,
            right_lends: argument_lent,
            left_by_address: receiver_by_address,
            right_by_address: argument_by_address,
        }
    }
}

/// The binding link `index` of a chained comparison over `links` gives its
/// right operand when `right`, else its left one: its dunder's receiver's
/// or argument's, the two swapped for a reflected link.
#[must_use]
pub fn chain_link_binding(
    links: &[CheckedCompareLink],
    index: usize,
    right: bool,
) -> Option<OperandBinding> {
    let link = links.get(index)?;
    let contract = link.call.as_deref()?;
    if right == link.reflected {
        OperandBinding::of_receiver(contract)
    } else {
        OperandBinding::of_argument(contract, CheckedCallArgumentSource::Positional(0))
    }
}

/// The binding the right operand of link `index` of a chained comparison
/// over `links` takes, `last` when the link is the chain's last.
///
/// It is its own link's when it is the last operand or the link lends it;
/// a middle, held for the next link, is never read in its call-result
/// slot, and one an owned parameter or receiver of either of its links
/// takes is taken.
#[must_use]
pub fn chain_operand_binding(
    links: &[CheckedCompareLink],
    index: usize,
    last: bool,
) -> Option<OperandBinding> {
    let lent = links.get(index).is_some_and(|link| {
        link.call.as_deref().is_some_and(|contract| {
            if link.reflected {
                lends_receiver(contract)
            } else {
                lends_argument(contract)
            }
        })
    });
    if last || lent {
        return chain_link_binding(links, index, true);
    }
    [
        chain_link_binding(links, index, true),
        chain_link_binding(links, index + 1, false),
    ]
    .contains(&Some(OperandBinding::Owned))
    .then_some(OperandBinding::Owned)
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

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_checked::ast_type::AstType;
    use mojito_checked::checked::{CheckedCallArgument, CheckedCallBoundary};
    use mojito_dialect::pliron::context::Context;
    use mojito_dialect::registered_context;

    /// A comparison dunder's contract, its receiver and its one argument
    /// bound by `receiver` and `argument`.
    fn contract(
        ctx: &Context,
        receiver: Option<ArgConvention>,
        argument: Option<ArgConvention>,
    ) -> CheckedCallContract {
        CheckedCallContract {
            target: "S.__lt__".to_string(),
            raises: None,
            result_ty: AstType::bool(ctx),
            result_adapter: None,
            receiver_requires_place: matches!(
                receiver,
                Some(ArgConvention::Mut | ArgConvention::Ref)
            ),
            receiver_elided: false,
            receiver_convention: receiver,
            arguments: vec![CheckedCallArgument {
                source: CheckedCallArgumentSource::Positional(0),
                parameter_ty: AstType::int(ctx),
                requires_place: matches!(argument, Some(ArgConvention::Mut | ArgConvention::Ref)),
                convention: argument,
                by_address: false,
            }],
            captures: Vec::new(),
            reference_result: None,
            parameter_arguments: Vec::new(),
            param_decls: None,
            instantiated_args: Vec::new(),
            boundary: CheckedCallBoundary::default(),
            refined_bound: None,
            raise_conversion: None,
        }
    }

    fn link(contract: CheckedCallContract, reflected: bool) -> CheckedCompareLink {
        CheckedCompareLink {
            target: Some(contract.target.clone()),
            call: Some(Box::new(contract)),
            instantiated_args: Vec::new(),
            reflected,
            receiver_by_value: true,
            left_adjustments: Vec::new(),
            right_adjustments: Vec::new(),
            interior_invalidations: Vec::new(),
        }
    }

    #[test]
    fn chain_link_mut_argument_lends_its_right_operand() {
        let ctx = registered_context();
        let contract = contract(&ctx, None, Some(ArgConvention::Mut));
        let sides = chain_link_sides(&link(contract.clone(), false), &contract);
        assert!(sides.right_lends && !sides.left_lends);
        assert_eq!(sides.right_by_address, Some(OriginMutSlot::Known(true)));
        assert_eq!(sides.left_by_address, None);
    }

    #[test]
    fn reflected_chain_link_swaps_its_lent_operands() {
        let ctx = registered_context();
        let receiver = contract(&ctx, Some(ArgConvention::Mut), None);
        let sides = chain_link_sides(&link(receiver.clone(), true), &receiver);
        assert!(sides.right_lends && !sides.left_lends);
        let argument = contract(&ctx, None, Some(ArgConvention::Mut));
        let sides = chain_link_sides(&link(argument.clone(), true), &argument);
        assert!(sides.left_lends && !sides.right_lends);
    }

    #[test]
    fn chain_link_receiver_is_by_address_only_when_memory_only() {
        let ctx = registered_context();
        let contract = contract(&ctx, None, None);
        let by_value = link(contract.clone(), false);
        assert_eq!(chain_link_sides(&by_value, &contract).left_by_address, None);
        let memory_only = CheckedCompareLink {
            receiver_by_value: false,
            ..link(contract.clone(), true)
        };
        assert_eq!(
            chain_link_sides(&memory_only, &contract).right_by_address,
            Some(OriginMutSlot::Known(false))
        );
    }

    #[test]
    fn chain_middle_taken_by_either_link_is_owned() {
        let ctx = registered_context();
        let read = link(contract(&ctx, None, None), false);
        let owned = link(contract(&ctx, Some(ArgConvention::Var), None), false);
        assert_eq!(
            chain_operand_binding(&[read.clone(), owned], 0, false),
            Some(OperandBinding::Owned)
        );
        assert_eq!(
            chain_operand_binding(&[read.clone(), read.clone()], 0, false),
            None
        );
        assert_eq!(
            chain_operand_binding(&[read.clone(), read], 1, true),
            Some(OperandBinding::Read { by_address: false })
        );
    }
}
