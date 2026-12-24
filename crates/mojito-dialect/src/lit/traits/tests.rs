//! A trait declaration crosses between the checker's form and its op, and a
//! requirement is a method named by its dispatch symbol. What each op
//! accepts and refuses is a case under `tests/dialect_verifier/lit/`.

use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};

use super::*;
use crate::kgen::call::tests::first;
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;

/// Each declaration crosses back into the op it was read from: a parent,
/// overloads sharing a name, a default value, an optional parameter whose
/// value a body declares, a `mut` receiver, a convention, a collector, and
/// a requirement's own parameter; and one with no requirement.
#[test]
fn a_declaration_crosses_with_every_field() {
    let (mut ctx, module) = verifier_case("lit/trait_decl");
    let traits: Vec<_> = nested_ops(&ctx, module.get_operation())
        .into_iter()
        .filter_map(|op| Operation::get_op::<TraitDeclOp>(op, &ctx))
        .collect();
    assert_eq!(traits.len(), 2);
    for op in traits {
        let declaration = export_trait(&ctx, &ExportContext::default(), op).unwrap();
        let made = import_trait(&mut ctx, &mut Legaliser::default(), &declaration).unwrap();
        assert_eq!(
            operation_hash(&ctx, made.get_operation(), &IGNORE_LOC_NAMES),
            operation_hash(&ctx, op.get_operation(), &IGNORE_LOC_NAMES),
            "`{}`",
            declaration.name
        );
    }
}

#[test]
fn a_requirement_is_a_method_named_by_its_dispatch_symbol() {
    let (ctx, module) = verifier_case("lit/trait_decl");
    let op = first::<FnOp>(&ctx, module.get_operation()).unwrap();
    let function = Operation::get_op::<FnOp>(op, &ctx).unwrap();
    assert_eq!(function.source_name(&ctx).as_deref(), Some("get"));
    let signature = Signature::of(&ctx, op).unwrap();
    assert_eq!(signature.symbol, "__trait_dispatch.get$ov$Int");
    assert_eq!(function.extra(&ctx), Some(TraitFnAttr { arity: 2 }));
    assert_eq!(
        function_inputs(&ctx, function_type(&ctx, op).unwrap()).len(),
        3,
        "the receiver and two parameters"
    );
}
