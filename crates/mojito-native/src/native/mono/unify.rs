//! Argument binding into `Bindings`: a call's record and a struct
//! instance's arguments bind the binders they name, defaults fill the
//! rest, and the bound instance arguments name the instance. No binder is
//! inferred from an operand or result type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::instantiation::{default_literal, materialize_nested_literals};
use mojito_dialect::kgen::declared_params::{is_removed, reads, type_arguments};
use mojito_dialect::kgen::param::conversion::bool_at;
use mojito_dialect::kgen::param::list::{elements, known_types, type_list};
use mojito_dialect::kgen::param::value::int_literal;
use mojito_dialect::kgen::param::{PayloadNode, import_meta};
use mojito_dialect::kgen::parameter_replacer::is_pack_value;
use mojito_dialect::kgen::types::{ParamType, ParamTypeBody};
use mojito_dialect::kgen::utils::is_elaborated_parametric;
use mojito_dialect::lit::application::application;
use mojito_dialect::mangling::instance_symbol;
use mojito_dialect::mojito::InferType;
use mojito_types::types::CallableDefault;

pub(super) fn ordered_arguments(
    ctx: &Context,
    decls: &[ParamDecl],
    bindings: &Bindings,
    target: &str,
) -> Result<Vec<InstanceArg>, MonoError> {
    decls
        .iter()
        .map(|decl| bound_argument(ctx, decl, bindings, target))
        .collect()
}

/// The argument an elaborated instance of a struct declaring `decls` holds
/// for its binder `decl` ([`ParamDecl::instance_binders`]) under
/// `bindings`: an origin's `mut=` binder no binding decides is erased
/// ([`PayloadValue::RemovedArg`]), as upstream's generator spells a parameter
/// it does not bind, and any other is its [`bound_solution`].
pub(super) fn owner_solution(
    ctx: &Context,
    decl: &ParamDecl,
    decls: &[ParamDecl],
    bindings: &Bindings,
    target: &str,
) -> Result<PayloadTyArg, MonoError> {
    if decl.is_origin_mutability_binder(decls) && !bindings.values.contains_key(&decl.binder()) {
        return Ok(removed_argument(ctx));
    }
    bound_solution(ctx, decl, bindings, target)
}

/// [`owner_solution`] as an instance's key holds it.
pub(super) fn owner_argument(
    ctx: &Context,
    decl: &ParamDecl,
    decls: &[ParamDecl],
    bindings: &Bindings,
    target: &str,
) -> Result<InstanceArg, MonoError> {
    owner_solution(ctx, decl, decls, bindings, target)
        .and_then(|solution| bindings.instance_argument(ctx, &solution))
}

/// The argument `bindings` give the parameter `decl` of `target`.
pub(super) fn bound_solution(
    ctx: &Context,
    decl: &ParamDecl,
    bindings: &Bindings,
    target: &str,
) -> Result<PayloadTyArg, MonoError> {
    match decl {
        ParamDecl::Type { .. } => bindings
            .types
            .get(&decl.binder())
            .copied()
            .map(PayloadTyArg::Ty),
        // A pack's visible binder is always its zero-sized list struct.
        ParamDecl::Value { .. } => bindings
            .values
            .get(&decl.binder())
            .map(|value| declared_value(ctx, decl, *value))
            .or_else(|| value_binding(ctx, &decl.pack_value()?))
            .map(PayloadTyArg::Val),
        ParamDecl::Origin { .. } => None,
    }
    .ok_or_else(|| unresolved(decl, target))
}

/// [`bound_solution`] as an instance's key holds it.
pub(super) fn bound_argument(
    ctx: &Context,
    decl: &ParamDecl,
    bindings: &Bindings,
    target: &str,
) -> Result<InstanceArg, MonoError> {
    bound_solution(ctx, decl, bindings, target)
        .and_then(|solution| bindings.instance_argument(ctx, &solution))
}

