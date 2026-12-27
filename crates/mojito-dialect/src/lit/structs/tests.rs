//! A struct declaration crosses between the checker's form and its op, and
//! a declaration whose tables no op holds is refused. What each op accepts
//! and refuses is a case under `tests/dialect_verifier/{lit,kgen}/`.

use std::collections::HashMap;

use pliron::builtin::ops::ModuleOp;
use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};

use mojito_types::types::{GenericConstraint, Ty};

use super::*;
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;

/// The struct declarations of the clean case `lit/struct_decl`: one of
/// every field, and one memory-only without an explicit-destroy obligation.
fn declared() -> (Context, ModuleOp, Vec<StructDeclOp>) {
    let (ctx, module) = verifier_case("lit/struct_decl");
    let structs = nested_ops(&ctx, module.get_operation())
        .into_iter()
        .filter_map(|op| Operation::get_op::<StructDeclOp>(op, &ctx))
        .collect();
    (ctx, module, structs)
}

/// The refusal of the first declaration of [`declared`] as `edit` leaves it.
fn refusal(edit: impl FnOnce(&mut StructDeclaration)) -> String {
    let (mut ctx, _, structs) = declared();
    let mut declaration = export_struct(&ctx, &ExportContext::default(), structs[0]).unwrap();
    edit(&mut declaration);
    match import_struct(&mut ctx, &mut Legaliser::default(), &declaration) {
        Ok(_) => panic!("`{}` is refused", declaration.name),
        Err(error) => error.err.to_string(),
    }
}

/// Each declaration crosses back into the op it was read from: a
/// conformance's witness table joins its row, and a table with no row
/// follows them.
#[test]
fn a_declaration_crosses_with_every_field() {
    let (mut ctx, _module, structs) = declared();
    assert_eq!(structs.len(), 2);
    for structure in structs {
        let declaration = export_struct(&ctx, &ExportContext::default(), structure).unwrap();
        let made = import_struct(&mut ctx, &mut Legaliser::default(), &declaration).unwrap();
        assert_eq!(
            operation_hash(&ctx, made.get_operation(), &IGNORE_LOC_NAMES),
            operation_hash(&ctx, structure.get_operation(), &IGNORE_LOC_NAMES),
            "`{}`",
            declaration.name
        );
    }
}

/// The instance of a struct is the op its closed declaration crosses into: its
/// fields closed, its parameters and its members gone, and each conformance
/// decided, or left out where it is not.
#[test]
fn an_instance_is_the_op_of_its_closed_declaration() {
    let (mut ctx, _module, structs) = declared();
    let template = structs[0];
    let params = ExportContext::default();
    let whole = export_struct(&ctx, &params, template).unwrap();
    assert!(!whole.param_decls.is_empty() && !whole.members.is_empty());
    assert!(!whole.associated_types.is_empty() && !whole.witness_tables.is_empty());
    let closed = import_type(&ctx, &Ty::int()).unwrap();
    let fields = vec![closed; whole.fields.len()];
    for verdict in [Some(true), Some(false), None] {
        let decided = |rows: &[StructConformance]| -> Vec<StructConformance> {
            rows.iter()
                .filter_map(|row| {
                    let holds = verdict?;
                    Some(StructConformance {
                        trait_name: row.trait_name.clone(),
                        conditions: holds
                            .then_some(GenericConstraint::Bool(true))
                            .into_iter()
                            .collect(),
                    })
                })
                .collect()
        };
        let mut declaration = StructDeclaration {
            name: "S$mono$TInt".to_string(),
            fields: whole
                .fields
                .iter()
                .map(|(name, _)| (name.clone(), Ty::int()))
                .collect(),
            param_decls: Vec::new(),
            conformances: decided(&whole.conformances),
            declared: decided(&whole.declared),
            associated_types: Vec::new(),
            parameterized_associated_types: Vec::new(),
            associated_values: Vec::new(),
            parameterized_associated_values: Vec::new(),
            members: Vec::new(),
            witness_tables: Vec::new(),
            ..whole.clone()
        };
        let made = template
            .instantiate(&mut ctx, &declaration.name, &fields, &|_, _| verdict)
            .unwrap();
        for (member, symbol) in [("b", "S.b"), ("a", "S.a$2"), ("a", "S.a$1"), ("b", "S.b")] {
            declaration.record_member(member, symbol);
            made.record_member(&ctx, member, symbol);
        }
        let name = Legaliser::default().legalise(&declaration.name);
        made.set_symbol_name(&mut ctx, name);
        let expected = import_struct(&mut ctx, &mut Legaliser::default(), &declaration).unwrap();
        assert_eq!(
            operation_hash(&ctx, made.get_operation(), &IGNORE_LOC_NAMES),
            operation_hash(&ctx, expected.get_operation(), &IGNORE_LOC_NAMES)
        );
        made.retain_members(&ctx, |symbol| symbol == "S.a$1");
        assert_eq!(made.members(&ctx), [("a".to_string(), "S.a$1".to_string())]);
    }
}

