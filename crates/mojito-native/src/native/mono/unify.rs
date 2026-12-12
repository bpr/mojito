//! Argument binding into `Bindings`: a call's record and a struct
//! instance's arguments bind the binders they name, defaults fill the
//! rest, and the bound instance arguments name the instance. No binder is
//! inferred from an operand or result type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::CallableDefault;
use mojito_types::types::TyKind;

pub(super) fn ordered_arguments(
    decls: &[ParamDecl],
    bindings: &Bindings,
    target: &str,
) -> Result<Vec<InstanceArg>, MonoError> {
    decls
        .iter()
        .map(|decl| bound_argument(decl, bindings, target))
        .collect()
}

/// The argument an elaborated instance of a struct declaring `decls` holds
/// for its binder `decl` ([`ParamDecl::instance_binders`]) under
/// `bindings`: an origin's `mut=` binder no binding decides is erased
/// ([`CtValue::RemovedArg`]), as upstream's generator spells a parameter it
/// does not bind, and any other is its [`bound_argument`].
pub(super) fn owner_argument(
    decl: &ParamDecl,
    decls: &[ParamDecl],
    bindings: &Bindings,
    target: &str,
) -> Result<InstanceArg, MonoError> {
    if decl.is_origin_mutability_binder(decls) && !bindings.values.contains_key(&decl.binder()) {
        return Ok(InstanceArg::Value(
            ParamContext::detached().placeholder(CtValue::RemovedArg),
        ));
    }
    bound_argument(decl, bindings, target)
}

/// The instance argument `bindings` give the parameter `decl` of `target`.
pub(super) fn bound_argument(
    decl: &ParamDecl,
    bindings: &Bindings,
    target: &str,
) -> Result<InstanceArg, MonoError> {
    match decl {
        ParamDecl::Type { .. } => bindings
            .types
            .get(&decl.binder())
            .cloned()
            .map(InstanceArg::Ty),
        // A pack's visible binder is always its zero-sized list struct.
        ParamDecl::Value { .. } => bindings
            .values
            .get(&decl.binder())
            .map(|value| {
                ParamContext::detached()
                    .bool_at(value, &decl.binder_meta())
                    .unwrap_or_else(|_| value.clone())
            })
            .or_else(|| decl.pack_value().and_then(value_binding))
            .map(InstanceArg::Value),
        ParamDecl::Origin { .. } => None,
    }
    .ok_or_else(|| MonoError {
        kind: MonoErrorKind::Unsupported,
        function: Some(target.to_string()),
        construct: format!(
            "monomorphization cannot resolve parameter `{}`",
            decl.name()
        ),
    })
}

/// The instance type of the struct `template` under `bindings`, named as
/// [`substitute_ty`] names an application of it: a bound pack spells its
/// elements one by one for a struct that binds its pack elementwise
/// (`Tuple`), and as one list for any other. `decls` is the struct's whole
/// declared list, whose [`ParamDecl::instance_binders`] the instance holds.
pub(super) fn owner_instance_ty(
    template: &str,
    decls: &[ParamDecl],
    bindings: &Bindings,
) -> Result<Ty, MonoError> {
    let elementwise = mojito_types::types::binds_pack_elementwise(template);
    let mut arguments = Vec::new();
    for decl in ParamDecl::instance_binders(decls) {
        let argument = owner_argument(decl, decls, bindings, template)?;
        match (decl, argument) {
            (ParamDecl::Type { variadic: true, .. }, InstanceArg::Ty(pack))
                if matches!(pack.kind(), TyKind::RuntimePack(_)) =>
            {
                let TyKind::RuntimePack(elements) = pack.into_kind() else {
                    unreachable!("guard established a runtime pack");
                };
                if elementwise {
                    arguments.extend(elements.into_iter().map(InstanceArg::Ty));
                } else {
                    let list =
                        argument_binding(&TyArg::type_list(elements)).ok_or_else(|| MonoError {
                            kind: MonoErrorKind::Unsupported,
                            function: Some(template.to_string()),
                            construct: format!(
                                "monomorphization cannot resolve parameter `{}`",
                                decl.name()
                            ),
                        })?;
                    arguments.push(InstanceArg::Value(list));
                }
            }
            // An elementwise struct spells its pack's elements alone.
            (_, InstanceArg::Value(value))
                if elementwise && value.as_constant().is_some_and(ParamDecl::is_pack_value) => {}
            (_, argument) => arguments.push(argument),
        }
    }
    let name = mojito_symbol::symbol::instance_symbol(template, &arguments);
    let ty_arguments: Vec<TyArg> = arguments
        .into_iter()
        .map(|argument| match argument {
            InstanceArg::Ty(ty) => TyArg::Ty(ty),
            InstanceArg::Value(value) => TyArg::expr(value),
        })
        .collect();
    Ok(TyKind::Struct(SymbolRef::new(name), ty_arguments).into())
}

