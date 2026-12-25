//! How a call binds its operands, read from its callee's declaration, a
//! trait requirement, or a function type alone.
//!
//! Upstream's `lit.call` takes an argument its callee receives by address
//! (a `mut` or `ref` parameter, or a `read` one of a memory-only type) as
//! a `!lit.ref` of the caller's storage. These are the rules both MIR's
//! instruction walkers (`mojito_mir::mir::call_addresses`) and the
//! dialects' passes read: which parameter each operand binds
//! ([`call_operand_parameters`], [`signature_operand_parameters`]), which
//! it receives by address ([`by_address_parameter`],
//! [`by_address_receiver`]), how a function's parameters bind
//! ([`parameter_bindings_of`]), and which operands upstream's
//! `LowerArgConventions` loads or spills at a call
//! ([`loaded_call_operands`], [`spilled_call_operands`]). A checked
//! call's operands bind as its contract says ([`OperandBinding`]), its
//! receiver read at the call's setup ([`reads_receiver_by_value`]) and
//! passed by address ([`receiver_by_address`]) as the emitter passes it. A
//! chained comparison's link binds its operands as its dunder's call does ([`chain_link_sides`]), and a middle operand
//! takes the binding both of its links agree on
//! ([`chain_operand_binding`]).

use crate::call_contract::callable_bound_requirement;
use crate::memory_rules::{EntryRebinding, entry_rebinding};
use crate::slots::returns_out_self;
use crate::type_facts::reference_record;
use crate::value::Reg;
use mojito_ast::ast::ArgConvention;
use mojito_ast::call::{CallLayout, LayoutSlot};
use mojito_checked::checked::{CheckedCallArgumentSource, CheckedCallContract, CheckedCompareLink};
use mojito_checked::declaration::{FunctionDeclaration, TraitRequirement};
use mojito_checked::declarations::{
    Declarations, Signature, addressed_receiver, entry_parameter_ty, receiver_value_ty,
};
use mojito_types::origin::{Mutability, RefTy};
use mojito_types::types::{FuncTy, Ty, TyKind};
use std::collections::{HashMap, HashSet};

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

/// Whether a `call` of `declaration` passes its receiver as operand 0.
///
/// A `call` of a function that declares a receiver, other than an
/// initializer's `out self`, passes that receiver first, as upstream's
/// `kgen.call` of a method passes `self` as its operand 0; its remaining
/// operands follow in the callee's call layout, so operand *i* binds the
/// callee's body slot *i* ([`FunctionDeclaration::slot_parameter`]).
/// The callee's declaration gives each operand its convention, as
/// upstream's callee signature does; the call records none of its own.
#[must_use]
pub fn passes_receiver(declaration: &FunctionDeclaration) -> bool {
    let initializer = mojito_symbol::symbol::split_method_symbol(&declaration.lowered_name)
        .and_then(|(_, member)| member.split('$').next())
        .is_some_and(mojito_symbol::symbol::is_initializer_member);
    declaration.has_receiver
        && declaration.receiver_convention != Some(ArgConvention::Out)
        && !initializer
}

/// Whether a call of `declaration` in a lowered body passes the address of
/// the storage its result initializes (a `call`'s `result`).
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

/// The regular parameter each operand of a resolved `call.method` of
/// `declaration` binds, its receiver excluded.
///
/// One entry per operand, `None` for an operand a collector takes, the
/// `spread` pack among them. `None`
/// overall when the operands do not bind.
#[must_use]
pub fn method_operand_parameters(
    declaration: &FunctionDeclaration,
    positional: usize,
    spread: Option<usize>,
) -> Option<Vec<Option<usize>>> {
    operand_parameters(&CallShape::declared(declaration), positional, spread)
}

/// The regular parameter each operand of a call of function type
/// `signature` binds.
///
/// The call is through a function value or a `def(...)` bound's
/// `__call__`, as upstream's indirect `lit.call` binds the callee's
/// `!lit.fn` signature.
///
/// One entry per operand, `None` for an operand a collector takes, the
/// `spread` pack among them. `None`
/// overall when the operands do not bind.
#[must_use]
pub fn signature_operand_parameters(
    signature: &FuncTy,
    positional: usize,
    spread: Option<usize>,
) -> Option<Vec<Option<usize>>> {
    operand_parameters(&Contract::Signature(signature).shape(), positional, spread)
}

/// One operand of a call as its callee's declaration binds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundOperand {
    pub register: Reg,
    /// The regular parameter it binds, `None` for a collector's.
    pub parameter: Option<usize>,
}

