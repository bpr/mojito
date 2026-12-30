//! The abstract syntax tree for the implemented subset of Mojo.
//!
//! Kept separate from the parser so linking, compile-time elaboration, semantic
//! checking, lowering, and syntax-oriented tools do not depend on parser internals.
//!
//! **Spans.** Every [`Expr`] carries a source [`Span`] (`token::Span`),
//! stamped by the parser, so later stages can point diagnostics back at
//! source. The span is *metadata*: [`Expr`]'s `PartialEq` compares only the
//! `kind`, so AST-literal assertions in the tests stay span-agnostic.

use std::borrow::Cow;

use crate::lang_items::LangItem;
use mojito_common::token::Span;

/// The compiler-internal base of a leading-dot
/// contextual member reference (`.red`); unspellable in source, resolved
/// against the expected type during checking and substituted during HIR syntax
/// renaming.
pub const CONTEXTUAL_SENTINEL: &str = "$contextual";

/// The infer-only binder auto-parameterization declares for parameter
/// `parameter` of argument `owner`'s bare parametric type: `$v_x` for `x: W`
/// over `struct W[v: Int]`, which the pin spells `x.v`.
pub fn auto_binder_name(parameter: &str, owner: &str) -> String {
    format!("${parameter}_{owner}")
}

/// The argument `owner` that `name` is the [`auto_binder_name`] of
/// `parameter` for, which the pin spells the binder after (`x.v`); `None`
/// for any other name.
pub fn auto_binder_owner<'a>(name: &'a str, parameter: &str) -> Option<&'a str> {
    name.strip_prefix('$')?
        .strip_prefix(parameter)?
        .strip_prefix('_')
}

/// The implicit binders of the `ref` argument `owner`: upstream's
/// `x_is_mut` and `x_is_origin`.
///
/// Auto-parameterization declares `$x_is_mut` and `$x_is_origin:
/// Origin[mut=$x_is_mut]`, both infer-only, for a `ref` argument whose
/// clause names no origin (`ref x`, `ref[_] x`, `ref self`).
pub fn ref_binder_names(owner: &str) -> (String, String) {
    (format!("${owner}_is_mut"), format!("${owner}_is_origin"))
}

/// Whether `name` is the raw `!kgen.scalar<bool>` binder of a `ref`
/// argument's [`ref_binder_names`] pair (`$x_is_mut`).
pub fn is_ref_mutability_binder(name: &str) -> bool {
    ref_binder_owner(name).is_some() && name.ends_with("_is_mut")
}

/// The name the pin spells the [`ref_binder_names`] binder `name` by
/// (`x_is_mut` for `$x_is_mut`); `None` for any other name.
pub fn ref_binder_display(name: &str) -> Option<&str> {
    ref_binder_owner(name).and_then(|_| name.strip_prefix('$'))
}

/// The argument `x` the [`ref_binder_names`] binder `name` belongs to;
/// `None` for any other name.
pub fn ref_binder_owner(name: &str) -> Option<&str> {
    let spelled = name.strip_prefix('$')?;
    spelled
        .strip_suffix("_is_mut")
        .or_else(|| spelled.strip_suffix("_is_origin"))
        .filter(|owner| !owner.is_empty())
}

/// The implicit origin parameter of the positional collector `owner`, which
/// types its elements' references and which the pin spells `args.origin`.
///
/// Auto-parameterization declares `$args.origin: Origin[mut=m]`, infer-only,
/// for each one (`*args: T`, `*args: *Ts`).
pub fn collector_origin_name(owner: &str) -> String {
    format!("${owner}.origin")
}

/// The name the pin spells the [`collector_origin_name`] parameter `name` by
/// (`args.origin` for `$args.origin`); `None` for any other name.
pub fn collector_origin_display(name: &str) -> Option<&str> {
    let spelled = name.strip_prefix('$')?;
    let owner = spelled.strip_suffix(".origin")?;
    (!owner.is_empty() && !owner.contains('$')).then_some(spelled)
}

/// Whether the `ref[...]` clause operand `operand` names an address space
/// rather than an origin.
///
/// It is an `AddressSpace(...)` value, a member of `AddressSpace`
/// (`AddressSpace.generic`), a leading-dot member (`.generic`), or a
/// parameter `is_space_parameter` says is declared `AddressSpace`
/// (`space`, `Self.space`).
pub fn is_address_space_operand(operand: &Expr, is_space_parameter: impl Fn(&str) -> bool) -> bool {
    let space = LangItem::AddressSpace.linked();
    match &operand.kind {
        ExprKind::Call { name, .. } => name == space,
        ExprKind::Member { object, .. } if matches!(&object.kind, ExprKind::Identifier(name) if name == space) => {
            true
        }
        _ if contextual_root(operand).is_some() => true,
        ExprKind::Identifier(name) => is_space_parameter(name),
        _ => operand.self_member().is_some_and(is_space_parameter),
    }
}

/// The contextual sentinel a leading-dot member chain roots at (`.red`,
/// `.generic.value`), through members, calls, and subscripts; `None` for
/// any other expression.
pub fn contextual_root(expression: &Expr) -> Option<&Expr> {
    let mut current = expression;
    loop {
        match &current.kind {
            ExprKind::Identifier(name) if name == CONTEXTUAL_SENTINEL => return Some(current),
            ExprKind::Member { object, .. }
            | ExprKind::MethodCall { object, .. }
            | ExprKind::Index { object, .. } => current = object,
            ExprKind::Invoke { callee, .. } => current = callee,
            _ => return None,
        }
    }
}

/// Whether a method carries `@__allow_legacy_custom_self_type`.
///
/// Its `self` may be annotated with any application of the enclosing struct
/// (`self: Pointer[U, _]`), argument 0 at that type rather than at `Self`.
pub fn allows_custom_self_type(decorators: &[Decorator]) -> bool {
    decorators.iter().any(|decorator| {
        decorator.path.len() == 1 && decorator.path[0] == "__allow_legacy_custom_self_type"
    })
}

/// Whether a struct carries `@__transparent_wrapper`: it presents itself
/// as its single field, and upstream's `LowerLIT` replaces it by that
/// field.
pub fn is_transparent_wrapper(decorators: &[Decorator]) -> bool {
    decorators
        .iter()
        .any(|decorator| decorator.path.len() == 1 && decorator.path[0] == "__transparent_wrapper")
}

/// Whether a declaration carries `@unavailable`: it declares a signature
/// whose every use is an error, and has no body to lower.
pub fn is_unavailable(decorators: &[Decorator]) -> bool {
    decorators
        .iter()
        .any(|decorator| decorator.path.len() == 1 && decorator.path[0] == "unavailable")
}

/// The names a conformance or refinement list's entries spell, in source
/// order, skipping an entry that is no name: the check rejects that one
/// when it classifies the list.
pub fn trait_entry_names(entries: &[Expr]) -> impl Iterator<Item = &str> {
    entries.iter().filter_map(Expr::identifier)
}

/// Whether a declaration carries a decorator that bears on its body or its
/// identity.
///
/// `@__unsafe_nested_origins_read_only` and
/// `@__unsafe_nested_origins_read_none` do not: each states a contract to the
/// declaration's callers only.
pub fn has_body_decorator(decorators: &[Decorator]) -> bool {
    decorators
        .iter()
        .any(|decorator| UncheckedAccess::of_decorators(std::slice::from_ref(decorator)).is_none())
}

/// The trait names of a trait-position expression: one identifier, or a `&`
/// conjunction of them (`Copyable & Writable`, as `conforms_to` accepts).
/// `None` for any other shape.
pub fn trait_conjunction_names(expr: &Expr) -> Option<Vec<&str>> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(vec![name.as_str()]),
        ExprKind::Infix(InfixOp::BitAnd, left, right) => {
            let mut names = trait_conjunction_names(left)?;
            names.extend(trait_conjunction_names(right)?);
            Some(names)
        }
        _ => None,
    }
}

/// Canonicalize the whole-value destructor method name: upstream deprecated
/// `__del__` in favor of `__deinit__`.
///
/// Applied to method names at parse time so symbol mangling, overload maps,
/// and the VM's destructor lookup all see the canonical spelling.
pub fn canonical_destructor_name(name: &str) -> &str {
    match name {
        "__del__" => "__deinit__",
        other => other,
    }
}

/// The compile-time arguments a subscript's index spells.
///
/// None for the empty subscript `f[]`, else the index itself. A parenthesized tuple
/// (`G[(1, 2)]`) is one operand, as upstream's `SubscriptNode` reads it;
/// several operands parse as a `MultiIndex`.
pub fn subscript_param_args(index: &Expr) -> Vec<ParamArg> {
    match &index.kind {
        ExprKind::EmptySubscript => Vec::new(),
        _ => vec![subscript_param_arg(index)],
    }
}

/// The compile-time arguments a multi-argument subscript spells.
///
/// A keyword argument (`plus_one[n=3]`) is a named one. `None` when one is
/// a slice literal, which binds only a run-time `__getitem__` parameter.
pub fn multi_subscript_param_args(args: &[SubscriptArg]) -> Option<Vec<ParamArg>> {
    args.iter()
        .map(|argument| match argument {
            _ if argument.value().is_slice_literal() => None,
            SubscriptArg::Index(value) => Some(subscript_param_arg(value)),
            SubscriptArg::Keyword { name, value } => Some(ParamArg::Named {
                name: name.clone(),
                value: Box::new(subscript_param_arg(value)),
            }),
        })
        .collect()
}

/// One subscript index as a compile-time argument: the index expression,
/// as upstream's bracket operands are all expressions.
pub fn subscript_param_arg(index: &Expr) -> ParamArg {
    ParamArg::Value(index.clone())
}

/// One compile-time argument as the subscript operand that spells it.
///
/// The inverse of [`subscript_param_arg`]: a named argument becomes a
/// keyword operand. `None` for a named argument whose value is itself named.
pub fn subscript_arg(argument: ParamArg) -> Option<SubscriptArg> {
    let index = |argument: ParamArg| match argument {
        ParamArg::Value(value) => Some(value),
        ParamArg::Named { .. } => None,
    };
    match argument {
        ParamArg::Named { name, value } => {
            index(*value).map(|value| SubscriptArg::Keyword { name, value })
        }
        argument @ ParamArg::Value(_) => index(argument).map(SubscriptArg::Index),
    }
}

/// A subscript of `object` spelling the compile-time arguments `args`,
/// upstream's `SubscriptNode` built from its operands: the inverse of
/// [`Expr::bracket_operands`].
///
/// No argument is the empty subscript at `span`, one positional argument an
/// [`ExprKind::Index`], and any other list an [`ExprKind::MultiIndex`].
/// `None` where [`subscript_arg`] is.
pub fn subscript_application(
    object: Expr,
    args: impl IntoIterator<Item = ParamArg>,
    span: Span,
) -> Option<ExprKind> {
    let operands = args
        .into_iter()
        .map(subscript_arg)
        .collect::<Option<Vec<_>>>()?;
    let object = Box::new(object);
    Some(match <[_; 1]>::try_from(operands) {
        Ok([SubscriptArg::Index(index)]) => ExprKind::Index {
            object,
            index: Box::new(index),
        },
        Ok(operands) => ExprKind::MultiIndex {
            object,
            args: operands.into(),
        },
        Err(operands) if operands.is_empty() => ExprKind::Index {
            object,
            index: Box::new(Expr::new(ExprKind::EmptySubscript, span)),
        },
        Err(operands) => ExprKind::MultiIndex {
            object,
            args: operands,
        },
    })
}

/// The application `name[args]` at `span`: a [`subscript_application`] of
/// the identifier `name`. `None` where [`subscript_arg`] is.
pub fn named_subscript(name: &str, args: &[ParamArg], span: Span) -> Option<Expr> {
    let object = Expr::new(ExprKind::Identifier(name.to_string()), span);
    subscript_application(object, args.iter().cloned(), span).map(|kind| Expr::new(kind, span))
}

/// A function type `def[params](T1, mut T2, …) [thin] [raises [E]] [-> R]
/// [where …]`, upstream's function-type expression node.
///
/// Parameters retain optional conventions, origins, and diagnostic names
/// because those facts affect indirect-call ownership and reference results.
/// `thin` marks a non-capturing function pointer; without it the type is a
/// closure trait.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FunctionTypeExpr {
    /// Compile-time parameters declared by the callable contract.
    pub type_params: Vec<TypeParam>,
    pub params: Vec<FunctionTypeParam>,
    /// The result annotation; [`ExprKind::None`] when `->` is omitted.
    pub ret: Expr,
    /// The result's `ref[...]` convention: `Some` makes the result a
    /// reference to `ret`'s referent under these origins, as upstream reads
    /// `ref` after `->`.
    pub ret_reference: Option<OriginSpec>,
    pub thin: bool,
    pub raises: bool,
    pub raises_type: Option<Expr>,
    /// Trailing `where` clauses constraining the contract's own `def[...]`
    /// parameters. The clause binds to the innermost function type
    /// (upstream requires parenthesizing a function-type result to attach a
    /// declaration-level `where` after it). Compiled onto the anonymous
    /// contract's parameter declarations; rejected on plain annotations.
    pub where_clauses: Vec<Expr>,
}

/// One parameter in a source-level function/closure type.
///
/// Unlike [`FnParam`], it has no default; its regular or keyword-variadic role
/// and optional name are retained from spellings such as `def(mut writer:
/// Writer)` and `def(var **options: Int)`. `ty` is the parameter's annotation
/// expression.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FunctionTypeParam {
    pub name: Option<String>,
    pub kind: ParamKind,
    pub convention: Option<ArgConvention>,
    pub origin: Option<OriginSpec>,
    pub ty: Expr,
}

/// Source syntax inside a `ref[...]` clause.
///
/// Expressions are deliberately retained verbatim: `origin_of` arguments are
/// never evaluated, and semantic resolution belongs to the checker where
/// bindings have stable identities.
pub type OriginSpec = Vec<Expr>;

/// A compile-time **parameter** declared in a `[...]` list on a `struct` or
/// `def` header.
///
/// Syntactically uniform (`NAME: X`): it is a **type parameter** when `X` is
/// one or more traits (`T: Copyable & Movable`) or a **value parameter**
/// when `X` is a concrete type (`n: Int`). The checker classifies by resolving
/// `bounds` — a single member naming a type means a value parameter; traits
/// mean a type parameter. The checker retains and validates the declared
/// value type.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TypeParam {
    /// The source name. A leading `*` is retained for a variadic type pack.
    pub name: String,
    /// The `&` members of the bound, each the expression upstream evaluates
    /// in the type context, other than a function type (the
    /// [`Self::callable_bound`]): trait names, a name the check classifies
    /// by what it resolves to (a trait, a trait constant, a scalar or struct
    /// type), or a composition member the check rejects as no trait. Empty
    /// when [`Self::value_type`] is set. The generic AST walkers do not visit
    /// these members; the linker rewrites them as annotations.
    pub bounds: Vec<Expr>,
    /// The annotation expression of a syntactically unambiguous value
    /// parameter such as `items: List[Int]`, which the checker converts in
    /// its type context. Scalar value parameters are classified semantically.
    pub value_type: Option<Expr>,
    /// A retained callable right-hand side (`F: def(...)`), as the annotation
    /// expression the checker converts in its type context. Whether it
    /// denotes a callable type constraint or a compile-time function-value
    /// parameter is a semantic decision.
    pub callable_bound: Option<Expr>,
    /// Whether this parameter precedes the `//` infer-only marker.
    pub infer_only: bool,
    /// Whether this parameter is declared after a bare `*` or a `*pack`,
    /// so only a keyword argument binds it.
    pub keyword_only: bool,
    /// A retained compile-time default. Semantic classification and dependency
    /// checking happen after all earlier parameters have entered scope.
    pub default: Option<Expr>,
}

impl TypeParam {
    /// The bound members that are names, in source order.
    pub fn bound_names(&self) -> impl Iterator<Item = &str> {
        self.bounds.iter().filter_map(|member| match &member.kind {
            ExprKind::Identifier(name) => Some(name.as_str()),
            _ => None,
        })
    }

    /// The one bound member's name, when the bound is exactly one name.
    pub fn lone_bound(&self) -> Option<&str> {
        match self.bounds.as_slice() {
            [
                Expr {
                    kind: ExprKind::Identifier(name),
                    ..
                },
            ] => Some(name),
            _ => None,
        }
    }

    /// The bound's spelled head: the [`Self::value_type`]'s head
    /// (`Self.NAME`, the root name of a qualified or applied type,
    /// `type_of`, `__generator_type`, or `None`), else the lone bound name.
    pub fn spelled_head(&self) -> Option<Cow<'_, str>> {
        match &self.value_type {
            Some(value_type) => Some(spelled_head(value_type)),
            None => self.lone_bound().map(Cow::Borrowed),
        }
    }

    /// The name this parameter's spelled type binds to `keyword` (`m` for
    /// `mut`, `r` for `_mlir_origin` in `o: Origin[mut=m,
    /// _mlir_origin=r]`), when it binds a bare name.
    pub fn type_keyword_name(&self, keyword: &str) -> Option<String> {
        let (_, args) = self.value_type.as_ref()?.bracket_application()?;
        args.iter().find_map(|argument| match argument {
            ParamArg::Named { name, value } if name == keyword => match value.as_ref() {
                ParamArg::Value(Expr {
                    kind: ExprKind::Identifier(bound),
                    ..
                }) => Some(bound.clone()),
                _ => None,
            },
            _ => None,
        })
    }

    /// Whether this parameter is the raw `_mlir_origin` binder a sibling
    /// origin parameter among `siblings` names (`r` of `o: Origin[mut=m,
    /// _mlir_origin=r]`): it holds what that origin decides, as upstream
    /// infers `o._mlir_origin` from `o`.
    pub fn is_raw_origin_binder(&self, siblings: &[Self]) -> bool {
        self.infer_only
            && siblings.iter().any(|sibling| {
                sibling.type_keyword_name("_mlir_origin").as_ref() == Some(&self.name)
            })
    }

    /// This parameter's binder slot among `siblings`, its own list: its
    /// declared position, origin parameters counted.
    pub fn binder_slot(&self, siblings: &[Self]) -> usize {
        siblings
            .iter()
            .take_while(|sibling| sibling.name != self.name)
            .count()
    }
}