/// Bind the value parameters a subscript's compile-time index registers
/// (`MirParamArg::value`) name. A call's slots hold no register, its
/// instantiated arguments binding every parameter
/// ([`Specializer::bind_instantiated_arguments`]); only a subscript's
/// index keeps one, which is also the subscript's index operand.
pub(super) fn bind_explicit_value_arguments(
    decls: &[ParamDecl],
    removed: &[mojito_types::param_expr::ParamId],
    arguments: &[mojito_mir::mir::MirParamArg],
    constant_values: &HashMap<u32, CtValue>,
    bindings: &mut Bindings,
    target: &str,
    enclosing: &Bindings,
) -> Result<(), MonoError> {
    let mut packs: Vec<(ParamRef, Vec<CtValue>)> = Vec::new();
    for (declaration, value_reg, argument) in
        mojito_mir::mir::matched_parameter_arguments(decls, arguments)
    {
        match declaration {
            // A constant register is the value; an argument built from the
            // caller's value binders is its recorded expression under the
            // caller instance's bindings.
            // A binder typed by a type binder (`v: T`) keeps the checker's
            // solution, materialized at `T`'s: the register holds the
            // literal as spelled (`2` where `T` is `Float64`).
            ParamDecl::Value { .. }
                if declaration
                    .value_element_ty()
                    .is_some_and(|ty| matches!(ty.kind(), TyKind::Param { .. }))
                    && bindings
                        .values
                        .get(&declaration.binder())
                        .and_then(ParamExpr::as_constant)
                        .is_some_and(|bound| !mojito_types::types::ct_value_is_symbolic(bound)) => {
            }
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
                    .and_then(|expr| closed_argument(expr, enclosing).ok())
                    .filter(is_closed_residual);
                let not_constant = || MonoError {
                    kind: MonoErrorKind::Unsupported,
                    function: Some(target.to_string()),
                    construct: format!("value parameter `{name}` is not compile-time constant"),
                };
                let value = match (residual, constant_values.get(&value_reg.0), &argument.expr) {
                    (Some(residual), _, _) => residual,
                    (None, Some(value), _) => {
                        value_binding(value.clone()).ok_or_else(not_constant)?
                    }
                    (None, None, Some(expr)) if variadic => {
                        value_binding(eval_ct(expr, enclosing).map_err(|mut error| {
                            error.function.get_or_insert_with(|| target.to_string());
                            error
                        })?)
                        .ok_or_else(not_constant)?
                    }
                    (None, None, Some(expr)) => {
                        closed_argument(expr, enclosing).map_err(|mut error| {
                            error.function.get_or_insert_with(|| target.to_string());
                            error
                        })?
                    }
                    // The checker's recorded solution for the call already
                    // bound the binder (a local `comptime` `DType` spelled in
                    // the brackets); the register is its runtime shadow.
                    (None, None, None) if bindings.values.contains_key(&declaration.binder()) => {
                        continue;
                    }
                    // No instance of the callee reads a parameter it
                    // removed, so a runtime argument for it (a capturing
                    // callable the caller took as a runtime parameter)
                    // binds nothing.
                    (None, None, None) if removed.contains(declaration.id()) => continue,
                    (None, None, None) => return Err(not_constant()),
                };
                let binder = declaration.binder();
                if !variadic {
                    bindings.values.insert(binder, value);
                    continue;
                }
                // A caller's pack forwarded whole (`total[*vs]()`) is its
                // list, every element of it an argument.
                let values = match value.as_constant() {
                    Some(CtValue::Tuple(elements))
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
        match list {
            Some(list) => {
                bindings.bind_constant(list.binder(), CtValue::Tuple(elements));
                bindings.bind_constant(binder, ParamDecl::parameter_list_value());
            }
            None => bindings.bind_constant(binder, CtValue::Tuple(elements)),
        }
    }
    Ok(())
}

/// Bind each parameter of `decls` that `bindings` leave unbound to its
/// default, a pack's visible binder to its pack's value. An erased parameter, and one in `removed` that the callee's
/// generator removed, takes none: upstream's call passes `_REMOVED_ARG`, so
/// nothing evaluates its default (`_constraint: NoneType = _c[dtype]()`).
pub(super) fn apply_defaults(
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
                bindings
                    .types
                    .insert(decl.binder(), substitute_ty(default, bindings)?);
            }
            ParamDecl::Value {
                default: Some(default),
                ty,
                ..
            } if !bindings.values.contains_key(&decl.binder()) => {
                // A literal default binds at its declared type, as a supplied
                // argument's constant register reads.
                let closed = closed_argument(default, bindings)?;
                match closed.as_constant() {
                    Some(CtValue::IntLiteral(literal)) if !ty.is_int_literal() => {
                        let narrowed = literal
                            .to_i64()
                            .map_or_else(|| CtValue::IntLiteral(literal.clone()), CtValue::Int);
                        bindings.bind_constant(decl.binder(), narrowed);
                    }
                    _ => {
                        bindings.values.insert(decl.binder(), closed);
                    }
                }
            }
            ParamDecl::Value {
                callable_default: Some(default),
                ..
            } if !bindings.values.contains_key(&decl.binder()) => {
                if let Some(callable) = resolve_callable_default(default, bindings)? {
                    bindings.values.insert(decl.binder(), callable);
                }
            }
            _ => {}
        }
    }
    bind_pack_values(decls, bindings);
    Ok(())
}