/// How a callee receives its regular parameter `parameter` by address.
///
/// The answer is the mutability of the reference its operand is, `None`
/// when it is received by value (an owned, `deinit`, or register-passable
/// `read` one).
#[must_use]
pub fn by_address_parameter(
    declaration: &FunctionDeclaration,
    declarations: &Declarations,
    parameter: usize,
) -> Option<Mutability> {
    by_address(
        declaration.param_conventions.get(parameter).copied()?,
        declaration.ref_params.get(parameter).copied()?,
        declaration.value_ty(parameter)?,
        declarations,
    )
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

/// How a call binds each parameter slot of a function of `signature`
/// whose slots `slot_tys` types, as MIR's `parameter_bindings` gives it.
#[must_use]
pub fn parameter_bindings_of(
    signature: Signature,
    slot_tys: &[Option<Ty>],
    declarations: &Declarations,
) -> Vec<ParameterBinding> {
    let by_address = address_parameters_of(signature, slot_tys, declarations);
    let result = signature.result_slot();
    (0..slot_tys.len())
        .map(|slot| {
            if Some(slot) == result {
                ParameterBinding::Out
            } else if signature.is_ref(slot) || by_address.get(slot).copied().unwrap_or(false) {
                ParameterBinding::Address
            } else {
                ParameterBinding::Value
            }
        })
        .collect()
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
#[must_use]
pub fn entry_parameter_bindings_of(
    signature: Signature,
    entry_tys: &[Option<Ty>],
    declarations: &Declarations,
) -> Vec<ParameterBinding> {
    let params: Vec<Option<Ty>> = (0..entry_tys.len())
        .map(|slot| {
            signature.param_ty_with(slot, |slot| {
                entry_tys[slot]
                    .as_ref()
                    .map(|ty| entry_parameter_ty(ty).clone())
            })
        })
        .collect();
    parameter_bindings_of(signature, &params, declarations)
        .into_iter()
        .zip(entry_tys.iter().zip(&params))
        .map(|(binding, (entry, param))| {
            match entry
                .as_ref()
                .zip(param.as_ref())
                .and_then(|(entry, param)| entry_rebinding(entry, param, binding))
            {
                Some(EntryRebinding::Store { .. }) => ParameterBinding::Address,
                Some(EntryRebinding::Load { .. }) => ParameterBinding::Value,
                None => binding,
            }
        })
        .collect()
}

/// Whether each parameter slot of a function of `signature` whose slots
/// `slot_tys` types holds its caller's address.
///
/// That is the value [`by_address_parameter`] states for its callers, as
/// upstream's parameter of a by-address convention is the caller's
/// `!lit.ref`.
///
/// A `mut` or `ref` parameter, a `read` one of a memory-only type, and an
/// owned (`var`) one [`owned_in_memory`] keeps in memory are addresses;
/// any other owned (`var`, `deinit`) or register-passable `read` one is the
/// value. A parameter declared of reference type holds that reference as
/// its value, not an address of it. A slot typed by nothing is no address.
#[must_use]
pub fn address_parameters_of(
    signature: Signature,
    slot_tys: &[Option<Ty>],
    declarations: &Declarations,
) -> Vec<bool> {
    slot_tys
        .iter()
        .enumerate()
        .map(|(parameter, ty)| {
            let Some(ty) = ty else {
                return false;
            };
            let reference = signature.is_ref(parameter);
            let owned = signature.is_owned(parameter);
            let convention = Some(if owned {
                ArgConvention::Var
            } else {
                ArgConvention::Imm
            });
            reference_record(ty).is_none()
                && (by_address(convention, reference, ty, declarations).is_some()
                    || owned && owned_in_memory(ty, declarations))
        })
        .collect()
}

/// The store size, in bytes, up to which upstream's `LowerArgConventions`
/// passes an owned argument in a register: its `mem-to-reg-size-limit`
/// option (`maxInlineSize`).
pub const MEM_TO_REG_SIZE_LIMIT: u64 = 256;

/// Whether an owned (`var`) argument of type `ty` stays behind its address
/// once upstream's `LowerArgConventions` has lowered it.
///
/// Upstream's caller passes every owned argument `owned_in_mem`, and
/// `LowerArgConventions` lowers it to a register only for a
/// register-passable type whose store size on the target is at most
/// [`MEM_TO_REG_SIZE_LIMIT`]. So it does for a memory-only type, and for a
/// register-passable one over that size, where `lowerPointerType` keeps
/// the `owned_in_mem` pointer the caller's temporary passes. A collector's
/// pack is upstream's `VariadicPack`, a register-passable struct of one
/// `!lit.ref.pack`, so it is passed as its value.
///
/// The size is the native layout's on the one supported target triple. A
/// register-passable type no layout closes (a type parameter bound by
/// `RegisterPassable`, before elaboration) is passed as its value until an
/// instance closes it.
#[must_use]
pub fn owned_in_memory(ty: &Ty, declarations: &Declarations) -> bool {
    if matches!(
        ty.kind(),
        TyKind::Ref(_) | TyKind::VariadicPack(_) | TyKind::RuntimePack(_)
    ) || mojito_types::types::variadic_pack_owned(ty.kind()).is_some()
    {
        return false;
    }
    if !declarations.register_passable(ty) {
        return true;
    }
    let target = mojito_native_core::target::NativeTarget::new(
        mojito_native_core::target::Triple::X86_64UnknownLinuxGnu,
    );
    let structs = struct_field_index_reaching(declarations, ty);
    mojito_native_core::layout::LayoutCx {
        target: &target,
        structs: &structs,
    }
    .layout_of(ty)
    .is_ok_and(|layout| layout.size > MEM_TO_REG_SIZE_LIMIT)
}

/// The positions of the operands `LowerArgConventions`' caller half loads
/// at a direct `call` in a lowered body, in its order.
///
/// The call is of `declaration`, its operands of types `operand_tys`, its
/// spread operand at `spread`. They are a `deinit` receiver an instance
/// makes register-passable, a `read` one it makes register-passable, and
/// each operand passing a reference where the callee takes the parameter
/// by value.
///
/// It is that pass's rule at a `call`, for a reader of the call's operand
/// types alone, as `LowerArgConventions` reads a `kgen.call`'s.
#[must_use]
pub fn loaded_call_operands(
    declaration: &FunctionDeclaration,
    operand_tys: &[Ty],
    spread: Option<usize>,
    declarations: &Declarations,
) -> Vec<usize> {
    let registers = operand_positions(operand_tys.len());
    declared_call(declaration, &registers, spread).map_or_else(Vec::new, |bound| {
        loaded_operands(&bound, operand_tys, declarations)
    })
}

/// The positions of the operands `LowerArgConventions`' caller half loads
/// at a `call.indirect` through a value of type `callee`, which
/// spreads no pack, in its order.
///
/// Its operands, the callee's value aside, are of types `operand_tys`.
/// They are each operand passing a reference where the callee's function
/// type takes the parameter by value (a `read x: T` at `T = Int`).
///
/// It is that pass's rule at a `call.indirect`, for a reader of the call's
/// operand types alone, as `LowerArgConventions` reads a
/// `kgen.call_indirect`'s.
#[must_use]
pub fn loaded_indirect_call_operands(
    callee: &Ty,
    operand_tys: &[Ty],
    declarations: &Declarations,
) -> Vec<usize> {
    let registers = operand_positions(operand_tys.len());
    function_signature(callee)
        .and_then(|signature| signature_call(signature, &registers))
        .map_or_else(Vec::new, |bound| {
            loaded_operands(&bound, operand_tys, declarations)
        })
}

/// The positions of the operands `LowerArgConventions`' caller half
/// stores into a temporary of their own at a direct `call`, in its order.
///
/// The call is of `declaration`, its operands of types `operand_tys` once
/// [`loaded_call_operands`] are loaded, its spread operand at `spread`.
/// They are each owned operand [`owned_in_memory`] keeps in memory, the
/// receiver first.
#[must_use]
pub fn spilled_call_operands(
    declaration: &FunctionDeclaration,
    operand_tys: &[Ty],
    spread: Option<usize>,
    declarations: &Declarations,
) -> Vec<usize> {
    let registers = operand_positions(operand_tys.len());
    declared_call(declaration, &registers, spread).map_or_else(Vec::new, |bound| {
        spilled_operands(&bound, operand_tys, declarations)
    })
}

/// The positions of the operands `LowerArgConventions`' caller half
/// stores into a temporary of their own at a `call.indirect` through a
/// value of type `callee`, which spreads no pack, in its order.
///
/// Its operands, the callee's value aside, are of types `operand_tys` once
/// [`loaded_indirect_call_operands`] are loaded. They are each owned
/// operand [`owned_in_memory`] keeps in memory.
#[must_use]
pub fn spilled_indirect_call_operands(
    callee: &Ty,
    operand_tys: &[Ty],
    declarations: &Declarations,
) -> Vec<usize> {
    let registers = operand_positions(operand_tys.len());
    function_signature(callee)
        .and_then(|signature| signature_call(signature, &registers))
        .map_or_else(Vec::new, |bound| {
            spilled_operands(&bound, operand_tys, declarations)
        })
}

/// How a method receives its receiver, of type `receiver_ty` at the call,
/// by address.
///
/// A `mut` or `ref` receiver is a mutable reference, a `read` one of a
/// memory-only type an immutable one, and an owned (`var`, `deinit`) or
/// register-passable `read` receiver is `None`.
#[must_use]
pub fn by_address_receiver(
    declaration: &FunctionDeclaration,
    receiver_ty: &Ty,
    declarations: &Declarations,
) -> Option<Mutability> {
    let convention = declaration.receiver_convention;
    let reference = matches!(convention, Some(ArgConvention::Mut | ArgConvention::Ref));
    by_address(convention, reference, receiver_ty, declarations)
}

/// How a call through a function value, or a `def(...)` bound's
/// `__call__`, of function type `signature` receives each operand by
/// address.
///
/// One entry per operand, `None` for one received by value or taken by a collector. `None` overall when
/// the operands do not bind.
#[must_use]
pub fn signature_by_address_operands(
    signature: &FuncTy,
    positional: usize,
    spread: Option<usize>,
    declarations: &Declarations,
) -> Option<Vec<Option<Mutability>>> {
    let contract = Contract::Signature(signature);
    let parameters = signature_operand_parameters(signature, positional, spread)?;
    Some(
        parameters
            .into_iter()
            .map(|parameter| {
                let parameter = parameter?;
                contract.parameter(parameter, signature.params.get(parameter)?, declarations)
            })
            .collect(),
    )
}

/// The regular parameter each operand of a call through a trait bound
/// binds in `requirement`, its receiver excluded.
///
/// One entry per operand, `None` for an operand a collector takes. `None`
/// overall when the operands do not bind.
#[must_use]
pub fn requirement_operand_parameters(
    requirement: &TraitRequirement,
    positional: usize,
) -> Option<Vec<Option<usize>>> {
    operand_parameters(&CallShape::required(requirement), positional, None)
}

/// How a call through a trait bound receives a receiver of type
/// `receiver_ty` by address, under `requirement`'s receiver convention, as
/// upstream's call of a requirement reads its signature.
#[must_use]
pub fn requirement_by_address_receiver(
    requirement: &TraitRequirement,
    receiver_ty: &Ty,
    declarations: &Declarations,
) -> Option<Mutability> {
    let convention = requirement.receiver_convention;
    by_address(
        convention,
        is_reference(convention),
        receiver_ty,
        declarations,
    )
}

/// How a call through a trait bound receives `requirement`'s regular
/// parameter `parameter` by address.
///
/// The operand passes a value of type `operand_ty`: a requirement spells
/// its parameters over `Self`, so the operand's type is the parameter's at
/// the call.
#[must_use]
pub fn requirement_by_address_parameter(
    requirement: &TraitRequirement,
    parameter: usize,
    operand_ty: &Ty,
    declarations: &Declarations,
) -> Option<Mutability> {
    let convention = requirement.param_conventions.get(parameter).copied()?;
    by_address(
        convention,
        is_reference(convention),
        operand_ty,
        declarations,
    )
}

/// The reference an operand of type `operand` passes for a value of type
/// `value`, as upstream's `ref<P>` argument at a `P` parameter.
///
/// `LowerArgConventions` reads such an operand through or forwards it.
/// `None` when the operand is the value itself, a by-value `!lit.ref<Q>`
/// at a `!lit.ref<Q>` parameter included.
#[must_use]
pub fn addressed_operand<'t>(operand: &'t Ty, value: &Ty) -> Option<&'t RefTy> {
    match operand.kind() {
        TyKind::Ref(reference)
            if reference_depth(&reference.referent) == reference_depth(value) =>
        {
            Some(reference)
        }
        _ => None,
    }
}

