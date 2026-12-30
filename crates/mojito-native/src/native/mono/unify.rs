//! Argument binding into `Bindings`: a call's record and a struct
//! instance's arguments bind the binders they name, defaults fill the
//! rest, and the bound instance arguments name the instance. No binder is
//! inferred from an operand or result type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::instantiation::{default_literal, materialize_nested_literals};
use mojito_dialect::kgen::declared_params::{
    DeclaredParam, DeclaredParams, is_removed, type_arguments,
};
use mojito_dialect::kgen::param::PayloadNode;
use mojito_dialect::kgen::param::conversion::bool_at;
use mojito_dialect::kgen::param::domain::int_literal_slot;
use mojito_dialect::kgen::param::list::{elements, known_types, type_list};
use mojito_dialect::kgen::param::value::int_literal;
use mojito_dialect::kgen::parameter_replacer::is_pack_value;
use mojito_dialect::kgen::pog::{
    CallableDefaultKey, CallableDefaultPayload, DeclExtra, PogDefault,
};
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::kgen::utils::is_elaborated_parametric;
use mojito_dialect::lit::application::application;
use mojito_dialect::mangling::instance_symbol;
use mojito_dialect::mojito::InferType;
use std::cell::Ref;

/// The arguments `bindings` give each of `params`, parameters of `target`.
pub(super) fn ordered_arguments(
    ctx: &Context,
    params: &DeclaredParams<'_>,
    bindings: &Bindings,
    target: &str,
) -> Result<Vec<PayloadTyArg>, MonoError> {
    params
        .params()
        .iter()
        .map(|param| bound_solution(ctx, param, bindings, target))
        .collect()
}

/// The argument an elaborated instance of a struct holds for its parameter
/// `param` ([`DeclaredParams::instance_params`]) under `bindings`: an origin's
/// `mut=` parameter no binding decides is erased
/// ([`PayloadValue::RemovedArg`]), as upstream's generator spells a parameter
/// it does not bind, and any other is its [`bound_solution`].
pub(super) fn owner_solution(
    ctx: &Context,
    param: &DeclaredParam<'_>,
    bindings: &Bindings,
    target: &str,
) -> Result<PayloadTyArg, MonoError> {
    if param.is_mutability && !bindings.values.contains_key(&param.reference()) {
        return Ok(removed_argument(ctx));
    }
    bound_solution(ctx, param, bindings, target)
}

/// The argument `bindings` give the parameter `param` of `target`.
pub(super) fn bound_solution(
    ctx: &Context,
    param: &DeclaredParam<'_>,
    bindings: &Bindings,
    target: &str,
) -> Result<PayloadTyArg, MonoError> {
    match param.decl {
        DeclExtra::Type { .. } => bindings
            .types
            .get(&param.reference())
            .copied()
            .map(PayloadTyArg::Ty),
        // A pack's visible parameter is always its zero-sized list struct.
        DeclExtra::Value { .. } => bindings
            .values
            .get(&param.reference())
            .map(|value| declared_value(ctx, param, *value))
            .or_else(|| elaborated_constant(ctx, param.pack_value(ctx)?))
            .map(PayloadTyArg::Val),
        DeclExtra::Origin { .. } => None,
    }
    .ok_or_else(|| unresolved(param, target))
}