/// Bind each pack's visible binder among `decls` whose list `bindings`
/// bind to its zero-sized `ParameterList` or `TypeList`, which that binder
/// always holds, whatever its list.
pub(super) fn bind_pack_values(decls: &[ParamDecl], bindings: &mut Bindings) {
    for decl in decls {
        if let Some(list) = decl.pack_list_ref()
            && bindings.values.contains_key(&list)
            && !bindings.values.contains_key(&decl.binder())
            && let Some(value) = decl.pack_value()
        {
            bindings.bind_constant(decl.binder(), value);
        }
    }
}

/// Bind each origin `mut=` binder of `decls`, a struct's whole declared
/// list, to the value its instance's `arguments` hold for it, where they
/// decide one: a member's types read it beside the origin, as the
/// instance's other value arguments ([`bind_ty_args`]).
pub(super) fn bind_mutability_args(
    decls: &[ParamDecl],
    arguments: &[TyArg],
    bindings: &mut Bindings,
) {
    if arguments.len() != decls.len() {
        return;
    }
    for (decl, argument) in decls.iter().zip(arguments) {
        if !argument.is_value() || !decl.is_origin_mutability_binder(decls) {
            continue;
        }
        // An erased slot leaves the binder unbound, as an erased
        // instance's `_REMOVED_ARG` leaves any parameter; so does an
        // undecided one, which [`owner_argument`] erases from the
        // instance.
        if argument.is_removed() || argument.leaves_open(decl) {
            let binder = decl.binder();
            if !bindings.values.contains_key(&binder) && !bindings.removed.contains(&binder) {
                bindings.removed.push(binder);
            }
        } else if argument.as_residual().is_none()
            && let Some(binding) = argument_binding(argument)
        {
            bindings.values.insert(decl.binder(), binding);
        }
    }
}

