//! Phase — standalone typed-MIR verification tests.
//!
//! Positive per-fixture coverage lives in `tests/corpus_test.rs` (`verify::*`),
//! which lowers every executable fixture and requires complete register/place
//! typing with no invariant errors, before and after drop elaboration.
//! Negative coverage here (hand-built malformed MIR) pins each verifier check
//! class.

use mojito::check_program;
use mojito::checked::CheckedConst;
use mojito::mir::verify::{verify, verify_function_in};
use mojito::symbol_ref::SymbolRef;
use mojito::types::TyKind;
use std::path::Path;

/// Parse `source` with the bundled library linked and elaborated, since
/// `print`, `Bool`, and `StringLiteral` are its declarations, as upstream's
/// prelude's are.
fn parse(source: &str) -> Result<Vec<mojito::ast::Stmt>, String> {
    let linked = mojito::link_source(source, std::path::Path::new("snippet.mojo"))
        .map_err(|error| format!("{error:?}"))?;
    mojito::elaborate(linked).map_err(|error| format!("{error:?}"))
}

// --- Negative coverage: hand-built malformed MIR per verifier check class ---

use mojito::ast::ArgConvention;
use mojito::mir::{
    Const, ErrorSlot, FuncRef, LoopLabel, MirBlock, MirCase, MirDeclarations, MirFunction,
    MirFunctionDeclaration, MirHandler, MirInstr, MirInteriorOrigin, MirIntrinsicSubscript,
    MirLoan, MirParamArg, MirPlace, MirProgram, MirSubscriptArg, MirTerm, Proj, Raises, Reg,
    SpanTable, TraitDeclaration, TraitRequirement, TryLabel, UseMode,
};
use mojito::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
use mojito::types::DependentType;
use mojito::types::TransferSet;
use mojito::types::{FuncTy, GenericFuncTy};
use mojito::{CtValue, ParamDecl, Ty, TyArg};
use std::collections::HashMap;

fn function(blocks: MirBlock, n_regs: u32, reg_types: &[(u32, Ty)]) -> MirFunction {
    MirFunction {
        body: blocks,
        n_regs,
        n_vars: 2,
        var_names: vec!["x".to_string(), "$try_error0".to_string()],
        n_params: 0,
        ref_bindings: std::collections::BTreeSet::new(),
        var_tys: HashMap::new(),
        error_slot: None,
        entry_regs: Vec::new(),
        spans: SpanTable::default(),
        reg_types: reg_types.iter().cloned().collect(),
        removed_params: Vec::new(),
        callee_removed_params: Vec::new(),
        callee_removed_args: Vec::new(),
        removed_args: Vec::new(),
        fresh_splices: Vec::new(),
    }
}

fn program(f: MirFunction) -> MirProgram {
    MirProgram {
        functions: vec![("test".to_string(), f)],
        declarations: MirDeclarations::default(),
        invariant_errors: Vec::new(),
    }
}

/// [`program`] of `f`, its body `test` declared to take `params`, each
/// under its convention, and return `None`.
fn declared_program(f: MirFunction, params: &[(Ty, Option<ArgConvention>)]) -> MirProgram {
    let mut declaration = MirFunctionDeclaration::positional(
        "test",
        params
            .iter()
            .enumerate()
            .map(|(index, (ty, _))| (format!("p{index}"), ty.clone())),
        Ty::none(),
    );
    declaration.param_conventions = params.iter().map(|(_, convention)| *convention).collect();
    declaration.ref_params = params
        .iter()
        .map(|(_, convention)| ArgConvention::is_reference(*convention))
        .collect();
    let mut program = program(f);
    program.declarations.functions.push(declaration);
    program
}

fn block(instrs: Vec<MirInstr>, term: MirTerm) -> MirBlock {
    MirBlock {
        instrs: mojito_mir::mir::unlocated(instrs),
        term,
    }
}

fn expect_finding(prog: &MirProgram, needle: &str) {
    let errors = verify(prog);
    assert!(
        errors.iter().any(|error| error.contains(needle)),
        "expected a finding containing '{needle}', got {errors:?}"
    );
}

fn lower_source(source: &str) -> MirProgram {
    let checked = check_program(&parse(source).expect("parse")).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "valid source produced invalid MIR: {:?}",
        mir.invariant_errors
    );
    mir
}

/// [`lower_source`] with the bundled standard library linked, for a program
/// whose operators or traits are library declarations (`Int`'s `+` is
/// `SIMD`'s dunder).
fn lower_linked_source(source: &str) -> MirProgram {
    let linked =
        mojito::link_source(source, std::path::Path::new("verify_test.mojo")).expect("link");
    let program = mojito::elaborate(linked).expect("elaborate");
    let checked = check_program(&program).expect("check");
    let mir = mojito::mir::emitted_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "valid source produced invalid MIR: {:?}",
        mir.invariant_errors
    );
    mir
}

fn reference_ty(referent: Ty, mutability: mojito::Mutability) -> Ty {
    TyKind::Ref(mojito::RefTy {
        referent,
        origin: mojito::Origin::Untracked {
            mutable: !matches!(mutability, mojito::Mutability::Immutable),
        },
        mutability,
        address_space: mojito::types::AddressSpaceSlot::GENERIC,
    })
    .into()
}

fn tracked_pointer_ty(element: Ty, mutable: bool) -> Ty {
    Ty::pointer(
        element,
        mojito::Origin::Place(mojito::OriginPlace {
            root: mojito::OwnerId(0),
            path: Vec::new(),
        }),
        &mojito::Mutability::of(mutable),
        mojito::types::AddressSpaceSlot::GENERIC,
    )
}

/// Every instruction of `block` that holds no region, at any depth, in
/// order.
fn leaf_instructions_mut(block: &mut MirBlock) -> Vec<&mut MirInstr> {
    let mut leaves = Vec::new();
    for instruction in &mut block.instrs {
        if mojito::mir::instruction_regions(instruction).is_empty() {
            leaves.push(&mut instruction.instr);
        } else {
            for region in mojito::mir::instruction_regions_mut(instruction) {
                leaves.extend(leaf_instructions_mut(region));
            }
        }
    }
    leaves
}

/// The first call in `function` of the method whose lowered name starts
/// with `accessor`, passing `operands` operands, the receiver among them.
fn accessor_call<'p>(
    program: &'p mut MirProgram,
    function: &str,
    accessor: &str,
    operands: usize,
) -> &'p mut MirInstr {
    leaf_instructions_mut(&mut function_named(program, function).body)
        .into_iter()
        .find(|instruction| {
            matches!(
                instruction,
                MirInstr::Call { func, args, .. }
                    if func.0.starts_with(accessor) && args.len() == operands
            )
        })
        .expect("the function calls the accessor")
}

/// The operands of a `call`, none for any other instruction.
fn call_operands(instruction: &MirInstr) -> Vec<Reg> {
    match instruction {
        MirInstr::Call { args, .. } => args.clone(),
        _ => Vec::new(),
    }
}

fn projected_reference_loan_place(program: &mut MirProgram) -> &mut MirPlace {
    program
        .functions
        .iter_mut()
        .filter(|(name, _)| name == "main")
        .flat_map(|(_, function)| leaf_instructions_mut(&mut function.body))
        .find_map(|instruction| match instruction {
            MirInstr::EstablishLoans { loans, .. } => loans.iter_mut().find_map(|loan| {
                (loan.place.through.is_some()
                    && loan.place.proj.iter().any(
                        |projection| matches!(projection, Proj::Field(field) if field == "value"),
                    ))
                .then_some(&mut loan.place)
            }),
            _ => None,
        })
        .expect("projected reference loan place")
}

#[test]
fn consuming_nominal_element_read_has_complete_dispatch_metadata() {
    let compiler = mojito::Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(
            include_str!("../conformance/fixtures/owned_nominal_element_copy.mojo"),
            Path::new("owned_nominal_element_copy.mojo"),
        )
        .expect("compile owned nominal element copy");
    let mir = compiled.mir().clone();
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    assert_eq!(verify(&mir), Vec::<String>::new());
}

#[test]
fn verifier_rejects_corrupt_projected_reference_handle_metadata() {
    let source = "@fieldwise_init\nstruct Item:\n    var value: Int\n\n@fieldwise_init\nstruct Shelf:\n    var item: Item\n    def __getitem__(ref self, index: Int) -> ref[origin_of(self.item)] Item:\n        return self.item\n\ndef main():\n    var shelf = Shelf(Item(1))\n    ref field = shelf[0].value\n    print(field)\n";

    let mut invalid_through = lower_source(source);
    let invalid_slot = invalid_through
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1
        .n_vars;
    projected_reference_loan_place(&mut invalid_through).through =
        Some(u32::try_from(invalid_slot).expect("slot count fits MIR slot id"));
    expect_finding(&invalid_through, "invalid through-reference slot");

    let mut non_reference_through = lower_source(source);
    let non_reference_slot = non_reference_through
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main lowered")
        .1
        .var_tys
        .iter()
        .find_map(|(slot, ty)| (!matches!(ty.kind(), TyKind::Ref(_))).then_some(*slot))
        .expect("ordinary local slot");
    projected_reference_loan_place(&mut non_reference_through).through = Some(non_reference_slot);
    expect_finding(
        &non_reference_through,
        "is not a checked reference-capability binding",
    );

    let mut wrong_root_type = lower_source(source);
    projected_reference_loan_place(&mut wrong_root_type).root_ty = Some(Ty::int());
    expect_finding(&wrong_root_type, "place root slot");

    let mut wrong_field_type = lower_source(source);
    let place = projected_reference_loan_place(&mut wrong_field_type);
    let field = place
        .proj
        .iter()
        .position(|projection| matches!(projection, Proj::Field(name) if name == "value"))
        .expect("value projection");
    place.projection_tys[field] = Ty::string_literal_of("s");
    expect_finding(&wrong_field_type, "field 'value'");
    expect_finding(
        &wrong_field_type,
        "typed StringLiteral[\"s\"], declared Int",
    );
}

