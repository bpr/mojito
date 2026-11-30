//! Source-annotation conversion into resolved checked types and origins.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_symbol::symbol::OverloadLookup;
use mojito_types::types::TyKind;
pub use mojito_types::types::splats_to;

impl Checker {
    /// The declaration that owns method `m`'s own binders, the
    /// `method_index`-th of struct `declaration` (a template or one of its
    /// specializations, which shares its template's): `Struct.method`, or
    /// an overloaded method's declaration-relative owner
    /// ([`mojito_symbol::symbol::declaration_owner`]), fixed before its
    /// signature is typed.
    pub(super) fn method_binder_owner(
        &self,
        declaration: &str,
        method_index: usize,
        m: &Method,
    ) -> String {
        let template =
            mojito_symbol::symbol::specialization_template(declaration).unwrap_or(declaration);
        let method = mojito_symbol::symbol::specialization_template(&m.name).unwrap_or(&m.name);
        let registered = lifecycle_method_name(m);
        let registered =
            mojito_symbol::symbol::specialization_template(registered).unwrap_or(registered);
        let overloaded = self
            .overload_sets
            .method_is_overloaded(&format!("{template}.{registered}"), m.params.len());
        if overloaded {
            return mojito_symbol::symbol::declaration_owner(
                &format!("{template}.{registered}"),
                method_index,
            );
        }
        format!("{template}.{method}")
    }

    /// The dtype a SIMD element-type argument names: a `DType.<name>` member,
    /// a `SIMD` type's or value's `dtype` (`Float64.dtype`, `x.dtype`), a
    /// `comptime` binding of one, or — symbolic while its declaration is a
    /// template — a `[dt: DType]` parameter in scope, bare or as `Self.dt`.
    pub(super) fn dtype_from_arg(
        &self,
        arg: &mojito_ast::ast::ParamArg,
    ) -> Result<SimdDtype, TypeError> {
        if let mojito_ast::ast::ParamArg::Value(Expr {
            kind: ExprKind::Member { object, field },
            ..
        }) = arg
        {
            // A leading-dot member (`.int32`) is `DType`'s, the slot's type.
            if let ExprKind::Identifier(ns) = &object.kind
                && (ns == LangItem::DType.linked() || ns == mojito_ast::ast::CONTEXTUAL_SENTINEL)
                && let Some(dtype) = Dtype::from_name(field)
            {
                return Ok(SimdDtype::Known(dtype));
            }
            if field == "dtype"
                && let Some(dtype) = self.dtype_constant(object, field)
            {
                return dtype;
            }
        }
        if let mojito_ast::ast::ParamArg::Value(Expr {
            kind: ExprKind::Identifier(name),
            ..
        }) = arg
            && let Some(dtype) = self.dtype_named(name)
        {
            return Ok(dtype);
        }
        // Any other compile-time expression of type `DType`
        // (`_uint_type_of_width[w]()`, a value's `x.dtype`, the enclosing
        // struct's `comptime` member `Self.integral_type`) is the value it
        // folds to, or that expression while its operands are open.
        if let mojito_ast::ast::ParamArg::Value(expr) = arg
            && matches!(
                expr.kind,
                ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Member { .. }
            )
        {
            let _lifting = self.lifting_position();
            match self.fold_ct_expr(expr) {
                Ok(value)
                    if let Some(dtype) = value
                        .as_constant()
                        .and_then(mojito_types::types::dtype_of_value) =>
                {
                    return Ok(SimdDtype::Known(dtype));
                }
                Ok(expr)
                    if expr.as_constant().is_none()
                        && expr.meta().as_value() == Some(&Ty::dtype()) =>
                {
                    return Ok(SimdDtype::Expr(expr));
                }
                _ => {
                    if let Some(application) = self
                        .lifted_application(expr)
                        .filter(|application| application.meta().as_value() == Some(&Ty::dtype()))
                    {
                        return Ok(SimdDtype::Expr(application));
                    }
                }
            }
        }
        // A run-time variable is no parameter value, as at the pin.
        if let mojito_ast::ast::ParamArg::Value(Expr {
            kind: ExprKind::Identifier(name),
            ..
        }) = arg
            && self.lookup(name).is_some()
        {
            return Err(TypeError::DynamicParameterValue);
        }
        Err(TypeError::BadDtype(match arg {
            mojito_ast::ast::ParamArg::Value(Expr {
                kind: ExprKind::Member { field, .. },
                ..
            }) => {
                format!("{}.{field}", LangItem::DType.name())
            }
            mojito_ast::ast::ParamArg::Value(Expr {
                kind: ExprKind::Identifier(name),
                ..
            }) => format!("'{name}' does not name a DType in scope"),
            _ => "a non-DType argument".to_string(),
        }))
    }

