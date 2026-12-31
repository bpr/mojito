//! The form gap a constant's attribute carries, the location a
//! `kgen.source_loc` reports, and the constant ops' effects. What each op accepts and refuses is a case under
//! `tests/dialect_verifier/`.

use crate::kgen::param::aggregate::StructAttr;
use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_common::token::SourceSpan;
use mojito_symbol::symbol_ref::SymbolRef;
use pliron::r#type::TypeHandle;

use super::{
    Constant, IsRunInComptimeInterpreterOp, ParamConstantOp, SourceLocOp, resolve_source_loc,
};
use crate::effects::{Effects, op_effects};
use crate::kgen::call::tests::first;
use crate::kgen::param::ParamKey;
use crate::kgen::param::attrs::ParamListAttr;
use crate::kgen::param::constants::DTypeConstantAttr;
use crate::kgen::param::type_value::{ReflectionQuery, reflect, type_expr};
use crate::kgen::param::value::{PayloadValue, nested_key};
use crate::kgen::types::StringType;
use crate::location::SourcePoint;
use crate::lowering_detail::place_for_lowering;
use crate::mojito::IndexType;
use crate::mojito::constant::{
    ConstFormAttr, LiteralMaterializeOp, PayloadConstForm, StoreToMemOp,
};
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;
use crate::samples::{self, applied, plain};
use crate::types::PayloadTyArg;
use crate::value::Const;
use crate::{named_types, registered_context};

/// The form gap rides on the constants whose value alone reads as another
/// form: a function instance with a receiver or no arguments, a parameter
/// of a constant node, and a name list, whose value is typed at its
/// `Array`, as upstream's attribute is the `Array` value, and whose gap
/// keeps the list's meta-type.
#[test]
fn the_form_gap_rides_only_where_the_value_reads_otherwise() {
    let ctx = &registered_context();
    let instance = |arguments, receiver| Const::FunctionInstance {
        function: SymbolRef::new("g"),
        arguments,
        receiver,
    };
    let int = |value| ParamKey::int(ctx, value);
    let three = || vec![PayloadTyArg::Val(int(3))];
    let int_type = named_types::int(ctx);
    let float64 = named_types::float64(ctx);
    let index = IndexType::get(ctx).into();
    let string = StringType::get(ctx).into();
    let subject = type_expr(ctx, int_type);
    let names = ["x", "y"].map(|name| ParamKey::kgen_string(ctx, name));
    let names = ParamListAttr::constant(ctx, &names, string);
    let query = reflect(ctx, subject, &ReflectionQuery::FieldNames);
    let count = reflect(ctx, subject, &ReflectionQuery::FieldCount);
    let nan = f64::from_bits(0x7ff8_0000_0000_0001);
    for (k, ty, gap) in [
        (Const::Int(7), int_type, false),
        (Const::Float(nan), float64, false),
        (
            Const::IntLiteral(IntLiteral::from(-12_i64)),
            named_types::int_literal(ctx, &IntLiteral::from(-12_i64)),
            false,
        ),
        (
            Const::FloatLiteral(FloatLiteral::from(2.5)),
            named_types::float_literal(ctx, &FloatLiteral::from(2.5)),
            false,
        ),
        (Const::Bool(true), named_types::bool(ctx), false),
        (
            Const::Str("text".into()),
            named_types::string_literal(ctx, "text"),
            false,
        ),
        (Const::Function(SymbolRef::new("g")), int_type, false),
        (instance(three(), None), int_type, false),
        (instance(three(), Some(int_type)), int_type, true),
        (instance(Vec::new(), None), int_type, true),
        (Const::None, named_types::none_type(ctx), false),
        (Const::Value(ParamKey::index(ctx, 4)), index, false),
        (Const::Value(ParamKey::kgen_string(ctx, "k")), string, false),
        (Const::Param(int(5)), int_type, true),
        (Const::Param(names), string_array(ctx, int(2)), true),
        (Const::Param(query), string_array(ctx, count), true),
    ] {
        let constant = Constant::of(ctx, &k, ty);
        assert_eq!(constant.form.is_some(), gap, "{k:?}");
    }
}