#[test]
fn verifier_checks_make_ref_capability_types() {
    let place = MirPlace::root(0, Some(Ty::int()));

    let non_capability = function(
        block(
            vec![MirInstr::MakeRef {
                dest: Reg(0),
                place: place.clone(),
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(0, Ty::int())],
    );
    expect_finding(
        &program(non_capability),
        "MakeRef destination has non-reference-capability type Int",
    );

    let wrong_referent = function(
        block(
            vec![MirInstr::MakeRef {
                dest: Reg(0),
                place: place.clone(),
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(
            0,
            reference_ty(Ty::string_literal_of("s"), mojito::Mutability::Mutable),
        )],
    );
    expect_finding(
        &program(wrong_referent),
        "MakeRef destination targets StringLiteral[\"s\"], incompatible with place storage Int",
    );

    let raw_pointer = function(
        block(
            vec![MirInstr::MakeRef {
                dest: Reg(0),
                place: place.clone(),
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(
            0,
            Ty::pointer(
                Ty::int(),
                mojito::Origin::Static,
                &mojito::Mutability::Immutable,
                mojito::types::AddressSpaceSlot::GENERIC,
            ),
        )],
    );
    expect_finding(
        &program(raw_pointer),
        "MakeRef destination has non-reference-capability type Pointer",
    );

    let tracked_pointer = function(
        block(
            vec![MirInstr::MakeRef {
                dest: Reg(0),
                place,
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(0, tracked_pointer_ty(Ty::int(), true))],
    );
    assert_eq!(verify(&program(tracked_pointer)), Vec::<String>::new());
}

#[test]
fn verifier_reads_a_whole_pointer_slot_as_the_pointer() {
    // The whole of a pointer local is the pointer, as upstream's `!lit.ref`
    // of a pointer local addresses the local; it designates the pointee only
    // read through the slot (an inlined handle parameter), and a `mut`
    // pointer parameter's handle designates the caller's pointer.
    let pointer = tracked_pointer_ty(Ty::int(), false);
    let make_ref = |place: MirPlace, target: Ty, reference_parameter: bool| {
        let mut made = function(
            block(
                vec![MirInstr::MakeRef {
                    dest: Reg(0),
                    place,
                }],
                MirTerm::Return(None),
            ),
            1,
            &[(0, reference_ty(target, mojito::Mutability::Immutable))],
        );
        made.var_tys.insert(0, pointer.clone());
        if !reference_parameter {
            return program(made);
        }
        made.n_params = 1;
        declared_program(made, &[(pointer.clone(), Some(ArgConvention::Mut))])
    };
    let whole = MirPlace::root(0, Some(pointer.clone()));
    let mut through = MirPlace::root(0, Some(pointer.clone()));
    through.ty = Some(Ty::int());
    through.through = Some(0);

    assert_eq!(
        verify(&make_ref(whole.clone(), pointer.clone(), false)),
        Vec::<String>::new()
    );
    expect_finding(
        &make_ref(whole, Ty::int(), false),
        "MakeRef destination targets Int, incompatible with place storage Pointer",
    );
    assert_eq!(
        verify(&make_ref(through.clone(), Ty::int(), false)),
        Vec::<String>::new()
    );
    expect_finding(
        &make_ref(through, pointer.clone(), false),
        "incompatible with place storage Int",
    );
    let mut parameter = MirPlace::root(0, Some(pointer.clone()));
    parameter.through = Some(0);
    assert_eq!(
        verify(&make_ref(parameter, pointer.clone(), true)),
        Vec::<String>::new()
    );
}

/// `holder.src`, a field storing a reference of `mutability` to an `Int`.
fn stored_ref_place(mutability: mojito::Mutability) -> MirPlace {
    let mut place = MirPlace::root(
        0,
        Some(TyKind::Struct(SymbolRef::new("Holder"), Vec::new()).into()),
    );
    place.project(
        Proj::Field("src".to_string()),
        reference_ty(Ty::int(), mutability),
    );
    place
}

#[test]
fn verifier_rejects_make_ref_forwarding_a_stored_reference() {
    // A `ref.make` of a place ending at a stored reference borrows the
    // field's slot; one typed as the stored handle itself forwards nothing.
    let forwarded = function(
        block(
            vec![MirInstr::MakeRef {
                dest: Reg(0),
                place: stored_ref_place(mojito::Mutability::Mutable),
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(0, reference_ty(Ty::int(), mojito::Mutability::Immutable))],
    );
    expect_finding(
        &program(forwarded),
        "MakeRef destination targets Int, incompatible with place storage",
    );
}

#[test]
fn verifier_accepts_a_stored_reference_read_out_of_its_slot() {
    // `ref.make` borrows the field's slot, `ref (ref mut Int)`, and a
    // `ref.read` of it loads the stored handle at the type it is stored.
    let stored = reference_ty(Ty::int(), mojito::Mutability::Mutable);
    let read_out = |read: Ty| {
        function(
            block(
                vec![
                    MirInstr::MakeRef {
                        dest: Reg(1),
                        place: stored_ref_place(mojito::Mutability::Mutable),
                    },
                    MirInstr::ReadRef {
                        dest: Reg(0),
                        reference: Reg(1),
                    },
                ],
                MirTerm::Return(None),
            ),
            2,
            &[
                (0, read),
                (
                    1,
                    reference_ty(stored.clone(), mojito::Mutability::Immutable),
                ),
            ],
        )
    };
    assert_eq!(
        verify(&program(read_out(stored.clone()))),
        Vec::<String>::new()
    );
    expect_finding(
        &program(read_out(reference_ty(
            Ty::string_literal_of("s"),
            mojito::Mutability::Mutable,
        ))),
        "ReadRef result type",
    );
}

#[test]
fn verifier_checks_read_and_write_reference_capabilities() {
    let read_non_capability = function(
        block(
            vec![MirInstr::ReadRef {
                dest: Reg(0),
                reference: Reg(1),
            }],
            MirTerm::Return(None),
        ),
        2,
        &[(0, Ty::int()), (1, Ty::int())],
    );
    expect_finding(
        &program(read_non_capability),
        "ReadRef source has non-reference-capability type Int",
    );

    let read_wrong_referent = function(
        block(
            vec![MirInstr::ReadRef {
                dest: Reg(0),
                reference: Reg(1),
            }],
            MirTerm::Return(None),
        ),
        2,
        &[
            (0, Ty::string_literal_of("s")),
            (1, reference_ty(Ty::int(), mojito::Mutability::Immutable)),
        ],
    );
    expect_finding(
        &program(read_wrong_referent),
        "ReadRef result type StringLiteral[\"s\"] is incompatible with referent Int",
    );

    let write_immutable_reference = function(
        block(
            vec![MirInstr::WriteRef {
                reference: Reg(0),
                value: Reg(1),
            }],
            MirTerm::Return(None),
        ),
        2,
        &[
            (0, reference_ty(Ty::int(), mojito::Mutability::Immutable)),
            (1, Ty::int()),
        ],
    );
    expect_finding(
        &program(write_immutable_reference),
        "WriteRef source capability of type ref[ImmUntrackedOrigin] Int is immutable",
    );

    let write_immutable_pointer = function(
        block(
            vec![MirInstr::WriteRef {
                reference: Reg(0),
                value: Reg(1),
            }],
            MirTerm::Return(None),
        ),
        2,
        &[(0, tracked_pointer_ty(Ty::int(), false)), (1, Ty::int())],
    );
    expect_finding(&program(write_immutable_pointer), "is immutable");

    let write_wrong_referent = function(
        block(
            vec![MirInstr::WriteRef {
                reference: Reg(0),
                value: Reg(1),
            }],
            MirTerm::Return(None),
        ),
        2,
        &[
            (0, tracked_pointer_ty(Ty::int(), true)),
            (1, Ty::string_literal_of("s")),
        ],
    );
    expect_finding(
        &program(write_wrong_referent),
        "WriteRef value type StringLiteral[\"s\"] is incompatible with referent Int",
    );

    let read_pointer = function(
        block(
            vec![MirInstr::ReadRef {
                dest: Reg(0),
                reference: Reg(1),
            }],
            MirTerm::Return(None),
        ),
        2,
        &[(0, Ty::int()), (1, tracked_pointer_ty(Ty::int(), false))],
    );
    assert_eq!(verify(&program(read_pointer)), Vec::<String>::new());
}

#[test]
fn verifier_checks_store_ref_source_type_and_permission() {
    let mutable_int = reference_ty(Ty::int(), mojito::Mutability::Mutable);
    let immutable_int = reference_ty(Ty::int(), mojito::Mutability::Immutable);

    let store = |source: Ty| {
        function(
            block(
                vec![MirInstr::StoreRef {
                    place: MirPlace::root(0, Some(mutable_int.clone())),
                    reference: Reg(0),
                }],
                MirTerm::Return(None),
            ),
            1,
            &[(0, source)],
        )
    };

    expect_finding(
        &program(store(Ty::int())),
        "StoreRef source has non-reference type Int",
    );
    expect_finding(
        &program(store(reference_ty(
            Ty::string_literal_of("s"),
            mojito::Mutability::Mutable,
        ))),
        "StoreRef source referent StringLiteral[\"s\"] is incompatible with storage referent Int",
    );
    expect_finding(
        &program(store(immutable_int)),
        "StoreRef source permission cannot initialize storage",
    );
    assert_eq!(
        verify(&program(store(mutable_int.clone()))),
        Vec::<String>::new()
    );
}

fn value_parameter(name: &str, ty: Ty) -> ParamDecl {
    ParamDecl::Value {
        id: mojito::param_expr::ParamId::new(&format!("$test:{name}"), 0),
        name: name.to_string(),
        ty,
        default: None,
        callable_default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    }
}

fn generic_callable(decls: Vec<ParamDecl>) -> Ty {
    TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls,
        func: FuncTy {
            environment: mojito::CallableEnvironment::Thin,
            params: Vec::new(),
            names: Vec::new(),
            ret: Ty::int(),
            required: Vec::new(),
            variadic: None,
            variadic_convention: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: Vec::new(),
            ref_params: Vec::new(),
            ref_return: None,
            transfers: TransferSet::default(),
            defaults: None,
        },
    }))
    .into()
}

fn dependent_generic_callable(index: &str) -> Ty {
    TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls: vec![value_parameter("index", Ty::int())],
        func: FuncTy {
            environment: mojito::CallableEnvironment::Thin,
            params: vec![DependentType::resolve(
                ParamContext::detached()
                    .select(
                        vec![Ty::int(), Ty::string_literal_of("s")],
                        &ParamContext::detached().decl_ref(
                            ParamId::new(&format!("$test:{index}"), 0),
                            index,
                            MetaTy::int(),
                        ),
                    )
                    .expect("an Int index selects"),
            )],
            names: vec!["element".to_string()],
            ret: Ty::none(),
            required: vec![true],
            variadic: None,
            variadic_convention: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: vec![None],
            ref_params: vec![None],
            ref_return: None,
            transfers: TransferSet::default(),
            defaults: None,
        },
    }))
    .into()
}

fn concrete_callable(parameter: Ty) -> Ty {
    TyKind::Func(Box::new(FuncTy {
        environment: mojito::CallableEnvironment::Thin,
        params: vec![parameter],
        names: vec!["element".to_string()],
        ret: Ty::none(),
        required: vec![true],
        variadic: None,
        variadic_convention: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: false,
        error: None,
        conventions: vec![None],
        ref_params: vec![None],
        ref_return: None,
        transfers: TransferSet::default(),
        defaults: None,
    }))
    .into()
}

#[test]
fn verifier_rejects_untyped_registers() {
    let f = function(
        block(
            vec![MirInstr::Const {
                dest: Reg(0),
                k: Const::Int(1),
            }],
            MirTerm::Return(Some(Reg(0))),
        ),
        1,
        &[],
    );
    expect_finding(&program(f), "untyped register r0");
}

/// The literal-materialization findings of `literal`, typed `found`,
/// converted at the `!kgen.simd` storage of `target`.
fn storage_materialization_findings(literal: Const, found: Ty, target: &Ty) -> Vec<String> {
    let storage = mojito::types::storage_ty(target);
    let f = function(
        block(
            vec![
                MirInstr::Const {
                    dest: Reg(0),
                    k: literal,
                },
                MirInstr::MaterializeLiteral {
                    dest: Reg(1),
                    value: Reg(0),
                    target: storage.clone(),
                },
            ],
            MirTerm::Return(None),
        ),
        2,
        &[(0, found), (1, storage)],
    );
    verify(&program(f))
        .into_iter()
        .filter(|error| error.contains("materializ"))
        .collect()
}

#[test]
fn verifier_checks_a_literal_materialized_at_its_storage() {
    // `#pop<float_literal_convert>` is typed at the whole `!kgen.simd`
    // storage, a vector's as a scalar's.
    let float =
        || Const::FloatLiteral(mojito::FloatLiteral::parse_decimal("0.5").expect("decimal"));
    let float_ty =
        || Ty::float_literal_of(&mojito_common::literal::FloatLiteral::from_int(&0.into()));
    let lanes = |width| mojito::types::canonical_simd_ty(mojito::ast::Dtype::Float32, width);
    for width in [1, 4] {
        assert_eq!(
            storage_materialization_findings(float(), float_ty(), &lanes(width)),
            Vec::<String>::new()
        );
    }
    let int_lanes = mojito::types::canonical_simd_ty(mojito::ast::Dtype::Int32, 4);
    let truncating = storage_materialization_findings(float(), float_ty(), &int_lanes);
    assert!(
        truncating
            .iter()
            .any(|error| error.contains("cannot materialize")),
        "{truncating:?}"
    );
    // An integer literal converts into a `bool` vector, each lane whether
    // it is nonzero, as `#pop.int_literal_convert` does.
    let mask = mojito::types::canonical_simd_ty(mojito::ast::Dtype::Bool, 4);
    assert_eq!(
        storage_materialization_findings(
            Const::IntLiteral(mojito::IntLiteral::from(1)),
            Ty::int_literal_of(&0.into()),
            &mask,
        ),
        Vec::<String>::new()
    );
    let int = storage_materialization_findings(float(), float_ty(), &Ty::int());
    assert!(
        int.iter().any(|error| error.contains("cannot materialize")),
        "{int:?}"
    );
}

#[test]
fn verifier_rejects_a_literal_materialized_at_a_struct() {
    // Upstream's literal conversion is typed at the `!pop.simd` storage;
    // the `Int` is a `struct.create` over it.
    let f = function(
        block(
            vec![
                MirInstr::Const {
                    dest: Reg(0),
                    k: Const::IntLiteral(mojito::IntLiteral::from(1)),
                },
                MirInstr::MaterializeLiteral {
                    dest: Reg(1),
                    value: Reg(0),
                    target: Ty::int(),
                },
            ],
            MirTerm::Return(None),
        ),
        2,
        &[(0, Ty::int_literal_of(&0.into())), (1, Ty::int())],
    );
    expect_finding(
        &program(f),
        "literal materialization targets Int, not a `!kgen.simd` storage",
    );
}

/// A `mut` argument of a direct call is its place's address, as
/// upstream's `lit.call` takes a `!lit.ref` of the caller's storage; the
/// verifier rejects the value read from the place in its stead.
#[test]
fn verifier_requires_a_reference_at_a_mut_argument() {
    let source = "def inc(mut x: Int):\n    x += 1\n\ndef main():\n    var i = 3\n    inc(i)\n    print(i)\n";
    let mut mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(errors.is_empty(), "the lowered call verifies: {errors:?}");
    let (_, main) = mir
        .functions
        .iter_mut()
        .find(|(name, _)| name == "main")
        .expect("main is lowered");
    let argument = leaf_instructions_mut(&mut main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == "inc" => Some(args[0]),
            _ => None,
        })
        .expect("main calls inc");
    let address = leaf_instructions_mut(&mut main.body)
        .into_iter()
        .find(|instruction| {
            matches!(instruction, MirInstr::MakeRef { dest, .. } if *dest == argument)
        })
        .expect("the argument is a ref.make of the place");
    let load = match &*address {
        MirInstr::MakeRef { dest, place } => MirInstr::LoadPlace {
            dest: *dest,
            place: place.clone(),
        },
        other => other.clone(),
    };
    *address = load;
    main.reg_types.insert(argument.0, Ty::int());
    expect_finding(
        &mir,
        "argument 0 of 'inc' is received by address but passes a Int value",
    );
}

/// A memory-only `read` argument of a direct call is its place's address,
/// as upstream's `lit.call` takes a `!lit.ref` wherever the callee's
/// signature does; the verifier rejects the value read from the place.
#[test]
fn verifier_requires_a_reference_at_a_memory_only_read_argument() {
    let source = "def show(s: String):\n    print(s)\n\ndef main():\n    var s = String(\"a\")\n    show(s)\n";
    let mut mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(
        errors.is_empty(),
        "the call through ref.make verifies: {errors:?}"
    );
    let main = function_named(&mut mir, "main");
    let argument = leaf_instructions_mut(&mut main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == "show" => Some(args[0]),
            _ => None,
        })
        .expect("main calls show");
    load_in_place_of_address(main, argument);
    expect_finding(
        &mir,
        "argument 0 of 'show' is received by address but passes a",
    );
}

/// A keyword-spelled operand at a by-address parameter must be a reference
/// too, as upstream's `lit.call` takes a `!lit.ref` wherever the signature
/// does, however the call site spelled the operand: the copy initializer's
/// `copy=` and a method's keyword-only memory-only `read` argument alike,
/// each passed at its parameter's slot.
#[test]
fn verifier_requires_a_reference_at_a_keyword_by_address_argument() {
    let source = "struct Big(Copyable):\n    var a: String\n\n    def __init__(out self, a: String):\n        self.a = a\n\n    def __init__(out self, *, copy: Self):\n        self.a = copy.a\n\n    def take(self, *, other: Big) -> Int:\n        return other.a.byte_length()\n\ndef main():\n    var b = Big(\"q\")\n    var c = Big(copy=b)\n    print(b.take(other=c))\n";
    let mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(
        errors.is_empty(),
        "the keyword operands through ref.make verify: {errors:?}"
    );
    for (method, needle) in [
        (
            false,
            "argument 0 of 'Big.__copyinit__' is received by address but passes a Big value",
        ),
        (
            true,
            "argument 0 of 'Big.take' is received by address but passes a Big value",
        ),
    ] {
        let mut mir = mir.clone();
        let main = function_named(&mut mir, "main");
        let argument = leaf_instructions_mut(&mut main.body)
            .into_iter()
            .find_map(|instruction| match instruction {
                MirInstr::Call { func, args, .. } if !method && func.0.contains("__copyinit__") => {
                    Some(args[0])
                }
                MirInstr::Call { func, args, .. } if method && func.0.starts_with("Big.take") => {
                    Some(args[1])
                }
                _ => None,
            })
            .expect("main passes the keyword operand");
        load_in_place_of_address(main, argument);
        expect_finding(&mir, needle);
    }
}

/// Every operand a call binds is compared against its parameter's type,
/// a keyword one as a positional one, as upstream's `lit.call` verifier
/// checks every operand against its callee's signature.
#[test]
fn verifier_compares_a_keyword_operand_type_against_its_parameter() {
    let source = "struct Big(Copyable):\n    var a: String\n\n    def __init__(out self, a: String):\n        self.a = a\n\n    def __init__(out self, *, copy: Self):\n        self.a = copy.a\n\ndef main():\n    var b = Big(\"q\")\n    var c = Big(copy=b)\n    print(c.a)\n";
    let mut mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(
        errors.is_empty(),
        "the keyword operand verifies: {errors:?}"
    );
    let main = function_named(&mut mir, "main");
    let instructions = leaf_instructions_mut(&mut main.body);
    let string = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0.starts_with("Big.__init__") => {
                Some(args[0])
            }
            _ => None,
        })
        .expect("main constructs Big from a String");
    instructions
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0.contains("__copyinit__") => Some(args),
            _ => None,
        })
        .expect("main copies Big")[0] = string;
    expect_finding(
        &mir,
        "argument 0 of 'Big.__copyinit__' has type String, declared Big",
    );
}

/// A call is positional below lowering, as upstream's is after sema:
/// the fill places each keyword argument at its parameter's slot.
#[test]
fn a_keyword_argument_is_placed_at_its_parameter_slot() {
    let source =
        "def f(a: Int, *, b: Int) -> Int:\n    return a + b\n\ndef main():\n    print(f(1, b=2))\n";
    let mut mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(
        errors.is_empty(),
        "the positional call verifies: {errors:?}"
    );
    let main = function_named(&mut mir, "main");
    let args = leaf_instructions_mut(&mut main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == "f" => Some(args),
            _ => None,
        })
        .expect("main calls f");
    assert_eq!(args.len(), 2, "the keyword operand is at its slot");
}

/// A call of a variadic callee passes its pack as one spread operand at
/// the collector's slot, so the keyword-only operands after it bind their
/// parameters and are compared against them.
#[test]
fn verifier_compares_a_variadic_call_keyword_operand_type() {
    let source = "def g(*xs: Int, tag: Int) -> Int:\n    return tag\n\ndef main():\n    var s = String(\"q\")\n    print(g(1, 2, tag=3))\n    print(s)\n";
    let mut mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(errors.is_empty(), "the variadic call verifies: {errors:?}");
    let main = function_named(&mut mir, "main");
    let string = main
        .reg_types
        .iter()
        .filter(|(_, ty)| ty.to_string() == "String")
        .map(|(register, _)| Reg(*register))
        .min_by_key(|register| register.0)
        .expect("main holds a String register");
    leaf_instructions_mut(&mut main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call {
                func,
                args,
                spread: Some(_),
                ..
            } if func.0 == "g" => Some(args),
            _ => None,
        })
        .expect("main calls g with its pack spread")[1] = string;
    expect_finding(&mir, "argument 1 of 'g' has type String, declared Int");
}

/// A memory-only `read self` receiver is received by address, as
/// upstream's `lit.call` takes a `!lit.ref` of it: every verify point, the
/// whole program's and one loaded function's alike, rejects a method call or
/// a call of a subscript accessor passing the value read from the
/// receiver's place.
#[test]
fn verifier_requires_a_reference_at_a_memory_only_read_receiver() {
    let source = "struct M(Movable):\n    var s: String\n\n    def __init__(out self, s: String):\n        self.s = s\n\n    def show(self):\n        print(self.s)\n\n    def __getitem__(self, i: Int) -> Int:\n        return i\n\ndef main():\n    var m = M(\"a\")\n    m.show()\n    print(m[1])\n";
    let mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(
        errors.is_empty(),
        "the receivers through ref.make verify: {errors:?}"
    );
    for (method, operands, needle) in [
        (
            "M.show",
            1,
            "receiver of 'M.show' is received by address but passes a",
        ),
        (
            "M.__getitem__",
            2,
            "receiver of 'M.__getitem__' is received by address but passes a M value",
        ),
    ] {
        let mut mir = mir.clone();
        let receiver = call_operands(accessor_call(&mut mir, "main", method, operands))[0];
        load_in_place_of_address(function_named(&mut mir, "main"), receiver);
        let errors = verify(&mir);
        assert!(
            errors.iter().any(|error| error.contains(needle)),
            "expected a finding containing '{needle}', got {errors:?}"
        );
        let main = function_named(&mut mir, "main").clone();
        let errors = verify_function_in("main", &main, &mir.declarations);
        assert!(
            errors.iter().any(|error| error.contains(needle)),
            "a loaded function's verify applies the receiver rule: {errors:?}"
        );
    }
}

/// A `call` of a method passes its receiver as operand 0, as upstream's
/// `kgen.call` passes `self`, and binds it as a method call binds its
/// receiver: the call of `M.show` on the `ref.make` verifies, and one
/// passing the value read from the receiver's place is rejected.
#[test]
fn verifier_binds_a_call_operand_0_as_the_method_receiver() {
    let source = "struct M(Movable):\n    var s: String\n\n    def __init__(out self, s: String):\n        self.s = s\n\n    def show(self):\n        print(self.s)\n\ndef main():\n    var m = M(\"a\")\n    m.show()\n";
    let mut mir = lower_linked_source(source);
    let main = function_named(&mut mir, "main");
    let receiver = leaf_instructions_mut(&mut main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0.starts_with("M.show") => Some(args[0]),
            _ => None,
        })
        .expect("main calls `show`");
    let errors = verify(&mir);
    assert!(errors.is_empty(), "the receiver call verifies: {errors:?}");
    load_in_place_of_address(function_named(&mut mir, "main"), receiver);
    expect_finding(
        &mir,
        "receiver of 'M.show' is received by address but passes a",
    );
}

/// A call through a trait bound binds the requirement the bound declares,
/// as upstream's `lit.call` of `@Trait::method` is verified against the
/// requirement's signature: the verifier rejects a value where the
/// requirement takes the receiver (`mut self`, or a `read self` of a
/// memory-only type parameter) or an argument (`mut n`) by address, at a
/// method call and a call of a subscript accessor alike.
#[test]
fn verifier_requires_a_reference_at_a_requirement_operand() {
    let source = "trait Shape:\n    def area(self) -> Int: ...\n    def grow(mut self, by: Int): ...\n    def bump(self, mut n: Int): ...\n    def __getitem__(self, i: Int) -> Int: ...\n\ndef use_it[T: Shape](mut t: T) -> Int:\n    t.grow(2)\n    var n = 1\n    t.bump(n)\n    return t.area() + n + t[3]\n";
    let mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(
        errors.is_empty(),
        "the requirement calls through ref.make verify: {errors:?}"
    );
    let operand = |mir: &mut MirProgram, target: &str| {
        let use_it = function_named(mir, "use_it");
        let operand = leaf_instructions_mut(&mut use_it.body)
            .into_iter()
            .find_map(|instruction| match instruction {
                MirInstr::CallParam {
                    callee,
                    recv: Some(recv),
                    args,
                    ..
                } if callee.method() == target => {
                    Some(if target == "bump" { args[0] } else { *recv })
                }
                _ => None,
            })
            .expect("use_it calls the requirement");
        load_in_place_of_address(use_it, operand);
    };
    for (target, needle) in [
        (
            "grow",
            "receiver of '__trait_dispatch.grow$ov$Int' is received by address but passes a",
        ),
        ("area", "receiver of '__trait_dispatch.area"),
        ("bump", "argument 0 of '__trait_dispatch.bump"),
        ("__getitem__", "receiver of '__trait_dispatch.__getitem__"),
    ] {
        let mut mir = mir.clone();
        operand(&mut mir, target);
        expect_finding(&mir, needle);
        let use_it = function_named(&mut mir, "use_it").clone();
        let errors = verify_function_in("use_it", &use_it, &mir.declarations);
        assert!(
            errors.iter().any(|error| error.contains(needle)),
            "a loaded function's verify applies the requirement rule: {errors:?}"
        );
    }
}