pub(super) fn bind_ty_args(
    decls: &[ParamDecl],
    args: &[TyArg],
    bindings: &mut Bindings,
) -> Result<(), String> {
    // A struct keyed on its lone pack applied element by element
    // (`Row[Int, Bool]`) binds the pack to every element.
    let declared = args.iter().any(TyArg::is_pack_value);
    if let Some(decl) = ParamDecl::sole_type_pack(decls)
        && !declared
        && !matches!(args, [TyArg::Val(_)])
        && !matches!(args, [TyArg::Ty(pack)] if matches!(pack.kind(), TyKind::RuntimePack(_)))
    {
        let elements = args
            .iter()
            .filter_map(|argument| match argument {
                TyArg::Ty(ty) => Some(Ok(ty.clone())),
                TyArg::Origin(..) => None,
                TyArg::Val(_) => Some(Err(format!(
                    "argument for `{}` has the wrong parameter kind",
                    decl.name()
                ))),
            })
            .collect::<Result<Vec<_>, _>>()?;
        bind_pack(&decl.binder(), elements, bindings);
        if let Some(visible) = decls.iter().find(|visible| visible.is_type_pack())
            && let Some(value) = visible.pack_value()
        {
            bindings.bind_constant(visible.binder(), value);
        }
        return Ok(());
    }
    // A sole pack bound whole beside no visible binder's argument.
    if ParamDecl::sole_type_pack(decls).is_some()
        && decls.len() == 2
        && let [argument] = args
    {
        return bind_ty_args(
            decls,
            &[argument.clone(), TyArg::value(ParamDecl::type_list_value())],
            bindings,
        );
    }
    for (decl, arg) in ParamDecl::aligned_pairs(decls, args) {
        match (decl, arg) {
            // An erased argument binds nothing: its parameter is one the
            // instance's identity does not hold.
            (_, arg) if arg.is_removed() => bindings.removed.push(decl.binder()),
            // A pack bound whole: its element tuple, or the runtime pack a
            // forwarding application spells.
            (ParamDecl::Type { variadic: true, .. }, arg)
                if let Some(elements) = arg.type_list_elements() =>
            {
                bind_pack(&decl.binder(), elements, bindings);
            }
            (ParamDecl::Type { variadic: true, .. }, arg)
                if let Some(elements) = arg.value_list_elements() =>
            {
                let other = elements
                    .iter()
                    .find(|element| element.as_type_value().is_none())
                    .unwrap_or(arg);
                return Err(format!(
                    "element `{other}` of the pack `{}` is not a type",
                    decl.name()
                ));
            }
            (ParamDecl::Type { variadic: true, .. }, TyArg::Ty(pack))
                if let TyKind::RuntimePack(elements) = pack.kind() =>
            {
                bind_pack(&decl.binder(), elements.clone(), bindings);
            }
            (ParamDecl::Type { .. }, TyArg::Ty(ty)) => bind_type(&decl.binder(), ty, bindings)?,
            (ParamDecl::Value { .. }, arg) if arg.is_value() => {
                bind_value(&decl.binder(), &declared_argument(decl, arg), bindings)?;
            }
            (_, TyArg::Origin(..)) => {}
            _ => {
                return Err(format!(
                    "argument for `{}` has the wrong parameter kind",
                    decl.name()
                ));
            }
        }
    }
    Ok(())
}

/// Bind the type pack `binder` to `elements`: as the runtime pack every
/// spelling of the pack substitutes to, and as the element tuple the
/// parameter expressions over it (`Ts[i]`, the pack's length) fold under.
pub(super) fn bind_pack(binder: &ParamRef, elements: Vec<Ty>, bindings: &mut Bindings) {
    // An element spelled as a literal type (`(1, "a")` is typed over
    // `IntLiteral`) is stored materialized, and names the instance so.
    let elements: Vec<Ty> = elements
        .into_iter()
        .map(|element| mojito_types::types::default_literal(&element))
        .collect();
    bindings.bind_constant(
        binder.clone(),
        CtValue::Tuple(
            elements
                .iter()
                .map(|element| CtValue::Type(element.clone()))
                .collect(),
        ),
    );
    bindings
        .types
        .insert(binder.clone(), TyKind::RuntimePack(elements).into());
}

