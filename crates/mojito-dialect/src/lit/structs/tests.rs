//! A struct declaration crosses from the checker's form into its op, and
//! a declaration whose tables no op holds is refused. What each op accepts
//! and refuses is a case under `tests/dialect_verifier/{lit,kgen}/`.

use std::collections::HashMap;

use pliron::builtin::ops::ModuleOp;
use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};

use super::*;
use crate::declaration::{
    ExplicitDestroyObligation, StructConformance, StructMember, WitnessTable,
};
use crate::kgen::param_list::Parameter;
use crate::kgen::pog::{ConstraintKey, ConstraintPayload, always};
use crate::named_types;
use crate::print::tests::verifier_case;
use crate::rewriter::nested_ops;
use crate::samples::{binder, list, read};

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

/// The declaration the first struct of [`declared`] stands for.
fn written(ctx: &Context) -> DeclaredStruct {
    let strings = |names: &[(&str, &str)]| -> Vec<(String, String)> {
        names
            .iter()
            .map(|(left, right)| (left.to_string(), right.to_string()))
            .collect()
    };
    let conformance = |trait_name: &str, conditions| StructConformance {
        trait_name: trait_name.to_string(),
        conditions,
    };
    let table = |trait_name: &str, witnesses: &[(&str, &str)]| WitnessTable {
        trait_name: trait_name.to_string(),
        witnesses: strings(witnesses)
            .into_iter()
            .map(|(requirement, member)| Witness {
                requirement,
                member,
            })
            .collect(),
    };
    let own = |slot, name: &str| PayloadBinder {
        owner: "S.Iter".to_string(),
        slot,
        name: name.to_string(),
    };
    let [int, bool] = [named_types::int(ctx), named_types::bool(ctx)];
    let n = read(ctx, &binder("S", 0, "n"), int);
    let list = |owner, name| {
        let parameter = Parameter::of_value(&binder(owner, 0, name), int);
        list(ctx, [parameter]).finish(ctx)
    };
    let holds = always(ctx);
    let never = ConstraintKey::new(ctx, ConstraintPayload::Bool(false));
    let not_never = ConstraintKey::new(ctx, ConstraintPayload::Not(never));
    let declaration = StructDeclaration {
        name: "S".to_string(),
        module: "probe".to_string(),
        explicit_destructors: HashMap::from([
            ("close".to_string(), true),
            ("abandon".to_string(), false),
        ]),
        provided_defaults: vec![("write_to".to_string(), 2)],
        explicit_destroy: Some(ExplicitDestroyObligation {
            message: "close it".to_string(),
            declared: true,
            fields: strings(&[("inner", "T"), ("other", "U")])
                .into_iter()
                .collect(),
        }),
        register_passable: true,
        transparent_wrapper: true,
        members: strings(&[("__del__", "S.__del__"), ("copy", "S.copy")])
            .into_iter()
            .map(|(member, symbol)| StructMember { member, symbol })
            .collect(),
        witness_tables: vec![
            table("Copyable", &[("Copyable.copy", "S.copy")]),
            table("Empty", &[]),
            table("Writable", &[("Writable.write_to", "S.write_to")]),
        ],
    };
    let types = StructTypes {
        param_list: list("S", "n"),
        fields: vec![("x".to_string(), int), ("y".to_string(), bool)],
        associated: vec![("Element".to_string(), int)],
        parameterized: vec![PayloadAssociatedType {
            name: "Iter".to_string(),
            params: vec![
                PayloadAssociatedParameter::Value(own(0, "mut")),
                PayloadAssociatedParameter::Origin(own(1, "o")),
                PayloadAssociatedParameter::Type(own(2, "T")),
            ],
            template: bool,
        }],
        conformances: vec![
            conformance("Copyable", vec![holds]),
            conformance("Movable", vec![not_never, holds]),
        ],
        declared: vec![
            conformance("Writable", vec![holds]),
            conformance("Copyable", Vec::new()),
        ],
        associated_values: vec![("K".to_string(), n)],
        parameterized_values: vec![PayloadAssociatedValue {
            name: "get".to_string(),
            params: list("S.get", "idx"),
            body: n,
        }],
    };
    DeclaredStruct { declaration, types }
}