/// A call through a pack's element trait binds the requirement the pack's
/// bound declares, as upstream's `lit.call` of `@Trait::method` on `Ts[i]`
/// is verified against the element trait: each such call records the
/// bound it was selected through (the pack's own, or one a `comptime if
/// conforms_to` arm proves), and the verifier rejects a value where the
/// requirement takes the receiver (a `read self` of a memory-only element)
/// or an argument (`mut n`) by address.
#[test]
fn verifier_requires_a_reference_at_a_pack_element_requirement_operand() {
    let source = "trait Shape:\n    def area(self) -> Int: ...\n    def bump(self, mut n: Int): ...\n\ndef use_all[*Ts: Shape](*args: *Ts) -> Int:\n    var total = 0\n    comptime for i in range(args.__len__()):\n        var n = 1\n        args[i].bump(n)\n        total += args[i].area() + n\n    return total\n\ndef refined[*Ts: Writable](*args: *Ts) -> Int:\n    var total = 0\n    comptime for i in range(args.__len__()):\n        comptime if conforms_to(Ts[i], Shape):\n            var n = 1\n            args[i].bump(n)\n            total += args[i].area() + n\n    return total\n";
    let mut mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(
        errors.is_empty(),
        "the pack-element requirement calls verify: {errors:?}"
    );
    for function in ["use_all", "refined"] {
        let declarations = mir.declarations.clone();
        let body = function_named(&mut mir, function);
        let receivers = body.reg_types.clone();
        let calls: Vec<_> = leaf_instructions_mut(&mut body.body)
            .into_iter()
            .filter_map(|instruction| match instruction {
                MirInstr::CallParam {
                    callee,
                    recv: Some(recv),
                    ..
                } => Some((callee.clone(), *recv)),
                _ => None,
            })
            .collect();
        assert_eq!(calls.len(), 2, "{function} calls both requirements");
        for (callee, recv) in calls {
            assert_eq!(callee.trait_name, "Shape", "{function}'s {callee:?}");
            assert!(
                declarations
                    .call_requirement(
                        &callee.requirement,
                        receivers.get(&recv.0),
                        Some(&[callee.trait_name.clone()])
                    )
                    .is_some(),
                "{function}'s {callee:?} binds its requirement"
            );
        }
    }
    for function in ["use_all", "refined"] {
        for (target, needle) in [
            ("area", "receiver of '__trait_dispatch.area"),
            ("bump", "receiver of '__trait_dispatch.bump"),
            ("bump", "argument 0 of '__trait_dispatch.bump"),
        ] {
            let mut mir = mir.clone();
            let body = function_named(&mut mir, function);
            if needle.starts_with("argument") {
                let argument = leaf_instructions_mut(&mut body.body)
                    .into_iter()
                    .find_map(|instruction| match instruction {
                        MirInstr::CallParam { callee, args, .. } if callee.method() == target => {
                            Some(args[0])
                        }
                        _ => None,
                    })
                    .expect("the function calls the requirement");
                load_in_place_of_address(body, argument);
            } else {
                read_receiver_by_value(body, target);
            }
            expect_finding(&mir, needle);
            let body = function_named(&mut mir, function).clone();
            let errors = verify_function_in(function, &body, &mir.declarations);
            assert!(
                errors.iter().any(|error| error.contains(needle)),
                "a loaded function's verify applies the requirement rule: {errors:?}"
            );
        }
    }
}

/// A memory-only `read` index of a subscript accessor is its place's
/// address, as upstream's accessor `lit.call` takes a `!lit.ref` wherever
/// the accessor's signature does: the verifier rejects the value read from
/// the place at a call of a getter, a multi-index getter, and a setter
/// alike.
#[test]
fn verifier_requires_a_reference_at_a_memory_only_read_subscript_argument() {
    let source = "struct M(Movable):\n    var n: Int\n\n    def __init__(out self):\n        self.n = 0\n\n    def __getitem__(self, k: String) -> Int:\n        return k.byte_length()\n\n    def __getitem__(self, a: String, b: String) -> Int:\n        return a.byte_length() + b.byte_length()\n\n    def __setitem__(mut self, k: String, value: Int):\n        self.n = value\n\ndef main():\n    var m = M()\n    var k = String(\"a\")\n    print(m[k])\n    print(m[k, k])\n    m[k] = 2\n";
    let mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(
        errors.is_empty(),
        "the subscript arguments through ref.make verify: {errors:?}"
    );
    for (accessor, operands, operand, needle) in [
        ("M.__getitem__", 2, 1, "argument 0 of 'M.__getitem__"),
        ("M.__getitem__", 3, 2, "argument 1 of 'M.__getitem__"),
        ("M.__setitem__", 3, 1, "argument 0 of 'M.__setitem__"),
    ] {
        let mut mir = mir.clone();
        let argument = call_operands(accessor_call(&mut mir, "main", accessor, operands))[operand];
        load_in_place_of_address(function_named(&mut mir, "main"), argument);
        expect_finding(&mir, needle);
    }
}

/// A register-passable `read self` receiver is passed by value.
#[test]
fn verifier_accepts_a_value_at_a_register_passable_read_receiver() {
    let source = "@fieldwise_init\nstruct P(Copyable, Movable, TrivialRegisterPassable):\n    var v: Int\n\n    def get(self) -> Int:\n        return self.v\n\ndef main():\n    var p = P(1)\n    print(p.get())\n";
    let mut mir = lower_linked_source(source);
    assert_eq!(verify(&mir), Vec::<String>::new());
    let main = function_named(&mut mir, "main");
    let receiver = leaf_instructions_mut(&mut main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0.starts_with("P.get") => Some(args[0]),
            _ => None,
        })
        .expect("main calls P.get");
    assert!(
        !matches!(
            main.reg_types.get(&receiver.0).map(Ty::kind),
            Some(TyKind::Ref(_))
        ),
        "a register-passable receiver is passed by value"
    );
}

/// A generic `read x: T` takes its argument by address in the template,
/// as the declared `T` is not proven register-passable, a static method
/// called through its type included; the `Int` instance takes the value,
/// which the concrete program's verification accepts.
#[test]
fn verifier_accepts_a_value_at_a_register_passable_instance_read() {
    let source = "@fieldwise_init\nstruct S(Copyable):\n    @staticmethod\n    def show[T: Writable](x: T):\n        print(x)\n\ndef main():\n    S.show(3)\n";
    let compiled = mojito::Compiler::default()
        .compile_source(source, Path::new("verify_test.mojo"))
        .expect("compile");
    let template = compiled.elaborated_mir();
    assert_eq!(verify(template), Vec::<String>::new());
    let main = template
        .functions
        .iter()
        .find_map(|(name, function)| (name == "main").then_some(function))
        .expect("main is lowered");
    let mut body = main.body.clone();
    let passed = leaf_instructions_mut(&mut body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::Call { func, args, .. } if func.0 == "S.show" => Some(args[0]),
            _ => None,
        })
        .expect("main calls S.show");
    assert!(
        matches!(
            main.reg_types.get(&passed.0).map(Ty::kind),
            Some(TyKind::Ref(_))
        ),
        "the template passes the declared `T` slot by address"
    );
    compiled
        .concrete_mir()
        .expect("the Int instance takes the value");
}

/// Turn the `ref.make` defining `function`'s `argument` into a load of
/// its place, as if the operand were passed by value.
fn load_in_place_of_address(function: &mut MirFunction, argument: Reg) {
    let address = leaf_instructions_mut(&mut function.body)
        .into_iter()
        .find(|instruction| {
            matches!(instruction, MirInstr::MakeRef { dest, .. } if *dest == argument)
        })
        .expect("the argument is a ref.make of its place");
    if let MirInstr::MakeRef { dest, place } = &*address {
        let referent = place.ty.clone().expect("a typed place");
        *address = MirInstr::LoadPlace {
            dest: *dest,
            place: place.clone(),
        };
        function.reg_types.insert(argument.0, referent);
    }
}

/// Pass the first `method` call in `function` the value its receiver
/// reference reads (a `ref.read` of it) in place of the reference.
fn read_receiver_by_value(function: &mut MirFunction, method: &str) {
    fn rewrite(block: &mut MirBlock, method: &str, value: Reg) -> Option<(Reg, usize)> {
        for at in 0..block.instrs.len() {
            if let MirInstr::CallParam {
                callee,
                recv: Some(recv),
                ..
            } = &mut *block.instrs[at]
                && callee.method() == method
            {
                let reference = std::mem::replace(recv, value);
                block.instrs.insert(
                    at,
                    MirInstr::ReadRef {
                        dest: value,
                        reference,
                    }
                    .into(),
                );
                return Some((reference, at));
            }
            for region in mojito::mir::instruction_regions_mut(&mut block.instrs[at]) {
                if let Some(found) = rewrite(region, method, value) {
                    return Some(found);
                }
            }
        }
        None
    }
    let value = Reg(function.n_regs);
    function.n_regs += 1;
    let (reference, _) = rewrite(&mut function.body, method, value).expect("the call is found");
    let referent = match function.reg_types.get(&reference.0).map(Ty::kind) {
        Some(TyKind::Ref(reference)) => reference.referent.clone(),
        other => panic!("the receiver is a reference: {other:?}"),
    };
    function.reg_types.insert(value.0, referent);
}

fn function_named<'p>(program: &'p mut MirProgram, name: &str) -> &'p mut MirFunction {
    program
        .functions
        .iter_mut()
        .find_map(|(function, body)| (function == name).then_some(body))
        .expect("the function is lowered")
}

#[test]
fn verifier_requires_a_reference_at_an_indirect_mut_argument() {
    let source = "def bump(mut v: Int):\n    v += 1\n\ndef apply(f: def(mut Int) thin -> None, mut x: Int):\n    f(x)\n\ndef main():\n    var i = 3\n    apply(bump, i)\n    print(i)\n";
    let mut mir = lower_linked_source(source);
    let errors = verify(&mir);
    assert!(errors.is_empty(), "the lowered call verifies: {errors:?}");
    let apply = function_named(&mut mir, "apply");
    let argument = leaf_instructions_mut(&mut apply.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::CallIndirect { args, .. } => Some(args[0]),
            _ => None,
        })
        .expect("apply calls through its function value");
    load_in_place_of_address(apply, argument);
    expect_finding(
        &mir,
        "argument 0 of indirect callable is received by address but passes a Int value",
    );
}

#[test]
fn verifier_requires_a_reference_at_an_indirect_memory_only_read_argument() {
    // `Big` holds a `String`, so it is memory-only and `f`'s `read` slot
    // takes a reference, positionally and by keyword alike.
    let source = "struct Big(Movable):\n    var s: String\n    def __init__(out self):\n        self.s = String(\"x\")\n\ndef size(b: Big) -> Int:\n    return b.s.byte_length()\n\ndef apply(f: def(Big) thin -> Int, b: Big) -> Int:\n    return f(b)\n\ndef named(b: Big) -> Int:\n    var f = size\n    return f(b=b)\n\ndef main():\n    var b = Big()\n    print(apply(size, b) + named(b))\n";
    for (caller, operand) in [("apply", 0usize), ("named", 0)] {
        let mut mir = lower_linked_source(source);
        let errors = verify(&mir);
        assert!(errors.is_empty(), "the lowered call verifies: {errors:?}");
        let body = function_named(&mut mir, caller);
        let argument = leaf_instructions_mut(&mut body.body)
            .into_iter()
            .find_map(|instruction| match instruction {
                MirInstr::CallIndirect { args, .. } => args.first().copied(),
                _ => None,
            })
            .expect("the caller calls through its function value");
        load_in_place_of_address(body, argument);
        expect_finding(
            &mir,
            &format!(
                "argument {operand} of indirect callable is received by address but passes a Big value"
            ),
        );
    }
}

#[test]
fn verifier_requires_references_at_a_subscript_accessor_s_by_address_operands() {
    const SOURCE: &str = "@fieldwise_init\nstruct Box:\n    var value: Int\n    def __getitem__(ref self, mut index: Int) -> Int:\n        index += 1\n        return self.value\n\ndef main():\n    var box = Box(40)\n    var index = 0\n    print(box[index])\n";
    let valid = lower_linked_source(SOURCE);
    let errors = verify(&valid);
    assert!(
        errors.is_empty(),
        "the lowered accessor call verifies: {errors:?}"
    );
    for (operand, needle) in [
        (
            1,
            "argument 0 of 'Box.__getitem__' is received by address but passes a Int value",
        ),
        (
            0,
            "receiver of 'Box.__getitem__' is received by address but passes a Box value",
        ),
    ] {
        let mut loaded = valid.clone();
        let register =
            call_operands(accessor_call(&mut loaded, "main", "Box.__getitem__", 2))[operand];
        load_in_place_of_address(function_named(&mut loaded, "main"), register);
        expect_finding(&loaded, needle);
    }
}

#[test]
fn verifier_requires_an_immutable_def_bound_receiver() {
    let mut program = lower_linked_source(DEF_BOUND_APPLY);
    assert_eq!(apply_findings(&program), Vec::<String>::new());
    let recv = match bound_call(&mut program) {
        MirInstr::MethodCall { recv, .. } => Some(*recv),
        _ => None,
    }
    .expect("the bound call is a method call");
    let apply = function_named(&mut program, "apply");
    let found = apply.reg_types[&recv.0].clone();
    let referent = match found.kind() {
        TyKind::Ref(reference) => reference.referent.clone(),
        _ => found,
    };
    apply
        .reg_types
        .insert(recv.0, reference_ty(referent, mojito::Mutability::Mutable));
    assert!(
        apply_findings(&program)
            .iter()
            .any(|error| error.contains("`__call__` receiver is a mutable reference")),
        "{:?}",
        apply_findings(&program)
    );
}

/// A subscript is a call of its accessor, so it carries one compile-time
/// argument per binder the accessor declares, and none for an accessor
/// declaring none.
#[test]
fn verifier_rejects_an_accessor_call_missing_its_application() {
    const GENERIC: &str = "struct Echo:\n    var x: Int\n    def __init__(out self, x: Int):\n        self.x = x\n    def __getitem__[T: Intable](self, i: T) -> Int:\n        return self.x + Int(i)\n\ndef main():\n    var e = Echo(3)\n    print(e[4])\n";
    // A `ref self` receiver would declare its origin's binders.
    const NONGENERIC: &str = "@fieldwise_init\nstruct Box:\n    var value: Int\n    def __getitem__(self, mut index: Int) -> Int:\n        index += 1\n        return self.value\n\ndef main():\n    var box = Box(40)\n    var index = 0\n    print(box[index])\n";
    fn instantiated_args(instruction: &mut MirInstr) -> Option<&mut Vec<TyArg>> {
        match instruction {
            MirInstr::Call {
                instantiated_args, ..
            } => Some(instantiated_args),
            _ => None,
        }
    }
    let mut missing = lower_linked_source(GENERIC);
    let errors = verify(&missing);
    assert!(errors.is_empty(), "{errors:?}");
    let arguments = instantiated_args(accessor_call(&mut missing, "main", "Echo.__getitem__", 2))
        .expect("an accessor call");
    assert_eq!(arguments.len(), 1);
    arguments.clear();
    expect_finding(
        &missing,
        "call of 'Echo.__getitem__' carries 0 of its 1 compile-time arguments",
    );

    let mut extra = lower_linked_source(NONGENERIC);
    instantiated_args(accessor_call(&mut extra, "main", "Box.__getitem__", 2))
        .expect("an accessor call")
        .push(TyArg::Ty(Ty::int()));
    expect_finding(&extra, "call of instance 'Box.__getitem__");
}

/// A subscript naming an accessor is the `call` of that accessor, as
/// upstream's subscript is the `kgen.call` of its `__getitem__` or
/// `__setitem__`, so the verifier rejects a getter, multi-index getter, or
/// setter subscript kept in its subscript form, with or without its
/// accessor named.
#[test]
fn verifier_rejects_a_subscript_that_names_an_accessor() {
    let source = "@fieldwise_init\nstruct Access:\n    var value: Int\n    def __getitem__(self, index: Int) -> Int:\n        return self.value\n    def __getitem__(self, row: Int, column: Int) -> Int:\n        return self.value\n    def __setitem__(mut self, row: Int, column: Int, value: Int):\n        self.value = value\n\ndef main():\n    var access = Access(1)\n    print(access[0])\n    print(access[0, 0])\n    access[0, 0] = 1\n";
    let valid = lower_source(source);
    assert_eq!(verify(&valid), Vec::<String>::new());
    let contract = |target: &FuncRef| {
        Box::new(mojito::mir::MirSubscriptCall {
            target: target.0.clone(),
            raises: None,
            result_ty: Ty::int(),
            receiver_requires_place: false,
            receiver_convention: None,
            arguments: Vec::new(),
            capture_accesses: Vec::new(),
            reference_result: None,
            param_arg_regs: Vec::new(),
            param_decls: Vec::new(),
            instantiated_args: Vec::new(),
            refined_bound: None,
        })
    };
    let subscript = |accessor: &str, operands: usize, named: bool, needle: &str| {
        let mut mir = valid.clone();
        let instruction = accessor_call(&mut mir, "main", accessor, operands);
        let (dest, call, args) = match &*instruction {
            MirInstr::Call {
                dest, func, args, ..
            } => Some((*dest, contract(func), args.clone())),
            _ => None,
        }
        .expect("an accessor call");
        let indexes = |range: std::ops::Range<usize>| {
            args[range]
                .iter()
                .map(|register| MirSubscriptArg::Index(*register))
                .collect()
        };
        let kept = match (accessor, operands) {
            ("Access.__setitem__", _) => MirInstr::MultiSet {
                receiver: args[0],
                args: indexes(1..3),
                value: args[3],
                call,
                value_slot: None,
            },
            (_, 2) => MirInstr::Index {
                dest,
                base: args[0],
                index: args[1],
                call: Some(call),
                intrinsic: None,
            },
            _ => MirInstr::MultiIndex {
                dest,
                object: args[0],
                args: indexes(1..3),
                call: named.then_some(call),
            },
        };
        *instruction = kept;
        expect_finding(&mir, needle);
    };
    subscript(
        "Access.__getitem__",
        2,
        true,
        "keeps the subscript `index.get` of `Access.__getitem__",
    );
    subscript(
        "Access.__getitem__",
        3,
        true,
        "keeps the subscript `index.multi` of `Access.__getitem__",
    );
    subscript(
        "Access.__getitem__",
        3,
        false,
        "keeps the subscript `index.multi`, which the emitter names as the call of its accessor",
    );
    subscript(
        "Access.__setitem__",
        4,
        true,
        "keeps the subscript `index.multi_set` of `Access.__setitem__",
    );
}

