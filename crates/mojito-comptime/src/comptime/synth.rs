//! Synthesized conformance methods: `Copyable.copy`, `Hashable.__hash__`,
//! `Equatable.__eq__`, and `Writable.write_to`/`write_repr_to` bodies, plus
//! the vector-alias bound fold, the KGEN-typed binder fold, and
//! the value reading of a `Self.`-spelled `materialize` operand.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::trait_entry_names;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::conformance::TYPE_OF_ALL_TYPES;
use mojito_dialect::kgen::types::{StringType, TypeType};
use mojito_dialect::source_expr::type_call_head;
use mojito_dialect::types::isa;

/// Materialize the `Copyable` trait's default `copy` method (current Mojo:
/// `@inline(.always) def copy(self) -> Self: return Self(copy=self)`;
/// overriding it is not allowed). Mojito models the built-in traits
/// structurally, so every struct declaring `Copyable` — directly or through a
/// trait refining it (`ImplicitlyCopyable`, `TrivialRegisterPassable`), whose
/// parents the program's own trait declarations or the `installed` package's
/// answer — gains the method here as ordinary source AST, keeping the checker,
/// the emitter, the ops, and VM on their existing method and constructor paths.
/// The body is upstream's `Self(copy=self)` for every struct: a declared copy
/// constructor answers it (propagating its raising effect), and otherwise the
/// synthesized fieldwise copy lifecycle does. A conditional conformance gates
/// the method: its provenance names the conformance, whose compiled header
/// condition is the method's availability. Structs that already spell `copy`
/// keep their own (the self-hosted collections predate this synthesis).
pub(super) fn synthesize_copyable_copy(program: &mut [Stmt], installed: Option<Imported<'_>>) {
    let declared = declared_trait_parents(program);
    let copyable =
        |conformance: &str| conformance_reaches(&declared, installed, conformance, "Copyable");
    for statement in program {
        let span = statement.span;
        let module = statement.module.clone();
        let StmtKind::Struct {
            conforms,
            conformance_conditions,
            methods,
            ..
        } = &mut statement.kind
        else {
            continue;
        };
        if !trait_entry_names(conforms).any(copyable) || methods.iter().any(|m| m.name == "copy") {
            continue;
        }
        let copy_constructor = methods
            .iter()
            .find(|m| mojito_symbol::symbol::lifecycle_method_name(m) == "__copyinit__");
        let result = Expr::new(
            ExprKind::Call {
                name: "Self".to_string(),
                param_args: Vec::new(),
                args: Vec::new(),
                kwargs: vec![mojito_ast::ast::KwArg {
                    name: "copy".to_string(),
                    value: Expr::new(ExprKind::Identifier("self".to_string()), span),
                }],
            },
            span,
        );
        let (raises, raises_type) = copy_constructor.map_or((false, None), |constructor| {
            (constructor.raises, constructor.raises_type.clone())
        });
        // The member is as available as the struct's `Copyable` conformance:
        // unconditionally when it declares `Copyable` without a condition,
        // under a refining conformance's condition when only that declares
        // it.
        let declares_copyable =
            trait_entry_names(conforms).any(|conformance| conformance == "Copyable");
        let conditioned = || {
            conformance_conditions
                .iter()
                .filter_map(|(entry, _)| entry.identifier())
        };
        let gate = conditioned()
            .find(|trait_name| *trait_name == "Copyable")
            .or_else(|| conditioned().find(|trait_name| !declares_copyable && copyable(trait_name)))
            .map(str::to_string);
        // The body keeps its struct's module, as a linked source body does,
        // so a specialization traces its copy to this template.
        let mut body = vec![mk(StmtKind::Return(Some(result)), span)];
        if let Some(module) = &module {
            mojito_ast::ast::stamp_source(&mut body, module);
        }
        methods.push(mojito_ast::ast::Method {
            name: "copy".to_string(),
            type_params: Vec::new(),
            has_self: true,
            self_convention: None,
            self_origin: None,
            self_type: None,
            receiver_index: 0,
            decorators: vec![inline_always(span)],
            params: Vec::new(),
            positional_only: None,
            keyword_only: None,
            raises,
            raises_type,
            ret: Some(Expr::new(ExprKind::Identifier("Self".to_string()), span)),
            ret_reference: None,
            where_clauses: Vec::new(),
            accesses: None,
            body,
            provenance: mojito_ast::ast::MethodProvenance::SynthesizedDefault(gate),
        });
    }
}

