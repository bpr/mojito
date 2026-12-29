//! The declared compile-time parameters of a struct or parametric alias an
//! argument type names, as automatic parameterization reads them: the
//! program's own declarations as their source spells them, since they are
//! parameterized before the check, and a package struct's or parametric
//! alias's as its check resolved them ([`ParamDecl`]), as upstream's
//! `addImplicitTypeParams` reads the resolved struct type.

use mojito_ast::ast::InfixOp;
use mojito_types::origin::OriginParamId;
use mojito_types::param_expr::{ParamExpr, ParamId};
use mojito_types::types::{
    DependentType, OriginMutability, ParamDecl, Ty, TyKind, referenced_binders,
};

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

    /// A package struct's or alias's checked parameters `decls`, each type spelled at
    /// `span`. A pack is its visible binder (`*Ts`), its implicit list
    /// binder (`Ts.values`) left out, as the source declares it.
    pub(super) fn of_checked(decls: &[ParamDecl], span: Span) -> Vec<Self> {
        let name_of = |id: &ParamId| {
            decls
                .iter()
                .find(|decl| decl.id() == id)
                .map(|decl| decl.name().trim_start_matches('*').to_string())
        };
        let origin_name = |origin: OriginParamId| {
            decls.iter().find_map(|decl| match decl {
                ParamDecl::Origin {
                    origin: sibling,
                    name,
                    ..
                } if *sibling == origin => Some(name.clone()),
                _ => None,
            })
        };
        decls
            .iter()
            .filter(|decl| !decl.is_pack_list())
            .map(|decl| {
                let spelled = checked_type(decl, decls, &origin_name, span);
                let spells_type = spelled.is_some();
                let TypeSpelling {
                    bounds,
                    value_type,
                    callable_bound,
                } = spelled.unwrap_or_default();
                Self {
                    spelled: TypeParam {
                        name: decl.name().to_string(),
                        bounds,
                        value_type,
                        callable_bound,
                        infer_only: mojito_ast::call::CompileTimeParam::infer_only(decl),
                        keyword_only: decl.is_keyword_only(),
                        default: None,
                    },
                    spells_type,
                    role: Role::of_checked(decl, decls, &origin_name),
                    reads: checked_reads(decl, decls)
                        .iter()
                        .filter_map(name_of)
                        .collect(),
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

    /// The role of the checked `decl` among `decls`.
    fn of_checked(
        decl: &ParamDecl,
        decls: &[ParamDecl],
        origin_name: &dyn Fn(OriginParamId) -> Option<String>,
    ) -> Self {
        match decl {
            ParamDecl::Origin {
                lit: false,
                mutability,
                mlir_origin,
                ..
            } => Self::Origin {
                mutability: match mutability {
                    OriginMutability::Binder(binder) => Some(binder.name.to_string()),
                    _ => None,
                },
                raw: mlir_origin.and_then(origin_name),
            },
            ParamDecl::Origin { .. } if decl.is_raw_origin_binder(decls) => Self::RawOrigin,
            ParamDecl::Value { .. }
                if mojito_ast::call::CompileTimeParam::infer_only(decl)
                    && decls.iter().any(|sibling| {
                        matches!(sibling, ParamDecl::Origin {
                            lit: false,
                            mutability: OriginMutability::Binder(binder),
                            ..
                        } if binder.id == *decl.id())
                    }) =>
            {
                Self::Mutability
            }
            _ => Self::Other,
        }
    }
}

/// The infer-only parameter `name` among `declared`.
fn infer_only_sibling<'p>(declared: &'p [Parameter], name: &str) -> Option<&'p Parameter> {
    declared
        .iter()
        .find(|sibling| sibling.infer_only() && sibling.name() == name)
}

/// A type binder's bound: the trait-valued sibling bounding it
/// (`T: element_trait`), else its declared traits.
fn trait_bounds(
    bounds: &[String],
    trait_param: Option<&mojito_types::param_expr::ParamRef>,
    span: Span,
) -> Vec<Expr> {
    let named = |name: &str| Expr::new(ExprKind::Identifier(name.to_string()), span);
    match trait_param {
        Some(binder) => vec![named(&binder.name)],
        None => bounds.iter().map(|bound| named(bound)).collect(),
    }
}

/// The `mut=` argument an origin binder's mutability spells: the `Bool`
/// binder it names, or `True` or `False`.
fn mutability_spelling(mutability: &OriginMutability, span: Span) -> Option<Expr> {
    match mutability {
        OriginMutability::Binder(binder) => Some(Expr::new(
            ExprKind::Identifier(binder.name.to_string()),
            span,
        )),
        OriginMutability::Fixed(fixed) => Some(Expr::new(ExprKind::Bool(*fixed), span)),
        OriginMutability::Set => None,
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

/// The siblings the checked `decl`'s type, bound, `mut=`, `_mlir_origin=`,
/// or default reads, by identity.
fn checked_reads(decl: &ParamDecl, decls: &[ParamDecl]) -> Vec<ParamId> {
    match decl {
        ParamDecl::Type {
            trait_param,
            callable_bound,
            default,
            ..
        } => trait_param
            .iter()
            .map(|binder| binder.id.clone())
            .chain(
                callable_bound
                    .iter()
                    .chain(default)
                    .flat_map(referenced_binders),
            )
            .collect(),
        ParamDecl::Value { ty, default, .. } => referenced_binders(ty)
            .into_iter()
            .chain(
                default
                    .iter()
                    .flat_map(ParamExpr::free_parameters)
                    .map(|binder| binder.id),
            )
            .collect(),
        ParamDecl::Origin {
            mutability,
            mlir_origin,
            ..
        } => {
            let mutability = match mutability {
                OriginMutability::Binder(binder) => Some(binder.id.clone()),
                _ => None,
            };
            let raw = mlir_origin.and_then(|raw| {
                decls.iter().find_map(|sibling| match sibling {
                    ParamDecl::Origin { origin, id, .. } if *origin == raw => Some(id.clone()),
                    _ => None,
                })
            });
            mutability.into_iter().chain(raw).collect()
        }
    }
}

/// The type the checked `decl` spells, as the parser reads the spelling: a
/// bare name a bound, a function type a callable bound, any other type a
/// value type. `None` when its type has no source spelling.
fn checked_type(
    decl: &ParamDecl,
    decls: &[ParamDecl],
    origin_name: &dyn Fn(OriginParamId) -> Option<String>,
    span: Span,
) -> Option<TypeSpelling> {
    let named = |name: &str| Expr::new(ExprKind::Identifier(name.to_string()), span);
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
    match decl {
        ParamDecl::Type {
            callable_bound: Some(bound),
            ..
        } => Some(TypeSpelling {
            callable_bound: Some(type_spelling(bound, span)?),
            ..TypeSpelling::default()
        }),
        ParamDecl::Type {
            bounds,
            trait_param,
            ..
        } => Some(bounded(trait_bounds(bounds, trait_param.as_ref(), span))),
        // A type pack's bound is its list binder's (`*Ts: Tr`).
        ParamDecl::Value { .. } if decl.is_type_pack() => {
            match ParamDecl::pack_list(decls, decl)? {
                ParamDecl::Type {
                    bounds,
                    trait_param,
                    ..
                } => Some(bounded(trait_bounds(bounds, trait_param.as_ref(), span))),
                _ => None,
            }
        }
        ParamDecl::Value { .. } => decl
            .value_element_ty()
            .and_then(|ty| type_spelling(ty, span))
            .map(annotation),
        ParamDecl::Origin {
            lit: true,
            mutability,
            ..
        } => {
            let mutability = mutability_spelling(mutability, span)?;
            mojito_ast::ast::named_subscript(
                LangItem::LitOriginTypeOfMut.linked(),
                &[ParamArg::Value(mutability)],
                span,
            )
            .map(annotation)
        }
        ParamDecl::Origin {
            mutability: OriginMutability::Set,
            ..
        } => Some(annotation(named(LangItem::OriginSet.linked()))),
        ParamDecl::Origin {
            mutability,
            mlir_origin,
            ..
        } => {
            let keyword = |name: &str, value: Expr| ParamArg::Named {
                name: name.to_string(),
                value: Box::new(ParamArg::Value(value)),
            };
            let mut arguments = vec![keyword("mut", mutability_spelling(mutability, span)?)];
            if let Some(raw) = mlir_origin {
                arguments.push(keyword("_mlir_origin", named(&origin_name(*raw)?)));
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
fn type_spelling(ty: &Ty, span: Span) -> Option<Expr> {
    let named = |name: &str| Expr::new(ExprKind::Identifier(name.to_string()), span);
    let operand = |argument: &mojito_types::types::TyArg| match argument {
        mojito_types::types::TyArg::Ty(ty) => type_spelling(ty, span),
        mojito_types::types::TyArg::Val(_) => match argument.as_decl_ref() {
            Some(binder) => Some(named(&binder.name)),
            None => argument.spelled_value()?.materialize(span),
        },
        mojito_types::types::TyArg::Origin(..) => None,
    };
    match ty.kind() {
        TyKind::Param { binder, .. } => Some(named(binder.name.trim_start_matches('*'))),
        TyKind::Dependent(DependentType::Parameter(expr)) => {
            expr.as_decl_ref().map(|binder| named(&binder.name))
        }
        TyKind::ParamList(element) => {
            let head = Expr::new(
                ExprKind::Member {
                    object: Box::new(named("_MLIR")),
                    field: "KGENParamListType".to_string(),
                },
                span,
            );
            mojito_ast::ast::subscript_application(
                head,
                [ParamArg::Value(type_spelling(element, span)?)],
                span,
            )
            .map(|kind| Expr::new(kind, span))
        }
        TyKind::AnyTrait(traits) => {
            let composition = traits
                .iter()
                .map(|name| named(name))
                .reduce(|left, right| {
                    Expr::new(
                        ExprKind::Infix(InfixOp::BitAnd, Box::new(left), Box::new(right)),
                        span,
                    )
                })?;
            Some(Expr::new(
                ExprKind::Call {
                    name: "type_of".to_string(),
                    param_args: Vec::new(),
                    args: vec![composition],
                    kwargs: Vec::new(),
                },
                span,
            ))
        }
        TyKind::Assoc { base, name, args } if args.is_empty() => Some(Expr::new(
            ExprKind::Member {
                object: Box::new(type_spelling(base, span)?),
                field: name.clone(),
            },
            span,
        )),
        TyKind::Func(func) => function_type_spelling(func, span),
        TyKind::LitOrigin(_) | TyKind::LitOriginSet => None,
        TyKind::Struct(name, arguments) if !ty.is_closed() => {
            let operands = arguments
                .iter()
                .map(|argument| operand(argument).map(ParamArg::Value))
                .collect::<Option<Vec<_>>>()?;
            mojito_ast::ast::named_subscript(name, &operands, span)
        }
        _ => {
            let displayed = ty.to_string();
            match displayed
                .strip_prefix("__mlir_type.`")
                .and_then(|mnemonic| mnemonic.strip_suffix('`'))
            {
                Some(mnemonic) => Some(mlir_source_type(mnemonic, span)),
                None => mojito_types::ct::source_operand(ty, span),
            }
        }
    }
}

/// The `def(...)` spelling of the function type `func`: its parameters
/// with their names and conventions, its result, `raises`, and `thin`.
/// `None` for a signature with a collector, a positional-only or
/// keyword-only boundary, a reference parameter or result, or a capture
/// set, which no callable bound in the library declares.
fn function_type_spelling(func: &mojito_types::types::FuncTy, span: Span) -> Option<Expr> {
    let plain = func.variadic.is_none()
        && func.kw_variadic.is_none()
        && func.positional_only.is_none()
        && func.keyword_only.is_none()
        && !func.conventions.contains(&Some(ArgConvention::Ref))
        && !func.returns_reference
        && func.environment.captures().is_none();
    if !plain {
        return None;
    }
    let params = func
        .value_types()
        .zip(&func.names)
        .zip(&func.conventions)
        .enumerate()
        .map(|(index, ((ty, name), convention))| {
            Some(mojito_ast::ast::FunctionTypeParam {
                name: (*name != format!("arg{index}")).then(|| name.clone()),
                kind: mojito_ast::ast::ParamKind::Regular,
                convention: *convention,
                origin: None,
                ty: type_spelling(ty, span)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let ret = if matches!(func.ret.kind(), TyKind::None) {
        Expr::new(ExprKind::None, span)
    } else {
        type_spelling(&func.ret, span)?
    };
    let raises_type = match &func.error {
        Some(error) if *error != Ty::error() => Some(type_spelling(error, span)?),
        _ => None,
    };
    Some(Expr::new(
        ExprKind::FunctionType(Box::new(mojito_ast::ast::FunctionTypeExpr {
            type_params: Vec::new(),
            params,
            ret,
            ret_reference: None,
            thin: matches!(
                func.environment,
                mojito_types::origin::CallableEnvironment::Thin
            ),
            raises: func.raises,
            raises_type,
            where_clauses: Vec::new(),
        })),
        span,
    ))
}
