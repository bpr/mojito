//! Source-annotation conversion into resolved checked types and origins.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::param::PayloadBinder;
use mojito_dialect::kgen::types::{ParamType, ParamTypeBody, SimdDtypeSlot, SimdWidthSlot};
use mojito_dialect::lit::application::{dtype_slot, width_slot};
use mojito_dialect::types::PayloadDtype;
use mojito_symbol::symbol::OverloadLookup;
use pliron::printable::Printable;

impl Checker<'_> {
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
                    if expr.as_constant().is_none() && expr.meta().is_value_of(&Ty::dtype()) =>
                {
                    return Ok(SimdDtype::Expr(expr));
                }
                _ => {
                    if let Some(application) = self
                        .lifted_application(expr)
                        .filter(|application| application.meta().is_value_of(&Ty::dtype()))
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
            && self.binds(name)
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
            .filter(|expr| expr.meta().is_value_of(&Ty::dtype()))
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

    /// `SIMD[dtype, width]`, of slots that may still be symbolic.
    pub(super) fn simd_of(
        &self,
        dtype: &SimdDtype,
        width: &SimdWidth,
    ) -> Result<AstType, TypeError> {
        let dtype = match dtype {
            SimdDtype::Known(dtype) => SimdDtypeSlot::Known(PayloadDtype(*dtype)),
            SimdDtype::Expr(expr) => {
                dtype_slot(self.ctx, held(self.seam.key(expr))?).map_err(param_error)?
            }
        };
        let width = match width {
            SimdWidth::Known(lanes) => SimdWidthSlot::Known(*lanes),
            SimdWidth::Expr(length) => {
                width_slot(self.ctx, held(self.seam.key(length))?).map_err(param_error)?
            }
        };
        held(
            AstType::vector(self.ctx, &dtype, &width)
                .ok_or_else(|| format!("no `{}` holds the lane", LangItem::Simd.name())),
        )
    }

    /// The type-parameter scope of a parameter list, for resolving a bare `T`
    /// annotation. Each holds its callable bound's signature, by which `f(...)`
    /// inside `[F: def(...) -> ...]` is typed.
    ///
    /// A type pack's list binder is keyed by its spread spelling, `*Ts`.
    pub(super) fn type_scope(
        &self,
        decls: &[ParamDecl],
    ) -> Result<HashMap<String, AstType>, TypeError> {
        decls
            .iter()
            .filter_map(|decl| {
                self.type_parameter(decl)
                    .transpose()
                    .map(|ty| Ok((decl.binder().name.to_string(), ty?)))
            })
            .collect()
    }

    /// The type a use of the type binder `decl` has. `None` for a value
    /// binder.
    pub(super) fn type_parameter(&self, decl: &ParamDecl) -> Result<Option<AstType>, TypeError> {
        let ParamDecl::Type {
            bounds,
            callable_bound,
            trait_param,
            ..
        } = decl
        else {
            return Ok(None);
        };
        let body = ParamTypeBody::Binder {
            binder: PayloadBinder::from_ref(&decl.binder()),
            bounds: bounds.clone(),
            callable_bound: self
                .optional_handle(callable_bound.as_ref())?
                .map(TypeHandle::from),
            trait_param: trait_param.as_ref().map(PayloadBinder::from_ref),
        };
        Ok(Some(AstType::param(self.ctx, body)))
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
        &self,
        ty: AstType,
        owner: &str,
        decls: &mut Vec<ParamDecl>,
    ) -> Result<AstType, TypeError> {
        let ctx = self.ctx;
        let unattached = |ty: AstType| {
            let held = ty.dyn_cast::<ParamType>(ctx)?;
            let ParamTypeBody::Binder { binder, .. } = &held.0 else {
                return None;
            };
            binder
                .owner
                .starts_with(EXISTENTIAL_BINDER_PREFIX)
                .then(|| held.0.clone())
        };
        let Some(ParamTypeBody::Binder {
            binder,
            bounds,
            callable_bound,
            trait_param,
        }) = unattached(ty)
        else {
            let nested =
                !ty.is_type_parameter(ctx) && ty.mentions(ctx, &|ty| unattached(ty).is_some());
            return if nested {
                Err(TypeError::Unsupported(format!(
                    "'Some[...]' is supported only as a parameter's whole type, not inside '{}'",
                    self.spelled_type(ty)
                )))
            } else {
                Ok(ty)
            };
        };
        let declared = ParamDecl::Type {
            id: ParamId::new(&binder_owner(owner), decls.len()),
            name: binder.name,
            bounds,
            trait_param: trait_param
                .map(|binder| binder.reference())
                .transpose()
                .map_err(|error| TypeError::InvariantViolation(error.disp(ctx).to_string()))?,
            callable_bound: callable_bound
                .map(|bound| self.held_type(bound))
                .transpose()?,
            default: None,
            infer_only: true,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        };
        let bound = self.type_parameter(&declared)?.unwrap_or(ty);
        decls.push(declared);
        Ok(bound)
    }
}