/// Give the members of an `enum` that upstream's `__Enum` supplies, and
/// its case constructors, the source of the module implementing enums,
/// `std.builtin._enum`, where upstream writes their bodies: they mark the
/// result initialized, write the storage, and return references into it,
/// which only that module's bodies may do. Elaboration stamps every statement with its own module; this
/// runs after.
pub(super) fn stamp_enum_storage_writes(program: &mut [Stmt]) {
    const ENUM_MEMBERS: [&str; 4] = [
        "__enum_init",
        "__get_enum_storage",
        "_get_sum_discriminant",
        "_unsafe_get_union_payload",
    ];
    let Some(source) = mojito_checker::checker::enum_support_source() else {
        return;
    };
    for statement in program {
        if let StmtKind::Struct {
            methods,
            enum_cases: Some(cases),
            ..
        } = &mut statement.kind
        {
            for method in methods.iter_mut().filter(|method| {
                ENUM_MEMBERS.contains(&method.name.as_str())
                    || cases.iter().any(|case| case.name == method.name)
            }) {
                mojito_ast::ast::stamp_source(&mut method.body, &source);
            }
        }
    }
}

/// Materialize Hashable's reflective field default as ordinary source AST.
/// An explicit hasher-fed `__hash__(self, mut hasher)` wins; any other
/// `__hash__` is an ordinary overload beside the default, as in current Mojo.
/// Conditional conformances carry the same availability predicate onto the
/// synthesized method.
pub(super) fn synthesize_hashable_hash(program: &mut [Stmt]) {
    for statement in program {
        let span = statement.span;
        let StmtKind::Struct {
            conforms,
            conformance_conditions,
            fields,
            methods,
            ..
        } = &mut statement.kind
        else {
            continue;
        };
        if !trait_entry_names(conforms).any(|conformance| conformance == "Hashable")
            || conformance_conditions
                .iter()
                .any(|(trait_name, condition)| {
                    trait_name.identifier() == Some("Hashable") && condition.is_never_condition()
                }) || methods.iter().any(|method| {
            method.name == "__hash__"
                && matches!(
                    method.params.as_slice(),
                    [parameter] if parameter.convention == Some(mojito_ast::ast::ArgConvention::Mut)
                )
        }) {
            continue;
        }
        let hasher = Expr::new(ExprKind::Identifier("hasher".to_string()), span);
        let body = if fields.is_empty() {
            vec![mk(StmtKind::Pass, span)]
        } else {
            fields
                .iter()
                .map(|field| {
                    let value = Expr::new(
                        ExprKind::Member {
                            object: Box::new(Expr::new(
                                ExprKind::Identifier("self".to_string()),
                                span,
                            )),
                            field: field.name.clone(),
                        },
                        span,
                    );
                    mk(
                        StmtKind::Expr(Expr::new(
                            ExprKind::MethodCall {
                                object: Box::new(hasher.clone()),
                                method: "update".to_string(),
                                args: vec![value],
                                kwargs: Vec::new(),
                            },
                            span,
                        )),
                        span,
                    )
                })
                .collect()
        };
        let gate = conformance_conditions
            .iter()
            .filter_map(|(entry, _)| entry.identifier())
            .find(|trait_name| *trait_name == "Hashable")
            .map(str::to_string);
        methods.push(mojito_ast::ast::Method {
            name: "__hash__".to_string(),
            type_params: Vec::new(),
            has_self: true,
            self_convention: None,
            self_origin: None,
            self_type: None,
            receiver_index: 0,
            decorators: Vec::new(),
            params: vec![mojito_ast::ast::FnParam {
                name: "hasher".to_string(),
                ty: Expr::new(
                    ExprKind::Index {
                        object: Box::new(Expr::new(ExprKind::Identifier("Some".to_string()), span)),
                        index: Box::new(Expr::new(
                            ExprKind::Identifier(LangItem::Hasher.linked().to_string()),
                            span,
                        )),
                    },
                    span,
                ),
                default: None,
                kind: mojito_ast::ast::ParamKind::Regular,
                convention: Some(mojito_ast::ast::ArgConvention::Mut),
                origin: None,
            }],
            positional_only: None,
            keyword_only: None,
            raises: false,
            raises_type: None,
            ret: None,
            ret_reference: None,
            where_clauses: Vec::new(),
            accesses: None,
            body,
            provenance: mojito_ast::ast::MethodProvenance::SynthesizedDefault(gate),
        });
    }
}

