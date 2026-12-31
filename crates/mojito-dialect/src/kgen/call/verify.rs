//! What a call is held to, as upstream holds one in two places.
//!
//! An op's own verifier compares its operands and results with the
//! signature its callee is typed by, as upstream's four call ops share
//! `verifyCallOp` (`KGENOps.cpp`): [`verify_call`], [`verify_call_indirect`],
//! [`verify_call_param`], and [`verify_call_method`]. What only a
//! declaration of the module or its package decides is a symbol use's, as
//! `FuncSymbolAttr::verifySymbolUses` decides it: [`verify_call_uses`].
//!
//! An op reads the value type of each input ([`Input::ty`]). A `read` input
//! typed as an address takes the value where its instance's type is
//! register-passable, and a function type's input states no address, so the
//! op accepts the value or a reference to it, and the symbol use, which
//! reads the declarations of the types, decides which. Types are compared by
//! [`types_compatible`], where upstream's are equal.

use std::cell::Ref;

use pliron::builtin::op_interfaces::{OneResultInterface, SingleBlockRegionInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::{input_err_noloc, verify_err, verify_err_noloc};

use mojito_ast::ast::ArgConvention;
use mojito_ast::call::LayoutSlot;
use mojito_symbol::symbol::{
    is_overload_of, is_trait_dispatch_symbol, requirement_method, split_method_symbol,
};

use super::{
    CallIndirectOp, CallOp, CallOpInterface, CallOperands, CallParamOp, RaiseEdgeInterface,
};
use crate::call_bindings::{
    addressed_operand, by_address_parameter, by_address_receiver, signature_operand_parameters,
    signature_passes_receiver,
};
use crate::call_contract::{
    CalleeResults, CalleeSignature, bound_requirement, callable_binders,
    callable_bound_requirement, contract_permits_mutability, contract_permits_origin,
    declared_binders, owned_convention, reference_contracts,
};
use crate::callable_contract::{
    argument_bindings, inflated_bound_contract, instantiate_generic_callable_contract,
};
use crate::declaration::TraitDeclaration;
use crate::hlcf::interfaces::op_name;
use crate::kgen::decl::{RECEIVER, function_parts};
use crate::kgen::declared_params::{DeclaredParams, bind_own_read};
use crate::kgen::func::PayloadConvention;
use crate::kgen::module::Callee;
use crate::kgen::ops::{ExternGeneratorOp, FuncOp, GeneratorOp, Signature, signature_func};
use crate::kgen::param::attrs::UnknownAttr;
use crate::kgen::param::callable::FuncSymbolAttr;
use crate::kgen::param::domain::{declared_struct, spelled_type};
use crate::kgen::param::order::same_type;
use crate::kgen::param::type_attrs::GetWitnessAttr;
use crate::kgen::parameter_evaluator::ParameterEvaluator;
use crate::kgen::pog::{
    ArgDefaultPayload, DeclExtra, OptionalNumber, OptionalType, PassingKind, PogDefault,
    VariadicKind,
};
use crate::kgen::types::{FuncType, GeneratorType, PointerType, StructType};
use crate::kgen::utils::function;
use crate::lit::traits::TraitDeclOp;
use crate::lit::type_decl_info::TypeDeclInfo;
use crate::lit::types::{self as lit, RefType};
use crate::mangling::contract_target;
use crate::mojito::aggregate::ClosureMakeOp;
use crate::mojito::call::{
    CallAttr, CallIndirectAttr, CallMethodOp, CallParamAttr, MethodCallAttr, OptionalBound,
    OptionalConvention, PayloadParamArg, PayloadResultAdapter, name_of, spread_position,
};
use crate::mojito::slot::referent;
use crate::mojito::{OptionalName, RuntimePackType, VariadicPackType};
use crate::pop::memory::address_element;
use crate::type_facts::{
    ReferencePermission, is_abstract_self, nests_unbound_origin, replace_abstract_self,
    types_compatible,
};
use crate::types::{PayloadTyArg, dyn_cast, isa};
use crate::variadic_list::{is_variadic_list, pack_owned};

/// A `kgen.call` is held to the signature of the `callee` it names: its
/// receiver is passed, its operands bind and have their inputs' types, its
/// result is the callee's, and its compile-time arguments apply the
/// callee's binders.
pub(super) fn verify_call(
    ctx: &Context,
    op: CallOp,
    callee: &FuncSymbolAttr,
    gap: &CallAttr,
) -> Result<()> {
    let Some(call) = Call::of(ctx, &op, &callee.symbol) else {
        return Ok(());
    };
    let signed = SignedCallee::of(ctx, &callee.symbol, callee.signature)?;
    call.verify_application(&signed.generator, &callee.arguments)?;
    call.verify_named_arguments(&signed.generator, &callee.arguments, &gap.param_args)?;
    let (_, operands, spread) =
        call.split_receiver(&callee.symbol, &signed.operands, &gap.spread)?;
    call.verify_declared(
        &signed.operands,
        operands,
        spread,
        signed.types_at(ctx, &callee.arguments),
        signed.results.returns_reference,
    )
}

/// A `kgen.call_indirect` is held to the contract of the callable value it
/// calls, at the instantiation it carries when that value is generic.
pub(super) fn verify_call_indirect(
    ctx: &Context,
    op: CallIndirectOp,
    gap: &CallIndirectAttr,
) -> Result<()> {
    let Some(call) = Call::of(ctx, &op, "an indirect callable") else {
        return Ok(());
    };
    let Some(callee) = call.operands.leading else {
        return Ok(());
    };
    let contract = callee.get_type(ctx);
    if let OptionalName::Some(target) = &gap.resolved {
        let is_call = split_method_symbol(target)
            .is_some_and(|(_, method)| method == "__call__" || is_overload_of(method, "__call__"));
        if !is_call {
            return call.refuse(&format!(
                "names the target `{target}`, no `__call__` method"
            ));
        }
        if let Some(expected) = contract_target(ctx, contract)
            && expected != *target
        {
            return call.refuse(&format!(
                "names the target `{target}`, but its callable contract is `{expected}`"
            ));
        }
    }
    let OptionalType::Some(instantiated) = gap.instantiated_contract else {
        return call.verify_contract(contract, spread_position(&gap.spread), Raising::Alike);
    };
    if let Some(generic) = dyn_cast::<GeneratorType>(ctx, contract) {
        call.verify_application(&generic, &gap.instantiated_args)?;
        call.verify_named_arguments(&generic, &gap.instantiated_args, &gap.param_args)?;
    }
    match instantiate_generic_callable_contract(ctx, contract, &gap.instantiated_args) {
        Ok(expected) if same_type(ctx, expected, instantiated) => {}
        Ok(expected) => {
            return call.refuse(&format!(
                "carries the instantiated contract {}, but its compile-time arguments instantiate {}",
                spelled_type(ctx, instantiated),
                spelled_type(ctx, expected)
            ));
        }
        Err(reason) => {
            return call.refuse(&format!(
                "does not instantiate its generic callable: {reason}"
            ));
        }
    }
    call.verify_contract(instantiated, spread_position(&gap.spread), Raising::Alike)
}

/// A `kgen.call_param` is held to the signature of the requirement its
/// witness names, `Self` the witness's type value, which is the receiver's
/// type, or the result's of an initializer that takes none.
pub(super) fn verify_call_param(
    ctx: &Context,
    op: CallParamOp,
    callee: &GetWitnessAttr,
    gap: &CallParamAttr,
) -> Result<()> {
    let Some(call) = Call::of(ctx, &op, &callee.witness_name) else {
        return Ok(());
    };
    let subject = callee.subject(ctx);
    let held = match (call.operands.leading, call.result) {
        (Some(receiver), _) => {
            let receiver = receiver.get_type(ctx);
            Some(referent(ctx, receiver).unwrap_or(receiver))
        }
        (None, result) => result.map(|result| result.get_type(ctx)),
    };
    if !held.is_some_and(|held| same_type(ctx, held, subject)) {
        return call.refuse(&format!(
            "looks its witness up in {}, which is not its {}'s type",
            spelled_type(ctx, subject),
            if gap.receiver { "receiver" } else { "result" }
        ));
    }
    let method = requirement_method(&callee.witness_name);
    call.verify_adapter(method, gap.refresult, &gap.result_adapter)?;
    let signed = SignedCallee::of(ctx, &callee.witness_name, callee.ty)?;
    let declared = SignedTypes::of(&signed.operands, &signed.results)
        .map(|ty| replace_abstract_self(ctx, ty, subject));
    call.verify_declared(
        &signed.operands,
        &call.operands.arguments,
        spread_position(&gap.spread),
        declared,
        gap.refresult,
    )
}

/// A `mojito.call_method` through a `def(...)` bound is held to the
/// bound's signature; any other is its callee's declaration's to judge
/// ([`verify_call_uses`]).
pub fn verify_call_method(ctx: &Context, op: CallMethodOp, gap: &MethodCallAttr) -> Result<()> {
    let OptionalName::Some(target) = &gap.resolved else {
        return Ok(());
    };
    let Some(call) = Call::of(ctx, &op, target) else {
        return Ok(());
    };
    if is_trait_dispatch_symbol(target) {
        call.verify_adapter(&gap.method, gap.refresult, &gap.result_adapter)?;
    }
    let Some(receiver) = call.operands.leading else {
        return Ok(());
    };
    let receiver = receiver.get_type(ctx);
    let Some(contract) =
        callable_bound_requirement(ctx, receiver, target).filter(|_| gap.method == "__call__")
    else {
        return Ok(());
    };
    if bound_requirement(ctx, receiver).as_deref() != Some(target) {
        return call.refuse("names a target that does not match its callable contract");
    }
    call.verify_read_receiver(receiver, gap)?;
    let spread = spread_position(&gap.spread);
    let carried = method_params(ctx, gap)?;
    let arguments = &gap.instantiated_args;
    if isa::<GeneratorType>(ctx, contract) {
        if !same_type(ctx, gap.param_decls, callable_binders(ctx, contract)) {
            return call.refuse(
                "through a generic `def[...]` bound does not carry the bound's compile-time parameters",
            );
        }
        call.verify_application(&carried, arguments)?;
        call.verify_named_arguments(&carried, arguments, &gap.param_args)?;
        return match instantiate_generic_callable_contract(ctx, contract, arguments) {
            Ok(instantiated) => call.verify_contract(instantiated, spread, Raising::Alike),
            Err(reason) => call.refuse(&format!(
                "does not instantiate its generic callable: {reason}"
            )),
        };
    }
    if carries_parameters(&carried, gap) {
        return call.refuse(
            "through a monomorphic `def(...)` bound carries compile-time parameter metadata",
        );
    }
    call.verify_contract(contract, spread, Raising::Alike)
}

/// A `mojito.closure_make` captures the leading parameters of its `callee`
/// its result's function type does not take, each by its value or its
/// address and by a convention that borrows it, and binds compile-time
/// arguments only of a callee that declares parameters. An instance keeps
/// its template's signature and binds none, so none is no finding.
pub fn verify_closure(ctx: &Context, op: ClosureMakeOp, callee: &FuncSymbolAttr) -> Result<()> {
    let signed = SignedCallee::of(ctx, &callee.symbol, callee.signature)?;
    let refuse = |finding: String| {
        verify_err!(
            op.loc(ctx),
            "`mojito.closure_make` of `{}` {finding}",
            callee.symbol
        )
    };
    if !callee.arguments.is_empty() && signed.generator.decls.is_empty() {
        return refuse("binds compile-time arguments of a callee that declares none".to_string());
    }
    let operation = op.get_operation().deref(ctx);
    let taken = function(ctx, op.get_result(ctx).get_type(ctx))
        .and_then(|func| CalleeSignature::of_value(ctx, &func))
        .map_or(0, |value| value.parameters.len());
    let captured = operation.get_num_operands();
    let CalleeSignature {
        receiver,
        parameters,
        ..
    } = &signed.operands;
    let declared = parameters.len() + usize::from(receiver.is_some());
    if captured + taken != declared {
        return refuse(format!(
            "captures {captured} values and takes {taken}, but its callee has {declared} parameters"
        ));
    }
    let borrowed = |index: usize| {
        parameters.get(index).filter(|input| {
            receiver.is_none()
                && !matches!(
                    input.convention,
                    Some(ArgConvention::Var | ArgConvention::Deinit | ArgConvention::Out)
                )
        })
    };
    for (index, value) in operation.operands().enumerate() {
        let Some(expected) = borrowed(index).map(|input| input.ty) else {
            return refuse(format!(
                "captures the parameter {index} its callee does not borrow"
            ));
        };
        let found = value.get_type(ctx);
        let addresses = types_compatible(ctx, found, expected)
            || address_element(ctx, found)
                .is_some_and(|held| types_compatible(ctx, held, expected));
        if !addresses {
            return refuse(format!(
                "captures a {} as its parameter {index}, a {}",
                spelled_type(ctx, found),
                spelled_type(ctx, expected)
            ));
        }
    }
    Ok(())
}

/// Check each call beneath `module`, and each argument and default a
/// declaration of it holds, against the declarations `info` answers for, those of the module
/// and of the package it links.
///
/// They say whether an argument or a receiver is passed by address, which
/// requirement a witness names, and what a `mojito.call_method` that no
/// signature types binds.
pub(super) fn verify_call_uses(ctx: &Context, module: ModuleOp, info: &TypeDeclInfo) -> Result<()> {
    verify_declarations(ctx, module, info)?;
    CallUses { ctx, info }.verify_beneath(module.get_operation())
}

/// A call op, its operands split.
struct Call<'a> {
    ctx: &'a Context,
    op: Ptr<Operation>,
    /// What a report names the callee by.
    callee: &'a str,
    operands: CallOperands,
    result: Option<Value>,
}

