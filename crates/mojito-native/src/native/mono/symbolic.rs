//! Symbolic-type detection and concreteness enforcement.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::param_expr::{ParamError, ReflectQuery};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::FuncTy;
use mojito_types::types::TyKind;

/// The constant a parameter expression denotes under the mono environment:
/// the shared replacement, every reflection query the instance's types
/// answer, every application of a lowered function the specializer has run
/// ([`Applications`]), and every builtin application its constants answer,
/// then explicit concrete extraction. Monomorphization holds no
/// arithmetic of its own. A query with no answer at the instance
/// (`field_index["z"]()` of a struct lacking `z`) fails the instantiation,
/// as at the pin, as does a `DType` float query at a non-float dtype.
pub(super) fn eval_ct(expr: &ParamExpr, bindings: &Bindings) -> Result<CtValue, MonoError> {
    eval_ct_at(expr, bindings, false)
}

/// [`eval_ct`] of a value the instance reaches: one it cannot compute (an
/// index past its list) fails the instantiation too, as at the pin. A
/// substitution still meets the reads of arms the instance never takes.
pub(super) fn eval_reached_ct(expr: &ParamExpr, bindings: &Bindings) -> Result<CtValue, MonoError> {
    eval_ct_at(expr, bindings, true)
}

/// The argument a parameter expression keys an instance by under the mono
/// environment: its constant, or, where it still applies a lowered function
/// once closed and folded, that closed application unevaluated, as the pin
/// keys `S[h(3)]` by `#kgen.apply` and evaluates it only where a read of
/// the binder materializes it. Nothing is run or recorded to run. Any other
/// expression is [`eval_ct`]'s.
pub(super) fn closed_argument(
    expr: &ParamExpr,
    bindings: &Bindings,
) -> Result<ParamExpr, MonoError> {
    if let Some(applications) = &bindings.applications
        && let Ok(folded) = fold_ct(expr, bindings, false, None)
        && folded.as_constant().is_none()
        && folded.frozen_struct().is_none()
        && folded.is_closed()
        && applies_lowered(&folded, applications)
    {
        return Ok(folded);
    }
    // A binder's read closes to the attribute the instance binds, its
    // declared type kept, as upstream's substitution replaces a
    // `#kgen.param.decl.ref` with the bound attribute.
    let value = eval_ct(expr, bindings)?;
    if let Some(binding) = expr
        .as_decl_ref()
        .and_then(|binder| bindings.values.get(binder))
        .filter(|binding| binding.as_constant() == Some(&value))
    {
        return Ok(binding.clone());
    }
    ParamContext::detached()
        .elaborated_constant(value)
        .map_err(|error| MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: error.to_string(),
        })
}

/// `origin` with each cast mutability
/// (`#lit.origin.mutcast<o> : !lit.origin<dest_mut>`) and interior tag
/// (`#lit.interior.origin<o, name.value>`) it carries closed under the mono
/// environment, as [`closed_argument`] closes a value argument; the origin
/// itself stays as the template names it ([`Bindings::erase_origins`]).
pub(super) fn closed_cast_origin(
    origin: &mojito_types::origin::Origin,
    bindings: &Bindings,
) -> Result<mojito_types::origin::Origin, MonoError> {
    let mut failure = None;
    let closed = origin.try_map_symbolic_exprs(&mut |slot| match eval_ct(slot, bindings) {
        Ok(value) => ParamContext::detached().constant(value),
        Err(error) => {
            failure = Some(error);
            Ok(slot.clone())
        }
    });
    match failure {
        Some(error) => Err(error),
        None => closed.map_err(|error| MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: error.to_string(),
        }),
    }
}

/// Whether `binding` is a residual [`closed_argument`] keys an instance by.
pub(super) fn is_closed_residual(binding: &ParamExpr) -> bool {
    binding.as_constant().is_none() && binding.is_closed_application()
}

