//! By-address call operands.
//!
//! Upstream's `lit.call` takes an argument its callee receives by address —
//! a `mut` or `ref` parameter, or a `read` one of a memory-only type — as a
//! `!lit.ref` of the caller's storage, and loads nothing. MIR lowering
//! forms that `ref.make` of the operand's retained place where it lowers
//! the call (`Flatten::address_operand`), by the check's verdict; the
//! instruction names the storage nowhere else. This module reads the
//! contract each call binds its operands by, for the phases after lowering:
//! a direct call's, a resolved `call.method`'s, and a checked subscript's
//! accessor's declaration; a method call through a trait bound's
//! requirement, as upstream's call of a requirement reads the
//! requirement's signature; a call through a function value
//! (`call.indirect`) and a `def(...)` bound's `__call__`, the value's or
//! the bound's function type, as upstream's indirect `lit.call` reads the
//! callee's `!lit.fn` signature; and a type parameter's copy construction
//! (`T(copy=x)`), its copy initializer's `read copy: Self`.
//!
//! A concrete register-passable `read` argument is passed by value, as
//! upstream's IR generation passes it under its `imm` convention. One an
//! instance's substitution makes register-passable (a `read x: T` at
//! `T = Int`) is upstream's `imm_mem`: it stays an address until
//! `LowerArgConventions`' caller half reads it through its reference once
//! elaborated ([`load_register_passable_operands`]). That half also takes a
//! `deinit` receiver an instance makes register-passable (`Optional[T]` at
//! `T = Int`) out of the storage its `ref.make` addresses, as upstream's
//! pass passes a `DeinitMem` operand as an owned value there.
//! An artifact written before lowering passed by-address operands as
//! references has its calls addressed by that contract as it loads
//! ([`upgrade_call_operands`]).

use crate::mir::bound_calls::callable_bound_requirement;
use crate::mir::legacy_places::{LegacyCallPlaces, LegacyCursor, LegacyOperandTables};
use crate::mir::{
    MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr, MirPlace,
    MirSubscriptArg, Proj, Reg, Signature, TraitRequirement, count_register_reads,
    instruction_regions, instruction_regions_mut, mir_place_handle_ty, place_holds_reference,
    place_value_ty,
};
use mojito_ast::ast::ArgConvention;
use mojito_ast::call::{CallLayout, LayoutSlot};
use mojito_hir::hir::VarId;
use mojito_types::origin::{Mutability, RefTy};
use mojito_types::types::{FuncTy, Ty, TyKind};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::BuildHasher;

/// Whether a `call` of `declaration` passes its receiver as operand 0.
///
/// A `call` of a function that declares a receiver, other than an
/// initializer's `out self`, passes that receiver first, as upstream's
/// `kgen.call` of a method passes `self` as its operand 0; its remaining
/// operands follow in the callee's call layout, so operand *i* binds the
/// callee's body slot *i* ([`MirFunctionDeclaration::slot_parameter`]).
/// The callee's declaration gives each operand its convention, as
/// upstream's callee signature does; the call records none of its own.
#[must_use]
pub fn passes_receiver(declaration: &MirFunctionDeclaration) -> bool {
    let initializer = mojito_symbol::symbol::split_method_symbol(&declaration.lowered_name)
        .and_then(|(_, member)| member.split('$').next())
        .is_some_and(mojito_symbol::symbol::is_initializer_member);
    declaration.has_receiver
        && declaration.receiver_convention != Some(ArgConvention::Out)
        && !initializer
}

/// Whether a call of `declaration` in a lowered body passes the address of
/// the storage its result initializes ([`MirInstr::Call`]'s `result`).
///
/// Upstream's signature makes an `out` result a trailing `byref_result`
/// input, whose address the call passes, unless the result's type is
/// register-passable and the function does not raise
/// (`Signatures.cpp`, `TypeConvention::MemoryOnly`): the declaration's
/// [`MirFunctionDeclaration::byref_result`], its body's last parameter
/// slot. Every other function returns its result as the call's value.
#[must_use]
pub const fn passes_result_slot(declaration: &MirFunctionDeclaration) -> bool {
    declaration.byref_result()
}