/// The positions of the owned operands of a direct call of `declaration`.
///
/// The call has `operands` operands, its spread operand at `spread`. They
/// are those MIR's `owned_operands` gives, for a reader whose operands are
/// no registers.
#[must_use]
pub fn owned_operand_positions(
    declaration: &FunctionDeclaration,
    operands: usize,
    spread: Option<usize>,
) -> Vec<usize> {
    let positions = operand_positions(operands);
    declared_call(declaration, &positions, spread).map_or_else(Vec::new, |bound| {
        registers_to_positions(&bound.owned_registers())
    })
}

/// The positions among the `operands` operands of a call through a value
/// of type `callee`, a function type through any reference, that
/// MIR's `owned_operands` gives for a `call.indirect` without a spread.
#[must_use]
pub fn owned_signature_operand_positions(callee: &Ty, operands: usize) -> Vec<usize> {
    let positions = operand_positions(operands);
    function_signature(callee)
        .and_then(|signature| signature_call(signature, &positions))
        .map_or_else(Vec::new, |bound| {
            registers_to_positions(&bound.owned_registers())
        })
}

/// The owned operands of a method call without a spread, by position
/// ([`method_call`]).
///
/// The call is of `method` on a receiver of type `receiver`, which comes
/// first, over `arguments` arguments.
#[must_use]
pub fn owned_method_operand_positions(
    method: &str,
    receiver: &Ty,
    refined_bound: Option<&[String]>,
    arguments: usize,
    declarations: &Declarations,
) -> Vec<usize> {
    let positions = operand_positions(arguments + 1);
    let callees = Callees::unindexed(declarations);
    method_call(
        &callees,
        method,
        (positions[0], Some(receiver)),
        refined_bound,
        &positions[1..],
    )
    .map_or_else(Vec::new, |bound| {
        registers_to_positions(&bound.owned_registers())
    })
}