/// The scalar type a value-parameter type name denotes, or `None` if the name is
/// not a scalar type (so it is a trait, i.e. a type parameter). Used to classify
/// `[name: X]` as a value vs. type parameter.
pub(super) fn scalar_type_name(ctx: &Context, name: &str) -> Option<AstType> {
    match ScalarKind::named(name)? {
        ScalarKind::Int => Some(AstType::int(ctx)),
        ScalarKind::UInt => Some(AstType::uint(ctx)),
        ScalarKind::Float64 => Some(AstType::scalar(ctx, Dtype::Float64)),
        ScalarKind::Bool => Some(AstType::bool(ctx)),
        ScalarKind::IntLiteral | ScalarKind::FloatLiteral | ScalarKind::StringLiteral => None,
    }
}

/// A struct's own parameters, as the arguments they contribute to the struct's
/// `Self` type while its body is checked: each a reference to its declaration.
pub(super) fn params_as_args(decls: &[ParamDecl]) -> Vec<TyArg> {
    ParamDecl::self_arguments(decls)
}

/// The reference to the value binder `decl`, at the meta-type it declares: a
/// pack (`*values: Int`) or a raw list is a parameter list.
pub(super) fn value_parameter_expr(decl: &ParamDecl) -> ParamExpr {
    ParamContext::shared().decl_ref(
        decl.id().clone(),
        decl.name().trim_start_matches('*'),
        decl.binder_meta(),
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
    ctx: &Context,
    owner: &str,
    params: &[mojito_ast::ast::TypeParam],
    is_origin: impl Fn(usize) -> bool,
) -> HashMap<String, AstType> {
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
                AstType(super::constraints::type_parameter_handle(
                    ctx,
                    &member_binder(owner, slot, &p.name),
                    p.bound_names().map(str::to_string).collect(),
                )),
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
/// ([`super::Checker::declare_existential`]): upstream's `__SomeImpl[Trait, ...]`, whose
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

/// The reference to the value binder `id` spelled `name`, of the type `meta`.
pub(super) fn value_binder_expr(id: ParamId, name: &str, meta: MetaTy) -> ParamExpr {
    ParamContext::shared().decl_ref(id, name.trim_start_matches('*'), meta)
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
                    ParamContext::shared().decl_ref(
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
                value_parameter_expr(decl),
            )),
            ParamDecl::Value {
                name,
                ty,
                callable_default: None,
                ..
            } if !decl.binds_callables() => Some((
                name.trim_start_matches('*').to_string(),
                value_parameter_expr(decl),
            )),
            ParamDecl::Value {
                name,
                ty,
                variadic: false,
                ..
            } if decl.binds_callables() => Some((name.clone(), value_parameter_expr(decl))),
            ParamDecl::Origin { name, .. } => decl
                .origin_value_ty()
                .map(|_| (name.clone(), value_parameter_expr(decl))),
            _ => None,
        })
        .collect()
}

/// The owner spelling every [`synthetic_binder`] starts with.
const SYNTHETIC_BINDER_PREFIX: &str = "$synthetic:";

/// The owner spelling every [`existential_binder`] starts with.
const EXISTENTIAL_BINDER_PREFIX: &str = "$existential:";

/// The owner spelling every [`builtin_body_binder`] starts with.
const BUILTIN_BODY_PREFIX: &str = "$builtin:";