/// The instance type of the struct `template` under `bindings`, named as
/// [`substitute_ty`] names an application of it: a bound pack spells its
/// elements one by one for a struct that binds its pack elementwise
/// (`Tuple`), and as one list for any other. `decls` is the struct's whole
/// declared list, whose [`ParamDecl::instance_binders`] the instance holds.
pub(super) fn owner_instance_ty(
    ctx: &Context,
    template: &str,
    decls: &[ParamDecl],
    bindings: &Bindings,
) -> Result<TypeHandle, MonoError> {
    let elementwise = mojito_types::types::binds_pack_elementwise(template);
    let mut arguments = Vec::new();
    for decl in ParamDecl::instance_binders(decls) {
        let argument = owner_solution(ctx, decl, decls, bindings, template)?;
        match (decl, argument) {
            (ParamDecl::Type { variadic: true, .. }, PayloadTyArg::Ty(pack))
                if let Some(elements) = pack_elements(ctx, pack) =>
            {
                if elementwise {
                    arguments.extend(elements.into_iter().map(PayloadTyArg::Ty));
                } else {
                    let list = elaborated_argument(ctx, type_list(ctx, &elements))
                        .ok_or_else(|| unresolved(decl, template))?;
                    arguments.push(PayloadTyArg::Val(list));
                }
            }
            // An elementwise struct spells its pack's elements alone.
            (_, argument) if elementwise && is_pack_value(ctx, &argument) => {}
            (_, argument) => arguments.push(argument),
        }
    }
    let name = instance_symbol(ctx, template, &arguments);
    Ok(application(ctx, &name, arguments))
}

/// Bind the value parameters a subscript's compile-time index registers
/// (`CallParamArg::value`) name. A call's slots hold no register, its
/// instantiated arguments binding every parameter
/// ([`Specializer::bind_instantiated_arguments`]); only a subscript's
/// index keeps one, which is also the subscript's index operand.
pub(super) fn bind_explicit_value_arguments(
    ctx: &Context,
    decls: &[ParamDecl],
    removed: &[mojito_types::param_expr::ParamId],
    arguments: &[mojito_dialect::value::CallParamArg],
    bindings: &mut Bindings,
    target: &str,
    enclosing: &Bindings,
) -> Result<(), MonoError> {
    let mut packs: Vec<(ParamRef, Vec<PayloadValue>)> = Vec::new();
    for argument in arguments.iter().filter(|argument| argument.value.is_some()) {
        let Some(declaration) = argument.declaration_index(decls).map(|at| &decls[at]) else {
            continue;
        };
        match declaration {
            // A constant register is the value; an argument built from the
            // caller's value binders is its recorded expression under the
            // caller instance's bindings.
            // A binder typed by a type binder (`v: T`) keeps the checker's
            // solution, materialized at `T`'s: the register holds the
            // literal as spelled (`2` where `T` is `Float64`).
            ParamDecl::Value { .. }
                if typed_by_binder(ctx, declaration)
                    && bindings
                        .values
                        .get(&declaration.binder())
                        .is_some_and(|bound| ParamAttr(*bound).value(ctx).is_some()) => {}
            ParamDecl::Value { name, .. } => {
                // An argument that applies a lowered function keys the
                // instance by the application, which the register's
                // constant has evaluated ([`closed_argument`]); a pack's
                // element list holds values.
                let variadic = matches!(declaration, ParamDecl::Value { variadic: true, .. });
                let residual = argument
                    .expr
                    .as_ref()
                    .filter(|_| !variadic)
                    .and_then(|expr| closed_argument(ctx, expr, enclosing).ok())
                    .filter(|closed| symbolic::is_closed_residual(ctx, *closed));
                let not_constant = || MonoError {
                    kind: MonoErrorKind::Unsupported,
                    function: Some(target.to_string()),
                    construct: format!("value parameter `{name}` is not compile-time constant"),
                };
                let value = match (residual, &argument.expr) {
                    (Some(residual), _) => residual,
                    (None, Some(expr)) if variadic => {
                        let value = eval_ct(ctx, expr, enclosing).map_err(|mut error| {
                            error.function.get_or_insert_with(|| target.to_string());
                            error
                        })?;
                        value_binding(ctx, &value).ok_or_else(not_constant)?
                    }
                    (None, Some(expr)) => {
                        closed_argument(ctx, expr, enclosing).map_err(|mut error| {
                            error.function.get_or_insert_with(|| target.to_string());
                            error
                        })?
                    }
                    // The checker's recorded solution for the call already
                    // bound the binder (a local `comptime` `DType` spelled in
                    // the brackets); the register is its runtime shadow.
                    (None, None) if bindings.values.contains_key(&declaration.binder()) => {
                        continue;
                    }
                    // No instance of the callee reads a parameter it
                    // removed, so a runtime argument for it (a capturing
                    // callable the caller took as a runtime parameter)
                    // binds nothing.
                    (None, None) if removed.contains(declaration.id()) => continue,
                    (None, None) => return Err(not_constant()),
                };
                let binder = declaration.binder();
                if !variadic {
                    bindings.values.insert(binder, value);
                    continue;
                }
                // A caller's pack forwarded whole (`total[*vs]()`) is its
                // list, every element of it an argument.
                let values = match ParamAttr(value).value(ctx) {
                    Some(PayloadValue::Tuple(elements))
                        if argument.expr.as_ref().is_some_and(|expr| {
                            matches!(expr.meta(), mojito_types::param_expr::MetaTy::ParamList(_))
                        }) =>
                    {
                        elements.clone()
                    }
                    Some(value) => vec![value.clone()],
                    None => return Err(not_constant()),
                };
                if let Some((_, elements)) = packs.iter_mut().find(|(pack, _)| *pack == binder) {
                    elements.extend(values);
                } else {
                    packs.push((binder, values));
                }
            }
            // A type argument is compile-time data on the call, bound from
            // its instantiated arguments; an origin erases.
            ParamDecl::Type { .. } | ParamDecl::Origin { .. } => {}
        }
    }
    // A value pack binds the list of its positional arguments to its
    // implicit list binder, as upstream's inference solves `vs.values` from
    // the visible `vs`'s arguments, and the visible binder to its
    // zero-sized `ParameterList`.
    for (binder, elements) in packs {
        let list = decls
            .iter()
            .find(|decl| decl.binder() == binder)
            .and_then(|decl| ParamDecl::pack_list(decls, decl));
        let elements = elaborated_constant(ctx, PayloadValue::Tuple(elements));
        let bound = match list {
            Some(list) => {
                bindings.bind_constant(ctx, binder, &ParamDecl::parameter_list_value());
                list.binder()
            }
            None => binder,
        };
        if let Some(elements) = elements {
            bindings.values.insert(bound, elements);
        }
    }
    Ok(())
}

