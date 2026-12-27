//! How a call binds its operands, read from its callee's declaration, a
//! trait requirement, or a function type alone.
//!
//! Upstream's `lit.call` takes an argument its callee receives by address (a
//! `mut` or `ref` parameter, or a `read` one of a memory-only type) as a
//! `!lit.ref` of the caller's storage. These are the rules the emitter and the
//! dialects' passes read: which parameter each operand binds
//! ([`call_operand_parameters`], [`signature_operand_parameters`]), which it
//! receives by address ([`by_address_parameter`], [`by_address_receiver`]),
//! how a function's parameters bind ([`parameter_bindings_of`]), and which
//! operands upstream's `LowerArgConventions` loads or spills at a call
//! ([`loaded_call_operands`], [`spilled_call_operands`]). A checked call's
//! operands bind as its contract says ([`OperandBinding`]), its receiver read
//! at the call's setup ([`reads_receiver_by_value`]) and passed by address
//! ([`receiver_by_address`]) as the emitter passes it. A chained comparison's
//! link binds its operands as its dunder's call does ([`chain_link_sides`]),
//! and a middle operand takes the binding both of its links agree on
//! ([`chain_operand_binding`]).

use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::ArgConvention;
use mojito_ast::call::{CallLayout, LayoutSlot};
use mojito_checked::checked::{CheckedCallArgumentSource, CheckedCallContract, CheckedCompareLink};
use mojito_checked::declaration::{FunctionDeclaration, SlotParameter};
use mojito_checked::declarations::Declarations;
use mojito_types::origin::Mutability;

