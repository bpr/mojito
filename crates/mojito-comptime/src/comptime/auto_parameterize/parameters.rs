//! The declared compile-time parameters of a struct or parametric alias an
//! argument type names, as automatic parameterization reads them: the
//! program's own declarations as their source spells them, since they are
//! parameterized before the check, and a package struct's or parametric
//! alias's as its check resolved them ([`DeclaredParams`]), as upstream's
//! `addImplicitTypeParams` reads the resolved struct type.

use mojito_ast::ast::InfixOp;
use mojito_ast::call::CompileTimeParam;
use mojito_dialect::call_contract::value_types;
use mojito_dialect::display::source;
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito_dialect::kgen::func::PayloadConvention;
use mojito_dialect::kgen::param::boolean::read_binder;
use mojito_dialect::kgen::param::domain::{is_struct, known, vector};
use mojito_dialect::kgen::parameter_evaluator::parameter_references;
use mojito_dialect::kgen::pog::{
    DeclExtra, OptionalBinder, OptionalNumber, OptionalType, PassingKind, PogDefault, VariadicKind,
};
use mojito_dialect::kgen::types::{
    FuncType, GeneratorType, NoneType, ParamListType, ParamType, ParamTypeBody,
};
use mojito_dialect::lit::signature::PayloadEnvironment;
use mojito_dialect::lit::types::{MetaType, OriginMutSlot, StructType, TraitType};
use mojito_dialect::source_expr::{type_operand, value_expr};
use mojito_dialect::types::{PayloadTyArg, dyn_cast, isa};
use pliron::context::Context;
use pliron::r#type::TypeHandle;

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

/// One declared parameter: what a binder declared for it copies, and its
/// role among its siblings.
#[derive(Clone)]
pub(super) struct Parameter {
    /// The parameter as a binder declared for it copies it: its name (a
    /// pack's with its `*`), its `//` and `*` flags, and its type.
    pub(super) spelled: TypeParam,
    /// Whether [`Self::spelled`] spells the parameter's type. A checked
    /// type with no source spelling (a callable bound) declares no binder.
    pub(super) spells_type: bool,
    pub(super) role: Role,
    /// The siblings its type, bound, `mut=`, or default reads, by name.
    reads: HashSet<String>,
}

impl Parameter {
    /// A struct's or alias's own parameters `declared`, as its source spells
    /// them.
    pub(super) fn of_source(declared: &[TypeParam]) -> Vec<Self> {
        declared
            .iter()
            .map(|parameter| Self {
                spelled: parameter.clone(),
                spells_type: true,
                role: Role::of_source(parameter, declared),
                reads: source_reads(parameter),
            })
            .collect()
    }

    /// The checked parameters the package struct's or alias's `list`
    /// declares, each type spelled at `span`. A pack is its visible binder
    /// (`*Ts`), its implicit list binder (`Ts.values`) left out, as the source
    /// declares it.
    pub(super) fn of_checked(ctx: &Context, list: &GeneratorType, span: Span) -> Vec<Self> {
        let declared = DeclaredParams::new(ctx, list);
        declared
            .params()
            .iter()
            .filter(|param| !param.is_pack_list())
            .map(|param| {
                let spelled = checked_type(ctx, param, &declared, span);
                let spells_type = spelled.is_some();
                let TypeSpelling {
                    bounds,
                    value_type,
                    callable_bound,
                } = spelled.unwrap_or_default();
                Self {
                    spelled: TypeParam {
                        name: param.pog.name.clone(),
                        bounds,
                        value_type,
                        callable_bound,
                        infer_only: param.infer_only(),
                        keyword_only: param.pog.passing == PassingKind::Kw,
                        default: None,
                    },
                    spells_type,
                    role: Role::of_checked(ctx, param, &declared),
                    reads: checked_reads(ctx, param, &declared),
                }
            })
            .collect()
    }

    pub(super) fn name(&self) -> &str {
        &self.spelled.name
    }

    pub(super) const fn infer_only(&self) -> bool {
        self.spelled.infer_only
    }

    pub(super) const fn keyword_only(&self) -> bool {
        self.spelled.keyword_only
    }

    /// Whether its type, bound, `mut=`, or default reads the sibling
    /// `name`.
    pub(super) fn reads(&self, name: &str) -> bool {
        self.reads.contains(name)
    }

