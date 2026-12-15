use mojito::SourceSpan;
use mojito::ast::{ArgConvention, Dtype};
use mojito::checked::CheckedConst;
use mojito::literal::{FloatLiteral, IntLiteral};
use mojito::mir::{
    self, Const, MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr,
    MirProgram, MirStructDeclaration, MirTerm, Reg, SpanTable, UseMode,
};
use mojito::types::ParamDecl;
use mojito::types::Ty;
use mojito::types::kgen_simd_ty;
use std::collections::HashMap;

fn identity_program() -> MirProgram {
    let function = MirFunction {
        body: MirBlock {
            instrs: vec![
                MirInstr::UseVar {
                    dest: Reg(0),
                    var: 0,
                    mode: UseMode::Copy,
                    constructor: None,
                }
                .into(),
            ],
            term: MirTerm::Return(Some(Reg(0))),
        },
        n_regs: 1,
        n_vars: 1,
        var_names: vec!["value".into()],
        n_params: 1,
        ref_bindings: std::collections::BTreeSet::new(),
        var_tys: HashMap::from([(0, Ty::int())]),
        error_slot: None,
        entry_regs: Vec::new(),
        spans: SpanTable(HashMap::from([(
            0,
            (
                SourceSpan::new(Some("identity.mojo".into()), (44, 49)),
                Some(0),
            ),
        )])),
        reg_types: HashMap::from([(0, Ty::int())]),
        removed_params: Vec::new(),
        callee_removed_params: Vec::new(),
        callee_removed_args: Vec::new(),
        removed_args: Vec::new(),
        lowered_calls: Vec::new(),
        fresh_splices: Vec::new(),
    };
    MirProgram {
        functions: vec![("identity".into(), function)],
        declarations: MirDeclarations {
            functions: vec![identity_declaration()],
            ..MirDeclarations::default()
        },
        invariant_errors: Vec::new(),
    }
}

fn control_flow_program() -> MirProgram {
    let literal = |dest: u32, storage: u32, value: &str| {
        let literal = value
            .strip_prefix('-')
            .map_or_else(
                || IntLiteral::parse_radix(value, 10),
                |digits| IntLiteral::parse_radix(digits, 10).map(|value| value.neg()),
            )
            .expect("literal");
        vec![
            MirInstr::Const {
                dest: Reg(dest),
                k: Const::IntLiteral(literal),
            },
            MirInstr::MaterializeLiteral {
                dest: Reg(storage),
                value: Reg(dest),
                target: kgen_simd_ty(Dtype::Int, 1),
            },
            MirInstr::MakeStruct {
                dest: Reg(dest + 1),
                fields: vec![Reg(storage)],
            },
        ]
    };
    let function = MirFunction {
        body: MirBlock {
            instrs: vec![
                MirInstr::UseVar {
                    dest: Reg(0),
                    var: 0,
                    mode: UseMode::Copy,
                    constructor: None,
                }
                .into(),
                MirInstr::If {
                    results: vec![Reg(5)],
                    cond: Reg(0),
                    then: Box::new(MirBlock {
                        instrs: mojito_mir::mir::unlocated(literal(1, 6, "7")),
                        term: MirTerm::Yield(vec![Reg(2)]),
                    }),
                    elifs: Vec::new(),
                    else_args: Vec::new(),
                    orelse: Box::new(MirBlock {
                        instrs: mojito_mir::mir::unlocated(literal(3, 7, "-3")),
                        term: MirTerm::Yield(vec![Reg(4)]),
                    }),
                }
                .into(),
            ],
            term: MirTerm::Return(Some(Reg(5))),
        },
        n_regs: 8,
        n_vars: 1,
        var_names: vec!["flag".into()],
        n_params: 1,
        ref_bindings: std::collections::BTreeSet::new(),
        var_tys: HashMap::from([(0, Ty::bool())]),
        error_slot: None,
        entry_regs: Vec::new(),
        spans: SpanTable::default(),
        reg_types: HashMap::from([
            (0, Ty::bool()),
            (1, Ty::int_literal_of(&7.into())),
            (2, Ty::int()),
            (3, Ty::int_literal_of(&(-3).into())),
            (4, Ty::int()),
            (5, Ty::int()),
            (6, kgen_simd_ty(Dtype::Int, 1)),
            (7, kgen_simd_ty(Dtype::Int, 1)),
        ]),
        removed_params: Vec::new(),
        callee_removed_params: Vec::new(),
        callee_removed_args: Vec::new(),
        removed_args: Vec::new(),
        lowered_calls: Vec::new(),
        fresh_splices: Vec::new(),
    };
    MirProgram {
        functions: vec![("choose".into(), function)],
        declarations: MirDeclarations {
            structs: vec![simd_declaration()],
            functions: vec![MirFunctionDeclaration::positional(
                "choose",
                [("flag".to_string(), Ty::bool())],
                Ty::int(),
            )],
            ..MirDeclarations::default()
        },
        invariant_errors: Vec::new(),
    }
}

/// `identity(value: Int) -> Int`.
fn identity_declaration() -> MirFunctionDeclaration {
    MirFunctionDeclaration::positional("identity", [("value".to_string(), Ty::int())], Ty::int())
}

