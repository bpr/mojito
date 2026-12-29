//! The form gap a constant's attribute carries, the location a
//! `kgen.source_loc` reports, and the constant ops' effects. What each op accepts and refuses is a case under
//! `tests/dialect_verifier/`.

use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_common::token::SourceSpan;
use mojito_types::ct::CtValue;
use mojito_types::param_expr::{ParamContext, ParamExpr, ReflectQuery};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyArg, TyKind, nominal_type};

use super::{
    Constant, IsRunInComptimeInterpreterOp, ParamConstantOp, SourceLocOp, resolve_source_loc,
};
use crate::effects::{Effects, op_effects};
use crate::kgen::call::tests::first;
use crate::kgen::param::import_param;
use crate::kgen::param::value::PayloadValue;
use crate::location::SourcePoint;
use crate::lowering_detail::place_for_lowering;
use crate::mojito::constant::{
    ConstFormAttr, LiteralMaterializeOp, PayloadConstForm, StoreToMemOp,
};
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;
use crate::types::{PayloadDtype, PayloadTyArg, import_type};
use crate::value::Const;

/// The form gap rides on the constants whose value alone reads as another
/// form: a function instance with a receiver or no arguments, a parameter
/// of a constant node, and a name list, whose value is typed at its
/// `Array`, as upstream's attribute is the `Array` value, and whose gap
/// keeps the list's meta-type.
#[test]
fn the_form_gap_rides_only_where_the_value_reads_otherwise() {
    let ctx = registered();
    let params = ParamContext::shared();
    let constant = |value| params.constant(value).expect("a constant");
    let key = |expr: &ParamExpr| import_param(&ctx, expr).expect("imports").0;
    let instance = |arguments, receiver| Const::FunctionInstance {
        function: SymbolRef::new("g"),
        arguments,
        receiver,
    };
    let three = || vec![PayloadTyArg::Val(key(&constant(CtValue::Int(3))))];
    let int = import_type(&ctx, &Ty::int()).unwrap();
    let index = Ty::new(TyKind::Index);
    let string = Ty::new(TyKind::KgenString);
    let subject = params.type_shape(Ty::int());
    let names = constant(CtValue::Tuple(vec![
        CtValue::Str("x".into()),
        CtValue::Str("y".into()),
    ]));
    let query = params.reflect_query(&subject, ReflectQuery::FieldNames);
    let count = params.reflect_query(&subject, ReflectQuery::FieldCount);
    let nan = f64::from_bits(0x7ff8_0000_0000_0001);
    for (k, ty, gap) in [
        (Const::Int(7), Ty::int(), false),
        (Const::Float(nan), Ty::float64(), false),
        (
            Const::IntLiteral(IntLiteral::from(-12_i64)),
            Ty::int(),
            false,
        ),
        (
            Const::FloatLiteral(FloatLiteral::from(2.5)),
            Ty::float64(),
            false,
        ),
        (Const::Bool(true), Ty::bool(), false),
        (Const::Str("text".into()), Ty::int(), false),
        (Const::Function(SymbolRef::new("g")), Ty::int(), false),
        (instance(three(), None), Ty::int(), false),
        (instance(three(), Some(int)), Ty::int(), true),
        (instance(Vec::new(), None), Ty::int(), true),
        (Const::None, Ty::none_type(), false),
        (Const::Value(PayloadValue::Index(4)), index, false),
        (
            Const::Value(PayloadValue::KgenString("k".into())),
            string,
            false,
        ),
        (
            Const::Param(key(&constant(CtValue::Int(5)))),
            Ty::int(),
            true,
        ),
        (
            Const::Param(key(&names)),
            string_array(constant(CtValue::Int(2))),
            true,
        ),
        (Const::Param(key(&query)), string_array(count), true),
    ] {
        let ty = import_type(&ctx, &ty).unwrap();
        let imported = Constant::of(&ctx, &k, ty);
        assert_eq!(imported.form.is_some(), gap, "{k:?}");
    }
}

/// Each value a closed form spells keeps its `Value` form.
#[test]
fn a_value_a_closed_form_spells_keeps_its_form() {
    let ctx = registered();
    for value in [
        PayloadValue::Int(9),
        PayloadValue::Bool(false),
        PayloadValue::Dtype(PayloadDtype(Dtype::Int8)),
        PayloadValue::FuncSymbol {
            symbol: "g".to_string(),
            arguments: Vec::new(),
        },
        PayloadValue::None,
    ] {
        let k = Const::Value(value);
        let ty = import_type(&ctx, &Ty::int()).unwrap();
        let constant = Constant::of(&ctx, &k, ty);
        assert_eq!(
            constant.form,
            Some(ConstFormAttr(PayloadConstForm::Value)),
            "{k:?}"
        );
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
        let made = made
            .iter()
            .map(|constant| constant.closed(&ctx).unwrap().clone())
            .collect();
        assert_eq!(PayloadValue::Tuple(made), expected.payload());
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

fn registered() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    ctx
}

/// `Array[String, count]`.
fn string_array(count: ParamExpr) -> Ty {
    Ty::new(TyKind::Struct(
        SymbolRef::new(LangItem::Array.linked()),
        vec![
            TyArg::Ty(nominal_type(LangItem::String.linked(), Vec::new())),
            TyArg::Val(count),
        ],
    ))
}