/// A parameter **argument** supplied in a `[...]` list at a use site, i.e. a
/// `Pair[Int]` / `FixedBuffer[8]`.
///
/// Every operand is an expression, as upstream's bracket operands are; the
/// checker classifies one as a type or a value by what it denotes.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ParamArg {
    Value(Expr),
    /// A keyword compile-time argument (`name=value`).
    Named {
        name: String,
        value: Box<Self>,
    },
}

impl ParamArg {
    /// The operand of a positional `*` spread (`Ts` in `*Ts`, `Self.Ts` in
    /// `*Self.Ts`); `None` for any other argument.
    pub fn spread_operand(&self) -> Option<&Expr> {
        match self {
            Self::Value(Expr {
                kind: ExprKind::Spread(operand),
                ..
            }) => Some(operand),
            _ => None,
        }
    }
}

/// A SIMD element type — the `<dt>` in `SIMD[DType.<dt>, width]`.
///
/// Every member of upstream's `struct DType` is a variant, so its value
/// prints, compares, and answers its predicates. A `SIMD` lane exists only
/// for the dtypes [`Self::has_lane`] admits: the index integers, the
/// fixed-width integers up to 64 bits, `float16`, `float32`, `float64`, and
/// `bool`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Dtype {
    /// Platform-sized signed integer, used by `Int = Scalar[DType.int]`.
    Int,
    /// Platform-sized unsigned integer, used by `UInt = Scalar[DType.uint]`.
    UInt,
    Int8,
    Int16,
    Int32,
    Int64,
    UInt8,
    UInt16,
    UInt32,
    UInt64,
    Float16,
    Float32,
    Float64,
    Bool,
    /// Upstream's `_uint1`.
    UInt1,
    /// Upstream's `_uint2`.
    UInt2,
    /// Upstream's `_uint4`.
    UInt4,
    UInt128,
    Int128,
    UInt256,
    Int256,
    Float4E2M1Fn,
    Float6E2M3Fn,
    Float6E3M2Fn,
    Float8E8M0Fnu,
    Float8E3M4,
    Float8E4M3Fn,
    Float8E4M3Fnuz,
    Float8E5M2,
    Float8E5M2Fnuz,
    BFloat16,
}

impl Dtype {
    /// The `DType.<name>` spelling → the dtype (e.g. `"int32"` → `Int32`).
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "int" => Self::Int,
            "uint" => Self::UInt,
            "int8" => Self::Int8,
            "int16" => Self::Int16,
            "int32" => Self::Int32,
            "int64" => Self::Int64,
            "uint8" => Self::UInt8,
            "uint16" => Self::UInt16,
            "uint32" => Self::UInt32,
            "uint64" => Self::UInt64,
            "float16" => Self::Float16,
            "float32" => Self::Float32,
            "float64" => Self::Float64,
            "bool" => Self::Bool,
            "_uint1" => Self::UInt1,
            "_uint2" => Self::UInt2,
            "_uint4" => Self::UInt4,
            "uint128" => Self::UInt128,
            "int128" => Self::Int128,
            "uint256" => Self::UInt256,
            "int256" => Self::Int256,
            "float4_e2m1fn" => Self::Float4E2M1Fn,
            "float6_e2m3fn" => Self::Float6E2M3Fn,
            "float6_e3m2fn" => Self::Float6E3M2Fn,
            "float8_e8m0fnu" => Self::Float8E8M0Fnu,
            "float8_e3m4" => Self::Float8E3M4,
            "float8_e4m3fn" => Self::Float8E4M3Fn,
            "float8_e4m3fnuz" => Self::Float8E4M3Fnuz,
            "float8_e5m2" => Self::Float8E5M2,
            "float8_e5m2fnuz" => Self::Float8E5M2Fnuz,
            "bfloat16" => Self::BFloat16,
            _ => return None,
        })
    }

    /// The `DType.<name>` spelling of this dtype.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::UInt => "uint",
            Self::Int8 => "int8",
            Self::Int16 => "int16",
            Self::Int32 => "int32",
            Self::Int64 => "int64",
            Self::UInt8 => "uint8",
            Self::UInt16 => "uint16",
            Self::UInt32 => "uint32",
            Self::UInt64 => "uint64",
            Self::Float16 => "float16",
            Self::Float32 => "float32",
            Self::Float64 => "float64",
            Self::Bool => "bool",
            Self::UInt1 => "_uint1",
            Self::UInt2 => "_uint2",
            Self::UInt4 => "_uint4",
            Self::UInt128 => "uint128",
            Self::Int128 => "int128",
            Self::UInt256 => "uint256",
            Self::Int256 => "int256",
            Self::Float4E2M1Fn => "float4_e2m1fn",
            Self::Float6E2M3Fn => "float6_e2m3fn",
            Self::Float6E3M2Fn => "float6_e3m2fn",
            Self::Float8E8M0Fnu => "float8_e8m0fnu",
            Self::Float8E3M4 => "float8_e3m4",
            Self::Float8E4M3Fn => "float8_e4m3fn",
            Self::Float8E4M3Fnuz => "float8_e4m3fnuz",
            Self::Float8E5M2 => "float8_e5m2",
            Self::Float8E5M2Fnuz => "float8_e5m2fnuz",
            Self::BFloat16 => "bfloat16",
        }
    }

    /// The KGEN mnemonic of this dtype, which `!kgen.simd<N, …>` and
    /// `!kgen.scalar<…>` storage types spell (`si32`, `index`, `f64`).
    pub const fn kgen_mnemonic(self) -> &'static str {
        match self {
            Self::Int => "index",
            Self::UInt => "uindex",
            Self::Int8 => "si8",
            Self::Int16 => "si16",
            Self::Int32 => "si32",
            Self::Int64 => "si64",
            Self::UInt8 => "ui8",
            Self::UInt16 => "ui16",
            Self::UInt32 => "ui32",
            Self::UInt64 => "ui64",
            Self::Float16 => "f16",
            Self::Float32 => "f32",
            Self::Float64 => "f64",
            Self::Bool => "bool",
            Self::UInt1 => "ui1",
            Self::UInt2 => "ui2",
            Self::UInt4 => "ui4",
            Self::UInt128 => "ui128",
            Self::Int128 => "si128",
            Self::UInt256 => "ui256",
            Self::Int256 => "si256",
            Self::Float4E2M1Fn => "f4e2m1fn",
            Self::Float6E2M3Fn => "f6e2m3fn",
            Self::Float6E3M2Fn => "f6e3m2fn",
            Self::Float8E8M0Fnu => "f8e8m0fnu",
            Self::Float8E3M4 => "f8e3m4",
            Self::Float8E4M3Fn => "f8e4m3fn",
            Self::Float8E4M3Fnuz => "f8e4m3fnuz",
            Self::Float8E5M2 => "f8e5m2",
            Self::Float8E5M2Fnuz => "f8e5m2fnuz",
            Self::BFloat16 => "bf16",
        }
    }

    /// The dtype a KGEN mnemonic names (`"si32"` → `Int32`), or `None`.
    pub fn from_kgen_mnemonic(mnemonic: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|dtype| dtype.kgen_mnemonic() == mnemonic)
    }

    /// The scalar alias (`Int32`, `Float16`, …) that means
    /// `SIMD[DType.<self>, 1]`, or `None` for `bool` (which has no alias).
    pub const fn scalar_alias_item(self) -> Option<LangItem> {
        Some(match self {
            Self::Int8 => LangItem::Int8,
            Self::Int16 => LangItem::Int16,
            Self::Int32 => LangItem::Int32,
            Self::Int64 => LangItem::Int64,
            Self::UInt8 => LangItem::UInt8,
            Self::UInt16 => LangItem::UInt16,
            Self::UInt32 => LangItem::UInt32,
            Self::UInt64 => LangItem::UInt64,
            Self::Float16 => LangItem::Float16,
            Self::Float32 => LangItem::Float32,
            // `Int`, `UInt`, and `Float64` name their scalars too, but
            // conversion routes them as the builtin numeric names, `bool`
            // is spelled by `Bool`, and the dtypes `has_lane` refuses have
            // no lane to convert to.
            _ => return None,
        })
    }

    /// The spelling of [`Self::scalar_alias_item`].
    pub const fn scalar_alias(self) -> Option<&'static str> {
        match self.scalar_alias_item() {
            Some(item) => Some(item.name()),
            None => None,
        }
    }

    /// The type name a width-1 `SIMD` of this dtype spells its `repr` with
    /// (`Int32(4)`, `Float64(0.5)`), as upstream's `_scalar_repr_alias`
    /// answers it: every scalar alias, `Int`, `UInt`, and `Float64` included, and
    /// `None` for `bool`, whose `SIMD[DType.bool, 1]` keeps the verbose form.
    pub const fn repr_alias(self) -> Option<&'static str> {
        match self {
            Self::Int => Some(LangItem::Int.name()),
            Self::UInt => Some(LangItem::UInt.name()),
            Self::Float64 => Some(LangItem::Float64.name()),
            _ => self.scalar_alias(),
        }
    }

    /// The dtype a scalar alias names (`"Int32"` → `Int32`), or `None`.
    pub fn from_scalar_alias(name: &str) -> Option<Self> {
        // Mojo's `Byte` is an exact public alias of `UInt8`, not a distinct
        // byte-string or character type.
        if name == LangItem::Byte.name() {
            return Some(Self::UInt8);
        }
        Self::ALL
            .into_iter()
            .find(|d| d.scalar_alias() == Some(name))
    }

    /// The logical bit width of one lane (`bool` is one bit, `_uint4` and
    /// `float4_e2m1fn` four); a sub-byte lane is stored in a byte.
    pub const fn bit_width(self) -> u32 {
        match self {
            Self::Bool | Self::UInt1 => 1,
            Self::UInt2 => 2,
            Self::UInt4 | Self::Float4E2M1Fn => 4,
            Self::Float6E2M3Fn | Self::Float6E3M2Fn => 6,
            Self::Int8
            | Self::UInt8
            | Self::Float8E8M0Fnu
            | Self::Float8E3M4
            | Self::Float8E4M3Fn
            | Self::Float8E4M3Fnuz
            | Self::Float8E5M2
            | Self::Float8E5M2Fnuz => 8,
            Self::Int16 | Self::UInt16 | Self::Float16 | Self::BFloat16 => 16,
            Self::Int32 | Self::UInt32 | Self::Float32 => 32,
            Self::Int | Self::UInt | Self::Int64 | Self::UInt64 | Self::Float64 => 64,
            Self::Int128 | Self::UInt128 => 128,
            Self::Int256 | Self::UInt256 => 256,
        }
    }

    /// Whether a `SIMD` lane of this dtype exists: every dtype but the
    /// sub-byte and wide integers and the float formats other than
    /// `float16`, `float32`, and `float64`. A concrete `SIMD` of any other
    /// dtype is refused when its instance is elaborated.
    pub const fn has_lane(self) -> bool {
        matches!(
            self,
            Self::Int
                | Self::UInt
                | Self::Int8
                | Self::Int16
                | Self::Int32
                | Self::Int64
                | Self::UInt8
                | Self::UInt16
                | Self::UInt32
                | Self::UInt64
                | Self::Float16
                | Self::Float32
                | Self::Float64
                | Self::Bool
        )
    }

    /// The name `DType.write_to` prints for this dtype, or `None` for the
    /// sub-byte unsigned integers, which upstream's `write_to` has no arm
    /// for and prints `<<unknown>>`.
    pub const fn write_name(self) -> Option<&'static str> {
        match self {
            Self::UInt1 | Self::UInt2 | Self::UInt4 => None,
            _ => Some(self.name()),
        }
    }

    /// Whether this dtype's lanes are floating-point.
    pub const fn is_float(self) -> bool {
        self.is_floating_point()
    }

    /// Whether this is a float lane narrower than `f64`: the VM and the
    /// native lowering compute it at double precision and round the result
    /// to the lane.
    pub const fn is_narrow_float(self) -> bool {
        matches!(self, Self::Float16 | Self::Float32)
    }

    /// Round a double-precision result to this float lane (`float16` and
    /// `float32` round, `float64` is exact). A NaN keeps the bits the lane
    /// can hold, quiet or signaling, so a held lane is a fixed point.
    pub fn round_lane(self, value: f64) -> f64 {
        use mojito_common::float::{
            f16_lane_bits, f16_lane_from_bits, f32_lane_bits, f32_lane_from_bits, round_f16,
        };
        match self {
            Self::Float16 if value.is_nan() => f16_lane_from_bits(f16_lane_bits(value)),
            Self::Float16 => round_f16(value),
            Self::Float32 if value.is_nan() => f32_lane_from_bits(f32_lane_bits(value)),
            Self::Float32 => f64::from(value as f32),
            _ => value,
        }
    }

    /// An exact float literal correctly rounded to this float lane and
    /// widened back to `f64`, or `None` when it does not fit a double.
    pub fn float_literal_lane(self, literal: &mojito_common::literal::FloatLiteral) -> Option<f64> {
        match self {
            Self::Float16 => literal.to_f16().map(mojito_common::float::f16::to_f64),
            Self::Float32 => literal.to_f32().map(f64::from),
            _ => literal.to_f64(),
        }
    }

    /// Upstream's one-byte `!kgen.dtype` code, whose bits the predicates
    /// below test: `DTYPE_INTEGER_MASK` marks a sized integer,
    /// `DTYPE_FLOAT_MASK` a float, and `DTYPE_SIGNED_MASK` signedness.
    pub const fn code(self) -> u8 {
        match self {
            Self::Bool => 1,
            Self::Int => 3,
            Self::UInt => 4,
            Self::UInt8 => 134,
            Self::Int8 => 135,
            Self::UInt16 => 136,
            Self::Int16 => 137,
            Self::UInt32 => 138,
            Self::Int32 => 139,
            Self::UInt64 => 140,
            Self::Int64 => 141,
            Self::Float16 => 79,
            Self::Float32 => 81,
            Self::Float64 => 82,
            Self::UInt1 => 128,
            Self::UInt2 => 130,
            Self::UInt4 => 132,
            Self::UInt128 => 142,
            Self::Int128 => 143,
            Self::UInt256 => 144,
            Self::Int256 => 145,
            Self::Float4E2M1Fn => 64,
            Self::Float6E2M3Fn => 65,
            Self::Float6E3M2Fn => 66,
            Self::Float8E8M0Fnu => 73,
            Self::Float8E3M4 => 74,
            Self::Float8E4M3Fn => 75,
            Self::Float8E4M3Fnuz => 76,
            Self::Float8E5M2 => 77,
            Self::Float8E5M2Fnuz => 78,
            Self::BFloat16 => 80,
        }
    }

    /// The dtype whose [`Self::code`] is `code`, as upstream's
    /// `pop.dtype.from_ui8` reads it; `None` for a code no Mojito dtype has.
    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|dtype| dtype.code() == code)
    }

    /// Every dtype, in declaration order.
    pub const ALL: [Self; 31] = [
        Self::Int,
        Self::UInt,
        Self::Int8,
        Self::Int16,
        Self::Int32,
        Self::Int64,
        Self::UInt8,
        Self::UInt16,
        Self::UInt32,
        Self::UInt64,
        Self::Float16,
        Self::Float32,
        Self::Float64,
        Self::Bool,
        Self::UInt1,
        Self::UInt2,
        Self::UInt4,
        Self::UInt128,
        Self::Int128,
        Self::UInt256,
        Self::Int256,
        Self::Float4E2M1Fn,
        Self::Float6E2M3Fn,
        Self::Float6E3M2Fn,
        Self::Float8E8M0Fnu,
        Self::Float8E3M4,
        Self::Float8E4M3Fn,
        Self::Float8E4M3Fnuz,
        Self::Float8E5M2,
        Self::Float8E5M2Fnuz,
        Self::BFloat16,
    ];

    /// `DType.is_floating_point()`.
    pub const fn is_floating_point(self) -> bool {
        self.matches_mask(DTYPE_FLOAT_MASK)
    }

    /// `DType.is_integral()`: an index integer or a sized integer.
    pub const fn is_integral(self) -> bool {
        matches!(self, Self::Int | Self::UInt) || self.matches_mask(DTYPE_INTEGER_MASK)
    }

    /// `DType.is_signed()`.
    pub const fn is_signed(self) -> bool {
        self.is_floating_point() || (self.is_integral() && self.matches_mask(DTYPE_SIGNED_MASK))
    }

    /// `DType.is_unsigned()`: the unsigned index integer, whose code carries
    /// neither mask bit, or an unsigned sized integer.
    pub const fn is_unsigned(self) -> bool {
        matches!(self, Self::UInt)
            || (self.matches_mask(DTYPE_INTEGER_MASK) && !self.matches_mask(DTYPE_SIGNED_MASK))
    }

    /// `DType.is_float8()`: one of the six eight-bit float formats.
    pub const fn is_float8(self) -> bool {
        matches!(
            self,
            Self::Float8E8M0Fnu
                | Self::Float8E3M4
                | Self::Float8E4M3Fn
                | Self::Float8E4M3Fnuz
                | Self::Float8E5M2
                | Self::Float8E5M2Fnuz
        )
    }

    /// `DType.is_half_float()`: `bfloat16` or `float16`.
    pub const fn is_half_float(self) -> bool {
        matches!(self, Self::BFloat16 | Self::Float16)
    }

    /// `DType.is_numeric()`: integral, or a float other than the
    /// non-arithmetic low-precision formats `float4_e2m1fn`, `float6_*`,
    /// and `float8_e8m0fnu`.
    pub const fn is_numeric(self) -> bool {
        self.is_integral()
            || (self.is_floating_point()
                && !matches!(
                    self,
                    Self::Float4E2M1Fn
                        | Self::Float6E2M3Fn
                        | Self::Float6E3M2Fn
                        | Self::Float8E8M0Fnu
                ))
    }

    const fn matches_mask(self, mask: u8) -> bool {
        self.code() & mask != 0
    }
}