#[test]
fn verifier_rejects_missing_and_mistyped_intrinsic_subscripts() {
    // A lane read is `simd.extract`; a compile-time list subscript of the
    // vector, or one naming no dispatch, is rejected.
    let lane_read_as = |intrinsic: Option<MirIntrinsicSubscript>| {
        let mut mir = lower_linked_source(
            "def main():\n    var lanes = SIMD[DType.int, 2](1, 2)\n    print(Int(mlir_value=__mlir_op.`pop.simd.extractelement`(lanes._mlir_value, Int(0)._mlir_value)))\n",
        );
        let instruction = mir
            .functions
            .iter_mut()
            .flat_map(|(_, function)| leaf_instructions_mut(&mut function.body))
            .find(|instruction| matches!(instruction, MirInstr::SimdExtract { .. }))
            .expect("SIMD lane read lowered");
        let MirInstr::SimdExtract { dest, value, index } = *instruction else {
            unreachable!();
        };
        *instruction = MirInstr::Index {
            dest,
            base: value,
            index,
            call: None,
            intrinsic,
        };
        mir
    };
    expect_finding(
        &lane_read_as(Some(MirIntrinsicSubscript::ComptimeList)),
        "ComptimeList is incompatible with checked base type",
    );
    expect_finding(
        &lane_read_as(None),
        "index operation must carry exactly one",
    );
}

#[test]
fn verifier_types_simd_lane_instructions() {
    // `main` spells the op, so its operands are closed (`SIMD.select`'s own
    // body is generic over its lanes).
    let mut mir = lower_linked_source(
        "def main():\n    var v = SIMD[DType.int32, 4](1, 2, 3, 4)\n    var m = v.gt(2)\n    print(SIMD[DType.int32, 4](mlir_value=__mlir_op.`pop.simd.select`(m._mlir_value, v._mlir_value, v._mlir_value)))\n",
    );
    let select = mir
        .functions
        .iter_mut()
        .filter(|(name, _)| name == "main")
        .flat_map(|(_, function)| leaf_instructions_mut(&mut function.body))
        .find(|instruction| matches!(instruction, MirInstr::SimdSelect { .. }))
        .expect("SIMD select lowered");
    if let MirInstr::SimdSelect { mask, on_true, .. } = select {
        *mask = *on_true;
    }
    expect_finding(&mir, "simd.select mask has DType.int32 lanes, not bool");
}

#[test]
fn verifier_reads_simd_lane_operands_as_storage() {
    let source = "def main():\n    var v = SIMD[DType.int32, 4](1, 2, 3, 4)\n    print(Int32(mlir_value=__mlir_op.`pop.simd.extractelement`(v._mlir_value, Int(1)._mlir_value)))\n";
    let mir = lower_linked_source(source);
    let main_errors: Vec<String> = verify(&mir)
        .into_iter()
        .filter(|error| error.contains("'main'"))
        .collect();
    assert!(main_errors.is_empty(), "{main_errors:?}");

    // Its index is an `Int`'s `!kgen.scalar<index>` storage, never the
    // builtin `index`.
    let mut builtin_index = mir.clone();
    let (_, main) = builtin_index
        .functions
        .iter_mut()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let index = leaf_instructions_mut(&mut main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::SimdExtract { index, .. } => Some(*index),
            _ => None,
        })
        .expect("SIMD lane read lowered");
    main.reg_types.insert(index.0, mojito::types::Ty::index());
    expect_finding(
        &builtin_index,
        "simd.extract index is not a !kgen.scalar<index>",
    );

    // Upstream's `pop.simd.extractelement` verifies a `!pop.simd` operand,
    // never the `SIMD` struct around it.
    let mut struct_operand = mir;
    let (_, main) = struct_operand
        .functions
        .iter_mut()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let vector = leaf_instructions_mut(&mut main.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::SimdExtract { value, .. } => Some(*value),
            _ => None,
        })
        .expect("SIMD lane read lowered");
    let structure = mojito::types::storage_simd(&main.reg_types[&vector.0])
        .expect("the lane read's vector is its !kgen.simd storage");
    main.reg_types.insert(vector.0, structure);
    expect_finding(
        &struct_operand,
        "simd.extract vector is the struct SIMD[DType.int32, 4], not its !kgen.simd storage",
    );
}

#[test]
fn verifier_types_select() {
    let mut mir = lower_linked_source(
        "def main():\n    var c = 3 > 2\n    print(__mlir_op.`pop.select`(c.__mlir_bool__(), Int(1), Int(2)))\n",
    );
    let select = mir
        .functions
        .iter_mut()
        .filter(|(name, _)| name == "main")
        .flat_map(|(_, function)| leaf_instructions_mut(&mut function.body))
        .find(|instruction| matches!(instruction, MirInstr::Select { .. }))
        .expect("select lowered");
    if let MirInstr::Select {
        condition, on_true, ..
    } = select
    {
        *condition = *on_true;
    }
    expect_finding(
        &mir,
        "select condition has type Int, not a one-lane bool vector",
    );
}

#[test]
fn verifier_checks_llvm_intrinsic_calls() {
    let lowered = || {
        lower_linked_source(
            "def main():\n    var x = Int32(7)\n    print(__mlir_op.`pop.call_llvm_intrinsic`[intrin=\"llvm.ctpop\".value, _type=Int32, hasSideEffects=False.__mlir_i1__()](x))\n",
        )
    };
    let with_call = |edit: &dyn Fn(&mut MirInstr)| {
        let mut mir = lowered();
        let call = mir
            .functions
            .iter_mut()
            .filter(|(name, _)| name == "main")
            .flat_map(|(_, function)| leaf_instructions_mut(&mut function.body))
            .find(|instruction| matches!(instruction, MirInstr::CallLlvmIntrinsic { .. }))
            .expect("LLVM intrinsic call lowered");
        edit(call);
        mir
    };
    let concrete_finding = |mir: &MirProgram, needle: &str| {
        let errors = mojito::mir::verify::verify_concrete(mir);
        assert!(
            errors.iter().any(|error| error.contains(needle)),
            "expected a finding containing '{needle}', got {errors:?}"
        );
    };
    assert!(
        !mojito::mir::verify::verify_concrete(&lowered())
            .iter()
            .any(|error| error.contains("intrinsic") && error.contains("'main'")),
        "a closed call in the table is concrete"
    );
    concrete_finding(
        &with_call(&|call| {
            if let MirInstr::CallLlvmIntrinsic { intrinsic, .. } = call {
                *intrinsic = Const::Value(CtValue::KgenString("llvm.x86.sse.stmxcsr".to_string()));
            }
        }),
        "which is no LLVM intrinsic Mojito computes",
    );
    concrete_finding(
        &with_call(&|call| {
            if let MirInstr::CallLlvmIntrinsic { spread, .. } = call {
                *spread = Some(0);
            }
        }),
        "keeps an LLVM intrinsic call's pack spread",
    );
    expect_finding(
        &with_call(&|call| {
            if let MirInstr::CallLlvmIntrinsic { spread, .. } = call {
                *spread = Some(0);
            }
        }),
        "llvm.intrinsic spreads the non-pack Int32",
    );
}

/// A call of a reference-returning accessor is checked as any method call:
/// its destination is a reference to the accessor's declared result, never
/// the result's value or a reference to another type.
#[test]
fn verifier_rejects_a_mistyped_reference_accessor_result() {
    let source = "@fieldwise_init\nstruct Item:\n    var value: Int\n\n@fieldwise_init\nstruct Box:\n    var item: Item\n    def __getitem__(ref self, index: Int) -> ref[origin_of(self.item)] Item:\n        return self.item\n\ndef main():\n    var box = Box(Item(1))\n    print(box[0].value)\n";
    let valid = lower_source(source);
    assert_eq!(verify(&valid), Vec::<String>::new());
    let retyped = |result: &dyn Fn(Ty) -> Ty| {
        let mut mir = valid.clone();
        let dest = match accessor_call(&mut mir, "main", "Box.__getitem__", 2) {
            MirInstr::Call { dest, .. } => Some(*dest),
            _ => None,
        }
        .expect("an accessor call");
        let main = function_named(&mut mir, "main");
        let referent = match main.reg_types[&dest.0].kind() {
            TyKind::Ref(reference) => Some(reference.referent.clone()),
            _ => None,
        }
        .expect("a reference result");
        main.reg_types.insert(dest.0, result(referent));
        mir
    };
    expect_finding(
        &retyped(&|referent| referent),
        "method-call result ABI does not match 'Box.__getitem__'",
    );
    expect_finding(
        &retyped(&|_| reference_ty(Ty::string_literal_of("s"), mojito::Mutability::Immutable)),
        "method-call result ABI does not match 'Box.__getitem__'",
    );
}

#[test]
fn verifier_rejects_unprotected_raising_accessor_calls() {
    let source = "struct Columns:\n    var n: Int\n    def __init__(out self, start: NoneType, end: NoneType, stride: NoneType, __slice_literal__: NoneType = None):\n        self.n = 0\n\n@fieldwise_init\nstruct Access:\n    var value: Int\n    def __getitem__(self, index: Int) raises -> Int:\n        raise Error(\"index\")\n    def __getitem__(self, columns: Columns) raises -> Int:\n        raise Error(\"slice\")\n    def __getitem__(self, row: Int, column: Int) raises -> Int:\n        raise Error(\"multi\")\n    def __setitem__(mut self, row: Int, column: Int, value: Int) raises:\n        raise Error(\"set\")\n\ndef main() raises:\n    var access = Access(0)\n    print(access[0])\n    print(access[:])\n    print(access[0, 0])\n    access[0, 0] = 1\n";
    let mut mir = lower_source(source);
    let (_, main) = mir
        .functions
        .iter_mut()
        .find(|(name, _)| name == "main")
        .expect("main lowered");
    let accessor_calls = leaf_instructions_mut(&mut main.body)
        .into_iter()
        .filter(|instruction| {
            matches!(
                instruction,
                MirInstr::Call { func, raises: Some(_), .. } if func.0.starts_with("Access.__")
            )
        })
        .count();
    assert_eq!(
        accessor_calls, 4,
        "each subscript is a raising accessor call"
    );
    let declaration = mir
        .declarations
        .functions
        .iter_mut()
        .find(|declaration| declaration.lowered_name == "main")
        .expect("main is declared");
    declaration.raises = false;
    declaration.error_ty = None;
    let errors = verify(&mir);
    let unprotected = errors
        .iter()
        .filter(|error| error.contains("unprotected raising call"))
        .count();
    assert_eq!(unprotected, 4, "{errors:?}");
}