/// The applications a value argument of a struct type embedded in `expr`
/// holds, at any depth: each keys its instance unevaluated
/// ([`closed_argument`]), so nothing demands it for the type. A `SIMD`'s
/// slots are its layout, not such a key.
pub(super) fn keyed_applications(expr: &ParamExpr) -> Vec<(SymbolRef, Vec<ParamExpr>)> {
    let found = std::cell::RefCell::new(Vec::new());
    let collect = |ty: &Ty| {
        if let Some((_, args)) = ty.kind().as_non_simd_struct() {
            for arg in args {
                if let Some(value) = arg.as_residual() {
                    value.visit(&mut |node| {
                        if let ParamKind::Apply { function, args } = node.kind() {
                            found.borrow_mut().push((function.clone(), args.clone()));
                        }
                    });
                }
            }
        }
        false
    };
    expr.visit(&mut |node| {
        for ty in node.embedded_types() {
            mojito_types::types::mentions(ty, &collect);
        }
    });
    found.into_inner()
}

/// The instance's solutions as parameter-expression bindings, each binder
/// by its identity: a value binder's constant, and a type binder's closed
/// type, which a type position inside an expression (a struct member's
/// `TypeList.of[Trait=AnyType, NoneType, Self.T].values`) reads. A value
/// binder binds as `ParamContext::constant` admits its attribute: a
/// constant still holding an application unevaluated is left out (R2152).
pub(super) fn ct_bindings(bindings: &Bindings) -> ParamBindings {
    let mut bound = ParamBindings::new();
    for (binder, value) in &bindings.values {
        if !value
            .as_constant()
            .is_some_and(mojito_types::types::ct_value_is_symbolic)
        {
            bound.bind(binder.id.clone(), value.clone());
        }
    }
    for (binder, ty) in &bindings.types {
        if !is_symbolic(ty) {
            bound.bind_type(binder.id.clone(), ty.clone());
        }
    }
    bound
}

/// The expression of the compile-time member `name` of `subject` at the
/// instance, closed over the member's bindings ([`member_body`]), when it
/// applies a function `runs` names (`P(2)` of `comptime V = P(2)`, `P(i +
/// 1)` of `comptime get[i: Int] = P(i + 1)` read as `T.get[3]`): the
/// elaborator runs that application, where a folded member is
/// [`type_member_answer`]'s. Any other read, one the bindings leave
/// symbolic or one [`member_body`] rejects, is kept for that answer.
pub(super) fn type_member_application(
    subject: &ParamExpr,
    name: &str,
    args: &[ParamExpr],
    bindings: &Bindings,
    runs: &dyn Fn(&str) -> bool,
) -> Result<Option<ParamExpr>, ParamError> {
    let Ok(Some((body, member_bindings))) = member_body(subject, name, args, bindings) else {
        return Ok(None);
    };
    let mut applies = false;
    body.visit(&mut |node| {
        applies |= matches!(node.kind(), ParamKind::Apply { function, .. } if runs(function));
    });
    if !applies {
        return Ok(None);
    }
    ParamContext::detached()
        .replace(&body, &ct_bindings(&member_bindings))
        .map(Some)
}