/// Upstream's `_mIsSigned` bit of a dtype code.
pub const DTYPE_SIGNED_MASK: u8 = 1;
/// Upstream's `_mIsFloat` bit of a dtype code.
pub const DTYPE_FLOAT_MASK: u8 = 64;
/// Upstream's `_mIsInteger` bit of a dtype code (sized integers only).
pub const DTYPE_INTEGER_MASK: u8 = 128;

/// A typed struct field, e.g. `a: Int`. (Function parameters use `FnParam`.)
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Param {
    pub name: String,
    /// The field's annotation expression, which the checker converts in its
    /// type context.
    pub ty: Expr,
}

/// A function/method parameter, e.g. `a: Int`, `b: Int = 2`, `*rest: Int`,
/// `var **opts: Int`, or `mut x: Int`.
///
/// Defaults, variadics, and the supported conventions participate in checking
/// and VM argument binding.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FnParam {
    pub name: String,
    /// The annotation expression, which the checker converts in its type
    /// context.
    pub ty: Expr,
    /// A default value (`= expr`), for an optional argument. `None` if required.
    pub default: Option<Expr>,
    /// `*args` (variadic) / `**kwargs` (keyword variadic) / a plain parameter.
    pub kind: ParamKind,
    /// An argument convention (`imm`/`mut`/`var`/`out`); `None` = default.
    pub convention: Option<ArgConvention>,
    /// Retained source origin clause for a `ref[...]` convention.
    pub origin: Option<OriginSpec>,
}

/// A declared parameter as a call binds it and a lowering frames it: its
/// name, kind, convention, and default, whatever holds its type.
pub trait DeclaredParam {
    fn name(&self) -> &str;
    fn kind(&self) -> ParamKind;
    fn convention(&self) -> Option<ArgConvention>;
    /// Whether the parameter declares a default, which makes it optional.
    fn has_default(&self) -> bool;

    /// Whether this is a named `out` result: a callee-local slot the callable
    /// returns, which no caller passes.
    fn is_named_result(&self) -> bool {
        self.kind() == ParamKind::Regular && self.convention() == Some(ArgConvention::Out)
    }
}

impl<P: DeclaredParam + ?Sized> DeclaredParam for &P {
    fn name(&self) -> &str {
        (**self).name()
    }

    fn kind(&self) -> ParamKind {
        (**self).kind()
    }

    fn convention(&self) -> Option<ArgConvention> {
        (**self).convention()
    }

    fn has_default(&self) -> bool {
        (**self).has_default()
    }
}

impl DeclaredParam for FnParam {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> ParamKind {
        self.kind
    }

    fn convention(&self) -> Option<ArgConvention> {
        self.convention
    }

    fn has_default(&self) -> bool {
        self.default.is_some()
    }
}

/// A declared parameter that also holds its annotation as written, which a
/// symbol spells.
pub trait AnnotatedParam: DeclaredParam {
    fn annotation(&self) -> &Expr;
}

impl<P: AnnotatedParam + ?Sized> AnnotatedParam for &P {
    fn annotation(&self) -> &Expr {
        (**self).annotation()
    }
}

impl AnnotatedParam for FnParam {
    fn annotation(&self) -> &Expr {
        &self.ty
    }
}

/// The named `out` result among `params`, when the callable declares one.
pub fn named_result(params: &[FnParam]) -> Option<&FnParam> {
    params
        .iter()
        .find(|param| DeclaredParam::is_named_result(*param))
}

/// Whether a `FnParam` is a plain parameter or a variadic (`*args`/`**kwargs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ParamKind {
    Regular,
    /// `*name: T` — a positional variadic parameter.
    Variadic,
    /// `var **name: T` — a consuming keyword-variadic parameter.
    KwVariadic,
}

/// An argument-passing convention on an ordinary parameter (Mojo's `imm`
/// (a.k.a.
///
/// borrowed, the default), `mut`, `var`, `out`, and `ref` — a
/// parametric-mutability reference). `imm`, `mut`, `var`, call-scoped `ref`,
/// and a single named `out` result on a function or a method are modeled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ArgConvention {
    /// `imm` — the immutable convention. The legacy `read` spelling is a hard
    /// error (removed upstream 2026-08) with a targeted migration diagnostic.
    Imm,
    Mut,
    Var,
    Out,
    Ref,
    /// `deinit` — the destructor/consuming-move convention: grants exclusive
    /// ownership and marks the value destroyed at function end. Current Mojo's
    /// `def __del__(deinit self)`.
    Deinit,
}

impl ArgConvention {
    /// Whether a parameter declared with `convention` is a written-back
    /// reference (`mut`/`ref`).
    pub const fn is_reference(convention: Option<Self>) -> bool {
        matches!(convention, Some(Self::Mut | Self::Ref))
    }
}

/// A keyword argument at a call site: `name=value`. Structural binding is owned
/// by `crate::call`; the checker and VM interpret the matched argument slot.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KwArg {
    pub name: String,
    pub value: Expr,
}

/// One argument inside a multi-dimensional subscript: an index
/// expression, positional or by keyword. A slice literal is one such
/// expression ([`ExprKind::SliceLiteral`]).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SubscriptArg {
    Index(Expr),
    /// `name=value` — a keyword subscript argument (`s[byte=i]`,
    /// `s[byte=a:b]`), dispatched to a keyword-only
    /// `__getitem__`/`__setitem__` parameter, or a keyword parameter
    /// argument (`Origin[mut=True]`) when the checker classifies the
    /// bracket's base as a type or callable.
    Keyword {
        name: String,
        value: Expr,
    },
}

impl SubscriptArg {
    /// The argument's index expression.
    pub const fn value(&self) -> &Expr {
        match self {
            Self::Index(value) | Self::Keyword { value, .. } => value,
        }
    }

    /// The argument's index expression, mutably.
    pub const fn value_mut(&mut self) -> &mut Expr {
        match self {
            Self::Index(value) | Self::Keyword { value, .. } => value,
        }
    }
}

/// Internal call-AST marker for current Mojo's moved keyword-dictionary
/// forwarding form, `**kwargs^`.
///
/// Keeping it in the keyword stream preserves source evaluation order while
/// the checker and VM distinguish it from a named keyword.
pub const FORWARDED_KWARGS_NAME: &str = "**";

impl KwArg {
    pub fn is_forwarded(&self) -> bool {
        self.name == FORWARDED_KWARGS_NAME
    }
}

/// A decorator `@name`, `@dotted.name`, or `@name(args)` preceding a `def` or
/// `struct` (or a struct method).
///
/// Parsed into the AST. `@fieldwise_init` on a struct sets
/// `Stmt::Struct.fieldwise_init`, and a callable's inline decorators set its
/// declaration's inline level (`mojito_dialect::declaration::InlineLevel`);
/// the checker validates every decorator against the site it decorates.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Decorator {
    /// The dotted name parts, e.g. `["always_inline"]` or `["a", "b"]`.
    pub path: Vec<String>,
    /// Positional arguments in `@deco(args)`; empty if no `(...)`.
    pub args: Vec<Expr>,
    /// Keyword arguments in `@deco(k=v)`; empty if none.
    pub kwargs: Vec<KwArg>,
}

/// A `def` method inside a `struct`. `self` (the receiver, first except
/// where an initializer's `out self` follows other arguments) is not stored
/// in `params`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Method {
    pub name: String,
    pub type_params: Vec<TypeParam>,
    /// Whether the method has a `self` receiver. `false` for a `@staticmethod`,
    /// which uses the ordinary call ABI without an implicit receiver slot.
    pub has_self: bool,
    /// The receiver's argument convention: `None` = plain read-only `self`,
    /// `Some(Mut)` = `mut self` (writable, mutations persist). `out self` is the
    /// constructor convention, `deinit self` the destructor convention, and
    /// owned/read receivers participate in lifecycle and call checking.
    pub self_convention: Option<ArgConvention>,
    pub self_origin: Option<OriginSpec>,
    /// The receiver's annotation expression (`out self: W[2]`), `None` when
    /// `self` is unannotated. On `out self` it is the initializer's refined result
    /// type; on any other receiver the checker accepts only `Self`.
    pub self_type: Option<Expr>,
    /// How many of `params` an initializer declares before its `out self`
    /// (`__init__[T: Iterable](ref iterable: T, out self: List[...])`): the
    /// arguments the receiver's annotation may read. `0` on every other
    /// receiver, which comes first.
    pub receiver_index: usize,
    /// Decorators preceding the method (`@staticmethod`, …), validated by the
    /// checker.
    pub decorators: Vec<Decorator>,
    pub params: Vec<FnParam>,
    /// Index of a `/` (positional-only) marker in `params`, if present (parsed).
    pub positional_only: Option<usize>,
    /// Index of a bare `*` (keyword-only) marker in `params`, if present (parsed).
    pub keyword_only: Option<usize>,
    /// Whether the `raises` effect was declared.
    pub raises: bool,
    /// The declared typed error's annotation expression, or `None` for bare
    /// `raises`/non-raising.
    pub raises_type: Option<Expr>,
    /// The result's annotation expression, which the checker converts in its
    /// type context.
    pub ret: Option<Expr>,
    /// The result's `ref[...]` convention: `Some` makes the result a
    /// reference to `ret`'s referent under these origins.
    pub ret_reference: Option<OriginSpec>,
    pub where_clauses: Vec<Expr>,
    /// The `__accesses(...)` clause after the `where` clauses.
    pub accesses: Option<AccessesClause>,
    pub body: Vec<Stmt>,
    /// Where the method came from, when not from source. The parser never
    /// sets it.
    pub provenance: MethodProvenance,
}

/// How a [`Method`] came to be declared.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum MethodProvenance {
    /// Written in source.
    #[default]
    Source,
    /// Materialized from a built-in trait's default (Copyable's `copy`,
    /// Hashable's `__hash__`) rather than written in source: its body
    /// serves every instance of a generic struct, which mints no clone of
    /// it. It is as available as the conformance that reaches it: the
    /// trait named here when that conformance is conditional, whose
    /// compiled header condition is its availability.
    SynthesizedDefault(Option<String>),
}

/// A signature's `__accesses(...)` clause: how the callee reaches the
/// storage and origins its arguments carry, in place of what their
/// conventions and types say.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AccessesClause {
    pub entries: Vec<AccessEntry>,
    pub span: Span,
}

impl AccessesClause {
    /// The expressions the clause's entries spell, in source order.
    pub fn exprs(&self) -> impl Iterator<Item = &Expr> {
        self.entries.iter().filter_map(|entry| match entry {
            AccessEntry::Origin { origin, .. } => Some(origin),
            AccessEntry::NestedOrigins { mode, .. } => Some(mode),
            AccessEntry::Unchecked(_) => None,
        })
    }

    /// [`Self::exprs`], mutably.
    pub fn exprs_mut(&mut self) -> impl Iterator<Item = &mut Expr> {
        self.entries.iter_mut().filter_map(|entry| match entry {
            AccessEntry::Origin { origin, .. } => Some(origin),
            AccessEntry::NestedOrigins { mode, .. } => Some(mode),
            AccessEntry::Unchecked(_) => None,
        })
    }
}

/// One specifier of an [`AccessesClause`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AccessEntry {
    /// `none ORIGIN`, `imm ORIGIN`, or `mut ORIGIN`.
    Origin {
        access: AccessKind,
        origin: Expr,
        span: Span,
    },
    /// The clause's string form, which spells one of the two nested-origin
    /// decorators and makes that decorator's unchecked promise.
    Unchecked(UncheckedAccess),
    /// `nested_origins=MODE`.
    NestedOrigins { mode: Expr, span: Span },
}

/// The access one [`AccessEntry::Origin`] allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AccessKind {
    None,
    Imm,
    Mut,
}

/// The promise a nested-origin decorator, or the string form of an
/// [`AccessesClause`], makes of every origin the argument types carry. No
/// body is checked against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UncheckedAccess {
    /// `__unsafe_nested_origins_read_only`.
    ReadOnly,
    /// `__unsafe_nested_origins_read_none`.
    ReadNone,
}

impl UncheckedAccess {
    /// The promise `spelling` names, as a decorator or a string form.
    pub fn of_spelling(spelling: &str) -> Option<Self> {
        match spelling {
            "__unsafe_nested_origins_read_only" => Some(Self::ReadOnly),
            "__unsafe_nested_origins_read_none" => Some(Self::ReadNone),
            _ => None,
        }
    }

    /// The promise a declaration's `decorators` make: the stricter one when
    /// both appear, as at the pin.
    pub fn of_decorators(decorators: &[Decorator]) -> Option<Self> {
        let promises = || {
            decorators
                .iter()
                .filter_map(|decorator| match decorator.path.as_slice() {
                    [name] => Self::of_spelling(name),
                    _ => None,
                })
        };
        promises()
            .find(|promise| *promise == Self::ReadNone)
            .or_else(|| promises().next())
    }
}

/// A method in a `trait`: either a **requirement** (`def …:` with a `...`
/// body, which a conforming struct must supply) or a **default
/// implementation** (a real body).
///
/// Like `Method`, `self` is the implicit first parameter and is not stored in
/// `params`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TraitMethod {
    pub name: String,
    /// The method's decorators, outermost first, as a struct method's are.
    pub decorators: Vec<Decorator>,
    pub type_params: Vec<TypeParam>,
    /// The receiver's argument convention: `None` = plain read-only `self`,
    /// or one of Mojo's explicit receiver conventions (`mut self`, `var self`,
    /// `ref self`, ...). Like `Method`, `self` is implicit and not stored in
    /// `params`.
    pub self_convention: Option<ArgConvention>,
    pub self_origin: Option<OriginSpec>,
    /// The receiver's annotation expression, `None` when `self` is
    /// unannotated. A trait requirement accepts only `Self`.
    pub self_type: Option<Expr>,
    pub params: Vec<FnParam>,
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    /// Whether the trait requirement/default declares a `raises` effect.
    pub raises: bool,
    /// The declared typed error's annotation expression, or `None` for bare
    /// `raises`/non-raising.
    pub raises_type: Option<Expr>,
    /// The result's annotation expression, which the checker converts in its
    /// type context.
    pub ret: Option<Expr>,
    /// The result's `ref[...]` convention: `Some` makes the result a
    /// reference to `ret`'s referent under these origins.
    pub ret_reference: Option<OriginSpec>,
    pub where_clauses: Vec<Expr>,
    /// The `__accesses(...)` clause after the `where` clauses.
    pub accesses: Option<AccessesClause>,
    /// The method body. `None` for a pure requirement (`...`); `Some(body)` for a
    /// **default implementation**, which is the trait's member `Trait.method`,
    /// one function over the trait's `Self`.
    pub default_body: Option<Vec<Stmt>>,
}

/// A `comptime NAME: Type` **member requirement** inside a `trait` body.
///
/// It is a compile-time constant / associated alias a conforming struct
/// must define (`comptime count: Int`, `comptime EltType: Copyable`),
/// unless it declares a default (`comptime K: Int = 3`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TraitComptime {
    pub name: String,
    /// Parameter declarations of a parameterized associated type
    /// (`comptime IteratorType[iterable_mut: Bool, //, iterable_origin:
    /// Origin[mut=iterable_mut]]: Iterator`); empty for a monomorphic member.
    pub params: Vec<TypeParam>,
    /// The member's annotation expression, where an `&` chain composes
    /// traits, converted in the checker's type context.
    pub ty: Expr,
    /// Optional availability constraint, including the diagnostic tuple form.
    pub where_clauses: Vec<Expr>,
    /// The member a conformer that omits it takes, read with `Self` as
    /// the conformer.
    pub default: Option<Expr>,
}

/// Whether a declaration of cases is an `enum`, whose cases carry no
/// payload, or a `union`, whose every case carries exactly one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SumKind {
    Enum,
    Union,
}

impl SumKind {
    /// The declaration keyword, as diagnostics spell it.
    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Enum => "enum",
            Self::Union => "union",
        }
    }
}

/// The cases of an `enum` or `union` declaration, in order, with the kind
/// of declaration they belong to. They read as the slice of cases.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SumCases {
    pub kind: SumKind,
    pub cases: Vec<EnumCase>,
}

impl std::ops::Deref for SumCases {
    type Target = [EnumCase];

    fn deref(&self) -> &[EnumCase] {
        &self.cases
    }
}

impl std::ops::DerefMut for SumCases {
    fn deref_mut(&mut self) -> &mut [EnumCase] {
        &mut self.cases
    }
}

impl<'a> IntoIterator for &'a SumCases {
    type Item = &'a EnumCase;
    type IntoIter = std::slice::Iter<'a, EnumCase>;

    fn into_iter(self) -> Self::IntoIter {
        self.cases.iter()
    }
}

impl<'a> IntoIterator for &'a mut SumCases {
    type Item = &'a mut EnumCase;
    type IntoIter = std::slice::IterMut<'a, EnumCase>;

    fn into_iter(self) -> Self::IntoIter {
        self.cases.iter_mut()
    }
}

/// One `case` of an `enum` or `union`.
///
/// An enum case (`case red`) carries no payload. A union case (`case
/// name(T, U)`) carries one payload: `Tuple[]` for `()`, the written type
/// for one, and a `Tuple` of them for several.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EnumCase {
    pub name: String,
    /// The payload annotation expressions, each converted in the checker's
    /// type context.
    pub payload: Vec<Expr>,
    /// The `case` declaration's source span, where each member it generates
    /// is located.
    pub span: Span,
}

/// A `comptime NAME = expr` associated compile-time fact inside a `struct` body.
/// These are declarations on the type, not runtime statements.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StructComptime {
    pub name: String,
    /// Parameter declarations when this defines a parameterized associated type
    /// (`comptime IteratorType[params] = ...`); empty for a monomorphic member.
    pub params: Vec<TypeParam>,
    /// Optional declared result/value type's annotation expression. Associated
    /// aliases use `AnyType` or a trait bound; value members commonly use a
    /// scalar type.
    pub ty: Option<Expr>,
    /// Optional availability constraint, including the diagnostic tuple form.
    pub where_clauses: Vec<Expr>,
    pub value: Expr,
}

