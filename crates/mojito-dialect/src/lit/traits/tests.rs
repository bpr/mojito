//! A trait declaration crosses from the checker's form into its op, and a
//! requirement is a method named by its dispatch symbol. What each op
//! accepts and refuses is a case under `tests/dialect_verifier/lit/`.

use mojito_ast::ast::ArgConvention;
use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};

use super::*;
use crate::declaration::ReceiverPassing;
use crate::kgen::call::tests::first;
use crate::kgen::module::KgenModule;
use crate::kgen::param::binder::{ParamId, ParamRef};
use crate::kgen::param_list::{ParamList, Parameter};
use crate::kgen::pog::{ArgDefaultKey, ArgDefaultPayload};
use crate::kgen::types::{ParamType, ParamTypeBody};
use crate::lit::types::RefType;
use crate::named_types;
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;

/// The declarations of the clean case `lit/trait_decl`: a parent, overloads
/// sharing a name, a default value, an optional parameter whose value a body
/// declares, a `mut` receiver, a convention, a collector, and a requirement's
/// own parameter; and one with no requirement.
fn written(ctx: &Context) -> [DeclaredTrait; 2] {
    let int = named_types::int(ctx);
    let requirement = |name: &str, dispatch: &str, arity, params: &[&str]| TraitRequirement {
        name: name.to_string(),
        arity,
        dispatch: format!("__trait_dispatch.{dispatch}"),
        param_names: params.iter().map(ToString::to_string).collect(),
        param_conventions: vec![None; params.len()],
        variadic_index: None,
        required: vec![true; params.len()],
        positional_only: None,
        keyword_only: None,
        variadic: None,
        has_kw_variadic: false,
        receiver_convention: None,
        receiver_passing: ReceiverPassing::Address,
        implicit_origins: 1,
    };
    let declaration = |name: &str, refines: &[&str], requirements| TraitDeclaration {
        name: name.to_string(),
        module: "main".to_string(),
        linear_type_error_msg: Some(TraitDeclaration::linear_message(name)),
        refines: refines.iter().map(ToString::to_string).collect(),
        requirements,
    };
    let get = TraitRequirement {
        param_conventions: vec![Some(ArgConvention::Var), None],
        required: vec![true, false],
        receiver_convention: Some(ArgConvention::Mut),
        ..requirement("get", "get$ov$Int", 2, &["at", "fill"])
    };
    let elided = TraitRequirement {
        required: vec![false],
        ..requirement("get", "get", 0, &["fill"])
    };
    let each = TraitRequirement {
        variadic: Some(DeclaredCollector { convention: None }),
        variadic_index: Some(1),
        keyword_only: Some(1),
        ..requirement("each", "each", 1, &["first"])
    };
    let own = ParamType::get(ctx, ParamTypeBody::SelfType).into();
    let types = |mutable, count| FunctionTypes {
        receiver: Some(RefType::implicit(ctx, own, 0, mutable)),
        ..FunctionTypes::positional(ctx, vec![int; count], own)
    };
    let mut each_list = ParamList::new(ctx);
    let n = ParamRef {
        id: ParamId::new("__trait_dispatch.each", 0),
        name: "n".into(),
    };
    each_list.declare(Parameter::of_value(&n, int));
    let three = ArgDefaultPayload::Int("3".to_string());
    let requirements = vec![
        FunctionTypes {
            defaults: vec![None, Some(ArgDefaultKey::new(ctx, three))],
            ..types(true, 2)
        },
        types(false, 1),
        FunctionTypes {
            variadic: Some(int),
            param_list: each_list.finish(ctx),
            ..types(false, 1)
        },
    ];
    [
        DeclaredTrait {
            declaration: declaration("T", &["Movable", "Copyable"], vec![get, elided, each]),
            param_list: TraitDeclaration::self_list(ctx, "T").finish(ctx),
            requirements,
        },
        DeclaredTrait {
            declaration: declaration("U", &[], Vec::new()),
            param_list: TraitDeclaration::self_list(ctx, "U").finish(ctx),
            requirements: Vec::new(),
        },
    ]
}

/// Each declaration crosses into its op.
#[test]
fn a_declaration_crosses_with_every_field() {
    let (mut ctx, module) = verifier_case("lit/trait_decl");
    let traits: Vec<_> = nested_ops(&ctx, module.get_operation())
        .into_iter()
        .filter_map(|op| Operation::get_op::<TraitDeclOp>(op, &ctx))
        .collect();
    assert_eq!(traits.len(), 2);
    let written = written(&ctx);
    for (op, declared) in traits.into_iter().zip(written) {
        let DeclaredTrait {
            declaration,
            requirements,
            ..
        } = &declared;
        let form = TraitForm::of(&ctx, &declared).unwrap();
        assert_eq!(&form.types(&ctx, declaration).unwrap(), requirements);
        let made = import_trait(&mut ctx, &mut Legaliser::default(), &declared).unwrap();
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
    let child = DeclaredTrait {
        declaration: TraitDeclaration {
            name: "V".to_string(),
            module: String::new(),
            linear_type_error_msg: None,
            refines: vec!["U".to_string(), "T".to_string()],
            requirements: Vec::new(),
        },
        param_list: TraitDeclaration::self_list(&ctx, "V").finish(&ctx),
        requirements: Vec::new(),
    };
    let op = import_trait(&mut ctx, &mut Legaliser::default(), &child).unwrap();
    assert!(op.requirement(&ctx, &get.symbol).is_none());
    op.get_operation()
        .insert_at_back(module.get_body(&ctx, 0), &ctx);

    let symbols = KgenModule::of(&ctx, module).unwrap();
    let signature = |trait_name: &str, requirement: &str| {
        symbols
            .witness_signature(&ctx, trait_name, requirement)
            .unwrap()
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
