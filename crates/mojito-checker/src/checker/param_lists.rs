//! A declaration's parameter list as the check builds it, and the scope it
//! opens.

use super::origins::MLIR_ORIGIN_BINDER;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::call::CompileTimeParam;
use mojito_dialect::kgen::pog::{DeclExtra, PassingKind};
use mojito_types::origin::Mutability;
use mojito_types::param_expr::ParamBindings;
use mojito_types::types::OriginKind;

impl Checker<'_> {
    /// `list` as a declaration table holds it.
    pub(super) fn listed(&self, list: ParamList) -> Result<TableParams, TypeError> {
        held(self.seam.params(list))
    }

    /// The parameters of `outer`, then those of `own`, as a declaration inside
    /// another names both.
    pub(super) fn joined_params(
        &self,
        outer: &TableParams,
        own: &TableParams,
    ) -> Result<TableParams, TypeError> {
        if own.is_empty() {
            return Ok(outer.clone());
        }
        let mut list = outer.list(self.ctx);
        list.extend(&own.generator(self.ctx));
        self.listed(list)
    }

    /// The parameters of `params` a call binds by position
    /// ([`DeclaredParam::is_argument`]).
    pub(super) fn argument_params(&self, params: &TableParams) -> Result<TableParams, TypeError> {
        let list = params.list(self.ctx);
        if (list.params(self.ctx).params().iter()).all(DeclaredParam::is_argument) {
            return Ok(params.clone());
        }
        self.listed(list.filtered(self.ctx, DeclaredParam::is_argument))
    }

    /// The type of a function of the signature type `func` that declares
    /// `params`: a generator over them, or `func` itself when there are none.
    pub(super) fn function_over(&self, params: &TableParams, func: AstType) -> AstType {
        if params.is_empty() {
            return func;
        }
        AstType(params.list(self.ctx).over(self.ctx, func.0))
    }

    /// `parameter` alone, for a rule that reads a declared one.
    pub(super) fn sole_param(&self, parameter: Parameter) -> Result<TableParams, TypeError> {
        let mut list = ParamList::new(self.ctx);
        list.declare(parameter);
        self.listed(list)
    }

    /// What a value of the parameter `param` is.
    pub(super) fn binder_meta(&self, param: &DeclaredParam<'_>) -> Result<MetaTy, TypeError> {
        held(self.seam.param(param.own_read(self.ctx))).map(|read| read.meta().clone())
    }

    /// The argument that leaves `param` for a later one to decide
    /// ([`DeclaredParam::unsolved`]).
    pub(super) fn unsolved_argument(&self, param: &DeclaredParam<'_>) -> Result<TyArg, TypeError> {
        (self.binder_meta(param)).map(|meta| TyArg::expr(self.param_context.unsolved(meta)))
    }

    /// The argument that leaves the type or value parameter `param` for a later
    /// phase to bind ([`DeclaredParam::deferred`]).
    pub(super) fn deferred_argument(&self, param: &DeclaredParam<'_>) -> Result<TyArg, TypeError> {
        held(self.seam.param(param.own_read(self.ctx))).map(TyArg::expr)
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
            .map(|param| Ok((spelled(param), held(self.seam.param(param.read(ctx)))?)))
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
                Ok((spelled(param), held(self.seam.param(list.read(ctx)))?))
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

/// The number a signature names the origin parameter `param` by.
pub(super) const fn origin_number(param: &DeclaredParam<'_>) -> Option<OriginParamId> {
    match param.decl {
        DeclExtra::Origin { origin, .. } => Some(OriginParamId(*origin)),
        _ => None,
    }
}

/// The name `param` is read by, a pack's without its `*`.
fn spelled(param: &DeclaredParam<'_>) -> String {
    param.pog.name.trim_start_matches('*').to_string()
}