/// The names imported by a `from ... import ...` statement.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ImportNames {
    /// `import *`
    Wildcard,
    /// `import name [as alias], ...`
    Names(Vec<ImportName>),
}

/// One `name [as alias]` in a `from ... import` target list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ImportName {
    pub name: String,
    pub alias: Option<String>,
}

/// One context manager in a `with` statement.
///
/// An expression whose value is a context manager, and an optional `as NAME`
/// binding for its `__enter__` result (`with open(p) as f`, or bindingless
/// `with lock()`).
///
/// A single `with` may carry several, comma-separated (`with a() as x, b() as
/// y:`). The `as` target is a plain `NAME` — the parenthesized and
/// tuple-target forms aren't in the Mojo docs, so (strict-subset) they aren't
/// parsed.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WithItem {
    pub context: Expr,
    pub var: Option<String>,
}

/// One `except` clause of a `try`: its header, its handler body, and the span
/// of its `except` keyword, where upstream locates the clause's diagnostics.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExceptClause {
    pub head: ExceptHead,
    pub body: Vec<Stmt>,
    pub span: Span,
}

impl PartialEq for ExceptClause {
    fn eq(&self, other: &Self) -> bool {
        self.head == other.head && self.body == other.body
    }
}

impl ExceptClause {
    /// The name the clause binds the caught error to, if any: a typed
    /// clause's `as` name, a catch-all's, or a legacy `except NAME:`'s when
    /// the check reads `NAME` as a binding.
    pub fn binding(&self) -> Option<&str> {
        match &self.head {
            ExceptHead::CatchAll(name) | ExceptHead::Typed { binding: name, .. } => name.as_deref(),
            ExceptHead::Name(name) => Some(name),
        }
    }

    /// The clause's spelled type expression (`except T as e:`), if any.
    pub const fn type_expr(&self) -> Option<&Expr> {
        match &self.head {
            ExceptHead::Typed { ty, .. } => Some(ty),
            _ => None,
        }
    }
}

/// The header of an [`ExceptClause`], as upstream's `parseTryStmt` reads it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ExceptHead {
    /// `except:` or `except as NAME:`: every error no earlier clause takes.
    CatchAll(Option<String>),
    /// `except NAME:`: a type filter binding nothing when `NAME` names
    /// exactly one struct declaration, else the legacy catch-all binding
    /// `NAME`; the check decides.
    Name(String),
    /// `except T as NAME:`: the errors that convert implicitly to `T`.
    /// `binding` is `None` only for a clause the check built.
    Typed { ty: Expr, binding: Option<String> },
}

/// A statement node: its [`StmtKind`] plus the source [`Span`] it was parsed from.
/// Like [`Expr`], equality ignores the span (it is metadata), so AST-literal
/// assertions stay span-agnostic.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
    /// Source module identity assigned by the linker. Parser-created statements
    /// use `None`; linked entry/import declarations carry their originating path.
    /// A package's encoding leaves it out: its importer stamps the path it
    /// reached the module by, as it stamps a module it parses.
    #[serde(with = "statement_module")]
    pub module: Option<String>,
    /// Concrete occurrence identity. It is deliberately ignored by structural
    /// AST equality, like source spans and module provenance. A decoded
    /// statement draws a fresh one, as a parsed one does.
    #[serde(with = "mojito_common::token::node_syntax")]
    pub syntax_id: mojito_common::token::SyntaxId,
}

impl Stmt {
    /// Construct a spanned statement.
    pub fn new(kind: StmtKind, span: Span) -> Self {
        Self {
            kind,
            span,
            module: None,
            syntax_id: mojito_common::token::SyntaxId::fresh(),
        }
    }

    pub fn source_span(&self) -> mojito_common::token::SourceSpan {
        mojito_common::token::SourceSpan::syntax(self.module.clone(), self.span, self.syntax_id)
    }
}

/// Span-agnostic structural equality: two statements are equal iff their kinds are.
impl PartialEq for Stmt {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

/// Wrap a bare [`StmtKind`] into a [`Stmt`] with a dummy span. Convenient for
/// building AST literals in tests (where the span is irrelevant).
impl From<StmtKind> for Stmt {
    fn from(kind: StmtKind) -> Self {
        Self::new(kind, mojito_common::token::DUMMY_SPAN)
    }
}

/// The source-level binding convention on a name a construct introduces: an
/// iteration target, a `case` pattern binding, or a destructuring leaf.
///
/// `for` statements, comprehension clauses, match patterns, and
/// destructuring targets share these spellings. The convention is
/// independent of whether the bound value is transferred with `^`: an
/// unadorned name is immutable, while `var` and contextual `ref` are explicit
/// conventions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BindingMode {
    /// `for item in iterable`, `case item:`.
    Immutable,
    /// `for var item in iterable`, `case var item:`, `var item` in a target.
    Var,
    /// `for ref item in iterable`, `case ref item:`, `ref item` in a target.
    Ref,
}

/// A `case` pattern: the recursive match grammar of `match`, `if case`, and
/// `while case`. Equality ignores the span and occurrence identity, as
/// [`Expr`]'s does.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MatchPattern {
    pub kind: MatchPatternKind,
    pub span: Span,
    /// Stamped as [`Stmt::module`] is.
    #[serde(with = "expression_source")]
    pub source: Option<String>,
    /// Concrete occurrence identity; ignored by structural equality.
    #[serde(with = "mojito_common::token::node_syntax")]
    pub syntax_id: mojito_common::token::SyntaxId,
}

impl MatchPattern {
    pub fn new(kind: MatchPatternKind, span: Span) -> Self {
        Self {
            kind,
            span,
            source: None,
            syntax_id: mojito_common::token::SyntaxId::fresh(),
        }
    }

    pub fn source_span(&self) -> mojito_common::token::SourceSpan {
        mojito_common::token::SourceSpan::syntax(self.source.clone(), self.span, self.syntax_id)
    }

    /// The names the pattern binds, in source order, with their conventions.
    /// Every alternative of an OR pattern is visited, so a name an OR binds
    /// appears once per alternative.
    pub fn bindings(&self) -> Vec<(&str, BindingMode)> {
        let mut out = Vec::new();
        self.collect_bindings(&mut out);
        out
    }

    /// The expressions the pattern embeds, in source order: literals, `==`
    /// operands, and call-shaped heads. They are the pattern's reads; its
    /// names are definitions, not expressions.
    pub fn expressions(&self) -> Vec<&Expr> {
        let mut out = Vec::new();
        self.collect_expressions(&mut out);
        out
    }

    pub fn expressions_mut(&mut self) -> Vec<&mut Expr> {
        let mut out = Vec::new();
        self.collect_expressions_mut(&mut out);
        out
    }

    fn collect_expressions<'a>(&'a self, out: &mut Vec<&'a Expr>) {
        match &self.kind {
            MatchPatternKind::Literal { value, .. }
            | MatchPatternKind::Equal { value, .. }
            | MatchPatternKind::Head(value) => out.push(value),
            MatchPatternKind::As { pattern, .. } => pattern.collect_expressions(out),
            MatchPatternKind::Tuple(items) | MatchPatternKind::Or(items) => {
                for item in items {
                    item.collect_expressions(out);
                }
            }
            MatchPatternKind::Sequence(items) => {
                for item in items {
                    item.pattern().collect_expressions(out);
                }
            }
            MatchPatternKind::Call { head, args, kwargs } => {
                out.push(head);
                for pattern in args {
                    pattern.collect_expressions(out);
                }
                for (_, pattern) in kwargs {
                    pattern.collect_expressions(out);
                }
            }
            MatchPatternKind::Fields(fields) => {
                for (_, pattern) in fields {
                    pattern.collect_expressions(out);
                }
            }
            MatchPatternKind::Wildcard | MatchPatternKind::Bind { .. } => {}
        }
    }

    fn collect_expressions_mut<'a>(&'a mut self, out: &mut Vec<&'a mut Expr>) {
        match &mut self.kind {
            MatchPatternKind::Literal { value, .. }
            | MatchPatternKind::Equal { value, .. }
            | MatchPatternKind::Head(value) => out.push(value),
            MatchPatternKind::As { pattern, .. } => pattern.collect_expressions_mut(out),
            MatchPatternKind::Tuple(items) | MatchPatternKind::Or(items) => {
                for item in items {
                    item.collect_expressions_mut(out);
                }
            }
            MatchPatternKind::Sequence(items) => {
                for item in items {
                    item.pattern_mut().collect_expressions_mut(out);
                }
            }
            MatchPatternKind::Call { head, args, kwargs } => {
                out.push(head);
                for pattern in args {
                    pattern.collect_expressions_mut(out);
                }
                for (_, pattern) in kwargs {
                    pattern.collect_expressions_mut(out);
                }
            }
            MatchPatternKind::Fields(fields) => {
                for (_, pattern) in fields {
                    pattern.collect_expressions_mut(out);
                }
            }
            MatchPatternKind::Wildcard | MatchPatternKind::Bind { .. } => {}
        }
    }

    fn collect_bindings<'a>(&'a self, out: &mut Vec<(&'a str, BindingMode)>) {
        match &self.kind {
            MatchPatternKind::Bind { name, mode } => out.push((name, *mode)),
            MatchPatternKind::As { pattern, name } => {
                pattern.collect_bindings(out);
                out.push((name, BindingMode::Immutable));
            }
            MatchPatternKind::Tuple(items) | MatchPatternKind::Or(items) => {
                for item in items {
                    item.collect_bindings(out);
                }
            }
            MatchPatternKind::Sequence(items) => {
                for item in items {
                    item.pattern().collect_bindings(out);
                }
            }
            MatchPatternKind::Call { args, kwargs, .. } => {
                for pattern in args {
                    pattern.collect_bindings(out);
                }
                for (_, pattern) in kwargs {
                    pattern.collect_bindings(out);
                }
            }
            MatchPatternKind::Fields(fields) => {
                for (_, pattern) in fields {
                    pattern.collect_bindings(out);
                }
            }
            MatchPatternKind::Wildcard
            | MatchPatternKind::Literal { .. }
            | MatchPatternKind::Equal { .. }
            | MatchPatternKind::Head(_) => {}
        }
    }
}

impl From<MatchPatternKind> for MatchPattern {
    fn from(kind: MatchPatternKind) -> Self {
        Self::new(kind, mojito_common::token::DUMMY_SPAN)
    }
}

impl PartialEq for MatchPattern {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

/// The forms of a [`MatchPattern`].
///
/// Call-shaped heads keep their syntax: the checker decides whether
/// `Head(...)` names a struct (keyword fields) or an enum case (one
/// positional payload), as upstream's `CallNode` does.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MatchPatternKind {
    /// `_` — matches anything, binds nothing.
    Wildcard,
    /// `name`, `var name`, or `ref name` — matches anything and binds it.
    Bind { name: String, mode: BindingMode },
    /// A literal (`0`, `2.5`, `"s"`, `True`, `None`), compared through
    /// `__eq__`, with its source spelling (`0x4`, `'a'`, `True`) as
    /// upstream's literal node keeps it for coverage; an implicitly
    /// concatenated string and `None` have none.
    Literal {
        value: Expr,
        spelling: Option<String>,
    },
    /// `== expr` — an explicit equality test against any expression, with
    /// the operand's spelling when it is one literal token.
    Equal {
        value: Expr,
        spelling: Option<String>,
    },
    /// `(p, q)`, `p, q`, `()`, `(p,)` — a tuple of subpatterns.
    Tuple(Vec<MatchPattern>),
    /// `[p, *rest, q]` — a sequence of subpatterns with at most one star.
    Sequence(Vec<SequencePattern>),
    /// `Head(p, name=q)` — a call-shaped pattern: a struct pattern over
    /// keyword fields (`Point(x=0, y=yv)`) or an enum payload case
    /// (`Optional.some(x)`, `.some(x)`, whose head is a member chain, the
    /// leading-dot form rooted at the contextual sentinel).
    Call {
        head: Expr,
        args: Vec<MatchPattern>,
        kwargs: Vec<(String, MatchPattern)>,
    },
    /// `.name` or `Owner.name` — a member chain without arguments: an enum
    /// case without a payload.
    Head(Expr),
    /// `{name=p, ...}` — a contextual struct pattern over the subject's
    /// nominal type.
    Fields(Vec<(String, MatchPattern)>),
    /// `p | q` — alternatives tried in order.
    Or(Vec<MatchPattern>),
    /// `p as name` — `p` must match; `name` binds the whole value.
    As {
        pattern: Box<MatchPattern>,
        name: String,
    },
}

/// One element of a sequence pattern.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SequencePattern {
    Element(Box<MatchPattern>),
    /// `*p`: the closed pattern `p` matched against the slice between the
    /// fixed prefix and suffix.
    Star(Box<MatchPattern>),
}

impl SequencePattern {
    pub fn pattern(&self) -> &MatchPattern {
        match self {
            Self::Element(pattern) | Self::Star(pattern) => pattern,
        }
    }

    pub fn pattern_mut(&mut self) -> &mut MatchPattern {
        match self {
            Self::Element(pattern) | Self::Star(pattern) => pattern,
        }
    }
}

/// One `case pattern [if guard]: body` arm of a `match`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MatchCase {
    pub pattern: MatchPattern,
    pub guard: Option<Expr>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

/// An `if`/`elif`/`while` condition: a boolean expression, or a `case`
/// pattern test of a value.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Condition {
    /// `if expr:`
    Expr(Expr),
    /// `if case pattern = value:`
    Case {
        pattern: Box<MatchPattern>,
        value: Expr,
    },
}

impl Condition {
    /// The expression the condition evaluates: the boolean, or the matched
    /// value.
    pub const fn value(&self) -> &Expr {
        match self {
            Self::Expr(value) | Self::Case { value, .. } => value,
        }
    }

    pub const fn value_mut(&mut self) -> &mut Expr {
        match self {
            Self::Expr(value) | Self::Case { value, .. } => value,
        }
    }

    /// The pattern of a `case` condition.
    pub fn pattern(&self) -> Option<&MatchPattern> {
        match self {
            Self::Expr(_) => None,
            Self::Case { pattern, .. } => Some(pattern),
        }
    }

    pub fn pattern_mut(&mut self) -> Option<&mut MatchPattern> {
        match self {
            Self::Expr(_) => None,
            Self::Case { pattern, .. } => Some(pattern),
        }
    }
}

/// A destructuring target: where the pieces of an assigned value go.
///
/// Unlike a [`MatchPattern`], a leaf is a place to write or a name to
/// declare, never a test. Equality ignores the span and occurrence identity.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DestructureTarget {
    pub kind: DestructureTargetKind,
    pub span: Span,
    /// Stamped as [`Stmt::module`] is.
    #[serde(with = "expression_source")]
    pub source: Option<String>,
    /// Concrete occurrence identity; ignored by structural equality.
    #[serde(with = "mojito_common::token::node_syntax")]
    pub syntax_id: mojito_common::token::SyntaxId,
}

impl DestructureTarget {
    pub fn new(kind: DestructureTargetKind, span: Span) -> Self {
        Self {
            kind,
            span,
            source: None,
            syntax_id: mojito_common::token::SyntaxId::fresh(),
        }
    }

    pub fn source_span(&self) -> mojito_common::token::SourceSpan {
        mojito_common::token::SourceSpan::syntax(self.source.clone(), self.span, self.syntax_id)
    }

    /// The names the target declares (`var`/`ref` leaves), in source order.
    pub fn declared_names(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.collect_declared(&mut out);
        out
    }

    fn collect_declared<'a>(&'a self, out: &mut Vec<&'a str>) {
        match &self.kind {
            DestructureTargetKind::Declare { name, .. } => out.push(name),
            DestructureTargetKind::Tuple(items) => {
                for item in items {
                    item.collect_declared(out);
                }
            }
            DestructureTargetKind::Sequence(items) => {
                for item in items {
                    match item {
                        SequenceTarget::Element(target) | SequenceTarget::Star(target) => {
                            target.collect_declared(out);
                        }
                    }
                }
            }
            DestructureTargetKind::Discard | DestructureTargetKind::Place(_) => {}
        }
    }

    /// Whether any leaf is a `var`/`ref` declaration.
    pub fn declares(&self) -> bool {
        !self.declared_names().is_empty()
    }

    /// The name and mode of a target that is one `Declare` leaf, as a
    /// simple loop target (`for x in`, `for ref x in`) is.
    pub fn loop_binding(&self) -> Option<(&str, BindingMode)> {
        match &self.kind {
            DestructureTargetKind::Declare { name, mode } => Some((name, *mode)),
            _ => None,
        }
    }

    /// The place expressions the target writes, in source order.
    pub fn places(&self) -> Vec<&Expr> {
        let mut out = Vec::new();
        self.collect_places(&mut out);
        out
    }

    pub fn places_mut(&mut self) -> Vec<&mut Expr> {
        let mut out = Vec::new();
        self.collect_places_mut(&mut out);
        out
    }

    fn collect_places<'a>(&'a self, out: &mut Vec<&'a Expr>) {
        match &self.kind {
            DestructureTargetKind::Place(place) => out.push(place),
            DestructureTargetKind::Tuple(items) => {
                for item in items {
                    item.collect_places(out);
                }
            }
            DestructureTargetKind::Sequence(items) => {
                for item in items {
                    match item {
                        SequenceTarget::Element(target) | SequenceTarget::Star(target) => {
                            target.collect_places(out);
                        }
                    }
                }
            }
            DestructureTargetKind::Discard | DestructureTargetKind::Declare { .. } => {}
        }
    }

    fn collect_places_mut<'a>(&'a mut self, out: &mut Vec<&'a mut Expr>) {
        match &mut self.kind {
            DestructureTargetKind::Place(place) => out.push(place),
            DestructureTargetKind::Tuple(items) => {
                for item in items {
                    item.collect_places_mut(out);
                }
            }
            DestructureTargetKind::Sequence(items) => {
                for item in items {
                    match item {
                        SequenceTarget::Element(target) | SequenceTarget::Star(target) => {
                            target.collect_places_mut(out);
                        }
                    }
                }
            }
            DestructureTargetKind::Discard | DestructureTargetKind::Declare { .. } => {}
        }
    }
}