/// Bind each parameter of `decls` that `bindings` leave unbound to its
/// default, a pack's visible binder to its pack's value. An erased parameter,
/// and one in `removed` that the callee's generator removed, takes none:
/// upstream's call passes `_REMOVED_ARG`, so nothing evaluates its default
/// (`_constraint: NoneType = _c[dtype]()`).
pub(super) fn apply_defaults(
    ctx: &Context,
    decls: &[ParamDecl],
    removed: &[mojito_types::param_expr::ParamId],
    bindings: &mut Bindings,
) -> Result<(), MonoError> {
    for decl in decls {
        if bindings.removed.contains(&decl.binder()) || removed.contains(decl.id()) {
            continue;
        }
        match decl {
            ParamDecl::Type {
                default: Some(default),
                ..
            } if !bindings.types.contains_key(&decl.binder()) => {
                let default = imported(ctx, &substitute_ty(ctx, default, bindings)?)?;
                bindings.types.insert(decl.binder(), default);
            }
            ParamDecl::Value {
                default: Some(default),
                ty,
                ..
            } if !bindings.values.contains_key(&decl.binder()) => {
                // A literal default binds at its declared type, as a supplied
                // argument's constant register reads.
                let closed = closed_argument(ctx, default, bindings)?;
                let narrowed = match ParamAttr(closed).value(ctx) {
                    Some(PayloadValue::IntLiteral(digits)) if !ty.is_int_literal() => {
                        int_literal(digits)
                            .ok()
                            .and_then(|literal| literal.to_i64())
                    }
                    _ => None,
                };
                let bound = narrowed
                    .and_then(|value| elaborated_constant(ctx, PayloadValue::Int(value)))
                    .unwrap_or(closed);
                bindings.values.insert(decl.binder(), bound);
            }
            ParamDecl::Value {
                callable_default: Some(default),
                ..
            } if !bindings.values.contains_key(&decl.binder()) => {
                if let Some(callable) = resolve_callable_default(ctx, default, bindings)? {
                    bindings.values.insert(decl.binder(), callable);
                }
            }
            _ => {}
        }
    }
    bind_pack_values(ctx, decls, bindings);
    Ok(())
}