/// Bind the type binder `binder` to `ty`, unless `bindings` already bind
/// it: a binder has one source, the call's record or the struct instance's
/// arguments, and the first binding stands, as upstream substitutes each
/// parameter once. A symbolic solution is no binding.
pub(super) fn bind_type(binder: &ParamRef, ty: &Ty, bindings: &mut Bindings) -> Result<(), String> {
    if is_symbolic(ty) {
        return Err(format!(
            "solution for `{}` is not concrete: `{ty}`",
            binder.name
        ));
    }
    // Solutions join instance identity: erase capture-set spellings so the
    // `capturing[origin@N]` variants of one contract are one instance, and
    // store a literal-typed element materialized.
    bindings
        .types
        .entry(binder.clone())
        .or_insert_with(|| materialize_nested_literals(&canonicalize_callable(ty)));
    Ok(())
}

/// The value argument `argument` at the type the value binder `decl`
/// declares: a `Bool` bound to a raw `!kgen.scalar<bool>` binder (a `ref`
/// argument's `x_is_mut`) is its storage ([`ParamContext::bool_at`]), so
/// every call keys the instance alike.
pub(super) fn declared_argument(decl: &ParamDecl, argument: &TyArg) -> TyArg {
    argument
        .as_expr()
        .and_then(|value| {
            ParamContext::detached()
                .bool_at(value, &decl.binder_meta())
                .ok()
        })
        .map_or_else(|| argument.clone(), TyArg::expr)
}

/// Bind the value binder `binder` to the value argument `value`, unless
/// `bindings` already bind it; an erased earlier binding
/// ([`CtValue::RemovedArg`]) names no value, as upstream's `_REMOVED_ARG`
/// keys nothing, so a value replaces it and never yields to it.
pub(super) fn bind_value(
    binder: &ParamRef,
    value: &TyArg,
    bindings: &mut Bindings,
) -> Result<(), String> {
    // A closed application keys the instance unevaluated
    // ([`closed_argument`]).
    let binding = value
        .as_residual()
        .is_none_or(ParamExpr::is_closed_application)
        .then(|| argument_binding(value))
        .flatten()
        .ok_or_else(|| format!("solution for `{}` is not constant", binder.name))?;
    match bindings.values.get(binder) {
        Some(_) if is_removed_binding(&binding) => {}
        Some(bound) if !is_removed_binding(bound) => {}
        _ => {
            bindings.values.insert(binder.clone(), binding);
        }
    }
    Ok(())
}

/// The callable a callable parameter's default names under `bindings`: a
/// function symbol, an earlier callable parameter's binding, or the arm a
/// compile-time condition selects. `None` leaves the slot unresolved.
fn resolve_callable_default(
    default: &CallableDefault,
    bindings: &Bindings,
) -> Result<Option<ParamExpr>, MonoError> {
    match default {
        // A specialization's arguments may read an earlier binder
        // (`twice[k]`), which closes under the instance's bindings.
        CallableDefault::Symbol(symbol) => Ok(value_binding(CtValue::FuncSymbol(
            substitute_func_ref(symbol, bindings)?,
        ))),
        CallableDefault::Parameter(parameter) => Ok(bindings.values.get(parameter).cloned()),
        CallableDefault::If {
            condition,
            then_value,
            else_value,
        } => match eval_ct(condition, bindings)? {
            CtValue::Bool(true) => resolve_callable_default(then_value, bindings),
            CtValue::Bool(false) => resolve_callable_default(else_value, bindings),
            _ => Ok(None),
        },
    }
}