impl From<DestructureTargetKind> for DestructureTarget {
    fn from(kind: DestructureTargetKind) -> Self {
        Self::new(kind, mojito_common::token::DUMMY_SPAN)
    }
}

impl PartialEq for DestructureTarget {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

/// The forms of a [`DestructureTarget`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum DestructureTargetKind {
    /// `_` — the piece is discarded (not read).
    Discard,
    /// `var name` or `ref name` — a new binding; a `var`/`ref` before a
    /// tuple or sequence target distributes to every leaf name in it. A
    /// bare name in a loop target is `Immutable`: an immutable binding to
    /// its piece (upstream's `Bind` pattern).
    Declare { name: String, mode: BindingMode },
    /// An existing name or a place expression (`a`, `p.x`, `xs[i]`), written.
    Place(Expr),
    /// `(t, u)`, `t, u`, `()` — the value's tuple elements, in order.
    Tuple(Vec<DestructureTarget>),
    /// `[t, *rest, u]` — the value's sequence elements, with at most one star.
    Sequence(Vec<SequenceTarget>),
}

/// One element of a sequence target.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SequenceTarget {
    Element(DestructureTarget),
    /// `*target`: the slice between the fixed prefix and suffix.
    Star(DestructureTarget),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum StmtKind {
    /// `var name[: Type] = value` — declares (and initializes) a new variable.
    /// The annotation is optional: `ty: None` is an **inferred** `var` (the type
    /// comes from `value`, materializing a literal to its default kind).
    VarDecl {
        name: String,
        /// The annotation expression, converted in the type context.
        ty: Option<Expr>,
        value: Expr,
    },
    /// `ref name = place` — a local reference binding. It aliases the source
    /// place without copying and participates in persistent loan analysis.
    RefDecl { name: String, value: Expr },
    /// `name = value` — re-assigns an already-declared variable (every `var` is
    /// mutable). Distinct from `VarDecl`; the value must keep the declared type.
    Assign { name: String, value: Expr },
    /// `target OP= value` — augmented assignment, where `target` is a `NAME` or a
    /// **place** (`Expr::Identifier`/`Member`/`Index`). Means `target = target OP
    /// value`, but the target (and any index within it) is evaluated once. `op` is
    /// one of `+ - * / // % **`.
    AugAssign {
        place: Expr,
        op: InfixOp,
        value: Expr,
    },
    /// `target = value` — **destructuring assignment** through a recursive
    /// [`DestructureTarget`]: `a, b = t`, `var a, b = t`,
    /// `(var a, (ref b, _)) = pair`, `var (x, y) = e`, `[first, *rest] =
    /// values`, nested places. The value is evaluated once and its pieces
    /// distributed to the target's leaves.
    Destructure {
        target: DestructureTarget,
        value: Expr,
    },
    /// `place = value` — assign through a **place expression** rooted at a
    /// mutable variable (or `mut self`): a field write `p.x = e`, a list-element
    /// write `xs[i] = e`, or any nesting (`p.items[i].x = e`). The place is a
    /// chain of `Expr::Member` / `Expr::Index` over an `Expr::Identifier` root.
    /// Mutation happens in place in the root variable's binding (value semantics
    /// preserved: only that binding changes).
    SetPlace { place: Expr, value: Expr },
    /// `[decorators] def name[type_params](params) [raises] -> ret: <body>`
    Def {
        name: String,
        /// Decorators preceding the function (`@always_inline`, …), validated by
        /// the checker.
        decorators: Vec<Decorator>,
        /// Type parameters (`[T: Trait]`); empty for a non-generic function.
        type_params: Vec<TypeParam>,
        params: Vec<FnParam>,
        /// Index of a `/` (positional-only) marker in `params`, if present (parsed).
        positional_only: Option<usize>,
        /// Index of a bare `*` (keyword-only) marker in `params`, if present (parsed).
        keyword_only: Option<usize>,
        /// Current Mojo closure captures. `None` is an ordinary nested function
        /// (which cannot capture); `Some` is the explicit `{ ... }` environment.
        /// The parser also accepts legacy `unified { ... }` as a Mojito-only
        /// compatibility spelling, but normalizes both forms here.
        captures: Option<CaptureList>,
        /// Whether the `raises` effect was declared.
        raises: bool,
        /// The typed error's annotation expression following `raises`, if
        /// present.
        raises_type: Option<Expr>,
        /// The result's annotation expression.
        ret: Option<Expr>,
        /// The result's `ref[...]` convention: `Some` makes the result a
        /// reference to `ret`'s referent under these origins.
        ret_reference: Option<OriginSpec>,
        where_clauses: Vec<Expr>,
        /// The `__accesses(...)` clause after the `where` clauses.
        accesses: Option<AccessesClause>,
        body: Vec<Stmt>,
    },
    /// `[decorators] struct Name[type_params](conforms): <fields, associated
    /// comptime facts, and methods>`
    Struct {
        name: String,
        /// Decorators preceding the struct (`@fieldwise_init`, …), validated by
        /// the checker; `@fieldwise_init` also sets `fieldwise_init`.
        decorators: Vec<Decorator>,
        /// Type parameters (`[T: Trait]`); empty for a non-generic struct.
        type_params: Vec<TypeParam>,
        /// Traits this struct declares conformance to (`struct S(A, B):`),
        /// each `&` member of an entry its own expression, as upstream
        /// evaluates each entry to a trait; empty if none. The linker turns a
        /// module-qualified entry into the name of the trait it resolves to,
        /// and the check rejects an entry that names no trait ([`trait_entry_names`]).
        /// Nominal — a `[T: A]` bound is satisfied only if `A` is here.
        conforms: Vec<Expr>,
        /// The nominal closure trait's annotation expression (`def(...) ->
        /// ...`), when declared.
        callable_conformance: Option<Expr>,
        /// Conditions attached to entries in `conforms`, represented as
        /// `(trait entry, comptime predicate)`. An absent entry is unconditional.
        conformance_conditions: Vec<(Expr, Expr)>,
        /// The span of each conformance entry written with `not`, from the
        /// `not` through the composition it opts out of. An opted-out trait
        /// is also in `conforms`, conditioned on `False`, as upstream
        /// desugars it; these spans keep it apart from a listed `Trait where
        /// False`, so the check can reject a trait both listed and opted
        /// out, or opted out twice, as the pin does.
        conformance_opt_outs: Vec<Span>,
        /// Trailing declaration constraint (`struct S[...] where ...:`).
        where_clauses: Vec<Expr>,
        fields: Vec<Param>,
        associated: Vec<StructComptime>,
        methods: Vec<Method>,
        /// Whether `@fieldwise_init` was present (so `Name(...)` constructs).
        fieldwise_init: bool,
        /// The cases of an `enum` or `union` declaration; `None` for a
        /// `struct`. Either is a struct whose members the compiler generates
        /// from these (`mojito_parser::enums`), as upstream's `StructDeclOp`
        /// carries `isEnum` and its case ops.
        enum_cases: Option<SumCases>,
    },
    /// `trait Name[(Super, …)]: <members>` — declares method (and `comptime`
    /// member) requirements that a conforming struct must implement. `refines` is
    /// the optional parenthesized list of **super-traits** (trait inheritance);
    /// `comptime_members` are `comptime NAME: Type` requirements. A method with
    /// a body is a default, which a conformer inherits through a forwarding
    /// wrapper. (Generic traits `trait T[U]:` are not valid current Mojo, so
    /// they are not parsed.)
    Trait {
        name: String,
        /// The refined traits, each `&` member of an entry its own
        /// expression, as for a struct's `conforms`.
        refines: Vec<Expr>,
        methods: Vec<TraitMethod>,
        comptime_members: Vec<TraitComptime>,
    },
    /// `comptime NAME = value` — a compile-time `Int` constant (Mojo removed
    /// `alias`; `comptime` replaces it). `value` must be a comptime `Int`
    /// expression; the constant is usable as a value-parameter argument and as an
    /// ordinary `Int` at runtime.
    Comptime {
        name: String,
        /// Retained for generic compile-time aliases. Ordinary constants leave
        /// this empty.
        type_params: Vec<TypeParam>,
        /// Optional declared result/value type's annotation expression.
        ty: Option<Expr>,
        /// Optional availability constraint, including its diagnostic message.
        where_clauses: Vec<Expr>,
        value: Expr,
    },
    /// `comptime if cond: ... (elif cond: ...)* (else: ...)?` — a **compile-time
    /// conditional**. Compile-time elaboration selects one branch before semantic
    /// checking, so discarded branches do not need to type-check.
    ComptimeIf {
        branches: Vec<(Condition, Vec<Stmt>)>,
        orelse: Option<Vec<Stmt>>,
    },
    /// `comptime assert cond[, message]` — a **compile-time assertion**
    /// (upstream's `kgen.param.assert`). Allowed only in a function body; the
    /// elaborator judges it per reached instance, and for the rest of its
    /// block the asserted condition is known, as a `comptime if` arm's is.
    ComptimeAssert { cond: Expr, message: Option<Expr> },
    /// `assert cond[, message]` — a **run-time assertion**, which upstream
    /// emits as a call of the standard library's `debug_assert(cond[,
    /// message])`. Allowed only in a function body; the linker lowers it to
    /// that call, so no later phase sees it.
    Assert { cond: Expr, message: Option<Expr> },
    /// `comptime match subject: case ...` — a **compile-time match** over a
    /// parameter value or type. Same shape as `Match`; elaboration selects
    /// one case per instance after every case is checked.
    ComptimeMatch {
        subject: Expr,
        cases: Vec<MatchCase>,
        /// The statement spells a `comptime if case pattern = value` branch,
        /// which the parser builds as this match: its pattern's case, then
        /// the rest of the chain as a `case _`. Upstream checks the spelling
        /// as a `comptime match` that reports no coverage warning.
        #[serde(default)]
        if_case: bool,
    },
    /// `comptime for var in iter: <body>` — a **compile-time (unrolled) loop**
    /// (Mojo's modern spelling; the older `@parameter for` is deprecated). Same
    /// shape as `For`. Compile-time elaboration unrolls it under a fuel quota.
    ComptimeFor {
        var: String,
        iter: Expr,
        body: Vec<Stmt>,
    },
    /// `if cond: ... (elif cond: ...)* (else: ...)?`
    ///
    /// `branches` holds the `if` plus each `elif` as a `(condition, body)` pair,
    /// tried in order; `orelse` is the optional `else` body. A condition is a
    /// boolean expression or a `case pattern = value` test whose bindings
    /// the branch body sees.
    If {
        branches: Vec<(Condition, Vec<Stmt>)>,
        orelse: Option<Vec<Stmt>>,
    },
    /// `guard cond else: <orelse>` — upstream's `parseGuardStmt`. Its
    /// continuation is the statements after it in its block, which run when
    /// `cond` holds; `orelse` runs when it fails and ends in an
    /// [`StmtKind::Unreachable`] marker, since it must not fall through. A
    /// `case` condition's bindings belong to the enclosing scope. The parser
    /// nests a `comptime guard`'s continuation into the `comptime if` (or
    /// `comptime match`) upstream's `openComptimeGuards` builds, so one with
    /// `comptime` set survives only at module scope, where the parser
    /// rejects it.
    Guard {
        comptime: bool,
        cond: Condition,
        orelse: Vec<Stmt>,
    },
    /// Upstream's `hlcf.unreachable` with a `fallthroughError`: the end of a
    /// block that must not complete normally, such as a `guard`'s `else`.
    /// The checker reports `fallthrough_error` when the statements before it
    /// may reach it; otherwise it has no effect.
    Unreachable { fallthrough_error: String },
    /// `while cond: <body>`
    While {
        cond: Condition,
        body: Vec<Stmt>,
        orelse: Option<Vec<Stmt>>,
    },
    /// `match subject: case pattern [if guard]: <body> ...` — the subject is
    /// evaluated once and the cases tried in order; the first whose pattern
    /// matches and whose guard holds runs. A comma-separated subject forms a
    /// tuple. Cases may share the `match` indent or sit one level in.
    Match {
        subject: Expr,
        cases: Vec<MatchCase>,
    },
    /// `for target in iter: <body>` — `target` is a recursive
    /// [`DestructureTarget`] whose bare names bind immutably; after the check
    /// it is one `Declare` leaf, the user's name or the hidden binder whose
    /// destructuring the body starts with.
    For {
        target: DestructureTarget,
        iter: Expr,
        body: Vec<Stmt>,
        orelse: Option<Vec<Stmt>>,
    },
    /// `return` or `return expr`
    Return(Option<Expr>),
    /// `raise expr` — raise an error (an `Error` value, or a `String` shorthand).
    Raise(Expr),
    /// `import a.b.c [as alias]`. The linker resolves the source module/package
    /// and rewrites qualified member uses to module-unique linked symbols.
    Import {
        path: Vec<String>,
        alias: Option<String>,
    },
    /// `from [.]*module import <targets>`. `level` is the number of leading dots
    /// (0 = absolute; relative imports raise it); `path` is the dotted module
    /// name (possibly empty for `from . import x`). The linker resolves wildcard
    /// and selective imports, including member aliases and package re-exports.
    FromImport {
        level: usize,
        path: Vec<String>,
        names: ImportNames,
    },
    /// `with item (',' item)*: <body>` — a context-manager block, where each
    /// `item` is a `WithItem` (a context expression + optional `as NAME`). Parsed
    /// and grammar-documented; the checker rejects it until the
    /// `__enter__`/`__exit__` protocol is implemented.
    With {
        items: Vec<WithItem>,
        body: Vec<Stmt>,
    },
    /// `try: <body> (except [head]: ...)* [else: ...] [finally: ...]`. At least
    /// one `except` or the `finally` is present. The `except` clauses are
    /// `lit.try`'s handlers, tried in source order.
    Try {
        body: Vec<Stmt>,
        handlers: Vec<ExceptClause>,
        orelse: Option<Vec<Stmt>>,
        finalbody: Option<Vec<Stmt>>,
    },
    /// A block compile-time elaboration kept that declares a binding — one
    /// unrolled copy of a `comptime for` body, or the arm a `comptime if`
    /// selected: a lexical scope with no runtime effect of its own, so each
    /// iteration's locals are its own and an arm's end with it. Elaboration
    /// emits it with the compile-time statement's identity; the parser never
    /// produces one.
    Scope(Vec<Stmt>),
    /// `pass`
    Pass,
    /// `break` — exit the innermost loop.
    Break,
    /// `continue` — skip to the next iteration of the innermost loop.
    Continue,
    /// A bare expression used for its side effects, e.g. `f(1)`.
    Expr(Expr),
}

/// The explicit environment of a nested closure.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CaptureList {
    pub entries: Vec<Capture>,
    /// A bare convention (`imm`, `mut`, `ref`, `var`, or `var^`) applies to
    /// otherwise-unlisted free variables. At most one default is permitted.
    pub default: Option<CaptureKind>,
}

impl CaptureList {
    /// Whether the list is `{}`: no entry and no default convention, so the
    /// function it decorates captures nothing.
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.default.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Capture {
    pub name: String,
    pub kind: CaptureKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CaptureKind {
    /// Immutable reference (`imm`; the legacy `read` spelling rejects).
    Imm,
    /// Mutable reference.
    Mut,
    /// Reference whose mutability is inherited from the captured origin.
    Ref,
    /// Owned copy (`var name`).
    Copy,
    /// Owned transfer (`var name^`, bare `name^`, or default `var^`).
    Move,
}

/// An expression node: its [`ExprKind`] plus the source [`Span`] it was parsed
/// from. Equality ignores the span (see the module note), so `a == b` iff their
/// kinds are structurally equal.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
    /// Stamped as [`Stmt::module`] is, and likewise left out of an encoding:
    /// a decoded expression is stamped with the module [`decoding_from`]
    /// names, if any.
    #[serde(with = "expression_source")]
    pub source: Option<String>,
    /// Concrete occurrence identity; ignored by structural AST equality. A
    /// decoded expression draws a fresh one.
    #[serde(with = "mojito_common::token::node_syntax")]
    pub syntax_id: mojito_common::token::SyntaxId,
}

impl Expr {
    /// Construct a spanned expression.
    pub fn new(kind: ExprKind, span: Span) -> Self {
        Self {
            kind,
            span,
            source: None,
            syntax_id: mojito_common::token::SyntaxId::fresh(),
        }
    }

    /// Whether this expression is a type spelled in expression position: a
    /// function type or a generator type.
    pub const fn is_type_expression(&self) -> bool {
        matches!(
            self.kind,
            ExprKind::FunctionType(_) | ExprKind::GeneratorType { .. }
        )
    }

    /// Whether this is a slice literal ([`ExprKind::SliceLiteral`]).
    pub const fn is_slice_literal(&self) -> bool {
        matches!(self.kind, ExprKind::SliceLiteral { .. })
    }

    /// The name this expression is, when it is a bare identifier.
    pub fn identifier(&self) -> Option<&str> {
        match &self.kind {
            ExprKind::Identifier(name) => Some(name),
            _ => None,
        }
    }

    /// Whether this annotation is the enclosing type `Self`.
    pub fn is_self_annotation(&self) -> bool {
        matches!(&self.kind, ExprKind::Identifier(name) if name == "Self")
    }

    pub fn source_span(&self) -> mojito_common::token::SourceSpan {
        mojito_common::token::SourceSpan::syntax(self.source.clone(), self.span, self.syntax_id)
    }

    /// Whether this conformance condition opts its trait out: the literal
    /// `False`, or `(False, "reason")`, which is how `not NAME [else
    /// "reason"]` in a conformance list reads.
    pub fn is_never_condition(&self) -> bool {
        matches!(self.kind, ExprKind::Bool(false)) || self.never_condition_reason().is_some()
    }

