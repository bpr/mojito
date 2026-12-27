//! What a call is held to, as upstream holds one in two places.
//!
//! An op's own verifier compares its operands and results with the
//! signature its callee is typed by, as upstream's four call ops share
//! `verifyCallOp` (`KGENOps.cpp`): [`verify_call`], [`verify_call_indirect`],
//! [`verify_call_param`], and [`verify_call_method`]. What only a
//! declaration of the module or its package decides is a symbol use's, as
//! `FuncSymbolAttr::verifySymbolUses` decides it: [`verify_call_uses`].
//!
//! An input's signature type is its value's here, where upstream's spells
//! the `!lit.ref` a by-address argument is. Whether a `read` input is by
//! address turns on whether its type is register-passable, which a struct's
//! declaration says, so the op accepts the value or a reference to it, and
//! the symbol use decides which. Types are compared by
//! [`types_compatible`], where upstream's are equal.

use pliron::builtin::op_interfaces::OneResultInterface;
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
use pliron::{verify_err, verify_err_noloc};

use mojito_ast::ast::ArgConvention;
use mojito_ast::call::LayoutSlot;
use mojito_checked::checked::CheckedConst;
use mojito_checked::declaration::{FunctionDeclaration, TraitRequirement};
use mojito_checked::declarations::{Declarations, addressed_receiver, receiver_value_ty};
use mojito_ir::owned_in_memory;
use mojito_symbol::symbol::{
    callable_contract_target, callable_requirement_target, is_overload_of,
    is_trait_dispatch_symbol, requirement_method, split_method_symbol,
};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{
    FuncTy, ParamDecl, Ty, TyArg, TyKind, callable_contract_ty, nested_placeholder,
    struct_instance_types, variadic_list_element, variadic_pack_owned,
};

use super::{
    CallIndirectOp, CallOp, CallOpInterface, CallOperands, CallParamOp, FuncSymbolAttr,
    GetWitnessAttr, RaiseEdgeInterface,
};
use crate::call_bindings::{
    addressed_operand, by_address_parameter, by_address_receiver, method_operand_parameters,
    passes_receiver, requirement_by_address_parameter, requirement_by_address_receiver,
    requirement_operand_parameters, signature_by_address_operands, signature_operand_parameters,
};
use crate::call_contract::{
    callable_bound_requirement, contract_permits_mutability, contract_permits_origin,
    inflated_bound_contract, owned_convention,
};
use crate::callable_contract::instantiate_generic_callable_contract;
use crate::hlcf::interfaces::op_name;
use crate::instantiation::replace_abstract_self;
use crate::kgen::decl::{RECEIVER, export_declaration, import_declaration};
use crate::kgen::func::{export_generator, import_generator};
use crate::kgen::ops::{Signature, signature_func};
use crate::kgen::param::domain::spelled_type;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::{GeneratorType, NoneType, PointerType};
use crate::lit::traits::requirement_declaration;
use crate::mojito::aggregate::ClosureMakeOp;
use crate::mojito::call::{
    CallAttr, CallIndirectAttr, CallMethodOp, CallParamAttr, MethodCallAttr, OptionalBound,
    OptionalConvention, PayloadParamArg, PayloadResultAdapter, export_param_args, name_of,
    spread_position,
};
use crate::mojito::slot::referent;
use crate::mojito::{FnDeclAttr, OptionalName};
use crate::pop::memory::address_element;
use crate::type_facts::types_compatible;
use crate::types::{ExportContext, dyn_cast, export_ty_args, export_type, import_type};
use crate::value::{CallParamArg, GetWitness};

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
    let params = ExportContext::default();
    let Some(call) = Call::of(ctx, &params, &op, &callee.symbol) else {
        return Ok(());
    };
    let declaration = signed_declaration(ctx, &params, &callee.symbol, callee.signature)?;
    let arguments = export_ty_args(ctx, &params, &callee.arguments)?;
    call.verify_application(&declaration.param_decls, &arguments)?;
    call.verify_named_arguments(&declaration.param_decls, &arguments, &gap.param_args)?;
    let (_, operands, spread) = call.split_receiver(&declaration, &gap.spread)?;
    call.verify_declared(
        &declaration,
        operands,
        spread,
        SignedTypes::of(&declaration),
        declaration.returns_reference,
    )
}