    /// Whether it is origin metadata a place decides rather than a type
    /// argument: an `Origin` or `OriginSet` binder, or the `Bool` a
    /// sibling's `mut=` names.
    pub(super) const fn is_origin_metadata(&self) -> bool {
        matches!(self.role, Role::Origin { .. } | Role::Mutability)
    }

    /// The infer-only sibling among `declared` this origin binder's `mut=`
    /// names (`mut` of `origin: Origin[mut=mut]`).
    pub(super) fn mutability_sibling<'p>(&self, declared: &'p [Self]) -> Option<&'p Self> {
        let Role::Origin {
            mutability: Some(name),
            ..
        } = &self.role
        else {
            return None;
        };
        infer_only_sibling(declared, name)
    }

    /// The implicit raw `_mlir_origin` binder among `declared` this origin
    /// binder's type names (`$_mlir_origin_o` of `o: Origin[mut=$mut_o,
    /// _mlir_origin=$_mlir_origin_o]`).
    pub(super) fn raw_origin_sibling<'p>(&self, declared: &'p [Self]) -> Option<&'p Self> {
        let Role::Origin {
            raw: Some(name), ..
        } = &self.role
        else {
            return None;
        };
        infer_only_sibling(declared, name)
    }
}

/// What a parameter is among its siblings, as binding an application that
/// leaves it unbound treats it.
#[derive(Clone)]
pub(super) enum Role {
    /// An `Origin` or `OriginSet` binder, with the siblings its `mut=` and
    /// `_mlir_origin=` name.
    Origin {
        mutability: Option<String>,
        raw: Option<String>,
    },
    /// The infer-only `Bool` an origin sibling's `mut=` names (`mut` of
    /// `mut: Bool, //, origin: Origin[mut=mut]`), bound with that origin.
    Mutability,
    /// The raw `_mlir_origin` binder a sibling origin's type names (`r` of
    /// `o: Origin[mut=m, _mlir_origin=r]`), bound with that origin.
    RawOrigin,
    Other,
}

impl Role {
    /// The role of `parameter` among `declared`, read off their spelling.
    fn of_source(parameter: &TypeParam, declared: &[TypeParam]) -> Self {
        if parameter.is_raw_origin_binder(declared) {
            return Self::RawOrigin;
        }
        let names_as = |sibling: &TypeParam, keyword: &str| {
            sibling.type_keyword_name(keyword).as_deref() == Some(parameter.name.as_str())
        };
        if parameter.infer_only
            && parameter.value_type.is_none()
            && parameter.lone_bound() == Some(LangItem::Bool.linked())
            && declared.iter().any(|sibling| names_as(sibling, "mut"))
        {
            return Self::Mutability;
        }
        let is_origin = parameter.spelled_head().is_some_and(|head| {
            head == LangItem::Origin.linked() || head == LangItem::OriginSet.linked()
        });
        if is_origin {
            return Self::Origin {
                mutability: parameter.type_keyword_name("mut"),
                raw: parameter.type_keyword_name("_mlir_origin"),
            };
        }
        Self::Other
    }

    /// The role of the checked `param` among the parameters `declared`.
    fn of_checked(ctx: &Context, param: &DeclaredParam<'_>, declared: &DeclaredParams<'_>) -> Self {
        let governs = |sibling: &DeclaredParam<'_>| {
            !sibling.is_raw_origin()
                && sibling
                    .mutability_binder(ctx)
                    .is_some_and(|binder| param.is(binder))
        };
        match param.decl {
            DeclExtra::Origin { lit: false, .. } => Self::Origin {
                mutability: param
                    .mutability_binder(ctx)
                    .map(|binder| binder.name.clone()),
                raw: raw_origin(param, declared).map(|raw| raw.pog.name.clone()),
            },
            DeclExtra::Origin { .. } if declared.raw_origin_source(param).is_some() => {
                Self::RawOrigin
            }
            DeclExtra::Value { .. }
                if param.infer_only() && declared.params().iter().any(governs) =>
            {
                Self::Mutability
            }
            _ => Self::Other,
        }
    }
}

fn named(name: &str, span: Span) -> Expr {
    Expr::new(ExprKind::Identifier(name.to_string()), span)
}

