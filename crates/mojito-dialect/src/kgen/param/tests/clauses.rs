//! The algebra of a `where` clause gives over nodes what the check's gives.

use super::*;

use std::convert::Infallible;

use mojito_common::token::SourceSpan;
use mojito_types::param_expr::fold::comparison_holds;
use mojito_types::types::{PackPredicateRef, TrivialLifecycle};

use crate::kgen::constraint::{Verdict, canonical, condition_and_message, conforms, map_operands};
use crate::kgen::pog::{ConstraintKey, ConstraintPayload, PayloadOperand, import_constraint};

fn named(name: &str, slot: usize) -> ConstraintOperand {
    ConstraintOperand::Param(ParamRef {
        id: ParamId::new("f", slot),
        name: name.into(),
    })
}

fn values(list: ConstraintOperand) -> ConstraintOperand {
    ConstraintOperand::Values(Box::new(list))
}

/// The operands a clause names: a binder, a value, a type, an expression, and
/// lists that are open, known, and empty.
fn operands(params: &ParamContext) -> Vec<ConstraintOperand> {
    let n = params.decl_ref(ParamId::new("f", 1), "n", MetaTy::int());
    let types =
        |types: Vec<Ty>| CtValue::Tuple(types.into_iter().map(CtValue::Type).collect::<Vec<_>>());
    let open = params.type_list(vec![Ty::int(), type_binder("f", "T")]);
    vec![
        named("n", 1),
        ConstraintOperand::Value(CtValue::Int(3)),
        ConstraintOperand::Type(Ty::int()),
        ConstraintOperand::Expr(n),
        ConstraintOperand::PackLength(Box::new(named("Ts", 2))),
        values(named("Ts", 2)),
        values(ConstraintOperand::Value(types(vec![Ty::int(), Ty::bool()]))),
        values(ConstraintOperand::Value(types(Vec::new()))),
        values(ConstraintOperand::Expr(open)),
    ]
}

/// Clauses of every form, over [`operands`].
fn clauses(params: &ParamContext) -> Vec<GenericConstraint> {
    use GenericConstraint::{
        And, Bool, Conforms, Eq, Ge, Gt, Le, Located, Lt, Ne, Not, Or, PackContains, PackPredicate,
        Trivial, WithMessage,
    };
    let operands = operands(params);
    let mut clauses = vec![Bool(true), Bool(false)];
    for operand in &operands {
        clauses.push(Conforms {
            operand: operand.clone(),
            trait_name: "Copyable".to_string(),
        });
        clauses.push(PackPredicate {
            operand: operand.clone(),
            predicate: PackPredicateRef::Trivial(TrivialLifecycle::Movable),
            all: true,
        });
        clauses.push(PackContains {
            operand: operand.clone(),
            element: ConstraintOperand::Type(Ty::int()),
        });
        clauses.push(Trivial(TrivialLifecycle::Copyable, operand.clone()));
        for other in &operands {
            for compare in [Eq, Ne, Lt, Le, Gt, Ge] {
                clauses.push(compare(operand.clone(), other.clone()));
            }
        }
    }
    let boxed = |at: usize| Box::new(clauses[at].clone());
    let joined = vec![
        And(boxed(2), Box::new(And(boxed(6), boxed(3)))),
        And(Box::new(And(boxed(3), boxed(2))), boxed(6)),
        Or(boxed(9), Box::new(Or(boxed(7), boxed(8)))),
        Or(boxed(7), Box::new(And(boxed(8), boxed(6)))),
        Not(Box::new(And(boxed(8), boxed(6)))),
        WithMessage(boxed(6), "why".to_string()),
        Located(
            Box::new(WithMessage(boxed(8), "why".to_string())),
            SourceSpan {
                source: Some("f.mojo".to_string()),
                span: (3, 9),
                syntax: None,
            },
        ),
    ];
    clauses.extend(joined);
    clauses
}

fn imported(ctx: &Context, clause: &GenericConstraint) -> ConstraintKey {
    import_constraint(ctx, clause).expect("imports")
}

#[test]
fn a_test_of_a_trait_splits_as_the_checks_does() {
    let params = ParamContext::shared();
    let ctx = context();
    for clause in clauses(&params) {
        let GenericConstraint::Conforms {
            operand,
            trait_name,
        } = &clause
        else {
            continue;
        };
        let ConstraintPayload::Conforms { operand: held, .. } = imported(&ctx, &clause).get(&ctx)
        else {
            unreachable!("a test of a trait")
        };
        assert_eq!(held.binder().is_some(), operand.binder().is_some());
        let expected = imported(
            &ctx,
            &GenericConstraint::conforms(operand.clone(), trait_name),
        );
        let built = conforms(&ctx, held.clone(), trait_name);
        assert!(order::same_constraint(&ctx, expected, built), "{clause}");
    }
}

#[test]
fn a_condition_and_its_message_are_the_checks() {
    let params = ParamContext::shared();
    let ctx = context();
    for clause in clauses(&params) {
        let (condition, message) = clause.condition_and_message();
        let (built, held) = condition_and_message(&ctx, imported(&ctx, &clause));
        assert_eq!(held, message, "{clause}");
        assert_eq!(built, imported(&ctx, condition), "{clause}");
    }
}