/// The owned operands of a witness call without a spread, by position
/// ([`witness_call`]).
///
/// The call is through a witness of the trait `trait_name`'s `requirement`
/// over `arguments` arguments, a receiver first when `receiver`.
#[must_use]
pub fn owned_witness_operand_positions(
    (trait_name, requirement): (&str, &str),
    receiver: bool,
    arguments: usize,
    declarations: &Declarations,
) -> Vec<usize> {
    let positions = operand_positions(arguments + usize::from(receiver));
    let (leading, arguments) = positions.split_at(usize::from(receiver));
    witness_call(
        declarations,
        (trait_name, requirement),
        leading.first().copied(),
        arguments,
    )
    .map_or_else(Vec::new, |bound| {
        registers_to_positions(&bound.owned_registers())
    })
}

/// The declarations of the functions a program calls, by lowered name:
/// its own, then an imported package's.
pub struct Callees<'a> {
    pub declarations: &'a Declarations,
    /// The program's own declarations by name; `None` when a lookup reads
    /// the declarations directly, for a reader of one instruction.
    local: Option<HashMap<&'a str, &'a FunctionDeclaration>>,
}

impl<'a> Callees<'a> {
    pub fn of(declarations: &'a Declarations) -> Self {
        Self {
            declarations,
            local: Some(
                declarations
                    .functions
                    .iter()
                    .map(|declaration| (declaration.lowered_name.as_str(), declaration))
                    .collect(),
            ),
        }
    }

    /// The callees of `declarations` unindexed, for one instruction's
    /// lookups.
    pub const fn unindexed(declarations: &'a Declarations) -> Self {
        Self {
            declarations,
            local: None,
        }
    }

    pub fn get(&self, name: &str) -> Option<&'a FunctionDeclaration> {
        let Some(local) = &self.local else {
            return self.declarations.function(name);
        };
        local.get(name).copied().or_else(|| {
            self.declarations
                .imported
                .as_ref()
                .and_then(|imported| imported.function(name))
        })
    }

    /// The requirement a method call of the trait-dispatch symbol
    /// `dispatch` binds over a receiver of type `receiver`
    /// ([`Declarations::call_requirement`]).
    pub fn requirement(
        &self,
        dispatch: &str,
        receiver: Option<&Ty>,
        refined_bound: Option<&[String]>,
    ) -> Option<&'a TraitRequirement> {
        self.declarations
            .call_requirement(dispatch, receiver, refined_bound)
    }
}

