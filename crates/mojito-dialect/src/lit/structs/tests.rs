use std::collections::HashMap;

use mojito_checked::checked::StructConformance;
use mojito_checked::declaration::{
    AssociatedParameter, ExplicitDestroyObligation, ParameterizedAssociatedType,
    ParameterizedAssociatedValue, StructDeclaration, StructMember, Witness, WitnessTable,
};
use mojito_checked::declarations::Declarations;
use mojito_mir::mir::MirProgram;
use mojito_mir::mir::text::disassemble;
use mojito_types::origin::OriginParamId;
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
use mojito_types::types::{GenericConstraint, ParamDecl, Ty};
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
use crate::types::ExportContext;

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

fn value_decl(owner: &str, slot: usize, name: &str) -> ParamDecl {
    ParamDecl::Value {
        id: ParamId::new(owner, slot),
        name: name.to_string(),
        ty: Ty::int(),
        default: None,
        callable_default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    }
}

fn binder(owner: &str, slot: usize, name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(owner, slot),
        name: name.into(),
    }
}

fn row(trait_name: &str, conditions: Vec<GenericConstraint>) -> StructConformance {
    StructConformance {
        trait_name: trait_name.to_string(),
        conditions,
    }
}

fn table(trait_name: &str, witnesses: &[(&str, &str)]) -> WitnessTable {
    WitnessTable {
        trait_name: trait_name.to_string(),
        witnesses: witnesses
            .iter()
            .map(|(requirement, member)| Witness {
                requirement: (*requirement).to_string(),
                member: (*member).to_string(),
            })
            .collect(),
    }
}

/// A struct declaration holding every field MIR keeps.
fn declaration() -> StructDeclaration {
    let params = ParamContext::detached();
    let n = params.register(ParamId::new("S", 0), "n", MetaTy::int());
    let always = GenericConstraint::Bool(true);
    StructDeclaration {
        name: "S".to_string(),
        module: "probe".to_string(),
        fields: vec![("x".to_string(), Ty::int()), ("y".to_string(), Ty::bool())],
        param_decls: vec![value_decl("S", 0, "n")],
        explicit_destructors: HashMap::from([
            ("close".to_string(), true),
            ("abandon".to_string(), false),
        ]),
        provided_defaults: vec![("write_to".to_string(), 2)],
        explicit_destroy: Some(ExplicitDestroyObligation {
            message: "close it".to_string(),
            declared: true,
            fields: HashMap::from([
                ("inner".to_string(), "T".to_string()),
                ("other".to_string(), "U".to_string()),
            ]),
        }),
        conformances: vec![
            row("Copyable", vec![always.clone()]),
            row(
                "Movable",
                vec![
                    GenericConstraint::Not(Box::new(GenericConstraint::Bool(false))),
                    always.clone(),
                ],
            ),
        ],
        declared: vec![row("Writable", vec![always]), row("Copyable", Vec::new())],
        register_passable: true,
        transparent_wrapper: true,
        associated_types: vec![("Element".to_string(), Ty::int())],
        parameterized_associated_types: vec![ParameterizedAssociatedType {
            name: "Iter".to_string(),
            params: vec![
                AssociatedParameter::Value(binder("S.Iter", 0, "mut")),
                AssociatedParameter::Origin(OriginParamId(3)),
                AssociatedParameter::Type(binder("S.Iter", 2, "T")),
            ],
            template: Ty::bool(),
        }],
        associated_values: vec![("K".to_string(), n.clone())],
        parameterized_associated_values: vec![ParameterizedAssociatedValue {
            name: "get".to_string(),
            params: vec![value_decl("S.get", 0, "idx")],
            body: n,
        }],
        members: vec![
            StructMember {
                member: "__del__".to_string(),
                symbol: "S.__del__".to_string(),
            },
            StructMember {
                member: "copy".to_string(),
                symbol: "S.copy".to_string(),
            },
        ],
        witness_tables: vec![
            table("Copyable", &[("Copyable.copy", "S.copy")]),
            table("Empty", &[]),
            table("Writable", &[("Writable.write_to", "S.write_to")]),
        ],
    }
}

fn program(structs: Vec<StructDeclaration>) -> MirProgram {
    MirProgram {
        functions: Vec::new(),
        declarations: Declarations {
            structs,
            ..Declarations::default()
        },
        invariant_errors: Vec::new(),
    }
}