use crate::call_contract::{CalleeSignature, Input};
use crate::kgen::module::{Callee, KgenModule};
use crate::kgen::types::PointerType;
use crate::kgen::utils::function;
use crate::lit::type_decl_info::TypeDeclInfo;
use crate::lit::types::RefType;
use crate::memory_rules::{EntryRebinding, entry_rebinding};
use crate::mojito::memory::reference_depth;
use crate::mojito::slot::{peeled, referent};
use crate::pop::memory::address_element;
use crate::slots::returns_out_self;
use crate::types::{dyn_cast, isa};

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
) -> Option<Mutability> {
    if contract.receiver_elided {
        return None;
    }
    if contract.receiver_requires_place {
        return Some(Mutability::Mutable);
    }
    match contract.receiver_convention {
        None | Some(ArgConvention::Imm) if !register_passable_read => Some(Mutability::Immutable),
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
    pub left_by_address: Option<Mutability>,
    /// How the dunder takes the right operand by address, if it does.
    pub right_by_address: Option<Mutability>,
}

/// How chain link `link`, whose dunder `contract` selected, binds its
/// operands ([`LinkSides`]), its receiver register-passable as the link
/// records ([`CheckedCompareLink::receiver_by_value`]).
#[must_use]
pub fn chain_link_sides(link: &CheckedCompareLink, contract: &CheckedCallContract) -> LinkSides {
    let receiver_lent = lends_receiver(contract);
    let argument_lent = lends_argument(contract);
    let receiver_by_address = if receiver_lent {
        Some(Mutability::Mutable)
    } else {
        receiver_by_address(contract, link.receiver_by_value)
    };
    let argument_by_address = if argument_lent {
        Some(Mutability::Mutable)
    } else {
        (OperandBinding::of_argument(contract, CheckedCallArgumentSource::Positional(0))
            == Some(OperandBinding::Read { by_address: true }))
        .then_some(Mutability::Immutable)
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

/// Whether a call of `declaration` that does not write through its
/// receiver (`receiver_writes`) passes that receiver as an immutable
/// reference.
///
/// A `ref self` method's does, as upstream's call of such a method
/// on a place reached through an immutable reference passes a `!lit.ref`
/// that is not `mut`, the reference being the only record of the access
/// the call makes.
#[must_use]
pub fn lends_receiver_immutably(declaration: &FunctionDeclaration, receiver_writes: bool) -> bool {
    !receiver_writes && declaration.receiver_convention == Some(ArgConvention::Ref)
}

/// Whether a parameter declared with `convention` is lent to its body
/// immutably: neither a written-back reference (`mut`/`ref`) nor an owned
/// `var` one, so a `read`, an unspelled, and a `deinit` parameter.
///
/// A reference to such a parameter's storage is immutable.
#[must_use]
pub const fn lends_parameter_immutably(convention: Option<ArgConvention>) -> bool {
    !ArgConvention::is_reference(convention) && !matches!(convention, Some(ArgConvention::Var))
}

/// Whether a `kgen.call` of `declaration` passes its receiver as operand 0.
///
/// A `kgen.call` of a function that declares a receiver, other than an
/// initializer's `out self`, passes that receiver first, as upstream's
/// `kgen.call` of a method passes `self` as its operand 0; its remaining
/// operands follow in the callee's call layout, so operand *i* binds the
/// callee's body slot *i* ([`FunctionDeclaration::slot_parameter`]).
/// The callee's declaration gives each operand its convention, as
/// upstream's callee signature does; the call records none of its own.
#[must_use]
pub fn passes_receiver(declaration: &FunctionDeclaration) -> bool {
    declaration.has_receiver
        && receiver_leads(&declaration.lowered_name, declaration.receiver_convention)
}

/// [`passes_receiver`] of the function `symbol`, whose signature is
/// `signature`.
#[must_use]
pub fn signature_passes_receiver(symbol: &str, signature: &CalleeSignature) -> bool {
    signature
        .receiver
        .is_some_and(|input| receiver_leads(symbol, input.convention))
}

/// Whether a call of `declaration` in a lowered body passes the address of
/// the storage its result initializes (a `kgen.call`'s result).
///
/// Upstream's signature makes an `out` result a trailing `byref_result`
/// input, whose address the call passes, unless the result's type is
/// register-passable and the function does not raise
/// (`Signatures.cpp`, `TypeConvention::MemoryOnly`): the declaration's
/// [`FunctionDeclaration::byref_result`], its body's last parameter
/// slot. Every other function returns its result as the call's value.
#[must_use]
pub const fn passes_result_slot(declaration: &FunctionDeclaration) -> bool {
    declaration.byref_result()
}

/// The regular parameter each operand of a direct call of `declaration`
/// binds, its receiver operand excluded.
///
/// One entry per operand after the receiver a call of a method passes as
/// operand 0 ([`passes_receiver`]), and per operand of any other call;
/// `None` for an operand a collector takes. The `spread` operand, the
/// positional pack the call passes, binds the positional collector; it
/// counts among all the operands. `None` overall when the call does not
/// bind.
#[must_use]
pub fn call_operand_parameters(
    declaration: &FunctionDeclaration,
    operands: usize,
    spread: Option<usize>,
) -> Option<Vec<Option<usize>>> {
    if passes_receiver(declaration) {
        let positional = operands.checked_sub(1)?;
        let spread = match spread {
            Some(position) => Some(position.checked_sub(1)?),
            None => None,
        };
        return method_operand_parameters(declaration, positional, spread);
    }
    method_operand_parameters(declaration, operands, spread)
}

/// The regular parameter each operand of a call of `signature` binds, its
/// receiver excluded, as upstream's `lit.call` binds the callee's `!lit.fn`
/// signature.
///
/// One entry per operand, `None` for an operand a collector takes, the
/// `spread` pack among them. `None`
/// overall when the operands do not bind.
#[must_use]
pub fn signature_operand_parameters(
    signature: &CalleeSignature,
    positional: usize,
    spread: Option<usize>,
) -> Option<Vec<Option<usize>>> {
    operand_parameters(&signature.required, &signature.layout, positional, spread)
}

/// How a callee receives its regular parameter `parameter`, whose operand
/// passes a value of type `operand_ty`, by address.
///
/// The answer is the mutability of the reference its operand is, `None`
/// when it is received by value (an owned, `deinit`, or register-passable
/// `read` one). A requirement spells its parameters over `Self`, so the
/// operand's type is the parameter's at the call.
///
/// # Errors
///
/// As [`TypeDeclInfo::register_passable`].
pub fn by_address_parameter(
    ctx: &Context,
    signature: &CalleeSignature,
    parameter: usize,
    operand_ty: TypeHandle,
    info: &TypeDeclInfo,
) -> Result<Option<Mutability>> {
    let Some(&input) = signature.parameters.get(parameter) else {
        return Ok(None);
    };
    let ty = if signature.requirement {
        operand_ty
    } else {
        input.ty
    };
    input_by_address(ctx, input, ty, info)
}

/// How a method receives its receiver, of type `receiver_ty` at the call,
/// by address.
///
/// A `mut` or `ref` receiver is a mutable reference, a `read` one of a
/// memory-only type an immutable one, and an owned (`var`, `deinit`) or
/// register-passable `read` receiver is `None`.
///
/// # Errors
///
/// As [`TypeDeclInfo::register_passable`].
pub fn by_address_receiver(
    ctx: &Context,
    signature: &CalleeSignature,
    receiver_ty: TypeHandle,
    info: &TypeDeclInfo,
) -> Result<Option<Mutability>> {
    signature.receiver.map_or(Ok(None), |input| {
        input_by_address(ctx, input, receiver_ty, info)
    })
}

/// How a parameter of `convention` is received by address, `reference` when
/// the callee binds it as a reference, its type `register_passable` or not.
#[must_use]
pub const fn by_address(
    convention: Option<ArgConvention>,
    reference: bool,
    register_passable: bool,
) -> Option<Mutability> {
    if reference {
        return Some(Mutability::Mutable);
    }
    match convention {
        None | Some(ArgConvention::Imm) if !register_passable => Some(Mutability::Immutable),
        _ => None,
    }
}

/// How a call binds a function's parameter.
///
/// As upstream's argument conventions bind it: to a copy of the operand's
/// value, to the caller's storage its operand addresses, or, for the
/// trailing `byref_result` ([`FunctionDeclaration::byref_result`]), to
/// the storage the call's result initializes, which the call passes as its
/// `result`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterBinding {
    Value,
    Address,
    Out,
}

/// Whether the function `name` is an initializer, whose result is its
/// `out self`.
///
/// It is an initializer symbol
/// ([`mojito_symbol::symbol::is_initializer_symbol`]) whose declaration,
/// when there is one, declares no receiver
/// ([`returns_out_self`]).
#[must_use]
pub fn is_initializer(name: &str, declarations: &Declarations) -> bool {
    mojito_symbol::symbol::is_initializer_symbol(name)
        && declarations
            .function(name)
            .is_none_or(|declaration| returns_out_self(name, declaration))
}

/// How a call binds each parameter slot of a function of `signature` whose
/// slots `slot_tys` types ([`slot_types`]).
///
/// # Errors
///
/// As [`TypeDeclInfo::owned_in_memory`].
pub fn parameter_bindings_of(
    ctx: &Context,
    signature: &CalleeSignature,
    slot_tys: &[Option<TypeHandle>],
    info: &TypeDeclInfo,
) -> Result<Vec<ParameterBinding>> {
    slot_tys
        .iter()
        .enumerate()
        .map(|(slot, ty)| {
            let (parameter, convention) = signature
                .slot(slot)
                .map_or((None, None), |(parameter, input)| {
                    (Some(parameter), input.convention)
                });
            if parameter == Some(SlotParameter::Result) {
                return Ok(ParameterBinding::Out);
            }
            let address = ArgConvention::is_reference(convention)
                || ty.map_or(Ok(false), |ty| holds_address(ctx, convention, ty, info))?;
            Ok(if address {
                ParameterBinding::Address
            } else {
                ParameterBinding::Value
            })
        })
        .collect()
}

/// The type each parameter slot of a body of `signature` binds, its entry
/// registers typed `entry_tys` ([`CalleeSignature::slot_ty`],
/// [`entry_value`]).
#[must_use]
pub fn slot_types(
    ctx: &Context,
    signature: &CalleeSignature,
    entry_tys: &[TypeHandle],
) -> Vec<Option<TypeHandle>> {
    entry_tys
        .iter()
        .enumerate()
        .map(|(slot, entry)| signature.slot_ty(slot, Some(entry_value(ctx, *entry))))
        .collect()
}

/// The type of the parameter an entry register of type `entry` holds, its
/// value or, a `!kgen.pointer`, the address of its storage.
#[must_use]
pub fn entry_value(ctx: &Context, entry: TypeHandle) -> TypeHandle {
    dyn_cast::<PointerType>(ctx, entry).map_or(entry, |held| held.element)
}

/// How a call binds each entry register, typed `entry_tys`, of a body of
/// `signature`, as the body takes it.
///
/// Upstream's interpreter binds each block argument of the callee's own
/// function type. Before `lower-arg-conventions` that is the generator's
/// form, which the pass's callee half rebinds to the instance's
/// ([`entry_rebinding`]): an entry register that addresses a parameter the
/// instance binds by value binds the caller's address, and one that holds
/// a parameter the instance binds by address binds the value. Every other
/// entry register binds as the instance does ([`parameter_bindings_of`]),
/// so a body runs alike before and after the pass.
///
/// # Errors
///
/// As [`parameter_bindings_of`].
pub fn entry_parameter_bindings_of(
    ctx: &Context,
    signature: &CalleeSignature,
    entry_tys: &[TypeHandle],
    info: &TypeDeclInfo,
) -> Result<Vec<ParameterBinding>> {
    let params = slot_types(ctx, signature, entry_tys);
    let bindings = parameter_bindings_of(ctx, signature, &params, info)?;
    Ok(bindings
        .into_iter()
        .zip(entry_tys.iter().zip(&params))
        .map(|(binding, (entry, param))| {
            match param.and_then(|param| entry_rebinding(ctx, *entry, param, binding)) {
                Some(EntryRebinding::Store { .. }) => ParameterBinding::Address,
                Some(EntryRebinding::Load { .. }) => ParameterBinding::Value,
                None => binding,
            }
        })
        .collect())
}

/// The positions of the operands `LowerArgConventions`' caller half loads
/// at a `kgen.call` in a lowered body, in its order.
///
/// The call is of `callee`, its operands of types `operand_tys`, its
/// spread operand at `spread`. They are a `deinit` receiver an instance
/// makes register-passable, a `read` one it makes register-passable, and
/// each operand passing a reference where the callee takes the parameter
/// by value.
///
/// # Errors
///
/// As [`TypeDeclInfo::register_passable`].
pub fn loaded_call_operands(
    ctx: &Context,
    callee: &Callee,
    operand_tys: &[TypeHandle],
    spread: Option<usize>,
    info: &TypeDeclInfo,
) -> Result<Vec<usize>> {
    BoundCall::declared(callee, operand_tys.len(), spread).map_or_else(
        || Ok(Vec::new()),
        |bound| bound.loaded(ctx, operand_tys, info),
    )
}

/// The positions of the operands `LowerArgConventions`' caller half loads at a
/// `kgen.call_indirect` through a value of type `callee`, which spreads no
/// pack, in its order.
///
/// Its operands, the callee's value aside, are of types `operand_tys`.
/// They are each operand passing a reference where the callee's function
/// type takes the parameter by value (a `read x: T` at `T = Int`).
///
/// # Errors
///
/// As [`TypeDeclInfo::register_passable`].
pub fn loaded_indirect_call_operands(
    ctx: &Context,
    callee: TypeHandle,
    operand_tys: &[TypeHandle],
    info: &TypeDeclInfo,
) -> Result<Vec<usize>> {
    let signature = value_signature(ctx, callee);
    BoundCall::of(signature.as_ref(), false, operand_tys.len(), None).map_or_else(
        || Ok(Vec::new()),
        |bound| bound.loaded(ctx, operand_tys, info),
    )
}

/// The positions of the operands `LowerArgConventions`' caller half
/// stores into a temporary of their own at a `kgen.call`, in its order.
///
/// The call is of `callee`, its operands of types `operand_tys` once
/// [`loaded_call_operands`] are loaded, its spread operand at `spread`.
/// They are each owned operand [`TypeDeclInfo::owned_in_memory`] keeps in
/// memory, the receiver first.
///
/// # Errors
///
/// As [`TypeDeclInfo::owned_in_memory`].
pub fn spilled_call_operands(
    ctx: &Context,
    callee: &Callee,
    operand_tys: &[TypeHandle],
    spread: Option<usize>,
    info: &TypeDeclInfo,
) -> Result<Vec<usize>> {
    BoundCall::declared(callee, operand_tys.len(), spread).map_or_else(
        || Ok(Vec::new()),
        |bound| bound.spilled(ctx, operand_tys, info),
    )
}

/// The positions of the operands `LowerArgConventions`' caller half stores
/// into a temporary of their own at a `kgen.call_indirect` through a value of
/// type `callee`, which spreads no pack, in its order.
///
/// Its operands, the callee's value aside, are of types `operand_tys` once
/// [`loaded_indirect_call_operands`] are loaded. They are each owned
/// operand [`TypeDeclInfo::owned_in_memory`] keeps in memory.
///
/// # Errors
///
/// As [`TypeDeclInfo::owned_in_memory`].
pub fn spilled_indirect_call_operands(
    ctx: &Context,
    callee: TypeHandle,
    operand_tys: &[TypeHandle],
    info: &TypeDeclInfo,
) -> Result<Vec<usize>> {
    let signature = value_signature(ctx, callee);
    BoundCall::of(signature.as_ref(), false, operand_tys.len(), None).map_or_else(
        || Ok(Vec::new()),
        |bound| bound.spilled(ctx, operand_tys, info),
    )
}

/// The value an operand of type `operand` passes the address of where the
/// callee takes a value of type `value`, as upstream's `ref<P>` argument at a
/// `P` parameter.
///
/// `LowerArgConventions` reads such an operand through or forwards it.
/// `None` when the operand is the value itself, a by-value `!lit.ref<Q>`
/// at a `!lit.ref<Q>` parameter included.
#[must_use]
pub fn addressed_operand(
    ctx: &Context,
    operand: TypeHandle,
    value: TypeHandle,
) -> Option<TypeHandle> {
    referent(ctx, operand).filter(|held| reference_depth(ctx, *held) == reference_depth(ctx, value))
}

/// The positions of the owned operands of a direct call of `callee`.
///
/// The call has `operands` operands, its spread operand at `spread`.
#[must_use]
pub fn owned_operand_positions(
    callee: &Callee,
    operands: usize,
    spread: Option<usize>,
) -> Vec<usize> {
    BoundCall::declared(callee, operands, spread)
        .map_or_else(Vec::new, |bound| bound.owned_positions())
}

/// The positions among the `operands` operands of a call through a value of
/// type `callee`, a function type through any reference, without a spread,
/// that it owns.
#[must_use]
pub fn owned_signature_operand_positions(
    ctx: &Context,
    callee: TypeHandle,
    operands: usize,
) -> Vec<usize> {
    let signature = value_signature(ctx, callee);
    BoundCall::of(signature.as_ref(), false, operands, None)
        .map_or_else(Vec::new, |bound| bound.owned_positions())
}

/// The owned operands of a method call without a spread, by position.
///
/// The call is of `method` on a receiver of type `receiver`, which comes
/// first, over `arguments` arguments ([`CalleeSignature::resolve`]).
///
/// # Errors
///
/// As [`CalleeSignature::resolve`].
pub fn owned_method_operand_positions(
    ctx: &Context,
    module: &KgenModule,
    method: &str,
    receiver: TypeHandle,
    refined_bound: Option<&[String]>,
    arguments: usize,
) -> Result<Vec<usize>> {
    let signature = CalleeSignature::resolve(ctx, module, method, Some(receiver), refined_bound)?;
    Ok(
        BoundCall::of(signature.as_deref(), true, arguments + 1, None)
            .map_or_else(Vec::new, |bound| bound.owned_positions()),
    )
}

/// The owned operands of a witness call without a spread, by position.
///
/// The call is through a witness of the trait `trait_name`'s `requirement`
/// over `arguments` arguments, a receiver first when `receiver`
/// ([`CalleeSignature::witness`]).
///
/// # Errors
///
/// As [`CalleeSignature::witness`].
pub fn owned_witness_operand_positions(
    ctx: &Context,
    module: &KgenModule,
    (trait_name, requirement): (&str, &str),
    receiver: bool,
    arguments: usize,
) -> Result<Vec<usize>> {
    let signature = CalleeSignature::witness(ctx, module, trait_name, requirement)?;
    let operands = arguments + usize::from(receiver);
    Ok(BoundCall::of(signature.as_ref(), receiver, operands, None)
        .map_or_else(Vec::new, |bound| bound.owned_positions()))
}

/// A call's operands as its callee's signature binds them, the receiver's
/// first when it passes one.
struct BoundCall<'c> {
    signature: &'c CalleeSignature,
    receiver: bool,
    /// The regular parameter each operand after the receiver binds, `None`
    /// for a collector's.
    parameters: Vec<Option<usize>>,
}

impl<'c> BoundCall<'c> {
    /// A call of `signature` passing `operands` operands, its receiver first
    /// when `receiver`, its spread operand at `spread`; `None` when they do
    /// not bind.
    fn of(
        signature: Option<&'c CalleeSignature>,
        receiver: bool,
        operands: usize,
        spread: Option<usize>,
    ) -> Option<Self> {
        let signature = signature?;
        let leading = usize::from(receiver);
        let spread = match spread {
            Some(position) => Some(position.checked_sub(leading)?),
            None => None,
        };
        let positional = operands.checked_sub(leading)?;
        Some(Self {
            signature,
            receiver,
            parameters: signature_operand_parameters(signature, positional, spread)?,
        })
    }

    /// A direct call of `callee`.
    fn declared(callee: &'c Callee, operands: usize, spread: Option<usize>) -> Option<Self> {
        let receiver = passes_receiver(&callee.declaration);
        Self::of(Some(&callee.operands), receiver, operands, spread)
    }

    /// The position of the first operand after the receiver.
    const fn leading(&self) -> usize {
        self.receiver as usize
    }

    /// The positions of the operands passed to an owned (`var`) parameter,
    /// receiver, or keyword collector.
    fn owned_positions(&self) -> Vec<usize> {
        let owned = |input: Option<&Input>| {
            input.is_some_and(|input| input.convention == Some(ArgConvention::Var))
        };
        let receiver = self.receiver && owned(self.signature.receiver.as_ref());
        let operands = self.parameters.iter().enumerate().filter(|(index, bound)| {
            bound.map_or_else(
                || self.signature.layout.slot(*index) == Some(LayoutSlot::KwVariadic),
                |parameter| owned(self.signature.parameters.get(parameter)),
            )
        });
        receiver
            .then_some(0)
            .into_iter()
            .chain(operands.map(|(index, _)| self.leading() + index))
            .collect()
    }

    /// The positions [`loaded_call_operands`] and
    /// [`loaded_indirect_call_operands`] give, the operands of types
    /// `operand_tys`.
    ///
    /// A requirement's operands are never loaded here: the elaborator names
    /// the witness, whose declaration binds them, and writes the copy
    /// initializer's call itself.
    fn loaded(
        &self,
        ctx: &Context,
        operand_tys: &[TypeHandle],
        info: &TypeDeclInfo,
    ) -> Result<Vec<usize>> {
        let mut loaded = Vec::new();
        if self.signature.requirement {
            return Ok(loaded);
        }
        let receiver = self.signature.receiver.filter(|receiver| {
            self.receiver
                && matches!(
                    receiver.convention,
                    None | Some(ArgConvention::Imm | ArgConvention::Deinit)
                )
        });
        if receiver.is_some()
            && let Some(value) = referent(ctx, operand_tys[0])
            && info.register_passable(ctx, value)?
        {
            loaded.push(0);
        }
        for (position, parameter) in (self.leading()..).zip(&self.parameters) {
            let input = parameter.and_then(|parameter| self.signature.parameters.get(parameter));
            if let Some(input) = input
                && addressed_operand(ctx, operand_tys[position], input.ty).is_some()
                && input_by_address(ctx, *input, input.ty, info)?.is_none()
            {
                loaded.push(position);
            }
        }
        Ok(loaded)
    }

    /// The positions [`spilled_call_operands`] and
    /// [`spilled_indirect_call_operands`] give, the operands of types
    /// `operand_tys`.
    fn spilled(
        &self,
        ctx: &Context,
        operand_tys: &[TypeHandle],
        info: &TypeDeclInfo,
    ) -> Result<Vec<usize>> {
        let mut spilled = Vec::new();
        for position in self.owned_positions() {
            let ty = operand_tys[position];
            if address_element(ctx, ty).is_none() && info.owned_in_memory(ctx, ty)? {
                spilled.push(position);
            }
        }
        Ok(spilled)
    }
}

/// Whether a call of the function `symbol` passes its receiver, one taken by
/// `convention`, as its operand 0: an initializer constructs its own.
fn receiver_leads(symbol: &str, convention: Option<ArgConvention>) -> bool {
    let initializer = mojito_symbol::symbol::split_method_symbol(symbol)
        .and_then(|(_, member)| member.split('$').next())
        .is_some_and(mojito_symbol::symbol::is_initializer_member);
    convention != Some(ArgConvention::Out) && !initializer
}

/// The regular parameter each operand of a call of `declaration` binds, its
/// receiver excluded.
///
/// One entry per operand, `None` for an operand a collector takes, the
/// `spread` pack among them. `None`
/// overall when the operands do not bind.
fn method_operand_parameters(
    declaration: &FunctionDeclaration,
    positional: usize,
    spread: Option<usize>,
) -> Option<Vec<Option<usize>>> {
    operand_parameters(
        &declaration.required,
        &declaration.call_layout(),
        positional,
        spread,
    )
}

/// The regular parameter each of a call's `positional` operands binds, the
/// receiver excluded ([`call_operand_parameters`]), in a callee of the operand
/// layout `layout` whose regular parameters `required` have no default.
///
/// A call passes its operands in its callee's layout ([`CallLayout`]), as
/// upstream's call passes one per declared parameter in order: each binds
/// the slot at its position, a collector's binding none. A `spread`
/// operand is the positional pack the call passes whole, at the positional
/// collector's slot.
fn operand_parameters(
    required: &[bool],
    layout: &CallLayout,
    positional: usize,
    spread: Option<usize>,
) -> Option<Vec<Option<usize>>> {
    let operands = layout.bind(&[], required, positional).ok()?;
    if spread.is_some() && spread != operands.variadic {
        return None;
    }
    Some(
        (0..positional)
            .map(|index| match layout.slot(index) {
                Some(LayoutSlot::Regular(parameter)) => Some(parameter),
                _ => None,
            })
            .collect(),
    )
}

/// How `input`, at type `ty`, is received by address ([`by_address`]).
fn input_by_address(
    ctx: &Context,
    input: Input,
    ty: TypeHandle,
    info: &TypeDeclInfo,
) -> Result<Option<Mutability>> {
    let register_passable = info.register_passable(ctx, ty)?;
    Ok(by_address(
        input.convention,
        input.reference,
        register_passable,
    ))
}

/// Whether a parameter slot of `convention`, no `mut` or `ref` one, and type
/// `ty` holds its caller's address.
///
/// That is the value [`by_address_parameter`] states for its callers, as
/// upstream's parameter of a by-address convention is the caller's
/// `!lit.ref`.
///
/// A `read` or `deinit` parameter of a memory-only type and an owned (`var`)
/// one [`TypeDeclInfo::owned_in_memory`] keeps in memory are addresses; any
/// other is the value. A parameter declared of reference type holds that
/// reference as its value, not an address of it.
fn holds_address(
    ctx: &Context,
    convention: Option<ArgConvention>,
    ty: TypeHandle,
    info: &TypeDeclInfo,
) -> Result<bool> {
    if isa::<RefType>(ctx, ty) {
        return Ok(false);
    }
    if convention == Some(ArgConvention::Var) {
        info.owned_in_memory(ctx, ty)
    } else {
        Ok(!info.register_passable(ctx, ty)?)
    }
}

/// The signature a callee of type `ty` is called by, through any reference to
/// it.
fn value_signature(ctx: &Context, ty: TypeHandle) -> Option<CalleeSignature> {
    CalleeSignature::of_value(ctx, &function(ctx, peeled(ctx, ty))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_checked::checked::{CheckedCallArgument, CheckedCallBoundary};
    use mojito_types::types::{AddressSpaceSlot, Ty};

    use crate::kgen::decl::import_declaration;
    use crate::types::import_type;

    /// A comparison dunder's contract, its receiver and its one argument
    /// bound by `receiver` and `argument`.
    fn contract(
        receiver: Option<ArgConvention>,
        argument: Option<ArgConvention>,
    ) -> CheckedCallContract {
        CheckedCallContract {
            target: "S.__lt__".to_string(),
            raises: None,
            result_ty: Ty::bool(),
            result_adapter: None,
            receiver_requires_place: matches!(
                receiver,
                Some(ArgConvention::Mut | ArgConvention::Ref)
            ),
            receiver_elided: false,
            receiver_convention: receiver,
            arguments: vec![CheckedCallArgument {
                source: CheckedCallArgumentSource::Positional(0),
                parameter_ty: Ty::int(),
                requires_place: matches!(argument, Some(ArgConvention::Mut | ArgConvention::Ref)),
                convention: argument,
                by_address: false,
            }],
            captures: Vec::new(),
            reference_result: None,
            parameter_arguments: Vec::new(),
            param_decls: Vec::new(),
            instantiated_args: Vec::new(),
            boundary: CheckedCallBoundary::default(),
            refined_bound: None,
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
        let contract = contract(None, Some(ArgConvention::Mut));
        let sides = chain_link_sides(&link(contract.clone(), false), &contract);
        assert!(sides.right_lends && !sides.left_lends);
        assert_eq!(sides.right_by_address, Some(Mutability::Mutable));
        assert_eq!(sides.left_by_address, None);
    }

    #[test]
    fn reflected_chain_link_swaps_its_lent_operands() {
        let receiver = contract(Some(ArgConvention::Mut), None);
        let sides = chain_link_sides(&link(receiver.clone(), true), &receiver);
        assert!(sides.right_lends && !sides.left_lends);
        let argument = contract(None, Some(ArgConvention::Mut));
        let sides = chain_link_sides(&link(argument.clone(), true), &argument);
        assert!(sides.left_lends && !sides.right_lends);
    }

    #[test]
    fn chain_link_receiver_is_by_address_only_when_memory_only() {
        let contract = contract(None, None);
        let by_value = link(contract.clone(), false);
        assert_eq!(chain_link_sides(&by_value, &contract).left_by_address, None);
        let memory_only = CheckedCompareLink {
            receiver_by_value: false,
            ..link(contract.clone(), true)
        };
        assert_eq!(
            chain_link_sides(&memory_only, &contract).right_by_address,
            Some(Mutability::Immutable)
        );
    }

    #[test]
    fn chain_middle_taken_by_either_link_is_owned() {
        let read = link(contract(None, None), false);
        let owned = link(contract(Some(ArgConvention::Var), None), false);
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

    /// The entry-form bindings of `f(x: Int)` whose parameter takes
    /// `convention` and whose entry register is of type `entry`, beside
    /// the instance's own.
    fn bindings_at(
        param: Ty,
        convention: Option<ArgConvention>,
        entry: &Ty,
    ) -> (Vec<ParameterBinding>, Vec<ParameterBinding>) {
        let ctx = &Context::new();
        let mut declaration =
            FunctionDeclaration::positional("f", [("x".to_owned(), param)], Ty::none());
        declaration.param_conventions[0] = convention;
        let (signature, extra) = import_declaration(ctx, &declaration).expect("imports");
        let generator = signature.func_type_generator;
        let signature = CalleeSignature::of_declaration(ctx, generator, extra.method)
            .expect("a function's generator");
        let info = TypeDeclInfo::default();
        let entry = import_type(ctx, entry).expect("imports");
        let params = [signature.slot_ty(0, None)];
        (
            entry_parameter_bindings_of(ctx, &signature, &[entry], &info).expect("binds"),
            parameter_bindings_of(ctx, &signature, &params, &info).expect("binds"),
        )
    }

    fn pointer_to(element: Ty) -> Ty {
        Ty::kgen_pointer(element, AddressSpaceSlot::GENERIC)
    }

    #[test]
    fn a_generator_form_entry_binds_the_callers_address() {
        for convention in [Some(ArgConvention::Var), Some(ArgConvention::Deinit), None] {
            let (entry, instance) = bindings_at(Ty::int(), convention, &pointer_to(Ty::int()));
            assert_eq!(entry, [ParameterBinding::Address], "{convention:?}");
            assert_eq!(instance, [ParameterBinding::Value], "{convention:?}");
        }
    }

    #[test]
    fn an_instance_form_entry_binds_as_the_instance_does() {
        for convention in [Some(ArgConvention::Var), Some(ArgConvention::Deinit), None] {
            let (entry, instance) = bindings_at(Ty::int(), convention, &Ty::int());
            assert_eq!(entry, instance, "{convention:?}");
            assert_eq!(entry, [ParameterBinding::Value], "{convention:?}");
        }
    }

    #[test]
    fn a_raw_address_parameter_is_its_own_entry() {
        let (entry, instance) = bindings_at(pointer_to(Ty::int()), None, &pointer_to(Ty::int()));
        assert_eq!(entry, instance);
        assert_eq!(entry, [ParameterBinding::Value]);
    }
}