#[test]
fn verifier_rejects_an_invalid_constant_tuple_projection() {
    let mut place = MirPlace::root(
        0,
        Some(TyKind::Tuple(vec![Ty::int(), Ty::string_literal_of("s")]).into()),
    );
    place.project(Proj::ConstIndex(2), Ty::int());
    let f = function(
        block(
            vec![MirInstr::LoadPlace {
                dest: Reg(0),
                place,
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(0, Ty::int())],
    );
    expect_finding(&program(f), "projects Tuple element 2 out of 2");
}

#[test]
fn verifier_checks_constant_array_element_projections() {
    let array = |index: usize, element: Ty| {
        let mut place = MirPlace::root(
            0,
            Some(
                TyKind::PopArray {
                    size: mojito::types::ArraySize::Known(2),
                    element: Ty::int(),
                }
                .into(),
            ),
        );
        place.project(Proj::ConstIndex(index), element.clone());
        program(function(
            block(
                vec![MirInstr::LoadPlace {
                    dest: Reg(0),
                    place,
                }],
                MirTerm::Return(None),
            ),
            1,
            &[(0, element)],
        ))
    };
    let errors = verify(&array(1, Ty::int()));
    assert!(
        !errors.iter().any(|error| error.contains("array element")),
        "{errors:?}"
    );
    expect_finding(&array(2, Ty::int()), "projects array element 2 out of 2");
    expect_finding(
        &array(0, Ty::bool()),
        "place array element 0 typed Bool, declared Int",
    );
}

#[test]
fn verifier_rejects_malformed_dynamic_place_projections() {
    let pointer = Ty::pointer(
        Ty::int(),
        mojito::Origin::Untracked { mutable: true },
        &mojito::Mutability::Mutable,
        mojito::types::AddressSpaceSlot::GENERIC,
    );

    let mut wrong_element = MirPlace::root(0, Some(pointer.clone()));
    wrong_element.project(Proj::Index(Reg(0)), Ty::string_literal_of("s"));
    let wrong_element = function(
        block(
            vec![MirInstr::LoadPlace {
                dest: Reg(1),
                place: wrong_element,
            }],
            MirTerm::Return(None),
        ),
        2,
        &[(0, Ty::int()), (1, Ty::string_literal_of("s"))],
    );
    expect_finding(
        &program(wrong_element),
        "place dynamic element typed StringLiteral",
    );

    let mut wrong_index = MirPlace::root(0, Some(pointer));
    wrong_index.project(Proj::Index(Reg(0)), Ty::int());
    let wrong_index = function(
        block(
            vec![MirInstr::LoadPlace {
                dest: Reg(1),
                place: wrong_index,
            }],
            MirTerm::Return(None),
        ),
        2,
        &[(0, Ty::string_literal_of("s")), (1, Ty::int())],
    );
    expect_finding(&program(wrong_index), "has non-Indexer type StringLiteral");

    // An `Int` is a width-one `SIMD`, whose lane a subscript reads.
    let mut non_indexed = MirPlace::root(0, Some(Ty::bool()));
    non_indexed.project(Proj::Index(Reg(0)), Ty::int());
    let non_indexed = function(
        block(
            vec![MirInstr::LoadPlace {
                dest: Reg(1),
                place: non_indexed,
            }],
            MirTerm::Return(None),
        ),
        2,
        &[(0, Ty::int()), (1, Ty::int())],
    );
    expect_finding(
        &program(non_indexed),
        "dynamic element projection requires checked indexed storage",
    );
}

#[test]
fn verifier_rejects_malformed_interior_loan_metadata() {
    let empty = function(
        block(
            vec![MirInstr::EstablishLoans {
                reference: 0,
                loans: Vec::new(),
                marker: Reg(0),
                dest_interior: None,
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(0, Ty::none())],
    );
    expect_finding(&program(empty), "loan generation has no owner loans");

    let malformed = function(
        block(
            vec![MirInstr::EstablishLoans {
                reference: 0,
                loans: vec![MirLoan {
                    place: MirPlace::root(0, Some(Ty::int())),
                    mutable: true,
                    interior: Some(MirInteriorOrigin {
                        root: 0,
                        path: vec![mojito::OriginSeg::Field("value".to_string())],
                    }),
                    shared: false,
                    setup: false,
                }],
                marker: Reg(0),
                dest_interior: None,
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(0, Ty::none())],
    );
    expect_finding(&program(malformed), "has no interior segment");

    let immutable = reference_ty(Ty::int(), mojito::Mutability::Immutable);
    let mut escalated = function(
        block(
            vec![MirInstr::EstablishLoans {
                reference: 0,
                loans: vec![MirLoan {
                    place: MirPlace::root(0, Some(immutable.clone())),
                    mutable: true,
                    interior: None,
                    shared: false,
                    setup: false,
                }],
                marker: Reg(0),
                dest_interior: None,
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(0, Ty::none())],
    );
    // Slot 0 is a `ref` binding of an immutable reference: a slot only
    // typed as one holds a `!lit.ref` value, which lends no capability.
    escalated.var_tys.insert(0, immutable);
    escalated.ref_bindings.insert(0);
    expect_finding(
        &program(escalated),
        "mutable loan recovers permission unavailable through its source capability",
    );

    let mismatched_root = function(
        block(
            vec![MirInstr::EstablishLoans {
                reference: 0,
                loans: vec![MirLoan {
                    place: MirPlace::root(0, Some(Ty::int())),
                    mutable: false,
                    interior: Some(MirInteriorOrigin {
                        root: 1,
                        path: vec![mojito::OriginSeg::Interior("element".into())],
                    }),
                    shared: false,
                    setup: false,
                }],
                marker: Reg(0),
                dest_interior: None,
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(0, Ty::none())],
    );
    expect_finding(
        &program(mismatched_root),
        "executable place roots at slot 0",
    );

    let unnamed_refresh = function(
        block(
            vec![MirInstr::InvalidateInteriors {
                base: MirInteriorOrigin {
                    root: 0,
                    path: Vec::new(),
                },
                except: None,
                include_base_generation: true,
                marker: Reg(0),
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(0, Ty::none())],
    );
    expect_finding(
        &program(unnamed_refresh),
        "inclusive interior invalidation has no named interior generation",
    );
}

#[test]
fn verifier_rejects_an_undeclared_lifted_closure_target() {
    let f = function(
        block(
            vec![MirInstr::MakeClosure {
                dest: Reg(0),
                function: SymbolRef::new("missing$nested".to_string()),
                captured: Vec::new(),
                captures: Vec::new(),
                arguments: Vec::new(),
            }],
            MirTerm::Return(None),
        ),
        1,
        &[(0, Ty::int())],
    );
    expect_finding(&program(f), "undeclared lifted function 'missing$nested'");
}

#[test]
fn verifier_rejects_a_top_level_try_yield() {
    let f = function(block(Vec::new(), MirTerm::TryYield(Vec::new())), 0, &[]);
    expect_finding(&program(f), "`try.yield` outside the region it ends");
}

#[test]
fn verifier_rejects_a_non_bool_if_condition() {
    let arm = || block(Vec::new(), MirTerm::Yield(Vec::new()));
    let f = function(
        block(
            vec![
                MirInstr::Const {
                    dest: Reg(0),
                    k: Const::Int(1),
                },
                MirInstr::If {
                    results: Vec::new(),
                    cond: Reg(0),
                    then: Box::new(arm()),
                    elifs: Vec::new(),
                    else_args: Vec::new(),
                    orelse: Box::new(arm()),
                },
            ],
            MirTerm::Return(None),
        ),
        1,
        &[(0, Ty::int())],
    );
    expect_finding(&program(f), "`if` condition has type Int");
}

#[test]
fn verifier_rejects_return_type_mismatches() {
    let f = function(
        block(
            vec![MirInstr::Const {
                dest: Reg(0),
                k: Const::Str("no".to_string()),
            }],
            MirTerm::Return(Some(Reg(0))),
        ),
        1,
        &[(0, Ty::string_literal_of("s"))],
    );
    expect_finding(
        &program(f),
        "return of StringLiteral[\"s\"] from a function returning Int",
    );
}

#[test]
fn verifier_rejects_runtime_pack_types_in_function_body_slots() {
    let mut f = function(block(Vec::new(), MirTerm::Return(None)), 0, &[]);
    f.var_tys.insert(
        0,
        TyKind::RuntimePack(vec![Ty::int(), Ty::string_literal_of("s")]).into(),
    );
    expect_finding(&program(f), "retains ABI-only RuntimePack type");
}

#[test]
fn verifier_rejects_unprotected_raises_in_nonraising_functions() {
    let f = function(
        block(
            vec![MirInstr::Const {
                dest: Reg(0),
                k: Const::Str("boom".to_string()),
            }],
            MirTerm::ErrorReturn,
        ),
        1,
        &[(0, Ty::string_literal_of("s"))],
    );
    expect_finding(&program(f), "unprotected raise in nonraising function");
}

#[test]
fn verifier_rejects_mismatched_declared_call_arguments() {
    let f = function(
        block(
            vec![
                MirInstr::Const {
                    dest: Reg(0),
                    k: Const::Str("no".to_string()),
                },
                MirInstr::Call {
                    dest: Reg(1),
                    func: FuncRef::named("callee"),
                    raises: None,
                    args: vec![Reg(0)],
                    param_arg_regs: Vec::new(),
                    capture_accesses: Vec::new(),
                    receiver: None,
                    instantiated_args: Vec::new(),
                    spread: None,
                    result: None,
                },
            ],
            MirTerm::Return(None),
        ),
        2,
        &[(0, Ty::string_literal_of("s")), (1, Ty::int())],
    );
    let mut prog = program(f);
    prog.declarations.functions.push(MirFunctionDeclaration {
        lowered_name: "callee".to_string(),
        param_names: vec!["x".to_string()],
        param_types: vec![Ty::int()],
        defaults: vec![None],
        required: vec![true],
        variadic: None,
        variadic_convention: None,
        variadic_index: None,
        kw_variadic: None,
        kw_variadic_convention: None,
        positional_only: None,
        keyword_only: None,
        param_decls: Vec::new(),
        has_receiver: false,
        receiver_convention: None,
        param_conventions: vec![None],
        ret_ty: Ty::int(),
        returns_reference: false,
        result_convention: mojito::checked::ResultConvention::Direct,
        raises: false,
        error_ty: None,
        ref_params: vec![false],
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: mojito_checked::declaration::InlineLevel::default(),
        provenance: mojito_checked::declaration::FunctionProvenance::default(),
    });
    expect_finding(
        &prog,
        "argument 0 of 'callee' has type StringLiteral[\"s\"], declared Int",
    );
    prog.declarations.functions[0].param_conventions.clear();
    expect_finding(&prog, "has 0 parameter conventions, expected 1");
}

#[test]
fn verifier_rejects_malformed_direct_compile_time_arguments() {
    use mojito::mir::MirFunctionDeclaration;
    let declaration = value_parameter("n", Ty::int());
    let f = function(
        block(
            vec![MirInstr::Call {
                dest: Reg(1),
                func: FuncRef::named("callee"),
                raises: None,
                args: Vec::new(),
                capture_accesses: Vec::new(),
                param_arg_regs: vec![MirParamArg {
                    name: Some("n".to_string()),
                    value: Some(Reg(0)),
                    expr: None,
                }],
                receiver: None,
                instantiated_args: Vec::new(),
                spread: None,
                result: None,
            }],
            MirTerm::Return(None),
        ),
        2,
        &[(0, Ty::string_literal_of("s")), (1, Ty::int())],
    );
    let mut prog = program(f);
    prog.declarations.functions.push(MirFunctionDeclaration {
        lowered_name: "callee".to_string(),
        param_names: Vec::new(),
        param_types: Vec::new(),
        defaults: Vec::new(),
        required: Vec::new(),
        variadic: None,
        variadic_convention: None,
        variadic_index: None,
        kw_variadic: None,
        kw_variadic_convention: None,
        positional_only: None,
        keyword_only: None,
        param_decls: vec![declaration],
        has_receiver: false,
        receiver_convention: None,
        param_conventions: Vec::new(),
        ret_ty: Ty::int(),
        returns_reference: false,
        result_convention: mojito::checked::ResultConvention::Direct,
        raises: false,
        error_ty: None,
        ref_params: Vec::new(),
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: mojito_checked::declaration::InlineLevel::default(),
        provenance: mojito_checked::declaration::FunctionProvenance::default(),
    });
    // A call's compile-time argument is an attribute: its slot holds no
    // register, whatever the register's type.
    expect_finding(
        &prog,
        "compile-time argument 'n' holds a run-time register; the call carries it in its instantiated arguments",
    );
    expect_finding(&prog, "register type StringLiteral[\"s\"], declared Int");

    // An argument binds the declaration it names, never a position: one
    // naming none is rejected, and so is a second naming the same one.
    let MirInstr::Call { param_arg_regs, .. } = &mut *prog.functions[0].1.body.instrs[0] else {
        unreachable!()
    };
    param_arg_regs[0].name = None;
    expect_finding(
        &prog,
        "compile-time argument does not match a parameter declaration",
    );
    let MirInstr::Call { param_arg_regs, .. } = &mut *prog.functions[0].1.body.instrs[0] else {
        unreachable!()
    };
    *param_arg_regs = vec![
        MirParamArg {
            name: Some("n".to_string()),
            value: None,
            expr: None,
        };
        2
    ];
    expect_finding(
        &prog,
        "compile-time parameter 'n' is supplied more than once",
    );

    // A value slot no instantiated argument holds is rejected.
    let MirInstr::Call { param_arg_regs, .. } = &mut *prog.functions[0].1.body.instrs[0] else {
        unreachable!()
    };
    param_arg_regs.truncate(1);
    expect_finding(&prog, "value parameter 'n' has no instantiated argument");

    let MirInstr::Call { param_arg_regs, .. } = &mut *prog.functions[0].1.body.instrs[0] else {
        unreachable!()
    };
    param_arg_regs.clear();
    expect_finding(
        &prog,
        "required compile-time value parameter 'n' is missing",
    );
}

#[test]
fn verifier_checks_compile_time_arguments_under_the_call_and_receiver_arguments() {
    // `h`'s declared contract names the earlier parameter `d` (free) or the
    // receiver's `Self.dtype` (method, on a struct or on `SIMD`): each
    // register is checked against it closed under those arguments.
    const FREE: &str = "def run[d: DType, h: def(SIMD[d, 2]) thin -> None]():\n    h(SIMD[d, 2](1, 2))\n\ndef show(v: SIMD[DType.int32, 2]):\n    print(v)\n\ndef main():\n    run[DType.int32, show]()\n";
    const METHOD: &str = "struct C[dtype: DType]:\n    def __init__(out self):\n        pass\n\n    def run[h: def(Scalar[Self.dtype]) thin -> None](self):\n        h(Scalar[Self.dtype](3))\n\ndef show(v: Scalar[DType.int32]):\n    print(v)\n\ndef main():\n    C[DType.int32]().run[show]()\n";
    const SIMD_METHOD: &str = "def addi[width: Int](lhs: SIMD[DType.int32, width], rhs: SIMD[DType.int32, width]) -> SIMD[DType.int32, width]:\n    return lhs + rhs\n\ndef main():\n    print(SIMD[DType.int32, 4](1, 2, 3, 4).reduce[addi, 2]())\n";
    assert_eq!(verify(&lower_linked_source(FREE)), Vec::<String>::new());
    assert_eq!(verify(&lower_linked_source(METHOD)), Vec::<String>::new());
    assert_eq!(
        verify(&lower_linked_source(SIMD_METHOD)),
        Vec::<String>::new()
    );
}

#[test]
fn verifier_rejects_malformed_indirect_compile_time_arguments() {
    let declarations = vec![value_parameter("n", Ty::int())];
    let callable = generic_callable(declarations.clone());
    let f = function(
        block(
            vec![MirInstr::CallIndirect {
                dest: Reg(2),
                callee: Reg(0),
                resolved: None,
                raises: None,
                args: Vec::new(),
                capture_accesses: Vec::new(),
                param_arg_regs: vec![MirParamArg {
                    name: Some("n".to_string()),
                    value: Some(Reg(1)),
                    expr: None,
                }],
                param_decls: declarations,
                instantiated_contract: None,
                instantiated_args: Vec::new(),
                spread: None,
            }],
            MirTerm::Return(None),
        ),
        3,
        &[
            (0, callable),
            (1, Ty::string_literal_of("s")),
            (2, Ty::int()),
        ],
    );
    let mut prog = program(f);
    expect_finding(&prog, "compile-time argument 'n' holds a run-time register");
    expect_finding(&prog, "register type StringLiteral[\"s\"], declared Int");
    expect_finding(
        &prog,
        "a call through a generic callable carries no instantiation",
    );

    let MirInstr::CallIndirect {
        param_arg_regs,
        param_decls,
        ..
    } = &mut *prog.functions[0].1.body.instrs[0]
    else {
        unreachable!()
    };
    param_arg_regs.clear();
    param_decls.clear();
    expect_finding(
        &prog,
        "compile-time parameter metadata does not match its callable contract",
    );
}

#[test]
fn verifier_accepts_an_indirect_call_carrying_its_instantiation() {
    // `F[3]()` through `F: def[n: Int]() thin -> Int` binds `n` as Mojo's
    // `#kgen.bind_params(F, 3)`: the closed argument has no register.
    let declarations = vec![value_parameter("n", Ty::int())];
    let callable = generic_callable(declarations.clone());
    let TyKind::GenericFunc(generic) = callable.kind() else {
        unreachable!()
    };
    let instantiated: Ty = TyKind::Func(Box::new(generic.func.clone())).into();
    let f = function(
        block(
            vec![MirInstr::CallIndirect {
                dest: Reg(1),
                callee: Reg(0),
                resolved: None,
                raises: None,
                args: Vec::new(),
                capture_accesses: Vec::new(),
                param_arg_regs: vec![MirParamArg {
                    name: Some("n".to_string()),
                    value: None,
                    expr: None,
                }],
                param_decls: declarations,
                instantiated_contract: Some(instantiated),
                instantiated_args: vec![TyArg::value(CtValue::Int(3))],
                spread: None,
            }],
            MirTerm::Return(None),
        ),
        2,
        &[(0, callable), (1, Ty::int())],
    );
    assert_eq!(verify(&program(f)), Vec::<String>::new());
}

#[test]
fn verifier_rejects_a_compile_time_register_on_any_call() {
    // A bracket argument over the caller's binders (`twice[k]()`,
    // `twice[k + 1]()`), one converted by `@implicit` (`dbl[4](x)`), and
    // one passed through a trait bound (`a.pick[k + 1]()`) is the call's
    // attribute alone, as `kgen.call`'s callee carries every parameter: no
    // slot holds a register.
    const SOURCE: &str = "def twice[n: Int]() -> Int:\n    return n * 2\n\ndef d[k: Int]() -> Int:\n    return twice[k]() + twice[k + 1]()\n\ndef dbl[w: SIMDLength](x: SIMD[DType.float32, w]) -> SIMD[DType.float32, w]:\n    return x + x\n\ntrait Picker:\n    def pick[n: Int](self) -> Int: ...\n\n@fieldwise_init\nstruct P(Picker):\n    var x: Int\n    def pick[n: Int](self) -> Int:\n        return self.x + n\n\ndef use_it[T: Picker, k: Int](a: T) -> Int:\n    return a.pick[k + 1]()\n\ndef main():\n    print(d[3]())\n    print(dbl[4](SIMD[DType.float32, 4](1.5)))\n    print(use_it[k=4](P(1)))\n";
    let mut prog = lower_linked_source(SOURCE);
    assert_eq!(verify(&prog), Vec::<String>::new());
    // A trait-dispatch call reaches no compile-time argument check of its
    // callee's, so the rule holds before any resolution.
    let (_, use_it) = prog
        .functions
        .iter_mut()
        .find(|(name, _)| name == "use_it")
        .expect("use_it lowered");
    let slot = leaf_instructions_mut(&mut use_it.body)
        .into_iter()
        .find_map(|instruction| match instruction {
            MirInstr::CallParam { param_arg_regs, .. } => param_arg_regs.first_mut(),
            _ => None,
        })
        .expect("the trait-dispatch `pick` call");
    slot.value = Some(Reg(0));
    expect_finding(
        &prog,
        "compile-time argument 'n' holds a run-time register; the call carries it in its instantiated arguments",
    );
}

#[test]
fn verifier_rejects_an_initializer_witness_unlike_its_result() {
    // `Ts[k]()` calls the witness of its element's initializer, which
    // takes no receiver and builds its destination's type.
    let mut prog = lower_linked_source(include_str!(
        "../assets/ok/comptime_for_element_alias_index.mojo"
    ));
    assert_eq!(verify(&prog), Vec::<String>::new());
    fn witness(prog: &mut MirProgram) -> &mut mojito::mir::MirWitness {
        let (_, build) = prog
            .functions
            .iter_mut()
            .find(|(name, _)| name == "build")
            .expect("build lowered");
        leaf_instructions_mut(&mut build.body)
            .into_iter()
            .find_map(|instruction| match instruction {
                MirInstr::CallParam {
                    callee, recv: None, ..
                } => Some(&mut **callee),
                _ => None,
            })
            .expect("the pack element construction")
    }
    let element = witness(&mut prog);
    assert!(matches!(element.ty.kind(), TyKind::Dependent(_)));
    element.ty = Ty::int();
    expect_finding(
        &prog,
        "initializer witness call's type value Int is not its destination's type",
    );
}

#[test]
fn verifier_substitutes_retained_dependent_callable_arguments() {
    let declarations = vec![value_parameter("index", Ty::int())];
    let f = function(
        block(
            vec![MirInstr::CallIndirect {
                dest: Reg(3),
                callee: Reg(0),
                resolved: None,
                raises: None,
                args: vec![Reg(2)],
                capture_accesses: Vec::new(),
                param_arg_regs: vec![MirParamArg {
                    name: Some("index".to_string()),
                    value: None,
                    expr: None,
                }],
                param_decls: declarations,
                instantiated_contract: Some(concrete_callable(Ty::int())),
                instantiated_args: vec![TyArg::value(CtValue::Int(0))],
                spread: None,
            }],
            MirTerm::Return(None),
        ),
        4,
        &[
            (0, dependent_generic_callable("index")),
            (2, Ty::int()),
            (3, Ty::none()),
        ],
    );
    let prog = program(f);
    assert_eq!(verify(&prog), Vec::<String>::new());
}

#[test]
fn verifier_rejects_corrupt_or_unbound_dependent_callable_indices() {
    let declarations = vec![value_parameter("index", Ty::int())];
    let f = function(
        block(
            vec![MirInstr::CallIndirect {
                dest: Reg(3),
                callee: Reg(0),
                resolved: None,
                raises: None,
                args: vec![Reg(2)],
                capture_accesses: Vec::new(),
                param_arg_regs: vec![MirParamArg {
                    name: Some("index".to_string()),
                    value: None,
                    expr: None,
                }],
                param_decls: declarations,
                instantiated_contract: Some(concrete_callable(Ty::int())),
                instantiated_args: vec![TyArg::value(CtValue::Int(1))],
                spread: None,
            }],
            MirTerm::Return(None),
        ),
        4,
        &[
            (0, dependent_generic_callable("index")),
            (1, Ty::int()),
            (2, Ty::int()),
            (3, Ty::none()),
        ],
    );
    let mut prog = program(f);
    expect_finding(
        &prog,
        "checker-instantiated callable contract does not match its retained generic arguments",
    );

    let MirInstr::CallIndirect {
        instantiated_contract,
        instantiated_args,
        ..
    } = &mut *prog.functions[0].1.body.instrs[0]
    else {
        unreachable!()
    };
    *instantiated_contract = None;
    instantiated_args.clear();
    prog.functions[0]
        .1
        .reg_types
        .insert(0, dependent_generic_callable("escaped"));
    expect_finding(
        &prog,
        "dependent index references unbound parameter(s): escaped",
    );
    expect_finding(
        &prog,
        "a call through a generic callable carries no instantiation",
    );
}

#[test]
fn verifier_rejects_corrupt_indirect_effect_and_reference_result_metadata() {
    let contract = TyKind::Func(Box::new(FuncTy {
        environment: mojito::CallableEnvironment::Thin,
        params: Vec::new(),
        names: Vec::new(),
        ret: Ty::int(),
        required: Vec::new(),
        variadic: None,
        variadic_convention: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: true,
        error: Some(Ty::string_literal_of("s")),
        conventions: Vec::new(),
        ref_params: Vec::new(),
        ref_return: Some(Box::new(mojito::origin::RefSig {
            origin: mojito::origin::SigOrigin::Static,
            mutability: mojito::origin::SigMutability::Mutable,
            address_space: mojito::types::AddressSpaceSlot::GENERIC,
        })),
        transfers: TransferSet::default(),
        defaults: None,
    }));
    let result = TyKind::Ref(mojito::RefTy {
        referent: Ty::int(),
        origin: mojito::Origin::Untracked { mutable: false },
        mutability: mojito::Mutability::Immutable,
        address_space: mojito::types::AddressSpaceSlot::GENERIC,
    });
    let f = function(
        block(
            vec![MirInstr::CallIndirect {
                dest: Reg(1),
                callee: Reg(0),
                resolved: None,
                raises: None,
                args: Vec::new(),
                capture_accesses: Vec::new(),
                param_arg_regs: Vec::new(),
                param_decls: Vec::new(),
                instantiated_contract: None,
                instantiated_args: Vec::new(),
                spread: None,
            }],
            MirTerm::Return(None),
        ),
        2,
        &[(0, contract.into()), (1, result.into())],
    );
    let prog = program(f);
    expect_finding(&prog, "raising metadata does not match");
    expect_finding(&prog, "reference result mutability does not match");
    expect_finding(&prog, "reference result origin does not match");
}

/// A call names no place table beside its operands, as upstream's
/// `lit.call` does not: its operands bind its callee's declaration, and a
/// call passing more operands than the declaration has parameters is
/// rejected.
#[test]
fn verifier_rejects_misaligned_call_operands() {
    use mojito::mir::MirFunctionDeclaration;
    let f = function(
        block(
            vec![
                MirInstr::Const {
                    dest: Reg(0),
                    k: Const::Int(1),
                },
                MirInstr::Call {
                    dest: Reg(1),
                    func: FuncRef::named("callee"),
                    raises: None,
                    args: vec![Reg(0)],
                    param_arg_regs: Vec::new(),
                    capture_accesses: Vec::new(),
                    receiver: None,
                    instantiated_args: Vec::new(),
                    spread: None,
                    result: None,
                },
            ],
            MirTerm::Return(None),
        ),
        2,
        &[(0, Ty::int()), (1, Ty::none())],
    );
    let mut prog = program(f);
    prog.declarations.functions.push(MirFunctionDeclaration {
        lowered_name: "callee".to_string(),
        param_names: Vec::new(),
        param_types: Vec::new(),
        defaults: Vec::new(),
        required: Vec::new(),
        variadic: None,
        variadic_convention: None,
        variadic_index: None,
        kw_variadic: None,
        kw_variadic_convention: None,
        positional_only: None,
        keyword_only: None,
        param_decls: Vec::new(),
        has_receiver: false,
        receiver_convention: None,
        param_conventions: Vec::new(),
        ret_ty: Ty::none(),
        returns_reference: false,
        result_convention: mojito::checked::ResultConvention::Direct,
        raises: false,
        error_ty: None,
        ref_params: Vec::new(),
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: mojito_checked::declaration::InlineLevel::default(),
        provenance: mojito_checked::declaration::FunctionProvenance::default(),
    });
    expect_finding(
        &prog,
        "the operands of 'callee' do not bind its declaration",
    );
}

#[test]
fn verifier_rejects_missing_or_value_step_iterator_result_adapters() {
    let source = include_str!("../assets/ok/generic_copyable_iterator_refinement.mojo");
    let mut missing = lower_linked_source(source);
    let call = missing
        .functions
        .iter_mut()
        .filter(|(name, _)| name == "first")
        .flat_map(|(_, function)| leaf_instructions_mut(&mut function.body))
        .find_map(|instruction| match instruction {
            MirInstr::CallParam {
                callee,
                result_adapter,
                ..
            } if callee.method() == "__next__" => Some(result_adapter),
            _ => None,
        })
        .expect("abstract iterator next");
    *call = None;
    expect_finding(
        &missing,
        "abstract value-returning __next__ call lacks its copy-reference adapter",
    );

    let mut concrete = lower_linked_source(source);
    let call = concrete
        .functions
        .iter_mut()
        .filter(|(name, _)| name == "first")
        .flat_map(|(_, function)| leaf_instructions_mut(&mut function.body))
        .find_map(|instruction| match instruction {
            MirInstr::CallParam { callee, .. } if callee.method() == "__next__" => {
                Some(&mut callee.requirement)
            }
            _ => None,
        })
        .expect("abstract iterator next");
    *call = SymbolRef::new("IntRefIter.__len__".to_string());
    expect_finding(
        &concrete,
        "copy-reference result adapter is not attached to a value-yielding __next__ call",
    );
    expect_finding(
        &concrete,
        "witness call names no requirement 'IntRefIter.__len__'",
    );
}

#[test]
fn verifier_rejects_a_missing_abstract_next_method_adapter() {
    let source = include_str!("../conformance/fixtures/copyable_iterator_refinement.mojo");
    let mut prog = lower_source(source);
    let adapter = prog
        .functions
        .iter_mut()
        .filter(|(name, _)| name == "take")
        .flat_map(|(_, function)| leaf_instructions_mut(&mut function.body))
        .find_map(|instruction| match instruction {
            MirInstr::CallParam {
                callee,
                result_adapter,
                ..
            } if callee.method() == "__next__" => Some(result_adapter),
            _ => None,
        })
        .expect("abstract __next__ method call");
    *adapter = None;
    expect_finding(
        &prog,
        "abstract value-returning __next__ call lacks its copy-reference adapter",
    );
}

#[test]
fn verifier_distinguishes_method_result_abi_from_a_reference_shaped_value() {
    let result_ty = reference_ty(Ty::int(), mojito::Mutability::Immutable);
    let TyKind::Ref(reference) = result_ty.kind() else {
        unreachable!("reference_ty constructs TyKind::Ref")
    };
    let abstract_next = |reference_result, result_adapter| {
        function(
            block(
                vec![MirInstr::MethodCall {
                    dest: Reg(1),
                    recv: Reg(0),
                    method: "__next__".to_string(),
                    resolved: Some(SymbolRef::new("__trait_dispatch.__next__".to_string())),
                    raises: None,
                    reference_result,
                    result_adapter,
                    args: Vec::new(),
                    recv_writes: true,
                    receiver_convention: None,
                    capture_accesses: Vec::new(),
                    param_arg_regs: Vec::new(),
                    param_decls: Vec::new(),
                    instantiated_args: Vec::new(),
                    spread: None,
                    refined_bound: None,
                }],
                MirTerm::Return(None),
            ),
            2,
            &[
                (
                    0,
                    TyKind::Struct(SymbolRef::new("OpaqueIterator"), Vec::new()).into(),
                ),
                (1, result_ty.clone()),
            ],
        )
    };

    // A value-returning contract can have a reference-shaped Element. Its ABI
    // still needs the adapter because ABI is not inferred from the value type.
    let value_abi = program(abstract_next(
        None,
        Some(mojito::mir::MirResultAdapter::new(
            mojito::checked::CheckedResultAdapter::CopyIteratorReference,
        )),
    ));
    assert_eq!(verify(&value_abi), Vec::<String>::new());

    // A genuine abstract reference ABI carries its reference metadata and does
    // not use the value-result adapter.
    let reference_abi = program(abstract_next(Some(Box::new(reference.clone())), None));
    assert_eq!(verify(&reference_abi), Vec::<String>::new());
}

#[test]
fn verifier_rejects_corrupt_concrete_method_result_abis() {
    let reference_source = "@fieldwise_init\nstruct Box:\n    var value: Int\n    def get(ref self) -> ref[origin_of(self.value)] Int:\n        return self.value\n\ndef main():\n    var box = Box(1)\n    ref value = box.get()\n    print(value)\n";
    // The call's result register is the method's result ABI: a reference
    // for a reference-returning method, the value otherwise.
    let retype_result = |mir: &mut MirProgram, ty: Ty| {
        let main = function_named(mir, "main");
        let dest = leaf_instructions_mut(&mut main.body)
            .into_iter()
            .find_map(|instruction| match instruction {
                MirInstr::Call { dest, func, .. } if func.0.starts_with("Box.get") => Some(*dest),
                _ => None,
            })
            .expect("main calls Box.get");
        main.reg_types.insert(dest.0, ty);
    };
    let mut erased = lower_source(reference_source);
    retype_result(&mut erased, Ty::int());
    expect_finding(&erased, "method-call result ABI does not match 'Box.get'");

    let value_source = "@fieldwise_init\nstruct Box:\n    var value: Int\n    def get(self) -> Int:\n        return self.value\n\ndef main():\n    var box = Box(1)\n    print(box.get())\n";
    let mut fabricated = lower_source(value_source);
    retype_result(
        &mut fabricated,
        reference_ty(Ty::int(), mojito::Mutability::Immutable),
    );
    expect_finding(
        &fabricated,
        "method-call result ABI does not match 'Box.get'",
    );
}

#[test]
fn verifier_checks_stores_into_erased_instance_storage() {
    let with_environment = |environment| {
        let mut ty = concrete_callable(Ty::int());
        ty.update(|kind| {
            if let Some(FuncTy {
                environment: slot, ..
            }) = kind.as_func_mut()
            {
                *slot = environment;
            }
        });
        ty
    };
    let store = |storage: Ty, source: Ty| {
        program(function(
            block(
                vec![MirInstr::Store {
                    place: MirPlace::root(0, Some(storage)),
                    src: Reg(0),
                }],
                MirTerm::Return(None),
            ),
            1,
            &[(0, source)],
        ))
    };
    let clean = |prog: &MirProgram| assert_eq!(verify(prog), Vec::<String>::new());

    // A `ref` element slot takes a reference of any origin, or writes
    // through to its referent.
    let slot = reference_ty(Ty::int(), mojito::Mutability::Mutable);
    let mut elsewhere = slot.clone();
    elsewhere.update(|kind| {
        if let TyKind::Ref(reference) = kind {
            reference.origin = mojito::Origin::Unbound;
        }
    });
    clean(&store(slot.clone(), elsewhere));
    clean(&store(slot.clone(), Ty::int()));
    expect_finding(
        &store(
            slot,
            reference_ty(Ty::string_literal_of("s"), mojito::Mutability::Mutable),
        ),
        "store of ref[MutUntrackedOrigin] StringLiteral[\"s\"] into storage of type Int",
    );

    // A capturing closure fits unqualified callable storage; an unqualified
    // callable does not fit capturing storage.
    let capturing = with_environment(mojito::CallableEnvironment::Capturing(
        mojito::CaptureOriginSet::empty(),
    ));
    let unqualified = with_environment(mojito::CallableEnvironment::Default);
    clean(&store(unqualified.clone(), capturing.clone()));
    expect_finding(&store(capturing, unqualified), "store of def(");
}

#[test]
fn verifier_rejects_a_method_call_spread_of_a_non_pack_register() {
    let spread_call = |resolved: Option<String>| {
        program(function(
            block(
                vec![MirInstr::MethodCall {
                    dest: Reg(2),
                    recv: Reg(0),
                    method: "take".to_string(),
                    resolved: resolved.map(SymbolRef::new),
                    raises: None,
                    reference_result: None,
                    result_adapter: None,
                    args: vec![Reg(1)],
                    recv_writes: false,
                    receiver_convention: None,
                    capture_accesses: Vec::new(),
                    param_arg_regs: Vec::new(),
                    param_decls: Vec::new(),
                    instantiated_args: Vec::new(),
                    spread: Some(0),
                    refined_bound: None,
                }],
                MirTerm::Return(None),
            ),
            3,
            &[
                (0, TyKind::Struct(SymbolRef::new("Sink"), Vec::new()).into()),
                (1, Ty::int()),
                (2, Ty::none()),
            ],
        ))
    };
    expect_finding(
        &spread_call(Some("Sink.take".to_string())),
        "spread argument 0 has type Int, not a pack collector",
    );
    expect_finding(
        &spread_call(None),
        "unresolved method call spreads argument 0",
    );
}

#[test]
fn verifier_rejects_in_place_binding_without_its_producer() {
    let in_place = |producer: MirInstr| {
        program(function(
            block(
                vec![
                    producer,
                    MirInstr::DefVar {
                        var: 0,
                        src: Reg(0),
                        binding_ty: Some(Ty::int()),
                        in_place: true,
                    },
                ],
                MirTerm::Return(None),
            ),
            1,
            &[(0, Ty::int())],
        ))
    };
    expect_finding(
        &in_place(MirInstr::Const {
            dest: Reg(0),
            k: Const::Int(1),
        }),
        "in-place binding of r0 does not follow the call producing it",
    );
}

/// The slot-end findings `verify` reports for a function over slot 0 (`x`),
/// registers r0 (Int), r1 (Bool), and r2 (Int).
fn slot_end_findings(blocks: MirBlock) -> Vec<String> {
    let f = function(
        blocks,
        5,
        &[
            (0, Ty::int()),
            (1, Ty::bool()),
            (2, Ty::int()),
            (3, Ty::bool()),
            (4, Ty::int()),
        ],
    );
    verify(&program(f))
        .into_iter()
        .filter(|finding| finding.contains("that some path reaching it does not hold"))
        .collect()
}

fn define_x() -> Vec<MirInstr> {
    vec![
        MirInstr::Const {
            dest: Reg(0),
            k: Const::Int(1),
        },
        MirInstr::Const {
            dest: Reg(1),
            k: Const::Bool(true),
        },
        MirInstr::DefVar {
            var: 0,
            src: Reg(0),
            binding_ty: Some(Ty::int()),
            in_place: false,
        },
    ]
}

const fn move_x() -> MirInstr {
    MirInstr::UseVar {
        dest: Reg(2),
        var: 0,
        mode: UseMode::Move,
        constructor: None,
    }
}

const DROP_X: MirInstr = MirInstr::DropVar {
    var: 0,
    destructor: None,
};

/// A raise point: a raising call writing its error into [`try_region`]'s
/// error slot, `$v1`, and its error region, whose `then` region raises to
/// it.
fn raising_call() -> Vec<MirInstr> {
    vec![
        MirInstr::Call {
            dest: Reg(2),
            func: FuncRef::named("boom"),
            raises: Some(Raises {
                ty: Ty::int(),
                flag: Reg(3),
                error: ErrorSlot::Var(1),
            }),
            args: Vec::new(),
            param_arg_regs: Vec::new(),
            capture_accesses: Vec::new(),
            receiver: None,
            instantiated_args: Vec::new(),
            spread: None,
            result: None,
        },
        MirInstr::If {
            results: Vec::new(),
            cond: Reg(3),
            then: Box::new(block(
                Vec::new(),
                MirTerm::TryRaise {
                    label: TRY,
                    handler: 0,
                    values: Vec::new(),
                },
            )),
            elifs: Vec::new(),
            else_args: Vec::new(),
            orelse: Box::new(block(Vec::new(), MirTerm::Yield(Vec::new()))),
        },
    ]
}

/// The label of [`try_region`]'s `try`, which [`raising_call`] raises to.
const TRY: TryLabel = TryLabel(0);

/// A `try` labeled [`TRY`] around `body`, with `handler` as its handler,
/// or the `unreachable` stub when nothing raises to it.
fn try_region(body: MirBlock, handler: Option<MirBlock>) -> MirInstr {
    let error = Some(ErrorSlot::Var(1));
    MirInstr::Try {
        label: TRY,
        results: Vec::new(),
        body: Box::new(body),
        handlers: vec![handler.map_or_else(
            || MirHandler::unreachable(error),
            |block| MirHandler {
                error,
                args: Vec::new(),
                block,
            },
        )],
        else_args: Vec::new(),
        orelse: None,
        finally: None,
    }
}

/// A drop or consume of a slot every path already dropped, consumed, or
/// moved destroys its value twice.
#[test]
fn verifier_rejects_a_drop_of_an_ended_slot() {
    let doubled = [define_x(), vec![DROP_X, DROP_X]].concat();
    let findings = slot_end_findings(block(doubled, MirTerm::Return(None)));
    assert_eq!(
        findings,
        [
            "MIR function 'test': drop.var of slot $v0 ('x') that some path reaching it does not hold"
        ]
    );
    let consumed = [define_x(), vec![DROP_X, MirInstr::ConsumeVar { var: 0 }]].concat();
    let findings = slot_end_findings(block(consumed, MirTerm::Return(None)));
    assert!(
        findings[0].contains("var.consume of slot $v0"),
        "{findings:?}"
    );
    let moved = || block(vec![move_x()], MirTerm::Yield(Vec::new()));
    let both_arms = block(
        [define_x(), vec![if_region(moved(), moved()), DROP_X]].concat(),
        MirTerm::Return(None),
    );
    assert_eq!(slot_end_findings(both_arms).len(), 1);
}

/// A slot one path leaves empty — ended in one arm, or stored in one arm
/// only after a `var.declare` — is not held on every path, as upstream's
/// `UninitializedValueScan` rejects a destroy of a value some path has not
/// initialized.
#[test]
fn verifier_rejects_a_drop_of_a_slot_some_path_does_not_hold() {
    let one_arm = block(
        [
            define_x(),
            vec![
                if_region(
                    block(vec![move_x()], MirTerm::Yield(Vec::new())),
                    block(Vec::new(), MirTerm::Yield(Vec::new())),
                ),
                DROP_X,
            ],
        ]
        .concat(),
        MirTerm::Return(None),
    );
    assert_eq!(
        slot_end_findings(one_arm),
        [
            "MIR function 'test': drop.var of slot $v0 ('x') that some path reaching it does not hold"
        ]
    );
    let declared = block(
        [
            define_x(),
            vec![
                MirInstr::DeclareVar { var: 0 },
                if_region(yields(store_x()), yields(Vec::new())),
                DROP_X,
            ],
        ]
        .concat(),
        MirTerm::Return(None),
    );
    assert_eq!(slot_end_findings(declared).len(), 1);
    let never_stored = block(vec![DROP_X], MirTerm::Return(None));
    assert_eq!(slot_end_findings(never_stored).len(), 1);
}

/// The findings of `blocks` about owned registers ended twice, in a
/// function whose parameter `x` and local `y` hold a struct `S` whose drop
/// runs code; `%r0` is `S` and `%r1` is `Bool`.
fn register_end_findings(blocks: MirBlock) -> Vec<String> {
    register_end_findings_in(blocks, &[], MirDeclarations::default())
}

/// [`register_end_findings`] over `declarations`, the registers `more`
/// typed besides `%r0` and `%r1`.
fn register_end_findings_in(
    blocks: MirBlock,
    more: &[(u32, Ty)],
    declarations: MirDeclarations,
) -> Vec<String> {
    owned_register_findings(blocks, more, declarations)
        .into_iter()
        .filter(|finding| finding.contains("ends owned register"))
        .collect()
}

/// The findings of `blocks` about owned registers read after their end,
/// in [`register_end_findings`]' function; `%r2` is `S` too.
fn register_read_findings(blocks: MirBlock) -> Vec<String> {
    let s = Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()));
    owned_register_findings(blocks, &[(2, s)], MirDeclarations::default())
        .into_iter()
        .filter(|finding| finding.contains("reads owned register"))
        .collect()
}

/// Every verifier finding of `blocks` in [`register_end_findings`]'
/// function.
fn owned_register_findings(
    blocks: MirBlock,
    more: &[(u32, Ty)],
    declarations: MirDeclarations,
) -> Vec<String> {
    let s = Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()));
    let mut types = vec![(0, s.clone()), (1, Ty::bool())];
    types.extend_from_slice(more);
    let n_regs = types.iter().map(|(reg, _)| reg + 1).max().unwrap_or(0);
    let mut f = function(blocks, n_regs, &types);
    f.n_vars = 2;
    f.var_names = vec!["x".to_string(), "y".to_string()];
    f.n_params = 1;
    f.var_tys = HashMap::from([(0, s.clone()), (1, s.clone())]);
    let mut program = declared_program(f, &[(s, None)]);
    let test = program.declarations.functions.pop();
    program.declarations = declarations;
    program.declarations.functions.extend(test);
    verify(&program)
}

/// `%r0`, an owned copy of `x`, and `%r1`, a `Bool` condition.
fn copy_x_and_condition() -> Vec<MirInstr> {
    vec![
        MirInstr::UseVar {
            dest: Reg(0),
            var: 0,
            mode: UseMode::Copy,
            constructor: None,
        },
        MirInstr::Const {
            dest: Reg(1),
            k: Const::Bool(true),
        },
    ]
}

const STORE_R0_IN_Y: MirInstr = MirInstr::DefVar {
    var: 1,
    src: Reg(0),
    binding_ty: None,
    in_place: false,
};

/// An owned register ends once on every path, as upstream's
/// `CheckLifetimes` rejects a use of an owned SSA value after its
/// consumption: a register stored once, or once in each arm, ends once,
/// and one stored twice ends twice.
#[test]
fn verifier_rejects_an_owned_register_ended_twice() {
    let once = [copy_x_and_condition(), vec![STORE_R0_IN_Y]].concat();
    assert!(register_end_findings(block(once, MirTerm::Return(None))).is_empty());
    let each_arm = [
        copy_x_and_condition(),
        vec![if_region(
            yields(vec![STORE_R0_IN_Y]),
            yields(vec![STORE_R0_IN_Y]),
        )],
    ]
    .concat();
    assert!(register_end_findings(block(each_arm, MirTerm::Return(None))).is_empty());
    let twice = [copy_x_and_condition(), vec![STORE_R0_IN_Y, STORE_R0_IN_Y]].concat();
    assert_eq!(
        register_end_findings(block(twice, MirTerm::Return(None))),
        [
            "MIR function 'test': var.store ends owned register %r0, which some path reaching it has ended"
        ]
    );
    let after_one_arm = [
        copy_x_and_condition(),
        vec![
            if_region(yields(vec![STORE_R0_IN_Y]), yields(Vec::new())),
            MirInstr::Drop {
                reg: Reg(0),
                destructor: None,
            },
        ],
    ]
    .concat();
    assert_eq!(
        register_end_findings(block(after_one_arm, MirTerm::Return(None))),
        [
            "MIR function 'test': drop.reg ends owned register %r0, which some path reaching it has ended"
        ]
    );
}

/// An owned register stored into a slot is not read again, as upstream's
/// `CheckLifetimes` rejects a use of an owned SSA value after its
/// consumption: a read before the store, or of the slot after it, is
/// accepted, and a read of the register after it, on one path or both, is
/// rejected.
#[test]
fn verifier_rejects_a_read_of_an_ended_owned_register() {
    let copy_r0 = MirInstr::CopyValue {
        dest: Reg(2),
        value: Reg(0),
        constructor: None,
    };
    let load_y = MirInstr::LoadPlace {
        dest: Reg(2),
        place: MirPlace::root(
            1,
            Some(Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()))),
        ),
    };
    let before = [copy_x_and_condition(), vec![copy_r0.clone(), STORE_R0_IN_Y]].concat();
    assert!(register_read_findings(block(before, MirTerm::Return(None))).is_empty());
    let slot = [copy_x_and_condition(), vec![STORE_R0_IN_Y, load_y]].concat();
    assert!(register_read_findings(block(slot, MirTerm::Return(None))).is_empty());
    let after = [copy_x_and_condition(), vec![STORE_R0_IN_Y, copy_r0.clone()]].concat();
    assert_eq!(
        register_read_findings(block(after, MirTerm::Return(None))),
        [
            "MIR function 'test': value.copy reads owned register %r0, which some path reaching it has ended"
        ]
    );
    let after_one_arm = [
        copy_x_and_condition(),
        vec![
            if_region(yields(vec![STORE_R0_IN_Y]), yields(Vec::new())),
            copy_r0,
        ],
    ]
    .concat();
    assert_eq!(
        register_read_findings(block(after_one_arm, MirTerm::Return(None))),
        [
            "MIR function 'test': value.copy reads owned register %r0, which some path reaching it has ended"
        ]
    );
}

const DROP_R0: MirInstr = MirInstr::Drop {
    reg: Reg(0),
    destructor: None,
};

/// An owned argument a call through a trait bound passes to a `var`
/// parameter of the requirement ends there, as upstream's call reads the
/// requirement's convention, so a later `drop.reg` of it ends it twice.
#[test]
fn verifier_rejects_a_drop_of_an_argument_a_bound_call_took() {
    let dispatch = "__trait_dispatch.absorb";
    let declarations = MirDeclarations {
        traits: vec![TraitDeclaration {
            name: "Absorber".into(),
            param_decls: vec![TraitDeclaration::self_binder("Absorber")],
            refines: Vec::new(),
            requirements: vec![TraitRequirement {
                name: "absorb".into(),
                arity: 1,
                dispatch: dispatch.into(),
                param_names: vec!["t".into()],
                param_types: vec![Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()))],
                defaults: vec![None],
                param_conventions: vec![Some(mojito::ast::ArgConvention::Var)],
                variadic_index: None,
                required: vec![true],
                positional_only: None,
                keyword_only: None,
                variadic: None,
                kw_variadic: None,
                variadic_convention: None,
                receiver_convention: None,
                param_decls: Vec::new(),
                return_type: Ty::none(),
            }],
        }],
        ..MirDeclarations::default()
    };
    let bound = Ty::new(TyKind::Param {
        binder: ParamRef {
            id: ParamId::new("test", 0),
            name: "T".into(),
        },
        bounds: vec!["Absorber".into()],
        callable_bound: None,
        trait_param: None,
    });
    let absorb = MirInstr::MethodCall {
        dest: Reg(3),
        recv: Reg(2),
        method: "absorb".into(),
        resolved: Some(SymbolRef::new(dispatch)),
        raises: None,
        reference_result: None,
        result_adapter: None,
        args: vec![Reg(0)],
        recv_writes: false,
        receiver_convention: None,
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        param_decls: Vec::new(),
        instantiated_args: Vec::new(),
        spread: None,
        refined_bound: None,
    };
    let instrs = [copy_x_and_condition(), vec![absorb, DROP_R0]].concat();
    assert_eq!(
        register_end_findings_in(
            block(instrs, MirTerm::Return(None)),
            &[(2, bound), (3, Ty::none())],
            declarations,
        ),
        [
            "MIR function 'test': drop.reg ends owned register %r0, which some path reaching it has ended"
        ]
    );
}

/// A pack over a shallow read is borrowed, upstream's non-owned
/// `VariadicPack` of references: it takes no element, so its owned element
/// is still the caller's to destroy, where an owned pack takes it.
#[test]
fn verifier_accepts_a_drop_of_an_element_a_borrowed_pack_holds() {
    let s = Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()));
    let load_y = MirInstr::LoadPlace {
        dest: Reg(2),
        place: MirPlace::root(1, Some(s.clone())),
    };
    let tuple = |elems| MirInstr::MakeTuple {
        dest: Reg(3),
        elems,
        element_types: None,
    };
    let borrowed = [
        copy_x_and_condition(),
        vec![load_y, tuple(vec![Reg(2), Reg(0)]), DROP_R0],
    ]
    .concat();
    let pair = Ty::new(TyKind::Tuple(vec![s.clone(), s.clone()]));
    assert!(
        register_end_findings_in(
            block(borrowed, MirTerm::Return(None)),
            &[(2, s.clone()), (3, pair)],
            MirDeclarations::default(),
        )
        .is_empty()
    );
    let owned = [copy_x_and_condition(), vec![tuple(vec![Reg(0)]), DROP_R0]].concat();
    assert_eq!(
        register_end_findings_in(
            block(owned, MirTerm::Return(None)),
            &[(3, Ty::new(TyKind::Tuple(vec![s])))],
            MirDeclarations::default(),
        ),
        [
            "MIR function 'test': drop.reg ends owned register %r0, which some path reaching it has ended"
        ]
    );
}

/// The `deinit`-receiver call of `S.__del__` on `recv`, its result `dest`.
fn deinit_call(dest: u32, recv: u32) -> MirInstr {
    MirInstr::MethodCall {
        dest: Reg(dest),
        recv: Reg(recv),
        method: "__deinit__".into(),
        resolved: Some(SymbolRef::new("S.__del__")),
        raises: None,
        reference_result: None,
        result_adapter: None,
        args: Vec::new(),
        recv_writes: true,
        receiver_convention: Some(mojito::ast::ArgConvention::Deinit),
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        param_decls: Vec::new(),
        instantiated_args: Vec::new(),
        spread: None,
        refined_bound: None,
    }
}

/// A memory-only value is destroyed through its storage, as upstream's
/// `CheckLifetimes` tracks only a register-passable value as an SSA value:
/// a `drop.reg`, named or unnamed, or a `deinit`-receiver call of a
/// memory-only register, one a forwarding `var.use` of a slot hands over
/// included, is rejected, while one of a register-passable register is
/// accepted.
#[test]
fn verifier_rejects_a_destroy_of_a_memory_only_register() {
    let findings = |instrs: Vec<MirInstr>| -> Vec<String> {
        owned_register_findings(
            block(instrs, MirTerm::Return(None)),
            &[(2, Ty::int()), (3, Ty::none())],
            MirDeclarations::default(),
        )
        .into_iter()
        .filter(|finding| finding.contains("memory-only type"))
        .collect()
    };
    let named_drop = |reg| MirInstr::Drop {
        reg: Reg(reg),
        destructor: Some(SymbolRef::new("S.__del__")),
    };
    assert_eq!(
        findings([copy_x_and_condition(), vec![named_drop(0)]].concat()),
        [
            "MIR function 'test': drop.reg destroys %r0 of memory-only type S, which upstream destroys through its storage"
        ]
    );
    let unnamed_drop = MirInstr::Drop {
        reg: Reg(0),
        destructor: None,
    };
    assert_eq!(
        findings([copy_x_and_condition(), vec![unnamed_drop]].concat()),
        [
            "MIR function 'test': drop.reg destroys %r0 of memory-only type S, which upstream destroys through its storage"
        ]
    );
    assert_eq!(
        findings([copy_x_and_condition(), vec![deinit_call(3, 0)]].concat()),
        [
            "MIR function 'test': deinit receiver destroys %r0 of memory-only type S, which upstream destroys through its storage"
        ]
    );
    let int = MirInstr::Const {
        dest: Reg(2),
        k: Const::Int(1),
    };
    assert!(findings(vec![int, named_drop(2)]).is_empty());
    let forwarded = MirInstr::UseVar {
        dest: Reg(0),
        var: 0,
        mode: UseMode::Forward,
        constructor: None,
    };
    // A slot's storage a forwarding `var.use` hands over is still a
    // memory-only register: the receiver names the storage by its
    // `ref.make` ([`verifier_accepts_a_deinit_receiver_named_by_its_operand`]).
    assert_eq!(
        findings(vec![forwarded, deinit_call(3, 0)]),
        [
            "MIR function 'test': deinit receiver destroys %r0 of memory-only type S, which upstream destroys through its storage"
        ]
    );
}

/// A `deinit`-receiver call names the storage it consumes by its operand,
/// upstream's `DeinitMem` `!lit.ref`: one whose receiver is a `ref.make`
/// of `x` passes.
#[test]
fn verifier_accepts_a_deinit_receiver_named_by_its_operand() {
    let s = Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()));
    let x = MirPlace::root(0, Some(s.clone()));
    let addressed = vec![
        MirInstr::MakeRef {
            dest: Reg(2),
            place: x,
        },
        deinit_call(3, 2),
    ];
    let findings: Vec<String> = owned_register_findings(
        block(addressed, MirTerm::Return(None)),
        &[
            (2, reference_ty(s, mojito::Mutability::Mutable)),
            (3, Ty::none()),
        ],
        MirDeclarations::default(),
    )
    .into_iter()
    .filter(|finding| finding.contains("deinit receiver"))
    .collect();
    assert_eq!(findings, Vec::<String>::new());
}