/// The bundled library's `SIMD` declaration, which a `struct.create` of
/// an `Int` names.
fn simd_declaration() -> MirStructDeclaration {
    let artifact = include_bytes!("mir_passes/canonicalize/simd_struct_constant_folds.mir");
    mir::text::parse_artifact(artifact, "simd_struct_constant_folds.mir")
        .expect("parse the SIMD declaration's artifact")
        .program
        .declarations
        .structure("SIMD")
        .cloned()
        .expect("the artifact declares SIMD")
}

fn metadata_program() -> MirProgram {
    let mut program = identity_program();
    program.declarations = MirDeclarations {
        structs: vec![MirStructDeclaration {
            name: "Box".into(),
            module: String::new(),
            fields: vec![("value".into(), Ty::int())],
            param_decls: vec![ParamDecl::Type {
                id: mojito::param_expr::ParamId::new("$test:T", 0),
                name: "T".into(),
                bounds: vec!["Copyable".into()],
                trait_param: None,
                callable_bound: None,
                default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            }],
            explicit_destructors: HashMap::from([("_finish".into(), true)]),
            provided_defaults: Vec::new(),
            explicit_destroy: Some(mojito::declaration::ExplicitDestroyObligation {
                message: "call destroy() first".into(),
                declared: true,
                fields: HashMap::new(),
            }),
            conformances: Vec::new(),
            declared: Vec::new(),
            register_passable: false,
            transparent_wrapper: false,
            associated_types: Vec::new(),
            parameterized_associated_types: Vec::new(),
            associated_values: Vec::new(),
            parameterized_associated_values: Vec::new(),
            witness_tables: Vec::new(),
            members: Vec::new(),
        }],
        functions: vec![
            identity_declaration(),
            MirFunctionDeclaration {
                lowered_name: "scale".into(),
                param_names: vec!["value".into(), "by".into()],
                param_types: vec![Ty::int(), Ty::float64()],
                defaults: vec![
                    None,
                    Some(CheckedConst::Float(
                        FloatLiteral::parse_exact("157/50").unwrap(),
                    )),
                ],
                required: vec![true, false],
                variadic: None,
                variadic_convention: None,
                variadic_index: None,
                kw_variadic: None,
                kw_variadic_convention: None,
                kw_variadic_index: None,
                positional_only: None,
                keyword_only: Some(1),
                param_decls: Vec::new(),
                has_receiver: false,
                receiver_convention: None,
                param_conventions: vec![None, Some(ArgConvention::Imm)],
                ret_ty: Ty::int(),
                returns_reference: false,
                raises: false,
                error_ty: None,
                ref_params: vec![false, false],
                param_writes: vec![false, false],
                reference_binders: Vec::new(),
                availability: Vec::new(),
                enclosing: None,
                region_binders: Vec::new(),
                inline: mojito_checked::declaration::InlineLevel::default(),
                provenance: mojito_checked::declaration::FunctionProvenance::default(),
            },
        ],
        traits: Vec::new(),
        imported: None,
        collectors: mojito::mir::variadics::CollectorParams::default(),
    };
    program
}

#[test]
fn minimal_program_has_a_stable_snapshot() {
    let text = mir::text::disassemble(&identity_program()).expect("disassemble verified MIR");
    expect_test::expect_file!["snapshots/mir/minimal.mir"].assert_eq(&text);
    assert_eq!(text, mir::text::disassemble(&identity_program()).unwrap());
}

#[test]
fn control_flow_and_literals_have_a_stable_snapshot() {
    let text = mir::text::disassemble(&control_flow_program()).expect("disassemble verified MIR");
    expect_test::expect_file!["snapshots/mir/control_flow.mir"].assert_eq(&text);
}

#[test]
fn declaration_metadata_has_a_stable_snapshot() {
    let text = mir::text::disassemble(&metadata_program()).expect("disassemble verified MIR");
    expect_test::expect_file!["snapshots/mir/metadata.mir"].assert_eq(&text);
}

#[test]
fn invalid_program_is_rejected_without_partial_text() {
    let program = MirProgram {
        functions: Vec::new(),
        declarations: MirDeclarations::default(),
        invariant_errors: vec!["lowering lost a checked fact".into()],
    };
    let error = mir::text::disassemble(&program).expect_err("invalid MIR must fail");
    assert_eq!(error.findings(), &["lowering lost a checked fact"]);
    assert!(error.to_string().contains("cannot disassemble MIR"));
}

#[test]
fn output_uses_lf_and_exactly_one_trailing_newline() {
    let text = mir::text::disassemble(&identity_program()).unwrap();
    assert!(!text.contains('\r'));
    assert!(text.ends_with('\n'));
    assert!(!text.ends_with("\n\n"));
}

#[test]
fn map_insertion_order_does_not_change_output() {
    let first = identity_program();
    let mut second = identity_program();
    second.functions[0].1.var_tys = std::iter::once((0, Ty::int())).collect();
    second.functions[0].1.reg_types = std::iter::once((0, Ty::int())).collect();
    assert_eq!(
        mir::text::disassemble(&first).unwrap(),
        mir::text::disassemble(&second).unwrap()
    );
}

#[test]
fn duplicate_function_identity_is_rejected() {
    let mut program = identity_program();
    let duplicate = identity_program().functions.pop().unwrap();
    program.functions.push(duplicate);
    let error = mir::text::disassemble(&program).expect_err("duplicate identity must fail");
    assert!(
        error
            .findings()
            .iter()
            .any(|finding| finding.contains("duplicate MIR function name"))
    );
}
