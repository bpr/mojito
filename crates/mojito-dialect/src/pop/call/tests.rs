//! The foreign calls declare their effects, and an intrinsic call's name and
//! flag are set back. What each op accepts and refuses is a case under
//! `tests/dialect_verifier/pop/`.

use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};

use mojito_ast::ast::Dtype;

use super::{CallLlvmIntrinsicOp, ExternalCallOp, accepts_arg, accepts_ret};
use crate::effects::{Effects, MemoryEffectsInterface, op_effects, would_be_trivially_dead};
use crate::ffi::CType;
use crate::kgen::call::tests::first;
use crate::kgen::constant::Constant;
use crate::kgen::param::ParamKey;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::types::StringType;
use crate::lit::application::{application, scalar, static_pointer};
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;
use crate::{registered_context, samples};

/// An external call may do anything; an intrinsic call may only trap under a
/// closed false flag, and is kept only under another.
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
    let string = StringType::get(&ctx).into();
    let cttz = samples::held(&ctx, PayloadValue::KgenString("llvm.cttz".to_string()));
    let name = Constant::of_value(&ctx, string, cttz);
    call.set_intrinsic(&ctx, &name);
    let i1 = IntegerType::get(&ctx, 1, Signedness::Signless).into();
    call.set_side_effect(
        &ctx,
        &Constant::of_value(&ctx, i1, ParamKey::boolean(&ctx, true)),
    );
    let name = call.intrinsic(&ctx).unwrap();
    assert_eq!(name.closed(&ctx), Some(cttz));
    assert_eq!(call.known_side_effect(&ctx), Some(true));
    verify_operation(module.get_operation(), &ctx).unwrap();
}

/// A flag closed as a constant expression, as a splice binding std's
/// `llvm_intrinsic` leaves it, declares no side effect when false, so the call
/// yielding nothing is dead.
#[test]
fn an_intrinsic_call_under_a_closed_false_expression_is_dead() {
    let (ctx, module) = verifier_case("pop/call");
    let call = intrinsic_calls(&ctx, module).remove(2);
    assert!(!would_be_trivially_dead(&ctx, call.get_operation()));
    let i1 = IntegerType::get(&ctx, 1, Signedness::Signless).into();
    let flag = ParamKey::constant(&ctx, i1, PayloadValue::Bool(false));
    call.set_side_effect(&ctx, &flag.into());
    assert_eq!(call.known_side_effect(&ctx), Some(false));
    assert!(would_be_trivially_dead(&ctx, call.get_operation()));
}

/// An integer kind takes an integer scalar and gives one, and a pointer kind
/// takes a `Pointer` or a `CStringSpan`, of bytes where it is a string's.
#[test]
fn a_c_type_accepts_the_types_it_holds() {
    let ctx = registered_context();
    let int32 = scalar(&ctx, Dtype::Int32);
    let int = scalar(&ctx, Dtype::Int);
    let bytes = static_pointer(&ctx, scalar(&ctx, Dtype::UInt8));
    let c_string = application(&ctx, "__module$std$ffi$CStringSpan", Vec::new());
    assert!(accepts_arg(&ctx, CType::Int, int32));
    assert!(accepts_arg(&ctx, CType::Int, int));
    assert!(!accepts_arg(&ctx, CType::Int, bytes));
    assert!(accepts_arg(&ctx, CType::ConstCharPtr, bytes));
    assert!(accepts_arg(&ctx, CType::ConstCharPtr, c_string));
    assert!(!accepts_arg(&ctx, CType::ConstCharPtr, int));
    assert!(accepts_ret(&ctx, CType::Int, int32));
    assert!(accepts_ret(&ctx, CType::SizeT, scalar(&ctx, Dtype::UInt)));
    assert!(accepts_ret(&ctx, CType::CharPtr, bytes));
    assert!(!accepts_ret(&ctx, CType::IntPtr, bytes));
    assert!(!accepts_ret(&ctx, CType::Int, static_pointer(&ctx, int)));
}

/// The intrinsic calls of `module`, in order.
fn intrinsic_calls(ctx: &Context, module: ModuleOp) -> Vec<CallLlvmIntrinsicOp> {
    nested_ops(ctx, module.get_operation())
        .into_iter()
        .filter_map(|op| Operation::get_op::<CallLlvmIntrinsicOp>(op, ctx))
        .collect()
}
