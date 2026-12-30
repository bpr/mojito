//! Queries answered by a context. What each context answers over each query,
//! and over the nodes that hold one, is recorded in `queries/*.txt`.

use std::fmt::Write as _;

use super::*;
use crate::kgen::param::type_value::ReflectionQuery;
use crate::kgen::parameter_evaluation_context::{
    CallEvaluation, Evaluation, QueryEvaluationContext,
};
use crate::kgen::parameter_evaluator::{ParameterEvaluator, folded};
use crate::kgen::parameter_replacer::Replaced;
use crate::kgen::types::StringType;
use crate::samples::{list_type, shown};

/// `key` with what it asks answered by `context`.
fn answered(
    ctx: &Context,
    key: ParamKey,
    context: Evaluation<'_>,
) -> std::result::Result<ParamKey, ParamError> {
    let mut evaluator = ParameterEvaluator::new();
    evaluator.set_evaluation_context(context);
    evaluator.rebound_param(ctx, key)
}

/// The samples, and operators and types over each query among them.
fn asked(ctx: &mut Context) -> Vec<ParamKey> {
    let mut keys: Vec<_> = (samples::params(ctx).iter())
        .map(|sample| sample.node)
        .collect();
    let ctx = &*ctx;
    let int_type = named_types::int(ctx);
    let any: TypeHandle = TypeType::get(ctx).into();
    let holding = |key| applied(ctx, "S", vec![PayloadTyArg::Val(key)]);
    let shape = |ty| type_value::type_shape(ctx, ty, any);
    let three = int(ctx, 3);
    let queries: Vec<_> = (keys.iter().copied())
        .filter(|key| {
            matches!(key.node(ctx), Some(PayloadNode::TypeMember { .. }))
                || type_value::reflection_of(ctx, *key).is_some()
                || key.isa::<TypeConformsToTraitAttr>(ctx)
                || key.isa::<TypeIsTrivialAttr>(ctx)
                || key.is_elaborated(ctx)
                || asks_of_list(ctx, *key)
        })
        .collect();
    for query in queries {
        keys.extend(boolean::not(ctx, query));
        keys.extend(operator::infix(ctx, InfixOp::Add, query, three));
        keys.extend(operator::get(ctx, ParamOp::FloorDiv, &[query, three]));
        keys.extend(operator::get(
            ctx,
            ParamOp::Cond,
            &[query, three, int(ctx, 4)],
        ));
        // A type that holds the query, as a value's and as a call's own.
        let of_query = holding(query);
        let empty = PayloadValue::Struct {
            name: "S".to_string(),
            fields: Vec::new(),
        };
        keys.push(value::constant(ctx, of_query, empty));
        keys.push(struct_value::apply(ctx, "g", Vec::new(), of_query));
        keys.push(shape(of_query));
        keys.push(type_value::reflect(
            ctx,
            query,
            &ReflectionQuery::FieldCount,
        ));
        keys.push(struct_value::apply(ctx, "f", vec![query], int_type));
    }
    // A division closed, one with no value, and one that only a type holds.
    let n = read(ctx, &binder("g", 66, "n"), int_type);
    for (left, right) in [(int(ctx, 4), 2), (int(ctx, 4), 0), (n, 2)] {
        for op in [ParamOp::FloorDiv, ParamOp::Mod] {
            let rebuild = |op, operands: &[_]| operator::rebuild(ctx, op, operands, int_type);
            let quotient = rebuild(op, &[left, int(ctx, right)]).expect("a quotient");
            keys.extend(rebuild(ParamOp::Mul, &[int(ctx, 0), quotient]));
            keys.extend(rebuild(ParamOp::Add, &[three, quotient]));
            keys.push(shape(holding(quotient)));
            keys.push(quotient);
        }
    }
    let list = PayloadValue::Tuple(vec![PayloadValue::Int(1), PayloadValue::Int(2)]);
    let list = held(ctx, list);
    let length = ParamListSizeAttr::get(ctx, list).expect("a length");
    keys.push(infix(ctx, InfixOp::Add, length, n));
    keys.push(length);
    keys
}

/// Each asked parameter `answer` changes, and what it is then.
fn answers(
    ctx: &Context,
    keys: &[ParamKey],
    answer: impl Fn(ParamKey) -> std::result::Result<ParamKey, ParamError>,
) -> String {
    let mut text = String::new();
    for key in keys {
        let answered = answer(*key);
        if answered != Ok(*key) {
            writeln!(text, "{} = {}", source(ctx, *key), shown(ctx, &answered)).expect("writes");
        }
    }
    text
}

#[test]
fn reflections_are_answered() {
    let ctx = &mut registered_context();
    let keys = asked(ctx);
    let ctx = &*ctx;
    let types = [named_types::int(ctx), named_types::bool(ctx)];
    let context = QueryEvaluationContext {
        reflection: Some(&|_, query| {
            Ok(match query {
                ReflectionQuery::IsStruct => Some(PayloadValue::Bool(true)),
                ReflectionQuery::FieldCount => Some(PayloadValue::Int(2)),
                ReflectionQuery::FieldTypes => {
                    Some(PayloadValue::Tuple(types.map(PayloadValue::Type).to_vec()))
                }
                _ => None,
            })
        }),
        ..QueryEvaluationContext::default()
    };
    let text = answers(ctx, &keys, |key| answered(ctx, key, Some(&context)));
    expect_file!["queries/reflections.txt"].assert_eq(&text);
}

