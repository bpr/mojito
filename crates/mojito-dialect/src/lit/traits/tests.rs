//! A trait declaration crosses between the checker's form and its op, and a
//! requirement is a method named by its dispatch symbol. What each op
//! accepts and refuses is a case under `tests/dialect_verifier/lit/`.

use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};

use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::Ty;

use super::*;
use crate::kgen::call::tests::first;
use crate::kgen::module::KgenModule;
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;
use crate::value::GetWitness;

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

/// A witness's signature is that of the requirement its trait lists, of one
/// a parent lists, or of a compiler-known lifecycle trait's that no op
/// declares; a requirement none of them lists has none.
#[test]
fn a_witness_finds_its_requirement_through_the_parents() {
    let (mut ctx, module) = verifier_case("lit/trait_decl");
    let get = first::<FnOp>(&ctx, module.get_operation()).unwrap();
    let get = Signature::of(&ctx, get).unwrap();
    let child = TraitDeclaration {
        name: "V".to_string(),
        param_decls: vec![TraitDeclaration::self_binder("V")],
        refines: vec!["U".to_string(), "T".to_string()],
        requirements: Vec::new(),
    };
    let op = import_trait(&mut ctx, &mut Legaliser::default(), &child).unwrap();
    assert!(op.requirement(&ctx, &get.symbol).is_none());
    op.get_operation()
        .insert_at_back(module.get_body(&ctx, 0), &ctx);

    let symbols = KgenModule::of(&ctx, module).unwrap();
    let signature = |trait_name: &str, requirement: &str| {
        let witness = GetWitness {
            ty: Ty::bool(),
            trait_name: trait_name.to_string(),
            requirement: SymbolRef::new(requirement),
        };
        symbols.witness_signature(&ctx, &witness).unwrap()
    };
    for trait_name in ["T", "V"] {
        assert_eq!(
            signature(trait_name, &get.symbol),
            Some(get.func_type_generator)
        );
    }
    let copy = TraitDeclaration::lifecycle("Copyable").unwrap();
    assert!(signature("V", &copy.requirements[0].dispatch).is_some());
    assert_eq!(signature("U", &get.symbol), None);
}
