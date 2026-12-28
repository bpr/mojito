//! The memory ops declare their effects. What each op accepts and refuses is
//! a case under `tests/dialect_verifier/`.

use mojito_types::origin::Mutability;
use mojito_types::param_expr::{ParamContext, ParamRef};
use mojito_types::types::{AddressSpaceSlot, Ty};
use pliron::context::Context;

use super::pointer_struct;
use crate::effects::Effects;
use crate::effects::tests::case_declares;
use crate::lit::origin::tests::samples;
use crate::lit::types::OriginMutSlot;
use crate::types::import_type;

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
/// decides, under every form of origin, as its `Ty` decodes one.
#[test]
fn a_pointer_lends_what_its_type_decodes_to() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    let mutabilities = [
        Mutability::Mutable,
        Mutability::Immutable,
        Mutability::Param(Box::new(ParamRef::unbound("m"))),
    ];
    for origin in samples(&ParamContext::shared()) {
        for mutability in &mutabilities {
            let ty = Ty::pointer(
                Ty::int(),
                origin.clone(),
                mutability,
                AddressSpaceSlot::GENERIC,
            );
            let decoded = ty
                .pointer_lit_ref()
                .filter(|reference| reference.origin.pointer_loan_origin().is_some())
                .map(|reference| OriginMutSlot::import(&ctx, &reference.mutability).unwrap());
            let handle = import_type(&ctx, &ty).unwrap();
            let lent = pointer_struct(&ctx, handle).and_then(|it| it.lent_mutability(&ctx));
            assert_eq!(lent, decoded, "{ty:?}");
        }
    }
}