    /// The dtype a bare name denotes: a `comptime` binding of one, a module
    /// constant the declarations pass folded to one ahead of its statement,
    /// or a `[dt: DType]` parameter in scope — symbolic while its
    /// declaration is still a template. The binding table and the parameter
    /// scope agree here, so a `comptime d = dt` binding names the same lane
    /// its parameter does.
    pub(super) fn dtype_named(&self, name: &str) -> Option<SimdDtype> {
        if let Some(dtype) = self.comptime_dtype(name) {
            return Some(dtype.clone());
        }
        if self.lookup_tparam(name).is_none()
            && let Some(dtype) = self
                .module_values
                .get(name)
                .and_then(mojito_types::types::dtype_of_value)
        {
            return Some(SimdDtype::Known(dtype));
        }
        self.value_parameter_in_scope(name)
            .filter(|expr| expr.meta().as_value() == Some(&Ty::dtype()))
            .map(SimdDtype::Expr)
    }

    /// The dtype a local or module `comptime` binding named `name` holds,
    /// innermost scope first.
    pub(super) fn comptime_dtype(&self, name: &str) -> Option<&SimdDtype> {
        self.comptime_dtypes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .or_else(|| self.installed_comptime_dtype(name))
    }
}

/// The (canonicalized) `Ty` for a SIMD of `dtype`/`width`: a **width-1 `float64`**
/// is `Ty::float64()` (Mojo unifies `Float64` with `SIMD[DType.float64, 1]`).
pub(super) fn simd_ty(dtype: Dtype, width: i64) -> Ty {
    mojito_types::types::canonical_simd_ty(dtype, width)
}

/// [`simd_ty`] over slots that may still be symbolic.
pub(super) fn simd_of(dtype: SimdDtype, width: SimdWidth) -> Result<Ty, TypeError> {
    mojito_types::types::simd_ty_from_slots(dtype, width).map_err(param_error)
}

/// The scalar `Ty` a value-parameter type name denotes, or `None` if the name is
/// not a scalar type (so it is a trait, i.e. a type parameter). Used to classify
/// `[name: X]` as a value vs. type parameter.
pub(super) fn scalar_type_name(name: &str) -> Option<Ty> {
    ScalarKind::named(name).and_then(ScalarKind::ty)
}

/// The type-parameter scope of a parameter list, for resolving a bare `T`
/// annotation. Retaining the complete checked `TyKind::Param` is important for
/// callable bounds: a name-only/bounds-only scope would discard the signature
/// needed to type `f(...)` inside `[F: def(...) -> ...]`.
///
/// A type pack's list binder is keyed by its spread spelling, `*Ts`.
pub(super) fn type_scope(decls: &[ParamDecl]) -> HashMap<String, Ty> {
    decls
        .iter()
        .filter_map(|decl| type_parameter(decl).map(|ty| (decl.binder().name.to_string(), ty)))
        .collect()
}

/// The `TyKind::Param` a type binder's uses carry, `None` for a value binder.
pub(super) fn type_parameter(decl: &ParamDecl) -> Option<Ty> {
    match decl {
        ParamDecl::Type {
            bounds,
            callable_bound,
            ..
        } => Some(
            TyKind::Param {
                binder: decl.binder(),
                bounds: bounds.clone(),
                callable_bound: callable_bound.clone(),
                trait_param: None,
            }
            .into(),
        ),
        ParamDecl::Value { .. } | ParamDecl::Origin { .. } => None,
    }
}

/// A struct's own parameters, as the `TyArg`s they contribute to the struct's
/// `Self` type while its body is checked: a type parameter as `TyKind::Param`, a
/// value parameter as a reference to its declaration.
pub(super) fn params_as_args(decls: &[ParamDecl]) -> Vec<TyArg> {
    decls.iter().map(ParamDecl::own_argument).collect()
}

/// The reference to the value binder `decl`, typed `ty`.
pub(super) fn value_parameter(decl: &ParamDecl, ty: &Ty) -> CtValue {
    CtValue::Expr(value_parameter_expr(decl, ty))
}

/// The reference to the value binder `decl` typed `ty`, at the meta-type its
/// binder declares: a pack (`*values: Int`) or a raw list is a parameter list.
pub(super) fn value_parameter_expr(decl: &ParamDecl, ty: &Ty) -> ParamExpr {
    ParamContext::detached().decl_ref(
        decl.id().clone(),
        decl.name().trim_start_matches('*'),
        decl.with_value_type(ty.clone()).binder_meta(),
    )
}

/// The binder `slot` of a parameterized associated member or generic alias
/// `owner` declares: its own `[params]` are numbered by source position.
pub(super) fn member_binder(owner: &str, slot: usize, name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(&binder_owner(owner), slot),
        name: name.into(),
    }
}