/// The instance type of the struct `template` under `bindings`, named as
/// [`close_type`] names an application of it: a bound pack spells its
/// elements one by one for a struct that binds its pack elementwise
/// (`Tuple`), and as one list for any other. `params` is the struct's whole
/// declared list, whose [`DeclaredParams::instance_params`] the instance holds.
pub(super) fn owner_instance_ty(
    ctx: &Context,
    template: &str,
    params: &DeclaredParams<'_>,
    bindings: &Bindings,
) -> Result<TypeHandle, MonoError> {
    let elementwise = mojito_dialect::library_names::binds_pack_elementwise(template);
    let mut arguments = Vec::new();
    for param in params.instance_params() {
        match owner_solution(ctx, param, bindings, template)? {
            PayloadTyArg::Ty(pack)
                if param.is_type_pack()
                    && let Some(elements) = pack_elements(ctx, pack) =>
            {
                if elementwise {
                    arguments.extend(elements.into_iter().map(PayloadTyArg::Ty));
                } else {
                    let list = elaborated_argument(ctx, type_list(ctx, &elements))
                        .ok_or_else(|| unresolved(param, template))?;
                    arguments.push(PayloadTyArg::Val(list));
                }
            }
            // An elementwise struct spells its pack's elements alone.
            argument if elementwise && is_pack_value(ctx, &argument) => {}
            argument => arguments.push(argument),
        }
    }
    let name = instance_symbol(ctx, template, &arguments);
    Ok(application(ctx, &name, arguments))
}

/// Bind each parameter of `params` that `bindings` leave unbound to its
/// default, a pack's visible parameter to its pack's value. An erased
/// parameter, and one in `removed` that the callee's generator removed, takes
/// none: upstream's call passes `_REMOVED_ARG`, so nothing evaluates its
/// default (`_constraint: NoneType = _c[dtype]()`).
pub(super) fn apply_defaults(
    ctx: &Context,
    params: &DeclaredParams<'_>,
    removed: &[ParamId],
    bindings: &mut Bindings,
) -> Result<(), MonoError> {
    for param in params.params() {
        let binder = param.reference();
        if bindings.removed.contains(&binder) || removed.contains(&binder.id) {
            continue;
        }
        match &param.pog.default {
            PogDefault::Type(default) if !bindings.types.contains_key(&binder) => {
                let default = close_type(ctx, *default, bindings)?;
                bindings.types.insert(binder, default);
            }
            PogDefault::Value(default) if !bindings.values.contains_key(&binder) => {
                // A literal default binds at its declared type, as a supplied
                // argument's constant register reads.
                let closed = closed_argument(ctx, *default, bindings)?;
                let narrowed = match ParamAttr(closed).value(ctx) {
                    Some(PayloadValue::IntLiteral(digits))
                        if int_literal_slot(ctx, param.input).is_none() =>
                    {
                        int_literal(digits)
                            .ok()
                            .and_then(|literal| literal.to_i64())
                    }
                    _ => None,
                };
                let bound = narrowed
                    .and_then(|value| elaborated_constant(ctx, PayloadValue::Int(value)))
                    .unwrap_or(closed);
                bindings.values.insert(binder, bound);
            }
            PogDefault::Callable(default) if !bindings.values.contains_key(&binder) => {
                if let Some(callable) = resolve_callable_default(ctx, *default, bindings)? {
                    bindings.values.insert(binder, callable);
                }
            }
            _ => {}
        }
    }
    bind_pack_values(ctx, params, bindings);
    Ok(())
}

/// Bind each pack's visible parameter among `params` whose list `bindings`
/// bind to its zero-sized `ParameterList` or `TypeList`, which that parameter
/// always holds, whatever its list.
pub(super) fn bind_pack_values(
    ctx: &Context,
    params: &DeclaredParams<'_>,
    bindings: &mut Bindings,
) {
    for param in params.params() {
        if let Some(list) = param.pack_list(ctx)
            && let Ok(list) = list.reference()
            && bindings.values.contains_key(&list)
            && !bindings.values.contains_key(&param.reference())
        {
            bind_pack_value(ctx, param, bindings);
        }
    }
}

/// Bind the pack's visible parameter `param` to the value it always has. Any
/// other parameter is left.
pub(super) fn bind_pack_value(ctx: &Context, param: &DeclaredParam<'_>, bindings: &mut Bindings) {
    if let Some(value) = param
        .pack_value(ctx)
        .and_then(|value| elaborated_constant(ctx, value))
    {
        bindings.values.insert(param.reference(), value);
    }
}

