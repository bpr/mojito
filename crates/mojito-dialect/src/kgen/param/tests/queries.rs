//! A query answered over handles gives what the check's copies give.

use super::replacement::every_canonical;
use super::*;

use mojito_types::param_expr::{LIST_LENGTH_FUNCTION, ParamBindings, ParamEval};

use crate::kgen::parameter_evaluation_context::{
    CallEvaluation, Evaluation, QueryEvaluationContext,
};
use crate::kgen::parameter_evaluator::{ParameterEvaluator, folded};
use crate::kgen::parameter_replacer::Replaced;
use crate::kgen::types::StringType;

type Checked = std::result::Result<ParamExpr, ParamError>;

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

/// Every parameter the crate's tests build, and operators and types over each
/// query among them.
fn asked(params: &ParamContext) -> Vec<ParamExpr> {
    let mut exprs = every_canonical(params);
    let queries: Vec<_> = exprs
        .iter()
        .filter(|expr| {
            matches!(
                expr.kind(),
                ParamKind::Reflect { .. }
                    | ParamKind::Conforms { .. }
                    | ParamKind::Trivial { .. }
                    | ParamKind::PackQuery { .. }
                    | ParamKind::TypeMember { .. }
                    | ParamKind::Apply { .. }
            )
        })
        .cloned()
        .collect();
    let int = |value| params.constant(CtValue::Int(value)).expect("constant");
    let three = int(3);
    let quotient = |left: &ParamExpr| params.infix(InfixOp::FloorDiv, left, &three);
    for query in queries {
        exprs.extend(params.not(&query));
        exprs.extend(params.infix(InfixOp::Add, &query, &three));
        exprs.extend(quotient(&query));
        exprs.extend(params.op(
            ParamOp::Cond,
            &[query.clone(), three.clone(), three.clone()],
        ));
        // A type that holds the query, as a value's and as a call's own.
        let held: Ty = TyKind::Struct(SymbolRef::new("S"), vec![TyArg::expr(query.clone())]).into();
        let empty = CtValue::Struct {
            name: SymbolRef::new("S"),
            fields: Vec::new(),
        };
        exprs.extend(params.constant_typed(empty, MetaTy::value(held.clone())));
        exprs.push(params.apply("g", &[], MetaTy::value(held.clone())));
        exprs.push(params.type_shape(held));
        exprs.push(params.reflect_query(&query, ReflectQuery::FieldCount));
        exprs.push(params.apply("f", &[query], MetaTy::int()));
    }
    // Calls a replacement leaves unfolded, one of them with no value, and one
    // that only a type holds.
    let n = value_binder(params, 66, "n", Ty::int());
    for (left, right) in [(int(4), int(2)), (int(4), int(0)), (n.clone(), int(2))] {
        for op in [ParamOp::FloorDiv, ParamOp::Mod, ParamOp::Pow] {
            let call = params
                .rebuild(op, &[left.clone(), right.clone()])
                .expect("a call");
            exprs.extend(params.rebuild(ParamOp::Mul, &[int(0), call.clone()]));
            exprs.extend(params.rebuild(ParamOp::Add, &[three.clone(), call.clone()]));
            exprs.push(params.type_shape(
                TyKind::Struct(SymbolRef::new("S"), vec![TyArg::expr(call.clone())]).into(),
            ));
            exprs.push(call);
        }
    }
    let list = CtValue::Tuple(vec![CtValue::Int(1), CtValue::Int(2)]);
    let list = params.constant(list).expect("constant");
    let length = params.apply(LIST_LENGTH_FUNCTION, &[list], MetaTy::int());
    exprs.extend(params.infix(InfixOp::Add, &length, &n));
    exprs.push(length);
    exprs
}