/// `x` stored from r0.
fn store_x() -> Vec<MirInstr> {
    vec![MirInstr::DefVar {
        var: 0,
        src: Reg(0),
        binding_ty: Some(Ty::int()),
        in_place: false,
    }]
}

/// A slot re-stored after a move, stored in both arms after a
/// `var.declare`, or still held where a region raises is held on every
/// path.
#[test]
fn verifier_accepts_a_drop_of_a_slot_every_path_holds() {
    let both_stored = block(
        [
            define_x(),
            vec![
                MirInstr::DeclareVar { var: 0 },
                if_region(yields(store_x()), yields(store_x())),
                DROP_X,
            ],
        ]
        .concat(),
        MirTerm::Return(None),
    );
    assert_eq!(slot_end_findings(both_stored), Vec::<String>::new());
    let restored = [
        define_x(),
        vec![
            move_x(),
            MirInstr::DefVar {
                var: 0,
                src: Reg(0),
                binding_ty: Some(Ty::int()),
                in_place: false,
            },
            DROP_X,
        ],
    ]
    .concat();
    let restored = block(restored, MirTerm::Return(None));
    assert_eq!(slot_end_findings(restored), Vec::<String>::new());
    // The body moves `x` after its last raise, so its handler still owns it.
    let body = block(
        [raising_call(), vec![move_x()]].concat(),
        MirTerm::TryYield(Vec::new()),
    );
    let handler = block(vec![DROP_X], MirTerm::TryYield(Vec::new()));
    let raising = block(
        [define_x(), vec![try_region(body, Some(handler))]].concat(),
        MirTerm::Return(None),
    );
    assert_eq!(slot_end_findings(raising), Vec::<String>::new());
}