    /// The reason of an opting-out conformance condition `(False, "reason")`.
    pub fn never_condition_reason(&self) -> Option<&str> {
        let ExprKind::TupleLit(items) = &self.kind else {
            return None;
        };
        match items.as_slice() {
            [never, reason] if matches!(never.kind, ExprKind::Bool(false)) => match &reason.kind {
                ExprKind::Str(reason) => Some(reason),
                _ => None,
            },
            _ => None,
        }
    }

    /// The condition and message of upstream's compile-time assertion op,
    /// ``__mlir_op.`kgen.param.assert`[cond=c.__mlir_bool__(), message=m]()``,
    /// the form a `comptime assert c, m` denotes: the `Bool` whose `i1`
    /// the `cond` attribute reads, and the `!kgen.string` message.
    pub fn kgen_param_assert(&self) -> Option<(&Self, &Self)> {
        let ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } = &self.kind
        else {
            return None;
        };
        let ExprKind::Member { object, field } = &callee.kind else {
            return None;
        };
        if !matches!(&object.kind, ExprKind::Identifier(name) if name == "__mlir_op")
            || field != "kgen.param.assert"
            || !args.is_empty()
            || !kwargs.is_empty()
        {
            return None;
        }
        let attribute = |wanted: &str| {
            param_args.iter().find_map(|argument| match argument {
                ParamArg::Named { name, value } if name == wanted => match value.as_ref() {
                    ParamArg::Value(value) => Some(value),
                    ParamArg::Named { .. } => None,
                },
                _ => None,
            })
        };
        let cond = match &attribute("cond")?.kind {
            ExprKind::MethodCall {
                object,
                method,
                args,
                kwargs,
            } if method == "__mlir_bool__" && args.is_empty() && kwargs.is_empty() => object,
            _ => return None,
        };
        (param_args.len() == 2).then_some((cond.as_ref(), attribute("message")?))
    }

    /// The name a bracket after an identifier applies and the compile-time
    /// operands it spells, upstream's `SubscriptNode` read before its base is
    /// classified: a parameter application (`S[Int]`), or a subscript with no
    /// slice operand (`twice[4]`, `pair[a=3, b=4]`, `total[]`). The view
    /// never says what the name denotes; each caller decides that.
    pub fn bracket_application(&self) -> Option<(&str, Cow<'_, [ParamArg]>)> {
        let (object, args) = self.bracket_operands()?;
        match &object.kind {
            ExprKind::Identifier(name) => Some((name, Cow::Owned(args))),
            _ => None,
        }
    }

    /// The base a subscript with no slice operand applies and the
    /// compile-time operands it spells, whatever the base
    /// (`S.gst[10]`, `twice[4]`): the bracket read as upstream's
    /// `SubscriptNode` before its base is classified.
    pub fn bracket_operands(&self) -> Option<(&Self, Vec<ParamArg>)> {
        match &self.kind {
            ExprKind::Index { object, index } if !index.is_slice_literal() => {
                Some((object, subscript_param_args(index)))
            }
            ExprKind::MultiIndex { object, args } => {
                Some((object, multi_subscript_param_args(args)?))
            }
            _ => None,
        }
    }

    /// The member of the enclosing struct this expression names (`o` for
    /// `Self.o`), a bracket operand's spelling of a struct parameter or
    /// member.
    pub fn self_member(&self) -> Option<&str> {
        match &self.kind {
            ExprKind::Member { object, field } if matches!(&object.kind, ExprKind::Identifier(base) if base == "Self") => {
                Some(field)
            }
            _ => None,
        }
    }

    /// Whether this expression is one of the two sentinels an annotation
    /// slot may hold in place of an annotation: the `...` ellipsis, or the
    /// contextual marker of a leading-dot member.
    pub fn is_sentinel(&self) -> bool {
        matches!(&self.kind, ExprKind::Identifier(name) if name == "..." || name == CONTEXTUAL_SENTINEL)
    }

    /// The pack a `*` spread of this operand names: the identifier of a
    /// bare pack (`Ts` in `*Ts`) or the enclosing struct's own member (`Ts`
    /// in `*Self.Ts`). `None` for any other operand, which spreads as a
    /// value.
    pub fn spread_pack_name(&self) -> Option<&str> {
        match &self.kind {
            ExprKind::Identifier(name) => Some(name),
            _ => self.self_member(),
        }
    }
}

/// Wrap a bare [`ExprKind`] into an [`Expr`] with a dummy span. Convenient for
/// synthesizing expressions and for building AST literals in tests (where the
/// span is irrelevant — [`Expr`]'s equality ignores it).
impl From<ExprKind> for Expr {
    fn from(kind: ExprKind) -> Self {
        Self::new(kind, mojito_common::token::DUMMY_SPAN)
    }
}

/// Span-agnostic structural equality: two expressions are equal iff their kinds
/// are equal, regardless of where in the source each was parsed.
impl PartialEq for Expr {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ExprKind {
    Int(mojito_common::literal::IntLiteral),
    Float(mojito_common::literal::FloatLiteral),
    Bool(bool),
    Str(String),
    None,
    /// Compiler-internal marker for `var name: Type` without an initializer.
    Uninitialized,
    /// Parser-internal marker for the empty subscript `p[]`: the index child
    /// of an `Index` node spelling a pointer dereference at offset 0. Distinct
    /// from `None` so a source `p[None]` cannot pose as a dereference.
    EmptySubscript,
    Identifier(String),
    /// `__is_run_in_comptime_interpreter`: a `Bool` that is `True` while the
    /// comptime interpreter runs the enclosing body and `False` in the
    /// compiled program — a run-time value, never folded before a backend
    /// reads it (upstream's `kgen.is_run_in_comptime_interpreter`).
    IsRunInComptimeInterpreter,
    /// Upstream's function-type expression `def(...) -> R`.
    FunctionType(Box<FunctionTypeExpr>),
    /// Upstream's generator type `__generator_type[params] Result`: the type
    /// of a parameterized compile-time declaration read unapplied, its
    /// parameter list and the expression its application yields, which
    /// is converted in the checker's type context, where an `&` chain
    /// composes traits.
    GeneratorType {
        params: Vec<TypeParam>,
        result: Box<Expr>,
    },
    /// A unary operator applied to an operand, e.g. `-x` or `not ok`.
    Prefix(PrefixOp, Box<Expr>),
    /// A binary operator applied to two operands, e.g. `a + b`.
    Infix(InfixOp, Box<Expr>, Box<Expr>),
    /// A call by name: `name[param_args](args)`. The callee is resolved in scope,
    /// so this covers `def`s, supported nested defs, built-ins, and struct
    /// construction. `param_args` are the explicit compile-time parameter
    /// arguments (`Pair[Int](...)`, `FixedBuffer[8](...)`); empty when omitted, in
    /// which case the checker infers the type parameters from `args`.
    /// `kwargs` are keyword arguments (`name=value`) and use the same structural
    /// matcher as positional/default/variadic arguments.
    Call {
        name: String,
        param_args: Vec<ParamArg>,
        args: Vec<Expr>,
        kwargs: Vec<KwArg>,
    },
    /// A call whose callee is an expression rather than a bare source name,
    /// including calls through fields and parameterized callable values.
    Invoke {
        callee: Box<Expr>,
        param_args: Vec<ParamArg>,
        args: Vec<Expr>,
        kwargs: Vec<KwArg>,
    },
    /// Field access on a struct value: `object.field`.
    Member {
        object: Box<Expr>,
        field: String,
    },
    /// A method call on a struct value: `object.method(args)`.
    MethodCall {
        object: Box<Expr>,
        method: String,
        args: Vec<Expr>,
        kwargs: Vec<KwArg>,
    },
    /// A subscript `object[index]` with one positional operand, upstream's
    /// `SubscriptNode`: the checker classifies it by its base as a parameter
    /// application (`S[Int]`), a callable's binding (`f[4]`), or a
    /// `__getitem__` call (`xs[0]`). A type operand is the expression that
    /// spells it.
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    /// Positional call-argument expansion (`*values`). Heterogeneous pack
    /// specialization expands this into ordinary arguments before checking.
    Spread(Box<Expr>),
    /// The transfer sigil `expr^`: an ownership move checked by
    /// `check-lifetimes`, including field-sensitive partial moves.
    Transfer(Box<Expr>),
    /// A non-empty list literal `[a, b, …]` — a `List` whose element type is
    /// inferred from the elements.
    ListLit(Vec<Expr>),
    /// A brace-delimited set/dictionary literal. Entries retain an optional
    /// value (`key: value`). All entries must consistently be set elements or
    /// dictionary pairs; `{}` is the empty dictionary display.
    BraceLit(Vec<(Expr, Option<Expr>)>),
    /// A brace display with a keyword entry (`{1, kw=2}`): upstream's
    /// initializer list, which only the construction `T(1, kw=2)` of the
    /// type its context expects can mean. A brace without one stays a
    /// [`ExprKind::BraceLit`] until its context decides it.
    InitializerList {
        args: Vec<Expr>,
        kwargs: Vec<KwArg>,
    },
    /// A Python-style collection comprehension. Clauses are retained in source
    /// order because each iterable/filter can observe effects from all clauses
    /// to its left. `key` is present only for a dictionary comprehension; `value`
    /// is the list/set element or dictionary value.
    Comprehension {
        kind: CollectionKind,
        key: Option<Box<Expr>>,
        value: Box<Expr>,
        clauses: Vec<ComprehensionClause>,
    },
    /// A lambda expression `lambda [params] [(args)] [effects] [{captures}]
    /// [-> T]: expr`. The parser synthesizes the contained statement, which is
    /// always a `StmtKind::Def` with an unspellable hidden name
    /// (`$lambda$<start-offset>`), body `[Return(Some(<the body expression>))]`,
    /// and `captures` exactly as written (`None` ⇔ the list was omitted, which
    /// for a lambda means free variables imm-capture by default). The
    /// expression's value is that definition's function value, materialized at
    /// the expression's evaluation point.
    Lambda {
        def: Box<Stmt>,
    },
    /// A tuple literal `(a, b, …)` — a fixed-size, heterogeneous `Tuple`. `()` is
    /// the empty tuple and `(a,)` a 1-tuple; a plain `(e)` is grouping, not a tuple.
    TupleLit(Vec<Expr>),
    /// A named expression (walrus) `target := value`: stores the value
    /// through the lvalue `target`, as `target = value` does, and yields it.
    Named {
        target: Box<Expr>,
        value: Box<Expr>,
    },
    /// A conditional expression (ternary) `then_branch if cond else else_branch`.
    /// Checked and lowered with ordinary conditional control flow.
    IfExpr {
        cond: Box<Expr>,
        then_branch: Box<Expr>,
        else_branch: Box<Expr>,
    },
    /// A chained comparison `a < b < c …` (Python semantics: `a < b and b < c`,
    /// each operand evaluated once). `rest` is the `(op, operand)` sequence after
    /// `first`. A single comparison stays an `Infix`; this node is only built for a
    /// chain of length ≥ 2. Lowering evaluates every operand at most once and
    /// short-circuits the comparisons.
    Compare {
        first: Box<Expr>,
        rest: Vec<(InfixOp, Expr)>,
    },
    /// A slice literal `lower:upper:step`, each operand optional (`1:2`,
    /// `:j`, `::2`): upstream's `SliceLiteralNode`, an operand of the
    /// subscript that spells it. The check binds it as an initializer of
    /// its parameter's type `T`, `T(lower, upper, stride,
    /// __slice_literal__=None)`, an omitted operand passing `None`.
    SliceLiteral {
        lower: Option<Box<Expr>>,
        upper: Option<Box<Expr>>,
        step: Option<Box<Expr>>,
    },
    /// Multiple subscript arguments, including mixed indices and slices:
    /// `matrix[row, 1:5:2]` → `matrix.__getitem__(row, <slice>)`.
    MultiIndex {
        object: Box<Expr>,
        args: Vec<SubscriptArg>,
    },
    /// A t-string `t"…{expr}…"` (or raw `rt"…"`, `raw = true`): alternating
    /// literal text and interpolated expressions. Each `{…}` is a fully parsed
    /// sub-expression. The checker currently rejects t-string semantics.
    TString {
        parts: Vec<TStringPart>,
        raw: bool,
    },
}

/// The result family selected by collection-display delimiters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CollectionKind {
    List,
    Set,
    Dict,
}

/// One left-to-right generator/filter clause in a collection comprehension.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ComprehensionClause {
    /// `for target in iter`, with `target` as in [`StmtKind::For`].
    /// `unpack` is the checker's desugar of a destructuring target, a
    /// `Destructure` of the hidden binder; the parser leaves it `None`.
    For {
        target: Box<DestructureTarget>,
        iter: Box<Expr>,
        unpack: Option<Box<Stmt>>,
    },
    If(Box<Expr>),
}

/// One piece of a t-string: literal text or an interpolated expression.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum TStringPart {
    Literal(String),
    Expr(Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PrefixOp {
    /// Arithmetic negation, `-`.
    Neg,
    /// Logical negation, `not`.
    Not,
    /// Bitwise inversion, `~`.
    Invert,
    /// Unary plus, `+`.
    Pos,
}

impl PrefixOp {
    /// The operator as source spells it.
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Neg => "-",
            Self::Not => "not",
            Self::Invert => "~",
            Self::Pos => "+",
        }
    }

    /// The dunder a prefix operator dispatches to on a user `struct` operand
    /// (`-x` → `x.__neg__()`, `not x` → `not x.__bool__()`). Shared by the
    /// checker (typing) and the VM (runtime dispatch) so they agree.
    pub const fn dunder(self) -> &'static str {
        match self {
            Self::Neg => "__neg__",
            Self::Not => "__bool__",
            Self::Invert => "__invert__",
            Self::Pos => "__pos__",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum InfixOp {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    MatMul,
    Shl,
    Shr,
    BitAnd,
    BitOr,
    BitXor,
    Pow,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
    /// Membership: `x in container` → `Bool`.
    In,
    /// Non-membership: `x not in container` → `Bool`.
    NotIn,
    /// Identity: `x is y` → `Bool`, dispatching to `__is__` on the left
    /// operand (current Mojo: `Optional.__is__(self, other: NoneType)`).
    Is,
    /// Negated identity: `x is not y` → `Bool`, dispatching to `__isnot__`.
    IsNot,
}

impl InfixOp {
    /// Every binary operator.
    pub const ALL: [Self; 25] = [
        Self::Add,
        Self::Sub,
        Self::Mul,
        Self::Div,
        Self::FloorDiv,
        Self::Mod,
        Self::MatMul,
        Self::Shl,
        Self::Shr,
        Self::BitAnd,
        Self::BitOr,
        Self::BitXor,
        Self::Pow,
        Self::Eq,
        Self::Ne,
        Self::Lt,
        Self::Gt,
        Self::Le,
        Self::Ge,
        Self::And,
        Self::Or,
        Self::In,
        Self::NotIn,
        Self::Is,
        Self::IsNot,
    ];

    /// The operator as source spells it.
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::FloorDiv => "//",
            Self::Mod => "%",
            Self::MatMul => "@",
            Self::Shl => "<<",
            Self::Shr => ">>",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::Pow => "**",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Le => "<=",
            Self::Ge => ">=",
            Self::And => "and",
            Self::Or => "or",
            Self::In => "in",
            Self::NotIn => "not in",
            Self::Is => "is",
            Self::IsNot => "is not",
        }
    }

    /// The operator whose [`Self::dunder`] is `method`, or whose
    /// [`Self::reflected_dunder`] is when the flag is set.
    pub fn of_dunder(method: &str) -> Option<(Self, bool)> {
        Self::ALL.into_iter().find_map(|op| {
            if op.dunder() == Some(method) {
                Some((op, false))
            } else if op.reflected_dunder() == Some(method) {
                Some((op, true))
            } else {
                None
            }
        })
    }

    /// The dunder method a binary operator dispatches to on a user `struct` left
    /// operand (`a + b` → `a.__add__(b)`), or `None` for operators that don't
    /// dispatch this way (`and`/`or` short-circuit; `in`/`not in` dispatch to
    /// `__contains__` on the *right* operand — see the checker/VM). Shared by the
    /// checker (typing) and the VM (runtime dispatch) so they agree.
    pub const fn dunder(self) -> Option<&'static str> {
        Some(match self {
            Self::Add => "__add__",
            Self::Sub => "__sub__",
            Self::Mul => "__mul__",
            Self::Div => "__truediv__",
            Self::FloorDiv => "__floordiv__",
            Self::Mod => "__mod__",
            Self::MatMul => "__matmul__",
            Self::Shl => "__lshift__",
            Self::Shr => "__rshift__",
            Self::BitAnd => "__and__",
            Self::BitOr => "__or__",
            Self::BitXor => "__xor__",
            Self::Pow => "__pow__",
            Self::Eq => "__eq__",
            Self::Ne => "__ne__",
            Self::Lt => "__lt__",
            Self::Gt => "__gt__",
            Self::Le => "__le__",
            Self::Ge => "__ge__",
            Self::Is => "__is__",
            Self::IsNot => "__isnot__",
            Self::And | Self::Or | Self::In | Self::NotIn => return None,
        })
    }

    /// The method this operator calls on a nominal left operand, its left
    /// operand the receiver ([`Self::dunder`]); `in` and `not in`, which
    /// dispatch on the right operand, call none.
    pub fn operator_method(self) -> Option<&'static str> {
        self.dunder()
            .filter(|_| !matches!(self, Self::In | Self::NotIn))
    }

    /// The reflected dunder the *right* operand answers when the left
    /// operand has no operator method for the pair (`1 + m` →
    /// `m.__radd__(1)`), or `None` for operators without a separately named
    /// reflected form (comparisons, whose right operand answers through
    /// [`Self::reflected_comparison_dunder`], identity, membership, and the
    /// short-circuit operators).
    pub const fn reflected_dunder(self) -> Option<&'static str> {
        Some(match self {
            Self::Add => "__radd__",
            Self::Sub => "__rsub__",
            Self::Mul => "__rmul__",
            Self::Div => "__rtruediv__",
            Self::FloorDiv => "__rfloordiv__",
            Self::Mod => "__rmod__",
            Self::MatMul => "__rmatmul__",
            Self::Shl => "__rlshift__",
            Self::Shr => "__rrshift__",
            Self::BitAnd => "__rand__",
            Self::BitOr => "__ror__",
            Self::BitXor => "__rxor__",
            Self::Pow => "__rpow__",
            Self::Eq
            | Self::Ne
            | Self::Lt
            | Self::Gt
            | Self::Le
            | Self::Ge
            | Self::Is
            | Self::IsNot
            | Self::And
            | Self::Or
            | Self::In
            | Self::NotIn => return None,
        })
    }

    /// The method the *right* operand of a comparison answers when the
    /// left operand cannot perform it, as upstream's
    /// `getReflectedComparisonSpecialFunction` names it: the mirrored
    /// ordering (`0 < v` → `v.__gt__(0)`), or the same equality (`0 == v`
    /// → `v.__eq__(0)`). `None` for any other operator, whose reflected
    /// form, if any, is [`Self::reflected_dunder`].
    pub const fn reflected_comparison_dunder(self) -> Option<&'static str> {
        match self.mirrored_comparison() {
            Some(op) => op.dunder(),
            None => None,
        }
    }

    /// The comparison `b op' a` that answers `a op b` with its operands
    /// swapped: `>` for `<`, `>=` for `<=`, and the same `==` or `!=`.
    /// `None` for any operator that is not a comparison.
    pub const fn mirrored_comparison(self) -> Option<Self> {
        Some(match self {
            Self::Lt => Self::Gt,
            Self::Le => Self::Ge,
            Self::Gt => Self::Lt,
            Self::Ge => Self::Le,
            Self::Eq | Self::Ne => self,
            _ => return None,
        })
    }

    /// The method a reflected operator calls on its right operand: the
    /// [`Self::reflected_dunder`] of an arithmetic or bitwise operator,
    /// else the [`Self::reflected_comparison_dunder`] of a comparison.
    /// Upstream's `emitBinOpCall` tries the two in that order, and no
    /// operator has both.
    pub const fn right_operand_dunder(self) -> Option<&'static str> {
        match self.reflected_dunder() {
            Some(dunder) => Some(dunder),
            None => self.reflected_comparison_dunder(),
        }
    }

    /// The in-place dunder an augmented assignment dispatches to on a user
    /// `struct` target (`a += b` → `a.__iadd__(b)`), or `None` for operators with
    /// no augmented form. The parser-accepted augmented operators (see
    /// `aug_assign_op`) have an in-place dunder;
    /// Mojo calls this dedicated method rather than the ordinary binary dunder.
    pub const fn inplace_dunder(self) -> Option<&'static str> {
        Some(match self {
            Self::Add => "__iadd__",
            Self::Sub => "__isub__",
            Self::Mul => "__imul__",
            Self::Div => "__itruediv__",
            Self::FloorDiv => "__ifloordiv__",
            Self::Mod => "__imod__",
            Self::Pow => "__ipow__",
            Self::BitAnd => "__iand__",
            Self::BitOr => "__ior__",
            Self::BitXor => "__ixor__",
            Self::Shl => "__ilshift__",
            Self::Shr => "__irshift__",
            _ => return None,
        })
    }
}