/// Both forms of one query agree over every parameter, and one form changes at
/// least `changed` of them.
fn agree(
    changed: usize,
    check: impl Fn(&ParamContext, &ParamExpr) -> Checked,
    built: impl Fn(&Context, ParamKey) -> std::result::Result<ParamKey, ParamError>,
) {
    let params = ParamContext::shared();
    let ctx = context();
    let mut found = 0;
    for (expr, key) in keyed(&ctx, asked(&params)) {
        let checked = check(&params, &expr);
        found += usize::from(checked.as_ref().is_ok_and(|checked| *checked != expr));
        assert_one(&ctx, checked, built(&ctx, key), || format!("{expr:?}"));
    }
    assert!(found >= changed, "{found} changed");
}

#[test]
fn a_reflection_is_answered_as_the_checks_is() {
    let value = |query: &ReflectQuery| match query {
        ReflectQuery::IsStruct => Some(CtValue::Bool(true)),
        ReflectQuery::FieldCount => Some(CtValue::Int(2)),
        ReflectQuery::FieldTypes => Some(CtValue::Tuple(vec![
            CtValue::Type(Ty::int()),
            CtValue::Type(Ty::bool()),
        ])),
        _ => None,
    };
    let answer = |ctx: &Context, query: &PayloadReflect| {
        let value = value(&match query {
            PayloadReflect::IsStruct => ReflectQuery::IsStruct,
            PayloadReflect::FieldCount => ReflectQuery::FieldCount,
            PayloadReflect::FieldTypes => ReflectQuery::FieldTypes,
            _ => return None,
        })?;
        Some(import_value(ctx, &value).expect("imports"))
    };
    agree(
        8,
        |params, expr| params.answer_reflections(expr, &mut |_, query| Ok(value(query))),
        |ctx, key| {
            let context = QueryEvaluationContext {
                reflection: Some(&|_, query| Ok(answer(ctx, query))),
                ..QueryEvaluationContext::default()
            };
            answered(ctx, key, Some(&context))
        },
    );
}

/// A list of field types that name a parameter is the check's one open list,
/// and one of them its type node. Names are the list the query declares.
#[test]
fn a_reflection_over_a_parameter_is_built_as_the_checks_is() {
    let params = ParamContext::shared();
    let ctx = context();
    let (open, closed) = (type_binder("S", "T"), Ty::int());
    let handle = |ty: &Ty| import_type(&ctx, ty).expect("imports");
    let subject = type_value::type_expr(&ctx, handle(&struct_ty("S")));
    let ask = |query, value: PayloadValue| {
        let context = QueryEvaluationContext {
            reflection: Some(&|_, _| Ok(Some(value.clone()))),
            ..QueryEvaluationContext::default()
        };
        answered(
            &ctx,
            type_value::reflect(&ctx, subject, query),
            Some(&context),
        )
    };
    let field = |ty: &Ty| PayloadValue::Type(handle(ty));
    assert_one(
        &ctx,
        Ok(params.type_list(vec![closed.clone(), open.clone()])),
        ask(
            PayloadReflect::FieldTypes,
            PayloadValue::Tuple(vec![field(&closed), field(&open)]),
        ),
        || "the field types".to_string(),
    );
    assert_one(
        &ctx,
        Ok(params.type_shape(open.clone())),
        ask(PayloadReflect::FieldNamed("x".to_string()), field(&open)),
        || "one field's type".to_string(),
    );
    let names = PayloadValue::Tuple(vec![PayloadValue::Str("x".to_string())]);
    let names = ask(PayloadReflect::FieldNames, names).expect("the names");
    let strings: TypeHandle = StringType::get(&ctx).into();
    let strings: TypeHandle = ParamListType::get(&ctx, strings).into();
    assert!(names.get(&ctx).ty == strings);
}

#[test]
fn a_proposition_is_answered_as_the_checks_is() {
    for holds in [true, false] {
        agree(
            20,
            |params, expr| params.answer_propositions(expr, &mut |_| Some(holds)),
            |ctx, key| {
                let context = QueryEvaluationContext {
                    proposition: Some(&|_| Some(holds)),
                    ..QueryEvaluationContext::default()
                };
                answered(ctx, key, Some(&context))
            },
        );
        agree(
            5,
            |params, expr| params.answer_conformances(expr, &mut |_, _| Some(holds)),
            |ctx, key| {
                let conforms =
                    |key: ParamKey| matches!(key.get(ctx).node, PayloadNode::Conforms { .. });
                let context = QueryEvaluationContext {
                    proposition: Some(&|key| conforms(key).then_some(holds)),
                    ..QueryEvaluationContext::default()
                };
                answered(ctx, key, Some(&context))
            },
        );
    }
}