/// Each value a closed form spells keeps its `Value` form, and a scalar, which
/// its class tells, has none.
#[test]
fn a_value_a_closed_form_spells_keeps_its_form() {
    let ctx = &registered_context();
    let function = samples::function(ctx, &[], named_types::int(ctx));
    let symbol = PayloadValue::FuncSymbol {
        symbol: "g".to_string(),
        arguments: Vec::new(),
    };
    for value in [
        DTypeConstantAttr::get(ctx, Dtype::Int8),
        ParamKey::constant(ctx, function, symbol),
        ParamKey::none(ctx),
    ] {
        let k = Const::Value(value);
        let constant = Constant::of(ctx, &k, named_types::int(ctx));
        assert_eq!(
            constant.form,
            Some(ConstFormAttr(PayloadConstForm::Value)),
            "{k:?}"
        );
    }
    for value in [ParamKey::int(ctx, 9), ParamKey::boolean(ctx, false)] {
        let constant = Constant::of(ctx, &Const::Value(value), named_types::int(ctx));
        assert_eq!(constant.form, None);
    }
}

/// A constant and a materialized literal compute their result alone, a
/// value stored to compile-time memory writes it, a source location reads
/// where it is, and the interpreter test declares nothing, as upstream's.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, module) = verifier_case("kgen/source_loc");
    let root = module.get_operation();
    let effects = |op: Option<_>| op_effects(&ctx, op.unwrap());
    assert_eq!(effects(first::<ParamConstantOp>(&ctx, root)), Effects::PURE);
    assert_eq!(
        effects(first::<LiteralMaterializeOp>(&ctx, root)),
        Effects::PURE
    );
    assert_eq!(effects(first::<StoreToMemOp>(&ctx, root)), Effects::WRITES);
    assert_eq!(effects(first::<SourceLocOp>(&ctx, root)), Effects::READS);
    assert_eq!(
        effects(first::<IsRunInComptimeInterpreterOp>(&ctx, root)),
        Effects::ANY
    );
}

/// A location reports the site its count names, the last one's when it
/// counts further, its own span with no chain, and the unknown location
/// where no text holds the site: the constants the native lowering makes of
/// it.
#[test]
fn a_location_reports_the_site_its_count_names() {
    let (mut ctx, module) = verifier_case("kgen/source_loc_sites");
    place_for_lowering(&mut ctx, module, &|_| None, &locate).unwrap();
    let locations: Vec<SourceLocOp> = nested_ops(&ctx, module.get_operation())
        .into_iter()
        .filter_map(|op| Operation::get_op::<SourceLocOp>(op, &ctx))
        .collect();
    let at = |line, column, file: &str| SourcePoint {
        line,
        column,
        file: file.to_string(),
    };
    let inner = || at(2, 3, "/src/std/debug.mojo");
    let outermost = || at(6, 7, "/src/probe.mojo");
    let own = || at(8, 1, "/src/probe.mojo");
    let expected = [
        inner(),
        inner(),
        at(4, 5, "/src/probe.mojo"),
        outermost(),
        outermost(),
        own(),
        own(),
        SourcePoint::unknown(),
    ];
    assert_eq!(locations.len(), expected.len());
    for (location, expected) in locations.into_iter().zip(expected) {
        assert_eq!(location.reported(&ctx), expected);
        let mut made = Vec::new();
        resolve_source_loc(&mut ctx, location, &mut |ctx, op| {
            made.extend(
                Operation::get_op::<ParamConstantOp>(op, ctx).map(|op| op.constant(ctx).unwrap()),
            );
        })
        .unwrap();
        let made = (made.iter())
            .map(|constant| nested_key(&ctx, constant.closed(&ctx).unwrap()).unwrap())
            .collect();
        assert_eq!(StructAttr::get(&ctx, made), expected.payload(&ctx));
    }
}

/// Where the test's one source text places `span`: ten bytes a line.
fn locate(span: &SourceSpan) -> Option<SourcePoint> {
    let file = span.source.as_deref()?;
    let start = i64::try_from(span.span.0).ok()?;
    Some(SourcePoint {
        line: start / 10 + 1,
        column: start % 10 + 1,
        file: format!("/src/{file}"),
    })
}

/// `Array[String, count]`.
fn string_array(ctx: &Context, count: ParamKey) -> TypeHandle {
    let string = plain(ctx, LangItem::String.linked());
    let arguments = vec![PayloadTyArg::Ty(string), PayloadTyArg::Val(count)];
    applied(ctx, LangItem::Array.linked(), arguments)
}
