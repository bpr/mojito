//! A declaration's parameter list as the check builds it, and the scope it
//! opens.

use super::origins::MLIR_ORIGIN_BINDER;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::call::CompileTimeParam;
use mojito_types::origin::Mutability;
use mojito_types::param_expr::ParamBindings;
use mojito_types::types::OriginKind;

impl Checker<'_> {
    /// The parameters of `outer`, then those of `own`, as a declaration inside
    /// another names both.
    pub(super) fn joined_params(&self, outer: &TableParams, own: &TableParams) -> TableParams {
        if own.is_empty(self.ctx) {
            return outer.clone();
        }
        let mut list = outer.list(self.ctx);
        list.extend(&own.generator(self.ctx));
        TableParams::of(self.ctx, list)
    }

    /// The parameters of `params` a call binds by position
    /// ([`DeclaredParam::is_argument`]).
    pub(super) fn argument_params(&self, params: &TableParams) -> TableParams {
        let list = params.list(self.ctx);
        if (list.params(self.ctx).params().iter()).all(DeclaredParam::is_argument) {
            return params.clone();
        }
        TableParams::of(
            self.ctx,
            list.filtered(self.ctx, DeclaredParam::is_argument),
        )
    }

    /// The type of a function of the signature type `func` that declares
    /// `params`: a generator over them, or `func` itself when there are none.
    pub(super) fn function_over(&self, params: &TableParams, func: AstType) -> AstType {
        if params.is_empty(self.ctx) {
            return func;
        }
        AstType(params.list(self.ctx).over(self.ctx, func.0))
    }

    /// `parameter` alone, for a rule that reads a declared one.
    pub(super) fn sole_param(&self, parameter: Parameter) -> TableParams {
        let mut list = ParamList::new(self.ctx);
        list.declare(parameter);
        TableParams::of(self.ctx, list)
    }

    /// A use of the parameter `param`'s value ([`DeclaredParam::read`]).
    pub(super) fn param_read(&self, param: &DeclaredParam<'_>) -> Result<ParamExpr, TypeError> {
        held(self.seam.param(param.read(self.ctx)))
    }

    /// What a value of the parameter `param` is.
    pub(super) fn binder_meta(&self, param: &DeclaredParam<'_>) -> Result<MetaTy, TypeError> {
        (self.param_read(param)).map(|read| read.meta().clone())
    }

    /// The type of the value parameter `param`, or the trait of a type one.
    pub(super) fn declared_type(&self, param: &DeclaredParam<'_>) -> Result<Ty, TypeError> {
        self.held_type(AstType(param.input))
    }

    /// The argument that leaves `param` for a later one to decide
    /// ([`DeclaredParam::unsolved`]).
    pub(super) fn unsolved_argument(&self, param: &DeclaredParam<'_>) -> Result<TyArg, TypeError> {
        (self.binder_meta(param)).map(|meta| TyArg::expr(self.param_context.unsolved(meta)))
    }

    /// The argument that leaves the type or value parameter `param` for a later
    /// phase to bind ([`DeclaredParam::deferred`]).
    pub(super) fn deferred_argument(&self, param: &DeclaredParam<'_>) -> Result<TyArg, TypeError> {
        self.param_read(param).map(TyArg::expr)
    }

    /// The argument that is the parameter `param` itself
    /// ([`DeclaredParam::own_argument`]).
    pub(super) fn own_argument(&self, param: &DeclaredParam<'_>) -> Result<TyArg, TypeError> {
        held(self.seam.arguments(&[param.own_argument(self.ctx)]))
            .map(|mut arguments| arguments.remove(0))
    }

    /// The parameters themselves as arguments, upstream's `Self`
    /// ([`DeclaredParams::own_arguments`]).
    pub(super) fn own_arguments(
        &self,
        params: &DeclaredParams<'_>,
    ) -> Result<Vec<TyArg>, TypeError> {
        held(self.seam.arguments(&params.own_arguments(self.ctx)))
    }

    /// The `where` clauses the parameters of `params` carry.
    pub(super) fn clauses(
        &self,
        params: &DeclaredParams<'_>,
    ) -> Result<Vec<GenericConstraint>, TypeError> {
        (params.params().iter())
            .flat_map(DeclaredParam::clauses)
            .map(|clause| held(self.seam.constraint(clause)))
            .collect()
    }

    /// The argument `argument` binds the parameter `param` to, as an
    /// application spells it: a type's shape, a value's constant, and an
    /// origin's attribute, a value of the parameter's `Origin` type at that
    /// origin, as upstream's `#kgen.bind_params` binds a `!lit.origin`.
    pub(super) fn argument_expr(
        &self,
        param: &DeclaredParam<'_>,
        argument: &TyArg,
    ) -> Result<ParamExpr, TypeError> {
        match argument {
            TyArg::Ty(ty) => Ok(self.param_context.type_shape(ty.clone())),
            TyArg::Val(_) => (argument.value_expr())
                .ok_or_else(|| param_error(ParamError::NotConstant(argument.to_string()))),
            TyArg::Origin(origin, ..) => {
                let key = held(self.seam.origin_key(origin))?;
                let ty = param.origin_argument_type(self.ctx, key).ok_or_else(|| {
                    param_error(ParamError::TypeMismatch {
                        operation: "parameter binding".to_string(),
                        expected: format!("an origin binder for '{origin}'"),
                        found: param.pog.name.clone(),
                    })
                })?;
                let ty = self.held_type(AstType(ty))?;
                Ok(self.param_context.origin(origin.clone(), ty))
            }
        }
    }

    /// `expr` with each origin parameter of `params` replaced by the origin
    /// `arguments` binds it to: in its value's type, in an origin attribute it
    /// is, and in a folded struct value's fields and spelling, as a
    /// `#kgen.bind_params` binds the `!lit.origin` parameters a struct member's
    /// value names.
    pub(super) fn bind_declared_origins(
        &self,
        expr: ParamExpr,
        params: &DeclaredParams<'_>,
        arguments: &[TyArg],
    ) -> ParamExpr {
        let origins = (params.aligned(arguments).into_iter())
            .filter_map(|(param, argument)| {
                Some((origin_number(param)?.0, argument.as_origin()?.clone()))
            })
            .collect();
        self.param_context.bind_value_origins(expr, &origins)
    }

    /// `origin` as the argument for the origin parameter `param`, of the
    /// attribute type it takes.
    pub(super) fn origin_argument(
        &self,
        param: &DeclaredParam<'_>,
        origin: OriginKey,
    ) -> Result<TyArg, TypeError> {
        let kind = if param.is_origin_set(self.ctx) {
            OriginKind::Set
        } else {
            OriginKind::Origin
        };
        held(self.seam.origin(origin)).map(|origin| TyArg::Origin(origin, kind))
    }

    /// The mutability the `Bool` parameter `binder` decides.
    pub(super) fn binder_mutability(&self, binder: ParamRef) -> Result<OriginMutSlot, TypeError> {
        held((self.seam).mutability_slot(&Mutability::param(binder)))
    }

    /// The type-parameter scope of a parameter list, for resolving a bare `T`
    /// annotation. Each holds its callable bound's signature, by which `f(...)`
    /// inside `[F: def(...) -> ...]` is typed.
    ///
    /// A type pack's list parameter is keyed by its spread spelling, `*Ts`.
    pub(super) fn type_scope(&self, params: &DeclaredParams<'_>) -> HashMap<String, AstType> {
        (params.params().iter())
            .filter_map(|param| match param.own_argument(self.ctx) {
                PayloadTyArg::Ty(ty) => Some((param.reference().name.to_string(), AstType(ty))),
                _ => None,
            })
            .collect()
    }

    /// The value-parameter scope a declaration's own parameters open.
    ///
    /// A callable parameter is one, which a body reads as its reference too,
    /// and so is an origin parameter, a value of its `Origin` type as
    /// upstream's is. A pack, one of callables among them, is its visible
    /// parameter (`vs: ParameterList[T, vs.values]`, `Ts: TypeList[Tr,
    /// Ts.values]`), whose list [`Self::pack_scope`] maps the same name to.
    pub(super) fn value_scope(
        &self,
        params: &DeclaredParams<'_>,
    ) -> Result<HashMap<String, ParamExpr>, TypeError> {
        let ctx = self.ctx;
        let unplaced = |param: &DeclaredParam<'_>| {
            param.is_variadic() && param.is_callable(ctx) && param.pack_list(ctx).is_none()
        };
        (params.params().iter())
            .filter(|param| !matches!(param.decl, DeclExtra::Type { .. }))
            .filter(|param| !param.is_pack_list() && !unplaced(param))
            .map(|param| Ok((spelled(param), self.param_read(param)?)))
            .collect()
    }

    /// The variadic packs a declaration's own parameters open, type and value
    /// packs alike, each as the reference to its list an element of the pack
    /// indexes: what upstream types a `TypeList` or a `ParameterList`.
    pub(super) fn pack_scope(
        &self,
        params: &DeclaredParams<'_>,
    ) -> Result<HashMap<String, ParamExpr>, TypeError> {
        let ctx = self.ctx;
        (params.params().iter())
            .filter(|param| param.is_variadic() && !param.is_pack_list())
            .map(|param| {
                let list = params.list_of(ctx, param).unwrap_or(param);
                Ok((spelled(param), self.param_read(list)?))
            })
            .collect()
    }
}