/// Bind the parameters `params` of a struct to the arguments an application
/// of it holds, each origin's `mut=` parameter among them
/// ([`bind_mutability_args`], [`bind_ty_args`]).
pub(super) fn bind_application(
    ctx: &Context,
    params: &DeclaredParams<'_>,
    arguments: &[PayloadTyArg],
    bindings: &mut Bindings,
) -> Result<(), String> {
    bind_mutability_args(ctx, params, arguments, bindings);
    bind_ty_args(
        ctx,
        &params.argument_view(),
        &params.view(arguments),
        bindings,
    )
}

/// Bind the parameters `params` to the arguments `args`, position by position.
pub(super) fn bind_ty_args(
    ctx: &Context,
    params: &DeclaredParams<'_>,
    args: &[PayloadTyArg],
    bindings: &mut Bindings,
) -> Result<(), String> {
    let wrong_kind = |param: &DeclaredParam<'_>| {
        format!(
            "argument for `{}` has the wrong parameter kind",
            param.pog.name
        )
    };
    let sole = params.sole_type_pack(ctx);
    // A struct keyed on its lone pack applied element by element
    // (`Row[Int, Bool]`) binds the pack to every element.
    if let Some(param) = sole
        && !args.iter().any(|argument| is_pack_value(ctx, argument))
        && !matches!(args, [PayloadTyArg::Val(_)])
        && !matches!(args, [PayloadTyArg::Ty(pack)] if pack_elements(ctx, *pack).is_some())
    {
        let spelled: Vec<_> = args
            .iter()
            .filter(|argument| !matches!(argument, PayloadTyArg::Origin { .. }))
            .cloned()
            .collect();
        let elements = type_arguments(&spelled).ok_or_else(|| wrong_kind(param))?;
        bind_pack(ctx, &param.reference(), &elements, bindings);
        if let [_, visible] = params.params() {
            bind_pack_value(ctx, visible, bindings);
        }
        return Ok(());
    }
    // A sole pack bound whole beside no visible parameter's argument.
    if let (Some(param), [_, visible], [argument]) = (sole, params.params(), args) {
        let visible = visible
            .pack_value(ctx)
            .and_then(|value| elaborated_constant(ctx, value))
            .map(PayloadTyArg::Val)
            .ok_or_else(|| wrong_kind(param))?;
        return bind_ty_args(ctx, params, &[argument.clone(), visible], bindings);
    }
    for (param, arg) in params.aligned(args) {
        match (param.decl, arg) {
            // An erased argument binds nothing: its parameter is one the
            // instance's identity does not hold.
            (_, arg) if is_removed(ctx, arg) => bindings.removed.push(param.reference()),
            // A pack bound whole: its element tuple, or the runtime pack a
            // forwarding application spells.
            (_, PayloadTyArg::Val(list)) if param.is_type_pack() => {
                let Some(types) = known_types(ctx, *list, None) else {
                    let held = elements(ctx, *list, None).ok().flatten();
                    let other = held.and_then(|elements| {
                        elements
                            .into_iter()
                            .find(|element| type_value(ctx, *element).is_none())
                    });
                    return Err(other.map_or_else(
                        || wrong_kind(param),
                        |other| {
                            format!(
                                "element `{}` of the pack `{}` is not a type",
                                source(ctx, other),
                                param.pog.name
                            )
                        },
                    ));
                };
                bind_pack(ctx, &param.reference(), &types, bindings);
            }
            (_, PayloadTyArg::Ty(pack))
                if param.is_type_pack()
                    && let Some(elements) = pack_elements(ctx, *pack) =>
            {
                bind_pack(ctx, &param.reference(), &elements, bindings);
            }
            (DeclExtra::Type { .. }, PayloadTyArg::Ty(ty)) => {
                bind_type(ctx, &param.reference(), *ty, bindings)?;
            }
            (DeclExtra::Value { .. }, PayloadTyArg::Val(value)) => {
                let value = declared_value(ctx, param, *value);
                bind_value(ctx, &param.reference(), value, bindings)?;
            }
            (_, PayloadTyArg::Origin { .. }) => {}
            _ => return Err(wrong_kind(param)),
        }
    }
    Ok(())
}

