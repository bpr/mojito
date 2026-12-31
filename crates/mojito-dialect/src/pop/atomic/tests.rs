//! The atomic ops declare their effects, an ordering crosses as its attribute
//! or its expression, and LLVM's refusal of one is named. What each op accepts
//! and refuses is a case under `tests/dialect_verifier/pop/`.

use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;

use super::{AtomicCmpxchgOp, AtomicRmwOp, ConstantAttr, Ordering};
use crate::effects::Effects;
use crate::effects::tests::case_declares;
use crate::kgen::constant::Constant;
use crate::kgen::param::PayloadBinder;
use crate::kgen::param::attrs::ParamDeclRefAttr;
use crate::kgen::param::binder::{ParamId, ParamRef};
use crate::kgen::param::value::PayloadValue;
use crate::kgen::types::DeferredType;
use crate::mlir::AtomicOrdering;
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;
use crate::samples::held;
use crate::transforms::translation_check::atomic_ordering;

/// Each atomic op reads and writes, as an atomic load and store do, so none is
/// dead when nothing reads it.
#[test]
fn each_op_declares_its_effects() {
    let atomic = Effects::READS.with(Effects::WRITES);
    case_declares("pop/atomic", |_| (atomic, false));
}

/// A closed ordering is upstream's attribute, and a template's its own
/// expression.
#[test]
fn an_ordering_is_its_attribute_or_its_expression() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let deferred = DeferredType::get(&ctx).into();
    let spelled = AtomicOrdering::AcqRel.mnemonic();
    let closed = PayloadValue::MlirAttr(format!("#pop.atomic_ordering<{spelled}>"));
    let ordering = Ordering::of(
        &ctx,
        &Constant::of_value(&ctx, deferred, held(&ctx, closed)),
    );
    assert_eq!(ordering, Ordering::Known(AtomicOrdering::AcqRel));
    let binder = ParamRef {
        id: ParamId::new("f", 0),
        name: "ordering".into(),
    };
    let template = ParamDeclRefAttr::get(&ctx, PayloadBinder::from_ref(&binder), deferred);
    let ordering = Ordering::of(&ctx, &Constant::of_param(&ctx, template, deferred));
    let Ordering::Constant(constant) = ordering else {
        panic!("a template's ordering is no closed one");
    };
    assert_eq!(constant.value, ConstantAttr::Param(template));
}

/// LLVM's verifier refuses these orderings, not the op's: an rmw that is
/// unordered, and a cmpxchg whose failure ordering releases.
#[test]
fn translation_refuses_an_ordering_llvm_does() {
    let (ctx, module) = verifier_case("pop/atomic_orderings");
    let verdicts: Vec<_> = nested_ops(&ctx, module.get_operation())
        .into_iter()
        .filter(|op| {
            Operation::is_op::<AtomicRmwOp>(*op, &ctx)
                || Operation::is_op::<AtomicCmpxchgOp>(*op, &ctx)
        })
        .map(|op| atomic_ordering(&ctx, op))
        .collect();
    assert_eq!(
        verdicts,
        [
            None,
            Some("atomicrmw instructions cannot be unordered.".to_string()),
            None,
            Some("cmpxchg failure ordering cannot include release semantics".to_string()),
        ]
    );
}
