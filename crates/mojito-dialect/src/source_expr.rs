//! The syntax a closed type or value reads back as.
//!
//! The check and the preparation above it write an expression of one: a
//! construction of an expected type, or an alias's type in the place of its
//! name.
//!
//! [`display`](crate::display) is the text a diagnostic shows. This is an
//! expression the check types again, so it is `None` for a type or a value
//! that no source expression has.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::{Dtype, Expr, ExprKind, ParamArg, named_subscript};
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_common::token::Span;

use crate::kgen::param::ParamKey;
use crate::kgen::param::constants::{DTypeConstantAttr, DeferredAttr, TargetParamAttr};
use crate::kgen::param::domain::{dtype_value, known, vector};
use crate::kgen::param::lane::CtLane;
use crate::kgen::param::simd::SIMDAttr;
use crate::kgen::param::value::{LiteralValue, PayloadValue, ScalarValue, spelled_constant};
use crate::kgen::types::NoneType;
use crate::library_names::LITERAL_VALUE_MEMBER;
use crate::lit::types::StructType;
use crate::mojito::IndexType;
use crate::mojito::integer::IntegerAttr;
use crate::pop::memory::holds_reference;
use crate::type_facts::tuple_elements;
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// The expression spelling the closed type `ty`
/// (`Dict[String, Int, DefaultHashBuilder[Fnv1a]]`).
///
/// A name is an identifier, and an application a subscript of it, whose `_`
/// leaves an origin to inference. `None` for a pointer, a callable, a type
/// with an open argument, and the none type, whose `None` is a value outside
/// an annotation.
pub fn type_expr(ctx: &Context, ty: TypeHandle, span: Span) -> Option<Expr> {
    if let Some(vector) = vector(ctx, ty) {
        return Some(match known(ctx, &vector)? {
            (Dtype::Int, 1) => named(LangItem::Int.name(), span),
            (Dtype::UInt, 1) => named(LangItem::UInt.name(), span),
            (Dtype::Float64, 1) => named(LangItem::Float64.name(), span),
            (dtype, width) => {
                let width = Expr::new(ExprKind::Int(IntLiteral::from(width)), span);
                let arguments = [dtype_expr(dtype, span), width].map(ParamArg::Value);
                named_subscript(LangItem::Simd.name(), &arguments, span)?
            }
        });
    }
    if holds_reference(ctx, ty) {
        return None;
    }
    let applied = dyn_cast::<StructType>(ctx, ty)?;
    // An instance of `Tuple` with a symbol of its own is spelled as the
    // application the check maps back onto it.
    let (name, operands) = match tuple_elements(ctx, ty) {
        Some(elements) => (
            LangItem::Tuple.linked(),
            elements
                .into_iter()
                .map(|element| type_operand(ctx, element, span))
                .collect::<Option<Vec<_>>>()?,
        ),
        None => (
            applied.symbol.as_str(),
            applied
                .args
                .iter()
                .map(|argument| match argument {
                    PayloadTyArg::Ty(ty) => type_operand(ctx, *ty, span),
                    PayloadTyArg::Val(key) => value_expr(ctx, *key, span),
                    PayloadTyArg::Origin(_) => Some(named("_", span)),
                })
                .collect::<Option<Vec<_>>>()?,
        ),
    };
    if operands.is_empty() {
        return Some(named(name, span));
    }
    let operands: Vec<ParamArg> = operands.into_iter().map(ParamArg::Value).collect();
    named_subscript(name, &operands, span)
}

/// [`type_expr`] for a bracket operand, where the none type is spelled by its
/// MLIR type, `` __mlir_type.`!kgen.none` ``: a `None` operand is the `None`
/// value.
pub fn type_operand(ctx: &Context, ty: TypeHandle, span: Span) -> Option<Expr> {
    if isa::<NoneType>(ctx, ty) {
        return Some(member(named("__mlir_type", span), "!kgen.none"));
    }
    type_expr(ctx, ty, span)
}

