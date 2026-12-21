//! The per-instruction rules of a call's binding of its callee's
//! compile-time parameters before elaboration, over MIR's instructions.
//!
//! [`mojito_ir::instantiation`] holds the binding itself. These rules are a
//! selecting bound recorded before the substitution
//! ([`record_selecting_bound`]), each witness lookup it closed folded
//! ([`fold_witness_at`]), and the bounds a substituted receiver spells
//! forgotten and a generic callee's binders adopted
//! ([`forget_spelled_bound`], [`adopt_callee_binders_of`]).
//! [`Instantiation`] walks a MIR body as a [`MutTypeVisitor`].

use std::collections::HashMap;
use std::hash::BuildHasher;

use mojito_checked::checked::{CheckedResultAdapter, ComptimeSequence};
use mojito_types::param_expr::{ParamError, ParamRef};
use mojito_types::symbol_ref::SymbolRef;

use mojito_types::types::{FieldIndex, LaneMask, ParamDecl, Ty, TyArg, TyKind, VariantIndex};

use super::visit::{MutTypeVisitor, ParamArgSite, ParamDeclSite, TySite};
use super::{
    Const, ConstructionTypes, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr,
    MirParamArg, MirRefinedBound, Proj, TypeConstructionError, dunder_method_call,
    instruction_subscript_call, instruction_subscript_call_mut, member_receiver_ty,
    receiver_value_ty,
};

pub use mojito_ir::instantiation::{
    Arguments, Binding, Bound, Instantiation, Owner, OwnerInstance, binding_of, call_owner,
    closed_comptime_condition, fold_closed_value, owner_instance, parameter_constant, peel_refs,
};

impl MutTypeVisitor for Instantiation<'_> {
    type Error = ParamError;

    fn visit_ty(&mut self, ty: &mut Ty, _: TySite) -> Result<(), ParamError> {
        *ty = self.instantiate(ty)?;
        Ok(())
    }

    fn visit_ty_arg(&mut self, arg: &mut TyArg) -> Result<(), ParamError> {
        self.instantiate_ty_arg(arg)
    }

    fn visit_variant_alternatives(&mut self, alternatives: &mut Vec<Ty>) -> Result<(), ParamError> {
        self.instantiate_alternatives(alternatives)
    }

    fn visit_variant_index(&mut self, index: &mut VariantIndex) -> Result<(), ParamError> {
        self.instantiate_variant_index(index)
    }

    fn visit_field_index(&mut self, index: &mut FieldIndex) -> Result<(), ParamError> {
        self.instantiate_field_index(index)
    }

    fn visit_field_step(&mut self, step: &mut Proj, _: Option<&Ty>) -> Result<(), ParamError> {
        self.instantiate_field_step(step)
    }

    fn visit_lane_mask(&mut self, mask: &mut LaneMask) -> Result<(), ParamError> {
        self.instantiate_lane_mask(mask)
    }

    fn visit_param_arg(
        &mut self,
        arg: &mut MirParamArg,
        _: ParamArgSite,
    ) -> Result<(), ParamError> {
        self.instantiate_param_arg(arg)
    }

    /// A contract's own binders are bound by its callee, as the elaborator
    /// leaves them.
    fn visit_param_decls(
        &mut self,
        _: &mut [ParamDecl],
        _: ParamDeclSite,
    ) -> Result<(), ParamError> {
        Ok(())
    }

    fn visit_constant(&mut self, constant: &mut Const) -> Result<(), ParamError> {
        self.instantiate_constant(constant)
    }

    fn visit_param_ref(&mut self, param: &mut ParamRef) -> Result<(), ParamError> {
        self.rename_param_ref(param)
    }

    fn visit_sequence(&mut self, source: &mut ComptimeSequence) -> Result<(), ParamError> {
        self.instantiate_sequence(source)
    }
}

/// An initializer witness call in an inlined body names the bound type
/// already: the walk substituted the binding, in the caller's terms, so the
/// witness's type closes as it is.
impl ConstructionTypes for Instantiation<'_> {
    type Error = TypeConstructionError;

    fn close(&self, ty: &Ty) -> Result<Ty, TypeConstructionError> {
        Ok(ty.clone())
    }
}