/// The operand counts operator special method `name` may declare, its
/// receiver included, or `None` when `name` is no operator method.
///
/// One for a prefix operator's dunder and the destructor, two or three for
/// `__pow__` and `__ipow__` (the third a modulus), and two for every other
/// binary, reflected, in-place, or membership dunder. Upstream's declaration
/// check holds such a method to this count and to being a non-static method.
pub fn operator_method_operands(name: &str) -> Option<std::ops::RangeInclusive<usize>> {
    let unary = [
        PrefixOp::Neg,
        PrefixOp::Not,
        PrefixOp::Invert,
        PrefixOp::Pos,
    ]
    .into_iter()
    .any(|op| op.dunder() == name)
        || name == "__del__";
    let binary = InfixOp::ALL
        .into_iter()
        .any(|op| [op.dunder(), op.reflected_dunder(), op.inplace_dunder()].contains(&Some(name)))
        || name == "__contains__";
    if unary {
        Some(1..=1)
    } else if matches!(name, "__pow__" | "__ipow__") {
        Some(2..=3)
    } else {
        binary.then_some(2..=2)
    }
}

/// Collect the lambda expression nodes in `expr`, outermost first.
///
/// The walk does **not** descend into a collected lambda's own body — inner
/// lambdas belong to the inner definition's scope and are found when that body
/// is processed. Type positions are not walked: a lambda is a runtime
/// expression.
pub fn lambdas_in_expr<'a>(expr: &'a Expr, out: &mut Vec<&'a Expr>) {
    match &expr.kind {
        ExprKind::Lambda { .. } => out.push(expr),
        ExprKind::Prefix(_, value) | ExprKind::Transfer(value) | ExprKind::Spread(value) => {
            lambdas_in_expr(value, out);
        }
        ExprKind::Infix(_, left, right)
        | ExprKind::Named {
            target: left,
            value: right,
        }
        | ExprKind::Index {
            object: left,
            index: right,
        } => {
            lambdas_in_expr(left, out);
            lambdas_in_expr(right, out);
        }
        ExprKind::Call {
            param_args,
            args,
            kwargs,
            ..
        } => {
            lambdas_in_param_args(param_args, out);
            for arg in args {
                lambdas_in_expr(arg, out);
            }
            for arg in kwargs {
                lambdas_in_expr(&arg.value, out);
            }
        }
        ExprKind::Invoke {
            callee,
            param_args,
            args,
            kwargs,
        } => {
            lambdas_in_expr(callee, out);
            lambdas_in_param_args(param_args, out);
            for arg in args {
                lambdas_in_expr(arg, out);
            }
            for arg in kwargs {
                lambdas_in_expr(&arg.value, out);
            }
        }
        ExprKind::Member { object, .. } => lambdas_in_expr(object, out),
        ExprKind::MethodCall {
            object,
            args,
            kwargs,
            ..
        } => {
            lambdas_in_expr(object, out);
            for arg in args {
                lambdas_in_expr(arg, out);
            }
            for arg in kwargs {
                lambdas_in_expr(&arg.value, out);
            }
        }
        ExprKind::InitializerList { args, kwargs } => {
            for arg in args {
                lambdas_in_expr(arg, out);
            }
            for arg in kwargs {
                lambdas_in_expr(&arg.value, out);
            }
        }
        ExprKind::ListLit(items) | ExprKind::TupleLit(items) => {
            for item in items {
                lambdas_in_expr(item, out);
            }
        }
        ExprKind::BraceLit(entries) => {
            for (key, value) in entries {
                lambdas_in_expr(key, out);
                if let Some(value) = value {
                    lambdas_in_expr(value, out);
                }
            }
        }
        ExprKind::Comprehension {
            key,
            value,
            clauses,
            ..
        } => {
            for clause in clauses {
                match clause {
                    ComprehensionClause::For { target, iter, .. } => {
                        for place in target.places() {
                            lambdas_in_expr(place, out);
                        }
                        lambdas_in_expr(iter, out);
                    }
                    ComprehensionClause::If(cond) => lambdas_in_expr(cond, out),
                }
            }
            if let Some(key) = key {
                lambdas_in_expr(key, out);
            }
            lambdas_in_expr(value, out);
        }
        ExprKind::IfExpr {
            cond,
            then_branch,
            else_branch,
        } => {
            lambdas_in_expr(cond, out);
            lambdas_in_expr(then_branch, out);
            lambdas_in_expr(else_branch, out);
        }
        ExprKind::Compare { first, rest } => {
            lambdas_in_expr(first, out);
            for (_, value) in rest {
                lambdas_in_expr(value, out);
            }
        }
        ExprKind::SliceLiteral { lower, upper, step } => {
            for value in [lower, upper, step].into_iter().flatten() {
                lambdas_in_expr(value, out);
            }
        }
        ExprKind::MultiIndex { object, args } => {
            lambdas_in_expr(object, out);
            for argument in args {
                lambdas_in_expr(argument.value(), out);
            }
        }
        ExprKind::TString { parts, .. } => {
            for part in parts {
                if let TStringPart::Expr(value) = part {
                    lambdas_in_expr(value, out);
                }
            }
        }
        ExprKind::FunctionType(_)
        | ExprKind::GeneratorType { .. }
        | ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Str(_)
        | ExprKind::None
        | ExprKind::Uninitialized
        | ExprKind::EmptySubscript
        | ExprKind::IsRunInComptimeInterpreter
        | ExprKind::Identifier(_) => {}
    }
}

/// Collect the lambda expression nodes in `stmt`'s **own** expressions,
/// outermost first.
///
/// Deliberately shallow: nested statement bodies are not walked, because every
/// caller already recurses over blocks and a lambda in an inner statement
/// belongs to that statement's visit.
pub fn lambdas_in_stmt<'a>(stmt: &'a Stmt, out: &mut Vec<&'a Expr>) {
    match &stmt.kind {
        StmtKind::VarDecl { value, .. }
        | StmtKind::RefDecl { value, .. }
        | StmtKind::Assign { value, .. }
        | StmtKind::Comptime { value, .. }
        | StmtKind::Return(Some(value))
        | StmtKind::Raise(value)
        | StmtKind::Expr(value) => lambdas_in_expr(value, out),
        StmtKind::AugAssign { place, value, .. } | StmtKind::SetPlace { place, value } => {
            lambdas_in_expr(place, out);
            lambdas_in_expr(value, out);
        }
        StmtKind::Destructure { target, value } => {
            for place in target.places() {
                lambdas_in_expr(place, out);
            }
            lambdas_in_expr(value, out);
        }
        StmtKind::If { branches, .. } | StmtKind::ComptimeIf { branches, .. } => {
            for (cond, _) in branches {
                lambdas_in_condition(cond, out);
            }
        }
        StmtKind::While { cond, .. } | StmtKind::Guard { cond, .. } => {
            lambdas_in_condition(cond, out);
        }
        StmtKind::ComptimeAssert { cond, message } | StmtKind::Assert { cond, message } => {
            lambdas_in_expr(cond, out);
            if let Some(message) = message {
                lambdas_in_expr(message, out);
            }
        }
        StmtKind::For { target, iter, .. } => {
            for place in target.places() {
                lambdas_in_expr(place, out);
            }
            lambdas_in_expr(iter, out);
        }
        StmtKind::ComptimeFor { iter, .. } => lambdas_in_expr(iter, out),
        StmtKind::Match { subject, cases } | StmtKind::ComptimeMatch { subject, cases, .. } => {
            lambdas_in_expr(subject, out);
            for case in cases {
                for value in case.pattern.expressions() {
                    lambdas_in_expr(value, out);
                }
                if let Some(guard) = &case.guard {
                    lambdas_in_expr(guard, out);
                }
            }
        }
        StmtKind::With { items, .. } => {
            for item in items {
                lambdas_in_expr(&item.context, out);
            }
        }
        StmtKind::Def { .. }
        | StmtKind::Struct { .. }
        | StmtKind::Trait { .. }
        | StmtKind::Try { .. }
        | StmtKind::Scope(_)
        | StmtKind::Return(None)
        | StmtKind::Import { .. }
        | StmtKind::FromImport { .. }
        | StmtKind::Pass
        | StmtKind::Unreachable { .. }
        | StmtKind::Break
        | StmtKind::Continue => {}
    }
}

fn lambdas_in_condition<'a>(condition: &'a Condition, out: &mut Vec<&'a Expr>) {
    if let Some(pattern) = condition.pattern() {
        for value in pattern.expressions() {
            lambdas_in_expr(value, out);
        }
    }
    lambdas_in_expr(condition.value(), out);
}

fn lambdas_in_param_args<'a>(args: &'a [ParamArg], out: &mut Vec<&'a Expr>) {
    for arg in args {
        match arg {
            ParamArg::Value(value) => lambdas_in_expr(value, out),
            ParamArg::Named { value, .. } => {
                lambdas_in_param_args(std::slice::from_ref(value.as_ref()), out);
            }
        }
    }
}