/// The contract a resolved call binds its operands by.
///
/// It is its callee's declaration, the requirement a call through a trait
/// bound selects, or the function type a call through a function value or
/// a `def(...)` bound reads.
#[derive(Clone, Copy)]
pub enum Contract<'a> {
    Declared(&'a FunctionDeclaration),
    Required(&'a TraitRequirement),
    Signature(&'a FuncTy),
}

impl<'a> Contract<'a> {
    /// The shape a call's operands bind by.
    pub fn shape(self) -> CallShape<'a> {
        match self {
            Self::Declared(declaration) => CallShape::declared(declaration),
            Self::Required(requirement) => CallShape::required(requirement),
            Self::Signature(signature) => CallShape {
                names: &signature.names,
                required: &signature.required,
                layout: signature.call_layout(),
            },
        }
    }

    /// How the callee receives a receiver of type `ty` by address.
    pub fn receiver(self, ty: &Ty, declarations: &Declarations) -> Option<Mutability> {
        match self {
            Self::Declared(declaration) => by_address_receiver(declaration, ty, declarations),
            Self::Required(requirement) => {
                requirement_by_address_receiver(requirement, ty, declarations)
            }
            Self::Signature(_) => None,
        }
    }

    /// How the callee receives its regular parameter `parameter`, whose
    /// operand has type `operand_ty`, by address. A requirement spells its
    /// parameters over `Self`, so the operand's type is the parameter's at
    /// the call.
    pub fn parameter(
        self,
        parameter: usize,
        operand_ty: &Ty,
        declarations: &Declarations,
    ) -> Option<Mutability> {
        match self {
            Self::Declared(declaration) => {
                by_address_parameter(declaration, declarations, parameter)
            }
            Self::Required(requirement) => {
                requirement_by_address_parameter(requirement, parameter, operand_ty, declarations)
            }
            Self::Signature(signature) => {
                let (convention, reference, ty) = signature_parameter(signature, parameter)?;
                by_address(convention, reference, ty, declarations)
            }
        }
    }

    /// Whether the callee takes its regular parameter `parameter` owned
    /// (`var`).
    fn owned(self, parameter: usize) -> bool {
        let conventions = match self {
            Self::Declared(declaration) => declaration.param_conventions.as_slice(),
            Self::Required(requirement) => requirement.param_conventions.as_slice(),
            Self::Signature(signature) => signature.conventions.as_slice(),
        };
        conventions.get(parameter).copied().flatten() == Some(ArgConvention::Var)
    }

    /// Whether the callee takes a keyword collector owned: a declared
    /// `var **kwargs`, or any a function type collects, `var` being the
    /// one convention a keyword collector is spelled with.
    fn owned_kw_collector(self) -> bool {
        match self {
            Self::Declared(declaration) => {
                declaration.kw_variadic_convention == Some(ArgConvention::Var)
            }
            Self::Signature(signature) => signature.kw_variadic.is_some(),
            Self::Required(_) => false,
        }
    }

    /// Whether the callee takes its receiver owned (`var`).
    fn owned_receiver(self) -> bool {
        let convention = match self {
            Self::Declared(declaration) => declaration.receiver_convention,
            Self::Required(requirement) => requirement.receiver_convention,
            Self::Signature(_) => None,
        };
        convention == Some(ArgConvention::Var)
    }

    /// The declared type of the regular parameter `parameter`. A
    /// requirement spells it over `Self`.
    pub fn parameter_ty(self, parameter: usize) -> Option<&'a Ty> {
        match self {
            Self::Declared(declaration) => declaration.value_ty(parameter),
            Self::Required(requirement) => requirement.param_types.get(parameter),
            Self::Signature(signature) => signature.params.get(parameter),
        }
    }

    /// The type of the regular parameter `parameter` when the callee
    /// receives it by value where its operand may be a reference: an owned
    /// one, or a `read` one an instance's substitution made
    /// register-passable. A requirement's parameters are never read here:
    /// the elaborator names the witness, whose declaration binds them, and
    /// writes the copy initializer's call itself.
    fn by_value_parameter(self, parameter: usize, declarations: &Declarations) -> Option<&'a Ty> {
        match self {
            Self::Declared(declaration) => by_value_parameter(declaration, declarations, parameter),
            Self::Required(_) => None,
            Self::Signature(signature) => signature_parameter(signature, parameter)
                .filter(|(convention, reference, ty)| {
                    !reference && by_address(*convention, false, ty, declarations).is_none()
                })
                .map(|(_, _, ty)| ty),
        }
    }
}

/// The call shape a callee's operands bind by: its positional layout and
/// the parameters it declares.
pub struct CallShape<'a> {
    pub names: &'a [String],
    pub required: &'a [bool],
    pub layout: CallLayout,
}

impl<'a> CallShape<'a> {
    pub fn declared(declaration: &'a FunctionDeclaration) -> Self {
        Self {
            names: &declaration.param_names,
            required: &declaration.required,
            layout: declaration.call_layout(),
        }
    }

