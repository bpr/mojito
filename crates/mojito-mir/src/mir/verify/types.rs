//! Type-level verification rules: compatibility, checked-type
//! instantiation, and iterator-result adapters.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::param_expr::{ParamBindings, ParamContext, ParamExpr};
use mojito_types::types::TyKind;
use mojito_types::types::{FuncTy, TySubst};

pub(super) fn declared<'a>(
    declarations: &'a MirDeclarations,
    callee: &str,
) -> Option<&'a MirFunctionDeclaration> {
    declarations.function(callee)
}

pub(super) fn contains_runtime_pack(ty: &Ty) -> bool {
    match ty.kind() {
        TyKind::RuntimePack(_) => true,
        TyKind::ComptimeList(inner)
        | TyKind::PopArray { element: inner, .. }
        | TyKind::KgenPointer { element: inner, .. }
        | TyKind::Ref(mojito_types::origin::RefTy {
            referent: inner, ..
        }) => contains_runtime_pack(inner),
        pointer if let Some((inner, _)) = pointer.pointer_layout() => contains_runtime_pack(inner),
        TyKind::Tuple(elements)
        | TyKind::Variant(elements)
        | TyKind::Overload(elements)
        | TyKind::LitRefPack { elements, .. } => elements.iter().any(contains_runtime_pack),
        struct_ty if let Some((_, arguments)) = struct_ty.as_non_simd_struct() => {
            arguments.iter().any(|argument| match argument {
                mojito_types::types::TyArg::Ty(inner) => contains_runtime_pack(inner),
                mojito_types::types::TyArg::Val(_) | mojito_types::types::TyArg::Origin(..) => {
                    false
                }
            })
        }
        TyKind::Assoc { base, .. } => contains_runtime_pack(base),
        TyKind::Func(_) | TyKind::GenericFunc(_) => ty
            .callable()
            .is_some_and(|func| func.types().any(contains_runtime_pack)),
        _ => false,
    }
}