/// A member's value is one of the type the read declares, and its own
/// expression is given as it is.
#[test]
fn a_type_member_is_answered_as_the_checks_is() {
    let body = |params: &ParamContext| params.apply("P", &[], MetaTy::int());
    for literal in [CtValue::IntLiteral(7.into()), CtValue::Str("a".to_string())] {
        agree(
            5,
            |params, expr| {
                params.answer_type_members(expr, &mut |_, _, _| {
                    params.constant(literal.clone()).map(Some)
                })
            },
            |ctx, key| {
                let value = import_value(ctx, &literal).expect("imports");
                let answer = |_: ParamKey, _: &str, _: &[ParamKey]| -> Replaced<ParamKey> {
                    value::constant_of(ctx, value.clone()).map(Some)
                };
                let context = QueryEvaluationContext {
                    type_member: Some(&answer),
                    ..QueryEvaluationContext::default()
                };
                answered(ctx, key, Some(&context))
            },
        );
    }
    agree(
        5,
        |params, expr| params.expand_type_members(expr, &mut |_, _, _| Ok(Some(body(params)))),
        |ctx, key| {
            let body = import_key(ctx, &body(&ParamContext::shared())).expect("imports");
            let answer = |_: ParamKey, _: &str, _: &[ParamKey]| Ok(Some(body));
            let context = QueryEvaluationContext {
                type_member_body: Some(&answer),
                ..QueryEvaluationContext::default()
            };
            answered(ctx, key, Some(&context))
        },
    );
    // A `String` member keeps that type, where its value is a literal.
    let params = ParamContext::shared();
    let string: Ty = TyKind::Struct(SymbolRef::new(LangItem::String.linked()), Vec::new()).into();
    let read = params.type_member(
        &params.type_shape(Ty::int()),
        "NAME",
        &[],
        MetaTy::value(string),
    );
    let value = params
        .answer_type_members(&read, &mut |_, _, _| {
            params.constant(CtValue::Str("a".to_string())).map(Some)
        })
        .expect("answers");
    assert_eq!(value.meta(), read.meta());
}

#[test]
fn an_application_is_answered_as_the_checks_is() {
    agree(
        10,
        |params, expr| params.answer_applications(expr, &mut |_, _| Ok(Some(CtValue::Int(5)))),
        |ctx, key| {
            let context = QueryEvaluationContext {
                application: Some(&|_, _| Ok(Some(PayloadValue::Int(5)))),
                ..QueryEvaluationContext::default()
            };
            answered(ctx, key, Some(&context))
        },
    );
}

/// The folds of a value that is needed: of each operator, of the length of a
/// constant list, and of both once the parameters are bound.
#[test]
fn a_call_is_evaluated_as_the_checks_is() {
    agree(8, ParamContext::fold, folded);
    agree(8, ParamContext::answer_builtin_applications, |ctx, key| {
        answered(ctx, key, Some(&CallEvaluation))
    });
    let params = ParamContext::shared();
    let ctx = context();
    let unbound = ParamBindings::new();
    for (expr, key) in keyed(&ctx, asked(&params)) {
        let built = ParameterEvaluator::new().evaluated_param(&ctx, key);
        match params.evaluate(&expr, &unbound) {
            // The check gives a value without its type.
            Ok(ParamEval::Constant(value)) => {
                let value = import_value(&ctx, &value).expect("imports");
                let built = built.expect("a value").get(&ctx).node.as_constant();
                assert!(
                    built.is_some_and(|built| order::same_value(&ctx, built, &value)),
                    "{expr:?}"
                );
            }
            Ok(ParamEval::Residual(checked)) => {
                assert_one(&ctx, Ok(checked), built, || format!("{expr:?}"));
            }
            Err(error) => assert_eq!(built, Err(error), "{expr:?}"),
        }
    }
}
