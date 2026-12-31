//! The contract a call of a generic callable value binds.
//!
//! It is the value's `def[...]` type at the arguments the check solved, as
//! upstream's `#kgen.bind_params` instantiates a generator's signature. The
//! call's op carries it, so the emitter derives it
//! ([`applied_callable_contract`]), and the op's verifier derives it again
//! ([`instantiate_generic_callable_contract`]).

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_symbol::symbol::is_callable_contract_dispatch;

use crate::binder_scopes::nested_application_params;
use crate::call_contract::{bound_callee, inflated_callee};
use crate::kgen::declared_params::{DeclaredParam, DeclaredParams, is_removed};
use crate::kgen::module::KgenModule;
use crate::kgen::parameter_evaluator::{ParameterEvaluator, parameter_references};
use crate::kgen::pog::DeclExtra;
use crate::kgen::types::{FuncType, GeneratorType};
use crate::lit::types::StructType;
use crate::mojito::slot::peeled;
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// The contract a call at `arguments` instantiates of the generic callee
/// of type `callable_ty`.
///
/// It is of the callee's own `def[...]` type, behind any reference, or of its
/// `def[...]` bound. `None` for a callee that is not generic, or a call naming
/// no argument.
pub fn applied_callable_contract(
    ctx: &Context,
    callable_ty: TypeHandle,
    arguments: &[PayloadTyArg],
) -> Option<TypeHandle> {
    if arguments.is_empty() {
        return None;
    }
    let contract = bound_callee(ctx, callable_ty).unwrap_or_else(|| peeled(ctx, callable_ty));
    instantiate_generic_callable_contract(ctx, contract, arguments).ok()
}

/// `arguments`, one for each parameter `generator` declares, bound to them by
/// identity.
///
/// A parameter an argument leaves open, or gives no value, stays unbound.
///
/// # Errors
///
/// Why an argument binds no parameter of its kind.
pub fn argument_bindings(
    ctx: &Context,
    generator: &GeneratorType,
    arguments: &[PayloadTyArg],
) -> Result<ParameterEvaluator<'static>, String> {
    let declared = DeclaredParams::new(ctx, generator);
    let mut evaluator = ParameterEvaluator::new();
    for (param, argument) in declared.params().iter().zip(arguments) {
        if !param.leaves_open(ctx, argument) {
            bind(ctx, param, argument, &mut evaluator)?;
        }
    }
    Ok(evaluator)
}

/// The function type the generic `contract` is at `arguments`, one for each
/// parameter it declares.
///
/// Each parameter is bound by its identity, as `#kgen.bind_params` binds a
/// generator's. The caller's binders the contract or its arguments name
/// (`T._union_case_types[id]`, a `comptime for`'s `$iter`, an enclosing pack
/// `Ts`) stay in the result, and so does a parameter an argument leaves open.
///
/// # Errors
///
/// Why `arguments` instantiate no contract.
pub fn instantiate_generic_callable_contract(
    ctx: &Context,
    contract: TypeHandle,
    arguments: &[PayloadTyArg],
) -> Result<TypeHandle, String> {
    let Some(generator) = dyn_cast::<GeneratorType>(ctx, contract)
        .filter(|generator| isa::<FuncType>(ctx, generator.body))
    else {
        return Err("retained contract is not generic".to_string());
    };
    let declared = DeclaredParams::new(ctx, &generator);
    if declared.params().len() != arguments.len() {
        return Err(format!(
            "{} retained argument(s) for {} declaration(s)",
            arguments.len(),
            declared.params().len()
        ));
    }
    let mut evaluator = ParameterEvaluator::new();
    let mut unbound = Vec::new();
    for (param, argument) in declared.params().iter().zip(arguments) {
        if !param.leaves_open(ctx, argument) && !bind(ctx, param, argument, &mut evaluator)? {
            unbound.push(param);
        }
    }
    let instantiated = evaluator
        .rebound_type(ctx, generator.body)
        .map_err(|error| error.to_string())?;
    let named = parameter_references(ctx, &PayloadTyArg::Ty(instantiated))
        .map_err(|error| error.to_string())?;
    let mut left: Vec<&str> = unbound
        .iter()
        .filter(|param| named.iter().any(|binder| param.is(binder)))
        .map(|param| param.pog.name.trim_start_matches('*'))
        .collect();
    left.sort_unstable();
    if left.is_empty() {
        Ok(instantiated)
    } else {
        Err(format!(
            "dependent index references unsubstituted parameter(s): {}",
            left.join(", ")
        ))
    }
}

/// The signature a call of `method`, resolved to `target`, binds on a
/// receiver of a function's inflated type.
///
/// It is the type's `INFLATED_CALLEE` signature, as its declaration records
/// it, at the receiver's application. Upstream's `#__CALL__#` is the
/// inflated type's `__call__` witness, so a `def(...)` bound's requirement
/// call binds its callee's signature. The arguments of a callee nested in
/// another body lead with the binders in scope where it is declared
/// ([`nested_application_params`]), which the signature names by identity and
/// the application replaces. `None` for any other call, or a receiver whose
/// signature the application does not close.
///
/// # Errors
///
/// As [`KgenModule::callee`].
pub fn inflated_bound_contract(
    ctx: &Context,
    receiver: TypeHandle,
    (method, target): (&str, &str),
    module: &KgenModule,
) -> pliron::result::Result<Option<TypeHandle>> {
    if method != "__call__" || !is_callable_contract_dispatch(target) {
        return Ok(None);
    }
    let Some(((callee, arguments), signature)) =
        inflated_callee(ctx, receiver).zip(inflated_signature(ctx, receiver, module))
    else {
        return Ok(None);
    };
    let nested = nested_application_params(ctx, &callee, module)?;
    Ok(arguments.get(..nested.decls.len()).and_then(|arguments| {
        DeclaredParams::new(ctx, &nested)
            .application(ctx, &callee, arguments)
            .rebound_type(ctx, signature)
    }))
}