/// The part-end findings `verify` reports for a function over slot 0
/// (`x`) and the registers of [`slot_end_findings`].
fn part_end_findings(blocks: MirBlock) -> Vec<String> {
    let f = function(
        blocks,
        5,
        &[
            (0, Ty::int()),
            (1, Ty::bool()),
            (2, Ty::int()),
            (3, Ty::bool()),
            (4, Ty::int()),
        ],
    );
    verify(&program(f))
        .into_iter()
        .filter(|finding| finding.contains("some path reaching it has ended"))
        .collect()
}

/// The place `x.<field>`.
fn x_field(field: &str) -> MirPlace {
    let mut place = MirPlace::root(0, Some(Ty::int()));
    place.project(Proj::Field(field.to_string()), Ty::int());
    place
}

/// `x.<field>` moved into r2.
fn move_x_field(field: &str) -> MirInstr {
    MirInstr::MovePlace {
        dest: Reg(2),
        place: x_field(field),
    }
}

/// A destroy of a value a part of which some path has ended — a whole
/// `drop.var`, or a `drop.place` of that part — destroys the part twice,
/// as upstream's `ValueSet` rejects a destroy of a value with an
/// uninitialized field.
#[test]
fn verifier_rejects_a_destroy_after_a_part_end() {
    let whole = [define_x(), vec![move_x_field("a"), DROP_X]].concat();
    assert_eq!(
        part_end_findings(block(whole, MirTerm::Return(None))),
        [
            "MIR function 'test': drop.var of slot $v0 ('x') whose part `a` some path reaching it has ended"
        ]
    );
    let one_arm = block(
        [
            define_x(),
            vec![
                if_region(yields(vec![move_x_field("a")]), yields(Vec::new())),
                DROP_X,
            ],
        ]
        .concat(),
        MirTerm::Return(None),
    );
    assert_eq!(part_end_findings(one_arm).len(), 1);
    let part = [
        define_x(),
        vec![
            move_x_field("a"),
            MirInstr::DropPlace {
                place: x_field("a"),
                destructor: None,
            },
        ],
    ]
    .concat();
    let findings = part_end_findings(block(part, MirTerm::Return(None)));
    assert!(
        findings[0].contains("drop.place of slot $v0"),
        "{findings:?}"
    );
}