/// Two clauses have one canonical form exactly where the check's do.
#[test]
fn canonical_clauses_are_one_where_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let forms: Vec<_> = clauses(&params)
        .into_iter()
        .map(|clause| {
            let built = canonical(&ctx, imported(&ctx, &clause));
            (clause.canonical(), built, clause)
        })
        .collect();
    let mut shared = 0;
    for (at, (checked, built, clause)) in forms.iter().enumerate() {
        for (other, other_built, other_clause) in &forms[at + 1..] {
            let one = checked == other;
            shared += usize::from(one);
            assert_eq!(
                order::same_constraint(&ctx, *built, *other_built),
                one,
                "{clause}, and {other_clause}"
            );
        }
    }
    assert!(shared > 50, "{shared} pairs of one form");
}

/// Each binder takes what is bound to it, a list's test of a trait split once
/// its elements are known.
#[test]
fn operands_are_mapped_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let list = CtValue::Tuple(vec![CtValue::Type(Ty::int()), CtValue::Type(Ty::bool())]);
    let held = import_value(&ctx, &list).expect("imports");
    for clause in clauses(&params) {
        let checked = clause.try_map(&|leaf| {
            Ok::<_, Infallible>(match leaf {
                ConstraintOperand::Param(_) => ConstraintOperand::Value(list.clone()),
                other => other.clone(),
            })
        });
        let built = map_operands(&ctx, imported(&ctx, &clause), &mut |leaf| {
            Ok::<_, Infallible>(match leaf {
                PayloadOperand::Param(_) => PayloadOperand::Value(held.clone()),
                other => other.clone(),
            })
        });
        let (Ok(checked), Ok(built)) = (checked, built);
        assert!(
            order::same_constraint(&ctx, imported(&ctx, &checked), built),
            "{clause}"
        );
    }
}

#[test]
fn a_source_operator_builds_what_the_checks_does() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut exprs = integer_operands(&params);
    exprs.extend([
        params.boolean(true),
        params.boolean(false),
        value_binder(&params, 40, "a", Ty::bool()),
        value_binder(&params, 41, "b", Ty::bool()),
    ]);
    let keyed = keyed(&ctx, exprs);
    for (left, left_key) in &keyed {
        for (right, right_key) in &keyed {
            for op in [
                InfixOp::Add,
                InfixOp::Sub,
                InfixOp::FloorDiv,
                InfixOp::Eq,
                InfixOp::Ne,
                InfixOp::Lt,
                InfixOp::Le,
                InfixOp::Gt,
                InfixOp::Ge,
                InfixOp::And,
                InfixOp::Or,
                InfixOp::In,
            ] {
                assert_one(
                    &ctx,
                    params.infix(op, left, right),
                    operator::infix(&ctx, op, *left_key, *right_key),
                    || format!("{left} {op:?} {right}"),
                );
            }
            for and in [true, false] {
                assert_one(
                    &ctx,
                    params.short_circuit(and, left, right),
                    boolean::short_circuit(&ctx, and, *left_key, *right_key),
                    || format!("{left} and {right} ({and})"),
                );
            }
        }
        let verdict = Verdict::of(&ctx, *left_key);
        assert_eq!(verdict.is_proven(), left.as_bool() == Some(true), "{left}");
        assert_eq!(
            verdict.is_disproven(),
            left.as_bool() == Some(false),
            "{left}"
        );
    }
}

/// Two constants compare as the check's do, a vector's lanes by the mask the
/// dunder reduces and a NaN unequal to everything.
#[test]
fn a_comparison_holds_where_the_checks_does() {
    let ctx = context();
    let int8 = |lanes: &[i64]| CtValue::Simd {
        dtype: Dtype::Int8,
        lanes: lanes
            .iter()
            .map(|lane| CtLane::Int((*lane).into()))
            .collect(),
    };
    let float32 = |lane: f64| CtValue::Simd {
        dtype: Dtype::Float32,
        lanes: vec![CtLane::Float(lane.to_bits())],
    };
    let values = [
        CtValue::Int(3),
        CtValue::IntLiteral(7.into()),
        CtValue::Float(1.5_f64.to_bits()),
        CtValue::Float(f64::NAN.to_bits()),
        CtValue::Bool(true),
        CtValue::Str("a".to_string()),
        CtValue::Dtype(Dtype::Int8),
        CtValue::Dtype(Dtype::Float32),
        int8(&[3]),
        int8(&[7]),
        int8(&[3, 7]),
        int8(&[3, 9]),
        float32(1.5),
        float32(f64::NAN),
    ];
    let mut decided = 0;
    for left in &values {
        for right in &values {
            let held = [left, right].map(|value| import_value(&ctx, value).expect("imports"));
            for op in [
                InfixOp::Eq,
                InfixOp::Ne,
                InfixOp::Lt,
                InfixOp::Le,
                InfixOp::Gt,
                InfixOp::Ge,
                InfixOp::Add,
            ] {
                let expected = comparison_holds(op, left, right);
                decided += usize::from(expected.is_some());
                assert_eq!(
                    scalar::comparison_holds(&ctx, op, &held[0], &held[1]),
                    expected,
                    "{left} {op:?} {right}"
                );
            }
        }
    }
    assert!(decided > 200, "{decided} comparisons decided");
}