impl<'a> Call<'a> {
    /// The call `op` of `callee`; `None` when its operands do not split,
    /// which its raise edge's verifier reports.
    fn of<T: Op + RaiseEdgeInterface>(ctx: &'a Context, op: &T, callee: &'a str) -> Option<Self> {
        Some(Self {
            ctx,
            op: op.get_operation(),
            callee,
            operands: op.call_operands(ctx)?,
            result: op.value_result(ctx),
        })
    }

    fn refuse<T>(&self, finding: &str) -> Result<T> {
        verify_err!(
            self.op.deref(self.ctx).loc(),
            "`{}` of `{}` {finding}",
            op_name(self.ctx, self.op),
            self.callee
        )
    }

    /// The receiver a call of the function `symbol` of the signature `callee`
    /// passes as its first argument, if it passes one, the arguments after
    /// it, and the position `spread` names among those.
    fn split_receiver(
        &self,
        symbol: &str,
        callee: &CalleeSignature,
        spread: &OptionalNumber,
    ) -> Result<(Option<Value>, &[Value], Option<usize>)> {
        let arguments = self.operands.arguments.as_slice();
        let spread = spread_position(spread);
        if !signature_passes_receiver(symbol, callee) {
            return Ok((None, arguments, spread));
        }
        let Some((receiver, operands)) = arguments.split_first() else {
            return self.refuse("passes no receiver");
        };
        match spread {
            Some(0) => self.refuse("spreads its receiver"),
            spread => Ok((
                Some(*receiver),
                operands,
                spread.map(|position| position - 1),
            )),
        }
    }