/// A part stored again before the whole drop, a `var.consume` (which
/// destroys nothing) after a part's end, and a drop of a part beside an
/// ended one find every part they destroy held.
#[test]
fn verifier_accepts_a_destroy_of_every_part_held() {
    let refilled = [
        define_x(),
        vec![
            move_x_field("a"),
            MirInstr::Store {
                place: x_field("a"),
                src: Reg(0),
            },
            DROP_X,
        ],
    ]
    .concat();
    assert_eq!(
        part_end_findings(block(refilled, MirTerm::Return(None))),
        Vec::<String>::new()
    );
    let consumed = [
        define_x(),
        vec![
            move_x_field("a"),
            MirInstr::DropPlace {
                place: x_field("b"),
                destructor: None,
            },
            MirInstr::ConsumeVar { var: 0 },
        ],
    ]
    .concat();
    assert_eq!(
        part_end_findings(block(consumed, MirTerm::Return(None))),
        Vec::<String>::new()
    );
}

const LOOP: Option<LoopLabel> = Some(LoopLabel(0));

/// An `if` on r1 with `then` and `orelse` as its arms.
fn if_region(then: MirBlock, orelse: MirBlock) -> MirInstr {
    MirInstr::If {
        results: Vec::new(),
        cond: Reg(1),
        then: Box::new(then),
        elifs: Vec::new(),
        else_args: Vec::new(),
        orelse: Box::new(orelse),
    }
}

/// A loop labeled [`LOOP`] around `body`.
fn loop_region(body: MirBlock) -> MirInstr {
    MirInstr::Loop {
        label: LOOP,
        operands: Vec::new(),
        args: Vec::new(),
        results: Vec::new(),
        body: Box::new(body),
    }
}

/// One block running `instrs` and ending in `term`, as a region.
fn region(instrs: Vec<MirInstr>, term: MirTerm) -> MirBlock {
    block(instrs, term)
}

fn yields(instrs: Vec<MirInstr>) -> MirBlock {
    region(instrs, MirTerm::Yield(Vec::new()))
}

fn breaks(instrs: Vec<MirInstr>) -> MirBlock {
    region(
        instrs,
        MirTerm::Break {
            label: LOOP,
            values: Vec::new(),
        },
    )
}

/// `main`'s body: define `x`, run `ops`, then drop `x`.
fn defined_then_dropped(ops: Vec<MirInstr>) -> MirBlock {
    block(
        [define_x(), ops, vec![DROP_X]].concat(),
        MirTerm::Return(None),
    )
}

/// A slot some path through a region op ends is not held after it: an
/// `if` whose arms both move it, or one arm, a loop whose every `break`
/// follows a move, one leaving through a `try`, a loop whose second
/// iteration drops what its first dropped, and a `match` whose completing
/// case and else region both move it. A `try` in an arm whose handler
/// drops a slot its body ended before its raise point is the same finding.
#[test]
fn verifier_rejects_a_drop_of_a_slot_a_region_op_ended() {
    let both_arms = if_region(yields(vec![move_x()]), yields(vec![move_x()]));
    assert_eq!(
        slot_end_findings(defined_then_dropped(vec![both_arms])),
        [
            "MIR function 'test': drop.var of slot $v0 ('x') that some path reaching it does not hold"
        ]
    );
    let looped = loop_region(breaks(vec![move_x()]));
    assert_eq!(
        slot_end_findings(defined_then_dropped(vec![looped])).len(),
        1
    );
    let crossing = loop_region(region(
        vec![try_region(breaks(vec![move_x()]), None)],
        MirTerm::Unreachable,
    ));
    assert_eq!(
        slot_end_findings(defined_then_dropped(vec![crossing])).len(),
        1
    );
    let one_arm = if_region(yields(vec![move_x()]), yields(Vec::new()));
    assert_eq!(
        slot_end_findings(defined_then_dropped(vec![one_arm])).len(),
        1
    );
    let leave = if_region(yields(Vec::new()), breaks(Vec::new()));
    let redropped = loop_region(region(
        vec![leave, DROP_X],
        MirTerm::Continue {
            label: LOOP,
            values: Vec::new(),
        },
    ));
    let redropped = block(
        [define_x(), vec![redropped]].concat(),
        MirTerm::Return(None),
    );
    assert_eq!(slot_end_findings(redropped).len(), 1);
    let matched = MirInstr::Match {
        results: Vec::new(),
        cases: vec![MirCase {
            args: Vec::new(),
            body: region(vec![move_x()], MirTerm::MatchComplete(Vec::new())),
        }],
        else_args: Vec::new(),
        orelse: Box::new(yields(vec![move_x()])),
    };
    assert_eq!(
        slot_end_findings(defined_then_dropped(vec![matched])).len(),
        1
    );
    let handled = try_region(
        region(
            [vec![DROP_X], raising_call()].concat(),
            MirTerm::TryYield(Vec::new()),
        ),
        Some(region(vec![DROP_X], MirTerm::TryYield(Vec::new()))),
    );
    let in_arm = if_region(yields(vec![handled]), yields(Vec::new()));
    let findings = slot_end_findings(block(
        [define_x(), vec![in_arm]].concat(),
        MirTerm::Return(None),
    ));
    assert_eq!(
        findings,
        [
            "MIR function 'test': drop.var of slot $v0 ('x') that some path reaching it does not hold"
        ]
    );
}

/// A slot every path through a region op holds is held after it: a loop
/// whose body stores it before dropping it each iteration, and a `match`
/// whose `match.next` path leaves it for the else region.
#[test]
fn verifier_accepts_a_drop_of_a_slot_a_region_op_holds() {
    let leave = if_region(yields(Vec::new()), breaks(Vec::new()));
    let looped = loop_region(region(
        [store_x(), vec![leave, DROP_X]].concat(),
        MirTerm::Continue {
            label: LOOP,
            values: Vec::new(),
        },
    ));
    let refilled = block([define_x(), vec![looped]].concat(), MirTerm::Return(None));
    assert_eq!(slot_end_findings(refilled), Vec::<String>::new());
    let test = if_region(
        region(vec![move_x()], MirTerm::MatchComplete(Vec::new())),
        region(Vec::new(), MirTerm::MatchNext(Vec::new())),
    );
    let matched = MirInstr::Match {
        results: Vec::new(),
        cases: vec![MirCase {
            args: Vec::new(),
            body: region(vec![test], MirTerm::Unreachable),
        }],
        else_args: Vec::new(),
        orelse: Box::new(yields(vec![DROP_X])),
    };
    let next = block([define_x(), vec![matched]].concat(), MirTerm::Return(None));
    assert_eq!(slot_end_findings(next), Vec::<String>::new());
}

#[test]
fn verifier_rejects_a_vector_bound_to_its_storage_slot() {
    // A `!kgen.simd` slot holds the storage, never the `SIMD` it stores, as
    // the checker types a literal conversion at the storage it names.
    let vector = mojito::types::canonical_simd_ty(mojito::ast::Dtype::Int32, 1);
    let storage = mojito::types::storage_ty(&vector);
    let f = function(
        block(
            vec![
                MirInstr::Const {
                    dest: Reg(0),
                    k: Const::Value(CtValue::Simd {
                        dtype: mojito::ast::Dtype::Int32,
                        lanes: vec![mojito::ct::CtLane::Int(5)],
                    }),
                },
                MirInstr::DefVar {
                    var: 0,
                    src: Reg(0),
                    binding_ty: Some(storage),
                    in_place: false,
                },
            ],
            MirTerm::Return(None),
        ),
        1,
        &[(0, vector)],
    );
    expect_finding(&program(f), "binding of Int32 to a slot of type");
}

/// A default constructs its value through the `__init__` its check
/// selected, never through the struct's name.
#[test]
fn verifier_rejects_a_default_naming_a_struct() {
    let source = "struct Wrap:\n    var v: Int\n\n    @implicit\n    def __init__(out self, v: Int):\n        self.v = v\n\ndef peek(w: Wrap = 3) -> Int:\n    return w.v\n\ndef main():\n    print(peek())\n";
    let mut program = lower_linked_source(source);
    assert_eq!(verify(&program), Vec::<String>::new());
    let target = program
        .declarations
        .functions
        .iter_mut()
        .filter(|declaration| declaration.lowered_name == "peek")
        .flat_map(|declaration| declaration.defaults.iter_mut().flatten())
        .find_map(|default| match default {
            CheckedConst::Construct { target, .. } => Some(target),
            _ => None,
        })
        .expect("peek's default constructs a `Wrap`");
    *target = SymbolRef::new("Wrap");
    expect_finding(
        &program,
        "MIR declaration 'peek' default constructs by struct name 'Wrap'",
    );
}

const DEF_BOUND_APPLY: &str = "
def apply[F: def(Int) -> Int](f: F, x: Int) -> Int:
    return f(x)

def double(x: Int) -> Int:
    return x * 2

def main():
    print(apply(double, 5))
";

/// The `__call__` requirement call `apply`'s `f(x)` lowers to.
fn bound_call(program: &mut MirProgram) -> &mut MirInstr {
    program
        .functions
        .iter_mut()
        .filter(|(name, _)| name == "apply")
        .flat_map(|(_, function)| leaf_instructions_mut(&mut function.body))
        .find(|instruction| {
            matches!(instruction, MirInstr::MethodCall { method, .. } if method == "__call__")
        })
        .expect("a call through a `def(...)` bound lowers to its `__call__` requirement call")
}

fn apply_findings(program: &MirProgram) -> Vec<String> {
    verify(program)
        .into_iter()
        .filter(|error| error.contains("'apply'"))
        .collect()
}

#[test]
fn verifier_checks_a_def_bound_requirement_call() {
    let mut program = lower_linked_source(DEF_BOUND_APPLY);
    let (resolved, recv_writes) = match bound_call(&mut program) {
        MirInstr::MethodCall {
            resolved,
            recv_writes,
            ..
        } => (resolved.clone(), *recv_writes),
        _ => (None, true),
    };
    assert_eq!(
        resolved.as_deref(),
        Some("__trait_dispatch.__call__$ov$Int")
    );
    assert!(
        !recv_writes,
        "a `def(...)` bound's `__call__` reads its receiver"
    );
    assert_eq!(apply_findings(&program), Vec::<String>::new());

    let mut wrong_target = program.clone();
    if let MirInstr::MethodCall { resolved, .. } = bound_call(&mut wrong_target) {
        *resolved = Some(SymbolRef::new(
            "__trait_dispatch.__call__$ov$Bool".to_string(),
        ));
    }
    assert!(
        apply_findings(&wrong_target)
            .iter()
            .any(|error| error.contains("does not match callable contract")),
        "{:?}",
        apply_findings(&wrong_target)
    );

    let mut writing = program.clone();
    if let MirInstr::MethodCall { recv_writes, .. } = bound_call(&mut writing) {
        *recv_writes = true;
    }
    assert!(
        apply_findings(&writing)
            .iter()
            .any(|error| error.contains("takes its receiver `read`"))
    );

    let mut mistyped = program.clone();
    let result = match bound_call(&mut mistyped) {
        MirInstr::MethodCall { dest, .. } => Some(*dest),
        _ => None,
    }
    .expect("the bound call is a method call");
    function_named(&mut mistyped, "apply")
        .reg_types
        .insert(result.0, Ty::string_literal_of("s"));
    expect_finding(&mistyped, "indirect-call result has type");

    let mut indirect = program;
    let call = bound_call(&mut indirect);
    if let MirInstr::MethodCall {
        dest,
        recv,
        resolved,
        args,
        ..
    } = call.clone()
    {
        *call = MirInstr::CallIndirect {
            dest,
            callee: recv,
            resolved,
            raises: None,
            args,
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            param_decls: Vec::new(),
            instantiated_contract: None,
            instantiated_args: Vec::new(),
            spread: None,
        };
    }
    assert!(
        apply_findings(&indirect)
            .iter()
            .any(|error| error.contains("is its `__call__` requirement call"))
    );
}

const GENERIC_DEF_BOUND_APPLY: &str = "
def apply[F: def[n: Int](Int) -> Int](f: F, x: Int) -> Int:
    return f[2](x)

def add[n: Int](value: Int) -> Int:
    return value + n

def main():
    print(apply(add, 40))
";

#[test]
fn verifier_checks_a_generic_def_bound_requirement_call() {
    let mut program = lower_linked_source(GENERIC_DEF_BOUND_APPLY);
    let (resolved, param_decls) = match bound_call(&mut program) {
        MirInstr::MethodCall {
            resolved,
            param_decls,
            ..
        } => (resolved.clone(), param_decls.len()),
        _ => (None, 0),
    };
    assert_eq!(
        resolved.as_deref(),
        Some("__trait_dispatch.__call__$ov$Int")
    );
    assert_eq!(
        param_decls, 1,
        "a generic bound's requirement call carries the bound's binders"
    );
    assert_eq!(apply_findings(&program), Vec::<String>::new());

    let mut unparameterized = program.clone();
    if let MirInstr::MethodCall { param_decls, .. } = bound_call(&mut unparameterized) {
        param_decls.clear();
    }
    assert!(
        apply_findings(&unparameterized)
            .iter()
            .any(|error| error.contains("the bound's compile-time parameters")),
        "{:?}",
        apply_findings(&unparameterized)
    );

    let mut uninstantiated = program.clone();
    if let MirInstr::MethodCall {
        instantiated_args, ..
    } = bound_call(&mut uninstantiated)
    {
        assert!(
            !instantiated_args.is_empty(),
            "a generic bound's requirement call carries its instantiation"
        );
        instantiated_args.clear();
    }
    assert!(
        apply_findings(&uninstantiated)
            .iter()
            .any(|error| error.contains("carries 0 of its 1 compile-time arguments")),
        "{:?}",
        apply_findings(&uninstantiated)
    );

    let mut indirect = program;
    let call = bound_call(&mut indirect);
    if let MirInstr::MethodCall {
        dest,
        recv,
        args,
        param_arg_regs,
        param_decls,
        ..
    } = call.clone()
    {
        *call = MirInstr::CallIndirect {
            dest,
            callee: recv,
            resolved: None,
            raises: None,
            args,
            capture_accesses: Vec::new(),
            param_arg_regs,
            param_decls,
            instantiated_contract: None,
            instantiated_args: Vec::new(),
            spread: None,
        };
    }
    assert!(
        apply_findings(&indirect)
            .iter()
            .any(|error| error.contains("is its `__call__` requirement call"))
    );
}

/// The elaborated body `name` of a register-passable struct whose `bump`
/// takes its receiver by address and whose `get` takes it by value, with
/// the program's declarations.
fn register_passable_method_body(name: &str) -> (MirFunction, MirDeclarations) {
    let source = "struct S(TrivialRegisterPassable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def bump(mut self):\n        self.v += 1\n    def get(self) -> Int:\n        return self.v\n\ndef main():\n    var s = S(1)\n    s.bump()\n    print(s.get())\n";
    let compiled = mojito::Compiler::default()
        .compile_source(source, Path::new("verify_test.mojo"))
        .expect("compile");
    let program = compiled.elaborated_mir();
    let function = program
        .functions
        .iter()
        .find(|(candidate, _)| candidate == name)
        .map(|(_, function)| function.clone())
        .expect("body");
    (function, program.declarations.clone())
}

#[test]
fn verifier_types_a_receiver_by_its_entry_register() {
    for (name, by_address) in [("S.bump", true), ("S.get", false)] {
        let (function, declarations) = register_passable_method_body(name);
        let entry = &function.reg_types[&function.entry_regs[0].0];
        assert_eq!(
            matches!(entry.kind(), TyKind::KgenPointer { .. }),
            by_address,
            "{name}'s receiver entry is `{entry}`"
        );
        assert_eq!(
            verify_function_in(name, &function, &declarations),
            Vec::<String>::new()
        );
    }
}

#[test]
fn verifier_rejects_a_body_binding_a_slot_its_declaration_does_not_declare() {
    let (mut function, declarations) = register_passable_method_body("S.bump");
    function.n_params += 1;
    let findings = verify_function_in("S.bump", &function, &declarations);
    assert!(
        findings.iter().any(|finding| finding.contains(
            "MIR function 'S.bump' has 2 parameter slots, where its declaration declares 1"
        )),
        "{findings:?}"
    );
}

#[test]
fn verifier_rejects_an_undeclared_body_taking_parameters() {
    let (function, _) = register_passable_method_body("S.bump");
    let findings = verify_function_in("S.bump", &function, &MirDeclarations::default());
    assert!(
        findings.iter().any(|finding| finding
            .contains("MIR function 'S.bump' takes parameters no declaration declares")),
        "{findings:?}"
    );
}

#[test]
fn verifier_rejects_a_receiver_its_entry_does_not_type() {
    let (mut function, declarations) = register_passable_method_body("S.get");
    let entry = function.entry_regs[0].0;
    function.reg_types.remove(&entry);
    let findings = verify_function_in("S.get", &function, &declarations);
    assert!(
        findings.iter().any(
            |finding| finding.contains("MIR function 'S.get' types its parameter 0 by nothing")
        ),
        "{findings:?}"
    );
}

#[test]
fn rejects_an_untyped_used_slot() {
    let used = |typed: bool| {
        let body = block(
            vec![
                MirInstr::UseVar {
                    dest: Reg(0),
                    var: 0,
                    mode: UseMode::Copy,
                    constructor: None,
                },
                MirInstr::DefVar {
                    var: 1,
                    src: Reg(0),
                    binding_ty: None,
                    in_place: false,
                },
                MirInstr::DropVar {
                    var: 1,
                    destructor: None,
                },
            ],
            MirTerm::Return(None),
        );
        let mut function = function(body, 1, &[(0, Ty::int())]);
        function.var_tys.insert(0, Ty::int());
        if typed {
            function.var_tys.insert(1, Ty::int());
        }
        verify(&program(function))
    };
    let errors = used(false);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("untyped variable slot $1 ('$try_error0')")),
        "{errors:?}"
    );
    assert_eq!(used(true), Vec::<String>::new());
}
