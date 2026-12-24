//! The atomic ops declare their effects, an ordering crosses as its attribute
//! or its expression, and LLVM's refusal of one is named. What each op accepts
//! and refuses is a case under `tests/dialect_verifier/pop/`.

use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_ir::Const;
use mojito_ir::effects::Effects;
use mojito_types::ct::CtValue;
use mojito_types::mlir::AtomicOrdering;
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId};
use mojito_types::types::{Ty, TyKind};

use super::{AtomicCmpxchgOp, AtomicRmwOp, Ordering};
use crate::effects::tests::case_declares;
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;
use crate::transforms::translation_check::atomic_ordering;
use crate::types::ExportContext;

/// Each atomic op declares MIR's `atomic` row's effects, which an atomic
/// load and store share, so none is dead when nothing reads it.
#[test]
fn each_op_declares_its_effects() {
    let atomic = Effects::READS.with(Effects::WRITES);
    case_declares("pop/atomic", |_| (atomic, false));
}

/// A closed ordering is upstream's attribute, and a template's its own
/// expression; each crosses back.
#[test]
fn orderings_cross() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let params = ParamContext::detached();
    let closed = order(AtomicOrdering::AcqRel);
    let ordering = Ordering::import(&ctx, &closed).unwrap();
    assert_eq!(ordering, Ordering::Known(AtomicOrdering::AcqRel));
    assert_eq!(
        spelled(
            &ordering
                .export(&ctx, &ExportContext::from(params.clone()))
                .unwrap()
        ),
        spelled(&closed)
    );
    let deferred = MetaTy::value(Ty::new(TyKind::KgenDeferred));
    let template = Const::Param(params.decl_ref(ParamId::new("f", 0), "ordering", deferred));
    let ordering = Ordering::import(&ctx, &template).unwrap();
    assert!(ordering.known().is_none());
    assert_eq!(
        spelled(
            &ordering
                .export(&ctx, &ExportContext::from(params.clone()))
                .unwrap()
        ),
        spelled(&template)
    );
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

/// `ordering` as MIR's constant spells it.
fn order(ordering: AtomicOrdering) -> Const {
    Const::Value(CtValue::MlirAttr(format!(
        "#pop.atomic_ordering<{}>",
        ordering.mnemonic()
    )))
}

/// `k`'s debug text, which compares constants: `Const` has no equality.
fn spelled(k: &Const) -> String {
    format!("{k:?}")
}
