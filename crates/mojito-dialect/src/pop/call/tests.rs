//! The foreign calls declare their effects, and an intrinsic call's name and
//! flag are set back. What each op accepts and refuses is a case under
//! `tests/dialect_verifier/pop/`.

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};

use mojito_ir::Const;
use mojito_ir::effects::Effects;
use mojito_types::ct::CtValue;

use super::{CallLlvmIntrinsicOp, ExternalCallOp};
use crate::effects::{op_effects, would_be_trivially_dead};
use crate::kgen::call::tests::first;
use crate::kgen::constant::export_constant;
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;
use crate::types::ExportContext;

/// An external call declares MIR's `external_call` row's effects; an
/// intrinsic call may only trap under a closed false flag, and is kept
/// only under another.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, module) = verifier_case("pop/call");
    let external = first::<ExternalCallOp>(&ctx, module.get_operation()).unwrap();
    assert_eq!(op_effects(&ctx, external), Effects::ANY);
    let intrinsics: Vec<_> = intrinsic_calls(&ctx, module)
        .into_iter()
        .map(|call| {
            let dead = would_be_trivially_dead(&ctx, call.get_operation());
            (call.effects(&ctx), dead)
        })
        .collect();
    assert_eq!(
        intrinsics,
        [
            (Effects::MAY_TRAP, true),
            (Effects::MAY_TRAP, true),
            (Effects::ANY, false)
        ]
    );
}

/// A name and a flag set back on a call, as the elaborator closes a
/// parametric one, read back as set, and the call still verifies: a
/// closed `Bool` flag is the `i1` attribute.
#[test]
fn an_intrinsic_calls_name_and_flag_are_set_back() {
    let (ctx, module) = verifier_case("pop/call");
    let call = intrinsic_calls(&ctx, module).remove(0);
    call.set_intrinsic(&ctx, &named("llvm.cttz")).unwrap();
    call.set_side_effect(&ctx, &Const::Value(CtValue::Bool(true)))
        .unwrap();
    let params = ExportContext::default();
    let name = call.intrinsic(&ctx).unwrap();
    let exported = export_constant(&ctx, &params, &name).unwrap();
    assert_eq!(
        exported.llvm_intrinsic(),
        named("llvm.cttz").llvm_intrinsic()
    );
    assert!(exported.llvm_intrinsic().is_some());
    assert_eq!(call.known_side_effect(&ctx), Some(true));
    verify_operation(module.get_operation(), &ctx).unwrap();
}

/// A flag closed as a constant expression, as a splice binding std's
/// `llvm_intrinsic` leaves it, declares no side effect when false, so the
/// call yielding nothing is dead, as MIR's `would_be_trivially_dead` finds
/// it; MIR's spelling of the flag still crosses back.
#[test]
fn an_intrinsic_call_under_a_closed_false_expression_is_dead() {
    let (ctx, module) = verifier_case("pop/call");
    let call = intrinsic_calls(&ctx, module).remove(2);
    assert!(!would_be_trivially_dead(&ctx, call.get_operation()));
    call.set_side_effect(&ctx, &Const::Bool(false)).unwrap();
    assert_eq!(call.known_side_effect(&ctx), Some(false));
    assert!(would_be_trivially_dead(&ctx, call.get_operation()));
    let params = ExportContext::default();
    assert_eq!(
        call.has_side_effect(&ctx, &params).unwrap(),
        Const::Bool(false)
    );
}

/// The intrinsic calls of `module`, in order.
fn intrinsic_calls(ctx: &Context, module: ModuleOp) -> Vec<CallLlvmIntrinsicOp> {
    nested_ops(ctx, module.get_operation())
        .into_iter()
        .filter_map(|op| Operation::get_op::<CallLlvmIntrinsicOp>(op, ctx))
        .collect()
}

/// The intrinsic name `name`.
fn named(name: &str) -> Const {
    Const::Value(CtValue::KgenString(name.into()))
}
