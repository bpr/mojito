//! Which parameters of a declaration bind a value, read off their spelling.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::Dtype;
use mojito_dialect::named_types::ScalarKind;

/// Whether `parameter`, one of a declaration's `siblings`, binds a value (a
/// pack, values), as the check classifies it, and not a type.
///
/// A `thin` callable's binds a function, which no compile-time read inspects,
/// and is no value here.
pub(super) fn binds_value(parameter: &TypeParam, siblings: &[TypeParam]) -> bool {
    !binds_function(parameter)
        && (parameter.value_type.as_ref().is_some_and(|source| {
            names_value_type(source) || is_parameter_list(parameter, source, siblings)
        }) || parameter.lone_bound().is_some_and(|bound| {
            is_value_type_name(bound) || names_type_sibling(parameter, bound, siblings)
        }))
}

/// The `(dtype, width)` of a source `SIMD[DType.d, w]` argument list, or
/// `None` when either argument is not a literal dtype member / width.
pub(super) fn simd_source_dims(args: &[ParamArg]) -> Option<(Dtype, i64)> {
    let [dtype, width] = args else {
        return None;
    };
    let ParamArg::Value(Expr {
        kind: ExprKind::Member { object, field },
        ..
    }) = dtype
    else {
        return None;
    };
    if !matches!(&object.kind, ExprKind::Identifier(name) if name == LangItem::DType.linked()) {
        return None;
    }
    let dtype = Dtype::from_name(field)?;
    let ParamArg::Value(Expr {
        kind: ExprKind::Int(width),
        ..
    }) = width
    else {
        return None;
    };
    let width = width.wrapping_signed(64)?;
    (width >= 1 && (width & (width - 1)) == 0).then_some((dtype, width))
}

/// Whether `parameter` is bound by Mojo's explicit `thin` form, which declares
/// a compile-time function. An unqualified `F: def(...)` constrains a type.
fn binds_function(parameter: &TypeParam) -> bool {
    matches!(
        parameter.callable_bound.as_ref().map(|bound| &bound.kind),
        Some(ExprKind::FunctionType(callable)) if callable.thin
    )
}

/// Whether the annotation `source` names the type of a value: `None`, the type
/// of a trait, or an applied name ([`names_applied_type`]).
fn names_value_type(source: &Expr) -> bool {
    matches!(source.kind, ExprKind::None) || is_trait_type(source) || names_applied_type(source)
}

/// Whether `source` is the type of a trait or a `&` composition of traits
/// (`Tr: type_of(AnyType)`).
fn is_trait_type(source: &Expr) -> bool {
    let ExprKind::Call {
        name,
        param_args,
        args,
        kwargs,
    } = &source.kind
    else {
        return false;
    };
    name == "type_of"
        && param_args.is_empty()
        && kwargs.is_empty()
        && matches!(args.as_slice(), [operand]
            if mojito_ast::ast::trait_conjunction_names(operand).is_some())
}

/// Whether `source` names a scalar alias, or applies `List`, `Tuple`, or
/// `SIMD`, each found by its lang-item row. After linking, a bare name is
/// std's, since a program's own declaration is renamed.
fn names_applied_type(source: &Expr) -> bool {
    let Some((name, args)) = applied_name(source) else {
        return false;
    };
    let names_type = |argument: &ParamArg| matches!(argument, ParamArg::Value(value) if names_applied_type(value));
    match (LangItem::of_linked(name), args.as_ref()) {
        (_, []) => is_scalar_name(name),
        (Some(LangItem::List), [element]) => names_type(element),
        (Some(LangItem::Tuple), elements) => elements.iter().all(names_type),
        // A vector-typed value parameter (`[key: SIMD[DType.uint64, 4]]`).
        (Some(LangItem::Simd), args) => simd_source_dims(args).is_some(),
        _ => false,
    }
}

/// Whether the bare `name` is a type a scalar value has, or `NoneType`. The
/// `String` spelling is not: in a type position it is the library's struct.
fn is_scalar_name(name: &str) -> bool {
    name == "None"
        || name == LangItem::NoneType.linked()
        || is_host_scalar_name(name)
        || Dtype::from_scalar_alias(name).is_some()
}

/// Whether the bound `name` is the type of a value: `Int`, `UInt`, `Float64`,
/// `Bool`, `DType`, or the library's `String`, however the prelude rewrite
/// spelled it.
fn is_value_type_name(name: &str) -> bool {
    is_host_scalar_name(name) || mojito_symbol::symbol::is_stdlib_string_struct(name)
}

fn is_host_scalar_name(name: &str) -> bool {
    name == LangItem::DType.linked()
        || ScalarKind::named(name).is_some_and(|kind| !kind.is_literal())
}

/// Whether `source`, the annotation of `parameter`, is upstream's raw parameter
/// list, `_MLIR.KGENParamListType[T]`, over a trait-valued sibling
/// (`TypeList`'s `Trait`), a type binder, or a scalar type.
fn is_parameter_list(parameter: &TypeParam, source: &Expr, siblings: &[TypeParam]) -> bool {
    let Some((object, operands)) = source.bracket_operands() else {
        return false;
    };
    let ([ParamArg::Value(index)], ExprKind::Member { object, field }) =
        (operands.as_slice(), &object.kind)
    else {
        return false;
    };
    let ExprKind::Identifier(element) = &index.kind else {
        return false;
    };
    field == "KGENParamListType"
        && !object.is_self_annotation()
        && !object.is_sentinel()
        && (is_scalar_name(element)
            || names_type_sibling(parameter, element, siblings)
            || earlier_sibling(parameter, element, siblings).is_some_and(|sibling| {
                !binds_function(sibling) && sibling.value_type.as_ref().is_some_and(is_trait_type)
            }))
}

/// Whether `name` is a type binder declared before `parameter`
/// (`[T: AnyType, //, v: T]`).
fn names_type_sibling(parameter: &TypeParam, name: &str, siblings: &[TypeParam]) -> bool {
    earlier_sibling(parameter, name, siblings).is_some_and(|sibling| {
        !sibling.name.starts_with('*')
            && !binds_function(sibling)
            && !binds_value(sibling, siblings)
    })
}

/// The parameter `name` declared before `parameter`.
fn earlier_sibling<'p>(
    parameter: &TypeParam,
    name: &str,
    siblings: &'p [TypeParam],
) -> Option<&'p TypeParam> {
    siblings
        .iter()
        .take_while(|sibling| sibling.name != parameter.name)
        .find(|sibling| sibling.name == name)
}