/// What a value of the type needs exports as the whole declaration has it,
/// and nothing else does.
#[test]
fn a_struct_s_type_exports_without_its_members() {
    let (ctx, _module, structs) = declared();
    let params = ExportContext::default();
    let whole = export_struct(&ctx, &params, structs[0]).unwrap();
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
    let exported = export_struct_type(&ctx, &params, structs[0]).unwrap();
    assert_eq!(format!("{exported:?}"), format!("{held:?}"));
}

/// A lifecycle member and the parameters read from the op alone are the
/// ones its whole declaration has.
#[test]
fn a_member_and_the_parameters_read_from_the_op() {
    let (ctx, _module, structs) = declared();
    let params = ExportContext::default();
    let whole = export_struct(&ctx, &params, structs[0]).unwrap();
    assert!(!whole.members.is_empty() && !whole.param_decls.is_empty());
    for entry in &whole.members {
        assert_eq!(
            structs[0].member(&ctx, &entry.member).as_deref(),
            whole.member(&entry.member)
        );
    }
    assert_eq!(structs[0].member(&ctx, "__deinit__"), None);
    let read = structs[0].param_decls(&ctx, &params).unwrap();
    assert_eq!(format!("{read:?}"), format!("{:?}", whole.param_decls));
}

/// A witness read from the op alone is the one its whole declaration
/// records, and a requirement no table records has none.
#[test]
fn a_witness_read_from_the_op() {
    let (ctx, _module, structs) = declared();
    let whole = export_struct(&ctx, &ExportContext::default(), structs[0]).unwrap();
    let recorded: Vec<_> = whole
        .witness_tables
        .iter()
        .flat_map(|table| &table.witnesses)
        .collect();
    assert!(!recorded.is_empty());
    for witness in recorded {
        assert_eq!(
            structs[0].witness(&ctx, &witness.requirement).as_deref(),
            Some(witness.member.as_str())
        );
    }
    assert_eq!(structs[0].witness(&ctx, "Writable.copy"), None);
}

/// A struct's `__call__` witness is the one its `def(...)` conformance
/// records, whatever its signature spells; a struct declaring none has none.
#[test]
fn a_callable_witness_read_from_the_op() {
    let (mut ctx, _module, structs) = declared();
    assert_eq!(structs[0].callable_witness(&ctx), None);
    let mut declaration = export_struct(&ctx, &ExportContext::default(), structs[0]).unwrap();
    declaration.witness_tables.push(WitnessTable {
        trait_name: "def(Int) -> Int".to_string(),
        witnesses: vec![Witness {
            requirement: "__trait_dispatch.__call__$ov$Int".to_string(),
            member: "S.__call__$ov$Int".to_string(),
        }],
    });
    declaration
        .witness_tables
        .sort_by(|a, b| a.trait_name.cmp(&b.trait_name));
    let made = import_struct(&mut ctx, &mut Legaliser::default(), &declaration).unwrap();
    assert_eq!(
        made.callable_witness(&ctx).as_deref(),
        Some("S.__call__$ov$Int")
    );
}

#[test]
fn unsorted_tables_are_refused() {
    let message = refusal(|declaration| declaration.witness_tables.reverse());
    assert!(message.contains("sorted strictly"), "{message}");
}

#[test]
fn an_empty_table_beside_an_answer_is_refused() {
    let message = refusal(|declaration| declaration.witness_tables[0].witnesses.clear());
    assert!(message.contains("empty witness table"), "{message}");
}

mod associated_type;