/// A `kgen.call_indirect` is held to the contract of the callable value it
/// calls, at the instantiation it carries when that value is generic.
pub(super) fn verify_call_indirect(
    ctx: &Context,
    op: CallIndirectOp,
    gap: &CallIndirectAttr,
) -> Result<()> {
    let params = ExportContext::default();
    let Some(call) = Call::of(ctx, &params, &op, "an indirect callable") else {
        return Ok(());
    };
    let Some(callee) = call.operands.leading else {
        return Ok(());
    };
    let callee = call.ty(callee)?;
    if let OptionalName::Some(target) = &gap.resolved {
        let is_call = split_method_symbol(target)
            .is_some_and(|(_, method)| method == "__call__" || is_overload_of(method, "__call__"));
        if !is_call {
            return call.refuse(&format!(
                "names the target `{target}`, no `__call__` method"
            ));
        }
        if let Some(expected) = callable_contract_target(&callee)
            && expected != *target
        {
            return call.refuse(&format!(
                "names the target `{target}`, but its callable contract is `{expected}`"
            ));
        }
    }
    let arguments = export_ty_args(ctx, &params, &gap.instantiated_args)?;
    let OptionalType::Some(instantiated) = gap.instantiated_contract else {
        return call.verify_contract(&callee, spread_position(&gap.spread));
    };
    if let TyKind::GenericFunc(generic) = callee.kind() {
        call.verify_application(&generic.decls, &arguments)?;
        call.verify_named_arguments(&generic.decls, &arguments, &gap.param_args)?;
    }
    let found = export_type(ctx, &params, instantiated)?;
    match instantiate_generic_callable_contract(&callee, &arguments) {
        Ok(expected) if expected == found => {}
        Ok(expected) => {
            return call.refuse(&format!(
                "carries the instantiated contract {found}, but its compile-time arguments instantiate {expected}"
            ));
        }
        Err(reason) => {
            return call.refuse(&format!(
                "does not instantiate its generic callable: {reason}"
            ));
        }
    }
    call.verify_contract(&found, spread_position(&gap.spread))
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
    let params = ExportContext::default();
    let Some(call) = Call::of(ctx, &params, &op, &callee.witness_name) else {
        return Ok(());
    };
    let type_value = export_type(ctx, &params, callee.type_value)?;
    let holds = match (call.operands.leading, call.result) {
        (Some(receiver), _) => *receiver_value_ty(&call.ty(receiver)?) == type_value,
        (None, Some(result)) => call.ty(result)? == type_value,
        (None, None) => false,
    };
    if !holds {
        return call.refuse(&format!(
            "looks its witness up in {type_value}, which is not its {}'s type",
            if gap.receiver { "receiver" } else { "result" }
        ));
    }
    let method = requirement_method(&callee.witness_name);
    call.verify_adapter(method, gap.refresult, &gap.result_adapter)?;
    let declaration = signed_declaration(ctx, &params, &callee.witness_name, callee.signature)?;
    let over_self = |ty: &Ty| replace_abstract_self(ty, &type_value).unwrap_or_else(|| ty.clone());
    let declared = SignedTypes {
        inputs: declaration.value_types().iter().map(over_self).collect(),
        result: over_self(&declaration.ret_ty),
        error: declaration.error_ty.as_ref().map(over_self),
    };
    call.verify_declared(
        &declaration,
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
    let params = ExportContext::default();
    let Some(call) = Call::of(ctx, &params, &op, target) else {
        return Ok(());
    };
    if is_trait_dispatch_symbol(target) {
        call.verify_adapter(&gap.method, gap.refresult, &gap.result_adapter)?;
    }
    let Some(receiver) = call.operands.leading else {
        return Ok(());
    };
    let receiver = call.ty(receiver)?;
    if gap.method != "__call__" || callable_bound_requirement(&receiver, target).is_none() {
        return Ok(());
    }
    let Some(contract) = callable_contract_ty(receiver_value_ty(&receiver)) else {
        return Ok(());
    };
    if callable_requirement_target(contract).as_deref() != Some(target) {
        return call.refuse("names a target that does not match its callable contract");
    }
    call.verify_read_receiver(&receiver, gap)?;
    let decls = method_decls(ctx, &params, gap)?;
    let arguments = export_ty_args(ctx, &params, &gap.instantiated_args)?;
    let spread = spread_position(&gap.spread);
    match contract.kind() {
        TyKind::GenericFunc(generic) => {
            if generic.decls != decls {
                return call.refuse(
                    "through a generic `def[...]` bound does not carry the bound's compile-time parameters",
                );
            }
            call.verify_application(&decls, &arguments)?;
            call.verify_named_arguments(&decls, &arguments, &gap.param_args)?;
            match instantiate_generic_callable_contract(contract, &arguments) {
                Ok(instantiated) => call.verify_contract(&instantiated, spread),
                Err(reason) => call.refuse(&format!(
                    "does not instantiate its generic callable: {reason}"
                )),
            }
        }
        _ if !decls.is_empty() || !arguments.is_empty() || !gap.param_args.is_empty() => call
            .refuse(
                "through a monomorphic `def(...)` bound carries compile-time parameter metadata",
            ),
        _ => call.verify_contract(contract, spread),
    }
}

/// A `mojito.closure_make` captures the leading parameters of its `callee`
/// its result's function type does not take, each by its value or its
/// address and by a convention that borrows it, and binds compile-time
/// arguments only of a callee that declares parameters. An instance keeps
/// its template's signature and binds none, so none is no finding.
pub fn verify_closure(ctx: &Context, op: ClosureMakeOp, callee: &FuncSymbolAttr) -> Result<()> {
    let params = ExportContext::default();
    let declaration = signed_declaration(ctx, &params, &callee.symbol, callee.signature)?;
    let refuse = |finding: String| {
        verify_err!(
            op.loc(ctx),
            "`mojito.closure_make` of `{}` {finding}",
            callee.symbol
        )
    };
    if !callee.arguments.is_empty() && declaration.param_decls.is_empty() {
        return refuse("binds compile-time arguments of a callee that declares none".to_string());
    }
    let operation = op.get_operation().deref(ctx);
    let result = export_type(ctx, &params, op.get_result(ctx).get_type(ctx))?;
    let taken = result.callable().map_or(0, |func| func.params.len());
    let captured = operation.get_num_operands();
    let declared = declaration.param_types.len() + usize::from(declaration.has_receiver);
    if captured + taken != declared {
        return refuse(format!(
            "captures {captured} values and takes {taken}, but its callee has {declared} parameters"
        ));
    }
    let borrows = |index: usize| {
        !declaration.has_receiver
            && (declaration.ref_params.get(index).copied().unwrap_or(false)
                || matches!(
                    declaration.param_conventions.get(index),
                    Some(None | Some(ArgConvention::Imm))
                ))
    };
    for (index, value) in operation.operands().enumerate() {
        let Some(expected) = declaration.value_ty(index).filter(|_| borrows(index)) else {
            return refuse(format!(
                "captures the parameter {index} its callee does not borrow"
            ));
        };
        let found = value.get_type(ctx);
        let input = import_type(ctx, expected)?;
        let addresses = types_compatible(ctx, found, input)
            || address_element(ctx, found).is_some_and(|held| types_compatible(ctx, held, input));
        if !addresses {
            return refuse(format!(
                "captures a {} as its parameter {index}, a {expected}",
                spelled_type(ctx, found)
            ));
        }
    }
    Ok(())
}

/// Check each call beneath `module`, and each default a declaration of it
/// holds, against `declarations`, those of the module and of the package
/// it links, their expressions in `params`.
///
/// They say whether an argument or a receiver is passed by address, which
/// requirement a witness names, and what a `mojito.call_method` that no
/// signature types binds.
pub(super) fn verify_call_uses(
    ctx: &Context,
    params: &ExportContext,
    module: ModuleOp,
    declarations: &Declarations,
) -> Result<()> {
    verify_defaults(declarations)?;
    let uses = CallUses {
        ctx,
        params,
        declarations,
    };
    uses.verify_beneath(module.get_operation())
}

/// A call op, its operands split and its types read in `params`.
struct Call<'a> {
    ctx: &'a Context,
    params: &'a ExportContext,
    op: Ptr<Operation>,
    /// What a report names the callee by.
    callee: &'a str,
    operands: CallOperands,
    result: Option<Value>,
}

