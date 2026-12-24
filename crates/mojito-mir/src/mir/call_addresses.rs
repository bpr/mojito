//! By-address call operands.
//!
//! Upstream's `lit.call` takes an argument its callee receives by address —
//! a `mut` or `ref` parameter, or a `read` one of a memory-only type — as a
//! `!lit.ref` of the caller's storage, and loads nothing. The emitter
//! forms that `ref.make` of the operand's place where it builds the call,
//! by the check's verdict; the instruction names the storage nowhere else.
//! This module reads the contract each call binds its operands by:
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

use crate::mir::BodySignature;
use crate::mir::addressed_receiver;
use crate::mir::{
    MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr, MirSubscriptArg, Reg,
    Signature,
};
use mojito_ir::call_bindings::{
    BoundCall, BoundOperand, CallShape, Callees, Contract, ParameterBinding, addressed_operand,
    declared_call, function_signature, method_call, operand_parameters, parameter_bindings_of,
    signature_call, witness_call,
};
use mojito_types::types::Ty;
use std::collections::{HashMap, HashSet};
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
    if crate::mir::call_operands(instruction).is_empty() {
        return Vec::new();
    }
    let callees = Callees::unindexed(declarations);
    bound_call(instruction, &callees, &function.reg_types)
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
        } => method_call(
            callees,
            callee,
            (*recv, reg_types.get(&recv.0)),
            refined_bound.as_ref().map(|bound| bound.traits.as_slice()),
            args,
        ),
        MirInstr::CallParam {
            callee,
            recv,
            args,
            spread: None,
            ..
        } => witness_call(
            callees.declarations,
            (&callee.trait_name, &callee.requirement),
            *recv,
            args,
        ),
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
    use crate::mir::{MirPlace, Proj, mir_place_handle_ty};
    use mojito_ast::ast::ArgConvention;
    use mojito_ir::call_bindings::address_parameters_of;
    use mojito_types::origin::{Mutability, Origin, RefTy};
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::{AddressSpaceSlot, TyArg, TyKind};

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
