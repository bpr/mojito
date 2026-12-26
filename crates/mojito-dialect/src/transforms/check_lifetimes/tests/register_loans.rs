//! The register-loan facts of the bodies of the case `register_loans`: a
//! scalar read loaded at a call's setup, or its storage retained by a
//! parameter taking its address, a handle's root carried through a read of
//! it, and a region op's owned result carrying its own root.

use mojito_ir::loan_lattice::CalleeRefParams;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;

use super::super::register_loans::DropFacts;
use super::super::values::DropValues;
use super::{X, case};
use crate::hlcf::ops::IfOp;
use crate::kgen::call::CallOp;
use crate::kgen::call::tests::first;
use crate::lit::var::RefStoreOp;
use crate::rewriter::nested_ops;

/// The facts of the case's generator `name`, with its layout, its context,
/// and the generator.
fn facts(name: &str) -> (DropFacts, DropValues, Context, Ptr<Operation>) {
    let case = case("register_loans", name);
    let callees = CalleeRefParams::of(&case.declarations, &[]);
    let (_, values, facts) = case
        .check
        .drop_facts(&case.ctx, case.generator, &callees)
        .unwrap_or_else(|error| panic!("{}", error.disp(&case.ctx)));
    (facts, values, case.ctx, case.generator)
}

/// The first op of `generator` that is a `T`.
fn only<T: Op>(ctx: &Context, generator: Ptr<Operation>) -> Ptr<Operation> {
    first::<T>(ctx, generator).unwrap()
}

#[test]
fn a_scalar_read_is_loaded_at_the_setup_of_a_call_taking_it_by_value() {
    let (facts, values, ctx, generator) = facts("passed_by_value");
    let uses = facts.uses(only::<CallOp>(&ctx, generator));
    assert_eq!(uses.loaded, vec![(0, values.set().whole(X))]);
    assert_eq!(uses.retained, [] as [mojito_ir::value_set::ValueRef; 0]);
}

#[test]
fn an_address_is_retained_by_a_call_taking_it() {
    let (facts, values, ctx, generator) = facts("passed_by_address");
    let uses = facts.uses(only::<CallOp>(&ctx, generator));
    assert_eq!(
        uses.loaded,
        [] as [(usize, mojito_ir::value_set::ValueRef); 0]
    );
    assert_eq!(uses.retained, vec![values.set().whole(X)]);
}

#[test]
fn a_scalar_read_through_a_handle_carries_the_handles_root() {
    let (facts, values, ctx, generator) = facts("read_through_a_handle");
    let uses = facts.uses(only::<CallOp>(&ctx, generator));
    assert_eq!(uses.loaded, vec![(0, values.set().whole(X))]);
    assert_eq!(uses.retained, [] as [mojito_ir::value_set::ValueRef; 0]);
}

#[test]
fn a_region_ops_owned_result_carries_its_own_root() {
    let (facts, values, ctx, generator) = facts("yielded");
    let region = only::<IfOp>(&ctx, generator);
    let result = values
        .register_refs(region.deref(&ctx).results())
        .pop()
        .unwrap();
    assert_eq!(facts.op_defined(region), &[result]);
    let store = nested_ops(&ctx, generator)
        .into_iter()
        .rfind(|op| Operation::is_op::<RefStoreOp>(*op, &ctx))
        .unwrap();
    let uses = facts.uses(store);
    assert_eq!(uses.retained, vec![result]);
    assert_eq!(uses.ended, vec![result.root]);
}