/// Bind each pack's visible binder among `decls` whose list `bindings`
/// bind to its zero-sized `ParameterList` or `TypeList`, which that binder
/// always holds, whatever its list.
pub(super) fn bind_pack_values(ctx: &Context, decls: &[ParamDecl], bindings: &mut Bindings) {
    for decl in decls {
        if let Some(list) = decl.pack_list_ref()
            && bindings.values.contains_key(&list)
            && !bindings.values.contains_key(&decl.binder())
            && let Some(value) = decl.pack_value()
        {
            bindings.bind_constant(ctx, decl.binder(), &value);
        }
    }
}

/// Bind the parameters of the struct `declaration` to the arguments an
/// application of it holds, each origin's `mut=` binder among them
/// ([`bind_mutability_args`], [`bind_ty_args`]).
pub(super) fn bind_application(
    ctx: &Context,
    declaration: &StructDeclaration,
    arguments: &[PayloadTyArg],
    bindings: &mut Bindings,
) -> Result<(), String> {
    bind_mutability_args(ctx, &declaration.param_decls, arguments, bindings);
    bind_ty_args(
        ctx,
        &declaration.argument_view(),
        &declaration.view_arguments(arguments),
        bindings,
    )
}

pub(super) fn bind_ty_args(
    ctx: &Context,
    decls: &[ParamDecl],
    args: &[PayloadTyArg],
    bindings: &mut Bindings,
) -> Result<(), String> {
    let wrong_kind = |decl: &ParamDecl| {
        format!(
            "argument for `{}` has the wrong parameter kind",
            decl.name()
        )
    };
    let sole = ParamDecl::sole_type_pack(decls);
    // A struct keyed on its lone pack applied element by element
    // (`Row[Int, Bool]`) binds the pack to every element.
    if let Some(decl) = sole
        && !args.iter().any(|argument| is_pack_value(ctx, argument))
        && !matches!(args, [PayloadTyArg::Val(_)])
        && !matches!(args, [PayloadTyArg::Ty(pack)] if pack_elements(ctx, *pack).is_some())
    {
        let spelled: Vec<_> = args
            .iter()
            .filter(|argument| !matches!(argument, PayloadTyArg::Origin { .. }))
            .cloned()
            .collect();
        let elements = type_arguments(&spelled).ok_or_else(|| wrong_kind(decl))?;
        bind_pack(ctx, &decl.binder(), &elements, bindings);
        if let Some(visible) = decls.iter().find(|visible| visible.is_type_pack())
            && let Some(value) = visible.pack_value()
        {
            bindings.bind_constant(ctx, visible.binder(), &value);
        }
        return Ok(());
    }
    // A sole pack bound whole beside no visible binder's argument.
    if let (Some(decl), [_, _], [argument]) = (sole, decls, args) {
        let visible = value_binding(ctx, &ParamDecl::type_list_value())
            .map(PayloadTyArg::Val)
            .ok_or_else(|| wrong_kind(decl))?;
        return bind_ty_args(ctx, decls, &[argument.clone(), visible], bindings);
    }
    for (decl, arg) in ParamDecl::aligned_pairs(decls, args) {
        match (decl, arg) {
            // An erased argument binds nothing: its parameter is one the
            // instance's identity does not hold.
            (_, arg) if is_removed(ctx, arg) => bindings.removed.push(decl.binder()),
            // A pack bound whole: its element tuple, or the runtime pack a
            // forwarding application spells.
            (ParamDecl::Type { variadic: true, .. }, PayloadTyArg::Val(list)) => {
                let Some(types) = known_types(ctx, *list, None) else {
                    let held = elements(ctx, *list, None).ok().flatten();
                    let other = held.and_then(|elements| {
                        elements
                            .into_iter()
                            .find(|element| type_value(ctx, *element).is_none())
                    });
                    return Err(other.map_or_else(
                        || wrong_kind(decl),
                        |other| {
                            format!(
                                "element `{}` of the pack `{}` is not a type",
                                source(ctx, other),
                                decl.name()
                            )
                        },
                    ));
                };
                bind_pack(ctx, &decl.binder(), &types, bindings);
            }
            (ParamDecl::Type { variadic: true, .. }, PayloadTyArg::Ty(pack))
                if let Some(elements) = pack_elements(ctx, *pack) =>
            {
                bind_pack(ctx, &decl.binder(), &elements, bindings);
            }
            (ParamDecl::Type { .. }, PayloadTyArg::Ty(ty)) => {
                bind_type(ctx, &decl.binder(), *ty, bindings)?;
            }
            (ParamDecl::Value { .. }, PayloadTyArg::Val(value)) => {
                let value = declared_value(ctx, decl, *value);
                bind_value(ctx, &decl.binder(), value, bindings)?;
            }
            (_, PayloadTyArg::Origin { .. }) => {}
            _ => return Err(wrong_kind(decl)),
        }
    }
    Ok(())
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

/// `value` at the type the value binder `decl` declares: a `Bool` bound to a
/// raw `!kgen.scalar<bool>` binder (a `ref` argument's `x_is_mut`) is its
/// storage ([`bool_at`]), so every call keys the instance alike.
pub(super) fn declared_value(ctx: &Context, decl: &ParamDecl, value: ParamKey) -> ParamKey {
    import_meta(ctx, &decl.binder_meta())
        .ok()
        .and_then(|declared| bool_at(ctx, value, declared).ok())
        .unwrap_or(value)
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

/// Whether the argument `argument` leaves the binder `decl` open: it is the
/// binder's own reference, which no argument decides yet.
pub(super) fn leaves_open(ctx: &Context, argument: &PayloadTyArg, decl: &ParamDecl) -> bool {
    let id = decl.id();
    reads(ctx, argument, (&id.owner, id.slot as u64))
}

/// Bind each origin `mut=` binder of `decls`, a struct's whole declared
/// list, to the value its instance's `arguments` hold for it, where they
/// decide one: a member's types read it beside the origin, as the
/// instance's other value arguments ([`bind_ty_args`]).
fn bind_mutability_args(
    ctx: &Context,
    decls: &[ParamDecl],
    arguments: &[PayloadTyArg],
    bindings: &mut Bindings,
) {
    if arguments.len() != decls.len() {
        return;
    }
    for (decl, argument) in decls.iter().zip(arguments) {
        let PayloadTyArg::Val(value) = argument else {
            continue;
        };
        if !decl.is_origin_mutability_binder(decls) {
            continue;
        }
        // An erased slot leaves the binder unbound, as an erased
        // instance's `_REMOVED_ARG` leaves any parameter; so does an
        // undecided one, which [`owner_solution`] erases from the
        // instance.
        let binder = decl.binder();
        if is_removed(ctx, argument) || leaves_open(ctx, argument, decl) {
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

/// Whether the value binder `decl`'s element type is a type parameter
/// (`v: T`).
fn typed_by_binder(ctx: &Context, decl: &ParamDecl) -> bool {
    decl.value_element_ty()
        .and_then(|ty| import_type(ctx, ty).ok())
        .is_some_and(|ty| {
            dyn_cast::<ParamType>(ctx, ty)
                .is_some_and(|held| matches!(held.0, ParamTypeBody::Binder { .. }))
        })
}

/// The type the element `element` of a list is, closed or not; `None` for a
/// value.
fn type_value(ctx: &Context, element: ParamKey) -> Option<TypeHandle> {
    match &element.get(ctx).node {
        PayloadNode::Constant(PayloadValue::Type(ty)) | PayloadNode::TypeShape(ty) => Some(*ty),
        _ => None,
    }
}

/// The failure of an instance whose parameter `decl` no binding resolves.
fn unresolved(decl: &ParamDecl, target: &str) -> MonoError {
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: Some(target.to_string()),
        construct: format!(
            "monomorphization cannot resolve parameter `{}`",
            decl.name()
        ),
    }
}

/// The callable a callable parameter's default names under `bindings`: a
/// function symbol, an earlier callable parameter's binding, or the arm a
/// compile-time condition selects. `None` leaves the slot unresolved.
fn resolve_callable_default(
    ctx: &Context,
    default: &CallableDefault,
    bindings: &Bindings,
) -> Result<Option<ParamKey>, MonoError> {
    match default {
        // A specialization's arguments may read an earlier binder
        // (`twice[k]`), which closes under the instance's bindings.
        CallableDefault::Symbol(symbol) => Ok(value_binding(
            ctx,
            &CtValue::FuncSymbol(substitute_func_ref(ctx, symbol, bindings)?),
        )),
        CallableDefault::Parameter(parameter) => Ok(bindings.values.get(parameter).copied()),
        CallableDefault::If {
            condition,
            then_value,
            else_value,
        } => match eval_ct(ctx, condition, bindings)? {
            CtValue::Bool(true) => resolve_callable_default(ctx, then_value, bindings),
            CtValue::Bool(false) => resolve_callable_default(ctx, else_value, bindings),
            _ => Ok(None),
        },
    }
}