/// Materialize `Equatable`'s reflective `__eq__` default as ordinary source
/// AST, for a struct declaring `Equatable` or `Comparable` without an
/// `__eq__` taking `Self`: every field compares with `!=` in declaration
/// order, the first unequal pair answering `False`, as upstream's default
/// does over `reflect[Self]`. An `enum` derives none, as upstream rejects
/// deriving one. A conditional conformance carries its predicate onto the
/// synthesized method.
pub(super) fn synthesize_equatable_eq(program: &mut [Stmt]) {
    for statement in program {
        let span = statement.span;
        let StmtKind::Struct {
            name,
            conforms,
            conformance_conditions,
            fields,
            methods,
            enum_cases: None,
            ..
        } = &mut statement.kind
        else {
            continue;
        };
        let equatable = |trait_name: &str| matches!(trait_name, "Equatable" | "Comparable");
        let takes_self = |method: &mojito_ast::ast::Method| {
            matches!(
                method.params.as_slice(),
                [parameter] if parameter.ty.is_self_annotation()
                    || applied_name(&parameter.ty).is_some_and(|(named, _)| named == *name)
            )
        };
        if !trait_entry_names(conforms).any(equatable)
            || methods
                .iter()
                .any(|method| method.name == "__eq__" && takes_self(method))
        {
            continue;
        }
        let identifier = |name: &str| Expr::new(ExprKind::Identifier(name.to_string()), span);
        let field_of = |object: &str, field: &str| {
            Expr::new(
                ExprKind::Member {
                    object: Box::new(identifier(object)),
                    field: field.to_string(),
                },
                span,
            )
        };
        let answer = |value: bool| {
            mk(
                StmtKind::Return(Some(Expr::new(ExprKind::Bool(value), span))),
                span,
            )
        };
        let mut body: Vec<Stmt> = fields
            .iter()
            .map(|field| {
                let differs = Expr::new(
                    ExprKind::Infix(
                        mojito_ast::ast::InfixOp::Ne,
                        Box::new(field_of("self", &field.name)),
                        Box::new(field_of("other", &field.name)),
                    ),
                    span,
                );
                mk(
                    StmtKind::If {
                        branches: vec![(
                            mojito_ast::ast::Condition::Expr(differs),
                            vec![answer(false)],
                        )],
                        orelse: None,
                    },
                    span,
                )
            })
            .collect();
        body.push(answer(true));
        if let Some(module) = &statement.module {
            mojito_ast::ast::stamp_source(&mut body, module);
        }
        // The member is as available as the struct's `Equatable`
        // conformance: unconditionally when it declares `Equatable` without
        // a condition, under `Comparable`'s when only that refines it.
        let declares_equatable =
            trait_entry_names(conforms).any(|conformance| conformance == "Equatable");
        let conditioned = || {
            conformance_conditions
                .iter()
                .filter_map(|(entry, _)| entry.identifier())
        };
        let gate = conditioned()
            .find(|trait_name| *trait_name == "Equatable")
            .or_else(|| {
                conditioned().find(|trait_name| !declares_equatable && *trait_name == "Comparable")
            })
            .map(str::to_string);
        methods.push(mojito_ast::ast::Method {
            name: "__eq__".to_string(),
            type_params: Vec::new(),
            has_self: true,
            self_convention: None,
            self_origin: None,
            self_type: None,
            receiver_index: 0,
            decorators: Vec::new(),
            params: vec![mojito_ast::ast::FnParam {
                name: "other".to_string(),
                ty: Expr::new(ExprKind::Identifier("Self".to_string()), span),
                default: None,
                kind: mojito_ast::ast::ParamKind::Regular,
                convention: None,
                origin: None,
            }],
            positional_only: Some(1),
            keyword_only: None,
            raises: false,
            raises_type: None,
            ret: Some(Expr::new(ExprKind::Identifier("Bool".to_string()), span)),
            ret_reference: None,
            where_clauses: Vec::new(),
            accesses: None,
            body,
            provenance: mojito_ast::ast::MethodProvenance::SynthesizedDefault(gate),
        });
    }
}