fn import(ctx: &mut Context, structs: Vec<StructDeclaration>) -> Result<ModuleOp> {
    import_program(ctx, &program(structs), &|_| None)
}

/// The module holding [`declaration`] and a plain struct, and the first
/// struct's op.
fn imported(ctx: &mut Context) -> (ModuleOp, StructDeclOp) {
    let mut plain = declaration();
    plain.name = "P".to_string();
    plain.explicit_destroy = None;
    plain.transparent_wrapper = false;
    plain.register_passable = false;
    let module = import(ctx, vec![declaration(), plain]).unwrap();
    let first = module.get_body(ctx, 0).deref(ctx).iter(ctx).next().unwrap();
    (
        module,
        Operation::get_op::<StructDeclOp>(first, ctx).unwrap(),
    )
}

fn message(ctx: &Context, op: Ptr<Operation>) -> String {
    verify_operation(op, ctx).unwrap_err().err.to_string()
}

fn first_of<T: Op>(ctx: &Context, structure: StructDeclOp) -> T {
    let op = structure
        .body(ctx)
        .deref(ctx)
        .iter(ctx)
        .find(|op| Operation::is_op::<T>(*op, ctx))
        .unwrap();
    Operation::get_op::<T>(op, ctx).unwrap()
}

#[test]
fn a_struct_declaration_round_trips_prints_and_parses() {
    let mut ctx = context();
    let (module, _) = imported(&mut ctx);
    verify_operation(module.get_operation(), &ctx).unwrap();
    let mut plain = declaration();
    plain.name = "P".to_string();
    plain.explicit_destroy = None;
    plain.transparent_wrapper = false;
    plain.register_passable = false;
    let input = program(vec![declaration(), plain]);
    let exported = export_program(&ctx, &ExportContext::default(), module, &|_| None).unwrap();
    assert_eq!(
        disassemble(&exported).unwrap(),
        disassemble(&input).unwrap()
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

/// What a value of the type needs exports as the whole declaration has it,
/// and nothing else does.
#[test]
fn a_struct_s_type_exports_without_its_members() {
    let mut ctx = context();
    let (_, structure) = imported(&mut ctx);
    let params = ExportContext::default();
    let whole = export_struct(&ctx, &params, structure).unwrap();
    let held = StructDeclaration {
        module: String::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        associated_types: Vec::new(),
        parameterized_associated_types: Vec::new(),
        associated_values: Vec::new(),
        parameterized_associated_values: Vec::new(),
        witness_tables: Vec::new(),
        ..whole
    };
    let exported = export_struct_type(&ctx, &params, structure).unwrap();
    assert_eq!(format!("{exported:?}"), format!("{held:?}"));
}

#[test]
fn tables_merge_by_trait() {
    let mut ctx = context();
    let (_, structure) = imported(&mut ctx);
    let tables: Vec<_> = structure
        .body(&ctx)
        .deref(&ctx)
        .iter(&ctx)
        .filter_map(|op| Operation::get_op::<ConformanceOp>(op, &ctx))
        .map(|table| {
            (
                table.trait_name(&ctx).unwrap(),
                table.conditions(&ctx).is_some(),
                table.witnesses(&ctx).len(),
            )
        })
        .collect();
    assert_eq!(
        tables,
        [
            ("Copyable".to_string(), true, 1),
            ("Movable".to_string(), true, 0),
            ("Empty".to_string(), false, 0),
            ("Writable".to_string(), false, 1),
        ]
    );
}

#[test]
fn unsorted_tables_are_refused() {
    let mut ctx = context();
    let mut unsorted = declaration();
    unsorted.witness_tables.reverse();
    let Err(error) = import(&mut ctx, vec![unsorted]) else {
        panic!("unsorted witness tables are refused");
    };
    assert!(
        error.err.to_string().contains("sorted strictly"),
        "{}",
        error.err
    );
}

#[test]
fn an_empty_table_beside_an_answer_is_refused() {
    let mut ctx = context();
    let mut shared = declaration();
    shared.witness_tables[0].witnesses.clear();
    let Err(error) = import(&mut ctx, vec![shared]) else {
        panic!("an empty table beside an answer is refused");
    };
    assert!(
        error.err.to_string().contains("empty witness table"),
        "{}",
        error.err
    );
}

#[test]
fn a_struct_outside_a_module_is_refused() {
    let mut ctx = context();
    let (_, structure) = imported(&mut ctx);
    structure.get_operation().unlink(&ctx);
    assert!(message(&ctx, structure.get_operation()).contains("`builtin.module`"));
}

#[test]
fn a_struct_without_its_slots_is_refused() {
    for (key, expected) in [
        (&ATTR_KEY_MOJITO_STRUCT_DECL, "mojito.struct_decl"),
        (&ATTR_KEY_CANONICAL_TRAIT, "canonicalTrait"),
        (&ATTR_KEY_PARAMS, "params"),
        (&ATTR_KEY_CONVENTION, "convention"),
        (&ATTR_KEY_LINEAR_TYPE_ERROR_MSG, "explicit-destroy facts"),
    ] {
        let mut ctx = context();
        let (module, structure) = imported(&mut ctx);
        structure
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
fn a_struct_holding_another_op_is_refused() {
    let mut ctx = context();
    let (module, structure) = imported(&mut ctx);
    let witness = WitnessOp::new(&mut ctx, "r", "m");
    witness
        .get_operation()
        .insert_at_back(structure.body(&ctx), &ctx);
    assert!(verify_operation(module.get_operation(), &ctx).is_err());
    let own = structure.verify(&ctx).unwrap_err().err.to_string();
    assert!(own.contains("alone"), "{own}");
}

#[test]
fn a_field_needs_a_struct_and_a_type() {
    let mut ctx = context();
    let (module, structure) = imported(&mut ctx);
    let field = first_of::<StructFieldOp>(&ctx, structure);
    field
        .get_operation()
        .deref_mut(&ctx)
        .attributes
        .0
        .remove(&ATTR_KEY_TYPE);
    assert!(message(&ctx, module.get_operation()).contains("a name and a type"));
    let mut ctx = context();
    let int = import_type(&ctx, &Ty::int()).unwrap();
    let field = StructFieldOp::new(&mut ctx, "x", int);
    assert!(message(&ctx, field.get_operation()).contains("sits in a struct"));
}

#[test]
fn an_alias_value_of_another_type_is_refused() {
    let mut ctx = context();
    let (module, structure) = imported(&mut ctx);
    let alias = first_of::<AliasDeclOp>(&ctx, structure);
    let int = import_type(&ctx, &Ty::int()).unwrap();
    let mut decl = alias.param_decl(&ctx).unwrap();
    decl.ty = int;
    alias
        .get_operation()
        .deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_PARAM_DECL.clone(), decl);
    assert!(message(&ctx, module.get_operation()).contains("of its declared type"));
}

#[test]
fn a_table_holding_another_op_or_no_trait_is_refused() {
    let mut ctx = context();
    let (module, structure) = imported(&mut ctx);
    let table = first_of::<ConformanceOp>(&ctx, structure);
    let int = import_type(&ctx, &Ty::int()).unwrap();
    StructFieldOp::new(&mut ctx, "x", int)
        .get_operation()
        .insert_at_back(table.get_body(&ctx, 0), &ctx);
    let message_text = message(&ctx, module.get_operation());
    assert!(message_text.contains("sits in a struct"), "{message_text}");
    let mut ctx = context();
    let (module, structure) = imported(&mut ctx);
    let table = first_of::<ConformanceOp>(&ctx, structure);
    table.get_operation().deref_mut(&ctx).attributes.set(
        crate::kgen::conformance::ATTR_KEY_TRAIT_SYMBOL.clone(),
        TypeAttr::new(int_of(&ctx)),
    );
    assert!(message(&ctx, module.get_operation()).contains("names its trait"));
}

#[test]
fn a_witness_needs_a_table_and_its_entry() {
    let mut ctx = context();
    let witness = WitnessOp::new(&mut ctx, "r", "m");
    assert!(message(&ctx, witness.get_operation()).contains("sits in a `kgen.conformance`"));
    let mut ctx = context();
    let (module, structure) = imported(&mut ctx);
    let table = first_of::<ConformanceOp>(&ctx, structure);
    let witness = table.witnesses(&ctx)[0];
    witness
        .get_operation()
        .deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_VALUE.clone(), TypeAttr::new(int_of(&ctx)));
    assert!(message(&ctx, module.get_operation()).contains("its requirement and its member"));
}

fn int_of(ctx: &Context) -> TypeHandle {
    import_type(ctx, &Ty::int()).unwrap()
}