impl<'a> Call<'a> {
    /// The call `op` of `callee`; `None` when its operands do not split,
    /// which its raise edge's verifier reports.
    fn of<T: Op + RaiseEdgeInterface>(
        ctx: &'a Context,
        params: &'a ExportContext,
        op: &T,
        callee: &'a str,
    ) -> Option<Self> {
        Some(Self {
            ctx,
            params,
            op: op.get_operation(),
            callee,
            operands: op.call_operands(ctx)?,
            result: op.value_result(ctx),
        })
    }

    fn ty(&self, value: Value) -> Result<Ty> {
        export_type(self.ctx, self.params, value.get_type(self.ctx))
    }

    /// Whether a value of the type `found` agrees with the type `expected`
    /// ([`types_compatible`]).
    fn agree(&self, found: &Ty, expected: &Ty) -> Result<bool> {
        let (found, expected) = (
            import_type(self.ctx, found)?,
            import_type(self.ctx, expected)?,
        );
        Ok(types_compatible(self.ctx, found, expected))
    }

    fn refuse<T>(&self, finding: &str) -> Result<T> {
        verify_err!(
            self.op.deref(self.ctx).loc(),
            "`{}` of `{}` {finding}",
            op_name(self.ctx, self.op),
            self.callee
        )
    }