/// The constructor name and bracket operands [`type_expr`] spells `ty` with,
/// the head of a `Name[args](...)` call.
pub fn type_call_head(
    ctx: &Context,
    ty: TypeHandle,
    span: Span,
) -> Option<(String, Vec<ParamArg>)> {
    let spelled = type_expr(ctx, ty, span)?;
    match &spelled.kind {
        ExprKind::Identifier(name) => Some((name.clone(), Vec::new())),
        _ => spelled
            .bracket_application()
            .map(|(name, args)| (name.to_string(), args.into_owned())),
    }
}

/// The expression whose value is the constant `key`. `None` for one that has no source
/// spelling: frozen memory, which a backend writes, a type, a trait, a
/// function, or a collection holding one.
pub fn value_expr(ctx: &Context, key: ParamKey, span: Span) -> Option<Expr> {
    let held = |key: ParamKey| value_expr(ctx, key, span);
    let each = |values: &[ParamKey]| {
        values
            .iter()
            .map(|value| held(*value))
            .collect::<Option<Vec<_>>>()
    };
    let expr = |kind: ExprKind| Expr::new(kind, span);
    let call = |name: &str, param_args: Vec<ParamArg>, args: Vec<Expr>| {
        expr(ExprKind::Call {
            name: name.to_string(),
            param_args,
            args,
            kwargs: Vec::new(),
        })
    };
    // The attribute's own spelling, `` __mlir_attr.`text` ``.
    let attribute = |text: &str| member(named("__mlir_attr", span), text);
    let float = |bits: u64| {
        FloatLiteral::from_f64(f64::from_bits(bits)).map(|value| expr(ExprKind::Float(value)))
    };
    // A literal's parameter read, `"text".value`, which folds to the value
    // again.
    let literal = |kind: ExprKind| member(expr(kind), LITERAL_VALUE_MEMBER);
    // Upstream's spelling of an `index` constant, `Int(n).__mlir_index__()`.
    if let Some(index) = key.dyn_cast::<IntegerAttr>(ctx) {
        let value = expr(ExprKind::Int(IntLiteral::from(index.value)));
        return Some(expr(ExprKind::MethodCall {
            object: Box::new(call(LangItem::Int.name(), Vec::new(), vec![value])),
            method: "__mlir_index__".to_string(),
            args: Vec::new(),
            kwargs: Vec::new(),
        }));
    }
    match key.as_scalar(ctx) {
        Some(ScalarValue::Int(value)) => return Some(expr(ExprKind::Int(value.into()))),
        Some(ScalarValue::UInt(value)) => return Some(expr(ExprKind::Int(value.into()))),
        Some(ScalarValue::Float(value)) => return float(value.to_bits()),
        // An `i1` has no source, and a mask is its construction.
        Some(ScalarValue::Bool(value))
            if key.isa::<SIMDAttr>(ctx) && vector(ctx, key.ty(ctx)).is_none() =>
        {
            return Some(expr(ExprKind::Bool(value)));
        }
        _ => {}
    }
    // The construction `SIMD[DType.d, w](l0, l1, ...)`.
    if let Some(held) = key.dyn_cast::<SIMDAttr>(ctx) {
        let lanes = held.lanes();
        let width = expr(ExprKind::Int(IntLiteral::from(lanes.len())));
        let lanes = lanes
            .into_iter()
            .map(|lane| match lane {
                CtLane::Int(value) => Some(expr(ExprKind::Int(IntLiteral::from(value)))),
                CtLane::Float(bits) => float(bits),
                CtLane::Bool(value) => Some(expr(ExprKind::Bool(value))),
            })
            .collect::<Option<Vec<_>>>()?;
        let slots = [dtype_expr(held.dtype()?, span), width].map(ParamArg::Value);
        return Some(call(LangItem::Simd.name(), slots.into(), lanes));
    }
    if let Some(text) = key.as_string(ctx) {
        return Some(expr(ExprKind::Str(text.to_string())));
    }
    match key.as_literal(ctx) {
        Some(LiteralValue::Int(value)) => return Some(expr(ExprKind::Int(value.clone()))),
        Some(LiteralValue::Float(value)) => return Some(expr(ExprKind::Float(value.clone()))),
        _ => {}
    }
    if key.is_none(ctx) {
        return Some(expr(ExprKind::None));
    }
    if let Some(text) = key.as_kgen_string(ctx) {
        return Some(literal(ExprKind::Str(text.to_string())));
    }
    if let Some(value) = key.as_pop_int(ctx) {
        return Some(literal(ExprKind::Int(value.clone())));
    }
    if let Some(value) = key.as_pop_float(ctx) {
        return Some(literal(ExprKind::Float(value.clone())));
    }
    if key.isa::<DTypeConstantAttr>(ctx) || key.isa::<DeferredAttr>(ctx) {
        return Some(attribute(&spelled_constant(ctx, key)));
    }
    if key.isa::<TargetParamAttr>(ctx) {
        let target = spelled_constant(ctx, key);
        return Some(attribute(&format!("{target} : !kgen.target")));
    }
    Some(match key.value(ctx)? {
        PayloadValue::Tuple(values) => expr(ExprKind::TupleLit(each(values)?)),
        PayloadValue::List(values) => expr(ExprKind::ListLit(each(values)?)),
        // An array of any element but `index` is frozen data.
        PayloadValue::PopArray { element, elements }
            if isa::<IndexType>(ctx, *element)
                && elements.iter().all(|value| value.isa::<IntegerAttr>(ctx)) =>
        {
            let count = elements.len();
            attribute(&format!(
                "{} : !pop.array<{count}, index>",
                spelled_constant(ctx, key)
            ))
        }
        PayloadValue::Struct { .. } if let Some(dtype) = dtype_value(ctx, key) => {
            dtype_expr(dtype, span)
        }
        // The fieldwise construction.
        PayloadValue::Struct { name, fields } => {
            let fields = fields
                .iter()
                .map(|field| held(field.value))
                .collect::<Option<Vec<_>>>()?;
            call(name, Vec::new(), fields)
        }
        PayloadValue::Pointer { .. }
        | PayloadValue::PopArray { .. }
        | PayloadValue::Variant { .. }
        | PayloadValue::StoreToMem(_)
        | PayloadValue::Type(_)
        | PayloadValue::Trait(_)
        | PayloadValue::Generator { .. }
        | PayloadValue::FuncSymbol { .. }
        | PayloadValue::RemovedArg => return None,
    })
}