    /// The call applies the parameters `callee` declares: it carries one
    /// compile-time argument per parameter, each closed or open over the
    /// caller's own, which an unbound origin is not, at any depth.
    fn verify_application(&self, callee: &GeneratorType, arguments: &[PayloadTyArg]) -> Result<()> {
        if callee.decls.len() != arguments.len() {
            return self.refuse(&format!(
                "carries {} of its {} compile-time arguments",
                arguments.len(),
                callee.decls.len()
            ));
        }
        let ctx = self.ctx;
        for (pog, argument) in callee.params.pogs.iter().zip(arguments) {
            if matches!(argument, PayloadTyArg::Origin(origin)
                if origin.isa::<UnknownAttr>(ctx))
            {
                return self.refuse(&format!(
                    "leaves its compile-time argument `{}` a placeholder (origin_unbound)",
                    pog.name
                ));
            }
            if nests_unbound_origin(ctx, argument) {
                return self.refuse(&format!(
                    "leaves a placeholder (origin_unbound) nested in its compile-time argument `{}`",
                    pog.name
                ));
            }
        }
        Ok(())
    }

    /// Each of `named` binds the parameter of `callee` it names, none but a
    /// pack twice, and each value parameter without a default is bound to a
    /// value among `arguments`.
    fn verify_named_arguments(
        &self,
        callee: &GeneratorType,
        arguments: &[PayloadTyArg],
        named: &[PayloadParamArg],
    ) -> Result<()> {
        let declared = DeclaredParams::new(self.ctx, callee);
        let params = declared.params();
        let mut supplied = vec![false; params.len()];
        for name in named.iter().filter_map(|argument| name_of(&argument.name)) {
            let Some(index) = params
                .iter()
                .position(|param| param.pog.name.trim_start_matches('*') == name)
            else {
                continue;
            };
            let param = &params[index];
            if std::mem::replace(&mut supplied[index], true)
                && (param.is_origin() || !param.is_variadic())
            {
                return self.refuse(&format!(
                    "supplies its compile-time parameter `{}` more than once",
                    param.pog.name
                ));
            }
        }
        let missing = params.iter().zip(arguments).find(|(param, argument)| {
            matches!(param.decl, DeclExtra::Value { .. })
                && param.is_argument()
                && !param.is_variadic()
                && param.pog.default == PogDefault::Absent
                && param.pog.passing != PassingKind::Inferred
                && !matches!(argument, PayloadTyArg::Val(_))
        });
        missing.map_or(Ok(()), |(param, _)| {
            self.refuse(&format!(
                "binds no value to its compile-time value parameter `{}`",
                param.pog.name
            ))
        })
    }

    /// `operands`, the arguments after a receiver, bind the inputs of
    /// `callee`, one per input in order, a collector's taken whole at its slot, and they, the result, and the error slot of a call that
    /// passes one have the types `declared` gives, the result a reference
    /// when `returns_reference`.
    fn verify_declared(
        &self,
        callee: &CalleeSignature,
        operands: &[Value],
        spread: Option<usize>,
        declared: SignedTypes,
        returns_reference: bool,
    ) -> Result<()> {
        self.verify_spread(operands, spread)?;
        if spread.is_some() && callee.collector.is_none() {
            return self.refuse("spreads a pack into a callee that collects no positional pack");
        }
        let layout = &callee.layout;
        if callee.collector.is_some()
            && (spread.is_none() || spread != layout.position(LayoutSlot::Variadic))
        {
            return self.refuse("passes no positional collector at its slot");
        }
        if callee.keyword_collector.is_some() && operands.len() != layout.len() {
            return self.refuse("passes no keyword collector at its slot");
        }
        let Some(bound) = signature_operand_parameters(callee, operands.len(), spread) else {
            return self.refuse(&format!(
                "passes {} arguments, which do not bind its callee's signature",
                operands.len()
            ));
        };
        let SignedTypes {
            inputs,
            result,
            error,
        } = self.at_owner_instance(operands, &bound, declared);
        self.verify_operand_types(operands, &bound, &inputs, callee)?;
        self.verify_error_slot(error, "callee")?;
        self.verify_result(returns_reference, result)
    }