    pub fn required(requirement: &'a TraitRequirement) -> Self {
        Self {
            names: &requirement.param_names,
            required: &requirement.required,
            layout: requirement.call_layout(),
        }
    }
}

/// A resolved call's operands as its callee's contract binds them.
pub struct BoundCall<'i> {
    pub contract: Contract<'i>,
    /// The receiver operand, for a method call or a subscript.
    pub receiver: Option<Reg>,
    /// Each regular operand, positional then keyword, with the parameter
    /// it binds (`None` for a collector's).
    pub operands: Vec<(Reg, Option<usize>)>,
}

impl BoundCall<'_> {
    /// Each operand passed to an owned (`var`) parameter, receiver, or
    /// keyword collector, the receiver first (MIR's `owned_operands`).
    pub fn owned_registers(&self) -> Vec<Reg> {
        self.receiver
            .filter(|_| self.contract.owned_receiver())
            .into_iter()
            .chain(
                self.operands
                    .iter()
                    .zip(self.owned_operands())
                    .filter_map(|((register, _), owned)| owned.then_some(*register)),
            )
            .collect()
    }

    /// Whether each of [`Self::operands`] is owned: it binds an owned
    /// (`var`) regular parameter, or the keyword collector of a callee
    /// that takes it owned (`var **kwargs`).
    fn owned_operands(&self) -> Vec<bool> {
        let kw_collector = self
            .contract
            .owned_kw_collector()
            .then(|| self.contract.shape())
            .map(|shape| shape.layout);
        self.operands
            .iter()
            .enumerate()
            .map(|(index, (_, parameter))| match parameter {
                Some(parameter) => self.contract.owned(*parameter),
                None => kw_collector
                    .is_some_and(|layout| layout.slot(index) == Some(LayoutSlot::KwVariadic)),
            })
            .collect()
    }
}

/// The regular parameter each of a call's operands binds, the receiver
/// excluded ([`call_operand_parameters`]).
///
/// A call passes its operands in its callee's layout ([`CallLayout`]), as
/// upstream's call passes one per declared parameter in order: each binds
/// the slot at its position, a collector's binding none. A `spread`
/// operand is the positional pack the call passes whole, at the positional
/// collector's slot.
pub fn operand_parameters(
    shape: &CallShape<'_>,
    positional: usize,
    spread: Option<usize>,
) -> Option<Vec<Option<usize>>> {
    let operands = shape
        .layout
        .bind(shape.names, shape.required, positional)
        .ok()?;
    if spread.is_some() && spread != operands.variadic {
        return None;
    }
    Some(
        (0..positional)
            .map(|index| match shape.layout.slot(index) {
                Some(LayoutSlot::Regular(parameter)) => Some(parameter),
                _ => None,
            })
            .collect(),
    )
}

/// A direct call of the function `declaration` declares, passing `args`,
/// its spread operand at `spread`, bound as MIR's `bound_call` binds a `call`.
pub fn declared_call<'i>(
    declaration: &'i FunctionDeclaration,
    args: &'i [Reg],
    spread: Option<usize>,
) -> Option<BoundCall<'i>> {
    let parameters = call_operand_parameters(declaration, args.len(), spread)?;
    let (receiver, operands) = match args.split_first() {
        Some((receiver, operands)) if passes_receiver(declaration) => (Some(*receiver), operands),
        _ => (None, args),
    };
    Some(BoundCall {
        contract: Contract::Declared(declaration),
        receiver,
        operands: operand_list(operands, &parameters),
    })
}

/// A resolved call of the method `callee` on the receiver `receiver`, so
/// typed, passing `args`, bound as MIR's `bound_call` binds a
/// `call.method` without a spread.
///
/// A method of a trait bound (`__trait_dispatch.f$…`) binds the
/// requirement the bound declares over the receiver's type parameter, or
/// `refined_bound`, the bound the call records it was selected through,
/// and a `def(...)` bound's `__call__` the bound's function type
/// ([`callable_bound_requirement`]), whose callee is already the address
/// lowering formed and is no receiver.
pub fn method_call<'i>(
    callees: &Callees<'i>,
    callee: &str,
    (receiver, receiver_ty): (Reg, Option<&'i Ty>),
    refined_bound: Option<&[String]>,
    args: &[Reg],
) -> Option<BoundCall<'i>> {
    let receiver_ty = receiver_ty.map(receiver_value_ty);
    let contract = callees
        .get(callee)
        .map(Contract::Declared)
        .or_else(|| callable_bound_requirement(receiver_ty?, callee).map(Contract::Signature))
        .or_else(|| {
            callees
                .requirement(callee, receiver_ty, refined_bound)
                .map(Contract::Required)
        })?;
    let parameters = operand_parameters(&contract.shape(), args.len(), None)?;
    let formed = matches!(contract, Contract::Signature(_));
    Some(BoundCall {
        contract,
        receiver: (!formed).then_some(receiver),
        operands: operand_list(args, &parameters),
    })
}

/// A call through a witness of the trait `trait_name`'s `requirement`,
/// passing `args`, bound as MIR's `bound_call` binds a `call.param`
/// without a spread.
pub fn witness_call<'i>(
    declarations: &'i Declarations,
    (trait_name, requirement): (&str, &str),
    receiver: Option<Reg>,
    args: &[Reg],
) -> Option<BoundCall<'i>> {
    let contract = Contract::Required(declarations.witness_requirement(trait_name, requirement)?);
    let parameters = operand_parameters(&contract.shape(), args.len(), None)?;
    Some(BoundCall {
        contract,
        receiver,
        operands: operand_list(args, &parameters),
    })
}