/// The refusal of [`written`] as `edit` leaves it.
fn refusal(edit: impl FnOnce(&mut StructDeclaration)) -> String {
    let (mut ctx, _, _) = declared();
    let mut declared = written(&ctx);
    edit(&mut declared.declaration);
    match import_struct(&mut ctx, &mut Legaliser::default(), &declared) {
        Ok(_) => panic!("`{}` is refused", declared.declaration.name),
        Err(error) => error.err.to_string(),
    }
}

/// Each declaration crosses into its op: a conformance's witness table joins
/// its row, and a table with no row follows them.
#[test]
fn a_declaration_crosses_with_every_field() {
    let (mut ctx, _module, structs) = declared();
    let mut plain = written(&ctx);
    plain.declaration = StructDeclaration {
        name: "P".to_string(),
        explicit_destroy: None,
        register_passable: false,
        transparent_wrapper: false,
        ..plain.declaration
    };
    assert_eq!(structs.len(), 2);
    let whole = written(&ctx);
    for (structure, declared) in structs.into_iter().zip([whole, plain]) {
        assert_eq!(
            StructForm::of(&ctx, &declared).unwrap().types(&ctx),
            declared.types
        );
        let made = import_struct(&mut ctx, &mut Legaliser::default(), &declared).unwrap();
        assert_eq!(
            operation_hash(&ctx, made.get_operation(), &IGNORE_LOC_NAMES),
            operation_hash(&ctx, structure.get_operation(), &IGNORE_LOC_NAMES),
            "`{}`",
            declared.declaration.name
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
    let whole = written(&ctx);
    let closed = named_types::int(&ctx);
    let fields = vec![closed; whole.types.fields.len()];
    let DeclaredStruct {
        declaration: whole,
        types: whole_types,
    } = whole;
    for verdict in [Some(true), Some(false), None] {
        let decided = |rows: &[StructConformance]| -> Vec<StructConformance> {
            rows.iter()
                .filter_map(|row| {
                    let holds = verdict?;
                    Some(StructConformance {
                        trait_name: row.trait_name.clone(),
                        conditions: holds.then(|| always(&ctx)).into_iter().collect(),
                    })
                })
                .collect()
        };
        let mut declaration = StructDeclaration {
            name: "S$mono$TInt".to_string(),
            members: Vec::new(),
            witness_tables: Vec::new(),
            ..whole.clone()
        };
        let types = StructTypes {
            fields: (whole_types.fields.iter())
                .map(|(name, _)| (name.clone(), closed))
                .collect(),
            conformances: decided(&whole_types.conformances),
            declared: decided(&whole_types.declared),
            ..StructTypes::empty(&ctx)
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
        let declared = DeclaredStruct { declaration, types };
        let expected = import_struct(&mut ctx, &mut Legaliser::default(), &declared).unwrap();
        assert_eq!(
            operation_hash(&ctx, made.get_operation(), &IGNORE_LOC_NAMES),
            operation_hash(&ctx, expected.get_operation(), &IGNORE_LOC_NAMES)
        );
        made.retain_members(&ctx, |symbol| symbol == "S.a$1");
        assert_eq!(made.members(&ctx), [("a".to_string(), "S.a$1".to_string())]);
    }
}

/// A lifecycle member read from the op is the one its declaration has.
#[test]
fn a_member_read_from_the_op() {
    let (ctx, _module, structs) = declared();
    for StructMember { member, symbol } in written(&ctx).declaration.members {
        assert_eq!(structs[0].member(&ctx, &member), Some(symbol));
    }
    assert_eq!(structs[0].member(&ctx, "__deinit__"), None);
}

/// A witness read from the op is the one its declaration records, and a requirement no table records has none.
#[test]
fn a_witness_read_from_the_op() {
    let (ctx, _module, structs) = declared();
    let tables = written(&ctx).declaration.witness_tables;
    for witness in tables.iter().flat_map(|table| &table.witnesses) {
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
    let mut declared = written(&ctx);
    let declaration = &mut declared.declaration;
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
    let made = import_struct(&mut ctx, &mut Legaliser::default(), &declared).unwrap();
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