    /// The call is of a value of the function type `contract`: it raises
    /// as `raising` holds it to, its error slot is of the contract's error
    /// type, and its operands and result are the contract's.
    fn verify_contract(
        &self,
        contract: TypeHandle,
        spread: Option<usize>,
        raising: Raising,
    ) -> Result<()> {
        let Some(func) = function(self.ctx, contract) else {
            return Ok(());
        };
        let Some((binds, gives)) = CalleeSignature::of_value(self.ctx, &func)
            .zip(CalleeResults::of_value(self.ctx, &func))
        else {
            return Ok(());
        };
        match (gives.raises, self.operands.error_slot) {
            (true, None) => {
                return self.refuse("has no raise flag, but its callable contract raises");
            }
            (false, Some(_)) if raising == Raising::Alike => {
                return self.refuse("has a raise flag, but its callable contract does not raise");
            }
            _ => {}
        }
        self.verify_error_slot(gives.error, "callable contract")?;
        let operands = &self.operands.arguments;
        self.verify_spread(operands, spread)?;
        let Some(bound) = signature_operand_parameters(&binds, operands.len(), spread) else {
            return self.refuse(&format!(
                "passes {} arguments, which do not bind its callable contract",
                operands.len()
            ));
        };
        let SignedTypes { inputs, result, .. } = SignedTypes::of(&binds, &gives);
        self.verify_operand_types(operands, &bound, &inputs, &binds)?;
        self.verify_contract_reference(&func, result)?;
        self.verify_result(gives.returns_reference, result)
    }

    /// The reference to a `value` a call returns has the permission and the
    /// origin of the `ref` result of `contract`, the function type it calls
    /// through.
    fn verify_contract_reference(&self, contract: &FuncType, value: TypeHandle) -> Result<()> {
        let ctx = self.ctx;
        let declared = reference_contracts(ctx, contract).pop().flatten();
        let (Some(expected), Some(result)) = (declared, self.result) else {
            return Ok(());
        };
        let result = result.get_type(ctx);
        let Some(reference) = dyn_cast::<RefType>(ctx, result)
            .filter(|_| addressed_operand(ctx, result, value).is_some())
        else {
            return Ok(());
        };
        if !contract_permits_mutability(ctx, &expected, &reference) {
            return self.refuse(&format!(
                "returns {}, whose mutability is not its callable contract's",
                spelled_type(ctx, result)
            ));
        }
        if contract_permits_origin(ctx, &expected, &reference) {
            Ok(())
        } else {
            self.refuse(&format!(
                "returns {}, whose origin is not its callable contract's",
                spelled_type(ctx, result)
            ))
        }
    }

    /// The pack a call spreads is a collector: a homogeneous collector's
    /// `VariadicList`, a `VariadicPack`, or the tuple of a bound pack's
    /// elements.
    fn verify_spread(&self, operands: &[Value], spread: Option<usize>) -> Result<()> {
        let Some(operand) = spread.and_then(|position| operands.get(position)) else {
            return Ok(());
        };
        let ctx = self.ctx;
        let found = operand.get_type(ctx);
        let collects = isa::<VariadicPackType>(ctx, found)
            || isa::<StructType>(ctx, found)
            || isa::<RuntimePackType>(ctx, found)
            || is_variadic_list(ctx, found)
            || pack_owned(ctx, found).is_some();
        if collects {
            Ok(())
        } else {
            self.refuse(&format!(
                "spreads a {}, not a pack collector",
                spelled_type(ctx, found)
            ))
        }
    }

    /// Upstream's `verifyCallOperands`: each operand bound to an input of
    /// `callee` has its type in `inputs`, or is a reference to it where the
    /// input's convention may take one.
    fn verify_operand_types(
        &self,
        operands: &[Value],
        bound: &[Option<usize>],
        inputs: &[TypeHandle],
        callee: &CalleeSignature,
    ) -> Result<()> {
        let ctx = self.ctx;
        for (index, (operand, input)) in operands.iter().zip(bound).enumerate() {
            let Some((input, expected)) =
                input.and_then(|at| callee.parameters.get(at).zip(inputs.get(at).copied()))
            else {
                continue;
            };
            let found = operand.get_type(ctx);
            let by_value = matches!(
                input.convention,
                Some(ArgConvention::Deinit | ArgConvention::Out)
            );
            let value = addressed_operand(ctx, found, expected)
                .filter(|_| !by_value)
                .unwrap_or(found);
            if !types_compatible(ctx, value, expected) {
                return self.refuse(&format!(
                    "passes a {} as argument #{index}, declared {}",
                    spelled_type(ctx, found),
                    spelled_type(ctx, expected)
                ));
            }
        }
        Ok(())
    }

    /// The slot a raising call writes its error to, the `__error__` input
    /// upstream's `verifyCallOp` compares with the others, holds the error
    /// type `expected` that its `raiser` declares.
    fn verify_error_slot(&self, expected: Option<TypeHandle>, raiser: &str) -> Result<()> {
        let (Some(slot), Some(expected)) = (self.operands.error_slot, expected) else {
            return Ok(());
        };
        let ctx = self.ctx;
        let found = self.error_type(slot);
        if types_compatible(ctx, found, expected) {
            return Ok(());
        }
        self.refuse(&format!(
            "writes its error to a slot of {}, but its {raiser} raises {}",
            spelled_type(ctx, found),
            spelled_type(ctx, expected)
        ))
    }

    /// Upstream's `verifyCallResults`: the call's value is `expected`, or a
    /// reference to it when the callee returns one. A call that passes its
    /// result's storage returns `None` ([`RaiseEdgeInterface`]).
    fn verify_result(&self, returns_reference: bool, expected: TypeHandle) -> Result<()> {
        let Some(result) = self.result.filter(|_| self.operands.result_slot.is_none()) else {
            return Ok(());
        };
        let ctx = self.ctx;
        let found = result.get_type(ctx);
        let value = if returns_reference {
            addressed_operand(ctx, found, expected)
        } else {
            Some(found)
        };
        if value.is_some_and(|value| types_compatible(ctx, value, expected)) {
            return Ok(());
        }
        self.refuse(&format!(
            "returns a {}, but its callee returns {}{}",
            spelled_type(ctx, found),
            if returns_reference {
                "a reference to "
            } else {
                ""
            },
            spelled_type(ctx, expected)
        ))
    }

    /// A `__next__` through a bound that yields a value copies it out of
    /// the reference its witness returns.
    fn verify_adapter(
        &self,
        method: &str,
        refresult: bool,
        adapter: &PayloadResultAdapter,
    ) -> Result<()> {
        if method == "__next__" && !refresult && *adapter == PayloadResultAdapter::Absent {
            return self.refuse("yields a value and lacks its copy-reference adapter");
        }
        Ok(())
    }