/// The `!kgen.generator` `handle` is, whose inputs [`DeclaredParams`] reads.
pub(super) fn generator(
    ctx: &Context,
    handle: TypeHandle,
) -> Result<Ref<'_, GeneratorType>, MonoError> {
    dyn_cast::<GeneratorType>(ctx, handle).ok_or_else(|| MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: format!("`{}` declares no parameter list", source(ctx, handle)),
    })
}

/// Bind the type pack `binder` to `elements`: as the runtime pack every
/// spelling of the pack substitutes to, and as the element tuple the
/// parameter expressions over it (`Ts[i]`, the pack's length) fold under.
pub(super) fn bind_pack(
    ctx: &Context,
    binder: &ParamRef,
    elements: &[TypeHandle],
    bindings: &mut Bindings,
) {
    // An element spelled as a literal type (`(1, "a")` is typed over
    // `IntLiteral`) is stored materialized, and names the instance so.
    let elements: Vec<TypeHandle> = elements
        .iter()
        .map(|element| default_literal(ctx, *element))
        .collect();
    let list = elements.iter().copied().map(PayloadValue::Type).collect();
    if let Some(list) = elaborated_constant(ctx, PayloadValue::Tuple(list)) {
        bindings.values.insert(binder.clone(), list);
    }
    bindings
        .types
        .insert(binder.clone(), RuntimePackType::get(ctx, elements).into());
}

/// Bind the type binder `binder` to `ty`, unless `bindings` already bind
/// it: a binder has one source, the call's record or the struct instance's
/// arguments, and the first binding stands, as upstream substitutes each
/// parameter once. A symbolic solution is no binding.
pub(super) fn bind_type(
    ctx: &Context,
    binder: &ParamRef,
    ty: TypeHandle,
    bindings: &mut Bindings,
) -> Result<(), String> {
    if is_elaborated_parametric(ctx, ty) {
        return Err(format!(
            "solution for `{}` is not concrete: `{}`",
            binder.name,
            source(ctx, ty)
        ));
    }
    // Solutions join instance identity: erase capture-set spellings so the
    // `capturing[origin@N]` variants of one contract are one instance, and
    // store a literal-typed element materialized. A top-level literal is the
    // record's own spelling and stays.
    bindings
        .types
        .entry(binder.clone())
        .or_insert_with(|| materialize_nested_literals(ctx, type_facts::erase_captures(ctx, ty)));
    Ok(())
}

/// `value` at the type the value parameter `param` declares: a `Bool` bound to
/// a raw `!kgen.scalar<bool>` parameter (a `ref` argument's `x_is_mut`) is its
/// storage ([`bool_at`]), so every call keys the instance alike.
pub(super) fn declared_value(
    ctx: &Context,
    param: &DeclaredParam<'_>,
    value: ParamKey,
) -> ParamKey {
    bool_at(ctx, value, param.value_type(ctx)).unwrap_or(value)
}

/// Bind the value binder `binder` to `value`, unless `bindings` already bind
/// it; an erased earlier binding ([`PayloadValue::RemovedArg`]) names no
/// value, as upstream's `_REMOVED_ARG` keys nothing, so a value replaces it
/// and never yields to it.
pub(super) fn bind_value(
    ctx: &Context,
    binder: &ParamRef,
    value: ParamKey,
    bindings: &mut Bindings,
) -> Result<(), String> {
    // A closed application keys the instance unevaluated
    // ([`closed_argument`]).
    let binding = (ParamAttr(value).value(ctx).is_some()
        || symbolic::is_closed_residual(ctx, value))
    .then(|| elaborated_argument(ctx, value))
    .flatten()
    .ok_or_else(|| format!("solution for `{}` is not constant", binder.name))?;
    let erased = |value: ParamKey| is_removed(ctx, &PayloadTyArg::Val(value));
    match bindings.values.get(binder) {
        Some(_) if erased(binding) => {}
        Some(bound) if !erased(*bound) => {}
        _ => {
            bindings.values.insert(binder.clone(), binding);
        }
    }
    Ok(())
}