/// Each trait the program declares, with the traits it refines.
fn declared_trait_parents(program: &[Stmt]) -> HashMap<String, Vec<String>> {
    program
        .iter()
        .filter_map(|statement| match &statement.kind {
            StmtKind::Trait { name, refines, .. } => Some((
                name.clone(),
                trait_entry_names(refines).map(str::to_string).collect(),
            )),
            _ => None,
        })
        .collect()
}

/// Whether a struct's declared conformance `conformance` is `required` or
/// refines it, through the program's `declared` traits and the `installed`
/// package's.
fn conformance_reaches(
    declared: &HashMap<String, Vec<String>>,
    installed: Option<Imported<'_>>,
    conformance: &str,
    required: &str,
) -> bool {
    let parents = |name: &str| {
        declared
            .get(name)
            .map(Vec::as_slice)
            .or_else(|| {
                let Imported { ctx, interfaces } = installed?;
                interfaces.trait_parents(ctx, name)
            })
            .map(std::borrow::Cow::Borrowed)
    };
    conformance == required || mojito_dialect::conformance::refines(&parents, conformance, required)
}

/// Fold a module-scope vector alias (`comptime U256 = SIMD[DType.uint64, 4]`)
/// used as a struct parameter's bound (`[key: U256]`) into the spelling the
/// parser gives `[key: SIMD[DType.uint64, 4]]` — a value parameter of the
/// vector type — before the specialization registry classifies it. Uses in
/// annotations and constructions fold through the ordinary alias machinery.
/// An imported package's aliases, as its build elaborated them, bound
/// `program`'s parameters too, each looked up by the bound's name.
pub(super) fn fold_simd_alias_bounds(program: &mut [Stmt], installed: Option<Imported<'_>>) {
    let imported = |name: &str| {
        let installed = installed?;
        let ty = installed.interfaces.type_alias(installed.ctx, name)?;
        // `Int`, `UInt`, and `Float64` spell their own alias, which value
        // parameter classification reads by name.
        type_call_head(installed.ctx, ty, mojito_common::token::DUMMY_SPAN)
            .and_then(|(name, args)| (name == LangItem::Simd.linked()).then_some(args))
    };
    let aliases: HashMap<&str, &Expr> = program
        .iter()
        .filter_map(|statement| match &statement.kind {
            StmtKind::Comptime {
                name,
                type_params,
                value,
                ..
            } if type_params.is_empty() => Some((name.as_str(), value)),
            _ => None,
        })
        .collect();
    let own: HashMap<String, Vec<ParamArg>> = aliases
        .keys()
        .filter_map(|&name| Some((name.to_string(), own_simd_alias(&aliases, name)?)))
        .collect();
    if own.is_empty() && installed.is_none() {
        return;
    }
    for statement in program {
        let span = statement.span;
        let StmtKind::Struct { type_params, .. } = &mut statement.kind else {
            continue;
        };
        for parameter in type_params {
            if parameter.value_type.is_none()
                && let Some(only) = parameter.lone_bound()
                && let Some(args) = own.get(only).cloned().or_else(|| imported(only))
                && let Some(annotation) =
                    mojito_ast::ast::named_subscript(LangItem::Simd.linked(), &args, span)
            {
                parameter.value_type = Some(annotation);
                parameter.bounds = Vec::new();
            }
        }
    }
}

/// The `SIMD[dtype, width]` arguments the module alias `name` of
/// `aliases` names, through other aliases (`comptime Byte = UInt8`) and a
/// partially bound one applied to the arguments its `_` slots take
/// (`comptime Scalar = SIMD[_, length=1]`, `Scalar[DType.uint8]`).
fn own_simd_alias(aliases: &HashMap<&str, &Expr>, name: &str) -> Option<Vec<ParamArg>> {
    let mut value = *aliases.get(name)?;
    let mut supplied: Vec<ParamArg> = Vec::new();
    for _ in 0..aliases.len() {
        match &value.kind {
            ExprKind::Identifier(next) if supplied.is_empty() => {
                value = aliases.get(next.as_str())?;
            }
            _ if let Some((name, args)) = value.bracket_application() => {
                let mut supplied_args = supplied.into_iter();
                let mut filled: Vec<ParamArg> = args
                    .iter()
                    .map(|arg| match arg {
                        ParamArg::Value(Expr {
                            kind: ExprKind::Identifier(hole),
                            ..
                        }) if hole == "_" => supplied_args.next().unwrap_or_else(|| arg.clone()),
                        _ => arg.clone(),
                    })
                    .collect();
                filled.extend(supplied_args);
                let args = filled;
                if name == LangItem::Simd.linked() {
                    let positional = simd_positional_args(args)?;
                    return simd_source_dims(&positional).map(|_| positional);
                }
                value = aliases.get(name)?;
                supplied = args;
            }
            _ => return None,
        }
    }
    None
}