/// The binder of argument `slot` of the `@always_inline("builtin")`
/// callable `symbol`, over which its folded body is stated
/// ([`super::Checker::fold_builtin_bodies`]): one owner per callable, apart
/// from its declared binders' own.
pub(super) fn builtin_body_binder(symbol: &str, slot: usize, name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(&format!("{BUILTIN_BODY_PREFIX}{symbol}"), slot),
        name: name.into(),
    }
}

/// The type-parameter scope a parameterized associated member's own
/// `[params]` open while its body is lowered ([`member_binder`] numbering).
/// `is_origin` tells whether a parameter (by its slot) is an origin binder
/// ([`Checker::origin_binder_at`]), which opens no type.
pub(super) fn member_type_scope(
    owner: &str,
    params: &[mojito_ast::ast::TypeParam],
    is_origin: impl Fn(usize) -> bool,
) -> HashMap<String, Ty> {
    params
        .iter()
        .enumerate()
        .filter(|(slot, p)| {
            !is_origin(*slot)
                && matches!(
                    super::constraints::assoc_param_kind(p),
                    super::constraints::AssocParamKind::Type
                )
        })
        .map(|(slot, p)| {
            (
                p.name.clone(),
                TyKind::Param {
                    binder: member_binder(owner, slot, &p.name),
                    bounds: p.bound_names().map(str::to_string).collect(),
                    callable_bound: None,
                    trait_param: None,
                }
                .into(),
            )
        })
        .collect()
}

/// A checker-made type parameter no declaration owns: a builtin
/// intrinsic's signature, a probe. Its spelling is its whole identity.
pub(super) fn synthetic_binder(name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(&format!("{SYNTHETIC_BINDER_PREFIX}{name}"), 0),
        name: name.into(),
    }
}

/// The binder `Some[spelling]` resolves to before a declaration owns it
/// ([`declare_existential`]): upstream's `__SomeImpl[Trait, ...]`, whose
/// `T` automatic parameterization has not yet made a parameter.
pub(super) fn existential_binder(spelling: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(&format!("{EXISTENTIAL_BINDER_PREFIX}Some[{spelling}]"), 0),
        name: format!("Some[{spelling}]").into(),
    }
}

/// [`existential_binder`] for `Some[Tr]` over the trait-valued binder
/// `trait_param`: identified by that binder, so two signatures' `Some[Tr]`
/// over different `Tr` binders are different parameters.
pub(super) fn trait_param_existential_binder(trait_param: &ParamRef) -> ParamRef {
    let ParamId { owner, slot } = &trait_param.id;
    ParamRef {
        id: ParamId::new(
            &format!("{EXISTENTIAL_BINDER_PREFIX}Some[{owner}.{slot}]"),
            0,
        ),
        name: format!("Some[{}]", trait_param.name).into(),
    }
}

/// `ty`, a parameter's whole type, with a `Some[Trait]` it spells bound
/// by an infer-only type binder of the declaration `owner` declaring
/// `decls`, pushed onto them: upstream's automatic parameterization of
/// `__SomeImpl[Trait, ...]`'s `T`, so `def f(x: Some[Intable])` is `def
/// f[T: Intable, //](x: T)`. Its slot is its position in `decls`, after
/// every declared binder and the earlier arguments' own, so each pass over
/// one signature mints the same binders. Any other type is kept, and one
/// spelling `Some` below its whole type (`List[Some[Writable]]`) is
/// refused.
pub(super) fn declare_existential(
    ty: Ty,
    owner: &str,
    decls: &mut Vec<ParamDecl>,
) -> Result<Ty, TypeError> {
    let unattached = |binder: &ParamRef| binder.id.owner.starts_with(EXISTENTIAL_BINDER_PREFIX);
    let TyKind::Param {
        binder,
        bounds,
        callable_bound,
        trait_param,
    } = ty.kind()
    else {
        let nested = mojito_types::types::mentions_open(
            &ty,
            &|ty| matches!(ty.kind(), TyKind::Param { binder, .. } if unattached(binder)),
        );
        return if nested {
            Err(TypeError::Unsupported(format!(
                "'Some[...]' is supported only as a parameter's whole type, not inside '{ty}'"
            )))
        } else {
            Ok(ty)
        };
    };
    if !unattached(binder) {
        return Ok(ty);
    }
    let declared = ParamRef {
        id: ParamId::new(&binder_owner(owner), decls.len()),
        name: binder.name.clone(),
    };
    decls.push(ParamDecl::Type {
        id: declared.id.clone(),
        name: binder.name.to_string(),
        bounds: bounds.clone(),
        trait_param: trait_param.as_deref().cloned(),
        callable_bound: callable_bound.clone(),
        default: None,
        infer_only: true,
        variadic: false,
        constraints: Vec::new(),
    });
    Ok(TyKind::Param {
        binder: declared,
        bounds: bounds.clone(),
        callable_bound: callable_bound.clone(),
        trait_param: trait_param.clone(),
    }
    .into())
}