pub(super) fn instantiate_checked_type(
    ty: &Ty,
    type_arguments: &TySubst,
    value_arguments: &HashMap<String, ParamExpr>,
    bound_values: &HashSet<String>,
) -> Result<Ty, String> {
    Ok(match ty.kind() {
        TyKind::Param {
            binder,
            bounds,
            callable_bound,
            trait_param,
        } => type_arguments.get(&binder.id).cloned().unwrap_or_else(|| {
            TyKind::Param {
                binder: binder.clone(),
                bounds: bounds.clone(),
                callable_bound: callable_bound.clone(),
                trait_param: trait_param.clone(),
            }
            .into()
        }),
        TyKind::Dependent(dependent) => {
            let context = ParamContext::detached();
            let bindings = ParamBindings::from_named_values(&context, value_arguments);
            let expr = match dependent.selection() {
                Some((elements, index)) => {
                    let elements = elements
                        .iter()
                        .map(|element| {
                            instantiate_checked_type(
                                element,
                                type_arguments,
                                value_arguments,
                                bound_values,
                            )
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    context
                        .replace(index, &bindings)
                        .and_then(|index| context.fold(&index))
                        .and_then(|index| {
                            context.select_as(elements, &index, dependent.expr().meta())
                        })
                }
                None => context.replace(dependent.expr(), &bindings),
            }
            .map_err(|error| error.to_string())?;
            let instantiated = DependentType::resolve(expr);
            if let TyKind::Dependent(residual) = instantiated.kind() {
                let mut referenced = HashSet::new();
                residual.expr().referenced_parameters(&mut referenced);
                if referenced.is_empty() {
                    return Err(
                        "dependent index did not evaluate to a compile-time value".to_string()
                    );
                }
                let mut unbound: Vec<_> = referenced.difference(bound_values).cloned().collect();
                unbound.sort();
                if !unbound.is_empty() {
                    return Err(format!(
                        "dependent index references unsubstituted parameter(s): {}",
                        unbound.join(", ")
                    ));
                }
            }
            instantiated
        }
        struct_ty if let Some((name, arguments)) = struct_ty.as_non_simd_struct() => {
            ty.reusing(TyKind::Struct(
                name.clone(),
                arguments
                    .iter()
                    .map(|argument| {
                        instantiate_checked_argument(
                            argument,
                            type_arguments,
                            value_arguments,
                            bound_values,
                        )
                    })
                    .collect::<Result<Vec<_>, String>>()?,
            ))
        }
        TyKind::ComptimeList(element) => TyKind::ComptimeList(instantiate_checked_type(
            element,
            type_arguments,
            value_arguments,
            bound_values,
        )?)
        .into(),
        TyKind::ParamList(element) => TyKind::ParamList(instantiate_checked_type(
            element,
            type_arguments,
            value_arguments,
            bound_values,
        )?)
        .into(),
        TyKind::Tuple(elements) => TyKind::Tuple(
            elements
                .iter()
                .map(|ty| {
                    instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
        .into(),
        TyKind::RuntimePack(elements) => TyKind::RuntimePack(
            elements
                .iter()
                .map(|ty| {
                    instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
        .into(),
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => TyKind::LitRefPack {
            elements: elements
                .iter()
                .map(|ty| {
                    instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                })
                .collect::<Result<Vec<_>, _>>()?,
            origin: origin.clone(),
            mutability: mutability.clone(),
        }
        .into(),
        TyKind::PopArray { size, element } => TyKind::PopArray {
            size: size
                .try_map(|size| {
                    let context = ParamContext::detached();
                    let bindings = ParamBindings::from_named_values(&context, value_arguments);
                    context
                        .replace(size, &bindings)
                        .and_then(|size| context.fold(&size))
                })
                .map_err(|error| error.to_string())?,
            element: instantiate_checked_type(
                element,
                type_arguments,
                value_arguments,
                bound_values,
            )?,
        }
        .into(),
        TyKind::VariadicPack(element) => TyKind::VariadicPack(instantiate_checked_type(
            element,
            type_arguments,
            value_arguments,
            bound_values,
        )?)
        .into(),
        TyKind::Variant(elements) => TyKind::Variant(
            elements
                .iter()
                .map(|ty| {
                    instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
        .into(),
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&mojito_types::origin::RefTy {
                referent: instantiate_checked_type(
                    &reference.referent,
                    type_arguments,
                    value_arguments,
                    bound_values,
                )?,
                address_space: instantiate_address_space(
                    &reference.address_space,
                    value_arguments,
                )?,
                ..reference
            })
        }
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(
            instantiate_checked_type(element, type_arguments, value_arguments, bound_values)?,
            instantiate_address_space(address_space, value_arguments)?,
        ),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = instantiate_checked_type(
                &reference.referent,
                type_arguments,
                value_arguments,
                bound_values,
            )?;
            reference.address_space =
                instantiate_address_space(&reference.address_space, value_arguments)?;
            Ty::lit_ref(reference)
        }
        TyKind::Assoc { base, name, args } => TyKind::Assoc {
            base: instantiate_checked_type(base, type_arguments, value_arguments, bound_values)?,
            name: name.clone(),
            args: args
                .iter()
                .map(|argument| {
                    instantiate_checked_argument(
                        argument,
                        type_arguments,
                        value_arguments,
                        bound_values,
                    )
                })
                .collect::<Result<Vec<_>, String>>()?,
        }
        .into(),
        TyKind::Overload(candidates) => TyKind::Overload(
            candidates
                .iter()
                .map(|ty| {
                    instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
        .into(),
        TyKind::Func(func) => {
            let FuncTy {
                environment,
                params,
                names,
                ret,
                required,
                variadic,
                kw_variadic,
                positional_only,
                keyword_only,
                raises,
                error,
                conventions,
                ref_params,
                ref_return,
                transfers,
            } = &**func;
            TyKind::Func(Box::new(FuncTy {
                environment: environment.clone(),
                params: params
                    .iter()
                    .map(|ty| {
                        instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                names: names.clone(),
                ret: instantiate_checked_type(ret, type_arguments, value_arguments, bound_values)?,
                required: required.clone(),
                variadic: variadic
                    .as_ref()
                    .map(|ty| {
                        instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                    })
                    .transpose()?,
                kw_variadic: kw_variadic
                    .as_ref()
                    .map(|ty| {
                        instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                    })
                    .transpose()?,
                positional_only: *positional_only,
                keyword_only: *keyword_only,
                raises: *raises,
                error: error
                    .as_ref()
                    .map(|ty| {
                        instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                    })
                    .transpose()?,
                conventions: conventions.clone(),
                ref_params: ref_params.clone(),
                ref_return: ref_return.clone(),
                transfers: transfers.clone(),
            }))
            .into()
        }
        // Nested generic callable contracts own their own binder scope. The
        // outer verifier validates that scope recursively; retaining it is
        // sound and avoids capturing same-spelled outer substitution names.
        TyKind::GenericFunc(_) => ty.clone(),
        _ => ty.clone(),
    })
}

/// One application argument of a struct or associated member under
/// [`instantiate_checked_type`]: a residual value argument binds through
/// the same replacement the checker used, so an erased instance compares
/// canonical expressions, not spellings.
fn instantiate_checked_argument(
    argument: &TyArg,
    type_arguments: &TySubst,
    value_arguments: &HashMap<String, ParamExpr>,
    bound_values: &HashSet<String>,
) -> Result<TyArg, String> {
    match argument {
        TyArg::Ty(ty) => {
            instantiate_checked_type(ty, type_arguments, value_arguments, bound_values)
                .map(TyArg::Ty)
        }
        TyArg::Val(_) => {
            let context = ParamContext::detached();
            let bindings = ParamBindings::from_named_values(&context, value_arguments);
            mojito_types::types::replace_argument_parameters(&context, argument, &bindings)
                .map_err(|error| error.to_string())
        }
        TyArg::Origin(origin, ..) => Ok(TyArg::origin(origin.clone())),
    }
}

/// A pointer's address-space slot at a checked instance's value
/// arguments, as a `!pop.array`'s size closes.
fn instantiate_address_space(
    address_space: &mojito_types::types::AddressSpaceSlot,
    value_arguments: &HashMap<String, ParamExpr>,
) -> Result<mojito_types::types::AddressSpaceSlot, String> {
    address_space
        .try_map(|space| {
            let context = ParamContext::detached();
            let bindings = ParamBindings::from_named_values(&context, value_arguments);
            context
                .replace(space, &bindings)
                .and_then(|space| context.fold(&space))
        })
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_ast::ast::InfixOp;
    use mojito_types::ct::CtValue;
    use mojito_types::param_expr::{MetaTy, ParamExpr, ParamId};
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::TyArg;

    fn validate_unscoped(ty: &Ty) -> Result<(), String> {
        super::super::calls::validate_dependent_bindings_in(ty, &HashSet::new())
    }

    fn sized(size: ParamExpr) -> Ty {
        TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::expr(size)]).into()
    }

    fn plus(context: &ParamContext, parameter: &ParamExpr, offset: i64) -> ParamExpr {
        context
            .infix(
                InfixOp::Add,
                parameter,
                &context
                    .constant(CtValue::Int(offset))
                    .expect("an Int is a constant"),
            )
            .expect("Int + Int builds")
    }

    /// A parameter occurring on both sides is not a wildcard: two residual
    /// sizes over the same binder are compatible only as one canonical node.
    #[test]
    fn distinct_residual_sizes_are_not_compatible() {
        let context = ParamContext::new();
        let n = context.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
        let m = context.decl_ref(ParamId::new("g", 0), "m", MetaTy::int());
        assert!(types_compatible(
            &sized(plus(&context, &n, 1)),
            &sized(plus(&context, &n, 1))
        ));
        assert!(!types_compatible(
            &sized(plus(&context, &n, 1)),
            &sized(plus(&context, &n, 2))
        ));
        // Residuals over different binders are an instance binding's to
        // relate, so the verifier does not judge them.
        assert!(types_compatible(
            &sized(plus(&context, &n, 1)),
            &sized(plus(&context, &m, 1))
        ));
        // A bound residual re-folds and then compares as a constant.
        let bound = instantiate_checked_type(
            &sized(plus(&context, &n, 1)),
            &HashMap::new(),
            &HashMap::from([(
                "n".to_string(),
                context.constant(CtValue::Int(3)).expect("closed"),
            )]),
            &HashSet::new(),
        )
        .expect("instantiation");
        assert_eq!(
            bound,
            TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::value(CtValue::Int(4))])
        );
    }

    #[test]
    fn signature_slots_and_holes_are_checked_at_the_mir_boundary() {
        let context = ParamContext::new();
        let dangling = sized(context.index_ref(0, 0, MetaTy::int()));
        assert!(
            validate_unscoped(&dangling)
                .is_err_and(|finding| finding.contains("names no enclosing binder"))
        );
        let hole = sized(context.hole(mojito_types::param_expr::HoleKind::Unbound, MetaTy::int()));
        assert!(
            validate_unscoped(&hole)
                .is_err_and(|finding| finding.contains("cannot cross into MIR"))
        );
        // A symbolic lane width crosses as a parameter expression; a hole
        // in it is the same boundary error as anywhere else.
        let symbolic = |width: mojito_types::param_expr::ParamExpr| {
            Ty::simd(
                mojito_types::types::SimdDtype::Known(mojito_ast::ast::Dtype::Int32),
                mojito_types::types::SimdWidth::Expr(
                    mojito_types::types::simd_length_converted(
                        &context,
                        "SIMDLength.__init__$ov$Int",
                        &width,
                    )
                    .expect("an Int converts"),
                ),
            )
        };
        assert!(
            validate_unscoped(&symbolic(context.decl_ref(
                mojito_types::param_expr::ParamId::new("f", 0),
                "width",
                MetaTy::int(),
            )))
            .is_ok()
        );
        assert!(
            validate_unscoped(&symbolic(
                context.hole(mojito_types::param_expr::HoleKind::Unbound, MetaTy::int())
            ))
            .is_err_and(|finding| finding.contains("cannot cross into MIR"))
        );
    }

    /// An erased argument agrees with any argument at its position of an
    /// instance of the same template, in either direction; the kept
    /// arguments still compare.
    #[test]
    fn an_erased_struct_argument_agrees_with_every_instance() {
        let pair = |name: &str, a: CtValue, b: CtValue| -> Ty {
            TyKind::Struct(SymbolRef::new(name), vec![TyArg::value(a), TyArg::value(b)]).into()
        };
        let erased = pair(
            "Pair$mono$V$REMOVED$ARG$V2",
            CtValue::RemovedArg,
            CtValue::Int(2),
        );
        let first = pair("Pair$mono$V1$V2", CtValue::Int(1), CtValue::Int(2));
        let other = pair("Pair$mono$V1$V3", CtValue::Int(1), CtValue::Int(3));
        assert!(types_compatible(&first, &erased));
        assert!(types_compatible(&erased, &first));
        assert!(!types_compatible(&other, &erased));
        assert!(!types_compatible(
            &erased,
            &pair("Other$mono$V1$V2", CtValue::Int(1), CtValue::Int(2))
        ));
    }

    #[test]
    fn a_numeric_literal_is_compatible_only_with_its_own_type() {
        let five = Ty::int_literal_of(&mojito_common::literal::IntLiteral::from(5));
        let six = Ty::int_literal_of(&mojito_common::literal::IntLiteral::from(6));
        assert!(types_compatible(&five, &five));
        assert!(!types_compatible(&five, &six));
        assert!(!types_compatible(&five, &Ty::int()));
        assert!(!types_compatible(&five, &Ty::float64()));
        assert!(!types_compatible(&Ty::int(), &five));
    }

    #[test]
    fn a_string_literal_is_compatible_only_with_its_own_type() {
        let a = Ty::string_literal_of("a");
        let b = Ty::string_literal_of("b");
        assert!(types_compatible(&a, &a));
        assert!(!types_compatible(&a, &b));
        assert!(!types_compatible(&b, &a));
        assert!(!types_compatible(&a, &Ty::new(TyKind::KgenString)));
    }
}