/// The elements of the runtime pack `ty`; `None` for any other type.
pub(super) fn pack_elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    dyn_cast::<RuntimePackType>(ctx, ty).map(|pack| pack.0.clone())
}

/// The argument of a parameter the instance's identity does not hold,
/// upstream's `_REMOVED_ARG`.
pub(super) fn removed_argument(ctx: &Context) -> PayloadTyArg {
    let placeholder =
        ParamAttr::constant(ctx, InferType::get(ctx).into(), PayloadValue::RemovedArg);
    PayloadTyArg::Val(placeholder.0)
}

/// Bind each origin's `mut=` parameter of `params`, a struct's whole declared
/// list, to the value its instance's `arguments` hold for it, where they
/// decide one: a member's types read it beside the origin, as the
/// instance's other value arguments ([`bind_ty_args`]).
fn bind_mutability_args(
    ctx: &Context,
    params: &DeclaredParams<'_>,
    arguments: &[PayloadTyArg],
    bindings: &mut Bindings,
) {
    if arguments.len() != params.params().len() {
        return;
    }
    for (param, argument) in params.params().iter().zip(arguments) {
        let PayloadTyArg::Val(value) = argument else {
            continue;
        };
        if !param.is_mutability {
            continue;
        }
        // An erased slot leaves the parameter unbound, as an erased
        // instance's `_REMOVED_ARG` leaves any parameter; so does an
        // undecided one, which [`owner_solution`] erases from the
        // instance.
        let binder = param.reference();
        if is_removed(ctx, argument) || param.leaves_open(ctx, argument) {
            if !bindings.values.contains_key(&binder) && !bindings.removed.contains(&binder) {
                bindings.removed.push(binder);
            }
        } else if ParamAttr(*value).value(ctx).is_some()
            && let Some(binding) = elaborated_argument(ctx, *value)
        {
            bindings.values.insert(binder, binding);
        }
    }
}

/// The type the element `element` of a list is, closed or not; `None` for a
/// value.
fn type_value(ctx: &Context, element: ParamKey) -> Option<TypeHandle> {
    match &element.get(ctx).node {
        PayloadNode::Constant(PayloadValue::Type(ty)) | PayloadNode::TypeShape(ty) => Some(*ty),
        _ => None,
    }
}

/// The failure of an instance whose parameter `param` no binding resolves.
fn unresolved(param: &DeclaredParam<'_>, target: &str) -> MonoError {
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: Some(target.to_string()),
        construct: format!(
            "monomorphization cannot resolve parameter `{}`",
            param.pog.name
        ),
    }
}

/// The callable a callable parameter's default names under `bindings`: a
/// function symbol, an earlier callable parameter's binding, or the arm a
/// compile-time condition selects. `None` leaves the slot unresolved.
fn resolve_callable_default(
    ctx: &Context,
    default: CallableDefaultKey,
    bindings: &Bindings,
) -> Result<Option<ParamKey>, MonoError> {
    match default.get(ctx) {
        // A specialization's arguments may read an earlier parameter
        // (`twice[k]`), which closes under the instance's bindings.
        CallableDefaultPayload::Symbol { symbol, arguments } => {
            let arguments = arguments
                .iter()
                .map(|argument| close_argument(ctx, argument, bindings))
                .collect::<Result<_, _>>()?;
            let symbol = symbol.clone();
            let named = PayloadValue::FuncSymbol { symbol, arguments };
            Ok(elaborated_constant(ctx, named))
        }
        CallableDefaultPayload::Parameter(parameter) => Ok(parameter
            .reference()
            .ok()
            .and_then(|parameter| bindings.values.get(&parameter).copied())),
        CallableDefaultPayload::If {
            condition,
            then_value,
            else_value,
        } => match evaluator::evaluate(ctx, *condition, bindings)? {
            PayloadValue::Bool(true) => resolve_callable_default(ctx, *then_value, bindings),
            PayloadValue::Bool(false) => resolve_callable_default(ctx, *else_value, bindings),
            _ => Ok(None),
        },
    }
}
