//! The owned values and the drop layout of the bodies of the case
//! `owned_values`, each pinned whole: which registers are owned, which
//! operands each op and terminator take ownership of, and how a stored part
//! splits its slot.

use mojito_ir::OwnedStep;
use mojito_ir::value_set::DenseSet;
use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::value::Value;

use super::super::register_ends::{RegisterEnds, terminator};
use super::super::values::DropValues;
use super::{X, Y, case};
use crate::export::{mir_ordered_ops, value_register};
use crate::rewriter::named_values;

/// The answer for a body: its owned registers in order, then one line
/// per op or terminator taking ownership of an operand.
type Answer = (Vec<u32>, Vec<String>);

/// The answer for the case's generator `name`, beside its layout.
fn answered(name: &str) -> (Answer, DropValues, Context, Ptr<Operation>) {
    let case = case("owned_values", name);
    let (ends, values) = case
        .check
        .owned_values(&case.ctx, case.generator)
        .unwrap_or_else(|error| panic!("{}", error.disp(&case.ctx)));
    let answer = answer(&case.ctx, case.generator, &ends);
    (answer, values, case.ctx, case.generator)
}

fn answer(ctx: &Context, generator: Ptr<Operation>, ends: &RegisterEnds) -> Answer {
    let numbers = |values: &[Value]| -> Vec<u32> {
        values
            .iter()
            .map(|value| value_register(ctx, *value).unwrap())
            .collect()
    };
    let mut lines = Vec::new();
    for op in mir_ordered_ops(ctx, generator) {
        if terminator(ctx, op) {
            if !ends.consumed_by(op).is_empty() {
                lines.push(format!("t{:?}", numbers(ends.consumed_by(op))));
            }
        } else if !ends.consumed(op).is_empty() || !ends.forwarded(op).is_empty() {
            lines.push(format!(
                "c{:?} f{:?}",
                numbers(ends.consumed(op)),
                numbers(ends.forwarded(op))
            ));
        }
    }
    (numbers(ends.owned_values()), lines)
}

/// The answer owning `owned` and taking ownership by `lines`.
fn pinned(owned: &[u32], lines: &[&str]) -> Answer {
    (
        owned.to_vec(),
        lines.iter().map(ToString::to_string).collect(),
    )
}

#[test]
fn a_moving_use_is_owned_and_a_definition_consumes_it() {
    let (answer, ..) = answered("stored");
    assert_eq!(answer, pinned(&[1], &["c[1] f[]", "t[0]"]));
}

#[test]
fn a_copying_use_is_owned_and_a_borrow_is_not() {
    let (answer, ..) = answered("copied");
    assert_eq!(answer, pinned(&[1], &["t[0]"]));
}

#[test]
fn an_owned_parameter_consumes_its_argument_and_a_read_one_does_not() {
    let (answer, ..) = answered("passed");
    assert_eq!(answer, pinned(&[1], &["c[1] f[1]", "t[0]"]));
}

#[test]
fn a_store_into_an_element_splits_its_slot() {
    let (answer, values, ..) = answered("element_stored");
    assert_eq!(answer, pinned(&[2], &["c[2] f[]", "t[0]"]));
    let set = values.set();
    assert!(set.is_split(Y));
    assert_eq!(set.range(Y), 1..4);
    assert_eq!(set.part(Y, &[OwnedStep::Element(0)]), Some(1..2));
    assert_eq!(set.part(Y, &[OwnedStep::Element(1)]), Some(2..3));
    assert_eq!(set.range(set.register_root(0)), 4..5);
    let mut live = DenseSet::default();
    set.mark_whole_bit(&mut live, Y);
    assert!(live.contains(3));
}

#[test]
fn a_whole_write_through_a_mut_parameters_own_reference_rewrites_it() {
    let (answer, values, ctx, generator) = answered("written_through");
    assert_eq!(answer, pinned(&[1], &["c[1] f[]", "t[0]"]));
    assert!(values.is_rewritten(X));
    let (_, handle) = named_values(&ctx, generator)
        .into_iter()
        .find(|(register, _)| *register == 2)
        .unwrap();
    assert!(values.is_write_handle(handle));
    assert!(
        mir_ordered_ops(&ctx, generator)
            .into_iter()
            .any(|op| values.rewrite(&ctx, op).is_some())
    );
}