/// A call through a value of the function type `signature`, passing
/// `args`, bound as MIR's `bound_call` binds a `call.indirect`.
pub fn signature_call<'i>(signature: &'i FuncTy, args: &'i [Reg]) -> Option<BoundCall<'i>> {
    let contract = Contract::Signature(signature);
    let parameters = operand_parameters(&contract.shape(), args.len(), None)?;
    Some(BoundCall {
        contract,
        receiver: None,
        operands: operand_list(args, &parameters),
    })
}

/// The function type a callee of type `ty` is called by, through any
/// reference to it.
pub fn function_signature(ty: &Ty) -> Option<&FuncTy> {
    match ty.kind() {
        TyKind::Ref(reference) => function_signature(&reference.referent),
        TyKind::Func(function) => Some(function),
        TyKind::GenericFunc(generic) => Some(&generic.func),
        _ => None,
    }
}

/// A call's operands with the parameters they bind.
pub fn operand_list(args: &[Reg], parameters: &[Option<usize>]) -> Vec<(Reg, Option<usize>)> {
    args.iter()
        .copied()
        .zip(parameters.iter().copied())
        .collect()
}

/// The native layout's struct-field index: each declared struct's field
/// types, by its name.
pub fn struct_field_index(
    declarations: &Declarations,
) -> mojito_native_core::layout::StructFieldIndex {
    let mut index = mojito_native_core::layout::StructFieldIndex::default();
    for declaration in &declarations.structs {
        index.insert(
            declaration.name.clone(),
            declaration
                .fields
                .iter()
                .map(|(_, ty)| ty.clone())
                .collect(),
        );
    }
    index
}

/// [`struct_field_index`] over the structs `ty` reaches, each looked up in
/// `declarations`.
pub fn struct_field_index_reaching(
    declarations: &Declarations,
    ty: &Ty,
) -> mojito_native_core::layout::StructFieldIndex {
    let mut index = mojito_native_core::layout::StructFieldIndex::default();
    for (name, fields) in reached_struct_fields(ty, |name| {
        declarations.structure(name).map(|declaration| {
            declaration
                .fields
                .iter()
                .map(|(_, ty)| ty.clone())
                .collect()
        })
    }) {
        index.insert(name, fields);
    }
    index
}

/// Each struct `ty` reaches through its own structure and its structs'
/// field types, beside those field types as `fields` gives them. A struct
/// `fields` does not know ends the walk there.
pub fn reached_struct_fields(
    ty: &Ty,
    mut fields: impl FnMut(&str) -> Option<Vec<Ty>>,
) -> Vec<(String, Vec<Ty>)> {
    let mut reached = Vec::new();
    let mut seen = HashSet::new();
    let mut pending = vec![ty.clone()];
    while let Some(ty) = pending.pop() {
        let named = std::cell::RefCell::new(Vec::new());
        mojito_types::types::mentions(&ty, &|nested| {
            if let Some((name, _)) = nested.kind().as_non_simd_struct() {
                named.borrow_mut().push(name.to_string());
            }
            false
        });
        for name in named.into_inner() {
            if seen.insert(name.clone())
                && let Some(types) = fields(&name)
            {
                pending.extend(types.iter().cloned());
                reached.push((name, types));
            }
        }
    }
    reached
}

/// Registers standing for the positions of `operands` operands, operand
/// `i` register `i`, for a binding read by position.
fn operand_positions(operands: usize) -> Vec<Reg> {
    (0..operands)
        .map(|position| Reg(u32::try_from(position).unwrap_or(u32::MAX)))
        .collect()
}

/// The positions [`operand_positions`]' `registers` stand for.
fn registers_to_positions(registers: &[Reg]) -> Vec<usize> {
    registers
        .iter()
        .map(|register| register.0 as usize)
        .collect()
}

/// How a parameter of `convention` and type `ty` is received by address,
/// `reference` when the callee binds it as a reference.
fn by_address(
    convention: Option<ArgConvention>,
    reference: bool,
    ty: &Ty,
    declarations: &Declarations,
) -> Option<Mutability> {
    if reference {
        return Some(Mutability::Mutable);
    }
    match convention {
        None | Some(ArgConvention::Imm) => {
            (!declarations.register_passable(ty)).then_some(Mutability::Immutable)
        }
        Some(_) => None,
    }
}

/// Whether a parameter of `convention` binds its operand as a reference.
const fn is_reference(convention: Option<ArgConvention>) -> bool {
    matches!(convention, Some(ArgConvention::Mut | ArgConvention::Ref))
}

/// A function type's regular parameter `parameter`: its convention,
/// whether it binds its operand as a reference, and its type.
fn signature_parameter(
    signature: &FuncTy,
    parameter: usize,
) -> Option<(Option<ArgConvention>, bool, &Ty)> {
    let ty = signature.params.get(parameter)?;
    let convention = signature.conventions.get(parameter).copied().flatten();
    let reference = is_reference(convention)
        || signature
            .ref_params
            .get(parameter)
            .is_some_and(Option::is_some);
    Some((convention, reference, ty))
}

