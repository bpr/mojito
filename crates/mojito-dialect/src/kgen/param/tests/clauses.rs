//! The algebra of a `where` clause.

use std::convert::Infallible;
use std::fmt::Write as _;

use super::super::PayloadPackPredicate;
use super::*;

use crate::kgen::constraint::{Verdict, canonical, condition_and_message, conforms, map_operands};
use crate::kgen::types::SimdType;

fn named(name: &str, slot: usize) -> PayloadOperand {
    PayloadOperand::Param(PayloadBinder::from_ref(&binder("f", slot, name)))
}

fn values(list: PayloadOperand) -> PayloadOperand {
    PayloadOperand::Values(vec![list])
}

/// The operand that is a known list of `types`.
fn known(ctx: &Context, types: &[TypeHandle]) -> PayloadOperand {
    let types = types.iter().map(|ty| PayloadValue::Type(*ty));
    PayloadOperand::Value(held(ctx, PayloadValue::Tuple(nested(ctx, types))))
}

fn types(ctx: &Context) -> PayloadOperand {
    known(ctx, &[named_types::int(ctx), named_types::bool(ctx)])
}

/// The operands a clause names: a binder, a value, a type, an expression, and
/// lists that are open, known, and empty.
fn operands(ctx: &Context) -> Vec<PayloadOperand> {
    let int_type = named_types::int(ctx);
    let open = [int_type, type_read(ctx, &binder("f", 0, "T"), &[])];
    vec![
        named("n", 1),
        PayloadOperand::Value(int(ctx, 3)),
        PayloadOperand::Type(int_type),
        PayloadOperand::Expr(read(ctx, &binder("f", 1, "n"), int_type)),
        PayloadOperand::PackLength(vec![named("Ts", 2)]),
        values(named("Ts", 2)),
        values(types(ctx)),
        values(known(ctx, &[])),
        values(PayloadOperand::Expr(list::type_list(ctx, &open))),
    ]
}

/// A clause of every form over each of [`operands`], and clauses joined.
fn clauses(ctx: &Context) -> Vec<ConstraintKey> {
    use ConstraintPayload as Clause;
    let of = |clause| ConstraintKey::new(ctx, clause);
    let int_type = PayloadOperand::Type(named_types::int(ctx));
    let mut clauses = vec![of(Clause::Bool(true)), of(Clause::Bool(false))];
    for operand in operands(ctx) {
        let three = PayloadOperand::Value(int(ctx, 3));
        clauses.extend(
            [
                Clause::Conforms {
                    operand: operand.clone(),
                    trait_name: "Copyable".to_string(),
                },
                Clause::PackPredicate {
                    operand: operand.clone(),
                    predicate: PayloadPackPredicate::Trivial(TrivialLifecycle::Movable),
                    all: true,
                },
                Clause::PackContains {
                    operand: operand.clone(),
                    element: int_type.clone(),
                },
                Clause::Trivial {
                    lifecycle: TrivialLifecycle::Copyable,
                    operand: operand.clone(),
                },
                Clause::Eq(operand.clone(), three.clone()),
                Clause::Eq(three.clone(), operand.clone()),
                Clause::Ne(operand.clone(), three.clone()),
                Clause::Lt(operand.clone(), three.clone()),
                Clause::Gt(three.clone(), operand.clone()),
                Clause::Le(operand.clone(), three.clone()),
                Clause::Ge(three, operand),
            ]
            .map(of),
        );
    }
    let [first, second, third] = [2, 3, 4].map(|at| clauses[at]);
    let and = |left, right| of(Clause::And(left, right));
    let or = |left, right| of(Clause::Or(left, right));
    let message = of(Clause::WithMessage {
        condition: first,
        message: "why".to_string(),
    });
    let located = Clause::Located {
        clause: message,
        file: "f.mojo".to_string(),
        start: 3,
        end: 9,
    };
    clauses.extend([
        and(first, and(second, third)),
        and(and(third, first), second),
        or(first, or(second, third)),
        or(first, and(second, third)),
        of(Clause::Not(and(first, second))),
        message,
        of(located),
    ]);
    clauses
}