/// The answer to a reflection query over `subject` at the instance: a
/// source struct's fields at its arguments, `SIMD`'s included
/// ([`declared_struct_instance`]), under the policy the checker applies to
/// a closed subject. A subject the bindings leave symbolic, or a
/// struct the source does not declare, keeps the query.
fn reflection_answer(
    subject: &ParamExpr,
    query: &ReflectQuery,
    bindings: &Bindings,
) -> Result<Option<CtValue>, ParamError> {
    let subject = match subject.kind() {
        ParamKind::TypeShape(ty) => match substitute_ty(ty, bindings) {
            Ok(ty) => ty,
            Err(_) => return Ok(None),
        },
        ParamKind::Constant(CtValue::Type(ty)) => ty.clone(),
        _ => return Ok(None),
    };
    if is_symbolic(&subject) {
        return Ok(None);
    }
    let unsupported = |error: MonoError| ParamError::Unsupported(error.construct);
    let type_name = |ty: &Ty, form| {
        mojito_symbol::symbol::reflected_type_name(ty, form, &|name| {
            bindings
                .structs
                .declaration(name)
                .map(|declaration| declaration.module.clone())
        })
    };
    let answer = match subject.kind() {
        // A type name spells any closed type, a struct's with its
        // arguments as they stand.
        TyKind::Struct(_, args) if !matches!(query, ReflectQuery::TypeName(_)) => {
            let Some(instance) =
                declared_struct_instance(&subject, bindings).map_err(unsupported)?
            else {
                return Ok(None);
            };
            let fields = instance
                .declaration
                .fields
                .iter()
                .map(|(name, ty)| {
                    substitute_ty(ty, &instance.bindings).map(|ty| (name.clone(), ty))
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(unsupported)?;
            let declared = Ty::new(TyKind::Struct(
                SymbolRef::new(instance.template),
                args.clone(),
            ));
            query.answer(&declared, Some(&fields), &type_name)
        }
        _ => query.answer(&subject, None, &type_name),
    };
    answer.map(Some).map_err(ParamError::Reflect)
}

/// The value of the compile-time member `name` of `subject` at the
/// instance: the member's body evaluated under its bindings
/// ([`member_body`]), so `Self.n + 1` of `B[4]` is `5` and `get[0]` of
/// `S[4, 5]` is `4`. A subject or type argument the bindings leave
/// symbolic keeps the read.
fn type_member_answer(
    subject: &ParamExpr,
    name: &str,
    args: &[ParamExpr],
    bindings: &Bindings,
) -> Result<Option<CtValue>, ParamError> {
    let Some((body, member_bindings)) = member_body(subject, name, args, bindings)? else {
        return Ok(None);
    };
    eval_ct(&body, &member_bindings)
        .map(Some)
        .map_err(|error| ParamError::Unsupported(error.construct))
}

/// The body of the compile-time member `name` of `subject` at the
/// instance, with the bindings it reads under: the source struct
/// instance's own, and for a parameterized member also its parameters
/// bound to `args` by position, each evaluated under the reader's
/// `bindings`. `None` when the subject or a type argument the bindings
/// leave symbolic keeps the read; an absent member, or an arity mismatch,
/// is an error.
fn member_body(
    subject: &ParamExpr,
    name: &str,
    args: &[ParamExpr],
    bindings: &Bindings,
) -> Result<Option<(ParamExpr, Bindings)>, ParamError> {
    let subject = match subject.kind() {
        ParamKind::TypeShape(ty) => match substitute_ty(ty, bindings) {
            Ok(ty) => ty,
            Err(_) => return Ok(None),
        },
        ParamKind::Constant(CtValue::Type(ty)) => ty.clone(),
        _ => return Ok(None),
    };
    if is_symbolic(&subject) {
        return Ok(None);
    }
    let unsupported = |error: MonoError| ParamError::Unsupported(error.construct);
    let Some(instance) = struct_instance(&subject, bindings).map_err(unsupported)? else {
        return Ok(None);
    };
    let absent =
        || ParamError::Unsupported(format!("`{subject}` has no compile-time member `{name}`"));
    if args.is_empty() {
        let (_, value) = instance
            .declaration
            .associated_values
            .iter()
            .find(|(member, _)| member == name)
            .ok_or_else(absent)?;
        return Ok(Some((value.clone(), instance.bindings)));
    }
    // A parameterized member is a generator template; any other member
    // applied is a generator value (`comptime get = K.k`), bound to `args`
    // as upstream's `#kgen.bind_params` binds it.
    let (params, body) = instance
        .declaration
        .parameterized_associated_values
        .iter()
        .find(|member| member.name == name)
        .map_or_else(
            || {
                let (_, value) = instance
                    .declaration
                    .associated_values
                    .iter()
                    .find(|(member, _)| member == name)
                    .ok_or_else(absent)?;
                match eval_ct(value, &instance.bindings).map_err(unsupported)? {
                    CtValue::Generator(generator) => Ok((generator.params, generator.body)),
                    _ => Err(absent()),
                }
            },
            |member| Ok((member.params.clone(), member.body.clone())),
        )?;
    if params.len() != args.len() {
        return Err(ParamError::Unsupported(format!(
            "`{subject}.{name}` takes {} compile-time argument(s), got {}",
            params.len(),
            args.len()
        )));
    }
    let mut arguments = Vec::with_capacity(args.len());
    for arg in args {
        let argument = match arg.kind() {
            ParamKind::TypeShape(ty) | ParamKind::Constant(CtValue::Type(ty)) => {
                let ty = substitute_ty(ty, bindings).map_err(unsupported)?;
                if is_symbolic(&ty) {
                    return Ok(None);
                }
                TyArg::Ty(ty)
            }
            // An origin binder's attribute erases from the instance.
            ParamKind::Origin(origin) => TyArg::origin(origin.clone()),
            _ => TyArg::value(eval_ct(arg, bindings).map_err(unsupported)?),
        };
        arguments.push(argument);
    }
    let mut member_bindings = instance.bindings;
    bind_ty_args(&params, &arguments, &mut member_bindings).map_err(ParamError::Unsupported)?;
    Ok(Some((body, member_bindings)))
}

pub(super) fn is_symbolic(ty: &Ty) -> bool {
    match ty.kind() {
        TyKind::Infer
        | TyKind::Param { .. }
        | TyKind::Assoc { .. }
        | TyKind::Dependent(_)
        | TyKind::SelfType => true,
        // A parametric function type closed over its own binders is a
        // concrete type argument (`OptionalReg[G]`).
        TyKind::GenericFunc(_) => mojito_types::types::has_free_binders(ty),
        pointer if let Some((v, _)) = pointer.pointer_layout() => is_symbolic(v),
        struct_ty if let Some((_, args)) = struct_ty.as_non_simd_struct() => {
            !ty.is_closed() && args.iter().any(arg_has_symbolic)
        }
        TyKind::Tuple(v)
        | TyKind::RuntimePack(v)
        | TyKind::Variant(v)
        | TyKind::Overload(v)
        | TyKind::LitRefPack { elements: v, .. } => v.iter().any(is_symbolic),
        TyKind::ComptimeList(v) | TyKind::ParamList(v) | TyKind::VariadicPack(v) => is_symbolic(v),
        TyKind::KgenPointer {
            element: v,
            address_space,
        }
        | TyKind::Ref(mojito_types::origin::RefTy {
            referent: v,
            address_space,
            ..
        }) => address_space.is_symbolic() || is_symbolic(v),
        TyKind::PopArray { size, element } => size.is_symbolic() || is_symbolic(element),
        // A literal type whose value is a parameter (`StringLiteral[v]`
        // under its binder) unifies against the argument's text.
        kind if let Some(value) = kind
            .string_literal_value()
            .or_else(|| kind.numeric_literal_slot()) =>
        {
            value.as_residual().is_some()
        }
        kind if let Some((dtype, width)) = kind
            .as_simd()
            .or_else(|| mojito_types::types::kgen_simd_slots(kind)) =>
        {
            dtype.is_symbolic() || width.is_symbolic()
        }
        TyKind::Func(func) => {
            let FuncTy {
                params,
                ret,
                variadic,
                kw_variadic,
                error,
                ..
            } = &**func;

            params.iter().any(is_symbolic)
                || is_symbolic(ret)
                || variadic.as_ref().is_some_and(is_symbolic)
                || kw_variadic.as_ref().is_some_and(is_symbolic)
                || error.as_ref().is_some_and(is_symbolic)
        }
        _ => false,
    }
}
pub(super) fn arg_has_symbolic(arg: &TyArg) -> bool {
    match arg {
        TyArg::Ty(ty) => is_symbolic(ty),
        TyArg::Origin(..) => false,
        value @ TyArg::Val(_) => value
            .as_residual()
            .is_some_and(|expr| !expr.is_closed_application()),
    }
}
/// The types `function` names in its signature, `signature` being its,
/// and in its slots and registers.
pub(super) fn function_types<'a>(
    function: &'a MirFunction,
    signature: Signature<'a>,
) -> impl Iterator<Item = Ty> + 'a {
    signature
        .param_tys(function)
        .into_iter()
        .chain(signature.declaration().map(|_| signature.ret_ty()))
        .chain(signature.error_ty().cloned())
        .chain(function.var_tys.values().cloned())
        .chain(function.reg_types.values().cloned())
}