/// `SIMD`'s bracket arguments in its parameter order, `dtype` then
/// `length`, keyword ones placed by name.
fn simd_positional_args(args: Vec<ParamArg>) -> Option<Vec<ParamArg>> {
    let mut slots: [Option<ParamArg>; 2] = [None, None];
    let mut position = 0;
    for arg in args {
        let slot = match arg {
            ParamArg::Named { name, value } => {
                let slot = ["dtype", "length"].iter().position(|slot| *slot == name)?;
                slots[slot] = Some(*value);
                continue;
            }
            arg @ ParamArg::Value(_) => {
                while slots.get(position)?.is_some() {
                    position += 1;
                }
                (position, arg)
            }
        };
        slots[slot.0] = Some(slot.1);
    }
    let [Some(dtype), Some(length)] = slots else {
        return None;
    };
    Some(vec![dtype, length])
}

/// Fold every parameter whose type is one of upstream's KGEN types,
/// spelled directly, through a module alias of it (the program's own or an
/// imported package's), or through a member alias of it on one of the
/// program's own structs (`elt_type: Self.KGENTypeType`, `T:
/// _MLIR.KGENTypeType`, `s: KGENString`).
///
/// A parameter typed `` __mlir_type.`!kgen.type` `` becomes a type binder
/// bounded by [`TYPE_OF_ALL_TYPES`], as upstream binds a type to such a
/// parameter. The bound itself names no declaration, so a parameter
/// spelling it is rejected, as at the pin. A parameter typed
/// `` __mlir_type.`!kgen.string` `` becomes a value binder of that type
/// spelled directly, since an alias name in a binder's type otherwise reads
/// as a trait bound.
pub(super) fn fold_kgen_type_parameters(
    program: &mut [Stmt],
    installed: Option<Imported<'_>>,
) -> Result<(), ComptimeError> {
    let module_aliases: HashMap<String, Option<KgenType>> = program
        .iter()
        .filter_map(|statement| match &statement.kind {
            StmtKind::Comptime {
                name,
                type_params,
                value,
                ..
            } if type_params.is_empty() => Some((name.clone(), KgenType::spelled(value))),
            _ => None,
        })
        .collect();
    let members: HashMap<String, HashMap<String, KgenType>> = program
        .iter()
        .filter_map(|statement| match &statement.kind {
            StmtKind::Struct {
                name, associated, ..
            } => Some((
                name.clone(),
                associated
                    .iter()
                    .filter(|member| member.params.is_empty())
                    .filter_map(|member| {
                        Some((member.name.clone(), KgenType::spelled(&member.value)?))
                    })
                    .collect::<HashMap<_, _>>(),
            )),
            _ => None,
        })
        .filter(|(_, aliases)| !aliases.is_empty())
        .collect();
    let mut fold = KgenTypeFold {
        module_aliases: &module_aliases,
        installed,
        members: &members,
        own: None,
        span: Span::default(),
        error: None,
    };
    for statement in program {
        fold.span = statement.span;
        fold.own = match &statement.kind {
            StmtKind::Struct { name, .. } => members.get(name),
            _ => None,
        };
        mojito_ast::visit::walk_stmt_mut(&mut fold, statement);
    }
    fold.error.map_or(Ok(()), Err)
}

/// A KGEN type that changes what a parameter typed by it is.
#[derive(Clone, Copy)]
enum KgenType {
    /// `!kgen.type`.
    Type,
    /// `!kgen.string`.
    String,
}

impl KgenType {
    /// The type `` __mlir_type.`mnemonic` `` names.
    fn named(mnemonic: &str) -> Option<Self> {
        match mnemonic {
            "!kgen.type" => Some(Self::Type),
            "!kgen.string" => Some(Self::String),
            _ => None,
        }
    }

    /// The type `expr` spells, `` __mlir_type.`!kgen.type` `` or
    /// `` __mlir_type.`!kgen.string` ``.
    fn spelled(expr: &Expr) -> Option<Self> {
        match &expr.kind {
            ExprKind::Member { object, field } if matches!(&object.kind, ExprKind::Identifier(name) if name == "__mlir_type") => {
                Self::named(field)
            }
            _ => None,
        }
    }