/// Record on `instruction`, when it calls through a bound its receiver's
/// type parameter spells, the bound itself, as its `refined_bound`;
/// whether it recorded one.
///
/// Upstream's call names `@Trait::method` whatever its receiver's type,
/// and substitution rewrites only the witness's type: a receiver the
/// substitution makes a pack element (`Ts[i]`), a conditional type, or any
/// other type spelling no bound still binds the requirement through the
/// bound recorded here. [`forget_spelled_bound`] drops it again where the
/// substituted receiver's own bounds bind the requirement.
pub fn record_selecting_bound<S: BuildHasher>(
    instruction: &mut MirInstr,
    reg_types: &HashMap<u32, Ty, S>,
    declarations: &MirDeclarations,
) -> bool {
    let (MirInstr::MethodCall {
        recv: receiver,
        resolved: Some(target),
        refined_bound: refined_bound @ None,
        ..
    }
    | MirInstr::BinOp {
        a: receiver,
        resolved: Some(target),
        refined_bound: refined_bound @ None,
        ..
    }) = instruction
    else {
        return false;
    };
    let receiver = reg_types.get(&receiver.0);
    if declarations
        .call_requirement(target, receiver, None)
        .is_none()
    {
        return false;
    }
    let Some(TyKind::Param { bounds, .. }) =
        receiver.map(|receiver| receiver_value_ty(receiver).kind())
    else {
        return false;
    };
    *refined_bound = Some(MirRefinedBound::boxed(bounds.clone()));
    true
}

/// Drop `instruction`'s `refined_bound` when it no longer selects
/// anything; whether it dropped one.
///
/// That holds on a call [`fold_witness_at`] named its witness's member, and
/// where its receiver's own type parameter bounds already answer it, as
/// the check records one only where it differs from what the receiver
/// spells.
pub fn forget_spelled_bound<S: BuildHasher>(
    instruction: &mut MirInstr,
    reg_types: &HashMap<u32, Ty, S>,
    declarations: &MirDeclarations,
) -> bool {
    let (MirInstr::MethodCall {
        recv: receiver,
        resolved: Some(target),
        refined_bound: refined_bound @ Some(_),
        ..
    }
    | MirInstr::BinOp {
        a: receiver,
        resolved: Some(target),
        refined_bound: refined_bound @ Some(_),
        ..
    }) = instruction
    else {
        return false;
    };
    let forgotten = !mojito_symbol::symbol::is_trait_dispatch_symbol(target)
        || declarations
            .call_requirement(target, reg_types.get(&receiver.0), None)
            .is_some();
    if forgotten {
        *refined_bound = None;
    }
    forgotten
}

/// Give a call through a substituted generic callable its callee's binders.
///
/// `instruction` is an indirect call whose callee the substitution made
/// a generic callable, or a `def[...]` bound's `__call__` whose receiver it
/// made another generic bound; it takes the callee's own compile-time
/// parameter declarations: a call through a callable binder named the contract's,
/// which the call's arguments bind by position as they bind the callee's,
/// so each argument takes the name of the callee's declaration at its
/// position, as upstream's substitution of the binder's type respells the
/// call's parameter list. Whether it respelled the call.
pub fn adopt_callee_binders_of<S: BuildHasher>(
    instruction: &mut MirInstr,
    reg_types: &HashMap<u32, Ty, S>,
) -> bool {
    let callee = match &*instruction {
        MirInstr::CallIndirect { callee, .. } => reg_types
            .get(&callee.0)
            .filter(|ty| matches!(ty.kind(), TyKind::GenericFunc(_))),
        MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } => {
            crate::mir::bound_call_contract(instruction, reg_types)
                .zip(instruction.method_receiver())
                .and_then(|(_, recv)| reg_types.get(&recv.0))
                .map(receiver_value_ty)
                .and_then(mojito_types::types::callable_contract_ty)
        }
        _ => None,
    };
    let Some(TyKind::GenericFunc(generic)) = callee.map(Ty::kind) else {
        return false;
    };
    let (MirInstr::CallIndirect {
        param_decls,
        param_arg_regs,
        ..
    }
    | MirInstr::MethodCall {
        param_decls,
        param_arg_regs,
        ..
    }
    | MirInstr::CallParam {
        param_decls,
        param_arg_regs,
        ..
    }) = instruction
    else {
        return false;
    };
    let adopted = generic.argument_view().len() == ParamDecl::argument_view(param_decls).len();
    if adopted {
        crate::mir::witness_arguments(param_decls, &generic.decls, param_arg_regs);
        param_decls.clone_from(&generic.decls);
    }
    adopted
}