/// Ensure a unique identity for every statement and expression occurrence in a
/// final syntax tree.
///
/// This must run after cloning transformations (trait-default expansion and
/// compile-time specialization) and before semantic facts are recorded.
/// Already-unique parser IDs are retained so source-oriented public lookups
/// remain compatible with the input AST; a repeated ID is never trusted and
/// receives a deterministic final-tree identity here.
#[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
pub fn rekey_syntax(statements: &mut [Stmt]) {
    struct Rekey {
        next: u64,
        used: std::collections::HashSet<mojito_common::token::SyntaxId>,
        lambda_names: std::collections::HashSet<String>,
    }

    impl Rekey {
        fn id(
            &mut self,
            current: mojito_common::token::SyntaxId,
        ) -> mojito_common::token::SyntaxId {
            if self.used.insert(current) {
                return current;
            }
            loop {
                let id = mojito_common::token::SyntaxId(self.next);
                self.next += 1;
                if self.used.insert(id) {
                    return id;
                }
            }
        }

        fn block(&mut self, statements: &mut [Stmt]) {
            for statement in statements {
                statement.syntax_id = self.id(statement.syntax_id);
                self.statement(&mut statement.kind);
            }
        }

        fn condition(&mut self, condition: &mut Condition) {
            if let Some(pattern) = condition.pattern_mut() {
                self.pattern(pattern);
            }
            self.expr(condition.value_mut());
        }

        fn pattern(&mut self, pattern: &mut MatchPattern) {
            pattern.syntax_id = self.id(pattern.syntax_id);
            match &mut pattern.kind {
                MatchPatternKind::Literal { value, .. }
                | MatchPatternKind::Equal { value, .. }
                | MatchPatternKind::Head(value) => self.expr(value),
                MatchPatternKind::As { pattern, .. } => self.pattern(pattern),
                MatchPatternKind::Tuple(items) | MatchPatternKind::Or(items) => {
                    for item in items {
                        self.pattern(item);
                    }
                }
                MatchPatternKind::Sequence(items) => {
                    for item in items {
                        self.pattern(item.pattern_mut());
                    }
                }
                MatchPatternKind::Call { head, args, kwargs } => {
                    self.expr(head);
                    for pattern in args {
                        self.pattern(pattern);
                    }
                    for (_, pattern) in kwargs {
                        self.pattern(pattern);
                    }
                }
                MatchPatternKind::Fields(fields) => {
                    for (_, pattern) in fields {
                        self.pattern(pattern);
                    }
                }
                MatchPatternKind::Wildcard | MatchPatternKind::Bind { .. } => {}
            }
        }

        fn target(&mut self, target: &mut DestructureTarget) {
            target.syntax_id = self.id(target.syntax_id);
            match &mut target.kind {
                DestructureTargetKind::Place(place) => self.expr(place),
                DestructureTargetKind::Tuple(items) => {
                    for item in items {
                        self.target(item);
                    }
                }
                DestructureTargetKind::Sequence(items) => {
                    for item in items {
                        match item {
                            SequenceTarget::Element(target) | SequenceTarget::Star(target) => {
                                self.target(target);
                            }
                        }
                    }
                }
                DestructureTargetKind::Discard | DestructureTargetKind::Declare { .. } => {}
            }
        }

        fn expr(&mut self, expr: &mut Expr) {
            expr.syntax_id = self.id(expr.syntax_id);
            match &mut expr.kind {
                ExprKind::Prefix(_, value)
                | ExprKind::Transfer(value)
                | ExprKind::Spread(value) => self.expr(value),
                ExprKind::Infix(_, left, right)
                | ExprKind::Index {
                    object: left,
                    index: right,
                } => {
                    self.expr(left);
                    self.expr(right);
                }
                ExprKind::Call {
                    param_args,
                    args,
                    kwargs,
                    ..
                } => {
                    self.param_args(param_args);
                    for arg in args {
                        self.expr(arg);
                    }
                    for arg in kwargs {
                        self.expr(&mut arg.value);
                    }
                }
                ExprKind::Invoke {
                    callee,
                    param_args,
                    args,
                    kwargs,
                } => {
                    self.expr(callee);
                    self.param_args(param_args);
                    for arg in args {
                        self.expr(arg);
                    }
                    for arg in kwargs {
                        self.expr(&mut arg.value);
                    }
                }
                ExprKind::Member { object, .. } => self.expr(object),
                ExprKind::MethodCall {
                    object,
                    args,
                    kwargs,
                    ..
                } => {
                    self.expr(object);
                    for arg in args {
                        self.expr(arg);
                    }
                    for arg in kwargs {
                        self.expr(&mut arg.value);
                    }
                }
                ExprKind::InitializerList { args, kwargs } => {
                    for arg in args {
                        self.expr(arg);
                    }
                    for arg in kwargs {
                        self.expr(&mut arg.value);
                    }
                }
                ExprKind::ListLit(values) | ExprKind::TupleLit(values) => {
                    for value in values {
                        self.expr(value);
                    }
                }
                ExprKind::BraceLit(entries) => {
                    for (key, value) in entries {
                        self.expr(key);
                        if let Some(value) = value {
                            self.expr(value);
                        }
                    }
                }
                ExprKind::Comprehension {
                    key,
                    value,
                    clauses,
                    ..
                } => {
                    if let Some(key) = key {
                        self.expr(key);
                    }
                    self.expr(value);
                    for clause in clauses {
                        match clause {
                            ComprehensionClause::For {
                                target,
                                iter,
                                unpack,
                            } => {
                                self.target(target);
                                self.expr(iter);
                                if let Some(unpack) = unpack {
                                    self.block(std::slice::from_mut(unpack));
                                }
                            }
                            ComprehensionClause::If(condition) => self.expr(condition),
                        }
                    }
                }
                ExprKind::Named { target, value } => {
                    self.expr(target);
                    self.expr(value);
                }
                ExprKind::IfExpr {
                    cond,
                    then_branch,
                    else_branch,
                } => {
                    self.expr(cond);
                    self.expr(then_branch);
                    self.expr(else_branch);
                }
                ExprKind::Compare { first, rest } => {
                    self.expr(first);
                    for (_, value) in rest {
                        self.expr(value);
                    }
                }
                ExprKind::SliceLiteral { lower, upper, step } => {
                    for value in [lower, upper, step].into_iter().flatten() {
                        self.expr(value);
                    }
                }
                ExprKind::MultiIndex { object, args } => {
                    self.expr(object);
                    for argument in args {
                        self.expr(argument.value_mut());
                    }
                }
                ExprKind::TString { parts, .. } => {
                    for part in parts {
                        if let TStringPart::Expr(value) = part {
                            self.expr(value);
                        }
                    }
                }
                ExprKind::FunctionType(callable) => {
                    self.type_params(&mut callable.type_params);
                    for param in &mut callable.params {
                        self.expr(&mut param.ty);
                        if let Some(origins) = &mut param.origin {
                            for expression in origins {
                                self.expr(expression);
                            }
                        }
                    }
                    self.expr(&mut callable.ret);
                    self.origins(&mut callable.ret_reference);
                    if let Some(error) = &mut callable.raises_type {
                        self.expr(error);
                    }
                    for clause in &mut callable.where_clauses {
                        self.expr(clause);
                    }
                }
                ExprKind::GeneratorType { params, result } => {
                    self.type_params(params);
                    self.expr(result);
                }
                ExprKind::Lambda { def } => {
                    def.syntax_id = self.id(def.syntax_id);
                    // Cloning transformations (compile-time unrolling and
                    // specialization) duplicate a lambda's hidden definition
                    // name; the name is compiler-internal, so uniquify clones
                    // here alongside their syntax identities.
                    if let StmtKind::Def { name, .. } = &mut def.kind
                        && !self.lambda_names.insert(name.clone())
                    {
                        loop {
                            let unique = format!("{name}${}", self.next);
                            self.next += 1;
                            if self.lambda_names.insert(unique.clone()) {
                                *name = unique;
                                break;
                            }
                        }
                    }
                    self.statement(&mut def.kind);
                }
                ExprKind::Int(_)
                | ExprKind::Float(_)
                | ExprKind::Bool(_)
                | ExprKind::Str(_)
                | ExprKind::None
                | ExprKind::Uninitialized
                | ExprKind::EmptySubscript
                | ExprKind::IsRunInComptimeInterpreter
                | ExprKind::Identifier(_) => {}
            }
        }

        fn param_args(&mut self, args: &mut [ParamArg]) {
            for arg in args {
                match arg {
                    ParamArg::Value(value) => self.expr(value),
                    ParamArg::Named { value, .. } => {
                        self.param_args(std::slice::from_mut(value.as_mut()));
                    }
                }
            }
        }

        fn type_params(&mut self, params: &mut [TypeParam]) {
            for param in params {
                if let Some(ty) = &mut param.value_type {
                    self.expr(ty);
                }
                if let Some(ty) = &mut param.callable_bound {
                    self.expr(ty);
                }
                if let Some(value) = &mut param.default {
                    self.expr(value);
                }
            }
        }

        fn origins(&mut self, origins: &mut Option<OriginSpec>) {
            for origin in origins.iter_mut().flatten() {
                self.expr(origin);
            }
        }

        fn param(&mut self, param: &mut FnParam) {
            self.expr(&mut param.ty);
            if let Some(value) = &mut param.default {
                self.expr(value);
            }
        }

        fn decorators(&mut self, decorators: &mut [Decorator]) {
            for decorator in decorators {
                for arg in &mut decorator.args {
                    self.expr(arg);
                }
                for arg in &mut decorator.kwargs {
                    self.expr(&mut arg.value);
                }
            }
        }

        fn statement(&mut self, kind: &mut StmtKind) {
            match kind {
                StmtKind::VarDecl { ty, value, .. } => {
                    if let Some(ty) = ty {
                        self.expr(ty);
                    }
                    self.expr(value);
                }
                StmtKind::RefDecl { value, .. }
                | StmtKind::Assign { value, .. }
                | StmtKind::Raise(value)
                | StmtKind::Return(Some(value))
                | StmtKind::Expr(value) => self.expr(value),
                StmtKind::SetPlace { place, value } | StmtKind::AugAssign { place, value, .. } => {
                    self.expr(place);
                    self.expr(value);
                }
                StmtKind::Comptime {
                    type_params,
                    ty,
                    where_clauses,
                    value,
                    ..
                } => {
                    self.type_params(type_params);
                    if let Some(ty) = ty {
                        self.expr(ty);
                    }
                    for condition in where_clauses {
                        self.expr(condition);
                    }
                    self.expr(value);
                }
                StmtKind::Destructure { target, value } => {
                    self.target(target);
                    self.expr(value);
                }
                StmtKind::If { branches, orelse } | StmtKind::ComptimeIf { branches, orelse } => {
                    for (condition, block) in branches {
                        self.condition(condition);
                        self.block(block);
                    }
                    if let Some(block) = orelse {
                        self.block(block);
                    }
                }
                StmtKind::While { cond, body, orelse } => {
                    self.condition(cond);
                    self.block(body);
                    if let Some(body) = orelse {
                        self.block(body);
                    }
                }
                StmtKind::Guard { cond, orelse, .. } => {
                    self.condition(cond);
                    self.block(orelse);
                }
                StmtKind::ComptimeAssert { cond, message } | StmtKind::Assert { cond, message } => {
                    self.expr(cond);
                    if let Some(message) = message {
                        self.expr(message);
                    }
                }
                StmtKind::Match { subject, cases }
                | StmtKind::ComptimeMatch { subject, cases, .. } => {
                    self.expr(subject);
                    for case in cases {
                        self.pattern(&mut case.pattern);
                        if let Some(guard) = &mut case.guard {
                            self.expr(guard);
                        }
                        self.block(&mut case.body);
                    }
                }
                StmtKind::For {
                    target,
                    iter,
                    body,
                    orelse,
                } => {
                    self.target(target);
                    self.expr(iter);
                    self.block(body);
                    if let Some(body) = orelse {
                        self.block(body);
                    }
                }
                StmtKind::ComptimeFor { iter, body, .. } => {
                    self.expr(iter);
                    self.block(body);
                }
                StmtKind::Scope(body) => self.block(body),
                StmtKind::With { items, body } => {
                    for item in items {
                        self.expr(&mut item.context);
                    }
                    self.block(body);
                }
                StmtKind::Try {
                    body,
                    handlers,
                    orelse,
                    finalbody,
                } => {
                    self.block(body);
                    for clause in handlers {
                        if let ExceptHead::Typed { ty, .. } = &mut clause.head {
                            self.expr(ty);
                        }
                        self.block(&mut clause.body);
                    }
                    if let Some(block) = orelse {
                        self.block(block);
                    }
                    if let Some(block) = finalbody {
                        self.block(block);
                    }
                }
                StmtKind::Def {
                    type_params,
                    params,
                    raises_type,
                    ret,
                    ret_reference,
                    body,
                    decorators,
                    where_clauses,
                    accesses,
                    ..
                } => {
                    self.type_params(type_params);
                    for param in params {
                        self.param(param);
                    }
                    if let Some(error) = raises_type {
                        self.expr(error);
                    }
                    if let Some(ret) = ret {
                        self.expr(ret);
                    }
                    self.origins(ret_reference);
                    self.decorators(decorators);
                    for condition in where_clauses {
                        self.expr(condition);
                    }
                    for access in accesses.iter_mut().flat_map(AccessesClause::exprs_mut) {
                        self.expr(access);
                    }
                    self.block(body);
                }
                StmtKind::Struct {
                    type_params,
                    fields,
                    associated,
                    methods,
                    decorators,
                    conformance_conditions,
                    callable_conformance,
                    where_clauses,
                    enum_cases,
                    ..
                } => {
                    self.type_params(type_params);
                    if let Some(callable) = callable_conformance {
                        self.expr(callable);
                    }
                    for condition in where_clauses {
                        self.expr(condition);
                    }
                    for field in fields {
                        self.expr(&mut field.ty);
                    }
                    for ty in enum_cases
                        .iter_mut()
                        .flatten()
                        .flat_map(|case| &mut case.payload)
                    {
                        self.expr(ty);
                    }
                    for member in associated {
                        self.type_params(&mut member.params);
                        if let Some(ty) = &mut member.ty {
                            self.expr(ty);
                        }
                        for condition in &mut member.where_clauses {
                            self.expr(condition);
                        }
                        self.expr(&mut member.value);
                    }
                    for (_, condition) in conformance_conditions {
                        self.expr(condition);
                    }
                    self.decorators(decorators);
                    for method in methods {
                        self.type_params(&mut method.type_params);
                        self.origins(&mut method.self_origin);
                        for param in &mut method.params {
                            self.param(param);
                        }
                        for ty in [
                            &mut method.raises_type,
                            &mut method.ret,
                            &mut method.self_type,
                        ]
                        .into_iter()
                        .flatten()
                        {
                            self.expr(ty);
                        }
                        self.origins(&mut method.ret_reference);
                        self.decorators(&mut method.decorators);
                        for condition in &mut method.where_clauses {
                            self.expr(condition);
                        }
                        for access in method
                            .accesses
                            .iter_mut()
                            .flat_map(AccessesClause::exprs_mut)
                        {
                            self.expr(access);
                        }
                        self.block(&mut method.body);
                    }
                }
                StmtKind::Trait {
                    methods,
                    comptime_members,
                    ..
                } => {
                    for method in methods {
                        self.type_params(&mut method.type_params);
                        self.origins(&mut method.self_origin);
                        for param in &mut method.params {
                            self.param(param);
                        }
                        for ty in [
                            &mut method.raises_type,
                            &mut method.ret,
                            &mut method.self_type,
                        ]
                        .into_iter()
                        .flatten()
                        {
                            self.expr(ty);
                        }
                        self.origins(&mut method.ret_reference);
                        for condition in &mut method.where_clauses {
                            self.expr(condition);
                        }
                        for access in method
                            .accesses
                            .iter_mut()
                            .flat_map(AccessesClause::exprs_mut)
                        {
                            self.expr(access);
                        }
                        self.decorators(&mut method.decorators);
                        if let Some(body) = &mut method.default_body {
                            self.block(body);
                        }
                    }
                    for member in comptime_members {
                        self.type_params(&mut member.params);
                        self.expr(&mut member.ty);
                        for condition in &mut member.where_clauses {
                            self.expr(condition);
                        }
                    }
                }
                StmtKind::Return(None)
                | StmtKind::Import { .. }
                | StmtKind::FromImport { .. }
                | StmtKind::Pass
                | StmtKind::Unreachable { .. }
                | StmtKind::Break
                | StmtKind::Continue => {}
            }
        }
    }

    let mut rekey = Rekey {
        next: 1,
        used: std::collections::HashSet::new(),
        lambda_names: std::collections::HashSet::new(),
    };
    rekey.block(statements);
}

/// Decode with `decode`, stamping every expression it decodes with
/// `source`, the module the encoding was made from: a record whose
/// expressions sit inside other values, where no walk reaches them.
pub fn decoding_from<T>(source: &str, decode: impl FnOnce() -> T) -> T {
    let previous = DECODING_SOURCE.replace(Some(source.to_string()));
    let decoded = decode();
    DECODING_SOURCE.set(previous);
    decoded
}

/// Attach one linked source path to an entire AST subtree. Spans remain local
/// byte ranges; `source_span()` combines them with this provenance.
pub fn stamp_source(statements: &mut [Stmt], source: &str) {
    struct Stamp<'a>(&'a str);

    impl crate::visit::MutVisitor for Stamp<'_> {
        fn visit_stmt_mut(&mut self, statement: &mut Stmt) {
            statement.module = Some(self.0.to_string());
        }

        fn visit_expr_mut(&mut self, expr: &mut Expr) {
            expr.source = Some(self.0.to_string());
        }

        fn visit_pattern_mut(&mut self, pattern: &mut MatchPattern) {
            pattern.source = Some(self.0.to_string());
        }

        fn visit_target_mut(&mut self, target: &mut DestructureTarget) {
            target.source = Some(self.0.to_string());
        }
    }

    crate::visit::walk_block_mut(&mut Stamp(source), statements);
}

thread_local! {
    /// The module [`decoding_from`] is decoding.
    static DECODING_SOURCE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn decoded_source() -> Option<String> {
    DECODING_SOURCE.with_borrow(Clone::clone)
}

/// The spelled head of a type-parameter value type ([`TypeParam::spelled_head`]).
fn spelled_head(expr: &Expr) -> Cow<'_, str> {
    if let Some(field) = expr.self_member() {
        return Cow::Owned(format!("Self.{field}"));
    }
    match &expr.kind {
        ExprKind::Identifier(name) | ExprKind::Call { name, .. } => Cow::Borrowed(name),
        ExprKind::Member { object, .. }
        | ExprKind::Index { object, .. }
        | ExprKind::MultiIndex { object, .. } => spelled_head(object),
        ExprKind::GeneratorType { .. } => Cow::Borrowed("__generator_type"),
        ExprKind::None => Cow::Borrowed("None"),
        _ => Cow::Borrowed("<type expression>"),
    }
}

/// [`Stmt::module`] as its encoding carries it.
///
/// Inside an occurrence encoding
/// ([`mojito_common::token::encoding_occurrences`]) it is the module's file
/// index, and outside one nothing. Any other field naming a statement's
/// module encodes through it too.
pub mod statement_module {
    use serde::{Deserialize, Serialize};

    pub fn serialize<S: serde::Serializer>(
        module: &impl std::borrow::Borrow<Option<String>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        if mojito_common::token::occurrences_encode() {
            mojito_common::token::occurrence_file(module.borrow().as_deref())
                .map_err(serde::ser::Error::custom)?
                .serialize(serializer)
        } else {
            serializer.serialize_unit()
        }
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<String>, D::Error> {
        if mojito_common::token::occurrences_encode() {
            mojito_common::token::occurrence_source(u32::deserialize(deserializer)?)
                .map_err(serde::de::Error::custom)
        } else {
            <()>::deserialize(deserializer).map(|()| None)
        }
    }
}

/// [`Expr::source`] as its encoding carries it: as [`Stmt::module`]'s,
/// except that outside an occurrence encoding a decoded expression is
/// stamped with the module [`decoding_from`] names.
mod expression_source {
    use serde::Deserialize;

    pub fn serialize<S: serde::Serializer>(
        source: &impl std::borrow::Borrow<Option<String>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        super::statement_module::serialize(source, serializer)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<String>, D::Error> {
        if mojito_common::token::occurrences_encode() {
            super::statement_module::deserialize(deserializer)
        } else {
            <()>::deserialize(deserializer).map(|()| super::decoded_source())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Dtype, Expr, ExprKind, ParamArg, Stmt, StmtKind, rekey_syntax};

    #[test]
    fn spread_operand_reads_a_positional_spread() {
        let ident = |name: &str| Expr::from(ExprKind::Identifier(name.to_string()));
        let spread = |operand: Expr| ParamArg::Value(ExprKind::Spread(Box::new(operand)).into());
        let self_ts = Expr::from(ExprKind::Member {
            object: Box::new(ident("Self")),
            field: "Ts".to_string(),
        });
        let bare = spread(ident("Ts"));
        assert_eq!(bare.spread_operand(), Some(&ident("Ts")));
        assert_eq!(
            bare.spread_operand().and_then(Expr::spread_pack_name),
            Some("Ts")
        );
        let qualified = spread(self_ts.clone());
        assert_eq!(qualified.spread_operand(), Some(&self_ts));
        assert_eq!(
            qualified.spread_operand().and_then(Expr::spread_pack_name),
            Some("Ts")
        );
        assert_eq!(ParamArg::Value(ident("Ts")).spread_operand(), None);
        let named = ParamArg::Named {
            name: "Ts".to_string(),
            value: Box::new(spread(ident("Ts"))),
        };
        assert_eq!(named.spread_operand(), None);
    }

    #[test]
    fn a_rekeyed_copy_takes_a_fresh_identity() {
        let original = Stmt::new(StmtKind::Pass, (0, 4));
        let mut statements = vec![original.clone(), original.clone()];
        rekey_syntax(&mut statements);
        let (kept, copy) = (statements[0].syntax_id, statements[1].syntax_id);
        assert_eq!(kept, original.syntax_id);
        assert_ne!(copy, kept);
    }

    #[test]
    fn dtype_methods_follow_upstream_code_masks() {
        for dtype in Dtype::ALL {
            let expected = match dtype {
                Dtype::Bool => [false, false, false, false, false],
                Dtype::Int
                | Dtype::Int8
                | Dtype::Int16
                | Dtype::Int32
                | Dtype::Int64
                | Dtype::Int128
                | Dtype::Int256 => [true, false, true, false, true],
                Dtype::UInt
                | Dtype::UInt8
                | Dtype::UInt16
                | Dtype::UInt32
                | Dtype::UInt64
                | Dtype::UInt1
                | Dtype::UInt2
                | Dtype::UInt4
                | Dtype::UInt128
                | Dtype::UInt256 => [true, false, false, true, true],
                Dtype::Float4E2M1Fn
                | Dtype::Float6E2M3Fn
                | Dtype::Float6E3M2Fn
                | Dtype::Float8E8M0Fnu => [false, true, true, false, false],
                Dtype::Float16
                | Dtype::Float32
                | Dtype::Float64
                | Dtype::BFloat16
                | Dtype::Float8E3M4
                | Dtype::Float8E4M3Fn
                | Dtype::Float8E4M3Fnuz
                | Dtype::Float8E5M2
                | Dtype::Float8E5M2Fnuz => [false, true, true, false, true],
            };
            let actual = [
                dtype.is_integral(),
                dtype.is_floating_point(),
                dtype.is_signed(),
                dtype.is_unsigned(),
                dtype.is_numeric(),
            ];
            assert_eq!(actual, expected, "{}", dtype.name());
            assert_eq!(
                dtype.is_float8(),
                dtype.name().starts_with("float8_"),
                "{}",
                dtype.name()
            );
            assert_eq!(
                dtype.is_half_float(),
                matches!(dtype, Dtype::Float16 | Dtype::BFloat16),
                "{}",
                dtype.name()
            );
            assert_eq!(
                dtype.is_float(),
                dtype.is_floating_point(),
                "{}",
                dtype.name()
            );
        }
    }
}
