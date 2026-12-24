use mojito_ast::ast::ArgConvention;
use mojito_checked::checked::CheckedConst;
use mojito_checked::declaration::{TraitDeclaration, TraitRequirement};
use mojito_checked::declarations::Declarations;
use mojito_mir::mir::MirProgram;
use mojito_mir::mir::text::disassemble;
use mojito_types::param_expr::ParamId;
use mojito_types::types::{ParamDecl, Ty};
use pliron::builtin::attributes::TypeAttr;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};
use pliron::irfmt::parsers::spaced;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::parsable::parse_from_str;
use pliron::printable::Printable;

use super::*;
use crate::export::export_program;
use crate::import::import_program;
use crate::kgen::ops::ATTR_KEY_FUNCTION_TYPE;
use crate::types::{ExportContext, import_type};

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

/// A requirement `name` taking `params`, each with its convention and
/// whether a call must pass it.
fn requirement(name: &str, overload: &str, params: &[(&str, bool)]) -> TraitRequirement {
    let count = params.len();
    TraitRequirement {
        name: name.to_string(),
        arity: count,
        dispatch: format!("__trait_dispatch.{name}{overload}"),
        param_names: params.iter().map(|(name, _)| (*name).to_string()).collect(),
        param_types: vec![Ty::int(); count],
        defaults: vec![None; count],
        param_conventions: vec![None; count],
        variadic_index: None,
        required: params.iter().map(|(_, required)| *required).collect(),
        positional_only: None,
        keyword_only: None,
        variadic: None,
        kw_variadic: None,
        variadic_convention: None,
        receiver_convention: None,
        param_decls: Vec::new(),
        return_type: Ty::self_type(),
    }
}

/// A trait declaration holding every field MIR keeps: a parent, overloads
/// sharing a name, a default value and an optional parameter whose value
/// a body declares, a `mut` receiver, a convention, a collector, and a
/// requirement's own parameter.
fn declaration() -> TraitDeclaration {
    let mut defaulted = requirement("get", "$ov$Int", &[("at", true), ("fill", false)]);
    defaulted.defaults[1] = Some(CheckedConst::Int(3i64.into()));
    defaulted.receiver_convention = Some(ArgConvention::Mut);
    defaulted.param_conventions[0] = Some(ArgConvention::Var);
    let mut bodied = requirement("get", "", &[("fill", false)]);
    bodied.arity = 0;
    let mut collecting = requirement("each", "", &[("first", true)]);
    collecting.variadic = Some(Ty::int());
    collecting.variadic_index = Some(1);
    collecting.keyword_only = Some(1);
    collecting.param_decls = vec![ParamDecl::Value {
        id: ParamId::new("__trait_dispatch.each", 0),
        name: "n".to_string(),
        ty: Ty::int(),
        default: None,
        callable_default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    }];
    TraitDeclaration {
        name: "T".to_string(),
        param_decls: vec![TraitDeclaration::self_binder("T")],
        refines: vec!["Movable".to_string(), "Copyable".to_string()],
        requirements: vec![defaulted, bodied, collecting],
    }
}

fn program(traits: Vec<TraitDeclaration>) -> MirProgram {
    MirProgram {
        functions: Vec::new(),
        declarations: Declarations {
            traits,
            ..Declarations::default()
        },
        invariant_errors: Vec::new(),
    }
}

/// The module holding [`declaration`] and a trait without requirements,
/// and the first trait's op.
fn imported(ctx: &mut Context) -> (ModuleOp, TraitDeclOp) {
    let module = import_program(ctx, &program(traits()), &|_| None).unwrap();
    let first = module.get_body(ctx, 0).deref(ctx).iter(ctx).next().unwrap();
    (
        module,
        Operation::get_op::<TraitDeclOp>(first, ctx).unwrap(),
    )
}

fn traits() -> Vec<TraitDeclaration> {
    let empty = TraitDeclaration {
        name: "U".to_string(),
        param_decls: vec![TraitDeclaration::self_binder("U")],
        refines: Vec::new(),
        requirements: Vec::new(),
    };
    vec![declaration(), empty]
}

fn message(ctx: &Context, op: Ptr<Operation>) -> String {
    verify_operation(op, ctx).unwrap_err().err.to_string()
}

fn first_fn(ctx: &Context, declaration: TraitDeclOp) -> FnOp {
    let op = declaration.body(ctx).deref(ctx).iter(ctx).next().unwrap();
    Operation::get_op::<FnOp>(op, ctx).unwrap()
}

#[test]
fn a_trait_declaration_round_trips_prints_and_parses() {
    let mut ctx = context();
    let (module, _) = imported(&mut ctx);
    verify_operation(module.get_operation(), &ctx).unwrap();
    let exported = export_program(&ctx, &ExportContext::default(), module, &|_| None).unwrap();
    assert_eq!(exported.declarations.traits, traits());
    assert_eq!(
        disassemble(&exported).unwrap(),
        disassemble(&program(traits())).unwrap()
    );
    let printed = module.get_operation().disp(&ctx).to_string();
    let mut other = context();
    let parsed =
        parse_from_str(spaced(Operation::top_level_parser()), &mut other, &printed).unwrap();
    verify_operation(parsed, &other).unwrap();
    assert_eq!(
        operation_hash(&other, parsed, &IGNORE_LOC_NAMES),
        operation_hash(&ctx, module.get_operation(), &IGNORE_LOC_NAMES)
    );
}