impl Checker<'_> {
    /// The list of the pack `name` of the struct whose members are being
    /// checked, as [`Self::pack_scope`] holds it.
    pub(super) fn self_pack(&self, name: &str) -> Option<ParamExpr> {
        let params = self.self_params.generator(self.ctx);
        (self
            .pack_scope(&DeclaredParams::new(self.ctx, &params))
            .ok()?)
        .remove(name)
    }
}

/// How a call passes an argument to the parameter `source` declares.
pub(super) const fn passing(source: &mojito_ast::ast::TypeParam) -> PassingKind {
    if source.infer_only {
        PassingKind::Inferred
    } else if source.keyword_only {
        PassingKind::Kw
    } else {
        PassingKind::PosOrKw
    }
}

/// Each parameter of `params` a struct's bracket spells, beside its position:
/// every one but the infer-only ones, a pack's implicit list among them.
pub(super) fn explicit_params<'p, 'g>(
    params: &'p DeclaredParams<'g>,
) -> impl Iterator<Item = (usize, &'p DeclaredParam<'g>)> {
    (params.params().iter().enumerate()).filter(|(_, param)| !param.infer_only())
}

/// Bind each value parameter of `params` to its argument among `arguments`. A
/// type, an origin, and a deferred argument bind nothing.
pub(super) fn bind_value_arguments(
    bindings: &mut ParamBindings,
    params: &DeclaredParams<'_>,
    arguments: &[TyArg],
) {
    for (param, argument) in params.aligned(arguments) {
        if param.is_value()
            && let Some(value) = argument.value_expr()
        {
            bindings.bind(param.param_id(), value);
        }
    }
}