    /// A `def(...)` bound's `__call__` reads its receiver, of type
    /// `receiver`.
    fn verify_read_receiver(&self, receiver: TypeHandle, gap: &MethodCallAttr) -> Result<()> {
        if gap.recv_writes || gap.receiver_convention != OptionalConvention::Absent {
            return self.refuse("through a `def(...)` bound takes its receiver `read`");
        }
        let mutable = dyn_cast::<RefType>(self.ctx, receiver).is_some_and(|reference| {
            !matches!(
                ReferencePermission::of(self.ctx, reference.origin.ty(self.ctx)),
                Some(ReferencePermission::Immutable)
            )
        });
        if mutable {
            return self
                .refuse("through a `def(...)` bound passes a mutable reference as its receiver");
        }
        Ok(())
    }

    /// The type of the error the slot `slot` holds.
    fn error_type(&self, slot: Value) -> TypeHandle {
        let ty = slot.get_type(self.ctx);
        referent(self.ctx, ty)
            .or_else(|| dyn_cast::<PointerType>(self.ctx, ty).map(|pointer| pointer.element))
            .unwrap_or(ty)
    }

    /// The types `declared` of a struct member's inputs, result, and error, over
    /// its struct's own binders, at the instance an operand or the result
    /// of the struct's type carries, as upstream's callee is typed by the
    /// signature its owner's arguments instantiate: a `Counter[length]`
    /// member called on a `Counter[length + 1]` takes a
    /// `Counter[length + 1]` there. They are as declared when neither
    /// carries another instance.
    fn at_owner_instance(
        &self,
        operands: &[Value],
        bound: &[Option<usize>],
        declared: SignedTypes,
    ) -> SignedTypes {
        let Some((owner, _)) = split_method_symbol(self.callee) else {
            return declared;
        };
        let ctx = self.ctx;
        let inputs = operands
            .iter()
            .zip(bound)
            .filter_map(|(operand, input)| Some((*operand, *declared.inputs.get((*input)?)?)));
        let result = self.result.map(|result| (result, declared.result));
        for (value, expected) in inputs.chain(result) {
            let Some(own) = declared_struct(ctx, expected).filter(|own| own.symbol == owner) else {
                continue;
            };
            let found = value.get_type(ctx);
            let held = addressed_operand(ctx, found, expected).unwrap_or(found);
            let instance = declared_struct(ctx, held)
                .filter(|held| held.symbol == owner && held.args != own.args)
                .and_then(|held| own_application(ctx, &own.args, &held.args));
            if let Some(instance) = instance {
                let applied = declared.try_map(|ty| instance.rebound_type(ctx, ty).ok());
                return applied.unwrap_or(declared);
            }
        }
        declared
    }
}

/// What a contract that raises nothing says of a call that takes a raise.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Raising {
    /// The call raises exactly when its contract does.
    Alike,
    /// The contract answers a bound that may raise more than it does.
    Bounded,
}

/// A callee as the `!kgen.generator` it is typed by signs it.
struct SignedCallee<'a> {
    generator: Ref<'a, GeneratorType>,
    operands: CalleeSignature,
    results: CalleeResults,
}

impl<'a> SignedCallee<'a> {
    /// The callee `symbol` typed by `signature`, which takes a receiver when
    /// its first input is one ([`takes_receiver`]).
    fn of(ctx: &'a Context, symbol: &str, signature: TypeHandle) -> Result<Self> {
        let method = takes_receiver(ctx, symbol, signature)?;
        let read = dyn_cast::<GeneratorType>(ctx, signature)
            .zip(CalleeSignature::of_declaration(ctx, signature, method))
            .zip(CalleeResults::of(ctx, signature));
        let Some(((generator, operands), results)) = read else {
            return input_err_noloc!("a `!kgen.func` is over a `builtin.function` of one result");
        };
        Ok(Self {
            generator,
            operands,
            results,
        })
    }

    /// The types of the callee's signature at the call's compile-time
    /// `arguments`, as upstream's `verifyCallOp` reads the specialized
    /// signature. One an argument leaves open stays over the parameter.
    fn types_at(&self, ctx: &Context, arguments: &[PayloadTyArg]) -> SignedTypes {
        let declared = SignedTypes::of(&self.operands, &self.results);
        argument_bindings(ctx, &self.generator, arguments)
            .ok()
            .and_then(|bound| declared.try_map(|ty| bound.rebound_type(ctx, ty).ok()))
            .unwrap_or(declared)
    }
}

/// The types a callee's signature gives its inputs' values, its result, and
/// the error it raises, if it names one.
struct SignedTypes {
    inputs: Vec<TypeHandle>,
    result: TypeHandle,
    error: Option<TypeHandle>,
}

impl SignedTypes {
    /// The types of a callee that takes `operands` and gives back `results`, a
    /// result it returns in memory among them.
    fn of(operands: &CalleeSignature, results: &CalleeResults) -> Self {
        Self {
            inputs: operands.parameters.iter().map(|input| input.ty).collect(),
            result: operands.result.map_or(results.returned, |input| input.ty),
            error: results.error,
        }
    }

    /// Each type as `replace` gives it.
    fn map(&self, replace: impl Fn(TypeHandle) -> TypeHandle) -> Self {
        Self {
            inputs: self.inputs.iter().copied().map(&replace).collect(),
            result: replace(self.result),
            error: self.error.map(replace),
        }
    }

    /// Each type as `replace` gives it, when it gives every one.
    fn try_map(&self, replace: impl Fn(TypeHandle) -> Option<TypeHandle>) -> Option<Self> {
        Some(Self {
            inputs: self
                .inputs
                .iter()
                .copied()
                .map(&replace)
                .collect::<Option<_>>()?,
            result: replace(self.result)?,
            error: match self.error {
                Some(error) => Some(replace(error)?),
                None => None,
            },
        })
    }
}

/// The calls of a module, judged against the declarations `info` answers for.
struct CallUses<'a> {
    ctx: &'a Context,
    info: &'a TypeDeclInfo,
}