/// Fold the witness lookup the substitution closed in `instruction`, one
/// of `function`'s, its regions left.
///
/// A call through a bound whose receiver the substitution made a struct, a
/// `SIMD` application included, is respelled to the member that struct's
/// witness table records for the call's requirement, as upstream's
/// substitution folds the witness lookup: a method call takes the member's
/// own compile-time parameter declarations, which its arguments bind by
/// position as they bound the requirement's, the implicit pair of a `ref`
/// argument by name ([`witness_instantiation`]). A call whose result the
/// checker adapts, or whose result ABI or parameter count differs from the
/// member's, keeps the dispatch, and so does a call on an inflated
/// function type whose callee is a nested body: its leading arguments
/// apply the body's generator to the instance it is declared in, which the
/// elaborator names wherever the call lands.
///
/// It may change kind: a witness call through a bound becomes the method
/// call of the member, an operator its dunder call, and a call on an
/// inflated function type the call of its callee. Whether it folded the
/// lookup.
pub fn fold_witness_at(
    instruction: &mut MirInstr,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> bool {
    if let Some(recv) = instruction.method_receiver()
        && function
            .reg_types
            .get(&recv.0)
            .and_then(mojito_symbol::symbol::inflated_callee)
            .and_then(|callee| declarations.function(&callee.symbol))
            .is_some_and(|declaration| declaration.enclosing.is_some())
    {
        return false;
    }
    // An inflated function type's witness is its callee.
    if let Some(bound) = crate::mir::direct_from_inflated_bound_call(instruction, function) {
        if let MirInstr::Call {
            func,
            param_arg_regs,
            ..
        } = instruction
            && let Some(declaration) = declarations.function(&func.0)
        {
            crate::mir::witness_arguments(&bound, &declaration.param_decls, param_arg_regs);
        }
        return true;
    }
    let Some(member) = witness_of(instruction, function, declarations) else {
        return false;
    };
    let Some(declaration) = declarations.function(&member) else {
        return false;
    };
    // A witness call folds as the call of its requirement: one the
    // fold leaves naming the requirement stays the witness call.
    let witness_call = crate::mir::witness_method_call(instruction)
        .map(|method_call| std::mem::replace(instruction, method_call));
    fold_witness(instruction, &member, declaration);
    if let Some(witness_call) = witness_call
        && matches!(instruction, MirInstr::MethodCall { resolved: Some(target), .. }
            if mojito_symbol::symbol::is_trait_dispatch_symbol(target))
    {
        *instruction = witness_call;
        return false;
    }
    true
}

/// The member `instruction`'s receiver's witness table records for the
/// requirement it calls through a bound, when it calls one.
fn witness_of(
    instruction: &MirInstr,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Option<String> {
    let requirement = match instruction {
        MirInstr::MethodCall {
            resolved: Some(target),
            ..
        }
        | MirInstr::BinOp {
            resolved: Some(target),
            ..
        } => target,
        MirInstr::CallParam { callee, .. } if !crate::mir::is_destroy_witness(callee) => {
            &callee.requirement
        }
        MirInstr::CallParam { .. } => return None,
        instruction => &instruction_subscript_call(instruction)?.target,
    };
    if !mojito_symbol::symbol::is_trait_dispatch_symbol(requirement) {
        return None;
    }
    let receiver = member_receiver_ty(function, instruction)?;
    // A `def(...)` bound spelled over the callee's binders names its
    // requirement under a signature the struct's table never spells: its
    // conformance answers it.
    declarations
        .witness(receiver, requirement)
        .or_else(|| {
            mojito_symbol::symbol::is_callable_contract_dispatch(requirement)
                .then(|| declarations.callable_witness(receiver))
                .flatten()
        })
        .map(str::to_string)
}

/// Name `member`, declared by `declaration`, the witness of the
/// requirement `instruction` calls through a bound, where the call's
/// result and compile-time arguments bind it ([`fold_witness_at`]).
fn fold_witness(instruction: &mut MirInstr, member: &str, declaration: &MirFunctionDeclaration) {
    match instruction {
        // An iteration step copies its element out of a reference
        // the member returns: one that returns the element itself
        // needs no adapter. The destination keeps the element's
        // value type either way.
        MirInstr::MethodCall {
            resolved,
            reference_result: None,
            result_adapter: result_adapter @ Some(_),
            receiver_convention,
            param_decls,
            param_arg_regs,
            instantiated_args,
            ..
        } if result_adapter
            .as_ref()
            .is_some_and(|adapter| adapter.kind == CheckedResultAdapter::CopyIteratorReference)
            && declaration.argument_view().len() == ParamDecl::argument_view(param_decls).len()
            && let Some(arguments) =
                witness_instantiation(param_decls, &declaration.param_decls, instantiated_args) =>
        {
            *resolved = Some(SymbolRef::new(member));
            *instantiated_args = arguments;
            crate::mir::witness_arguments(param_decls, &declaration.param_decls, param_arg_regs);
            param_decls.clone_from(&declaration.param_decls);
            if !declaration.returns_reference {
                *result_adapter = None;
            }
            if receiver_convention.is_none() {
                *receiver_convention = declaration.receiver_convention;
            }
        }
        MirInstr::MethodCall {
            resolved,
            reference_result,
            result_adapter: None,
            param_decls,
            param_arg_regs,
            instantiated_args,
            ..
        } if declaration.returns_reference == reference_result.is_some()
            && declaration.argument_view().len() == ParamDecl::argument_view(param_decls).len()
            && let Some(arguments) =
                witness_instantiation(param_decls, &declaration.param_decls, instantiated_args) =>
        {
            *resolved = Some(SymbolRef::new(member));
            *instantiated_args = arguments;
            crate::mir::witness_arguments(param_decls, &declaration.param_decls, param_arg_regs);
            param_decls.clone_from(&declaration.param_decls);
        }
        // An operator through a bound is its member's call once
        // the receiver is a struct, as a struct operator is.
        MirInstr::BinOp {
            op,
            dest,
            a,
            b,
            raises,
            ..
        } if declaration.argument_binders().next().is_none()
            && let Some(method) = op.operator_method() =>
        {
            let mut call = dunder_method_call(
                *dest,
                *a,
                method,
                Some(SymbolRef::new(member)),
                raises.take(),
                vec![*b],
            );
            if let MirInstr::MethodCall {
                receiver_convention,
                ..
            }
            | MirInstr::CallParam {
                receiver_convention,
                ..
            } = &mut call
            {
                *receiver_convention = declaration.receiver_convention;
            }
            *instruction = call;
        }
        MirInstr::BinOp { resolved, .. } if declaration.argument_binders().next().is_none() => {
            *resolved = Some(SymbolRef::new(member));
        }
        instruction => {
            // The call's application keeps one argument per binder
            // of the witness it now names.
            if let Some(call) = instruction_subscript_call_mut(instruction)
                && declaration.argument_view().len()
                    == ParamDecl::argument_view(&call.param_decls).len()
                && declaration.param_decls.len() == call.instantiated_args.len()
            {
                call.target = SymbolRef::new(member);
                crate::mir::witness_arguments(
                    &call.param_decls,
                    &declaration.param_decls,
                    &mut call.param_arg_regs,
                );
                call.param_decls.clone_from(&declaration.param_decls);
            }
        }
    }
}

/// The compile-time arguments a call through a requirement declaring
/// `contract` gives the witness declaring `decls`, from the requirement's
/// `arguments`: each binder the call binds by position takes the argument
/// at its position among the requirement's, and the implicit pair of a
/// `ref` argument (`$self_is_mut`, `$self_is_origin`) takes the
/// requirement's binder of the same name, as each is solved from the same
/// operand. A witness that does not take the argument by `ref` declares no
/// pair, and its arguments leave the requirement's out. `None` when the
/// witness declares a pair the requirement does not, which the elaborator
/// solves where it resolves the dispatch. A list that does not cover
/// `contract` is kept as it is.
fn witness_instantiation(
    contract: &[ParamDecl],
    decls: &[ParamDecl],
    arguments: &[TyArg],
) -> Option<Vec<TyArg>> {
    if arguments.len() != contract.len() {
        return Some(arguments.to_vec());
    }
    let implicit = |decl: &ParamDecl| mojito_ast::ast::ref_binder_owner(decl.name()).is_some();
    let mut positional = contract
        .iter()
        .zip(arguments)
        .filter(|(decl, _)| !implicit(decl))
        .map(|(_, argument)| argument);
    decls
        .iter()
        .map(|decl| {
            if implicit(decl) {
                contract
                    .iter()
                    .position(|candidate| candidate.name() == decl.name())
                    .and_then(|index| arguments.get(index))
                    .cloned()
            } else {
                positional.next().cloned()
            }
        })
        .collect()
}