/// The bindings a struct application's `arguments` give the non-variadic
/// parameters of `params`: a type parameter's its type, and a value parameter's
/// its constant. An argument the elaborator removed binds nothing.
pub(super) fn application_bindings(
    context: &ParamContext,
    params: &DeclaredParams<'_>,
    arguments: &[TyArg],
) -> ParamBindings {
    let mut bindings = ParamBindings::new();
    let bound = params.aligned(arguments).into_iter();
    for (param, argument) in bound.filter(|(param, _)| !param.is_variadic()) {
        let id = param.param_id();
        match (param.decl, argument) {
            (DeclExtra::Type { .. }, TyArg::Ty(ty)) => {
                bindings.bind(id.clone(), context.type_shape(ty.clone()));
                bindings.bind_type(id, ty.clone());
            }
            (DeclExtra::Value { .. }, TyArg::Val(_)) => {
                if let Some(value) = argument.value_expr() {
                    bindings.bind(id, value);
                }
            }
            _ => {}
        }
    }
    bindings
}

/// The parameter that holds the raw `_mlir_origin` of an `Origin`, whose list
/// `params` is.
pub(super) fn raw_origin_param<'p, 'g>(
    params: &'p DeclaredParams<'g>,
) -> Option<(usize, &'p DeclaredParam<'g>)> {
    (params.params().iter().enumerate())
        .find(|(_, param)| param.is_origin() && param.pog.name == MLIR_ORIGIN_BINDER)
}

