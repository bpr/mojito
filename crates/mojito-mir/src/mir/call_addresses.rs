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
//! elaborated ([`loaded_call_operands`], which the dialects'
//! `lower-arg-conventions` reads). That half also takes a
//! `deinit` receiver an instance makes register-passable (`Optional[T]` at
//! `T = Int`) out of the storage its `ref.make` addresses, as upstream's
//! pass passes a `DeinitMem` operand as an owned value there.
//! An artifact written before lowering passed by-address operands as
//! references has its calls addressed by that contract as it loads
//! ([`upgrade_call_operands`]).

use crate::mir::BodySignature;
use crate::mir::callable_bound_requirement;
use crate::mir::legacy_places::{LegacyCallPlaces, LegacyCursor, LegacyOperandTables};
use crate::mir::{
    MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr, MirPlace,
    MirSubscriptArg, Proj, Reg, Signature, count_register_reads, instruction_regions,
    instruction_regions_mut, mir_place_handle_ty, place_holds_reference, place_value_ty,
};
use crate::mir::{addressed_receiver, receiver_value_ty};
use mojito_hir::hir::VarId;
use mojito_ir::call_bindings::{
    BoundCall, BoundOperand, CallShape, Callees, Contract, ParameterBinding, addressed_operand,
    declared_call, function_signature, operand_list, operand_parameters, parameter_bindings_of,
    signature_call,
};
use mojito_types::origin::Mutability;
use mojito_types::types::{Ty, TyKind};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::BuildHasher;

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

/// How a call binds each parameter of `function`, named `name`.
///
/// See [`ParameterBinding`]: the `byref_result` slot is the call's result
/// slot, a parameter [`mojito_ir::call_bindings::address_parameters_of`] or its reference mask names is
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

/// Every register a call in `body`, its regions included, passes as a
/// reference to the value its receiver or parameter takes, as upstream's
/// `LowerArgConventions` reads a `ref<P>` argument at a `P` slot; `body`'s
/// registers `reg_types` types: a function's, or a body a pass spliced into
/// one.
///
/// A regular operand bound to a typed parameter is one when it is a
/// `ref<P>` against that parameter's `P` ([`addressed_operand`]), so a
/// `!lit.ref<Q>` value passed at a `!lit.ref<Q>` parameter is not. A
/// receiver, a callee value, a collector's operand, and every operand of a
/// call no contract binds (a builtin's) is one when it is of reference
/// type ([`addressed_receiver`]): no type declares a method on a
/// reference, and no builtin takes one. Registers are defined once, so a
/// backend keys its by-address operand passing on the register's number.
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
            let contract = Contract::Required(
                callees
                    .declarations
                    .witness_requirement(&callee.trait_name, &callee.requirement)?,
            );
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
            .is_some_and(|bound| receiver_operand(bound, instruction));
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

/// The type of each of `function`'s parameter slots, as `signature`
/// gives it ([`Signature::param_ty`]).
fn body_slot_tys(function: &MirFunction, signature: Signature) -> Vec<Option<Ty>> {
    (0..function.n_params)
        .map(|slot| signature.param_ty(slot, function))
        .collect()
}

/// Whether `bound`'s receiver is `instruction`'s operand 0, as a `call` of
/// a method passes it ([`crate::mir::passes_receiver`]).
const fn receiver_operand(bound: &BoundCall<'_>, instruction: &MirInstr) -> bool {
    bound.receiver.is_some() && matches!(instruction, MirInstr::Call { .. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_ast::ast::ArgConvention;
    use mojito_ir::call_bindings::address_parameters_of;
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
        let signature = Signature::of(Some(&declaration));
        assert_eq!(
            address_parameters_of(
                signature,
                &body_slot_tys(&function, signature),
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