impl CallUses<'_> {
    /// Check each call beneath `op`.
    fn verify_beneath(&self, op: Ptr<Operation>) -> Result<()> {
        let ctx = self.ctx;
        if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            self.verify_call(call)?;
        } else if let Some(call) = Operation::get_op::<CallIndirectOp>(op, ctx) {
            self.verify_indirect(call)?;
        } else if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
            self.verify_witness(call)?;
        } else if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            self.verify_method(call)?;
        }
        for region in op.deref(ctx).regions() {
            for block in region.deref(ctx).iter(ctx) {
                for inner in block.deref(ctx).iter(ctx) {
                    self.verify_beneath(inner)?;
                }
            }
        }
        Ok(())
    }

    fn verify_call(&self, op: CallOp) -> Result<()> {
        let (Some(callee), Some(gap)) = (op.callee(self.ctx), op.gap(self.ctx)) else {
            return Ok(());
        };
        let (Some(call), Some(declared)) = (
            Call::of(self.ctx, &op, &callee.symbol),
            self.info.module().callee(self.ctx, &callee.symbol)?,
        ) else {
            return Ok(());
        };
        let (receiver, operands, spread) =
            call.split_receiver(&callee.symbol, &declared.operands, &gap.spread)?;
        self.verify_declared_addresses(&call, declared, receiver, operands, spread)
    }

    /// The operands of a call through a function value are its contract's,
    /// and those of a call the check resolved to a declared `__call__` that
    /// declaration's too.
    fn verify_indirect(&self, op: CallIndirectOp) -> Result<()> {
        let Some(gap) = op.gap(self.ctx) else {
            return Ok(());
        };
        let Some(call) = Call::of(self.ctx, &op, "an indirect callable") else {
            return Ok(());
        };
        let contract = match gap.instantiated_contract {
            OptionalType::Some(contract) => contract,
            OptionalType::Absent => match call.operands.leading {
                Some(callee) => callee.get_type(self.ctx),
                None => return Ok(()),
            },
        };
        let spread = spread_position(&gap.spread);
        self.verify_contract_addresses(&call, contract, spread)?;
        let Some(target) = name_of(&gap.resolved) else {
            return Ok(());
        };
        let Some(callee) = self.info.module().callee(self.ctx, &target)? else {
            return Ok(());
        };
        let operands = &call.operands.arguments;
        let results = self.results(callee)?;
        call.verify_declared(
            &callee.operands,
            operands,
            spread,
            SignedTypes::of(&callee.operands, &results),
            results.returns_reference,
        )?;
        self.verify_declared_addresses(&call, callee, None, operands, spread)
    }

    /// A witness names a requirement its trait, or one that refines,
    /// declares, and is typed by the signature that requirement declares.
    fn verify_witness(&self, op: CallParamOp) -> Result<()> {
        let (Some(callee), Some(gap)) = (op.callee(self.ctx), op.gap(self.ctx)) else {
            return Ok(());
        };
        let Some(call) = Call::of(self.ctx, &op, &callee.witness_name) else {
            return Ok(());
        };
        let trait_name = &callee.trait_symbol;
        let Some(declared) =
            self.info
                .module()
                .witness_signature(self.ctx, trait_name, &callee.witness_name)?
        else {
            return call.refuse(&format!("names no requirement of the trait `{trait_name}`"));
        };
        if declared != callee.ty {
            return call.refuse(&format!(
                "is typed {}, but the requirement of `{trait_name}` declares {}",
                callee.ty.disp(self.ctx),
                declared.disp(self.ctx)
            ));
        }
        if spread_position(&gap.spread).is_some() {
            return Ok(());
        }
        self.verify_requirement_addresses(&call, callee.ty, call.operands.leading)
    }

    /// A method call binds the function it was resolved to, the signature
    /// of a `def(...)` bound or of the callee an inflated function type
    /// names, or the requirement its receiver's bound declares.
    fn verify_method(&self, op: CallMethodOp) -> Result<()> {
        let Some(gap) = op.gap(self.ctx) else {
            return Ok(());
        };
        let OptionalName::Some(target) = &gap.resolved else {
            return Ok(());
        };
        let Some(call) = Call::of(self.ctx, &op, target) else {
            return Ok(());
        };
        let Some(leading) = call.operands.leading else {
            return Ok(());
        };
        if let Some(callee) = self.info.module().callee(self.ctx, target)? {
            return self.verify_declared_method(&call, callee, leading, &gap);
        }
        let ctx = self.ctx;
        let receiver = leading.get_type(ctx);
        let spread = spread_position(&gap.spread);
        if let Some(contract) =
            callable_bound_requirement(ctx, receiver, target).filter(|_| gap.method == "__call__")
        {
            let instantiated =
                instantiate_generic_callable_contract(ctx, contract, &gap.instantiated_args);
            return self.verify_contract_addresses(&call, instantiated.unwrap_or(contract), spread);
        }
        if let Some(contract) =
            inflated_bound_contract(ctx, receiver, (&gap.method, target), self.info.module())?
        {
            return self.verify_inflated(&call, contract, receiver, &gap);
        }
        let refined = match &gap.refined_bound {
            OptionalBound::Some(bound) => Some(bound.traits.as_slice()),
            OptionalBound::Absent => None,
        };
        let requirement =
            self.info
                .module()
                .call_requirement(ctx, target, Some(receiver), refined)?;
        match requirement {
            Some(requirement) if spread.is_none() => {
                self.verify_requirement_addresses(&call, requirement, Some(leading))
            }
            _ => Ok(()),
        }
    }

    /// The method call `call`, resolved to the function `callee`, is held to
    /// its declaration, as a `kgen.call` is to its callee's signature.
    fn verify_declared_method(
        &self,
        call: &Call<'_>,
        callee: &Callee,
        receiver: Value,
        gap: &MethodCallAttr,
    ) -> Result<()> {
        let results = self.results(callee)?;
        let convention = gap.receiver_convention.export()?;
        let owned = |convention| Some(convention).filter(|held| owned_convention(*held));
        if let Some(declared) = callee.operands.receiver
            && owned(convention) != owned(declared.convention)
        {
            return call.refuse("takes its receiver by a convention unlike its callee's");
        }
        let adapted = gap.result_adapter != PayloadResultAdapter::Absent;
        if results.returns_reference != (gap.refresult || adapted) {
            return call.refuse(if results.returns_reference {
                "returns a value, but its callee returns a reference"
            } else {
                "returns a reference, but its callee returns a value"
            });
        }
        let ctx = self.ctx;
        let carried = method_params(ctx, gap)?;
        let declared = dyn_cast::<GeneratorType>(ctx, callee.signature)
            .map(|generator| declared_binders(ctx, &generator));
        if !declared.is_some_and(|declared| same_type(ctx, gap.param_decls, declared)) {
            return call.refuse("carries compile-time parameters unlike its callee's");
        }
        call.verify_application(&carried, &gap.instantiated_args)?;
        call.verify_named_arguments(&carried, &gap.instantiated_args, &gap.param_args)?;
        let spread = spread_position(&gap.spread);
        let operands = &call.operands.arguments;
        call.verify_declared(
            &callee.operands,
            operands,
            spread,
            SignedTypes::of(&callee.operands, &results),
            gap.refresult,
        )?;
        self.verify_declared_addresses(call, callee, Some(receiver), operands, spread)
    }

    /// The `__call__` of a function's inflated type binds `contract`, its
    /// callee's signature. It keeps the compile-time parameters of the
    /// bound it was selected through, which apply the callee's by position,
    /// and a callee raising nothing answers a raising bound.
    fn verify_inflated(
        &self,
        call: &Call<'_>,
        contract: TypeHandle,
        receiver: TypeHandle,
        gap: &MethodCallAttr,
    ) -> Result<()> {
        call.verify_read_receiver(receiver, gap)?;
        let carried = method_params(self.ctx, gap)?;
        let arguments = &gap.instantiated_args;
        let instantiated = if isa::<GeneratorType>(self.ctx, contract) {
            if arguments.is_empty() {
                contract
            } else {
                call.verify_named_arguments(&carried, arguments, &gap.param_args)?;
                match instantiate_generic_callable_contract(self.ctx, contract, arguments) {
                    Ok(instantiated) => instantiated,
                    Err(reason) => {
                        return call.refuse(&format!(
                            "does not instantiate its inflated callee: {reason}"
                        ));
                    }
                }
            }
        } else if carries_parameters(&carried, gap) {
            return call.refuse(
                "through a monomorphic inflated callee carries compile-time parameter metadata",
            );
        } else {
            contract
        };
        let spread = spread_position(&gap.spread);
        call.verify_contract(instantiated, spread, Raising::Bounded)?;
        self.verify_contract_addresses(call, instantiated, spread)
    }

    /// What a call of the function `callee` gives back.
    fn results(&self, callee: &Callee) -> Result<CalleeResults> {
        CalleeResults::of(self.ctx, callee.signature).map_or_else(
            || input_err_noloc!("a function's generator is over a `!kgen.func`"),
            Ok,
        )
    }

    /// Each of `operands`, and the `receiver`, is a reference exactly where
    /// `callee` takes it by address, as upstream's call
    /// passes a `!lit.ref` wherever its callee's signature takes one.
    fn verify_declared_addresses(
        &self,
        call: &Call<'_>,
        callee: &Callee,
        receiver: Option<Value>,
        operands: &[Value],
        spread: Option<usize>,
    ) -> Result<()> {
        let signature = &callee.operands;
        self.verify_receiver_address(call, signature, receiver)?;
        self.verify_addresses(call, signature, operands, spread)
            .map(|_| ())
    }

    /// Each argument of a call through the function type `contract` is a
    /// reference exactly where the contract takes it by address.
    fn verify_contract_addresses(
        &self,
        call: &Call<'_>,
        contract: TypeHandle,
        spread: Option<usize>,
    ) -> Result<()> {
        let signature = function(self.ctx, contract)
            .and_then(|func| CalleeSignature::of_value(self.ctx, &func));
        signature.map_or(Ok(()), |signature| {
            self.verify_addresses(call, &signature, &call.operands.arguments, spread)
                .map(|_| ())
        })
    }

    /// The receiver and each argument of a call through a trait bound are
    /// references where the requirement typed `requirement` takes them by
    /// address.
    fn verify_requirement_addresses(
        &self,
        call: &Call<'_>,
        requirement: TypeHandle,
        receiver: Option<Value>,
    ) -> Result<()> {
        let Some(signature) = CalleeSignature::of_requirement(self.ctx, requirement) else {
            return Ok(());
        };
        self.verify_receiver_address(call, &signature, receiver)?;
        if self.verify_addresses(call, &signature, &call.operands.arguments, None)? {
            Ok(())
        } else {
            call.refuse("passes arguments that do not bind its requirement")
        }
    }

    /// The `receiver` a call passes is a reference where `signature` takes it
    /// by address.
    fn verify_receiver_address(
        &self,
        call: &Call<'_>,
        signature: &CalleeSignature,
        receiver: Option<Value>,
    ) -> Result<()> {
        let ctx = self.ctx;
        let Some(found) = receiver
            .map(|receiver| receiver.get_type(ctx))
            .filter(|found| referent(ctx, *found).is_none())
        else {
            return Ok(());
        };
        if !by_address_receiver(ctx, signature, found, self.info)? {
            return Ok(());
        }
        call.refuse(&format!(
            "receives its receiver by address, but is passed a {} value",
            spelled_type(ctx, found)
        ))
    }

    /// Each of `operands` is a reference where `signature` receives the input
    /// it binds by address. One a `var` input takes is a value, unless
    /// upstream's `LowerArgConventions` keeps it in memory
    /// ([`TypeDeclInfo::owned_in_memory`]). A requirement spells its inputs
    /// over `Self`, so an operand's own type says whether it is
    /// register-passable. Whether the operands bind.
    fn verify_addresses(
        &self,
        call: &Call<'_>,
        signature: &CalleeSignature,
        operands: &[Value],
        spread: Option<usize>,
    ) -> Result<bool> {
        let ctx = self.ctx;
        let Some(bound) = signature_operand_parameters(signature, operands.len(), spread) else {
            return Ok(false);
        };
        for (index, (operand, parameter)) in operands.iter().zip(bound).enumerate() {
            let Some((parameter, input)) =
                parameter.and_then(|at| Some((at, signature.parameters.get(at)?)))
            else {
                continue;
            };
            let found = operand.get_type(ctx);
            if addressed_operand(ctx, found, input.ty).is_none() {
                if by_address_parameter(ctx, signature, parameter, found, self.info)? {
                    return call.refuse(&format!(
                        "receives argument #{index} by address, but is passed a {} value",
                        spelled_type(ctx, found)
                    ));
                }
            } else if !signature.requirement
                && input.convention == Some(ArgConvention::Var)
                && !types_compatible(ctx, found, input.ty)
                && !self.info.owned_in_memory(ctx, input.ty)?
            {
                return call.refuse(&format!(
                    "receives argument #{index} by value, but is passed a {}",
                    spelled_type(ctx, found)
                ));
            }
        }
        Ok(true)
    }
}

