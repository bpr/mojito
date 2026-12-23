//! Type-level verification rules: a callee's declaration and the types
//! holding a run-time pack.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::TyKind;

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

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_ast::ast::InfixOp;
    use mojito_types::ct::CtValue;
    use mojito_types::param_expr::{MetaTy, ParamContext, ParamExpr, ParamId};
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::TyArg;

    fn validate_unscoped(ty: &Ty) -> Result<(), String> {
        validate_dependent_bindings_in(ty, &HashSet::new())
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