/// The reference to the value binder `id` spelled `name`, typed `ty`.
pub(super) fn value_binder_expr(id: ParamId, name: &str, ty: &Ty) -> ParamExpr {
    ParamContext::detached().decl_ref(
        id,
        name.trim_start_matches('*'),
        mojito_types::param_expr::MetaTy::value(ty.clone()),
    )
}

/// The declaration that owns a name's parameter binders: the template, so a
/// `$` clone shares its template's parameters rather than minting fresh ones.
pub(super) fn binder_owner(name: &str) -> String {
    mojito_symbol::symbol::specialization_template(name)
        .unwrap_or(name)
        .to_string()
}

/// The checker's diagnostic for a parameter-expression error.
pub(super) fn param_error(error: mojito_types::param_expr::ParamError) -> TypeError {
    use mojito_types::param_expr::ParamError;
    TypeError::NotComptime(match error {
        ParamError::Arithmetic(message) | ParamError::Unsupported(message) => message,
        other => other.to_string(),
    })
}

/// The variadic packs a declaration's own binders open, type and value
/// packs alike, as the parameter-list references an element of the pack
/// indexes: what upstream types a `TypeList` or a `ParameterList`.
pub(super) fn pack_scope(decls: &[ParamDecl]) -> HashMap<String, ParamExpr> {
    decls
        .iter()
        .filter(|decl| !decl.is_pack_list())
        .filter_map(|decl| match decl {
            ParamDecl::Type {
                name,
                variadic: true,
                ..
            }
            | ParamDecl::Value {
                name,
                variadic: true,
                ..
            } => Some((
                name.trim_start_matches('*').to_string(),
                pack_list_expr(decls, decl).unwrap_or_else(|| {
                    ParamContext::detached().decl_ref(
                        decl.id().clone(),
                        name.trim_start_matches('*'),
                        decl.binder_meta(),
                    )
                }),
            )),
            _ => None,
        })
        .collect()
}

/// The reference to the implicit list binder (`vs.values`, `Ts.values`)
/// the pack `decl` of `decls` declares, which an element, a length, or a
/// forwarded list of the pack reads. `None` for any other binder.
pub(super) fn pack_list_expr(decls: &[ParamDecl], decl: &ParamDecl) -> Option<ParamExpr> {
    let list = ParamDecl::pack_list(decls, decl)?;
    Some(list.list_reference(list.id()))
}

/// The value-parameter scope a declaration's own binders open: a callable
/// binder's included, which a body reads as its parameter reference too,
/// and a pack's, a pack of callables among them, as its visible binder
/// (`vs: ParameterList[T, vs.values]`, `Ts: TypeList[Tr, Ts.values]`),
/// whose list [`pack_scope`] maps the same name to. An origin binder is a
/// value of its [`ParamDecl::origin_value_ty`], as upstream's is.
pub(super) fn value_scope(decls: &[ParamDecl]) -> HashMap<String, ParamExpr> {
    decls
        .iter()
        .filter(|decl| !decl.is_pack_list())
        .filter_map(|decl| match decl {
            ParamDecl::Value { name, ty, .. } if decl.pack_list_ref().is_some() => Some((
                name.trim_start_matches('*').to_string(),
                value_parameter_expr(decl, ty),
            )),
            ParamDecl::Value {
                name,
                ty,
                callable_default: None,
                ..
            } if !decl.binds_callables() => Some((
                name.trim_start_matches('*').to_string(),
                value_parameter_expr(decl, ty),
            )),
            ParamDecl::Value {
                name,
                ty,
                variadic: false,
                ..
            } if decl.binds_callables() => Some((name.clone(), value_parameter_expr(decl, ty))),
            ParamDecl::Origin { name, .. } => decl
                .origin_value_ty()
                .map(|ty| (name.clone(), value_parameter_expr(decl, &ty))),
            _ => None,
        })
        .collect()
}

/// The substitution mapping a struct's type binders to a value's type
/// arguments (`[T] @ [Int]` ⟹ `{T: Int}`). Value parameters/arguments are
/// skipped (they never appear in a type). Empty for a non-generic struct.
pub(super) fn struct_subst(decls: &[ParamDecl], targs: &[TyArg]) -> TySubst {
    mojito_types::types::struct_argument_substitution(decls, targs)
}

/// The owner spelling every [`synthetic_binder`] starts with.
const SYNTHETIC_BINDER_PREFIX: &str = "$synthetic:";

/// The owner spelling every [`existential_binder`] starts with.
const EXISTENTIAL_BINDER_PREFIX: &str = "$existential:";

/// The owner spelling every [`builtin_body_binder`] starts with.
const BUILTIN_BODY_PREFIX: &str = "$builtin:";