/// A clause's canonical form, its condition and message, and itself with each
/// binder bound to a list, whose test of a trait is split.
#[test]
fn clauses_are_canonical_and_mapped() {
    let ctx = &registered_context();
    let mut lines = String::new();
    for clause in clauses(ctx) {
        let shown = |clause| source(ctx, clause).to_string();
        let form = shown(canonical(ctx, clause));
        let (condition, message) = condition_and_message(ctx, clause);
        let mapped = map_operands(ctx, clause, &mut |leaf| {
            Ok::<_, Infallible>(match leaf {
                PayloadOperand::Param(_) => types(ctx),
                other => other.clone(),
            })
        });
        let Ok(mapped) = mapped;
        writeln!(lines, "{}\n  canonical: {form}", shown(clause)).expect("writes");
        if let Some(message) = message {
            writeln!(lines, "  condition: {} ({message})", shown(condition)).expect("writes");
        }
        if mapped != clause {
            writeln!(lines, "  bound: {}", shown(mapped)).expect("writes");
        }
    }
    expect_file!["clauses.txt"].assert_eq(&lines);
}

/// A test of a trait over a known list is one of each element, over an empty
/// one it holds, and over an open one it stays.
#[test]
fn a_test_of_a_trait_splits_over_a_known_list() {
    let ctx = &registered_context();
    let shown = |operand| source(ctx, conforms(ctx, operand, "Copyable")).to_string();
    let both = values(types(ctx));
    assert_eq!(
        shown(both),
        "conforms_to(Int, Copyable) and conforms_to(Bool, Copyable)"
    );
    let empty = values(known(ctx, &[]));
    assert_eq!(shown(empty), "True");
    assert_eq!(
        shown(values(named("Ts", 2))),
        "conforms_to(Ts.values, Copyable)"
    );
}

/// Two clauses are one where their canonical forms are: a conjunction in any
/// order and nesting, and a comparison from either side.
#[test]
fn canonical_clauses_are_one_in_any_order() {
    let ctx = &registered_context();
    let clauses = clauses(ctx);
    let joined = &clauses[clauses.len() - 7..];
    let same =
        |left, right| order::same_constraint(ctx, canonical(ctx, left), canonical(ctx, right));
    assert!(same(joined[0], joined[1]));
    assert!(!same(joined[0], joined[2]));
    assert!(!same(joined[2], joined[3]));
    // `n == 3` and `3 == n`, `n < 3` and `3 > n`, and `n <= 3` and `3 >= n`.
    let first = &clauses[2..13];
    assert!(same(first[4], first[5]));
    assert!(same(first[7], first[8]));
    assert!(same(first[9], first[10]));
    assert!(!same(first[4], first[6]));
}

/// An operand is typed by its value alone, so a clause made from an `Int` is the
/// one made from the integer its storage holds.
#[test]
fn a_clause_is_one_whatever_type_its_operand_was_made_at() {
    let ctx = &registered_context();
    let three = int(ctx, 3);
    let stored = three.retyped(ctx, SimdType::scalar(ctx, Dtype::Int));
    assert_ne!(three, stored);
    let above = |key| {
        let key = value::nested_key(ctx, key).expect("a constant");
        let clause = ConstraintPayload::Gt(named("n", 1), PayloadOperand::Value(key));
        ConstraintKey::new(ctx, clause)
    };
    assert_eq!(above(three), above(stored));
}

#[test]
fn a_verdict_is_what_a_proposition_decides() {
    let ctx = &registered_context();
    let truth = |value| Verdict::of(ctx, held(ctx, PayloadValue::Bool(value)));
    assert!(truth(true).is_proven() && !truth(true).is_disproven());
    assert!(truth(false).is_disproven() && !truth(false).is_proven());
    let open = Verdict::of(ctx, read(ctx, &binder("f", 0, "b"), named_types::bool(ctx)));
    assert!(!open.is_proven() && !open.is_disproven());
}