/// Whether the first input of the function `symbol`, which `signature`
/// signs, is a receiver: named `self`, and typed `Self` or an application of
/// the struct whose member `symbol` is, or, a `ref self`'s, a reference to
/// either.
fn takes_receiver(ctx: &Context, symbol: &str, signature: TypeHandle) -> Result<bool> {
    let func = signature_func(ctx, signature)?;
    let named = func
        .args
        .pogs
        .first()
        .is_some_and(|pog| pog.name == RECEIVER);
    let input = dyn_cast::<FunctionType>(ctx, func.values)
        .filter(|_| named)
        .and_then(|values| values.arg_types().first().copied());
    Ok(input.is_some_and(|input| {
        let input = referent(ctx, input).unwrap_or(input);
        is_abstract_self(ctx, input)
            || dyn_cast::<lit::StructType>(ctx, input)
                .zip(split_method_symbol(symbol))
                .is_some_and(|(applied, (owner, _))| applied.symbol == owner)
    }))
}

/// The generator of nothing whose parameters the method call of `gap`
/// carries.
fn method_params<'a>(ctx: &'a Context, gap: &MethodCallAttr) -> Result<Ref<'a, GeneratorType>> {
    dyn_cast::<GeneratorType>(ctx, gap.param_decls).map_or_else(
        || input_err_noloc!("a method call's `param_decls` is a `!kgen.generator`"),
        Ok,
    )
}