/// The infer-only parameter `name` among `declared`.
fn infer_only_sibling<'p>(declared: &'p [Parameter], name: &str) -> Option<&'p Parameter> {
    declared
        .iter()
        .find(|sibling| sibling.infer_only() && sibling.name() == name)
}

/// The raw `_mlir_origin` parameter of `declared` the type of the origin
/// parameter `param` names.
fn raw_origin<'p, 'g>(
    param: &DeclaredParam<'_>,
    declared: &'p DeclaredParams<'g>,
) -> Option<&'p DeclaredParam<'g>> {
    match param.decl {
        DeclExtra::Origin {
            mlir_origin: OptionalNumber::Some(raw),
            ..
        } => declared.origin(*raw),
        _ => None,
    }
}

/// The bound of the type parameter `param`: the trait-valued sibling bounding
/// it (`T: element_trait`), else its declared traits. `None` for any other
/// parameter.
fn trait_bounds(ctx: &Context, param: &DeclaredParam<'_>, span: Span) -> Option<Vec<Expr>> {
    match param.decl {
        DeclExtra::Type {
            trait_param: OptionalBinder::Some(binder),
            ..
        } => Some(vec![named(&binder.name, span)]),
        _ => Some(
            param
                .bounds(ctx)?
                .iter()
                .map(|bound| named(bound, span))
                .collect(),
        ),
    }
}

/// The `mut=` argument an origin parameter's mutability spells: the `Bool`
/// binder it names, or `True` or `False`.
fn mutability_spelling(ctx: &Context, param: &DeclaredParam<'_>, span: Span) -> Option<Expr> {
    match param.declared_mutability(ctx)? {
        OriginMutSlot::Expr(read) => read_binder(ctx, read).map(|binder| named(&binder.name, span)),
        OriginMutSlot::Known(fixed) => Some(Expr::new(ExprKind::Bool(fixed), span)),
    }
}

/// Every name `parameter`'s type, bound, `mut=`, or default spells, a
/// pack's without its `*`.
fn source_reads(parameter: &TypeParam) -> HashSet<String> {
    struct Names(HashSet<String>);
    impl mojito_ast::visit::Visitor for Names {
        fn visit_expr(&mut self, expr: &Expr) {
            if let ExprKind::Identifier(spelled) = &expr.kind {
                self.0.insert(spelled.trim_start_matches('*').to_string());
            }
        }
    }
    let mut names = Names(HashSet::new());
    mojito_ast::visit::walk_type_param(&mut names, parameter);
    for bound in &parameter.bounds {
        mojito_ast::visit::walk_expr(&mut names, bound);
    }
    names.0
}

/// The siblings the type, bound, `mut=`, `_mlir_origin=`, or default of the
/// checked `param` reads, by name, a pack's without its `*`.
fn checked_reads(
    ctx: &Context,
    param: &DeclaredParam<'_>,
    declared: &DeclaredParams<'_>,
) -> HashSet<String> {
    let mut binders = Vec::new();
    let mut parts = Vec::new();
    match param.decl {
        DeclExtra::Type {
            trait_param,
            callable_bound,
            ..
        } => {
            if let OptionalBinder::Some(binder) = trait_param {
                binders.push(binder.clone());
            }
            if let OptionalType::Some(bound) = callable_bound {
                parts.push(PayloadTyArg::Ty(*bound));
            }
        }
        DeclExtra::Value { .. } => parts.push(PayloadTyArg::Ty(param.input)),
        DeclExtra::Origin { .. } => binders.extend(param.mutability_binder(ctx).cloned()),
    }
    match &param.pog.default {
        PogDefault::Type(ty) => parts.push(PayloadTyArg::Ty(*ty)),
        PogDefault::Value(value) => parts.push(PayloadTyArg::Val(*value)),
        _ => {}
    }
    for part in &parts {
        binders.extend(parameter_references(ctx, part).into_iter().flatten());
    }
    binders
        .iter()
        .filter_map(|binder| declared.params().iter().find(|sibling| sibling.is(binder)))
        .chain(raw_origin(param, declared))
        .map(|sibling| sibling.keyword().to_string())
        .collect()
}