/// Whether `params` declare a type pack `name` spells, with or without its `*`.
pub(super) fn declares_type_pack(ctx: &Context, params: &TableParams, name: &str) -> bool {
    let params = params.generator(ctx);
    (DeclaredParams::new(ctx, &params).named(name.trim_start_matches('*')))
        .is_some_and(|param| param.is_visible_type_pack(ctx) || param.is_type_pack())
}

/// The name of each value parameter of `params` a body calls: one declared of a
/// callable type, or a pack of them, without its `*`.
pub(super) fn callable_names<C: FromIterator<String>>(ctx: &Context, params: &TableParams) -> C {
    let params = params.generator(ctx);
    (DeclaredParams::new(ctx, &params).params().iter())
        .filter(|param| param.is_value() && param.is_callable(ctx))
        .map(spelled)
        .collect()
}

/// The first parameter of `params` a bare reference to the declaration leaves
/// unbound ([`DeclaredParams::first_unbound`]), with the type it declares, as
/// the pin's note on a parametric function used as a runtime value names it
/// (`parameter 'T' of type 'Intable'`).
pub(super) fn first_unbound(
    seam: &Seam<'_>,
    params: &DeclaredParams<'_>,
) -> Option<(String, String)> {
    let ctx = seam.ctx();
    let param = params.first_unbound()?;
    let pack = params.list_of(ctx, param).unwrap_or(param);
    let declared = match pack.bounds(ctx) {
        Some(bounds) if bounds.is_empty() => "AnyType".to_string(),
        Some(bounds) => bounds.join(" & "),
        None => {
            let value = param.element_type(ctx).unwrap_or(param.input);
            seam.ty(AstType(value)).ok()?.to_string()
        }
    };
    let name = param.pog.name.as_str();
    // An origin binder's implicit `$mut_o` is spelled as upstream's `Origin`
    // declares it.
    let name = mojito_ast::ast::ref_binder_display(name)
        .or_else(|| mojito_ast::ast::auto_binder_owner(name, "mut").map(|_| "mut"))
        .unwrap_or(name);
    Some((name.to_string(), declared))
}

/// The value the visible parameter `param` of a pack always has
/// ([`DeclaredParam::pack_value`]); `None` for any other parameter.
pub(super) fn pack_value(ctx: &Context, param: &DeclaredParam<'_>) -> Option<CtValue> {
    param.pack_list(ctx)?;
    Some(if param.is_visible_type_pack(ctx) {
        CtValue::type_list_value()
    } else {
        CtValue::parameter_list_value()
    })
}

/// The number a signature names the origin parameter `param` by.
pub(super) const fn origin_number(param: &DeclaredParam<'_>) -> Option<OriginParamId> {
    match param.decl {
        DeclExtra::Origin { origin, .. } => Some(OriginParamId(*origin)),
        _ => None,
    }
}

/// The name `param` is read by, a pack's without its `*`.
fn spelled(param: &DeclaredParam<'_>) -> String {
    param.keyword().to_string()
}