/// A list of field types that name a parameter is one open list, and one of
/// them its type node. Names are the list the query declares.
#[test]
fn a_reflection_over_a_parameter_is_open() {
    let ctx = &registered_context();
    let (open, closed) = (
        type_read(ctx, &binder("S", 0, "T"), &[]),
        named_types::int(ctx),
    );
    let subject = type_value::type_expr(ctx, plain(ctx, "S"));
    let ask = |query, value: PayloadValue| {
        let context = QueryEvaluationContext {
            reflection: Some(&|_, _| Ok(Some(value.clone()))),
            ..QueryEvaluationContext::default()
        };
        answered(
            ctx,
            type_value::reflect(ctx, subject, &query),
            Some(&context),
        )
        .expect("answers")
    };
    let fields = PayloadValue::Tuple([closed, open].map(PayloadValue::Type).to_vec());
    assert_eq!(
        ask(ReflectionQuery::FieldTypes, fields),
        list::type_list(ctx, &[closed, open])
    );
    let named = ReflectionQuery::FieldNamed("x".to_string());
    assert_eq!(
        ask(named, PayloadValue::Type(open)),
        type_value::type_expr(ctx, open)
    );
    let names = PayloadValue::Tuple(vec![PayloadValue::Str("x".to_string())]);
    let names = ask(ReflectionQuery::FieldNames, names);
    assert!(names.ty(ctx) == list_type(ctx, StringType::get(ctx).into()));
}

/// Every proposition, and conformances alone.
#[test]
fn propositions_are_answered() {
    let ctx = &mut registered_context();
    let keys = asked(ctx);
    let ctx = &*ctx;
    let conforms = |key: ParamKey| key.isa::<TypeConformsToTraitAttr>(ctx);
    let mut text = String::new();
    for holds in [true, false] {
        for every in [true, false] {
            let context = QueryEvaluationContext {
                proposition: Some(&|key| (every || conforms(key)).then_some(holds)),
                ..QueryEvaluationContext::default()
            };
            let what = if every {
                "propositions"
            } else {
                "conformances"
            };
            writeln!(text, "# {what} are {holds}").expect("writes");
            text += &answers(ctx, &keys, |key| answered(ctx, key, Some(&context)));
        }
    }
    expect_file!["queries/propositions.txt"].assert_eq(&text);
}

/// A member's value is one of the type the read declares, and its own
/// expression is given as it is.
#[test]
fn type_members_are_answered() {
    let ctx = &mut registered_context();
    let keys = asked(ctx);
    let ctx = &*ctx;
    let mut text = String::new();
    let literal = PayloadValue::IntLiteral("7".to_string());
    for literal in [literal, PayloadValue::Str("a".to_string())] {
        let value = held(ctx, literal);
        let context = QueryEvaluationContext {
            type_member: Some(&|_, _, _| Ok(Some(value))),
            ..QueryEvaluationContext::default()
        };
        writeln!(text, "# {}", source(ctx, value)).expect("writes");
        text += &answers(ctx, &keys, |key| answered(ctx, key, Some(&context)));
    }
    let body = struct_value::apply(ctx, "P", Vec::new(), named_types::int(ctx));
    let answer = |_: ParamKey, _: &str, _: &[ParamKey]| -> Replaced<ParamKey> { Ok(Some(body)) };
    let context = QueryEvaluationContext {
        type_member_body: Some(&answer),
        ..QueryEvaluationContext::default()
    };
    writeln!(text, "# {}, unevaluated", source(ctx, body)).expect("writes");
    text += &answers(ctx, &keys, |key| answered(ctx, key, Some(&context)));
    expect_file!["queries/type_members.txt"].assert_eq(&text);

    // A `String` member keeps that type, where its value is a literal.
    let string = plain(ctx, LangItem::String.linked());
    let subject = type_value::type_expr(ctx, named_types::int(ctx));
    let member = type_value::type_member(ctx, subject, "NAME", Vec::new(), string);
    let value = held(ctx, PayloadValue::Str("a".to_string()));
    let context = QueryEvaluationContext {
        type_member: Some(&|_, _, _| Ok(Some(value))),
        ..QueryEvaluationContext::default()
    };
    let value = answered(ctx, member, Some(&context)).expect("answers");
    assert!(value.ty(ctx) == string);
}

#[test]
fn applications_are_answered() {
    let ctx = &mut registered_context();
    let keys = asked(ctx);
    let ctx = &*ctx;
    let context = QueryEvaluationContext {
        application: Some(&|_, _| Ok(Some(PayloadValue::Int(5)))),
        target: Some(&|_, _| Ok(Some(PayloadValue::Int(5)))),
        ..QueryEvaluationContext::default()
    };
    let text = answers(ctx, &keys, |key| answered(ctx, key, Some(&context)));
    expect_file!["queries/applications.txt"].assert_eq(&text);
}

/// The folds of a value that is needed: of each operator, and of the length of
/// a constant list with it.
#[test]
fn calls_are_evaluated() {
    let ctx = &mut registered_context();
    let keys = asked(ctx);
    let ctx = &*ctx;
    let mut text = "# folded\n".to_string();
    text += &answers(ctx, &keys, |key| folded(ctx, key));
    text += "# answered\n";
    text += &answers(ctx, &keys, |key| answered(ctx, key, Some(&CallEvaluation)));
    text += "# evaluated\n";
    text += &answers(ctx, &keys, |key| {
        ParameterEvaluator::new().evaluated_param(ctx, key)
    });
    expect_file!["queries/calls.txt"].assert_eq(&text);
}

/// Whether `key` asks something of a parameter list other than an element.
fn asks_of_list(ctx: &Context, key: ParamKey) -> bool {
    key.isa::<ParamListSizeAttr>(ctx)
        || key.isa::<ParamListSatisfiesAttr>(ctx)
        || key.isa::<ParamListContainsAttr>(ctx)
        || key.isa::<ParamListIndexOfAttr>(ctx)
}