/// The type the checked `param` spells, as the parser reads the spelling: a
/// bare name a bound, a function type a callable bound, any other type a
/// value type. `None` when its type has no source spelling.
fn checked_type(
    ctx: &Context,
    param: &DeclaredParam<'_>,
    declared: &DeclaredParams<'_>,
    span: Span,
) -> Option<TypeSpelling> {
    let annotation = |expr: Expr| match &expr.kind {
        ExprKind::Identifier(_) => TypeSpelling {
            bounds: vec![expr],
            ..TypeSpelling::default()
        },
        _ => TypeSpelling {
            value_type: Some(expr),
            ..TypeSpelling::default()
        },
    };
    let bounded = |bounds: Vec<Expr>| TypeSpelling {
        bounds,
        ..TypeSpelling::default()
    };
    match param.decl {
        DeclExtra::Type {
            callable_bound: OptionalType::Some(bound),
            ..
        } => Some(TypeSpelling {
            callable_bound: Some(type_spelling(ctx, *bound, span)?),
            ..TypeSpelling::default()
        }),
        DeclExtra::Type { .. } => trait_bounds(ctx, param, span).map(bounded),
        // A type pack's bound is its list binder's (`*Ts: Tr`).
        DeclExtra::Value { .. } if param.is_visible_type_pack(ctx) => {
            trait_bounds(ctx, declared.list_of(ctx, param)?, span).map(bounded)
        }
        DeclExtra::Value { .. } => {
            type_spelling(ctx, param.element_type(ctx)?, span).map(annotation)
        }
        DeclExtra::Origin { lit: true, .. } => {
            let mutability = mutability_spelling(ctx, param, span)?;
            mojito_ast::ast::named_subscript(
                LangItem::LitOriginTypeOfMut.linked(),
                &[ParamArg::Value(mutability)],
                span,
            )
            .map(annotation)
        }
        DeclExtra::Origin { .. } if param.is_origin_set(ctx) => {
            Some(annotation(named(LangItem::OriginSet.linked(), span)))
        }
        DeclExtra::Origin { mlir_origin, .. } => {
            let keyword = |name: &str, value: Expr| ParamArg::Named {
                name: name.to_string(),
                value: Box::new(ParamArg::Value(value)),
            };
            let mut arguments = vec![keyword("mut", mutability_spelling(ctx, param, span)?)];
            if *mlir_origin != OptionalNumber::Absent {
                let raw = raw_origin(param, declared)?;
                arguments.push(keyword("_mlir_origin", named(&raw.pog.name, span)));
            }
            mojito_ast::ast::named_subscript(LangItem::Origin.linked(), &arguments, span)
                .map(annotation)
        }
    }
}

/// What a parameter's type spells: [`TypeParam::bounds`],
/// [`TypeParam::value_type`], and [`TypeParam::callable_bound`].
#[derive(Default)]
struct TypeSpelling {
    bounds: Vec<Expr>,
    value_type: Option<Expr>,
    callable_bound: Option<Expr>,
}

