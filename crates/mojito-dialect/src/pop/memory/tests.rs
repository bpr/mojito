//! The memory ops declare their effects. What each op accepts and refuses is
//! a case under `tests/dialect_verifier/`.

use std::fmt::Write as _;

use expect_test::expect_file;

use super::pointer_struct;
use crate::display::source;
use crate::effects::Effects;
use crate::effects::tests::case_declares;
use crate::kgen::param::PayloadBinder;
use crate::kgen::param::binder::ParamRef;
use crate::lit::application::pointer_over;
use crate::lit::origin::TypedOrigin;
use crate::lit::types::{OriginMutSlot, RefType};
use crate::types::PayloadAddressSpace;
use crate::{named_types, registered_context, samples};

/// Each op declares its effects, and only a store and a lifetime
/// marker are kept when nothing reads them.
#[test]
fn each_op_declares_its_effects() {
    case_declares("pop/memory", |op| match op {
        "pop.stack_allocation" => (Effects::ALLOCATES, true),
        "pop.stack_alloc_lifetime_start" => (Effects::ALLOCATES, false),
        "pop.stack_alloc_lifetime_end" => (Effects::FREES, false),
        "pop.store" => (Effects::WRITES, false),
        "pop.load" => (Effects::READS, true),
        "pop.array_gep" => (Effects::MAY_TRAP, true),
        "kgen.struct_gep"
        | "pop.pointer_bitcast"
        | "lit.ref_to_pointer"
        | "mojito.pointer_convert"
        | "pop.global_constant" => (Effects::PURE, true),
        other => panic!("`{other}` is no memory op"),
    });
}

/// A lifetime marker's effects fall on each allocation it names, so one
/// naming none has none and is dead, as upstream's `getEffects` adds one
/// per operand.
#[test]
fn a_lifetime_marker_naming_no_allocation_is_dead() {
    case_declares("pop/stack_alloc_lifetime_of_nothing", |_| {
        (Effects::PURE, true)
    });
}

/// A pointer lends its reference at the permission its `mut` argument
/// decides, under every form of origin that holds a loan.
#[test]
fn a_pointer_lends_what_its_mut_argument_decides() {
    let mut ctx = registered_context();
    let origins = samples::origins(&mut ctx);
    let ctx = &ctx;
    let deciding = PayloadBinder::from_ref(&ParamRef::unbound("m"));
    let slots = [
        OriginMutSlot::Known(true),
        OriginMutSlot::Known(false),
        OriginMutSlot::of_binder(ctx, &deciding),
    ];
    let mut text = String::new();
    for sample in origins {
        writeln!(text, "# {}", sample.shown()).expect("writes");
        for slot in &slots {
            let origin = TypedOrigin::new(ctx, sample.node, slot.clone());
            let space = PayloadAddressSpace::GENERIC;
            let held = RefType::get(ctx, named_types::int(ctx), origin, space);
            let pointer = pointer_over(ctx, &held.deref(ctx)).expect("a pointer");
            let lent = pointer_struct(ctx, pointer).and_then(|it| it.lent_mutability(ctx));
            let lent = lent.map_or_else(
                || "nothing".to_string(),
                |lent| source(ctx, lent.argument(ctx)).to_string(),
            );
            let argument = source(ctx, slot.argument(ctx));
            writeln!(text, "{argument} lends {lent}").expect("writes");
        }
    }
    expect_file!["tests/lent.txt"].assert_eq(&text);
}