/// Whether the method call of `gap`, whose parameters are `carried`, has
/// any compile-time parameter or argument.
const fn carries_parameters(carried: &GeneratorType, gap: &MethodCallAttr) -> bool {
    !carried.decls.is_empty() || !gap.instantiated_args.is_empty() || !gap.param_args.is_empty()
}

/// What replaces each parameter that `own`, the arguments of a struct's own
/// `Self` type, reads by the argument `instance` passes it; `None` when `own`
/// is no `Self` type. An origin, which no compared type reads, is replaced by
/// nothing.
fn own_application(
    ctx: &Context,
    own: &[PayloadTyArg],
    instance: &[PayloadTyArg],
) -> Option<ParameterEvaluator<'static>> {
    let closed = |arguments: &[PayloadTyArg]| -> Vec<PayloadTyArg> {
        arguments
            .iter()
            .filter(|argument| !matches!(argument, PayloadTyArg::Origin(_)))
            .cloned()
            .collect()
    };
    let (own, instance) = (closed(own), closed(instance));
    let mut evaluator = ParameterEvaluator::new();
    let applied = own.len() == instance.len()
        && own
            .iter()
            .zip(&instance)
            .all(|(own, argument)| bind_own_read(ctx, own, argument, &mut evaluator));
    applied.then_some(evaluator)
}

/// Check what each function and requirement `module` declares says of its
/// arguments ([`verify_argument_addresses`], [`verify_defaults`]).
fn verify_declarations(ctx: &Context, module: ModuleOp, info: &TypeDeclInfo) -> Result<()> {
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if let Some(declaration) = Operation::get_op::<TraitDeclOp>(op, ctx) {
            let own = trait_self(ctx, declaration);
            for requirement in declaration.body(ctx).deref(ctx).iter(ctx) {
                let signature = Signature::of(ctx, requirement)?;
                let (name, declared) = (&signature.symbol, signature.func_type_generator);
                verify_argument_addresses(ctx, (requirement, name), declared, own, info)?;
                verify_defaults(ctx, name, declared, info)?;
            }
            continue;
        }
        let func = Operation::get_op::<FuncOp>(op, ctx);
        if func.is_none()
            && !Operation::is_op::<GeneratorOp>(op, ctx)
            && !Operation::is_op::<ExternGeneratorOp>(op, ctx)
        {
            continue;
        }
        let signature = Signature::of(ctx, op)?;
        let declared = match func {
            Some(func) => func.declared(ctx),
            None => Some(signature.func_type_generator),
        };
        if let Some(declared) = declared {
            let own = member_self(ctx, &signature.symbol, info)?;
            verify_argument_addresses(ctx, (op, &signature.symbol), declared, own, info)?;
            verify_defaults(ctx, &signature.symbol, declared, info)?;
        }
    }
    Ok(())
}

/// What `Self` is in a member of `declaration`, its `_Self` parameter.
fn trait_self(ctx: &Context, declaration: TraitDeclOp) -> Option<TypeHandle> {
    declaration
        .symbol(ctx)
        .map(|name| TraitDeclaration::self_handle(ctx, &name))
}

/// What `Self` is in the function `symbol` when it is a member: its struct
/// applied to its own parameters, or its trait's `_Self` parameter.
fn member_self(ctx: &Context, symbol: &str, info: &TypeDeclInfo) -> Result<Option<TypeHandle>> {
    let Some((owner, _)) = split_method_symbol(symbol) else {
        return Ok(None);
    };
    if let Some(structure) = info.module().lookup_struct(owner) {
        return Ok(structure.self_type(ctx));
    }
    match info.module().lookup_trait(owner)? {
        Some(declaration) => Ok(trait_self(ctx, declaration)),
        None => Ok(None),
    }
}

/// Each `read` or consumed argument of the function `name`, which `op`
/// declares and `signature` signs, that is typed by its value is of a
/// register-passable type, `Self` being `own` in a member: upstream types any other one by
/// its address (`makeImplicitRefTypeForArg`). An elaborated module drops the
/// structs no concrete function names, so a type of one it no longer declares,
/// or a `Self` with no `own`, is left unjudged.
fn verify_argument_addresses(
    ctx: &Context,
    (op, name): (Ptr<Operation>, &str),
    signature: TypeHandle,
    own: Option<TypeHandle>,
    info: &TypeDeclInfo,
) -> Result<()> {
    let func = signature_func(ctx, signature)?;
    let (inputs, _) = function_parts(ctx, func.values)?;
    for ((ty, pog), convention) in inputs
        .into_iter()
        .zip(&func.args.pogs)
        .zip(&func.metadata.conventions)
    {
        let spelled = match convention {
            PayloadConvention::Unspelled | PayloadConvention::Imm => "`read`",
            PayloadConvention::OwnedInMem => "`var`",
            PayloadConvention::DeinitMem => "`deinit`",
            _ => continue,
        };
        if pog.variadic != VariadicKind::NotVararg
            || pog.passing == PassingKind::Implicit
            || isa::<RefType>(ctx, ty)
        {
            continue;
        }
        let ty = own.map_or(ty, |own| replace_abstract_self(ctx, ty, own));
        let undeclared = is_abstract_self(ctx, ty)
            || dyn_cast::<lit::StructType>(ctx, ty)
                .is_some_and(|applied| info.module().lookup_struct(&applied.symbol).is_none());
        if undeclared {
            continue;
        }
        if !info.register_passable(ctx, ty)? {
            return verify_err!(
                op.deref(ctx).loc(),
                "`{name}` types its memory-only {spelled} argument `{}`, a {}, by its value",
                pog.name,
                spelled_type(ctx, ty)
            );
        }
    }
    Ok(())
}

/// Each default of the function `name`, signed by `signature`, constructs
/// its value through the `__init__` its check selected, never through the
/// struct's name.
fn verify_defaults(
    ctx: &Context,
    name: &str,
    signature: TypeHandle,
    info: &TypeDeclInfo,
) -> Result<()> {
    for pog in &signature_func(ctx, signature)?.args.pogs {
        let PogDefault::Argument(key) = pog.default else {
            continue;
        };
        let mut default = key;
        while let ArgDefaultPayload::Construct { target, arg, .. } = default.get(ctx) {
            if info.module().lookup_struct(target).is_some() {
                return verify_err_noloc!(
                    "a default of `{name}` constructs by the struct's name `{target}`, not the `__init__` its check selected"
                );
            }
            default = *arg;
        }
    }
    Ok(())
}