    /// The receiver a call of `declaration` passes as its first argument,
    /// if it passes one, the arguments after it, and the position `spread`
    /// names among those.
    fn split_receiver(
        &self,
        declaration: &FunctionDeclaration,
        spread: &OptionalNumber,
    ) -> Result<(Option<Value>, &[Value], Option<usize>)> {
        let arguments = self.operands.arguments.as_slice();
        let spread = spread_position(spread);
        if !passes_receiver(declaration) {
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

    /// The call applies the callee's binders `decls`: it carries one
    /// compile-time argument per binder, each closed or open over the
    /// caller's own binders, which an unbound origin is not, at any depth.
    fn verify_application(&self, decls: &[ParamDecl], arguments: &[TyArg]) -> Result<()> {
        if decls.len() != arguments.len() {
            return self.refuse(&format!(
                "carries {} of its {} compile-time arguments",
                arguments.len(),
                decls.len()
            ));
        }
        decls
            .iter()
            .zip(arguments)
            .find_map(|(decl, argument)| {
                if matches!(argument, TyArg::Origin(Origin::Unbound, ..)) {
                    return Some(format!(
                        "leaves its compile-time argument `{}` a placeholder (origin_unbound)",
                        decl.name()
                    ));
                }
                nested_placeholder(argument).map(|kind| {
                    format!(
                        "leaves a placeholder ({kind}) nested in its compile-time argument `{}`",
                        decl.name()
                    )
                })
            })
            .map_or(Ok(()), |finding| self.refuse(&finding))
    }

    /// Each of `named` binds the binder of `decls` it names, no binder but
    /// a pack twice, and each value binder without a default is bound to a
    /// value among `arguments`.
    fn verify_named_arguments(
        &self,
        decls: &[ParamDecl],
        arguments: &[TyArg],
        named: &[PayloadParamArg],
    ) -> Result<()> {
        let is_pack = |decl: &ParamDecl| {
            matches!(
                decl,
                ParamDecl::Type { variadic: true, .. } | ParamDecl::Value { variadic: true, .. }
            )
        };
        let named = export_param_args(self.ctx, self.params, named, &[])?;
        let mut supplied = vec![false; decls.len()];
        for index in named
            .iter()
            .filter_map(|argument: &CallParamArg| argument.declaration_index(decls))
        {
            if std::mem::replace(&mut supplied[index], true) && !is_pack(&decls[index]) {
                return self.refuse(&format!(
                    "supplies its compile-time parameter `{}` more than once",
                    decls[index].name()
                ));
            }
        }
        let missing = decls.iter().zip(arguments).find(|(decl, argument)| {
            matches!(
                decl,
                ParamDecl::Value {
                    default: None,
                    callable_default: None,
                    infer_only: false,
                    variadic: false,
                    ..
                }
            ) && decl.is_argument_binder(decls)
                && !argument.is_value()
        });
        missing.map_or(Ok(()), |(decl, _)| {
            self.refuse(&format!(
                "binds no value to its compile-time value parameter `{}`",
                decl.name()
            ))
        })
    }

    /// `operands`, the arguments after a receiver, bind the inputs of
    /// `declaration`, one per input in order, a collector's taken whole at
    /// its slot, and they, the result, and the error slot of a call that
    /// passes one have the types `declared` gives, the result a reference
    /// when `returns_reference`.
    fn verify_declared(
        &self,
        declaration: &FunctionDeclaration,
        operands: &[Value],
        spread: Option<usize>,
        declared: SignedTypes,
        returns_reference: bool,
    ) -> Result<()> {
        self.verify_spread(operands, spread)?;
        if spread.is_some() && declaration.variadic.is_none() {
            return self.refuse("spreads a pack into a callee that collects no positional pack");
        }
        let layout = declaration.call_layout();
        if declaration.variadic.is_some()
            && (spread.is_none() || spread != layout.position(LayoutSlot::Variadic))
        {
            return self.refuse("passes no positional collector at its slot");
        }
        if declaration.kw_variadic.is_some() && operands.len() != layout.len() {
            return self.refuse("passes no keyword collector at its slot");
        }
        let Some(bound) = method_operand_parameters(declaration, operands.len(), spread) else {
            return self.refuse(&format!(
                "passes {} arguments, which do not bind its callee's signature",
                operands.len()
            ));
        };
        let SignedTypes {
            inputs,
            result,
            error,
        } = self.at_owner_instance(operands, &bound, declared)?;
        self.verify_operand_types(operands, &bound, &inputs, &declaration.param_conventions)?;
        self.verify_error_slot(error.as_ref(), "callee")?;
        self.verify_result(returns_reference, &result)
    }

    /// The call is of a value of the function type `contract`: it raises
    /// exactly when that does, its error slot is of the contract's error
    /// type, and its operands and result are the contract's.
    fn verify_contract(&self, contract: &Ty, spread: Option<usize>) -> Result<()> {
        let Some(signature) = contract.callable() else {
            return Ok(());
        };
        if signature.raises != self.operands.error_slot.is_some() {
            return self.refuse(if signature.raises {
                "has no raise flag, but its callable contract raises"
            } else {
                "has a raise flag, but its callable contract does not raise"
            });
        }
        self.verify_error_slot(signature.error.as_ref(), "callable contract")?;
        let operands = &self.operands.arguments;
        self.verify_spread(operands, spread)?;
        let Some(bound) = signature_operand_parameters(signature, operands.len(), spread) else {
            return self.refuse(&format!(
                "passes {} arguments, which do not bind its callable contract",
                operands.len()
            ));
        };
        self.verify_operand_types(operands, &bound, &signature.params, &signature.conventions)?;
        self.verify_contract_reference(signature)?;
        self.verify_result(signature.ref_return.is_some(), &signature.ret)
    }

    /// The reference a call through `signature` returns has the
    /// permission and the origin its `ref` result spells.
    fn verify_contract_reference(&self, signature: &FuncTy) -> Result<()> {
        let (Some(expected), Some(result)) = (signature.ref_return.as_deref(), self.result) else {
            return Ok(());
        };
        let result = self.ty(result)?;
        let Some(reference) = addressed_operand(&result, &signature.ret) else {
            return Ok(());
        };
        if !contract_permits_mutability(expected, reference) {
            return self.refuse(&format!(
                "returns {result}, whose mutability is not its callable contract's"
            ));
        }
        if contract_permits_origin(expected, reference) {
            Ok(())
        } else {
            self.refuse(&format!(
                "returns {result}, whose origin is not its callable contract's"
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
        let found = self.ty(*operand)?;
        let collects = matches!(
            found.kind(),
            TyKind::VariadicPack(_) | TyKind::Tuple(_) | TyKind::RuntimePack(_)
        ) || variadic_list_element(found.kind()).is_some()
            || variadic_pack_owned(found.kind()).is_some();
        if collects {
            Ok(())
        } else {
            self.refuse(&format!("spreads a {found}, not a pack collector"))
        }
    }

    /// Upstream's `verifyCallOperands`: each operand bound to an input has
    /// its type in `inputs`, or is a reference to it where the input's
    /// convention may take one.
    fn verify_operand_types(
        &self,
        operands: &[Value],
        bound: &[Option<usize>],
        inputs: &[Ty],
        conventions: &[Option<ArgConvention>],
    ) -> Result<()> {
        for (index, (operand, input)) in operands.iter().zip(bound).enumerate() {
            let Some((input, expected)) = input.and_then(|input| Some((input, inputs.get(input)?)))
            else {
                continue;
            };
            let found = self.ty(*operand)?;
            let by_value = matches!(
                conventions.get(input).copied().flatten(),
                Some(ArgConvention::Deinit | ArgConvention::Out)
            );
            let value = addressed_operand(&found, expected)
                .filter(|_| !by_value)
                .map_or(&found, |reference| &reference.referent);
            if !self.agree(value, expected)? {
                return self.refuse(&format!(
                    "passes a {found} as argument #{index}, declared {expected}"
                ));
            }
        }
        Ok(())
    }

    /// The slot a raising call writes its error to, the `__error__` input
    /// upstream's `verifyCallOp` compares with the others, holds the error
    /// type `expected` that its `raiser` declares.
    fn verify_error_slot(&self, expected: Option<&Ty>, raiser: &str) -> Result<()> {
        let (Some(slot), Some(expected)) = (self.operands.error_slot, expected) else {
            return Ok(());
        };
        let found = self.error_type(slot)?;
        if self.agree(&found, expected)? {
            return Ok(());
        }
        self.refuse(&format!(
            "writes its error to a slot of {found}, but its {raiser} raises {expected}"
        ))
    }

    /// Upstream's `verifyCallResults`: the call's value is `expected`, or a
    /// reference to it when the callee returns one. A call that passes its
    /// result's storage returns `None` ([`RaiseEdgeInterface`]).
    fn verify_result(&self, returns_reference: bool, expected: &Ty) -> Result<()> {
        let Some(result) = self.result.filter(|_| self.operands.result_slot.is_none()) else {
            return Ok(());
        };
        let found = self.ty(result)?;
        let value = if returns_reference {
            addressed_operand(&found, expected).map(|reference| &reference.referent)
        } else {
            Some(&found)
        };
        if value.map_or(Ok(false), |value| self.agree(value, expected))? {
            return Ok(());
        }
        self.refuse(&format!(
            "returns a {found}, but its callee returns {}{expected}",
            if returns_reference {
                "a reference to "
            } else {
                ""
            }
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
    fn verify_read_receiver(&self, receiver: &Ty, gap: &MethodCallAttr) -> Result<()> {
        if gap.recv_writes || gap.receiver_convention != OptionalConvention::Absent {
            return self.refuse("through a `def(...)` bound takes its receiver `read`");
        }
        if addressed_receiver(receiver)
            .is_some_and(|reference| reference.mutability != Mutability::Immutable)
        {
            return self
                .refuse("through a `def(...)` bound passes a mutable reference as its receiver");
        }
        Ok(())
    }

    /// The type of the error the slot `slot` holds.
    fn error_type(&self, slot: Value) -> Result<Ty> {
        let ty = slot.get_type(self.ctx);
        let error = referent(self.ctx, ty)
            .or_else(|| dyn_cast::<PointerType>(self.ctx, ty).map(|pointer| pointer.element));
        export_type(self.ctx, self.params, error.unwrap_or(ty))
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
    ) -> Result<SignedTypes> {
        let Some((owner, _)) = split_method_symbol(self.callee) else {
            return Ok(declared);
        };
        let inputs = operands
            .iter()
            .zip(bound)
            .filter_map(|(operand, input)| Some((*operand, declared.inputs.get((*input)?)?)));
        let result = self.result.map(|result| (result, &declared.result));
        for (value, expected) in inputs.chain(result) {
            let Some((_, own)) = expected
                .kind()
                .as_non_simd_struct()
                .filter(|(name, _)| *name == owner)
            else {
                continue;
            };
            let found = self.ty(value)?;
            let instance = addressed_operand(&found, expected)
                .map_or(&found, |reference| &reference.referent)
                .kind()
                .as_non_simd_struct()
                .filter(|(name, arguments)| *name == owner && *arguments != own);
            if let Some((decls, arguments)) =
                instance.and_then(|(_, arguments)| self_binders(own, arguments))
            {
                let applied = declared.at_instance(&decls, &arguments);
                return Ok(applied.unwrap_or(declared));
            }
        }
        Ok(declared)
    }
}

/// The types a callee's signature gives its inputs' values, its result, and
/// the error it raises, if it names one.
struct SignedTypes {
    inputs: Vec<Ty>,
    result: Ty,
    error: Option<Ty>,
}

impl SignedTypes {
    fn of(declaration: &FunctionDeclaration) -> Self {
        Self {
            inputs: declaration.value_types(),
            result: declaration.ret_ty.clone(),
            error: declaration.error_ty.clone(),
        }
    }

    /// Each type at the instance of the binders `decls` that `arguments`
    /// close.
    fn at_instance(&self, decls: &[ParamDecl], arguments: &[TyArg]) -> Option<Self> {
        let mut types = self.inputs.clone();
        types.push(self.result.clone());
        types.extend(self.error.clone());
        let mut types = struct_instance_types(decls, arguments, &types)?.into_iter();
        Some(Self {
            inputs: types.by_ref().take(self.inputs.len()).collect(),
            result: types.next()?,
            error: types.next(),
        })
    }
}

/// The calls of a module, judged against `declarations`.
struct CallUses<'a> {
    ctx: &'a Context,
    params: &'a ExportContext,
    declarations: &'a Declarations,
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
        let (Some(call), Some(declaration)) = (
            Call::of(self.ctx, self.params, &op, &callee.symbol),
            self.declarations.function(&callee.symbol),
        ) else {
            return Ok(());
        };
        let (receiver, operands, spread) = call.split_receiver(declaration, &gap.spread)?;
        self.verify_declared_addresses(&call, declaration, receiver, operands, spread)
    }

    /// The operands of a call through a function value are its contract's,
    /// and those of a call the check resolved to a declared `__call__` that
    /// declaration's too.
    fn verify_indirect(&self, op: CallIndirectOp) -> Result<()> {
        let Some(gap) = op.gap(self.ctx) else {
            return Ok(());
        };
        let Some(call) = Call::of(self.ctx, self.params, &op, "an indirect callable") else {
            return Ok(());
        };
        let contract = match gap.instantiated_contract {
            OptionalType::Some(contract) => export_type(self.ctx, self.params, contract)?,
            OptionalType::Absent => match call.operands.leading {
                Some(callee) => call.ty(callee)?,
                None => return Ok(()),
            },
        };
        let spread = spread_position(&gap.spread);
        self.verify_contract_addresses(&call, &contract, spread)?;
        let Some(declaration) =
            name_of(&gap.resolved).and_then(|target| self.declarations.function(&target))
        else {
            return Ok(());
        };
        let operands = &call.operands.arguments;
        call.verify_declared(
            declaration,
            operands,
            spread,
            SignedTypes::of(declaration),
            declaration.returns_reference,
        )?;
        self.verify_declared_addresses(&call, declaration, None, operands, spread)
    }

    /// A witness names a requirement its trait, or one that refines,
    /// declares, and is typed by the signature that requirement declares.
    fn verify_witness(&self, op: CallParamOp) -> Result<()> {
        let (Some(callee), Some(gap)) = (op.callee(self.ctx), op.gap(self.ctx)) else {
            return Ok(());
        };
        let Some(call) = Call::of(self.ctx, self.params, &op, &callee.witness_name) else {
            return Ok(());
        };
        let GetWitness {
            trait_name,
            requirement,
            ..
        } = callee.export(self.ctx, self.params)?;
        let Some(requirement) = self
            .declarations
            .witness_requirement(&trait_name, &requirement)
        else {
            return call.refuse(&format!("names no requirement of the trait `{trait_name}`"));
        };
        let (signature, _) = import_declaration(self.ctx, &requirement_declaration(requirement))?;
        if signature.func_type_generator != callee.signature {
            return call.refuse(&format!(
                "is typed {}, but the requirement of `{trait_name}` declares {}",
                callee.signature.disp(self.ctx),
                signature.func_type_generator.disp(self.ctx)
            ));
        }
        if spread_position(&gap.spread).is_some() {
            return Ok(());
        }
        self.verify_requirement_addresses(&call, requirement, call.operands.leading)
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
        let Some(call) = Call::of(self.ctx, self.params, &op, target) else {
            return Ok(());
        };
        let Some(leading) = call.operands.leading else {
            return Ok(());
        };
        if let Some(declaration) = self.declarations.function(target) {
            return self.verify_declared_method(&call, declaration, leading, &gap);
        }
        let receiver = call.ty(leading)?;
        let spread = spread_position(&gap.spread);
        if gap.method == "__call__" && callable_bound_requirement(&receiver, target).is_some() {
            let Some(contract) = callable_contract_ty(receiver_value_ty(&receiver)) else {
                return Ok(());
            };
            let arguments = export_ty_args(self.ctx, self.params, &gap.instantiated_args)?;
            let instantiated = instantiate_generic_callable_contract(contract, &arguments).ok();
            return self.verify_contract_addresses(
                &call,
                instantiated.as_ref().unwrap_or(contract),
                spread,
            );
        }
        if let Some(contract) =
            inflated_bound_contract(&receiver, &gap.method, target, self.declarations)
        {
            return self.verify_inflated(&call, &contract, &receiver, &gap);
        }
        let refined = match &gap.refined_bound {
            OptionalBound::Some(bound) => Some(bound.traits.as_slice()),
            OptionalBound::Absent => None,
        };
        let requirement = self
            .declarations
            .call_requirement(target, Some(&receiver), refined);
        match requirement {
            Some(requirement) if spread.is_none() => {
                self.verify_requirement_addresses(&call, requirement, Some(leading))
            }
            _ => Ok(()),
        }
    }

    /// The method call `call`, resolved to the function `declaration`
    /// declares, is held to that declaration, as a `kgen.call` is to its
    /// callee's signature.
    fn verify_declared_method(
        &self,
        call: &Call<'_>,
        declaration: &FunctionDeclaration,
        receiver: Value,
        gap: &MethodCallAttr,
    ) -> Result<()> {
        let convention = gap.receiver_convention.export()?;
        let owned = |convention| Some(convention).filter(|held| owned_convention(*held));
        if declaration.has_receiver && owned(convention) != owned(declaration.receiver_convention) {
            return call.refuse("takes its receiver by a convention unlike its callee's");
        }
        let adapted = gap.result_adapter != PayloadResultAdapter::Absent;
        if declaration.returns_reference != (gap.refresult || adapted) {
            return call.refuse(if declaration.returns_reference {
                "returns a value, but its callee returns a reference"
            } else {
                "returns a reference, but its callee returns a value"
            });
        }
        let decls = method_decls(self.ctx, self.params, gap)?;
        if decls != declaration.param_decls {
            return call.refuse("carries compile-time parameters unlike its callee's");
        }
        let arguments = export_ty_args(self.ctx, self.params, &gap.instantiated_args)?;
        call.verify_application(&decls, &arguments)?;
        call.verify_named_arguments(&decls, &arguments, &gap.param_args)?;
        let spread = spread_position(&gap.spread);
        let operands = &call.operands.arguments;
        call.verify_declared(
            declaration,
            operands,
            spread,
            SignedTypes::of(declaration),
            gap.refresult,
        )?;
        self.verify_declared_addresses(call, declaration, Some(receiver), operands, spread)
    }

    /// The `__call__` of a function's inflated type binds `contract`, its
    /// callee's signature. It keeps the compile-time parameters of the
    /// bound it was selected through, which apply the callee's by position,
    /// and a callee raising nothing answers a raising bound.
    fn verify_inflated(
        &self,
        call: &Call<'_>,
        contract: &Ty,
        receiver: &Ty,
        gap: &MethodCallAttr,
    ) -> Result<()> {
        call.verify_read_receiver(receiver, gap)?;
        let decls = method_decls(self.ctx, self.params, gap)?;
        let arguments = export_ty_args(self.ctx, self.params, &gap.instantiated_args)?;
        let instantiated = if matches!(contract.kind(), TyKind::GenericFunc(_)) {
            if arguments.is_empty() {
                contract.clone()
            } else {
                call.verify_named_arguments(&decls, &arguments, &gap.param_args)?;
                match instantiate_generic_callable_contract(contract, &arguments) {
                    Ok(instantiated) => instantiated,
                    Err(reason) => {
                        return call.refuse(&format!(
                            "does not instantiate its inflated callee: {reason}"
                        ));
                    }
                }
            }
        } else if decls.is_empty() && arguments.is_empty() && gap.param_args.is_empty() {
            contract.clone()
        } else {
            return call.refuse(
                "through a monomorphic inflated callee carries compile-time parameter metadata",
            );
        };
        let error = call
            .operands
            .error_slot
            .map(|slot| call.error_type(slot))
            .transpose()?;
        let mut raising = instantiated;
        if let Some(error) = error {
            raising.update(|kind| {
                if let Some(signature) = kind.callable_mut()
                    && !signature.raises
                {
                    signature.raises = true;
                    signature.error = Some(error);
                }
            });
        }
        let spread = spread_position(&gap.spread);
        call.verify_contract(&raising, spread)?;
        self.verify_contract_addresses(call, &raising, spread)
    }

    /// Each of `operands`, and the `receiver`, is a reference exactly where
    /// `declaration` takes it by address, as upstream's call passes a
    /// `!lit.ref` wherever its callee's signature takes one.
    fn verify_declared_addresses(
        &self,
        call: &Call<'_>,
        declaration: &FunctionDeclaration,
        receiver: Option<Value>,
        operands: &[Value],
        spread: Option<usize>,
    ) -> Result<()> {
        if let Some(receiver) = receiver.filter(|_| declaration.has_receiver) {
            let found = call.ty(receiver)?;
            if addressed_receiver(&found).is_none()
                && by_address_receiver(declaration, &found, self.declarations).is_some()
            {
                return call.refuse(&format!(
                    "receives its receiver by address, but is passed a {found} value"
                ));
            }
        }
        let bound = method_operand_parameters(declaration, operands.len(), spread);
        for (index, (operand, input)) in
            operands.iter().zip(bound.into_iter().flatten()).enumerate()
        {
            let Some((input, expected)) =
                input.and_then(|input| Some((input, declaration.value_ty(input)?)))
            else {
                continue;
            };
            let found = call.ty(*operand)?;
            let address = by_address_parameter(declaration, self.declarations, input).is_some();
            let convention = declaration.param_conventions.get(input).copied().flatten();
            self.verify_address(call, index, &found, expected, address, convention)?;
        }
        Ok(())
    }

    /// Each argument of a call through the function type `contract` is a
    /// reference exactly where the contract takes it by address.
    fn verify_contract_addresses(
        &self,
        call: &Call<'_>,
        contract: &Ty,
        spread: Option<usize>,
    ) -> Result<()> {
        let Some(signature) = contract.callable() else {
            return Ok(());
        };
        let operands = &call.operands.arguments;
        let (Some(bound), Some(addressed)) = (
            signature_operand_parameters(signature, operands.len(), spread),
            signature_by_address_operands(signature, operands.len(), spread, self.declarations),
        ) else {
            return Ok(());
        };
        for (index, ((operand, input), address)) in
            operands.iter().zip(bound).zip(addressed).enumerate()
        {
            let Some((input, expected)) =
                input.and_then(|input| Some((input, signature.params.get(input)?)))
            else {
                continue;
            };
            let found = call.ty(*operand)?;
            let convention = signature.conventions.get(input).copied().flatten();
            self.verify_address(call, index, &found, expected, address.is_some(), convention)?;
        }
        Ok(())
    }

    /// The receiver and each argument of a call through a trait bound are
    /// references where `requirement` takes them by address. A requirement
    /// spells its parameters over `Self`, so the operand's own type says
    /// whether it is register-passable.
    fn verify_requirement_addresses(
        &self,
        call: &Call<'_>,
        requirement: &TraitRequirement,
        receiver: Option<Value>,
    ) -> Result<()> {
        if let Some(receiver) = receiver {
            let found = call.ty(receiver)?;
            if addressed_receiver(&found).is_none()
                && requirement_by_address_receiver(requirement, &found, self.declarations).is_some()
            {
                return call.refuse(&format!(
                    "receives its receiver by address, but is passed a {found} value"
                ));
            }
        }
        let operands = &call.operands.arguments;
        let Some(bound) = requirement_operand_parameters(requirement, operands.len()) else {
            return call.refuse("passes arguments that do not bind its requirement");
        };
        for (index, (operand, input)) in operands.iter().zip(bound).enumerate() {
            let Some((input, expected)) =
                input.and_then(|input| Some((input, requirement.param_types.get(input)?)))
            else {
                continue;
            };
            let found = call.ty(*operand)?;
            if addressed_operand(&found, expected).is_none()
                && requirement_by_address_parameter(requirement, input, &found, self.declarations)
                    .is_some()
            {
                return call.refuse(&format!(
                    "receives argument #{index} by address, but is passed a {found} value"
                ));
            }
        }
        Ok(())
    }

    /// Argument `index`, of type `found` at an input of type `expected`, is
    /// a reference where the input is received by address. One a `var`
    /// input takes is a value, unless upstream's `LowerArgConventions`
    /// keeps it in memory ([`owned_in_memory`]).
    fn verify_address(
        &self,
        call: &Call<'_>,
        index: usize,
        found: &Ty,
        expected: &Ty,
        address: bool,
        convention: Option<ArgConvention>,
    ) -> Result<()> {
        let reference: Option<&RefTy> = addressed_operand(found, expected);
        if address && reference.is_none() {
            return call.refuse(&format!(
                "receives argument #{index} by address, but is passed a {found} value"
            ));
        }
        if convention == Some(ArgConvention::Var)
            && reference.is_some()
            && !call.agree(found, expected)?
            && !owned_in_memory(expected, self.declarations)
        {
            return call.refuse(&format!(
                "receives argument #{index} by value, but is passed a {found}"
            ));
        }
        Ok(())
    }
}

/// The declaration a callee named `symbol` and typed by the
/// `!kgen.generator` `signature` stands for, as far as its signature says:
/// it takes a receiver when its first input is `self: Self`.
fn signed_declaration(
    ctx: &Context,
    params: &ExportContext,
    symbol: &str,
    signature: TypeHandle,
) -> Result<FunctionDeclaration> {
    let method = takes_receiver(ctx, params, signature)?;
    let none = import_generator(ctx, &[], NoneType::get(ctx).into())?;
    let extra = FnDeclAttr {
        method,
        synthesized: false,
        enclosing: OptionalName::Absent,
        region_binders: none,
    };
    let signature = Signature {
        symbol: symbol.to_string(),
        func_type_generator: signature,
        inline: mojito_checked::declaration::InlineLevel::default(),
    };
    export_declaration(ctx, params, &signature, &extra)
}

/// Whether the first input of the function `signature` signs is a
/// receiver: named `self`, and typed `Self` or, a `ref self`'s, a
/// reference to it.
fn takes_receiver(ctx: &Context, params: &ExportContext, signature: TypeHandle) -> Result<bool> {
    let func = signature_func(ctx, signature)?;
    if func
        .args
        .pogs
        .first()
        .is_none_or(|pog| pog.name != RECEIVER)
    {
        return Ok(false);
    }
    let input = dyn_cast::<FunctionType>(ctx, func.values)
        .and_then(|values| values.arg_types().first().copied());
    input.map_or(Ok(false), |input| {
        export_type(ctx, params, input)
            .map(|input| matches!(receiver_value_ty(&input).kind(), TyKind::SelfType))
    })
}

/// The compile-time parameters the method call of `gap` carries.
fn method_decls(
    ctx: &Context,
    params: &ExportContext,
    gap: &MethodCallAttr,
) -> Result<Vec<ParamDecl>> {
    dyn_cast::<GeneratorType>(ctx, gap.param_decls).map_or_else(
        || Ok(Vec::new()),
        |generator| export_generator(ctx, params, &generator),
    )
}

/// The binders the arguments `own` of a struct's own `Self` type name,
/// beside the arguments an instance passes each; `None` when `own` is no
/// `Self` type. An origin, which no compared type reads, has none.
///
/// A signature spells only its struct's name and those arguments, so each
/// binder is rebuilt from the reference that names it, by whose identity
/// alone it is replaced.
fn self_binders(own: &[TyArg], instance: &[TyArg]) -> Option<(Vec<ParamDecl>, Vec<TyArg>)> {
    let closed = |arguments: &[TyArg]| -> Vec<TyArg> {
        arguments
            .iter()
            .filter(|argument| !matches!(argument, TyArg::Origin(..)))
            .cloned()
            .collect()
    };
    let (own, instance) = (closed(own), closed(instance));
    if own.len() != instance.len() {
        return None;
    }
    let decls = own
        .iter()
        .map(|argument| match argument {
            TyArg::Ty(ty) => match ty.kind() {
                TyKind::Param { binder, .. } => Some(ParamDecl::Type {
                    id: binder.id.clone(),
                    name: binder.name.to_string(),
                    bounds: Vec::new(),
                    trait_param: None,
                    callable_bound: None,
                    default: None,
                    infer_only: false,
                    keyword_only: false,
                    variadic: binder.name.starts_with('*'),
                    constraints: Vec::new(),
                }),
                _ => None,
            },
            TyArg::Val(value) => value.as_decl_ref().map(|binder| ParamDecl::Value {
                id: binder.id.clone(),
                name: binder.name.to_string(),
                ty: Ty::int(),
                default: None,
                callable_default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            }),
            TyArg::Origin(..) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some((decls, instance))
}

/// Each default the module's functions and requirements declare constructs
/// its value through the `__init__` its check selected, never through the
/// struct's name.
fn verify_defaults(declarations: &Declarations) -> Result<()> {
    let functions = declarations
        .functions
        .iter()
        .map(|function| (function.lowered_name.as_str(), &function.defaults));
    let requirements = declarations
        .traits
        .iter()
        .flat_map(|declaration| &declaration.requirements)
        .map(|requirement| (requirement.dispatch.as_str(), &requirement.defaults));
    for (name, defaults) in functions.chain(requirements) {
        for default in defaults.iter().flatten() {
            let mut constant = default;
            while let CheckedConst::Construct { target, arg, .. } = constant {
                if declarations.structure(target).is_some() {
                    return verify_err_noloc!(
                        "a default of `{name}` constructs by the struct's name `{target}`, not the `__init__` its check selected"
                    );
                }
                constant = arg;
            }
        }
    }
    Ok(())
}