/// Collect already-substituted types named only by instructions, recursing
/// into every region. These types need layouts or lifecycle declarations even
/// when no register or variable carries them: a storage intrinsic's element,
/// and each type a place addresses, a pointee a dereference projects
/// through (`p[].field`) included.
pub(super) fn push_instruction_types(block: &MirBlock, out: &mut Vec<Ty>) {
    let _ = mojito_mir::mir::visit::walk_blocks(&mut PlaceTypes(out), block);
    push_intrinsic_types(block, out);
}

fn push_intrinsic_types(block: &MirBlock, out: &mut Vec<Ty>) {
    for instruction in &block.instrs {
        match &**instruction {
            MirInstr::PointerStorageTake { element, .. }
            | MirInstr::PointerStorageDestroy { element, .. } => out.push(element.clone()),
            instruction => {
                for region in mojito_mir::mir::instruction_regions(instruction) {
                    push_intrinsic_types(region, out);
                }
            }
        }
    }
}

/// The types a body's places address ([`push_instruction_types`]).
struct PlaceTypes<'o>(&'o mut Vec<Ty>);

impl mojito_mir::mir::visit::TypeVisitor for PlaceTypes<'_> {
    type Error = std::convert::Infallible;

    fn visit_ty(
        &mut self,
        ty: &Ty,
        site: mojito_mir::mir::visit::TySite,
    ) -> Result<(), Self::Error> {
        if site == mojito_mir::mir::visit::TySite::Place {
            self.0.push(ty.clone());
        }
        Ok(())
    }
    fn visit_ty_arg(&mut self, _: &TyArg) -> Result<(), Self::Error> {
        Ok(())
    }
    fn visit_variant_alternatives(&mut self, _: &[Ty]) -> Result<(), Self::Error> {
        Ok(())
    }
    fn visit_variant_index(
        &mut self,
        _: &mojito_types::types::VariantIndex,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn visit_field_index(
        &mut self,
        _: &mojito_types::types::FieldIndex,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn visit_field_step(
        &mut self,
        _: &mojito_mir::mir::Proj,
        _: Option<&Ty>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn visit_lane_mask(&mut self, _: &mojito_types::types::LaneMask) -> Result<(), Self::Error> {
        Ok(())
    }
    fn visit_param_arg(
        &mut self,
        _: &mojito_mir::mir::MirParamArg,
        _: mojito_mir::mir::visit::ParamArgSite,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn visit_param_decls(
        &mut self,
        _: &[ParamDecl],
        _: mojito_mir::mir::visit::ParamDeclSite,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn visit_constant(&mut self, _: &mojito_mir::mir::Const) -> Result<(), Self::Error> {
        Ok(())
    }
    fn visit_param_ref(&mut self, _: &ParamRef) -> Result<(), Self::Error> {
        Ok(())
    }
    fn visit_sequence(
        &mut self,
        _: &mojito_checked::checked::ComptimeSequence,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// Reject an instance the verifier's concrete mode refuses, naming the
/// template it came from. Materialization asks per instance, ahead of the
/// whole-program verification, so the failure names its instance.
pub(super) fn ensure_concrete_function(
    template: &str,
    name: &str,
    (function, signature): (&MirFunction, Signature),
) -> Result<(), MonoError> {
    if let Some(dtype) = mojito_mir::mir::verify::laneless_simd_lane(function, signature) {
        return Err(MonoError {
            kind: MonoErrorKind::Unsupported,
            function: Some(template.to_string()),
            construct: mojito_types::types::laneless_simd_message(dtype),
        });
    }
    let findings =
        mojito_mir::mir::verify::concrete_function_findings(name, function, signature, None);
    if findings.is_empty() {
        Ok(())
    } else {
        Err(MonoError {
            kind: MonoErrorKind::Unsupported,
            function: Some(template.to_string()),
            construct: format!("{} after monomorphization", findings.join("; ")),
        })
    }
}
pub(super) fn collect_nested_types(ty: &Ty, output: &mut Vec<Ty>) {
    match ty.kind() {
        struct_ty if let Some((_, args)) = struct_ty.as_non_simd_struct() => {
            output.extend(args.iter().filter_map(|a| {
                if let TyArg::Ty(t) = a {
                    Some(t.clone())
                } else {
                    None
                }
            }));
        }
        TyKind::Tuple(v)
        | TyKind::RuntimePack(v)
        | TyKind::Variant(v)
        | TyKind::Overload(v)
        | TyKind::LitRefPack { elements: v, .. } => {
            output.extend(v.iter().cloned());
        }
        TyKind::ComptimeList(v)
        | TyKind::ParamList(v)
        | TyKind::VariadicPack(v)
        | TyKind::PopArray { element: v, .. }
        | TyKind::KgenPointer { element: v, .. }
        | TyKind::Ref(mojito_types::origin::RefTy { referent: v, .. }) => {
            output.push((*v).clone());
        }
        _ => {}
    }
}
pub(super) fn nominal_template(name: &str) -> &str {
    name.split("$mono").next().unwrap_or(name)
}

fn eval_ct_at(expr: &ParamExpr, bindings: &Bindings, reached: bool) -> Result<CtValue, MonoError> {
    let replaced = fold_ct(expr, bindings, reached, bindings.applications.as_deref())?;
    constant_of(&replaced, bindings)
}

/// `expr` under the mono environment, folded as far as [`eval_ct`] folds
/// it, answering the applications of lowered functions only from
/// `applications`: with none, each stays as it is applied.
fn fold_ct(
    expr: &ParamExpr,
    bindings: &Bindings,
    reached: bool,
    applications: Option<&Applications>,
) -> Result<ParamExpr, MonoError> {
    let context = ParamContext::detached();
    // A layout query the instance's oracle answers under its target, and
    // the first one it cannot. The oracle answers the current target too.
    let mut layout_failure = None;
    let replaced = context
        .replace(expr, &ct_bindings(bindings))
        .and_then(|replaced| {
            context.answer_reflections(&replaced, &mut |subject, query| {
                reflection_answer(subject, query, bindings)
            })
        })
        .and_then(|answered| {
            context.answer_type_members(&answered, &mut |subject, name, args| {
                type_member_answer(subject, name, args, bindings)?
                    .map(|value| context.constant(value))
                    .transpose()
            })
        })
        .and_then(|answered| match applications {
            // A type binder among the arguments is the type the instance
            // binds it to, and a type the type the instance substitutes,
            // each application in it answered (`T[n=f()]()`). A builtin
            // one is folded on the way up, so an application over it
            // (`h(len(vals))`) is offered its constant arguments.
            Some(applications) => context.answer_applications(&answered, &mut |function, args| {
                if let Some(value) =
                    mojito_types::param_expr::builtin_application_value(function, args)
                {
                    return value.map(Some);
                }
                let args: Option<Vec<ParamExpr>> = args
                    .iter()
                    .map(|arg| match arg.kind() {
                        ParamKind::DeclRef(binder) => bindings
                            .types
                            .get(binder)
                            .filter(|ty| !is_symbolic(ty))
                            .and_then(|ty| context.constant(CtValue::Type(ty.clone())).ok()),
                        ParamKind::TypeShape(ty) if is_symbolic(ty) => substitute_ty(ty, bindings)
                            .ok()
                            .filter(|ty| !is_symbolic(ty))
                            .and_then(|ty| context.constant(CtValue::Type(ty)).ok()),
                        _ => Some(arg.clone()),
                    })
                    .collect();
                Ok(args.and_then(|args| applications.answer(function, &args)))
            }),
            None => Ok(answered),
        })
        .and_then(|answered| match &bindings.layout {
            Some(oracle) => context.answer_applications(&answered, &mut |function, args| {
                if function == CURRENT_TARGET_FUNCTION {
                    return Ok(Some(CtValue::KgenTarget(Box::new(
                        oracle.target.kgen_target(),
                    ))));
                }
                let Some(query) = LayoutQuery::of_function(function) else {
                    return Ok(None);
                };
                if layout_failure.is_some() {
                    return Ok(None);
                }
                match layout_answer(oracle, query, args, bindings) {
                    Ok(answer) => Ok(answer.map(CtValue::Index)),
                    Err(error) => {
                        layout_failure = Some(error);
                        Ok(None)
                    }
                }
            }),
            None => Ok(answered),
        })
        .and_then(|answered| context.answer_builtin_applications(&answered))
        .map_err(|error| MonoError {
            kind: if matches!(error, ParamError::Reflect(_) | ParamError::Constraint(_))
                || (reached && matches!(error, ParamError::Arithmetic(_)))
            {
                MonoErrorKind::Instantiation
            } else {
                MonoErrorKind::Unsupported
            },
            function: None,
            construct: error.to_string(),
        })?;
    if let Some(error) = layout_failure {
        return Err(error);
    }
    Ok(replaced)
}

/// The constant the folded `replaced` denotes, or the error naming what
/// leaves it open.
/// Whether `expr` applies a function `applications` lowers.
fn applies_lowered(expr: &ParamExpr, applications: &Applications) -> bool {
    let mut applies = false;
    expr.visit(&mut |node| {
        applies |= matches!(node.kind(), ParamKind::Apply { function, .. }
            if applications.lowers(function));
    });
    applies
}

fn constant_of(replaced: &ParamExpr, bindings: &Bindings) -> Result<CtValue, MonoError> {
    // A construction whose fields all closed is the struct constant it
    // freezes to, as upstream folds one to its struct attribute.
    if let Some(frozen) = replaced.frozen_struct() {
        return Ok(frozen);
    }
    replaced.require_constant().map_err(|error| {
        let free = replaced.free_parameters();
        // A read of an erased argument fails the instance, as no later
        // substitution binds it.
        if let Some(removed) = free
            .iter()
            .find(|parameter| bindings.removed.contains(parameter))
        {
            return MonoError {
                kind: MonoErrorKind::Instantiation,
                function: None,
                construct: removed_parameter_read(removed),
            };
        }
        MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: free.first().map_or_else(
                || error.to_string(),
                |parameter| format!("unresolved value parameter `{}`", parameter.name),
            ),
        }
    })
}

/// The answer `oracle` gives the layout query `query` over the type its
/// `args` name, under the target they name, once `bindings` close both;
/// `None` while either is still symbolic.
fn layout_answer(
    oracle: &LayoutOracle,
    query: LayoutQuery,
    args: &[ParamExpr],
    bindings: &Bindings,
) -> Result<Option<i64>, MonoError> {
    let [subject, target] = args else {
        return Ok(None);
    };
    let Some(target) = target.as_constant() else {
        return Ok(None);
    };
    let ty = match subject.kind() {
        ParamKind::TypeShape(ty) => substitute_ty(ty, bindings)?,
        ParamKind::Constant(CtValue::Type(ty)) => ty.clone(),
        _ => return Ok(None),
    };
    if is_symbolic(&ty) {
        return Ok(None);
    }
    oracle.answer(query, &ty, target).map(Some)
}