/// The source spelling of the checked type `ty`, a binder of its
/// declaration spelled by its name, at `span`; `None` for a type no
/// annotation spells (an origin argument, a capturing callable).
fn type_spelling(ctx: &Context, ty: TypeHandle, span: Span) -> Option<Expr> {
    if let Some(parameter) = dyn_cast::<ParamType>(ctx, ty) {
        return match &parameter.0 {
            ParamTypeBody::Binder { binder, .. } => {
                Some(named(binder.name.trim_start_matches('*'), span))
            }
            ParamTypeBody::Expr(key) => {
                read_binder(ctx, *key).map(|binder| named(&binder.name, span))
            }
            ParamTypeBody::Assoc { base, name, args } if args.is_empty() => {
                Some(member(type_spelling(ctx, *base, span)?, name))
            }
            ParamTypeBody::Assoc { .. } | ParamTypeBody::SelfType => None,
        };
    }
    if let Some(list) = dyn_cast::<ParamListType>(ctx, ty) {
        let head = member(named("_MLIR", span), "KGENParamListType");
        let element = ParamArg::Value(type_spelling(ctx, list.0, span)?);
        return mojito_ast::ast::subscript_application(head, [element], span)
            .map(|kind| Expr::new(kind, span));
    }
    if let Some(meta) = dyn_cast::<MetaType>(ctx, ty) {
        let traits = dyn_cast::<TraitType>(ctx, meta.0)?;
        let composition = traits
            .0
            .iter()
            .map(|name| named(name, span))
            .reduce(|left, right| {
                Expr::new(
                    ExprKind::Infix(InfixOp::BitAnd, Box::new(left), Box::new(right)),
                    span,
                )
            })?;
        return Some(Expr::new(
            ExprKind::Call {
                name: "type_of".to_string(),
                param_args: Vec::new(),
                args: vec![composition],
                kwargs: Vec::new(),
            },
            span,
        ));
    }
    if let Some(func) = dyn_cast::<FuncType>(ctx, ty) {
        return function_type_spelling(ctx, &func, span);
    }
    // A vector of a known dtype and width may have a name (`Int`).
    let is_known_vector = vector(ctx, ty).is_some_and(|vector| known(ctx, &vector).is_some());
    if !is_known_vector
        && let Some(applied) = dyn_cast::<StructType>(ctx, ty)
        && !applied.args.is_empty()
    {
        let operands = applied
            .args
            .iter()
            .map(|argument| {
                let operand = match argument {
                    PayloadTyArg::Ty(ty) => type_spelling(ctx, *ty, span),
                    PayloadTyArg::Val(key) => match read_binder(ctx, *key) {
                        Some(binder) => Some(named(&binder.name, span)),
                        None => value_expr(ctx, key.get(ctx).node.as_constant()?, span),
                    },
                    PayloadTyArg::Origin { .. } => None,
                };
                operand.map(ParamArg::Value)
            })
            .collect::<Option<Vec<_>>>()?;
        return mojito_ast::ast::named_subscript(&applied.symbol, &operands, span);
    }
    let displayed = source(ctx, ty).to_string();
    match displayed
        .strip_prefix("__mlir_type.`")
        .and_then(|mnemonic| mnemonic.strip_suffix('`'))
    {
        Some(mnemonic) => Some(mlir_source_type(mnemonic, span)),
        None => type_operand(ctx, ty, span),
    }
}

/// The `def(...)` spelling of the function type `func`: its parameters
/// with their names and conventions, its result, `raises`, and `thin`.
/// `None` for a signature with a collector, a positional-only or
/// keyword-only boundary, a reference parameter or result, or a capture
/// set, which no callable bound in the library declares.
fn function_type_spelling(ctx: &Context, func: &FuncType, span: Span) -> Option<Expr> {
    let metadata = &func.metadata;
    let plain = !metadata.effects.refresult
        && !matches!(
            metadata.origins.environment,
            PayloadEnvironment::Capturing(_)
        )
        && !metadata.conventions.contains(&PayloadConvention::Ref)
        && func.args.pogs.iter().all(|pog| {
            pog.variadic == VariadicKind::NotVararg
                && !matches!(pog.passing, PassingKind::Pos | PassingKind::Kw)
        });
    if !plain {
        return None;
    }
    let mut types = value_types(ctx, func);
    let ret = types.pop()?;
    let mut params = Vec::new();
    let mut error = None;
    let arguments = func.args.pogs.iter().zip(&metadata.conventions).zip(types);
    for (index, ((pog, convention), ty)) in arguments.enumerate() {
        if *convention == PayloadConvention::ByrefError {
            error = Some(ty);
            continue;
        }
        params.push(mojito_ast::ast::FunctionTypeParam {
            name: (pog.name != format!("arg{index}")).then(|| pog.name.clone()),
            kind: mojito_ast::ast::ParamKind::Regular,
            convention: convention.export().ok()?,
            origin: None,
            ty: type_spelling(ctx, ty, span)?,
        });
    }
    let ret = if isa::<NoneType>(ctx, ret) {
        Expr::new(ExprKind::None, span)
    } else {
        type_spelling(ctx, ret, span)?
    };
    let raises_type = match error {
        Some(error) if !is_struct(ctx, error, LangItem::Error) => {
            Some(type_spelling(ctx, error, span)?)
        }
        _ => None,
    };
    Some(Expr::new(
        ExprKind::FunctionType(Box::new(mojito_ast::ast::FunctionTypeExpr {
            type_params: Vec::new(),
            params,
            ret,
            ret_reference: None,
            thin: metadata.origins.environment == PayloadEnvironment::Thin,
            raises: metadata.effects.throws,
            raises_type,
            where_clauses: Vec::new(),
        })),
        span,
    ))
}

fn member(object: Expr, field: &str) -> Expr {
    let span = object.span;
    Expr::new(
        ExprKind::Member {
            object: Box::new(object),
            field: field.to_string(),
        },
        span,
    )
}