#[test]
fn a_requirement_is_a_method_named_by_its_dispatch_symbol() {
    let mut ctx = context();
    let (_, declaration) = imported(&mut ctx);
    let function = first_fn(&ctx, declaration);
    assert_eq!(function.source_name(&ctx).as_deref(), Some("get"));
    let signature = Signature::of(&ctx, function.get_operation()).unwrap();
    assert_eq!(signature.symbol, "__trait_dispatch.get$ov$Int");
    assert_eq!(function.extra(&ctx), Some(TraitFnAttr { arity: 2 }));
    assert_eq!(
        function_inputs(&ctx, function_type(&ctx, function.get_operation()).unwrap()).len(),
        3,
        "the receiver and two parameters"
    );
}

#[test]
fn a_trait_outside_a_module_is_refused() {
    let mut ctx = context();
    let (_, declaration) = imported(&mut ctx);
    declaration.get_operation().unlink(&ctx);
    assert!(message(&ctx, declaration.get_operation()).contains("`builtin.module`"));
}

#[test]
fn a_trait_without_its_slots_is_refused() {
    for (key, expected) in [
        (&ATTR_KEY_MOJITO_SYMBOL, "MIR symbol"),
        (&ATTR_KEY_PARAMS, "params"),
        (&ATTR_KEY_IMMEDIATE_PARENTS, "immediateParents"),
    ] {
        let mut ctx = context();
        let (module, declaration) = imported(&mut ctx);
        declaration
            .get_operation()
            .deref_mut(&ctx)
            .attributes
            .0
            .remove(key);
        let message = message(&ctx, module.get_operation());
        assert!(message.contains(expected), "{key}: {message}");
    }
}

#[test]
fn a_trait_holding_another_op_is_refused() {
    let mut ctx = context();
    let (_, declaration) = imported(&mut ctx);
    new_op::<UnreachableOp>(&mut ctx, Vec::new(), Vec::new(), 0)
        .get_operation()
        .insert_at_back(declaration.body(&ctx), &ctx);
    let own = declaration.verify(&ctx).unwrap_err().err.to_string();
    assert!(own.contains("alone"), "{own}");
}

#[test]
fn a_requirement_needs_a_trait_and_its_slots() {
    let mut ctx = context();
    let (_, declaration) = imported(&mut ctx);
    let function = first_fn(&ctx, declaration);
    function.get_operation().unlink(&ctx);
    assert!(message(&ctx, function.get_operation()).contains("sits in a `lit.trait_decl`"));
    for key in [&ATTR_KEY_SOURCE_NAME, &ATTR_KEY_MOJITO_TRAIT_FN] {
        let mut ctx = context();
        let (module, declaration) = imported(&mut ctx);
        first_fn(&ctx, declaration)
            .get_operation()
            .deref_mut(&ctx)
            .attributes
            .0
            .remove(key);
        let message = message(&ctx, module.get_operation());
        assert!(message.contains("`sourceName`"), "{key}: {message}");
    }
    let mut ctx = context();
    let (module, declaration) = imported(&mut ctx);
    let int = import_type(&ctx, &Ty::int()).unwrap();
    first_fn(&ctx, declaration)
        .get_operation()
        .deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_FUNCTION_TYPE.clone(), TypeAttr::new(int));
    assert!(message(&ctx, module.get_operation()).contains("signature's values"));
}

#[test]
fn a_requirement_with_a_body_is_refused() {
    let mut ctx = context();
    let (module, declaration) = imported(&mut ctx);
    let function = first_fn(&ctx, declaration);
    new_op::<UnreachableOp>(&mut ctx, Vec::new(), Vec::new(), 0)
        .get_operation()
        .insert_at_front(function.get_body(&ctx, 0), &ctx);
    assert!(verify_operation(module.get_operation(), &ctx).is_err());
    let own = function.verify(&ctx).unwrap_err().err.to_string();
    assert!(own.contains("one `hlcf.unreachable` block"), "{own}");
}

#[test]
fn a_raising_requirement_does_not_export() {
    let mut ctx = context();
    let (module, declaration) = imported(&mut ctx);
    let function = first_fn(&ctx, declaration);
    let mut raising = requirement_declaration(&declaration_requirement());
    raising.raises = true;
    raising.error_ty = Some(Ty::int());
    let (signature, _) = import_declaration(&ctx, &raising).unwrap();
    let values = signature_func(&ctx, signature.func_type_generator)
        .unwrap()
        .values;
    signature.set(&ctx, function.get_operation(), values);
    let error = export_program(&ctx, &ExportContext::default(), module, &|_| None).unwrap_err();
    assert!(
        error.err.to_string().contains("neither raises"),
        "{}",
        error.err
    );
}

fn declaration_requirement() -> TraitRequirement {
    declaration().requirements.remove(0)
}