/// The positions [`loaded_call_operands`] and
/// [`loaded_indirect_call_operands`] give for the call `bound`, its
/// operands standing for their positions, of types `operand_tys`.
fn loaded_operands(
    bound: &BoundCall<'_>,
    operand_tys: &[Ty],
    declarations: &Declarations,
) -> Vec<usize> {
    let ty = |register: Reg| &operand_tys[register.0 as usize];
    let mut loaded = Vec::new();
    if let (Some(receiver), Contract::Declared(declaration)) = (bound.receiver, bound.contract) {
        let taken = declaration.receiver_convention == Some(ArgConvention::Deinit)
            && addressed_receiver(ty(receiver))
                .is_some_and(|reference| declarations.register_passable(&reference.referent));
        if taken || by_value_receiver(declaration, ty(receiver), declarations) {
            loaded.push(receiver);
        }
    }
    for &(register, parameter) in &bound.operands {
        let by_value = parameter
            .and_then(|parameter| bound.contract.by_value_parameter(parameter, declarations));
        if by_value
            .is_some_and(|parameter_ty| addressed_operand(ty(register), parameter_ty).is_some())
        {
            loaded.push(register);
        }
    }
    registers_to_positions(&loaded)
}

/// The positions [`spilled_call_operands`] and
/// [`spilled_indirect_call_operands`] give for the call `bound`, its
/// operands standing for their positions, of types `operand_tys`.
fn spilled_operands(
    bound: &BoundCall<'_>,
    operand_tys: &[Ty],
    declarations: &Declarations,
) -> Vec<usize> {
    let spilled: Vec<Reg> = bound
        .owned_registers()
        .into_iter()
        .filter(|register| {
            let ty = &operand_tys[register.0 as usize];
            ty.kind().address_parts().is_none() && owned_in_memory(ty, declarations)
        })
        .collect();
    registers_to_positions(&spilled)
}

/// The type of a callee's regular parameter `parameter` when it receives
/// it by value where its operand may be a reference: an owned one, or a
/// `read` one an instance's substitution made register-passable.
fn by_value_parameter<'d>(
    declaration: &'d FunctionDeclaration,
    declarations: &Declarations,
    parameter: usize,
) -> Option<&'d Ty> {
    (!declaration
        .ref_params
        .get(parameter)
        .copied()
        .unwrap_or(true)
        && by_address_parameter(declaration, declarations, parameter).is_none())
    .then(|| declaration.value_ty(parameter))
    .flatten()
}

/// Whether a method receives by value the receiver a reference of type
/// `operand_ty` addresses: a `read` receiver an instance's substitution
/// made register-passable.
fn by_value_receiver(
    declaration: &FunctionDeclaration,
    operand_ty: &Ty,
    declarations: &Declarations,
) -> bool {
    addressed_receiver(operand_ty).is_some_and(|reference| {
        matches!(
            declaration.receiver_convention,
            None | Some(ArgConvention::Imm)
        ) && by_address_receiver(declaration, &reference.referent, declarations).is_none()
    })
}

/// The reference layers `ty` nests: each `!lit.ref` (`TyKind::Ref`)
/// layer. A pointer is a value, not a layer.
fn reference_depth(ty: &Ty) -> usize {
    let mut depth = 0;
    let mut current = ty;
    while let TyKind::Ref(reference) = current.kind() {
        depth += 1;
        current = &reference.referent;
    }
    depth
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_checked::checked::{CheckedCallArgument, CheckedCallBoundary};
    use mojito_types::types::AddressSpaceSlot;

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
        entry: Ty,
    ) -> (Vec<ParameterBinding>, Vec<ParameterBinding>) {
        let mut declaration =
            FunctionDeclaration::positional("f", [("x".to_owned(), param)], Ty::none());
        declaration.param_conventions[0] = convention;
        let signature = Signature::of(Some(&declaration));
        let declarations = Declarations::default();
        let entry_tys = [Some(entry)];
        let params = [signature.param_ty_with(0, |_| None)];
        (
            entry_parameter_bindings_of(signature, &entry_tys, &declarations),
            parameter_bindings_of(signature, &params, &declarations),
        )
    }

    fn pointer_to(element: Ty) -> Ty {
        Ty::kgen_pointer(element, AddressSpaceSlot::GENERIC)
    }

    #[test]
    fn a_generator_form_entry_binds_the_callers_address() {
        for convention in [Some(ArgConvention::Var), Some(ArgConvention::Deinit), None] {
            let (entry, instance) = bindings_at(Ty::int(), convention, pointer_to(Ty::int()));
            assert_eq!(entry, [ParameterBinding::Address], "{convention:?}");
            assert_eq!(instance, [ParameterBinding::Value], "{convention:?}");
        }
    }

    #[test]
    fn an_instance_form_entry_binds_as_the_instance_does() {
        for convention in [Some(ArgConvention::Var), Some(ArgConvention::Deinit), None] {
            let (entry, instance) = bindings_at(Ty::int(), convention, Ty::int());
            assert_eq!(entry, instance, "{convention:?}");
            assert_eq!(entry, [ParameterBinding::Value], "{convention:?}");
        }
    }

    #[test]
    fn a_raw_address_parameter_is_its_own_entry() {
        let (entry, instance) = bindings_at(pointer_to(Ty::int()), None, pointer_to(Ty::int()));
        assert_eq!(entry, instance);
        assert_eq!(entry, [ParameterBinding::Value]);
    }
}