/// The type of the `INFLATED_CALLEE` the declaration of the inflated type
/// `receiver` takes, through any references.
fn inflated_signature(
    ctx: &Context,
    receiver: TypeHandle,
    module: &KgenModule,
) -> Option<TypeHandle> {
    let applied = dyn_cast::<StructType>(ctx, peeled(ctx, receiver))?;
    let inflated = module
        .lookup_struct(&applied.symbol)?
        .generator(ctx)
        .filter(|generator| matches!(generator.decls.first(), Some(DeclExtra::Value { .. })))?;
    inflated.inputs.first().copied()
}

/// Bind `param` to `argument` in `evaluator`; whether it has a value there,
/// which one the elaborator removed and a pack whose types are not known do
/// not give it.
fn bind(
    ctx: &Context,
    param: &DeclaredParam<'_>,
    argument: &PayloadTyArg,
    evaluator: &mut ParameterEvaluator<'_>,
) -> Result<bool, String> {
    let (owner, slot) = param.id();
    let retains = |kind: &str, held: &str| {
        Err(format!(
            "{kind} parameter '{}' retains a {held} argument",
            param.pog.name
        ))
    };
    match (param.decl, argument) {
        (DeclExtra::Origin { .. }, PayloadTyArg::Origin(origin)) => {
            evaluator.set_origin_binding(&param.param_id(), *origin);
            Ok(true)
        }
        (DeclExtra::Origin { .. }, _) => retains("origin", "type or value"),
        (_, PayloadTyArg::Origin(_)) => Ok(false),
        (DeclExtra::Type { .. }, PayloadTyArg::Val(_)) if !param.is_variadic() => {
            retains("type", "value")
        }
        (DeclExtra::Value { .. }, PayloadTyArg::Ty(_)) => retains("value", "type"),
        (DeclExtra::Value { .. }, PayloadTyArg::Val(key)) if param.is_variadic() => {
            let bound = !param.is_visible_type_pack(ctx) && !is_removed(ctx, argument);
            if bound {
                evaluator.set_decl_binding(owner, slot, *key);
            }
            Ok(bound)
        }
        _ => Ok(param.bind_open(ctx, argument, evaluator)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_ast::ast::InfixOp;

    use crate::kgen::param::ParamKey;
    use crate::kgen::param_list::Parameter;
    use crate::kgen::types::NoneType;
    use crate::named_types;
    use crate::samples::{applied, binder, function, infix, int, list, read};

    /// `def(Buf[size]) thin`.
    fn takes(ctx: &Context, size: ParamKey) -> TypeHandle {
        let sized = applied(ctx, "Buf", vec![PayloadTyArg::Val(size)]);
        function(ctx, &[sized], NoneType::get(ctx).into())
    }

    /// The `Int` parameter `n` of `owner`.
    fn count(ctx: &Context, owner: &str) -> ParamKey {
        read(ctx, &binder(owner, 0, "n"), named_types::int(ctx))
    }

    /// `def[n: Int](Buf[n + 1]) thin`, its `n` declared by `f`.
    fn generic(ctx: &Context) -> TypeHandle {
        let n = Parameter::of_value(&binder("f", 0, "n"), named_types::int(ctx));
        let size = infix(ctx, InfixOp::Add, count(ctx, "f"), int(ctx, 1));
        list(ctx, [n]).closed_over(ctx, takes(ctx, size))
    }

    #[test]
    fn a_bound_residual_folds_to_its_constant() {
        let ctx = &Context::new();
        let arguments = [PayloadTyArg::Val(int(ctx, 3))];
        let bound = instantiate_generic_callable_contract(ctx, generic(ctx), &arguments)
            .expect("instantiates");
        assert_eq!(bound, takes(ctx, int(ctx, 4)));
    }

    /// A parameter is bound by its identity: an argument naming the caller's
    /// own `n` stays the caller's.
    #[test]
    fn an_argument_naming_the_callers_parameter_of_one_name_stays_open() {
        let ctx = &Context::new();
        let outer = count(ctx, "g");
        let arguments = [PayloadTyArg::Val(outer)];
        let bound = instantiate_generic_callable_contract(ctx, generic(ctx), &arguments)
            .expect("instantiates");
        let size = infix(ctx, InfixOp::Add, outer, int(ctx, 1));
        assert_eq!(bound, takes(ctx, size));
    }

    #[test]
    fn a_contract_binds_one_argument_for_each_parameter() {
        let ctx = &Context::new();
        let contract = generic(ctx);
        assert!(instantiate_generic_callable_contract(ctx, contract, &[]).is_err());
        assert_eq!(applied_callable_contract(ctx, contract, &[]), None);
    }
}