    /// The type the `installed` package's module alias `name` names.
    fn aliased(installed: Imported<'_>, name: &str) -> Option<Self> {
        let (ctx, ty) = (
            installed.ctx,
            installed.interfaces.type_alias(installed.ctx, name)?,
        );
        if isa::<TypeType>(ctx, ty) {
            Some(Self::Type)
        } else {
            isa::<StringType>(ctx, ty).then_some(Self::String)
        }
    }
}

/// The [`fold_kgen_type_parameters`] walk: the program's KGEN type aliases,
/// and those of the struct being walked, which `Self.` names.
struct KgenTypeFold<'a> {
    /// Each module alias of the program without parameters, which hides a
    /// package's.
    module_aliases: &'a HashMap<String, Option<KgenType>>,
    installed: Option<Imported<'a>>,
    members: &'a HashMap<String, HashMap<String, KgenType>>,
    own: Option<&'a HashMap<String, KgenType>>,
    /// The span of the top-level statement being walked, where a folded
    /// binder's synthesized annotation sits.
    span: Span,
    error: Option<ComptimeError>,
}

impl KgenTypeFold<'_> {
    /// The KGEN type `parameter`'s type spelling denotes, if any.
    fn denoted(&self, parameter: &TypeParam) -> Option<KgenType> {
        match parameter.value_type.as_ref() {
            Some(annotation) if let Some(name) = annotation.self_member() => {
                self.own?.get(name).copied()
            }
            Some(annotation) => {
                let ExprKind::Member { object, field } = &unapplied(annotation).kind else {
                    return None;
                };
                match applied_name(object)? {
                    ("__mlir_type", args) if args.is_empty() => KgenType::named(field),
                    (base, args) if args.is_empty() => self.members.get(base)?.get(field).copied(),
                    _ => None,
                }
            }
            None => parameter.lone_bound().and_then(|only| {
                self.module_aliases
                    .get(only)
                    .copied()
                    .unwrap_or_else(|| KgenType::aliased(self.installed?, only))
            }),
        }
    }
}

impl mojito_ast::visit::MutVisitor for KgenTypeFold<'_> {
    fn visit_type_param_mut(&mut self, parameter: &mut TypeParam) {
        if parameter.value_type.is_none()
            && parameter
                .bound_names()
                .any(|bound| bound == TYPE_OF_ALL_TYPES)
        {
            self.error.get_or_insert_with(|| {
                ComptimeError::Type(mojito_common::error::TypeError::UnknownTrait(
                    TYPE_OF_ALL_TYPES.to_string(),
                ))
            });
            return;
        }
        match self.denoted(parameter) {
            Some(KgenType::Type) => {
                let span = parameter
                    .value_type
                    .take()
                    .map_or(self.span, |annotation| annotation.span);
                parameter.bounds = vec![Expr::new(
                    ExprKind::Identifier(TYPE_OF_ALL_TYPES.to_string()),
                    span,
                )];
            }
            Some(KgenType::String) => {
                let span = parameter
                    .value_type
                    .as_ref()
                    .map_or(self.span, |annotation| annotation.span);
                parameter.value_type = Some(mlir_source_type("!kgen.string", span));
                parameter.bounds = Vec::new();
            }
            None => {}
        }
    }
}

/// An annotation with its empty brackets on a member removed (`M.A` for
/// `M.A[]`): the member they apply no operands to.
fn unapplied(annotation: &Expr) -> &Expr {
    match annotation.bracket_operands() {
        Some((object, operands))
            if operands.is_empty() && !matches!(object.kind, ExprKind::Identifier(_)) =>
        {
            unapplied(object)
        }
        _ => annotation,
    }
}

/// Upstream's `@inline(.always)` decorator, as the parser reads it.
fn inline_always(span: Span) -> mojito_ast::ast::Decorator {
    let level = Expr::new(
        ExprKind::Member {
            object: Box::new(Expr::new(
                ExprKind::Identifier(mojito_ast::ast::CONTEXTUAL_SENTINEL.to_string()),
                span,
            )),
            field: "always".to_string(),
        },
        span,
    );
    mojito_ast::ast::Decorator {
        path: vec!["inline".to_string()],
        args: vec![level],
        kwargs: Vec::new(),
    }
}