/// The member that names `dtype`, `DType.int64`.
fn dtype_expr(dtype: Dtype, span: Span) -> Expr {
    member(named(LangItem::DType.linked(), span), dtype.name())
}

fn named(name: &str, span: Span) -> Expr {
    Expr::new(ExprKind::Identifier(name.to_string()), span)
}

fn member(object: Expr, field: &str) -> Expr {
    let span = object.span;
    let kind = ExprKind::Member {
        object: Box::new(object),
        field: field.to_string(),
    };
    Expr::new(kind, span)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kgen::param::domain::dtype_constant;
    use crate::kgen::param::value::PayloadValueField;
    use crate::lit::application::simd;
    use crate::samples::held;
    use crate::{named_types, registered_context};

    const SPAN: Span = (0, 0);

    fn applied(ctx: &Context, symbol: &str, arguments: Vec<PayloadTyArg>) -> TypeHandle {
        StructType::get(ctx, symbol.to_string(), arguments).into()
    }

    fn subscript(name: &str, arguments: Vec<Expr>) -> Expr {
        let arguments: Vec<_> = arguments.into_iter().map(ParamArg::Value).collect();
        named_subscript(name, &arguments, SPAN).expect("is a subscript")
    }

    fn int(value: i64) -> Expr {
        Expr::new(ExprKind::Int(IntLiteral::from(value)), SPAN)
    }

    fn float32() -> Expr {
        member(named("DType", SPAN), "float32")
    }

    /// A scalar with a name and a struct without arguments are identifiers,
    /// and any other vector or struct a subscript of its arguments.
    #[test]
    fn a_closed_type_is_an_identifier_or_a_subscript() {
        let ctx = &registered_context();
        for (ty, name) in [
            (named_types::int(ctx), "Int"),
            (named_types::uint(ctx), "UInt"),
            (named_types::float64(ctx), "Float64"),
            (named_types::bool(ctx), "Bool"),
        ] {
            assert_eq!(type_expr(ctx, ty, SPAN), Some(named(name, SPAN)));
            let head = Some((name.to_string(), Vec::new()));
            assert_eq!(type_call_head(ctx, ty, SPAN), head);
        }
        let vector = simd(ctx, Dtype::Float32, 4);
        let spelled = subscript("SIMD", vec![float32(), int(4)]);
        assert_eq!(type_expr(ctx, vector, SPAN), Some(spelled.clone()));

        let none = NoneType::get(ctx).into();
        let three = ParamKey::int(ctx, 3);
        let pair = applied(
            ctx,
            "Pair",
            vec![
                PayloadTyArg::Ty(vector),
                PayloadTyArg::Ty(none),
                PayloadTyArg::Val(three),
            ],
        );
        let none_type = member(named("__mlir_type", SPAN), "!kgen.none");
        assert_eq!(
            type_expr(ctx, pair, SPAN),
            Some(subscript("Pair", vec![spelled, none_type, int(3)]))
        );
        assert_eq!(type_expr(ctx, none, SPAN), None);
    }

    /// A value is the expression that has it, and one no expression has makes
    /// a collection of it unspellable too.
    #[test]
    fn a_value_is_the_expression_that_has_it() {
        let ctx = &registered_context();
        let spelled = |value| value_expr(ctx, value, SPAN);
        let text = Expr::new(ExprKind::Str("ab".to_string()), SPAN);
        for (value, expected) in [
            (ParamKey::int(ctx, -2), int(-2)),
            (dtype_constant(ctx, Dtype::Float32), float32()),
            (
                ParamKey::kgen_string(ctx, "ab"),
                member(text.clone(), "value"),
            ),
            (
                DTypeConstantAttr::get(ctx, Dtype::Float32),
                member(
                    named("__mlir_attr", SPAN),
                    "#kgen.dtype.constant<f32> : !kgen.dtype",
                ),
            ),
            (
                held(
                    ctx,
                    PayloadValue::PopArray {
                        element: IndexType::get(ctx).into(),
                        elements: [1, 2].map(|value| ParamKey::index(ctx, value)).to_vec(),
                    },
                ),
                member(
                    named("__mlir_attr", SPAN),
                    "#pop.array<1, 2> : !pop.array<2, index>",
                ),
            ),
            (
                held(
                    ctx,
                    PayloadValue::Struct {
                        name: "Point".to_string(),
                        fields: vec![PayloadValueField {
                            name: "x".to_string(),
                            value: ParamKey::string_literal(ctx, "ab"),
                        }],
                    },
                ),
                Expr::new(
                    ExprKind::Call {
                        name: "Point".to_string(),
                        param_args: Vec::new(),
                        args: vec![text],
                        kwargs: Vec::new(),
                    },
                    SPAN,
                ),
            ),
        ] {
            assert_eq!(spelled(value), Some(expected));
        }
        let ty = PayloadValue::Type(named_types::int(ctx));
        let ty = held(ctx, ty);
        assert_eq!(spelled(ty), None);
        assert_eq!(spelled(held(ctx, PayloadValue::Tuple(vec![ty]))), None);
    }
}