/// Whether `symbol` names an initializer, the only callee a call may pass
/// a result slot ([`passes_result_slot`]).
#[must_use]
pub fn names_initializer(symbol: &str) -> bool {
    mojito_symbol::symbol::is_initializer_symbol(symbol)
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
    declaration: &MirFunctionDeclaration,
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
    declaration: &MirFunctionDeclaration,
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

/// The operands of a checked subscript (`index.get`, `index.multi`,
/// `index.multi_set`) as a call of its accessor `declaration` binds them,
/// its receiver excluded.
///
/// One entry per operand, in the accessor's layout, a store's value last.
/// `None` overall when the instruction is no checked subscript or its
/// operands do not bind.
#[must_use]
pub fn subscript_operand_parameters(
    instruction: &MirInstr,
    declaration: &MirFunctionDeclaration,
) -> Option<Vec<BoundOperand>> {
    subscript_operands(instruction, &CallShape::declared(declaration))
}

/// A checked subscript's operands as a call of shape `shape` binds them.
fn subscript_operands(instruction: &MirInstr, shape: &CallShape<'_>) -> Option<Vec<BoundOperand>> {
    let subscript = SubscriptOperands::of(instruction)?;
    let parameters = operand_parameters(shape, subscript.operands.len(), None)?;
    Some(
        subscript
            .operands
            .into_iter()
            .zip(parameters)
            .map(|(register, parameter)| BoundOperand {
                register,
                parameter,
            })
            .collect(),
    )
}

/// How a callee receives its regular parameter `parameter` by address.
///
/// The answer is the mutability of the reference its operand is, `None`
/// when it is received by value (an owned, `deinit`, or register-passable
/// `read` one).
#[must_use]
pub fn by_address_parameter(
    declaration: &MirFunctionDeclaration,
    declarations: &MirDeclarations,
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
/// trailing `byref_result` ([`MirFunctionDeclaration::byref_result`]), to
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
/// ([`crate::mir::returns_out_self`]).
#[must_use]
pub fn is_initializer(name: &str, declarations: &MirDeclarations) -> bool {
    mojito_symbol::symbol::is_initializer_symbol(name)
        && declarations
            .function(name)
            .is_none_or(|declaration| crate::mir::returns_out_self(name, declaration))
}

/// How a call binds each parameter of `function`, named `name`.
///
/// See [`ParameterBinding`]: the `byref_result` slot is the call's result
/// slot, a parameter [`address_parameters`] or its reference mask names is
/// the caller's storage, and any other is the operand's value.
#[must_use]
pub fn parameter_bindings(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Vec<ParameterBinding> {
    parameter_bindings_of(
        declarations.signature(name),
        &body_slot_tys(function, declarations.signature(name)),
        declarations,
    )
}

/// How a call binds each parameter slot of a function of `signature`
/// whose slots `slot_tys` types, as [`parameter_bindings`] gives it.
#[must_use]
pub fn parameter_bindings_of(
    signature: Signature,
    slot_tys: &[Option<Ty>],
    declarations: &MirDeclarations,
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

/// Whether each parameter slot of `function` holds its caller's address.
///
/// The receiver counts as a parameter. This is the callee half of the rule
/// [`by_address_parameter`] states for its callers, as upstream's parameter
/// of a by-address convention is the caller's `!lit.ref`.
///
/// A `mut` or `ref` parameter, a `read` one of a memory-only type, and an
/// owned (`var`) one [`owned_in_memory`] keeps in memory are addresses;
/// any other owned (`var`, `deinit`) or register-passable `read` one is the
/// value. A parameter declared of reference type holds that reference as
/// its value, not an address of it. `signature` is the function's.
#[must_use]
pub fn address_parameters(
    function: &MirFunction,
    signature: Signature,
    declarations: &MirDeclarations,
) -> Vec<bool> {
    address_parameters_of(signature, &body_slot_tys(function, signature), declarations)
}

/// Whether each parameter slot of a function of `signature` whose slots
/// `slot_tys` types holds its caller's address, as [`address_parameters`]
/// gives it. A slot typed by nothing does not.
#[must_use]
pub fn address_parameters_of(
    signature: Signature,
    slot_tys: &[Option<Ty>],
    declarations: &MirDeclarations,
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
            crate::mir::verify::reference_record(ty).is_none()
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
pub fn owned_in_memory(ty: &Ty, declarations: &MirDeclarations) -> bool {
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
    let structs = crate::mir::struct_field_index_reaching(declarations, ty);
    mojito_native_core::layout::LayoutCx {
        target: &target,
        structs: &structs,
    }
    .layout_of(ty)
    .is_ok_and(|layout| layout.size > MEM_TO_REG_SIZE_LIMIT)
}

/// Pass each owned operand [`owned_in_memory`] keeps in memory as a
/// reference to a temporary; returns whether any operand moved.
///
/// `function` is a lowered body. Upstream's caller passes such an operand
/// `owned_in_mem`, and `LowerArgConventions` leaves that temporary for a
/// memory-only type or one over [`MEM_TO_REG_SIZE_LIMIT`]. An owned
/// operand is one an owned regular parameter, receiver, or keyword
/// collector (`var **kwargs`) binds.
///
/// The temporary is a `pop.stack_allocation` the value is stored into,
/// passed through a `pointer.convert` ([`crate::mir::spill_to_allocation`]),
/// one per operand, so two operands holding one value never share it. The
/// callee owns the temporary's value: it binds the parameter to the
/// address ([`parameter_bindings`]) and destroys it there. A body not
/// lowered yet keeps its operands, which its lowering passes so.
pub fn store_owned_in_memory_operands(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) -> bool {
    if !function.is_lowered() {
        return false;
    }
    let callees = Callees::of(declarations);
    let mut next = function.n_regs;
    let mut types = Vec::new();
    let changed = store_in_blocks(
        &mut function.body,
        &function.reg_types,
        &mut StoreContext {
            declarations,
            callees: &callees,
            next: &mut next,
            types: &mut types,
        },
    );
    function.n_regs = next;
    for (register, ty, from) in types {
        function.reg_types.insert(register, ty);
        if let Some(span) = function.spans.0.get(&from).cloned() {
            function.spans.0.insert(register, span);
        }
    }
    changed
}

/// The positions of the operands [`load_register_passable_operands`]
/// loads at a direct `call` in a lowered body, in its order.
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
    declaration: &MirFunctionDeclaration,
    operand_tys: &[Ty],
    spread: Option<usize>,
    declarations: &MirDeclarations,
) -> Vec<usize> {
    let registers = operand_positions(operand_tys.len());
    declared_call(declaration, &registers, spread).map_or_else(Vec::new, |bound| {
        loaded_operands(&bound, operand_tys, declarations)
    })
}

/// The positions of the operands [`load_register_passable_operands`]
/// loads at a `call.indirect` through a value of type `callee`, which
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
    declarations: &MirDeclarations,
) -> Vec<usize> {
    let registers = operand_positions(operand_tys.len());
    function_signature(callee)
        .and_then(|signature| signature_call(signature, &registers))
        .map_or_else(Vec::new, |bound| {
            loaded_operands(&bound, operand_tys, declarations)
        })
}

/// The positions of the operands [`store_owned_in_memory_operands`]
/// stores into a temporary of their own at a direct `call`, in its order.
///
/// The call is of `declaration`, its operands of types `operand_tys` once
/// [`loaded_call_operands`] are loaded, its spread operand at `spread`.
/// They are each owned operand [`owned_in_memory`] keeps in memory, the
/// receiver first.
#[must_use]
pub fn spilled_call_operands(
    declaration: &MirFunctionDeclaration,
    operand_tys: &[Ty],
    spread: Option<usize>,
    declarations: &MirDeclarations,
) -> Vec<usize> {
    let registers = operand_positions(operand_tys.len());
    declared_call(declaration, &registers, spread).map_or_else(Vec::new, |bound| {
        spilled_operands(&bound, operand_tys, declarations)
    })
}

/// The positions of the operands [`store_owned_in_memory_operands`]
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
    declarations: &MirDeclarations,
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
    declaration: &MirFunctionDeclaration,
    receiver_ty: &Ty,
    declarations: &MirDeclarations,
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
    declarations: &MirDeclarations,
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
    declarations: &MirDeclarations,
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
    declarations: &MirDeclarations,
) -> Option<Mutability> {
    let convention = requirement.param_conventions.get(parameter).copied()?;
    by_address(
        convention,
        is_reference(convention),
        operand_ty,
        declarations,
    )
}

/// The operands of a checked subscript through a trait bound as a call of
/// its accessor's `requirement` binds them, its receiver excluded
/// ([`subscript_operand_parameters`]).
#[must_use]
pub fn subscript_requirement_operand_parameters(
    instruction: &MirInstr,
    requirement: &TraitRequirement,
) -> Option<Vec<BoundOperand>> {
    subscript_operands(instruction, &CallShape::required(requirement))
}

/// The value a receiver or callee operand of `ty` passes: the referent of
/// the reference it is passed as ([`addressed_receiver`]).
#[must_use]
pub fn receiver_value_ty(ty: &Ty) -> &Ty {
    addressed_receiver(ty).map_or(ty, |reference| &reference.referent)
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

/// The reference a receiver, or a bound's callee, operand of type
/// `operand` passes.
///
/// A receiver's value is always a nominal type (a struct, a type
/// parameter, a trait), since no type declares a method on a reference, so
/// `ref<Self>` against `Self` is exactly an operand of reference type.
#[must_use]
pub fn addressed_receiver(operand: &Ty) -> Option<&RefTy> {
    match operand.kind() {
        TyKind::Ref(reference) => Some(reference),
        _ => None,
    }
}

/// Read a call's by-address operand through its reference where the
/// callee takes the parameter by value.
///
/// `function` is an elaborated instance, and the read is a `ref.read`, as
/// upstream's `LowerArgConventions` loads a register-passable argument at
/// the call. A `deinit` receiver the instance makes register-passable is
/// instead taken out of the storage its `ref.make` addresses
/// ([`MirInstr::take_place`]) just before the call, as upstream's pass
/// passes a `DeinitMem` operand as an owned value there, and a `ref.make`
/// the call alone read is retired. Returns whether any operand was read.
///
/// In a body `lower-memory` lowered ([`MirFunction::is_lowered`]) the
/// read is a `pop.load` through the operand, and the take of a `deinit`
/// receiver a `pop.load` through the address the receiver passes, as a
/// move is a load there.
pub fn load_register_passable_operands(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) -> bool {
    let callees = Callees::of(declarations);
    let mut next = function.n_regs;
    let mut types = Vec::new();
    let mut made = HashMap::new();
    collect_made_places(&function.body, &mut made);
    let mut reads = vec![0; function.n_regs as usize];
    count_register_reads(&mut function.body, &mut reads);
    let mut retired = Vec::new();
    let lowered = function.is_lowered();
    let changed = load_in_blocks(
        &mut function.body,
        &function.reg_types,
        &mut LoadContext {
            lowered,
            declarations,
            callees: &callees,
            next: &mut next,
            types: &mut types,
            made: &made,
            reads: &reads,
            retired: &mut retired,
        },
    );
    function.n_regs = next;
    for (register, ty, from) in types {
        function.reg_types.insert(register, ty);
        if let Some(span) = function.spans.0.get(&from).cloned() {
            function.spans.0.insert(register, span);
        }
    }
    if !retired.is_empty() {
        retire_made_references(&mut function.body, &retired);
        for register in retired {
            function.reg_types.remove(&register);
            function.spans.0.remove(&register);
        }
    }
    changed
}

/// Read each operand an instance's call passes by address through its
/// reference, where a builtin answers the call and takes its operands by
/// value.
///
/// The elaborator answers a requirement call itself when an instance's
/// receiver is a compiler-modeled type with no witness (`len` of a
/// `Tuple` through `Sized`), and the template passed the receiver and
/// each memory-only `read` operand as a `ref.make` of its place, as
/// lowering forms it. Each becomes a `ref.read` of its reference, returned
/// for the caller to splice ahead of the call, as upstream's
/// `LowerArgConventions` loads a `ref<P>` argument at a by-value `P`
/// slot: the receiver when it is passed as a reference
/// ([`addressed_receiver`]), and each regular operand `operands` pairs
/// with the requirement's by-address verdict
/// ([`call_by_address_operands`]), which lowering addressed exactly.
pub fn read_addressed_operands<'r>(
    function: &mut MirFunction,
    receiver: &'r mut Reg,
    operands: impl IntoIterator<Item = (&'r mut Reg, bool)>,
) -> Vec<MirInstr> {
    let referent = |function: &MirFunction, register: &Reg| {
        function
            .reg_types
            .get(&register.0)
            .and_then(addressed_receiver)
            .map(|reference| reference.referent.clone())
    };
    let mut reads = vec![(referent(function, receiver), receiver)];
    for (register, by_address) in operands {
        let read = by_address.then(|| referent(function, register)).flatten();
        reads.push((read, register));
    }
    let mut loads = Vec::new();
    for (referent, register) in reads {
        let Some(referent) = referent else {
            continue;
        };
        let loaded = Reg(function.n_regs);
        function.n_regs += 1;
        function.reg_types.insert(loaded.0, referent);
        if let Some(span) = function.spans.0.get(&register.0).cloned() {
            function.spans.0.insert(loaded.0, span);
        }
        loads.push(MirInstr::ReadRef {
            dest: loaded,
            reference: *register,
        });
        *register = loaded;
    }
    loads
}

/// How a call receives its receiver and each regular operand by address,
/// as upstream's `lit.call` operand types encode it: a `!lit.ref<P>` at
/// each parameter the callee receives by address, `P` elsewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallByAddress {
    /// The receiver, with the mutability of the reference it is passed as
    /// (`None` by value).
    pub receiver: Option<(Reg, Option<Mutability>)>,
    /// Each regular operand, positional then keyword.
    pub operands: Vec<ByAddressOperand>,
}

/// One regular operand of a [`CallByAddress`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByAddressOperand {
    pub register: Reg,
    /// The parameter it binds, `None` for a collector's.
    pub parameter: Option<usize>,
    /// The mutability of the reference it is passed as, `None` by value.
    pub by_address: Option<Mutability>,
    /// The parameter's type at the call, which a `ref<P>` operand
    /// addresses ([`addressed_operand`]); `None` for a collector's operand
    /// and the copy initializer's `copy: Self`.
    pub parameter_ty: Option<Ty>,
}

/// The receiver and regular operands `instruction`, a call of `function`,
/// passes by address.
///
/// It reads a direct `call`, a resolved or trait-bound `call.method`, a
/// checked subscript, a `call.indirect` or `def(...)` bound's `__call__`,
/// and a type parameter's copy construction, each bound by the contract
/// [`upgrade_call_operands`] reads. `None` when the instruction binds no
/// contract.
#[must_use]
pub fn call_by_address_operands(
    function: &MirFunction,
    instruction: &MirInstr,
    declarations: &MirDeclarations,
) -> Option<CallByAddress> {
    let reg_types = &function.reg_types;
    let callees = Callees::of(declarations);
    let bound = bound_call(instruction, &callees, reg_types)?;
    let receiver = bound.receiver.map(|register| {
        let by_address = reg_types
            .get(&register.0)
            .and_then(|ty| bound.contract.receiver(receiver_value_ty(ty), declarations));
        (register, by_address)
    });
    let operands = bound
        .operands
        .iter()
        .map(|&(register, parameter)| {
            let parameter_ty = parameter
                .and_then(|parameter| bound.contract.parameter_ty(parameter))
                .cloned();
            let by_address =
                parameter
                    .zip(reg_types.get(&register.0))
                    .and_then(|(parameter, operand)| {
                        let value = parameter_ty.as_ref().map_or_else(
                            || receiver_value_ty(operand),
                            |parameter_ty| {
                                addressed_operand(operand, parameter_ty)
                                    .map_or(operand, |reference| &reference.referent)
                            },
                        );
                        bound.contract.parameter(parameter, value, declarations)
                    });
            ByAddressOperand {
                register,
                parameter,
                by_address,
                parameter_ty,
            }
        })
        .collect();
    Some(CallByAddress { receiver, operands })
}

/// Every register a call of `function` passes as a reference to the value
/// its receiver or parameter takes, as upstream's `LowerArgConventions`
/// reads a `ref<P>` argument at a `P` slot.
///
/// A regular operand bound to a typed parameter is one when it is a
/// `ref<P>` against that parameter's `P` ([`addressed_operand`]), so a
/// `!lit.ref<Q>` value passed at a `!lit.ref<Q>` parameter is not. A
/// receiver, a callee value, a collector's operand, and every operand of a
/// call no contract binds (a builtin's) is one when it is of reference
/// type ([`addressed_receiver`]): no type declares a method on a
/// reference, and no builtin takes one. Registers are defined once, so a
/// backend keys its by-address operand passing on the register's number.
#[must_use]
pub fn addressed_registers(function: &MirFunction, declarations: &MirDeclarations) -> HashSet<u32> {
    addressed_registers_in(&function.body, &function.reg_types, declarations)
}

/// Whether two places name the same storage, whatever local reference
/// either is reached through.
pub fn same_storage(left: &MirPlace, right: &MirPlace) -> bool {
    left.root == right.root
        && left.root_ty == right.root_ty
        && left.ty == right.ty
        && left.proj.len() == right.proj.len()
        && left.proj.iter().zip(&right.proj).all(|pair| match pair {
            (Proj::Field(left), Proj::Field(right)) => left == right,
            (Proj::Index(left), Proj::Index(right)) => left == right,
            (Proj::ConstIndex(left), Proj::ConstIndex(right)) => left == right,
            (Proj::Variant(left), Proj::Variant(right)) => left == right,
            (Proj::Rebind, Proj::Rebind) => true,
            _ => false,
        })
}

/// How a `ref` binding lends the reference it holds ([`stored_handle`]):
/// a `ref.make` of `place`, the binding's slot reached through itself,
/// typed `handle` is the binding's own handle.
#[derive(Clone, Debug)]
pub struct StoredHandle {
    pub place: MirPlace,
    pub handle: Ty,
}

/// How `place` lends the reference it holds to a callee wanting it as
/// mutable as `mutability`; `None` when `place` holds no reference.
///
/// Whether `place` holds one is decided from the binding
/// ([`place_holds_reference`]): `binds_root` says whether its root is a
/// `ref` binding, whose slot is reached through itself, as a runtime
/// alias's read forms it, and lends its own handle as mutable as
/// `mutability`.
pub fn stored_handle(
    place: &MirPlace,
    binds_root: bool,
    mutability: Mutability,
) -> Option<StoredHandle> {
    if !place_holds_reference(place, binds_root) {
        return None;
    }
    let mut handle_place = place.clone();
    handle_place.through = place.through.or(Some(place.root));
    let handle = mir_place_handle_ty(&handle_place, binds_root, Some(mutability))?;
    Some(StoredHandle {
        place: handle_place,
        handle,
    })
}

/// Upgrade the calls of `functions`, read from an artifact written before
/// lowering passed by-address operands as references, whose operand
/// places the reader kept in `legacy`.
///
/// Each by-address operand its contract binds is addressed as lowering
/// addresses it ([`address_call_operands`]), then every operand
/// the call's legacy places name that no contract binds (a requirement
/// call over a pack element's receiver) and that is by address whatever
/// its convention: a read back through a `ref.make` of that same place,
/// the address an older lowering already formed, or a load of a
/// memory-only place.
pub fn upgrade_call_operands(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
    legacy: &LegacyOperandTables,
) {
    address_call_operands(functions, declarations, legacy, Operands::All);
    for (index, (name, function)) in functions.iter_mut().enumerate() {
        let parameters = ParameterKinds::of(function, declarations.function(name));
        forward_read_addresses(function, declarations, &parameters, legacy.cursor(index));
    }
}

/// Upgrade the calls of `functions`, read from an artifact written before
/// lowering forwarded the reference a place holds, whose operand places
/// the reader kept in `legacy`.
///
/// A place holding a reference is a `ref` binding's slot, and an older
/// call passed the value read through it as a by-address
/// operand: each such operand its contract binds forwards the stored
/// handle, as lowering forwards it ([`stored_handle`]).
pub fn upgrade_stored_handles(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
    legacy: &LegacyOperandTables,
) {
    address_call_operands(functions, declarations, legacy, Operands::StoredHandles);
}

/// [`addressed_registers`] over one body, its regions included, whose
/// registers `reg_types` types: a function's, or a body a pass spliced
/// into one.
pub fn addressed_registers_in(
    body: &MirBlock,
    reg_types: &HashMap<u32, Ty>,
    declarations: &MirDeclarations,
) -> HashSet<u32> {
    let callees = Callees::of(declarations);
    let mut addressed = HashSet::new();
    for instruction in crate::mir::nested_instructions(body) {
        let operands = crate::mir::call_operands(instruction);
        if operands.is_empty() {
            continue;
        }
        addressed.extend(
            operands
                .iter()
                .map(|operand| operand.reg.0)
                .filter(|reg| reg_types.get(reg).and_then(addressed_receiver).is_some()),
        );
        let Some(bound) = bound_call(instruction, &callees, reg_types) else {
            continue;
        };
        for (register, parameter) in bound.operands {
            let value = parameter.and_then(|parameter| bound.contract.parameter_ty(parameter));
            if let Some(value) = value
                && reg_types
                    .get(&register.0)
                    .and_then(|operand| addressed_operand(operand, value))
                    .is_none()
            {
                addressed.remove(&register.0);
            }
        }
    }
    addressed
}

/// Each operand `instruction`, a call of `function`'s, passes to an owned
/// (`var`) parameter, receiver, or keyword collector of its callee's
/// contract, once per slot it fills.
///
/// Upstream's caller passes such an operand `owned_in_mem` until
/// `LowerArgConventions` lowers it, in a temporary it materializes, as it
/// materializes one for a `ref` operand that is no place; MIR passes the
/// value itself. A `deinit` receiver is the storage it destroys, and a
/// positional collector's operand binds no parameter.
#[must_use]
pub fn owned_operands(
    instruction: &MirInstr,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Vec<Reg> {
    typed_owned_operands(instruction, &function.reg_types, declarations)
}

/// [`owned_operands`] of `instruction`, its registers typed by
/// `reg_types`.
///
/// It serves a reader holding the instruction alone: the dialects' price
/// reads a call op as the MIR instruction it stands for, with its
/// operands' types.
#[must_use]
pub fn typed_owned_operands<S: BuildHasher>(
    instruction: &MirInstr,
    reg_types: &HashMap<u32, Ty, S>,
    declarations: &MirDeclarations,
) -> Vec<Reg> {
    if crate::mir::call_operands(instruction).is_empty() {
        return Vec::new();
    }
    let callees = Callees::unindexed(declarations);
    bound_call(instruction, &callees, reg_types)
        .map_or_else(Vec::new, |bound| bound.owned_registers())
}

/// The positions among the `operands` operands of a direct call of the
/// function `declaration` declares, its spread operand at `spread`, that
/// [`owned_operands`] gives, for a reader whose operands are no registers.
#[must_use]
pub fn owned_operand_positions(
    declaration: &MirFunctionDeclaration,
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
/// [`owned_operands`] gives for a `call.indirect` without a spread.
#[must_use]
pub fn owned_signature_operand_positions(callee: &Ty, operands: usize) -> Vec<usize> {
    let positions = operand_positions(operands);
    function_signature(callee)
        .and_then(|signature| signature_call(signature, &positions))
        .map_or_else(Vec::new, |bound| {
            registers_to_positions(&bound.owned_registers())
        })
}

/// The declarations of the functions a program calls, by lowered name:
/// its own, then an imported package's.
struct Callees<'a> {
    declarations: &'a MirDeclarations,
    /// The program's own declarations by name; `None` when a lookup reads
    /// the declarations directly, for a reader of one instruction.
    local: Option<HashMap<&'a str, &'a MirFunctionDeclaration>>,
}

impl<'a> Callees<'a> {
    fn of(declarations: &'a MirDeclarations) -> Self {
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
    const fn unindexed(declarations: &'a MirDeclarations) -> Self {
        Self {
            declarations,
            local: None,
        }
    }

    fn get(&self, name: &str) -> Option<&'a MirFunctionDeclaration> {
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
    /// ([`MirDeclarations::call_requirement`]).
    fn requirement(
        &self,
        dispatch: &str,
        receiver: Option<&Ty>,
        refined_bound: Option<&[String]>,
    ) -> Option<&'a TraitRequirement> {
        self.declarations
            .call_requirement(dispatch, receiver, refined_bound)
    }
}

/// The contract a resolved call binds its operands by: its callee's
/// declaration, the requirement a call through a trait bound selects, or
/// the function type a call through a function value or a `def(...)`
/// bound reads.
#[derive(Clone, Copy)]
enum Contract<'a> {
    Declared(&'a MirFunctionDeclaration),
    Required(&'a TraitRequirement),
    Signature(&'a FuncTy),
}

impl<'a> Contract<'a> {
    /// The shape a call's operands bind by.
    fn shape(self) -> CallShape<'a> {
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
    fn receiver(self, ty: &Ty, declarations: &MirDeclarations) -> Option<Mutability> {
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
    fn parameter(
        self,
        parameter: usize,
        operand_ty: &Ty,
        declarations: &MirDeclarations,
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
    fn parameter_ty(self, parameter: usize) -> Option<&'a Ty> {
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
    fn by_value_parameter(
        self,
        parameter: usize,
        declarations: &MirDeclarations,
    ) -> Option<&'a Ty> {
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

/// The call shape a callee's operands bind by: its positional layout and
/// the parameters it declares.
struct CallShape<'a> {
    names: &'a [String],
    required: &'a [bool],
    layout: CallLayout,
}

impl<'a> CallShape<'a> {
    fn declared(declaration: &'a MirFunctionDeclaration) -> Self {
        Self {
            names: &declaration.param_names,
            required: &declaration.required,
            layout: declaration.call_layout(),
        }
    }

    fn required(requirement: &'a TraitRequirement) -> Self {
        Self {
            names: &requirement.param_names,
            required: &requirement.required,
            layout: requirement.call_layout(),
        }
    }
}

/// Whether a parameter of `convention` binds its operand as a reference.
const fn is_reference(convention: Option<ArgConvention>) -> bool {
    matches!(convention, Some(ArgConvention::Mut | ArgConvention::Ref))
}

/// How a parameter of `convention` and type `ty` is received by address,
/// `reference` when the callee binds it as a reference.
fn by_address(
    convention: Option<ArgConvention>,
    reference: bool,
    ty: &Ty,
    declarations: &MirDeclarations,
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

/// The regular parameter each of a call's operands binds, the receiver
/// excluded ([`call_operand_parameters`]).
///
/// A call passes its operands in its callee's layout ([`CallLayout`]), as
/// upstream's call passes one per declared parameter in order: each binds
/// the slot at its position, a collector's binding none. A `spread`
/// operand is the positional pack the call passes whole, at the positional
/// collector's slot.
fn operand_parameters(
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

/// A resolved call's operands as its callee's contract binds them.
struct BoundCall<'i> {
    contract: Contract<'i>,
    /// The receiver operand, for a method call or a subscript.
    receiver: Option<Reg>,
    /// Each regular operand, positional then keyword, with the parameter
    /// it binds (`None` for a collector's).
    operands: Vec<(Reg, Option<usize>)>,
}

impl BoundCall<'_> {
    /// Whether the receiver is `instruction`'s operand 0, as a `call` of a
    /// method passes it ([`passes_receiver`]).
    const fn receiver_operand(&self, instruction: &MirInstr) -> bool {
        self.receiver.is_some() && matches!(instruction, MirInstr::Call { .. })
    }

    /// Each operand passed to an owned (`var`) parameter, receiver, or
    /// keyword collector, the receiver first ([`owned_operands`]).
    fn owned_registers(&self) -> Vec<Reg> {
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

/// The operands of a resolved direct `call`, `call.method`, or checked
/// subscript (`index.get`, `index.multi`, `index.multi_set`), with its
/// callee's declaration: a subscript is a call of its accessor on the base,
/// as upstream's subscript emission calls `__getitem__`/`__setitem__` with
/// the same operand conventions. A direct `call` that passes a variadic
/// pack whole (`spread`) binds it at its collector, as upstream's call
/// passes the pack at the collector's slot.
///
/// A method call through a trait bound (`__trait_dispatch.f$…`) binds the
/// requirement the bound declares ([`MirDeclarations::bound_requirement`])
/// over the receiver's type parameter, or the bound the call records it
/// was selected through, and a witness call the requirement its witness
/// names ([`MirDeclarations::witness_requirement`]). A call through a function value binds the
/// value's function type, the contract the call instantiates when it
/// applies compile-time arguments, and a `def(...)` bound's `__call__` the
/// bound's ([`callable_bound_requirement`]). Neither reports its callee:
/// a function value's is passed by value, and a bound's is already its
/// place's address, formed by lowering.
fn bound_call<'i, S: BuildHasher>(
    instruction: &'i MirInstr,
    callees: &Callees<'i>,
    reg_types: &'i HashMap<u32, Ty, S>,
) -> Option<BoundCall<'i>> {
    match instruction {
        MirInstr::Call {
            func, args, spread, ..
        } => declared_call(callees.get(&func.0)?, args, *spread),
        MirInstr::CallIndirect {
            callee,
            args,
            instantiated_contract,
            spread: None,
            ..
        } => signature_call(
            function_signature(
                instantiated_contract
                    .as_ref()
                    .or_else(|| reg_types.get(&callee.0))?,
            )?,
            args,
        ),
        MirInstr::MethodCall {
            recv,
            resolved: Some(callee),
            args,
            spread: None,
            refined_bound,
            ..
        } => {
            let receiver_ty = reg_types.get(&recv.0).map(receiver_value_ty);
            let callable_bound = receiver_ty
                .and_then(|receiver| callable_bound_requirement(receiver, callee))
                .map(Contract::Signature);
            let contract = callees
                .get(callee)
                .map(Contract::Declared)
                .or(callable_bound)
                .or_else(|| {
                    callees
                        .requirement(
                            callee,
                            receiver_ty,
                            refined_bound.as_ref().map(|bound| bound.traits.as_slice()),
                        )
                        .map(Contract::Required)
                })?;
            let parameters = operand_parameters(&contract.shape(), args.len(), None)?;
            // A `def(...)` bound's callee is the address lowering formed.
            let formed = matches!(contract, Contract::Signature(_));
            Some(BoundCall {
                contract,
                receiver: (!formed).then_some(*recv),
                operands: operand_list(args, &parameters),
            })
        }
        MirInstr::CallParam {
            callee,
            recv,
            args,
            spread: None,
            ..
        } => {
            let contract = Contract::Required(callees.declarations.witness_requirement(callee)?);
            let parameters = operand_parameters(&contract.shape(), args.len(), None)?;
            Some(BoundCall {
                contract,
                receiver: *recv,
                operands: operand_list(args, &parameters),
            })
        }
        _ => {
            let subscript = SubscriptOperands::of(instruction)?;
            let declaration = callees.get(subscript.callee)?;
            let operands = subscript_operand_parameters(instruction, declaration)?;
            Some(BoundCall {
                contract: Contract::Declared(declaration),
                receiver: Some(subscript.receiver),
                operands: operands
                    .into_iter()
                    .map(|operand| (operand.register, operand.parameter))
                    .collect(),
            })
        }
    }
}

/// A direct call of the function `declaration` declares, passing `args`,
/// its spread operand at `spread`, bound as [`bound_call`] binds a `call`.
fn declared_call<'i>(
    declaration: &'i MirFunctionDeclaration,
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

/// The positions [`loaded_call_operands`] and
/// [`loaded_indirect_call_operands`] give for the call `bound`, its
/// operands standing for their positions, of types `operand_tys`.
fn loaded_operands(
    bound: &BoundCall<'_>,
    operand_tys: &[Ty],
    declarations: &MirDeclarations,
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
    declarations: &MirDeclarations,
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

/// A call through a value of the function type `signature`, passing
/// `args`, bound as [`bound_call`] binds a `call.indirect`.
fn signature_call<'i>(signature: &'i FuncTy, args: &'i [Reg]) -> Option<BoundCall<'i>> {
    let contract = Contract::Signature(signature);
    let parameters = operand_parameters(&contract.shape(), args.len(), None)?;
    Some(BoundCall {
        contract,
        receiver: None,
        operands: operand_list(args, &parameters),
    })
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

/// The function type a callee of type `ty` is called by, through any
/// reference to it.
fn function_signature(ty: &Ty) -> Option<&FuncTy> {
    match ty.kind() {
        TyKind::Ref(reference) => function_signature(&reference.referent),
        TyKind::Func(function) => Some(function),
        TyKind::GenericFunc(generic) => Some(&generic.func),
        _ => None,
    }
}

/// A checked subscript's operands as a call of its accessor passes them.
struct SubscriptOperands<'i> {
    /// The accessor the checker selected.
    callee: &'i str,
    /// The base.
    receiver: Reg,
    /// The operands in the accessor's layout, a store's value last.
    operands: Vec<Reg>,
}

impl<'i> SubscriptOperands<'i> {
    /// The operands of an `index.get` with a selected accessor, an
    /// `index.multi`, or an `index.multi_set`. An accessor keyed on value
    /// parameters of its own (`__getitem_param__`) takes no runtime index.
    fn of(instruction: &'i MirInstr) -> Option<Self> {
        let index_operands = |args: &[MirSubscriptArg]| {
            args.iter()
                .map(|MirSubscriptArg::Index(reg)| *reg)
                .collect::<Vec<_>>()
        };
        match instruction {
            MirInstr::Index {
                base,
                index,
                call: Some(call),
                ..
            } => Some(Self {
                callee: &call.target,
                receiver: *base,
                operands: (!call.arguments.is_empty())
                    .then_some(*index)
                    .into_iter()
                    .collect(),
            }),
            MirInstr::MultiIndex {
                object,
                args,
                call: Some(call),
                ..
            } => Some(Self {
                callee: &call.target,
                receiver: *object,
                operands: index_operands(args),
            }),
            MirInstr::MultiSet {
                receiver,
                args,
                value,
                call,
                value_slot,
            } => Some(Self {
                callee: &call.target,
                receiver: *receiver,
                operands: crate::mir::store_operands(index_operands(args), *value, *value_slot),
            }),
            _ => None,
        }
    }
}

/// A call's operands with the parameters they bind.
fn operand_list(args: &[Reg], parameters: &[Option<usize>]) -> Vec<(Reg, Option<usize>)> {
    args.iter()
        .copied()
        .zip(parameters.iter().copied())
        .collect()
}

/// The registers of the operands [`bound_call`] lists for `instruction`,
/// in its order, with the receiver's; `receiver` when [`bound_call`] found
/// a `call`'s operand 0 to be its callee's receiver ([`passes_receiver`]).
fn operand_registers_mut(
    instruction: &mut MirInstr,
    receiver: bool,
) -> (Option<&mut Reg>, Vec<&mut Reg>) {
    match instruction {
        MirInstr::Call { args, .. } => {
            let mut operands = args.iter_mut();
            let first = if receiver { operands.next() } else { None };
            (first, operands.collect())
        }
        MirInstr::CallIndirect { args, .. } => (None, args.iter_mut().collect()),
        MirInstr::MethodCall { recv, args, .. } => (Some(recv), args.iter_mut().collect()),
        MirInstr::CallParam { recv, args, .. } => (recv.as_mut(), args.iter_mut().collect()),
        MirInstr::Index {
            base,
            index,
            call: Some(call),
            ..
        } => (
            Some(base),
            if call.arguments.is_empty() {
                Vec::new()
            } else {
                vec![index]
            },
        ),
        MirInstr::MultiIndex { object, args, .. } => (
            Some(object),
            args.iter_mut()
                .map(|MirSubscriptArg::Index(register)| register)
                .collect(),
        ),
        MirInstr::MultiSet {
            receiver,
            args,
            value,
            value_slot,
            ..
        } => (
            Some(receiver),
            crate::mir::store_operands(
                args.iter_mut()
                    .map(|MirSubscriptArg::Index(register)| register)
                    .collect(),
                value,
                *value_slot,
            ),
        ),
        _ => (None, Vec::new()),
    }
}

/// What one operand's definition reads.
enum Definition {
    Load(MirPlace),
    Read(Reg),
    Address(MirPlace),
}

/// One rewrite of an operand's definition.
struct Rewrite {
    place: MirPlace,
    /// The type of the reference the rewritten definition makes.
    handle: Ty,
    /// The `ref.make` a rewritten `ref.read` read, which goes with it.
    retired: Option<Reg>,
}

/// Which by-address operands [`address_call_operands`] addresses.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operands {
    All,
    /// Only those whose place holds a reference, which forward it.
    StoredHandles,
}

/// The place an operand addressing `place` makes its reference of, as
/// mutable as `mutability`, and that reference's type: the stored handle a
/// place holding one forwards ([`stored_handle`]), else the place's own
/// storage.
fn operand_handle(
    place: MirPlace,
    mutability: Mutability,
    parameters: &ParameterKinds,
) -> (MirPlace, Ty) {
    let binds_root = parameters.ref_bindings.contains(&place.root);
    if let Some(StoredHandle { place, handle }) =
        stored_handle(&place, binds_root, mutability.clone())
    {
        return (place, handle);
    }
    let handle =
        mir_place_handle_ty(&place, binds_root, Some(mutability)).unwrap_or_else(Ty::error);
    (place, handle)
}

/// Pass each by-address call operand in `functions` as a `ref.make` of its
/// retained place, rather than a whole load of it.
///
/// The calls are every direct call, call through a function value,
/// resolved method call, checked subscript, and type parameter's copy
/// construction of an artifact [`upgrade_call_operands`] loads, and each
/// operand's place is the one `legacy` keeps for it.
///
/// The operand's definition is rewritten when its one reader is the call
/// and it reads the storage the call's legacy places name: a `place.load`
/// of it, or a `ref.read` of a `ref.make` of it, which goes too when
/// nothing else reads it. Any other by-address operand, one whose read
/// another use shares or that is no whole read of the place, is passed as
/// a fresh `ref.make` of the place just before its call. A place holding a
/// reference passes the reference it holds ([`operand_handle`]).
/// `operands` picks which operands are addressed.
fn address_call_operands(
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
    legacy: &LegacyOperandTables,
    operands: Operands,
) {
    let callees = Callees::of(declarations);
    for (index, (name, function)) in functions.iter_mut().enumerate() {
        let parameters = ParameterKinds::of(function, declarations.function(name));
        let context = RemainingContext {
            declarations,
            callees: &callees,
            parameters: &parameters,
            operands,
        };
        address_function_operands(function, &context, legacy.cursor(index));
        address_remaining_operands(function, &context, legacy.cursor(index));
    }
}

fn address_function_operands(
    function: &mut MirFunction,
    context: &RemainingContext<'_, '_>,
    mut cursor: LegacyCursor<'_>,
) {
    let mut definitions = HashMap::new();
    let mut operands = Vec::new();
    collect(
        &function.body,
        &Collector {
            callees: context.callees,
            declarations: context.declarations,
            ref_bindings: &context.parameters.ref_bindings,
            reg_types: &function.reg_types,
            operands: context.operands,
        },
        &mut cursor,
        &mut definitions,
        &mut operands,
    );
    if operands.is_empty() {
        return;
    }
    let mut reads = vec![0; function.n_regs as usize];
    count_register_reads(&mut function.body, &mut reads);
    let read_once = |register: Reg| reads.get(register.0 as usize) == Some(&1);
    let mut rewrites: HashMap<u32, Rewrite> = HashMap::new();
    for (operand, place, mutability) in operands {
        if !read_once(operand) || rewrites.contains_key(&operand.0) {
            continue;
        }
        let mutability = context.parameters.place_mutability(&place, mutability);
        let (addressed, retired) = match definitions.get(&operand.0) {
            Some(Definition::Load(loaded))
                if same_storage(loaded, &place) && loaded.through == place.through =>
            {
                (place, None)
            }
            Some(Definition::Read(reference)) => match definitions.get(&reference.0) {
                Some(Definition::Address(addressed)) if same_storage(addressed, &place) => (
                    addressed.clone(),
                    read_once(*reference).then_some(*reference),
                ),
                _ => continue,
            },
            _ => continue,
        };
        let (place, handle) = operand_handle(addressed, mutability, context.parameters);
        rewrites.insert(
            operand.0,
            Rewrite {
                place,
                handle,
                retired,
            },
        );
    }
    if rewrites.is_empty() {
        return;
    }
    for (register, rewrite) in &rewrites {
        function.reg_types.insert(*register, rewrite.handle.clone());
    }
    let retired: Vec<u32> = rewrites
        .values()
        .filter_map(|rewrite| rewrite.retired.map(|register| register.0))
        .collect();
    rewrite_blocks(&mut function.body, &rewrites, &retired);
}

/// Which of a function's slots are its parameters, and how each binds.
struct ParameterKinds {
    count: usize,
    owned: Vec<bool>,
    reference: Vec<bool>,
    /// The function's `ref` bindings ([`MirFunction::ref_bindings`]).
    ref_bindings: BTreeSet<VarId>,
    /// The mutability each `ref` parameter's handle has, the receiver
    /// counted ([`MirFunctionDeclaration::handle_mutability`]).
    handle_binders: Vec<Option<Mutability>>,
}

impl ParameterKinds {
    /// The parameters of `function`, whose `declaration` spells each
    /// one's convention.
    fn of(function: &MirFunction, declaration: Option<&MirFunctionDeclaration>) -> Self {
        let signature = Signature::of(declaration);
        let handle_binders = (0..function.n_params)
            .map(|slot| {
                signature
                    .is_ref(slot)
                    .then(|| declaration?.handle_mutability(slot))
                    .flatten()
            })
            .collect();
        Self {
            count: function.n_params,
            owned: (0..function.n_params)
                .map(|slot| signature.is_owned(slot))
                .collect(),
            reference: (0..function.n_params)
                .map(|slot| signature.is_ref(slot))
                .collect(),
            ref_bindings: function.ref_bindings.clone(),
            handle_binders,
        }
    }

    /// The mutability of a reference to `place` a callee wants with
    /// `wanted`: a `ref` parameter's reference is as mutable as the place
    /// it addresses, as upstream's `ref` binds its operand's own
    /// mutability, so a `read` parameter's storage, or a place reached
    /// through an immutable reference, lends an immutable one, and a place
    /// rooted at this function's own `ref` parameter lends its binder's
    /// mutability, which a call binds.
    fn place_mutability(&self, place: &MirPlace, wanted: Mutability) -> Mutability {
        let root = place.root as usize;
        let read_parameter = root < self.count
            && !self.owned.get(root).copied().unwrap_or(true)
            && !self.reference.get(root).copied().unwrap_or(true);
        let immutable_reference = self.ref_bindings.contains(&place.root)
            && matches!(
                place.root_ty.as_ref().map(Ty::kind),
                Some(TyKind::Ref(reference)) if reference.mutability == Mutability::Immutable
            );
        if read_parameter || immutable_reference || wanted == Mutability::Immutable {
            return Mutability::Immutable;
        }
        self.handle_binders
            .get(root)
            .cloned()
            .flatten()
            .unwrap_or(wanted)
    }
}

/// What [`collect`] reads a function's calls by.
struct Collector<'c, 'a> {
    callees: &'c Callees<'a>,
    declarations: &'c MirDeclarations,
    ref_bindings: &'c BTreeSet<VarId>,
    reg_types: &'c HashMap<u32, Ty>,
    operands: Operands,
}

fn collect(
    block: &MirBlock,
    collector: &Collector<'_, '_>,
    cursor: &mut LegacyCursor<'_>,
    definitions: &mut HashMap<u32, Definition>,
    operands: &mut Vec<(Reg, MirPlace, Mutability)>,
) {
    for instruction in &block.instrs {
        let places = cursor.visit(instruction);
        match &**instruction {
            MirInstr::LoadPlace { dest, place } => {
                definitions.insert(dest.0, Definition::Load(place.clone()));
            }
            MirInstr::ReadRef { dest, reference } => {
                definitions.insert(dest.0, Definition::Read(*reference));
            }
            MirInstr::MakeRef { dest, place } => {
                definitions.insert(dest.0, Definition::Address(place.clone()));
            }
            _ => {
                if let Some(places) = places
                    && let Some(bound) =
                        bound_call(instruction, collector.callees, collector.reg_types)
                {
                    operands.extend(
                        by_address_operands(
                            &bound,
                            places,
                            instruction,
                            collector.declarations,
                            collector.ref_bindings,
                            collector.operands,
                        )
                        .into_iter()
                        .map(|operand| (operand.register, operand.place, operand.mutability)),
                    );
                }
            }
        }
        for region in instruction_regions(instruction) {
            collect(region, collector, cursor, definitions, operands);
        }
    }
}

/// The receiver and each operand of `instruction`, bound as `bound`, that
/// its callee receives by address, with the place `places` keeps for it:
/// its position among the operands [`operand_registers_mut`] lists, `None`
/// for the receiver. A place holding a reference is judged by its
/// referent, which the operand passes ([`place_value_ty`]); `operands` may
/// keep only such places.
fn by_address_operands(
    bound: &BoundCall<'_>,
    places: &LegacyCallPlaces,
    instruction: &MirInstr,
    declarations: &MirDeclarations,
    ref_bindings: &BTreeSet<VarId>,
    operands: Operands,
) -> Vec<LegacyAddressed> {
    let mut addressed = Vec::new();
    let value_ty = |place: &MirPlace| -> Option<Ty> {
        let binds_root = ref_bindings.contains(&place.root);
        (operands == Operands::All || place_holds_reference(place, binds_root))
            .then(|| place_value_ty(place, binds_root).cloned())
            .flatten()
    };
    if let Some(register) = bound.receiver
        && let Some(place) = &places.receiver
        && let Some(ty) = value_ty(place)
        && let Some(mutability) = bound.contract.receiver(&ty, declarations)
    {
        addressed.push(LegacyAddressed {
            position: None,
            register,
            place: place.clone(),
            mutability,
            value: ty,
        });
    }
    let operand_places = places.operands(instruction);
    for (position, ((register, parameter), place)) in
        bound.operands.iter().zip(operand_places).enumerate()
    {
        let (Some(place), Some(parameter)) = (place, parameter) else {
            continue;
        };
        let Some(ty) = value_ty(place) else {
            continue;
        };
        if let Some(mutability) = bound.contract.parameter(*parameter, &ty, declarations) {
            addressed.push(LegacyAddressed {
                position: Some(position),
                register: *register,
                place: place.clone(),
                mutability,
                value: ty,
            });
        }
    }
    addressed
}

/// An operand [`by_address_operands`] finds its callee receives by
/// address.
struct LegacyAddressed {
    /// Its position among the operands [`operand_registers_mut`] lists,
    /// `None` for the receiver.
    position: Option<usize>,
    register: Reg,
    /// The place the artifact keeps for it.
    place: MirPlace,
    mutability: Mutability,
    /// The value it passes ([`place_value_ty`]).
    value: Ty,
}

fn rewrite_blocks(block: &mut MirBlock, rewrites: &HashMap<u32, Rewrite>, retired: &[u32]) {
    block.instrs.retain(|instruction| {
        !matches!(&**instruction, MirInstr::MakeRef { dest, .. } if retired.contains(&dest.0))
    });
    for instruction in &mut block.instrs {
        let dest = match &mut **instruction {
            MirInstr::LoadPlace { dest, .. } | MirInstr::ReadRef { dest, .. } => Some(*dest),
            _ => None,
        };
        if let Some(dest) = dest
            && let Some(rewrite) = rewrites.get(&dest.0)
        {
            **instruction = MirInstr::MakeRef {
                dest,
                place: rewrite.place.clone(),
            };
        }
        for region in instruction_regions_mut(instruction) {
            rewrite_blocks(region, rewrites, retired);
        }
    }
}

/// Pass each by-address operand still read as a value as a fresh
/// `ref.make` of its place, emitted just before its call.
fn address_remaining_operands(
    function: &mut MirFunction,
    context: &RemainingContext<'_, '_>,
    mut cursor: LegacyCursor<'_>,
) {
    let mut next = function.n_regs;
    let mut types = Vec::new();
    address_remaining_in(
        &mut function.body,
        &function.reg_types,
        context,
        &mut cursor,
        &mut next,
        &mut types,
    );
    function.n_regs = next;
    for (register, ty, from) in types {
        function.reg_types.insert(register, ty);
        if let Some(span) = function.spans.0.get(&from).cloned() {
            function.spans.0.insert(register, span);
        }
    }
}

/// What [`address_call_operands`] reads a function's calls by.
struct RemainingContext<'c, 'a> {
    declarations: &'c MirDeclarations,
    callees: &'c Callees<'a>,
    parameters: &'c ParameterKinds,
    operands: Operands,
}

fn address_remaining_in(
    block: &mut MirBlock,
    reg_types: &HashMap<u32, Ty>,
    context: &RemainingContext<'_, '_>,
    cursor: &mut LegacyCursor<'_>,
    next: &mut u32,
    types: &mut Vec<(u32, Ty, u32)>,
) {
    let mut index = 0;
    while index < block.instrs.len() {
        for region in instruction_regions_mut(&mut block.instrs[index]) {
            address_remaining_in(region, reg_types, context, cursor, next, types);
        }
        let places = cursor.visit(&block.instrs[index]);
        let is_value = |operand: &LegacyAddressed| {
            reg_types
                .get(&operand.register.0)
                .is_none_or(|ty| addressed_operand(ty, &operand.value).is_none())
        };
        let instruction = &block.instrs[index];
        let bound = bound_call(instruction, context.callees, reg_types);
        let receiver_operand = bound
            .as_ref()
            .is_some_and(|bound| bound.receiver_operand(instruction));
        let remaining: Vec<LegacyAddressed> = places
            .zip(bound)
            .map_or_default(|(places, bound)| {
                by_address_operands(
                    &bound,
                    places,
                    instruction,
                    context.declarations,
                    &context.parameters.ref_bindings,
                    context.operands,
                )
            })
            .into_iter()
            .filter(is_value)
            .collect();
        let mut addresses = Vec::new();
        if !remaining.is_empty() {
            let (receiver, mut operands) =
                operand_registers_mut(&mut block.instrs[index], receiver_operand);
            let mut receiver = receiver;
            for LegacyAddressed {
                position,
                register,
                place,
                mutability: wanted,
                ..
            } in remaining
            {
                let slot = match position {
                    None => receiver.as_deref_mut(),
                    Some(position) => operands.get_mut(position).map(|slot| &mut **slot),
                };
                let Some(slot) = slot.filter(|slot| **slot == register) else {
                    continue;
                };
                let mutability = context.parameters.place_mutability(&place, wanted);
                let (place, handle) = operand_handle(place, mutability, context.parameters);
                let address = Reg(*next);
                *next += 1;
                types.push((address.0, handle, register.0));
                addresses.push(MirInstr::MakeRef {
                    dest: address,
                    place,
                });
                *slot = address;
            }
        }
        let inserted = addresses.len();
        block.splice_for(index..index, index, addresses);
        index += inserted + 1;
    }
}

/// Pass each call operand the call is its one reader of, and that is
/// defined as a `ref.read` of a `ref.make` of the place the call retains
/// for it, as that reference, the read going; and each one that is a
/// `place.load` of a memory-only retained place as a `ref.make` of it.
fn forward_read_addresses(
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    parameters: &ParameterKinds,
    mut cursor: LegacyCursor<'_>,
) {
    let mut definitions = HashMap::new();
    collect_definitions(&function.body, &mut definitions);
    let mut reads = vec![0; function.n_regs as usize];
    count_register_reads(&mut function.body, &mut reads);
    let mut forwards: HashMap<u32, Reg> = HashMap::new();
    let mut rewrites: HashMap<u32, Rewrite> = HashMap::new();
    let mut pairs = Vec::new();
    retained_operands(&function.body, &mut cursor, &mut pairs);
    for (operand, place) in pairs {
        let binds_root = parameters.ref_bindings.contains(&place.root);
        let addressed = function
            .reg_types
            .get(&operand.0)
            .zip(place_value_ty(&place, binds_root))
            .is_some_and(|(ty, value)| addressed_operand(ty, value).is_some());
        if reads.get(operand.0 as usize) != Some(&1)
            || addressed
            || place_holds_reference(&place, binds_root)
        {
            continue;
        }
        match definitions.get(&operand.0) {
            Some(Definition::Read(reference)) => {
                if let Some(Definition::Address(addressed)) = definitions.get(&reference.0)
                    && same_storage(addressed, &place)
                {
                    forwards.insert(operand.0, *reference);
                }
            }
            Some(Definition::Load(loaded))
                if same_storage(loaded, &place)
                    && loaded.through == place.through
                    && place
                        .ty
                        .as_ref()
                        .is_some_and(|ty| !declarations.register_passable(ty)) =>
            {
                let mutability = parameters.place_mutability(&place, Mutability::Mutable);
                let (place, handle) = operand_handle(place, mutability, parameters);
                rewrites.insert(
                    operand.0,
                    Rewrite {
                        place,
                        handle,
                        retired: None,
                    },
                );
            }
            _ => {}
        }
    }
    if !forwards.is_empty() {
        forward_operands(&mut function.body, &forwards);
    }
    if !rewrites.is_empty() {
        for (register, rewrite) in &rewrites {
            function.reg_types.insert(*register, rewrite.handle.clone());
        }
        rewrite_blocks(&mut function.body, &rewrites, &[]);
    }
}

fn collect_definitions(block: &MirBlock, definitions: &mut HashMap<u32, Definition>) {
    for instruction in &block.instrs {
        match &**instruction {
            MirInstr::LoadPlace { dest, place } => {
                definitions.insert(dest.0, Definition::Load(place.clone()));
            }
            MirInstr::ReadRef { dest, reference } => {
                definitions.insert(dest.0, Definition::Read(*reference));
            }
            MirInstr::MakeRef { dest, place } => {
                definitions.insert(dest.0, Definition::Address(place.clone()));
            }
            _ => {}
        }
        for region in instruction_regions(instruction) {
            collect_definitions(region, definitions);
        }
    }
}

/// Each argument of a `call` or `call.method` with the place the reader
/// kept for it; a method call's receiver place may be the one an owned
/// receiver consumes, so receivers are left to their contracts.
fn retained_operands(
    block: &MirBlock,
    cursor: &mut LegacyCursor<'_>,
    pairs: &mut Vec<(Reg, MirPlace)>,
) {
    for instruction in &block.instrs {
        for region in instruction_regions(instruction) {
            retained_operands(region, cursor, pairs);
        }
        let places = cursor.visit(instruction);
        let (
            Some(places),
            MirInstr::Call { args, spread, .. }
            | MirInstr::MethodCall { args, spread, .. }
            | MirInstr::CallParam { args, spread, .. },
        ) = (places, &instruction.instr)
        else {
            continue;
        };
        // A spread passes its collector whole, which the elaborator expands.
        let operands = args
            .iter()
            .zip(places.operands(instruction))
            .enumerate()
            .filter(|(position, _)| *spread != Some(*position));
        for (_, (register, place)) in operands {
            pairs.extend(place.map(|place| (*register, place.clone())));
        }
    }
}

/// Replace each operand `forwards` names by its reference, and remove the
/// `ref.read` that defined it.
fn forward_operands(block: &mut MirBlock, forwards: &HashMap<u32, Reg>) {
    block.instrs.retain(|instruction| {
        !matches!(&**instruction, MirInstr::ReadRef { dest, .. } if forwards.contains_key(&dest.0))
    });
    for instruction in &mut block.instrs {
        let operands: Vec<&mut Reg> = match &mut **instruction {
            MirInstr::Call { args, .. }
            | MirInstr::MethodCall { args, .. }
            | MirInstr::CallParam { args, .. } => args.iter_mut().collect(),
            _ => Vec::new(),
        };
        for operand in operands {
            if let Some(reference) = forwards.get(&operand.0) {
                *operand = *reference;
            }
        }
        for region in instruction_regions_mut(instruction) {
            forward_operands(region, forwards);
        }
    }
}

struct LoadContext<'a, 'b> {
    /// Whether the body is lowered, where a read or take is a `pop.load`.
    lowered: bool,
    declarations: &'a MirDeclarations,
    callees: &'a Callees<'b>,
    next: &'a mut u32,
    types: &'a mut Vec<(u32, Ty, u32)>,
    /// The place each `ref.make` of the body addresses, by its register.
    made: &'a HashMap<u32, MirPlace>,
    /// Each register's read count over the body.
    reads: &'a [u32],
    /// The `ref.make` registers whose one reader took their place instead.
    retired: &'a mut Vec<u32>,
}

fn load_in_blocks(
    block: &mut MirBlock,
    reg_types: &HashMap<u32, Ty>,
    context: &mut LoadContext<'_, '_>,
) -> bool {
    let mut changed = false;
    let mut index = 0;
    while index < block.instrs.len() {
        for region in instruction_regions_mut(&mut block.instrs[index]) {
            changed |= load_in_blocks(region, reg_types, context);
        }
        let mut loads = Vec::new();
        let by_value =
            bound_call(&block.instrs[index], context.callees, reg_types).and_then(|bound| {
                if matches!(bound.contract, Contract::Required(_)) {
                    return None;
                }
                let receiver = bound.receiver.is_some_and(|register| {
                    let Contract::Declared(declaration) = bound.contract else {
                        return false;
                    };
                    reg_types
                        .get(&register.0)
                        .is_some_and(|ty| by_value_receiver(declaration, ty, context.declarations))
                });
                let operands: Vec<Option<Ty>> = bound
                    .operands
                    .iter()
                    .map(|(_, parameter)| {
                        parameter.and_then(|parameter| {
                            bound
                                .contract
                                .by_value_parameter(parameter, context.declarations)
                                .cloned()
                        })
                    })
                    .collect();
                Some((
                    receiver,
                    bound.receiver_operand(&block.instrs[index]),
                    operands,
                ))
            });
        take_register_passable_receiver(&mut block.instrs[index], reg_types, context, &mut loads);
        if let Some((receiver, receiver_operand, operands)) = by_value {
            let instruction = &mut block.instrs[index];
            let (receiver_register, registers) =
                operand_registers_mut(instruction, receiver_operand);
            if receiver
                && let Some(register) = receiver_register
                && let Some(reference) = reg_types.get(&register.0).and_then(addressed_receiver)
            {
                read_operand(register, reference, context, &mut loads);
            }
            for (register, parameter_ty) in registers.into_iter().zip(operands) {
                if let Some(reference) = parameter_ty.and_then(|parameter_ty| {
                    addressed_operand(reg_types.get(&register.0)?, &parameter_ty)
                }) {
                    read_operand(register, reference, context, &mut loads);
                }
            }
        }
        let inserted = loads.len();
        changed |= inserted > 0;
        block.splice_for(index..index, index, loads);
        index += inserted + 1;
    }
    changed
}

/// [`store_owned_in_memory_operands`]' walk: the declarations it reads and
/// the registers it mints, with each one's type and the register whose
/// location it takes.
struct StoreContext<'a, 'b> {
    declarations: &'a MirDeclarations,
    callees: &'a Callees<'b>,
    next: &'a mut u32,
    types: &'a mut Vec<(u32, Ty, u32)>,
}

fn store_in_blocks(
    block: &mut MirBlock,
    reg_types: &HashMap<u32, Ty>,
    context: &mut StoreContext<'_, '_>,
) -> bool {
    let mut changed = false;
    let mut index = 0;
    while index < block.instrs.len() {
        for region in instruction_regions_mut(&mut block.instrs[index]) {
            changed |= store_in_blocks(region, reg_types, context);
        }
        let owned = bound_call(&block.instrs[index], context.callees, reg_types)
            .filter(|bound| !matches!(bound.contract, Contract::Required(_)))
            .map(|bound| {
                (
                    bound.receiver.is_some() && bound.contract.owned_receiver(),
                    bound.receiver_operand(&block.instrs[index]),
                    bound.owned_operands(),
                )
            });
        let mut stores = Vec::new();
        let mut temporaries = Vec::new();
        if let Some((receiver, receiver_operand, operands)) = owned {
            let (receiver_register, registers) =
                operand_registers_mut(&mut block.instrs[index], receiver_operand);
            let owned_registers = receiver_register.filter(|_| receiver).into_iter().chain(
                registers
                    .into_iter()
                    .zip(operands)
                    .filter_map(|(register, owned)| owned.then_some(register)),
            );
            for register in owned_registers {
                temporaries.extend(store_owned_operand(
                    register,
                    reg_types,
                    context,
                    &mut stores,
                ));
            }
        }
        let inserted = stores.len();
        changed |= inserted > 0;
        block.splice_for(index..index, index, stores);
        index += inserted + 1;
        // The call consumes each temporary, whose value dies there, as the
        // call's location says.
        if !temporaries.is_empty() {
            let end = MirInstr::StackAllocLifetimeEnd {
                values: temporaries,
            };
            block.splice_for(index..index, index - 1, [end]);
            index += 1;
        }
    }
    changed
}

/// Store the owned operand `register` into a temporary of its own when
/// [`owned_in_memory`] keeps its type in memory, the spill going to
/// `stores` and the operand becoming a mutable reference to it. Returns
/// the temporary's allocation, whose lifetime the call ends.
fn store_owned_operand(
    register: &mut Reg,
    reg_types: &HashMap<u32, Ty>,
    context: &mut StoreContext<'_, '_>,
    stores: &mut Vec<MirInstr>,
) -> Option<Reg> {
    let ty = reg_types.get(&register.0)?;
    if ty.kind().address_parts().is_some() || !owned_in_memory(ty, context.declarations) {
        return None;
    }
    let from = register.0;
    let mut fresh = |ty: Ty| {
        let minted = Reg(*context.next);
        *context.next += 1;
        context.types.push((minted.0, ty, from));
        minted
    };
    let reference = fresh(
        TyKind::Ref(RefTy {
            referent: ty.clone(),
            origin: mojito_types::origin::Origin::Untracked { mutable: true },
            mutability: Mutability::Mutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        })
        .into(),
    );
    let (allocation, spill) = crate::mir::spill_to_allocation(*register, ty, reference, &mut fresh);
    stores.extend(spill);
    *register = reference;
    Some(allocation)
}

/// Take a `deinit` receiver an instance makes register-passable out of
/// the storage its `ref.make` addresses, the take going to `loads` and the
/// receiver becoming the owned value, as upstream's `LowerArgConventions`
/// passes a `DeinitMem` operand of a register-passable type by value.
///
/// The pass runs before `automatic-inline`, so a receiver is still the
/// local `ref.make` lowering formed; any other reference is left as is.
fn take_register_passable_receiver(
    instruction: &mut MirInstr,
    reg_types: &HashMap<u32, Ty>,
    context: &mut LoadContext<'_, '_>,
    loads: &mut Vec<MirInstr>,
) {
    let Some(bound) = bound_call(instruction, context.callees, reg_types) else {
        return;
    };
    let declared = matches!(
        bound.contract,
        Contract::Declared(declaration)
            if declaration.receiver_convention == Some(ArgConvention::Deinit)
    );
    let receiver_operand = bound.receiver_operand(instruction);
    if !declared || bound.receiver.is_none() {
        return;
    }
    let (Some(recv), _) = operand_registers_mut(instruction, receiver_operand) else {
        return;
    };
    let Some(reference) = reg_types.get(&recv.0).and_then(addressed_receiver) else {
        return;
    };
    let take = |taken: Reg| {
        if context.lowered {
            return Some(MirInstr::PopLoad {
                dest: taken,
                pointer: *recv,
            });
        }
        context
            .made
            .get(&recv.0)
            .map(|place| MirInstr::take_place(taken, place.clone()))
    };
    let taken = Reg(*context.next);
    let Some(take) = take(taken) else {
        return;
    };
    if !context.declarations.register_passable(&reference.referent) {
        return;
    }
    *context.next += 1;
    context
        .types
        .push((taken.0, reference.referent.clone(), recv.0));
    loads.push(take);
    if !context.lowered && context.reads.get(recv.0 as usize) == Some(&1) {
        context.retired.push(recv.0);
    }
    *recv = taken;
}

/// The type of a callee's regular parameter `parameter` when it receives
/// it by value where its operand may be a reference: an owned one, or a
/// `read` one an instance's substitution made register-passable.
fn by_value_parameter<'d>(
    declaration: &'d MirFunctionDeclaration,
    declarations: &MirDeclarations,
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
    declaration: &MirFunctionDeclaration,
    operand_ty: &Ty,
    declarations: &MirDeclarations,
) -> bool {
    addressed_receiver(operand_ty).is_some_and(|reference| {
        matches!(
            declaration.receiver_convention,
            None | Some(ArgConvention::Imm)
        ) && by_address_receiver(declaration, &reference.referent, declarations).is_none()
    })
}

/// Read an operand through the `reference` it passes, the `ref.read` going
/// to `loads` and the operand becoming the value it reads.
fn read_operand(
    register: &mut Reg,
    reference: &RefTy,
    context: &mut LoadContext<'_, '_>,
    loads: &mut Vec<MirInstr>,
) {
    let loaded = Reg(*context.next);
    *context.next += 1;
    context
        .types
        .push((loaded.0, reference.referent.clone(), register.0));
    loads.push(if context.lowered {
        MirInstr::PopLoad {
            dest: loaded,
            pointer: *register,
        }
    } else {
        MirInstr::ReadRef {
            dest: loaded,
            reference: *register,
        }
    });
    *register = loaded;
}

/// Record the place each `ref.make` of `block`, its regions included,
/// addresses.
fn collect_made_places(block: &MirBlock, made: &mut HashMap<u32, MirPlace>) {
    for instruction in &block.instrs {
        if let MirInstr::MakeRef { dest, place } = &**instruction {
            made.insert(dest.0, place.clone());
        }
        for region in instruction_regions(instruction) {
            collect_made_places(region, made);
        }
    }
}

/// Remove the `ref.make` of each register in `retired` from `block`, its
/// regions included.
fn retire_made_references(block: &mut MirBlock, retired: &[u32]) {
    block.instrs.retain(
        |instruction| !matches!(&**instruction, MirInstr::MakeRef { dest, .. } if retired.contains(&dest.0)),
    );
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            retire_made_references(region, retired);
        }
    }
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

/// The type of each of `function`'s parameter slots, as `signature`
/// gives it ([`Signature::param_ty`]).
fn body_slot_tys(function: &MirFunction, signature: Signature) -> Vec<Option<Ty>> {
    (0..function.n_params)
        .map(|slot| signature.param_ty(slot, function))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_types::origin::{Origin, RefTy};
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::{AddressSpaceSlot, TyArg};

    fn list_of_span(origin: Origin) -> Ty {
        let span: Ty =
            TyKind::Struct(SymbolRef::new("StringSpan"), vec![TyArg::origin(origin)]).into();
        TyKind::Struct(SymbolRef::new("List"), vec![TyArg::Ty(span)]).into()
    }

    fn reference(referent: Ty) -> Ty {
        TyKind::Ref(RefTy {
            referent,
            origin: Origin::Static,
            mutability: Mutability::Immutable,
            address_space: AddressSpaceSlot::GENERIC,
        })
        .into()
    }

    fn field_place(ty: Ty) -> MirPlace {
        MirPlace {
            root: 0,
            root_ty: None,
            proj: vec![Proj::Field("src".into())],
            projection_tys: vec![ty.clone()],
            ty: Some(ty),
            through: None,
        }
    }

    #[test]
    fn address_parameters_follow_each_parameter_convention() {
        let memory_only = list_of_span(Origin::Static);
        let function = MirFunction {
            n_params: 5,
            ..MirFunction::default()
        };
        let mut declaration = MirFunctionDeclaration::positional(
            "f",
            [
                Ty::int(),
                memory_only.clone(),
                Ty::int(),
                memory_only,
                reference(Ty::int()),
            ]
            .into_iter()
            .enumerate()
            .map(|(index, ty)| (format!("p{index}"), ty)),
            Ty::none(),
        );
        declaration.param_conventions[0] = Some(ArgConvention::Mut);
        declaration.param_conventions[3] = Some(ArgConvention::Var);
        assert_eq!(
            address_parameters(
                &function,
                Signature::of(Some(&declaration)),
                &MirDeclarations::default()
            ),
            [true, true, false, true, false]
        );
    }

    fn holder() -> Ty {
        TyKind::Struct(SymbolRef::new("Holder"), Vec::new()).into()
    }

    #[test]
    fn a_lit_ref_field_holds_a_reference_value() {
        let mut place = field_place(reference(list_of_span(Origin::Static)));
        place.root_ty = Some(holder());
        assert!(!crate::mir::place_holds_reference(&place, false));
        assert!(!crate::mir::place_holds_reference(&place, true));
        assert!(stored_handle(&place, true, Mutability::Mutable).is_none());
    }

    /// `holder.src.len` with `src` of type `src`: a step through it.
    fn through_src(src: Ty) -> MirPlace {
        let int = Ty::int();
        MirPlace {
            root: 0,
            root_ty: Some(holder()),
            proj: vec![Proj::Field("src".into()), Proj::Field("len".into())],
            projection_tys: vec![src, int.clone()],
            ty: Some(int),
            through: None,
        }
    }

    fn pointer(element: Ty) -> Ty {
        Ty::pointer(
            element,
            Origin::Static,
            &Mutability::Immutable,
            AddressSpaceSlot::GENERIC,
        )
    }

    #[test]
    fn a_place_crosses_only_a_non_final_pointer_step() {
        let span = list_of_span(Origin::Static);
        assert!(crate::mir::place_crosses_pointer(&through_src(pointer(
            span.clone()
        ))));
        assert!(!crate::mir::place_crosses_pointer(&through_src(reference(
            span.clone()
        ))));
        let mut last = field_place(pointer(span));
        last.root_ty = Some(holder());
        assert!(!crate::mir::place_crosses_pointer(&last));
    }

    #[test]
    fn stored_handle_forwards_only_a_ref_binding_slot() {
        let stored = reference(list_of_span(Origin::Static));
        let place = MirPlace::root(0, Some(stored));
        let lent = stored_handle(&place, true, Mutability::Mutable);
        assert!(
            matches!(
                &lent,
                Some(StoredHandle { place: handle_place, .. })
                    if handle_place.through == Some(0)
            ),
            "a `ref` binding's slot lends its own handle: {lent:?}"
        );
        assert!(stored_handle(&place, false, Mutability::Mutable).is_none());
    }

    #[test]
    fn a_non_binding_reference_root_is_ordinary_storage() {
        let stored = reference(list_of_span(Origin::Static));
        let place = MirPlace::root(0, Some(stored.clone()));
        assert_eq!(
            mir_place_handle_ty(&place, true, Some(Mutability::Mutable)),
            Some(stored.clone())
        );
        let handle = mir_place_handle_ty(&place, false, Some(Mutability::Mutable))
            .expect("a typed slot has a handle");
        assert!(matches!(handle.kind(), TyKind::Ref(outer) if outer.referent == stored));
    }
}
