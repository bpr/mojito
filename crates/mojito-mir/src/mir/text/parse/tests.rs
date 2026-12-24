#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use crate::mir::text::write;
use crate::mir::{ErrorSlot, MirHandler, MirResultAdapter, MirWitness, Raises, TryLabel};
use mojito_symbol::symbol::OV_SEP;
use mojito_types::ct::FuncSymbolRef;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TyKind;
use mojito_types::types::{
    AddressSpaceSlot, FieldIndex, FuncTy, GenericFuncTy, LaneMask, VariantIndex,
};

fn int_parameter(owner: &str, slot: usize, name: &str) -> ParamExpr {
    ParamContext::detached().decl_ref(ParamId::new(owner, slot), name, MetaTy::int())
}

fn bool_parameter(owner: &str, slot: usize, name: &str) -> ParamExpr {
    ParamContext::detached().decl_ref(ParamId::new(owner, slot), name, MetaTy::bool())
}

/// The width slot of `lanes` lanes: `SIMDLength(lanes)`.
fn width_of(lanes: &ParamExpr) -> mojito_types::types::SimdWidth {
    mojito_types::types::SimdWidth::Expr(
        mojito_types::types::simd_length_converted(
            &ParamContext::detached(),
            "SIMDLength.__init__$ov$Int",
            lanes,
        )
        .expect("an Int converts"),
    )
}

/// A test binder's identity: one declaration owns every test binder, each
/// spelling its own slot, so round trips compare identities as well as names.
fn test_id(name: &str) -> ParamId {
    ParamId::new(&format!("$test:{name}"), 0)
}

fn test_binder(name: &str) -> mojito_types::param_expr::ParamRef {
    mojito_types::param_expr::ParamRef {
        id: test_id(name),
        name: name.into(),
    }
}

/// The symbolic mutability of the test `Bool` binder `name`.
fn binder_mutability(name: &str) -> Mutability {
    Mutability::param(test_binder(name))
}

fn constant(value: CtValue) -> ParamExpr {
    ParamContext::detached()
        .constant(value)
        .expect("a closed value is a constant")
}

/// `T()` at `ty` into `dest`: the call of a nullary initializer's witness,
/// which carries `ty` through the text as a construction does.
fn construct_type(dest: Reg, ty: Ty) -> MirInstr {
    crate::mir::initializer_witness_call(
        dest,
        MirWitness {
            ty,
            trait_name: "Defaultable".to_string(),
            requirement: SymbolRef::new("__trait_dispatch.__init__$ov$"),
        },
        Vec::new(),
    )
}

fn program_with(functions: Vec<(String, MirFunction)>) -> MirProgram {
    MirProgram {
        functions,
        declarations: MirDeclarations::default(),
        invariant_errors: Vec::new(),
    }
}

fn function_with(reg_types: Vec<Ty>, instrs: Vec<MirInstr>) -> MirFunction {
    MirFunction {
        body: MirBlock {
            instrs: crate::mir::unlocated(instrs),
            term: MirTerm::TryYield(Vec::new()),
        },
        n_regs: reg_types.len() as u32,
        n_vars: 0,
        var_names: Vec::new(),
        n_params: 0,
        ref_bindings: std::collections::BTreeSet::new(),
        var_tys: HashMap::new(),
        error_slot: None,
        entry_regs: Vec::new(),
        spans: SpanTable(HashMap::new()),
        reg_types: reg_types
            .into_iter()
            .enumerate()
            .map(|(index, ty)| (index as u32, ty))
            .collect(),
        removed_params: Vec::new(),
        callee_removed_params: Vec::new(),
        callee_removed_args: Vec::new(),
        removed_args: Vec::new(),
        lowered_calls: Vec::new(),
        fresh_splices: Vec::new(),
    }
}

/// `program` as MIR text at schema `1.{minor}` writes it: each
/// call-shaped instruction, in decode order, carries the operand place
/// fields of `places`, which that schema writes beside its operands (none
/// for an empty entry).
fn legacy_text(program: &MirProgram, minor: u16, places: &[String]) -> String {
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let text = write::program(program).replacen(&current, &format!("mojito-mir 1.{minor}"), 1);
    let tags = [
        "call.indirect { ",
        "call.method { ",
        "call { ",
        "index.get { ",
        "index.multi_set { ",
        "index.multi { ",
    ];
    let mut rewritten = String::with_capacity(text.len());
    let mut rest = text.as_str();
    let mut places = places.iter();
    while let Some((at, tag)) = tags
        .iter()
        .filter_map(|tag| {
            rest.match_indices(tag)
                .find(|(at, _)| *at == 0 || matches!(rest.as_bytes()[at - 1], b' ' | b'['))
                .map(|(at, _)| (at, *tag))
        })
        .min_by_key(|(at, _)| *at)
    {
        let end = at + tag.len();
        rewritten.push_str(&rest[..end]);
        let fields = places
            .next()
            .expect("a place list per call-shaped instruction");
        if !fields.is_empty() {
            rewritten.push_str(fields);
            rewritten.push_str(", ");
        }
        rest = &rest[end..];
    }
    rewritten.push_str(rest);
    assert!(places.next().is_none(), "more place lists than calls");
    rewritten
}

/// The legacy place fields of a call passing `positional` operands, each
/// placed in its `place` when it has one, and no keyword operand.
fn positional_places(positional: &[Option<MirPlace>]) -> String {
    let places: Vec<String> = positional
        .iter()
        .map(|place| {
            place.as_ref().map_or_else(
                || "absent".to_string(),
                |place| format!("present({})", write::place_value(place)),
            )
        })
        .collect();
    format!("arg_places: [{}], kwarg_places: []", places.join(", "))
}

/// Print → parse → print must reproduce the canonical text byte-for-byte.
fn assert_reprints(program: &MirProgram) {
    let text = write::program(program);
    let parsed =
        artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse canonical artifact");
    assert_eq!(write::program(&parsed.program), text);
}

/// A free function `name` that takes nothing and raises an `Error`.
fn raising_declaration(name: &str) -> MirFunctionDeclaration {
    let mut declaration = MirFunctionDeclaration::positional(name, [], Ty::none());
    declaration.raises = true;
    declaration.error_ty = Some(Ty::error());
    declaration
}

fn diagnostics(text: &str) -> Vec<String> {
    artifact(text.as_bytes(), "unit.mir".to_string())
        .expect_err("expected artifact diagnostics")
        .diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn artifact_with_register_type(ty_text: &str) -> String {
    format!(
        "mojito-mir 1.0\nartifact {{\n  features: [],\n  files: [],\n  structs: [],\n  \
         decls: [],\n  functions: [\n    fn {{\n      name: main,\n      registers: 1,\n      \
         vars: 0,\n      var_names: [],\n      params: 0,\n      var_types: [],\n      \
         register_types: [reg_type {{ reg: %r0, type: {ty_text} }}],\n      locations: [],\n      \
         blocks: [bb0 {{ instructions: [], terminator: return {{ value: absent }} }}]\n    }}\n  \
         ]\n}}\n"
    )
}

#[test]
fn type_families_reprint_byte_identically() {
    let capturing = CallableEnvironment::Capturing(CaptureOriginSet::concrete([
        CaptureOrigin {
            origin: Origin::Place(OriginPlace {
                root: OwnerId(1),
                path: vec![OriginSeg::Field("data".into()), OriginSeg::AnyIndex],
            }),
            access: CaptureAccess::Write,
        },
        CaptureOrigin {
            origin: Origin::Param(OriginParamId(4)),
            access: CaptureAccess::Read,
        },
    ]));
    let func_ty = Ty::new(TyKind::Func(Box::new(FuncTy {
        environment: capturing,
        params: vec![Ty::int()],
        names: vec!["value".into()],
        ret: Ty::bool(),
        required: vec![true],
        variadic: Some(Ty::int()),
        variadic_convention: None,
        kw_variadic: None,
        positional_only: Some(0),
        keyword_only: None,
        raises: true,
        error: Some(Ty::error()),
        conventions: vec![Some(mojito_ast::ast::ArgConvention::Mut)],
        ref_params: vec![Some(RefSig {
            origin: SigOrigin::Projected(
                Box::new(SigOrigin::Param(0)),
                vec![
                    OriginSeg::Interior("element".into()),
                    OriginSeg::Interior(InteriorTag::Binder(2)),
                    OriginSeg::Element(ElementIndex::Binder(3)),
                ],
            ),
            mutability: SigMutability::BoolParam(1),
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        })],
        ref_return: Some(Box::new(RefSig {
            origin: SigOrigin::Union(vec![SigOrigin::Self_, SigOrigin::Static]),
            mutability: SigMutability::Infer,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        })),
        transfers: TransferSet(vec![TransferEffect {
            dest: SigOrigin::Param(1),
            src: SigOrigin::Bound(Origin::Static),
            src_is_place: true,
            mutable: false,
        }]),
        defaults: None,
    })));
    let program = program_with(vec![(
        "types".into(),
        function_with(
            vec![
                TyKind::Overload(vec![Ty::int(), Ty::bool()]).into(),
                TyKind::Param {
                    binder: test_binder("T"),
                    bounds: vec!["Copyable".into(), "Movable".into()],
                    callable_bound: Some(func_ty.clone()),
                    trait_param: None,
                }
                .into(),
                TyKind::Assoc {
                    base: TyKind::Param {
                        binder: test_binder("C"),
                        bounds: vec!["Iterable".into()],
                        callable_bound: None,
                        trait_param: None,
                    }
                    .into(),
                    name: "IteratorType".into(),
                    args: vec![TyArg::origin(Origin::SelfParam)],
                }
                .into(),
                {
                    let context = ParamContext::detached();
                    let negated = context
                        .neg(&int_parameter("f", 2, "i"))
                        .expect("negation builds");
                    let index = context
                        .infix(InfixOp::FloorDiv, &negated, &constant(CtValue::Int(2)))
                        .expect("Int // Int builds");
                    DependentType::resolve(
                        context
                            .select(vec![Ty::int(), Ty::bool()], &index)
                            .expect("an Int index selects"),
                    )
                },
                func_ty,
                generic_func_ty().into(),
                fancy_struct_ty().into(),
                mojito_types::types::canonical_simd_ty(Dtype::Float32, 4),
                mojito_types::types::canonical_simd_ty(Dtype::Float16, 2),
                TyKind::ComptimeList(Ty::int()).into(),
                TyKind::RuntimePack(vec![Ty::int(), Ty::bool()]).into(),
                TyKind::VariadicPack(Ty::int()).into(),
                TyKind::Variant(vec![Ty::int(), Ty::none()]).into(),
                TyKind::PopArray {
                    size: mojito_types::types::ArraySize::Known(2),
                    element: Ty::pointer(
                        Ty::int(),
                        Origin::Untracked { mutable: false },
                        &Mutability::Immutable,
                        mojito_types::types::AddressSpaceSlot::GENERIC,
                    ),
                }
                .into(),
                Ty::pointer(
                    Ty::int(),
                    Origin::Place(OriginPlace {
                        root: OwnerId(0),
                        path: vec![OriginSeg::Subtree],
                    }),
                    &Mutability::Mutable,
                    mojito_types::types::AddressSpaceSlot::GENERIC,
                ),
                Ty::pointer(
                    Ty::int(),
                    Origin::Projected(
                        Box::new(Origin::Param(OriginParamId(2))),
                        vec![OriginSeg::Interior("element".into()), OriginSeg::Subtree],
                    ),
                    &binder_mutability("m3"),
                    mojito_types::types::AddressSpaceSlot::GENERIC,
                ),
                Ty::pointer(
                    Ty::int(),
                    Origin::Projected(
                        Box::new(Origin::Param(OriginParamId(2))),
                        vec![OriginSeg::Interior(InteriorTag::Expr(int_parameter(
                            "tagged", 0, "name",
                        )))],
                    ),
                    &binder_mutability("m3"),
                    mojito_types::types::AddressSpaceSlot::GENERIC,
                ),
                Ty::pointer(
                    Ty::int(),
                    Origin::Projected(
                        Box::new(Origin::Param(OriginParamId(2))),
                        vec![
                            OriginSeg::Element(ElementIndex::Known(1)),
                            OriginSeg::Element(ElementIndex::Expr(int_parameter(
                                "indexed", 0, "index",
                            ))),
                        ],
                    ),
                    &binder_mutability("m3"),
                    mojito_types::types::AddressSpaceSlot::GENERIC,
                ),
                Ty::pointer(
                    Ty::int(),
                    Origin::SelfParam,
                    &Mutability::Immutable,
                    mojito_types::types::AddressSpaceSlot::GENERIC,
                ),
                Ty::pointer(
                    Ty::int(),
                    Origin::Static,
                    &Mutability::Immutable,
                    mojito_types::types::AddressSpaceSlot::GENERIC,
                ),
                Ty::pointer(
                    Ty::int(),
                    Origin::mut_cast(
                        Origin::Static,
                        mojito_types::types::LitOriginMut::Known(true),
                    ),
                    &Mutability::Mutable,
                    mojito_types::types::AddressSpaceSlot::GENERIC,
                ),
                Ty::pointer(
                    Ty::int(),
                    Origin::Untracked { mutable: false },
                    &Mutability::Immutable,
                    mojito_types::types::AddressSpaceSlot::GENERIC,
                ),
                Ty::pointer(
                    Ty::int(),
                    Origin::UnsafeAny { mutable: true },
                    &Mutability::Mutable,
                    mojito_types::types::AddressSpaceSlot::GENERIC,
                ),
                Ty::pointer(
                    Ty::int(),
                    Origin::Static,
                    &Mutability::Immutable,
                    mojito_types::types::AddressSpaceSlot::Known(5),
                ),
                Ty::pointer_from_lit_ref(&RefTy {
                    referent: Ty::int(),
                    origin: Origin::union([
                        Origin::Place(OriginPlace {
                            root: OwnerId(0),
                            path: Vec::new(),
                        }),
                        Origin::Place(OriginPlace {
                            root: OwnerId(1),
                            path: vec![OriginSeg::Field("a".into())],
                        }),
                    ]),
                    mutability: Mutability::Immutable,
                    address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                }),
                Ty::kgen_pointer(Ty::int(), mojito_types::types::AddressSpaceSlot::GENERIC),
                Ty::kgen_pointer(Ty::int(), mojito_types::types::AddressSpaceSlot::Known(3)),
                Ty::lit_ref(RefTy {
                    referent: Ty::int(),
                    origin: Origin::Param(OriginParamId(0)),
                    mutability: Mutability::Immutable,
                    address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                }),
                Ty::lit_ref(RefTy {
                    referent: Ty::int(),
                    origin: Origin::Static,
                    mutability: Mutability::Immutable,
                    address_space: mojito_types::types::AddressSpaceSlot::Known(1),
                }),
                TyKind::LitRefPack {
                    elements: vec![Ty::int(), Ty::float64()],
                    origin: Origin::Param(OriginParamId(1)),
                    mutability: binder_mutability("m0"),
                }
                .into(),
                TyKind::Ref(RefTy {
                    referent: TyKind::Struct(SymbolRef::new("List"), vec![TyArg::Ty(Ty::int())])
                        .into(),
                    origin: Origin::Untracked { mutable: true },
                    mutability: Mutability::Mutable,
                    address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                })
                .into(),
            ],
            Vec::new(),
        ),
    )]);
    assert_reprints(&program);
}

fn generic_func_ty() -> TyKind {
    TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls: vec![
            ParamDecl::Type {
                id: test_id("T"),
                name: "T".into(),
                bounds: vec!["Copyable".into()],
                trait_param: None,
                callable_bound: None,
                default: Some(Ty::int()),
                infer_only: true,
                keyword_only: false,
                variadic: false,
                constraints: vec![
                    GenericConstraint::WithMessage(
                        Box::new(GenericConstraint::And(
                            Box::new(GenericConstraint::Conforms {
                                operand: ConstraintOperand::Param(test_binder("T")),
                                trait_name: "Movable".into(),
                            }),
                            Box::new(GenericConstraint::Trivial(
                                TrivialLifecycle::Copyable,
                                ConstraintOperand::Param(test_binder("T")),
                            )),
                        )),
                        "T must copy".into(),
                    ),
                    GenericConstraint::Or(
                        Box::new(GenericConstraint::Not(Box::new(GenericConstraint::Bool(
                            false,
                        )))),
                        Box::new(GenericConstraint::Conforms {
                            operand: ConstraintOperand::Values(Box::new(ConstraintOperand::Param(
                                test_binder("Ts"),
                            ))),
                            trait_name: "Movable".into(),
                        }),
                    ),
                    GenericConstraint::PackPredicate {
                        operand: ConstraintOperand::Param(test_binder("Ts")),
                        predicate: PackPredicateRef::Alias("IsNice".into()),
                        all: true,
                    },
                    GenericConstraint::PackPredicate {
                        operand: ConstraintOperand::Param(test_binder("Ts")),
                        predicate: PackPredicateRef::Trivial(TrivialLifecycle::Deinitable),
                        all: false,
                    },
                    GenericConstraint::PackContains {
                        operand: ConstraintOperand::Param(test_binder("Ts")),
                        element: ConstraintOperand::Type(Ty::int()),
                    },
                    GenericConstraint::Le(
                        ConstraintOperand::Value(CtValue::Int(3)),
                        ConstraintOperand::PackLength(Box::new(ConstraintOperand::Param(
                            test_binder("Ts"),
                        ))),
                    ),
                    GenericConstraint::Ne(
                        ConstraintOperand::Param(test_binder("T")),
                        ConstraintOperand::Type(Ty::bool()),
                    ),
                ],
            },
            ParamDecl::Value {
                id: test_id("width"),
                name: "width".into(),
                ty: TyKind::ParamList(Ty::int()).into(),
                default: Some(
                    ParamContext::detached()
                        .infix(
                            InfixOp::Add,
                            &int_parameter("f", 0, "n"),
                            &constant(CtValue::Int(1)),
                        )
                        .expect("Int + Int builds"),
                ),
                callable_default: Some(CallableDefault::If {
                    condition: constant(CtValue::Bool(true)),
                    then_value: Box::new(CallableDefault::If {
                        condition: constant(CtValue::Bool(false)),
                        then_value: Box::new(CallableDefault::Symbol(FuncSymbolRef::bare(
                            "default_fn",
                        ))),
                        // Schema 1.188's record form, a specialization.
                        else_value: Box::new(CallableDefault::Symbol(FuncSymbolRef {
                            symbol: SymbolRef::new("default_fn"),
                            arguments: vec![TyArg::value(CtValue::Int(2))],
                        })),
                    }),
                    else_value: Box::new(CallableDefault::Parameter(test_binder("F"))),
                }),
                infer_only: false,
                keyword_only: false,
                variadic: true,
                constraints: Vec::new(),
            },
        ],
        func: FuncTy {
            environment: CallableEnvironment::Thin,
            params: Vec::new(),
            names: Vec::new(),
            ret: Ty::none(),
            required: Vec::new(),
            variadic: None,
            variadic_convention: None,
            kw_variadic: Some(Ty::int()),
            positional_only: None,
            keyword_only: Some(0),
            raises: false,
            error: None,
            conventions: Vec::new(),
            ref_params: vec![None],
            ref_return: None,
            transfers: TransferSet(Vec::new()),
            defaults: None,
        },
    }))
}

fn fancy_struct_ty() -> TyKind {
    TyKind::Struct(
        SymbolRef::new("Fancy"),
        vec![
            TyArg::Ty(TyKind::Tuple(vec![Ty::int(), Ty::bool()]).into()),
            TyArg::value(CtValue::Struct {
                name: SymbolRef::new("Layout"),
                fields: vec![
                    (
                        "shape".into(),
                        CtValue::Tuple(vec![CtValue::Int(2), CtValue::UInt(3)]),
                    ),
                    ("tag".into(), CtValue::Str("row".into())),
                ],
            }),
            TyArg::value(CtValue::List(vec![
                CtValue::Float(0x3ff0_0000_0000_0000),
                CtValue::IntLiteral(parse_int_literal("-12345678901234567890").unwrap()),
                CtValue::FloatLiteral(FloatLiteral::parse_exact("157/50").unwrap()),
                CtValue::Dtype(Dtype::Float32),
                CtValue::Dtype(Dtype::Float16),
                CtValue::Type(Ty::int()),
                CtValue::Dict {
                    spelling: Some(mojito_types::types::dict_type(Ty::int(), Ty::bool())),
                    entries: vec![(CtValue::Int(1), CtValue::Bool(true))],
                },
                CtValue::Set {
                    spelling: None,
                    elements: vec![CtValue::Str("a".into()), CtValue::Str("b".into())],
                },
            ])),
            // Schema 1.246's list of values holding a residual.
            TyArg::value_list([
                TyArg::expr(int_parameter("Holder", 1, "N")),
                TyArg::value(CtValue::Int(4)),
            ])
            .expect("a list of values"),
            TyArg::origin(Origin::union([
                Origin::Param(OriginParamId(0)),
                Origin::SelfParam,
            ])),
            // Schema 1.207's projected and unsafe-any origins.
            TyArg::origin(Origin::Projected(
                Box::new(Origin::Param(OriginParamId(0))),
                vec![OriginSeg::Interior("e".into()), OriginSeg::Subtree],
            )),
            TyArg::origin(Origin::UnsafeAny { mutable: true }),
            // Schema 1.208's `!lit.origin<mut>`.
            TyArg::Ty(TyKind::LitOrigin(mojito_types::types::LitOriginMut::Known(false)).into()),
            // Schema 1.211's mutability casts, beside `ImmOrigin(o)`.
            TyArg::origin(Origin::immutable(Origin::Param(OriginParamId(0)))),
            TyArg::origin(Origin::mut_cast(
                Origin::Static,
                mojito_types::types::LitOriginMut::Known(true),
            )),
        ],
    )
}

#[test]
fn constant_families_reprint_byte_identically() {
    let constants = vec![
        Const::Int(i64::MIN),
        Const::Float(-0.0),
        Const::IntLiteral(parse_int_literal("-123456789012345678901234567890").unwrap()),
        Const::FloatLiteral(FloatLiteral::parse_exact("-1/3").unwrap()),
        Const::FloatLiteral(FloatLiteral::parse_exact("-0.0").unwrap()),
        Const::FloatLiteral(FloatLiteral::parse_exact("42.0").unwrap()),
        Const::Bool(true),
        Const::Str("line\n\"quoted\"\t\u{7}".into()),
        Const::Function(SymbolRef::new("needs quoting!")),
        Const::FunctionInstance {
            function: SymbolRef::new("twice"),
            arguments: vec![TyArg::value(CtValue::Int(4)), TyArg::Ty(Ty::int())],
            receiver: None,
        },
        Const::FunctionInstance {
            function: SymbolRef::new("P.st"),
            arguments: Vec::new(),
            receiver: Some(Ty::new(TyKind::Struct(
                SymbolRef::new("P"),
                vec![TyArg::Ty(Ty::int())],
            ))),
        },
        Const::Dtype(Dtype::UInt16),
        Const::Dtype(Dtype::UInt1),
        Const::None,
        Const::UninitMem,
    ];
    let reg_types = vec![Ty::int(); constants.len()];
    let instrs = constants
        .into_iter()
        .enumerate()
        .map(|(index, k)| MirInstr::Const {
            dest: Reg(index as u32),
            k,
        })
        .collect();
    let program = program_with(vec![("consts".into(), function_with(reg_types, instrs))]);
    assert_reprints(&program);
}

/// A parameter constant reprints its expression: a pack's length, typed
/// `Int`, and a closed expression alike.
#[test]
fn const_param_round_trips() {
    let context = ParamContext::detached();
    let length = context.pack_query(
        &context.type_pack(&test_binder("Ts")),
        mojito_types::param_expr::PackQuery::Length,
    );
    let instrs = vec![
        MirInstr::Const {
            dest: Reg(0),
            k: Const::Param(length),
        },
        MirInstr::Const {
            dest: Reg(1),
            k: Const::Param(constant(CtValue::Bool(true))),
        },
    ];
    let program = program_with(vec![(
        "consts".into(),
        function_with(vec![Ty::int(), Ty::bool()], instrs),
    )]);
    assert!(write::program(&program).contains("param(param_pack_query"));
    assert_reprints(&program);
}

/// A generator parameter's application (`G[3]`) and a partial binding of
/// a constant generator over a parameter still open (`Add[n, _]`) reprint
/// as `param_bind_params` nodes, a `ct_generator` constant, and a
/// `generator` type.
#[test]
fn param_bind_params_round_trips() {
    let context = ParamContext::detached();
    let (program, partial) = generator_program(&context);
    let text = write::program(&program);
    assert!(text.contains("param_bind_params") && text.contains("ct_generator"));
    assert!(text.contains("generator {"), "{partial}");
    assert_reprints(&program);
}

/// An origin binder's bound argument, upstream's `!lit.origin` attribute,
/// reprints as a `param_origin` node typed by the binder's `Origin` value
/// type (schema 1.212).
#[test]
fn param_origin_round_trips() {
    let context = ParamContext::detached();
    let ty: Ty = TyKind::Struct(
        SymbolRef::new("Origin"),
        vec![
            TyArg::value(CtValue::Bool(false)),
            TyArg::origin(Origin::Static),
        ],
    )
    .into();
    let program = program_with(vec![(
        "consts".into(),
        function_with(
            vec![ty.clone()],
            vec![MirInstr::Const {
                dest: Reg(0),
                k: Const::Param(context.origin(Origin::Static, ty)),
            }],
        ),
    )]);
    assert!(write::program(&program).contains("param(param_origin"));
    assert_reprints(&program);
}

/// The reversal of a pack still open reprints as a `param_list_tabulate`
/// node, spread as the one argument of a `Tuple` type.
#[test]
fn param_list_tabulate_round_trips() {
    let context = ParamContext::detached();
    let pack = context.decl_ref(
        test_binder("Ts").id,
        "Ts",
        mojito_types::param_expr::MetaTy::type_list(),
    );
    let reversed = context.list_reverse(&pack).expect("a pack reverses");
    assert_reprints(&program_with_spread(reversed, "param_list_tabulate"));
}

/// The concatenation of a closed list and a pack still open reprints as a
/// `param_list_concat` node, spread as the one argument of a `Tuple` type.
#[test]
fn param_list_concat_round_trips() {
    let context = ParamContext::detached();
    let pack = context.decl_ref(
        test_binder("Ts").id,
        "Ts",
        mojito_types::param_expr::MetaTy::type_list(),
    );
    let closed = context.type_list(vec![Ty::int(), Ty::bool()]);
    let joined = context
        .list_concat(&[closed, pack])
        .expect("lists concatenate");
    assert_reprints(&program_with_spread(joined, "param_list_concat"));
}

/// An open type list in a value argument is the tabulation, which writes as
/// `ct_expr(param_list_tabulate …)` and reprints; an artifact older than
/// schema 1.245, which wrote it as a `ct_tuple` of types, reads as the
/// tabulation too.
#[test]
fn an_older_open_type_list_reads_as_the_tabulation() {
    let t: Ty = TyKind::Param {
        binder: test_binder("T"),
        bounds: Vec::new(),
        callable_bound: None,
        trait_param: None,
    }
    .into();
    let holder = |argument: TyArg| -> Ty {
        TyKind::Struct(SymbolRef::new("VariadicPack"), vec![argument]).into()
    };
    let current = holder(TyArg::type_list(vec![t.clone(), Ty::int()]));
    let program = |ty: Ty| program_with(vec![("main".into(), function_with(vec![ty], vec![]))]);
    let text = write::program(&program(current.clone()));
    assert!(text.contains("param_list_tabulate"), "{text}");
    assert_reprints(&program(current.clone()));
    let written = |argument: TyArg| write::program(&program(holder(argument)));
    let int = tagged(&written(TyArg::Ty(Ty::int())), "type_arg");
    let closed = written(TyArg::value(CtValue::Tuple(vec![
        CtValue::Type(Ty::int()),
        CtValue::Type(Ty::int()),
    ])));
    let older_text = closed.replacen(
        &format!("ct_tuple([ct_type({int})"),
        &format!(
            "ct_tuple([ct_type({})",
            tagged(&written(TyArg::Ty(t)), "type_arg")
        ),
        1,
    );
    assert_ne!(older_text, closed);
    let parsed = artifact(older_text.as_bytes(), "unit.mir".to_string()).expect("the text reads");
    let (_, function) = parsed.program.functions.into_iter().next().expect("main");
    assert_eq!(function.reg_types.get(&0), Some(&current));
}

/// A list of values holding a residual is its list node, which writes as
/// `ct_expr(param_list …)` and reprints; an artifact older than schema
/// 1.246, which wrote it as a `ct_tuple` holding a `ct_expr`, reads as the
/// node too.
#[test]
fn an_older_value_list_reads_as_the_list_node() {
    let holder =
        |argument: TyArg| -> Ty { TyKind::Struct(SymbolRef::new("Holder"), vec![argument]).into() };
    let current = holder(
        TyArg::value_list([
            TyArg::expr(int_parameter("Holder", 1, "N")),
            TyArg::value(CtValue::Int(4)),
        ])
        .expect("a list of values"),
    );
    let program = |ty: Ty| program_with(vec![("main".into(), function_with(vec![ty], vec![]))]);
    let text = write::program(&program(current.clone()));
    assert!(text.contains("param_list"), "{text}");
    assert_reprints(&program(current.clone()));
    let written = |argument: TyArg| write::program(&program(holder(argument)));
    let closed = written(TyArg::value(CtValue::Tuple(vec![
        CtValue::Int(4),
        CtValue::Int(4),
    ])));
    let residual = tagged(
        &written(TyArg::expr(int_parameter("Holder", 1, "N"))),
        "value_arg",
    );
    let older_text = closed.replacen("ct_tuple([ct_int(4)", &format!("ct_tuple([{residual}"), 1);
    assert_ne!(older_text, closed);
    let parsed = artifact(older_text.as_bytes(), "unit.mir".to_string()).expect("the text reads");
    let (_, function) = parsed.program.functions.into_iter().next().expect("main");
    assert_eq!(function.reg_types.get(&0), Some(&current));
}

/// The text inside the first `tag(…)` form of `text`.
fn tagged(text: &str, tag: &str) -> String {
    let start = text.find(&format!("{tag}(")).expect("the form is written") + tag.len() + 1;
    let mut depth = 0usize;
    let end = text[start..]
        .char_indices()
        .find_map(|(index, ch)| match ch {
            '(' => {
                depth += 1;
                None
            }
            ')' if depth == 0 => Some(start + index),
            ')' => {
                depth -= 1;
                None
            }
            _ => None,
        })
        .expect("the form is closed");
    text[start..end].to_string()
}

/// A program whose one register has the type `Tuple[*list]`, asserting the
/// canonical text spells `list` as the node `tag`.
/// A program binding the generator parameter `G` at `3` and the constant
/// generator `Add[a: Int, b: Int] = a + b` at the open `n`, returned
/// beside the partial binding.
fn generator_program(context: &ParamContext) -> (MirProgram, ParamExpr) {
    let decl = |owner: &str, slot: usize, name: &str| ParamDecl::Value {
        id: ParamId::new(owner, slot),
        name: name.into(),
        ty: Ty::int(),
        default: None,
        callable_default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    };
    let generator_ty = Ty::generator(vec![decl("$generator", 0, "Idx")], Ty::int());
    let g = context.decl_ref(
        test_id("G"),
        "G",
        mojito_types::param_expr::MetaTy::value(generator_ty),
    );
    let applied = context
        .bind_params(&g, &[Some(constant(CtValue::Int(3)))])
        .expect("a generator parameter applies");
    let params = vec![decl("Add", 0, "a"), decl("Add", 1, "b")];
    let reads: Vec<ParamExpr> = params
        .iter()
        .map(|param| context.decl_ref(param.id().clone(), param.name(), MetaTy::int()))
        .collect();
    let body = context
        .op(mojito_types::param_expr::ParamOp::Add, &reads)
        .expect("a sum");
    let add = constant(CtValue::Generator(Box::new(
        mojito_types::ct::GeneratorValue { params, body },
    )));
    let n = context.decl_ref(test_id("n"), "n", MetaTy::int());
    let partial = context
        .bind_params(&add, &[Some(n), None])
        .expect("a partial binding");
    let instrs = vec![
        MirInstr::Const {
            dest: Reg(0),
            k: Const::Param(applied),
        },
        MirInstr::Const {
            dest: Reg(1),
            k: Const::Param(partial.clone()),
        },
    ];
    let types = vec![
        Ty::int(),
        partial.meta().value_ty().expect("a generator type"),
    ];
    (
        program_with(vec![("generators".into(), function_with(types, instrs))]),
        partial,
    )
}

fn program_with_spread(list: ParamExpr, tag: &str) -> MirProgram {
    let spread = TyKind::Struct(
        SymbolRef::new("Tuple"),
        vec![mojito_types::types::TyArg::Ty(
            TyKind::Dependent(mojito_types::types::DependentType::Parameter(list)).into(),
        )],
    );
    let program = program_with(vec![(
        "spread".into(),
        function_with(
            vec![spread.into()],
            vec![MirInstr::Const {
                dest: Reg(0),
                k: Const::None,
            }],
        ),
    )]);
    assert!(write::program(&program).contains(&format!("dependent_parameter({tag}")));
    program
}

/// A closed vector or struct parameter value reprints as its `ct_*` value,
/// and a field of a symbolic struct parameter as a `param_field` node.
#[test]
fn const_value_and_param_field_round_trip() {
    let extent = Ty::new(TyKind::Struct(SymbolRef::new("Extent"), Vec::new()));
    let base = ParamContext::detached().decl_ref(
        test_binder("e").id,
        "e",
        mojito_types::param_expr::MetaTy::value(extent.clone()),
    );
    let rows = ParamContext::detached()
        .field(&base, "rows", mojito_types::param_expr::MetaTy::int())
        .unwrap();
    let instrs = vec![
        MirInstr::Const {
            dest: Reg(0),
            k: Const::Value(CtValue::Simd {
                dtype: Dtype::UInt64,
                lanes: vec![
                    mojito_types::ct::CtLane::Int(1),
                    mojito_types::ct::CtLane::Int(2),
                ],
            }),
        },
        MirInstr::Const {
            dest: Reg(1),
            k: Const::Value(CtValue::Struct {
                name: SymbolRef::new("Extent"),
                fields: vec![
                    ("rows".into(), CtValue::Int(2)),
                    ("cols".into(), CtValue::Int(3)),
                ],
            }),
        },
        MirInstr::Const {
            dest: Reg(2),
            k: Const::Param(rows),
        },
    ];
    let vector = Ty::simd(
        mojito_types::types::SimdDtype::Known(Dtype::UInt64),
        mojito_types::types::SimdWidth::Known(2),
    );
    let program = program_with(vec![(
        "consts".into(),
        function_with(vec![vector, extent, Ty::int()], instrs),
    )]);
    let text = write::program(&program);
    assert!(text.contains("value(ct_simd"));
    assert!(text.contains("value(ct_struct"));
    assert!(text.contains("param(param_field"));
    assert_reprints(&program);
}

/// A builtin construction's struct value reprints as a `param_struct_value`
/// node, its fields and the construction it folded from.
#[test]
fn param_struct_value_round_trips() {
    let context = ParamContext::detached();
    let l = Ty::new(TyKind::Struct(SymbolRef::new("L"), Vec::new()));
    let meta = mojito_types::param_expr::MetaTy::value(l.clone());
    let n = context.decl_ref(
        test_binder("n").id,
        "n",
        mojito_types::param_expr::MetaTy::int(),
    );
    let spelling = context.apply("L.__init__", std::slice::from_ref(&n), meta);
    let value = context.struct_value(&[("v".into(), n)], &spelling);
    let program = program_with(vec![(
        "consts".into(),
        function_with(
            vec![l],
            vec![MirInstr::Const {
                dest: Reg(0),
                k: Const::Param(value),
            }],
        ),
    )]);
    let text = write::program(&program);
    assert!(text.contains("param(param_struct_value"));
    assert_reprints(&program);
}

/// A frozen `enum` case reprints as its struct over a `ct_variant`, with
/// or without a payload.
#[test]
fn frozen_enum_case_constant_round_trip() {
    let token = Ty::new(TyKind::Struct(SymbolRef::new("Token"), Vec::new()));
    let case = |index: usize, payload: Option<CtValue>| {
        Const::Value(CtValue::Struct {
            name: SymbolRef::new("Token"),
            fields: vec![(
                "__enum_storage".into(),
                CtValue::Variant {
                    alternatives: vec![Ty::none(), Ty::int()],
                    index,
                    payload: payload.map(Box::new),
                },
            )],
        })
    };
    let instrs = vec![
        MirInstr::Const {
            dest: Reg(0),
            k: case(0, None),
        },
        MirInstr::Const {
            dest: Reg(1),
            k: case(1, Some(CtValue::Int(5))),
        },
    ];
    let program = program_with(vec![(
        "cases".into(),
        function_with(vec![token.clone(), token], instrs),
    )]);
    let text = write::program(&program);
    assert!(text.contains("ct_variant"));
    assert_reprints(&program);
}

#[test]
fn frozen_pointer_constant_round_trip() {
    let values = vec![
        CtValue::Pointer {
            memory: None,
            offset: 0,
        },
        CtValue::Pointer {
            memory: Some(vec![]),
            offset: 0,
        },
        CtValue::Pointer {
            memory: Some(vec![
                None,
                Some(CtValue::Str("nested".into())),
                Some(CtValue::Pointer {
                    memory: Some(vec![Some(CtValue::Int(7))]),
                    offset: -1,
                }),
            ]),
            offset: 1,
        },
    ];
    let ty = Ty::pointer(
        Ty::int(),
        Origin::Untracked { mutable: true },
        &Mutability::Mutable,
        mojito_types::types::AddressSpaceSlot::GENERIC,
    );
    let instructions = values
        .into_iter()
        .enumerate()
        .map(|(index, value)| MirInstr::Const {
            dest: Reg(index as u32),
            k: Const::Value(value),
        })
        .collect();
    let program = program_with(vec![(
        "frozen".into(),
        function_with(vec![ty; 3], instructions),
    )]);
    let text = write::program(&program);
    assert!(text.contains("ct_pointer"));
    assert!(text.contains("dangling"));
    assert_reprints(&program);
    assert!(!diagnostics(&text.replace("slots: dangling", "slots: invalid")).is_empty());
}

#[test]
fn unknown_value_grammar_tags_are_diagnosed() {
    assert!(
        diagnostics(&artifact_with_register_type("Frob"))
            .iter()
            .any(|message| message.contains("unknown type `Frob`"))
    );
    assert!(
        diagnostics(&artifact_with_register_type(
            "simd { dtype: int99, width: 4 }"
        ))
        .iter()
        .any(|message| message.contains("unknown dtype `int99`"))
    );
    assert!(
        diagnostics(&artifact_with_register_type("simd { dtype: int }"))
            .iter()
            .any(|message| message.contains("missing required field `width`"))
    );
    assert!(
        diagnostics(&artifact_with_register_type(
            "struct_type { name: Box, arguments: [value_arg(ct_float_literal(1/0))] }"
        ))
        .iter()
        .any(|message| message.contains("expected exact float literal"))
    );
    assert!(
        diagnostics(&artifact_with_register_type(
            "param { name: T, bounds: [], callable_bound: absent, extra: 1 }"
        ))
        .iter()
        .any(|message| message.contains("unknown field `extra`"))
    );
}

fn sample_place(root: u32) -> MirPlace {
    MirPlace {
        root,
        root_ty: Some(TyKind::Struct(SymbolRef::new("List"), vec![TyArg::Ty(Ty::int())]).into()),
        proj: vec![
            Proj::Field("data".into()),
            Proj::Index(Reg(7)),
            Proj::ConstIndex(1),
            Proj::Variant(VariantIndex::Known(0)),
            Proj::Rebind,
        ],
        projection_tys: vec![Ty::int(), Ty::int(), Ty::int(), Ty::int(), Ty::bool()],
        ty: Some(Ty::bool()),
        through: Some(9),
    }
}

fn sample_subscript_call() -> MirSubscriptCall {
    MirSubscriptCall {
        target: SymbolRef::new("List::__getitem__"),
        raises: Some(Raises {
            ty: Ty::error(),
            flag: Reg(60),
            error: ErrorSlot::Var(3),
        }),
        result_ty: Ty::int(),
        receiver_requires_place: true,
        receiver_convention: Some(ArgConvention::Mut),
        arguments: vec![
            CheckedCallArgument {
                source: CheckedCallArgumentSource::Positional(0),
                parameter_ty: Ty::int(),
                requires_place: false,
                convention: None,
                by_address: false,
            },
            CheckedCallArgument {
                source: CheckedCallArgumentSource::Keyword(1),
                parameter_ty: Ty::bool(),
                requires_place: true,
                convention: Some(ArgConvention::Ref),
                by_address: true,
            },
            CheckedCallArgument {
                source: CheckedCallArgumentSource::Default,
                parameter_ty: Ty::int(),
                requires_place: false,
                convention: Some(ArgConvention::Imm),
                by_address: false,
            },
        ],
        capture_accesses: vec![MirCaptureAccess {
            root: 3,
            path: vec![OriginSeg::Field("buffer".into()), OriginSeg::AnyIndex],
            access: CaptureAccess::Write,
        }],
        reference_result: Some(RefTy {
            referent: Ty::int(),
            origin: Origin::Place(OriginPlace {
                root: OwnerId(3),
                path: vec![OriginSeg::Interior("element".into())],
            }),
            mutability: Mutability::Mutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        }),
        param_arg_regs: vec![
            MirParamArg {
                name: Some("T".into()),
                value: None,
                expr: None,
            },
            MirParamArg {
                name: None,
                value: Some(Reg(5)),
                expr: None,
            },
        ],
        param_decls: vec![ParamDecl::Type {
            id: test_id("T"),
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
        instantiated_args: vec![TyArg::Ty(Ty::int())],
        refined_bound: Some(vec!["Copyable".into(), "Sh".into()]),
    }
}

#[test]
#[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
fn instruction_families_reprint_byte_identically() {
    let place = sample_place;
    let interior = |root: u32| MirInteriorOrigin {
        root,
        path: vec![OriginSeg::Interior("element".into()), OriginSeg::Subtree],
    };
    let instrs = vec![
        MirInstr::EstablishLoans {
            reference: 0,
            loans: vec![
                MirLoan {
                    place: place(1),
                    mutable: true,
                    interior: Some(interior(1)),
                    shared: false,
                    setup: false,
                },
                MirLoan {
                    place: place(2),
                    mutable: false,
                    interior: None,
                    shared: true,
                    setup: false,
                },
            ],
            marker: Reg(0),
            dest_interior: Some(interior(0)),
        },
        MirInstr::InvalidateInteriors {
            base: interior(2),
            except: Some(3),
            include_base_generation: true,
            marker: Reg(1),
        },
        MirInstr::MakeRef {
            dest: Reg(2),
            place: place(0),
        },
        MirInstr::ReadRef {
            dest: Reg(3),
            reference: Reg(2),
        },
        MirInstr::PointerConvert {
            dest: Reg(3),
            value: Reg(2),
        },
        MirInstr::CopyValue {
            dest: Reg(4),
            value: Reg(3),
            constructor: Some(SymbolRef::new("D.__copyinit__")),
        },
        MirInstr::MoveValue {
            dest: Reg(4),
            value: Reg(3),
            constructor: Some(SymbolRef::new("D.__moveinit__")),
        },
        MirInstr::MoveValue {
            dest: Reg(4),
            value: Reg(3),
            constructor: None,
        },
        MirInstr::WriteRef {
            reference: Reg(2),
            value: Reg(4),
        },
        MirInstr::MakeClosure {
            dest: Reg(5),
            function: SymbolRef::new("outer::lambda#1"),
            captured: Vec::new(),
            captures: vec![
                MirClosureCapture { place: place(0) },
                MirClosureCapture { place: place(1) },
                MirClosureCapture { place: place(2) },
            ],
            arguments: vec![TyArg::value(CtValue::Int(1))],
        },
        MirInstr::KeepAlive { var: 1 },
        MirInstr::MovePlace {
            dest: Reg(6),
            place: place(1),
        },
        MirInstr::DefVar {
            var: 2,
            src: Reg(6),
            binding_ty: Some(Ty::int()),
            in_place: false,
        },
        MirInstr::DefVar {
            var: 2,
            src: Reg(6),
            binding_ty: None,
            in_place: false,
        },
        MirInstr::UnOp {
            op: PrefixOp::Neg,
            dest: Reg(7),
            a: Reg(6),
            raises: Some(Raises {
                ty: Ty::error(),
                flag: Reg(64),
                error: ErrorSlot::Var(3),
            }),
        },
        MirInstr::UnOp {
            op: PrefixOp::Not,
            dest: Reg(8),
            a: Reg(7),
            raises: None,
        },
        MirInstr::BinOp {
            op: InfixOp::FloorDiv,
            dest: Reg(9),
            a: Reg(7),
            b: Reg(8),
            resolved: Some(SymbolRef::new("Tuple::__contains__")),
            raises: Some(Raises {
                ty: Ty::error(),
                flag: Reg(66),
                error: ErrorSlot::Var(3),
            }),
            refined_bound: None,
            fastmath: None,
        },
        MirInstr::Call {
            dest: Reg(10),
            func: FuncRef(SymbolRef::new("std::print")),
            raises: Some(Raises {
                ty: Ty::error(),
                flag: Reg(68),
                error: ErrorSlot::Var(3),
            }),
            args: vec![Reg(1), Reg(2), Reg(3)],
            capture_accesses: vec![MirCaptureAccess {
                root: 0,
                path: Vec::new(),
                access: CaptureAccess::Read,
            }],
            param_arg_regs: vec![MirParamArg {
                name: Some("T".into()),
                value: Some(Reg(4)),
                expr: None,
            }],
            receiver: None,
            instantiated_args: Vec::new(),
            spread: Some(1),
            result: None,
        },
        MirInstr::CallIndirect {
            dest: Reg(11),
            callee: Reg(5),
            resolved: Some(SymbolRef::new("Adder::__call__")),
            raises: None,
            args: vec![Reg(1)],
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            param_decls: vec![ParamDecl::Value {
                id: test_id("n"),
                name: "n".into(),
                ty: Ty::int(),
                default: None,
                callable_default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            }],
            instantiated_contract: Some(
                TyKind::Func(Box::new(FuncTy {
                    environment: CallableEnvironment::Default,
                    params: vec![Ty::int()],
                    names: vec!["x".into()],
                    ret: Ty::int(),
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
                    transfers: TransferSet(Vec::new()),
                    defaults: None,
                }))
                .into(),
            ),
            instantiated_args: vec![TyArg::Ty(Ty::int())],
            spread: None,
        },
        MirInstr::MethodCall {
            dest: Reg(12),
            recv: Reg(0),
            method: "append".into(),
            resolved: Some(SymbolRef::new("List::append")),
            raises: None,
            reference_result: Some(Box::new(RefTy {
                referent: Ty::int(),
                origin: Origin::Static,
                mutability: binder_mutability("m0"),
                address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
            })),
            result_adapter: Some(MirResultAdapter::new(
                CheckedResultAdapter::CopyIteratorReference,
            )),
            args: vec![Reg(4), Reg(5)],
            recv_writes: true,
            receiver_convention: Some(ArgConvention::Deinit),
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            param_decls: Vec::new(),
            instantiated_args: vec![TyArg::Ty(Ty::int())],
            spread: Some(0),
            refined_bound: Some(crate::mir::MirRefinedBound::boxed(vec!["Sh".into()])),
        },
        MirInstr::PointerStorageTake {
            dest: Reg(13),
            pointer: Reg(1),
            index: Reg(2),
            element: Ty::int(),
        },
        MirInstr::PointerStorageDestroy {
            dest: Reg(14),
            pointer: Reg(1),
            index: Reg(2),
            element: Ty::int(),
            destructor: None,
        },
        MirInstr::GetField {
            dest: Reg(19),
            base: Reg(0),
            field: "size".into(),
        },
        MirInstr::Index {
            dest: Reg(20),
            base: Reg(0),
            index: Reg(1),
            call: Some(Box::new(sample_subscript_call())),
            intrinsic: None,
        },
        MirInstr::Index {
            dest: Reg(21),
            base: Reg(0),
            index: Reg(1),
            call: None,
            intrinsic: Some(MirIntrinsicSubscript::TupleStorage),
        },
        MirInstr::MultiIndex {
            dest: Reg(23),
            object: Reg(0),
            args: vec![
                MirSubscriptArg::Index(Reg(1)),
                MirSubscriptArg::Index(Reg(4)),
            ],
            call: Some(Box::new(sample_subscript_call())),
        },
        MirInstr::MultiSet {
            receiver: Reg(0),
            args: vec![
                MirSubscriptArg::Index(Reg(1)),
                MirSubscriptArg::Index(Reg(4)),
            ],
            value: Reg(2),
            call: Box::new(sample_subscript_call()),
            value_slot: None,
        },
        MirInstr::Store {
            place: place(0),
            src: Reg(1),
        },
        MirInstr::StoreRef {
            place: place(0),
            reference: Reg(2),
        },
        MirInstr::LoadPlace {
            dest: Reg(24),
            place: place(0),
        },
        MirInstr::MakeTuple {
            dest: Reg(25),
            elems: vec![Reg(1), Reg(2)],
            element_types: Some(vec![Ty::int(), Ty::bool()]),
        },
        MirInstr::MakeTuple {
            dest: Reg(26),
            elems: Vec::new(),
            element_types: None,
        },
        MirInstr::MakeStruct {
            dest: Reg(26),
            fields: vec![Reg(1), Reg(2)],
        },
        MirInstr::MakeStruct {
            dest: Reg(26),
            fields: Vec::new(),
        },
        MirInstr::MakeArray {
            dest: Reg(26),
            elems: vec![Reg(1), Reg(2)],
        },
        MirInstr::ArrayRepeat {
            dest: Reg(26),
            value: Reg(1),
        },
        MirInstr::ArrayGet {
            dest: Reg(1),
            array: Reg(26),
            index: Const::Value(mojito_types::ct::CtValue::Index(1)),
        },
        MirInstr::StructExtract {
            dest: Reg(1),
            base: Reg(26),
            index: Const::Int(1),
        },
        MirInstr::ArrayReplace {
            dest: Reg(26),
            array: Reg(26),
            value: Reg(2),
            index: Const::Value(mojito_types::ct::CtValue::Index(0)),
        },
        MirInstr::ArrayGep {
            dest: Reg(3),
            array: Reg(2),
            index: Reg(1),
        },
        MirInstr::StackAllocation {
            dest: Reg(3),
            name: Some("x".into()),
        },
        MirInstr::StackAllocation {
            dest: Reg(3),
            name: None,
        },
        MirInstr::StackAllocLifetimeStart {
            values: vec![Reg(3)],
        },
        MirInstr::StackAllocLifetimeEnd {
            values: vec![Reg(3), Reg(4)],
        },
        MirInstr::StructGep {
            dest: Reg(4),
            container: Reg(3),
            index: FieldIndex::Known(1),
        },
        MirInstr::PopLoad {
            dest: Reg(1),
            pointer: Reg(4),
        },
        MirInstr::PopStore {
            value: Reg(1),
            pointer: Reg(4),
        },
        MirInstr::VariantBitcast {
            dest: Reg(4),
            variant: Reg(3),
            index: VariantIndex::Known(1),
        },
        MirInstr::VariantDiscrGep {
            dest: Reg(4),
            variant: Reg(3),
        },
        MirInstr::MakeVariant {
            dest: Reg(27),
            alternatives: vec![Ty::int(), Ty::none()],
            index: VariantIndex::Known(1),
            value: Reg(1),
            constructor: None,
        },
        MirInstr::VariantIs {
            dest: Reg(28),
            variant: Reg(27),
            index: VariantIndex::Known(0),
        },
        MirInstr::VariantTag {
            dest: Reg(28),
            variant: Reg(27),
        },
        MirInstr::VariantGet {
            dest: Reg(29),
            variant: Reg(27),
            index: VariantIndex::Known(1),
        },
        MirInstr::VariantTake {
            dest: Reg(31),
            variant: Reg(27),
            index: VariantIndex::Known(1),
        },
        MirInstr::VariantCopy {
            dest: Reg(31),
            variant: Reg(27),
            index: VariantIndex::Known(1),
            constructor: Some(SymbolRef::new("Box.__copyinit__")),
        },
        MirInstr::MakeSimd {
            dest: Reg(35),
            dtype: mojito_types::types::SimdDtype::Known(Dtype::Float32),
            width: mojito_types::types::SimdWidth::Known(4),
            elems: vec![Reg(1), Reg(2), Reg(3), Reg(4)],
        },
        MirInstr::Pop {
            dest: Reg(35),
            op: mojito_types::mlir::PopOp::Rem,
            operands: vec![Reg(1), Reg(2)],
            fastmath: None,
        },
        MirInstr::Pop {
            dest: Reg(35),
            op: mojito_types::mlir::PopOp::Fma,
            operands: vec![Reg(1), Reg(2), Reg(3)],
            fastmath: Some(Const::Value(mojito_types::ct::CtValue::MlirAttr(
                "#pop.fmf<contract>".into(),
            ))),
        },
        MirInstr::Atomic {
            dest: Some(Reg(35)),
            op: mojito_types::mlir::AtomicOp::Rmw(mojito_types::mlir::AtomicBinOp::Add),
            reference: Some(Reg(1)),
            operands: vec![Reg(2)],
            ordering: Const::Value(mojito_types::ct::CtValue::MlirAttr(
                "#pop.atomic_ordering<seq_cst>".into(),
            )),
            failure_ordering: None,
            syncscope: Some(Const::Value(mojito_types::ct::CtValue::KgenString(
                String::new(),
            ))),
        },
        MirInstr::Atomic {
            dest: Some(Reg(35)),
            op: mojito_types::mlir::AtomicOp::Cmpxchg { weak: true },
            reference: Some(Reg(1)),
            operands: vec![Reg(2), Reg(3)],
            ordering: Const::Value(mojito_types::ct::CtValue::MlirAttr(
                "#pop.atomic_ordering<acquire>".into(),
            )),
            failure_ordering: Some(Const::Value(mojito_types::ct::CtValue::MlirAttr(
                "#pop.atomic_ordering<monotonic>".into(),
            ))),
            syncscope: None,
        },
        MirInstr::Atomic {
            dest: None,
            op: mojito_types::mlir::AtomicOp::Fence,
            reference: None,
            operands: Vec::new(),
            ordering: Const::Value(mojito_types::ct::CtValue::MlirAttr(
                "#pop.atomic_ordering<acq_rel>".into(),
            )),
            failure_ordering: None,
            syncscope: None,
        },
        MirInstr::IsRunInComptimeInterpreter { dest: Reg(35) },
        MirInstr::SourceLoc {
            dest: Reg(35),
            inline_count: Const::Value(mojito_types::ct::CtValue::Index(1)),
            location: vec![
                mojito_common::token::SourceSpan::new(Some("/lib/f.mojo".into()), (4, 19)),
                mojito_common::token::SourceSpan::new(None, (30, 42)),
            ],
        },
        MirInstr::Pop {
            dest: Reg(35),
            op: mojito_types::mlir::PopOp::Max,
            operands: vec![Reg(1), Reg(2)],
            fastmath: None,
        },
        MirInstr::Pop {
            dest: Reg(35),
            op: mojito_types::mlir::PopOp::Ult,
            operands: vec![Reg(1), Reg(2)],
            fastmath: None,
        },
        MirInstr::SimdCast {
            dest: Reg(36),
            value: Reg(35),
            dtype: mojito_types::types::SimdDtype::Known(Dtype::Int32),
            width: mojito_types::types::SimdWidth::Known(4),
            fastmath: Some(Const::Value(mojito_types::ct::CtValue::MlirAttr(
                "#pop.fmf<fast>".into(),
            ))),
        },
        MirInstr::SimdShuffle {
            dest: Reg(37),
            value: Reg(35),
            other: None,
            mask: LaneMask::Known(vec![3, 1, 2, 0]),
        },
        MirInstr::SimdShuffle {
            dest: Reg(38),
            value: Reg(35),
            other: Some(Reg(36)),
            mask: LaneMask::Known(vec![0, 1, 2, 3, 4, 5, 6, 7]),
        },
        MirInstr::SimdShuffle {
            dest: Reg(38),
            value: Reg(35),
            other: Some(Reg(36)),
            mask: LaneMask::Attribute(int_parameter("f", 2, "mask")),
        },
        MirInstr::Drop {
            reg: Reg(2),
            destructor: Some(SymbolRef::new("D.__deinit__")),
        },
        MirInstr::DeclareVar { var: 1 },
        MirInstr::UseVar {
            dest: Reg(3),
            var: 1,
            mode: UseMode::Forward,
            constructor: None,
        },
        MirInstr::UseVar {
            dest: Reg(4),
            var: 1,
            mode: UseMode::Move,
            constructor: Some(SymbolRef::new("D.__moveinit__")),
        },
        MirInstr::DropVar {
            var: 1,
            destructor: None,
        },
        MirInstr::ConsumeVar { var: 2 },
        MirInstr::DropPlace {
            place: place(0),
            destructor: Some(SymbolRef::new("D.__deinit__")),
        },
        MirInstr::MarkInitialized { place: place(0) },
        MirInstr::MarkDestroyed { place: place(0) },
        MirInstr::Unsupported("no lowering for frobnication".into()),
    ];
    let mut function = function_with(vec![Ty::int(); 43], instrs);
    function.body.term = MirTerm::Return(Some(Reg(0)));
    let program = program_with(vec![("instructions".into(), function)]);
    assert_reprints(&program);
}

#[test]
fn error_return_terminator_reprints() {
    let mut function = function_with(
        vec![Ty::error()],
        vec![MirInstr::DefVar {
            var: 0,
            src: Reg(0),
            binding_ty: Some(Ty::error()),
            in_place: false,
        }],
    );
    function.n_vars = 1;
    function.var_names = vec!["$error".to_string()];
    function.var_tys.insert(0, Ty::error());
    function.error_slot = Some(ErrorSlot::Var(0));
    function.body.term = MirTerm::ErrorReturn;
    let mut program = program_with(vec![("raising".into(), function)]);
    program
        .declarations
        .functions
        .push(raising_declaration("raising"));
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("error_slot: $v0,"));
    assert!(text.contains("terminator: error_return {}"));
}

#[test]
fn an_error_return_older_than_1_108_stores_into_the_function_error_slot() {
    let text = artifact_with_instruction("const { dest: %r0, value: string(\"boom\") }")
        .replace(
            "raises: false,\n      error_type: absent",
            "raises: true,\n      error_type: absent",
        )
        .replace(
            "terminator: try.yield {} }]\n",
            "terminator: error_return { src: %r0 } }]\n",
        );
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("older text reads");
    let function = &parsed.program.functions[0].1;
    assert_eq!(function.error_slot, Some(ErrorSlot::Var(0)));
    assert_eq!(function.var_names, ["$error"]);
    assert!(matches!(
        function.body.instructions()[..],
        [
            _,
            MirInstr::DefVar {
                var: 0,
                src: Reg(0),
                ..
            }
        ]
    ));
    assert!(matches!(function.body.term, MirTerm::ErrorReturn));
}

#[test]
fn nested_try_regions_reprint_without_region_source_marks() {
    let region_block = |term: MirTerm| MirBlock {
        instrs: vec![MirInstr::KeepAlive { var: 0 }.into()],
        term,
    };
    let inner_try = MirInstr::Try {
        label: TryLabel(1),
        results: Vec::new(),
        body: Box::new(region_block(MirTerm::TryRaise {
            label: TryLabel(0),
            handler: 0,
            values: Vec::new(),
        })),
        handlers: vec![MirHandler::unreachable(None)],
        else_args: Vec::new(),
        orelse: None,
        finally: None,
    };
    let outer_try = MirInstr::Try {
        label: TryLabel(0),
        results: Vec::new(),
        body: Box::new(MirBlock {
            instrs: vec![inner_try.into()],
            term: MirTerm::TryYield(Vec::new()),
        }),
        handlers: vec![MirHandler {
            error: Some(ErrorSlot::Var(3)),
            args: Vec::new(),
            block: region_block(MirTerm::TryYield(Vec::new())),
        }],
        else_args: Vec::new(),
        orelse: Some(Box::new(region_block(MirTerm::TryYield(Vec::new())))),
        finally: None,
    };
    let program = program_with(vec![(
        "regions".into(),
        function_with(Vec::new(), vec![outer_try]),
    )]);
    let text = write::program(&program);
    let parsed =
        artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse canonical artifact");
    assert_eq!(write::program(&parsed.program), text);
    // Region-local blocks stay out of the source map: the enclosing
    // instruction path brackets them and the canonical verifier resolves
    // only function-level block paths.
    let paths: Vec<&str> = parsed.source_map.iter().map(|(path, _)| path).collect();
    assert_eq!(
        paths,
        [
            "artifact",
            "function/regions",
            "function/regions/bb0",
            "function/regions/bb0/instruction/0",
            "function/regions/bb0/terminator",
        ]
    );
}

/// A `try` whose second handler (`lit.try`'s `exceptRegions[1]`) has its
/// own slot and argument, entered by a `try.raise` naming handler 1, reads
/// back as written.
#[test]
fn a_try_with_two_handlers_round_trips() {
    let try_op = MirInstr::Try {
        label: TryLabel(0),
        results: Vec::new(),
        body: Box::new(MirBlock {
            instrs: Vec::new(),
            term: MirTerm::TryRaise {
                label: TryLabel(0),
                handler: 1,
                values: vec![Reg(0)],
            },
        }),
        handlers: vec![
            MirHandler {
                error: Some(ErrorSlot::Var(0)),
                args: Vec::new(),
                block: MirBlock {
                    instrs: Vec::new(),
                    term: MirTerm::TryYield(Vec::new()),
                },
            },
            MirHandler {
                error: Some(ErrorSlot::Var(1)),
                args: vec![Reg(1)],
                block: MirBlock {
                    instrs: Vec::new(),
                    term: MirTerm::TryYield(Vec::new()),
                },
            },
        ],
        else_args: Vec::new(),
        orelse: None,
        finally: None,
    };
    let program = program_with(vec![(
        "handlers".into(),
        function_with(vec![Ty::int(), Ty::int()], vec![try_op]),
    )]);
    let text = write::program(&program);
    assert!(
        text.contains("extra_handlers: [handler { error: present($v1)"),
        "{text}"
    );
    assert!(
        text.contains("try.raise { label: try0, handler: 1, values: [%r0] }"),
        "{text}"
    );
    let parsed =
        artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse canonical artifact");
    assert_eq!(write::program(&parsed.program), text);
    let MirInstr::Try { handlers, .. } = &*parsed.program.functions[0].1.body.instrs[0] else {
        panic!("the try reads");
    };
    assert_eq!(handlers.len(), 2);
    assert_eq!(handlers[1].args, vec![Reg(1)]);
}

/// A `try`'s `finally`, `lit.try`'s region before `lower-semantic-cf`,
/// writes as `finalbody` from MIR 1.291 and reads back as written.
#[test]
fn a_try_with_a_finally_round_trips() {
    let try_op = MirInstr::Try {
        label: TryLabel(0),
        results: Vec::new(),
        body: Box::new(MirBlock {
            instrs: Vec::new(),
            term: MirTerm::TryYield(Vec::new()),
        }),
        handlers: vec![MirHandler::unreachable(Some(ErrorSlot::Var(0)))],
        else_args: Vec::new(),
        orelse: None,
        finally: Some(Box::new(MirBlock {
            instrs: vec![
                MirInstr::Const {
                    dest: Reg(0),
                    k: Const::Int(1),
                }
                .into(),
            ],
            term: MirTerm::TryYield(Vec::new()),
        })),
    };
    let program = program_with(vec![(
        "finally".into(),
        function_with(vec![Ty::int()], vec![try_op]),
    )]);
    let text = write::program(&program);
    assert!(text.contains("finalbody: present(["), "{text}");
    let parsed =
        artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse canonical artifact");
    assert_eq!(write::program(&parsed.program), text);
    let MirInstr::Try { finally, .. } = &*parsed.program.functions[0].1.body.instrs[0] else {
        panic!("the try reads");
    };
    assert!(
        finally
            .as_ref()
            .is_some_and(|finally| finally.instrs.len() == 1)
    );
}

/// MIR before 1.267 writes `handler: absent` for a `try` nothing raises
/// to; it reads as upstream's `UnreachableOp` stub, keeping its slot.
#[test]
fn an_absent_handler_reads_as_an_unreachable_stub() {
    let try_op = MirInstr::Try {
        label: TryLabel(0),
        results: Vec::new(),
        body: Box::new(MirBlock {
            instrs: Vec::new(),
            term: MirTerm::TryYield(Vec::new()),
        }),
        handlers: vec![MirHandler::unreachable(Some(ErrorSlot::Var(0)))],
        else_args: Vec::new(),
        orelse: None,
        finally: None,
    };
    let program = program_with(vec![(
        "stub".into(),
        function_with(Vec::new(), vec![try_op]),
    )]);
    let text = write::program(&program);
    let stub = "handler: present([bb0 { instructions: [], terminator: unreachable {} }])";
    assert!(text.contains(stub), "{text}");
    let header = format!(
        "{} {}.{}",
        crate::mir::text::MAGIC,
        crate::mir::text::VERSION_MAJOR,
        crate::mir::text::VERSION_MINOR
    );
    let older = text
        .replacen(&header, "mojito-mir 1.266", 1)
        .replace(stub, "handler: absent");
    let parsed = artifact(older.as_bytes(), "unit.mir".to_string()).expect("1.266 text reads");
    let MirInstr::Try { handlers, .. } = &*parsed.program.functions[0].1.body.instrs[0] else {
        panic!("the try reads");
    };
    let [handler] = &handlers[..] else {
        panic!("the try has one handler");
    };
    assert!(handler.is_unreachable());
    assert_eq!(handler.error.and_then(ErrorSlot::var), Some(0));
    assert_eq!(write::program(&parsed.program), text);
}

/// MIR 1.88 has no CFG terminator: an older artifact whose block ends in
/// one names it as an unknown terminator.
#[test]
fn a_cfg_terminator_is_an_unknown_terminator() {
    let program = program_with(vec![("f".into(), function_with(Vec::new(), Vec::new()))]);
    let text = write::program(&program);
    let header = format!(
        "{} {}.{}",
        crate::mir::text::MAGIC,
        crate::mir::text::VERSION_MAJOR,
        crate::mir::text::VERSION_MINOR
    );
    assert!(text.contains("terminator: try.yield { values: [] }"));
    let lowered = text.replacen(&header, "mojito-mir 1.87", 1).replace(
        "terminator: try.yield { values: [] }",
        "terminator: jump { target: bb0 }",
    );
    let found = diagnostics(&lowered);
    assert!(
        found
            .iter()
            .any(|message| message.contains("unknown terminator `jump`")),
        "{found:?}"
    );
}

fn artifact_with_instruction(instruction_text: &str) -> String {
    format!(
        "mojito-mir 1.0\nartifact {{\n  features: [],\n  files: [],\n  structs: [],\n  \
         decls: [],\n  functions: [\n    fn {{\n      name: main,\n      registers: 1,\n      \
         vars: 0,\n      var_names: [],\n      params: 0,\n      param_types: [],\n      \
         owned_params: [],\n      deinit_params: [],\n      ref_params: [],\n      \
         returns_reference: false,\n      var_types: [],\n      return_type: present(None),\n      \
         raises: false,\n      error_type: absent,\n      register_types: [],\n      \
         locations: [],\n      blocks: [bb0 {{ instructions: [{instruction_text}], \
         terminator: try.yield {{}} }}]\n    }}\n  ]\n}}\n"
    )
}

#[test]
fn tries_older_than_1_92_take_the_labels_their_raises_meant() {
    // An outer `try` with a handler holds a handler-less `try`; a raise in
    // the inner body reached the outer handler, and one in the outer
    // handler left the function.
    let text = artifact_with_instruction(
        "try { body: [bb0 { instructions: [try { body: [bb0 { instructions: [], \
         terminator: raise { src: %r0 } }], handler: absent, orelse: absent, \
         finalbody: absent, cleanup: [] }], terminator: try.yield {} }], \
         handler: present(handler { error_var: absent, blocks: [bb0 { instructions: [], \
         terminator: raise { src: %r0 } }] }), orelse: absent, finalbody: absent, cleanup: [] }",
    );
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("older text reads");
    // The raise into the outer `try` stores its error into the slot the
    // upgrade declares before it.
    let [
        MirInstr::DeclareVar { var: declared },
        MirInstr::Try {
            label,
            body,
            handlers,
            ..
        },
    ] = &parsed.program.functions[0].1.body.instructions()[..]
    else {
        panic!("the outer try reads");
    };
    let [
        MirHandler {
            error: Some(slot),
            block: handler,
            ..
        },
    ] = &handlers[..]
    else {
        panic!("the outer try has one handler, with a slot");
    };
    assert_eq!(*label, TryLabel(0));
    assert_eq!(Some(*declared), slot.var());
    let MirInstr::Try {
        label: inner,
        body: inner_body,
        ..
    } = &*body.instrs[0]
    else {
        panic!("the inner try reads");
    };
    assert_eq!(*inner, TryLabel(1));
    assert!(matches!(
        inner_body.term,
        MirTerm::TryRaise {
            label: TryLabel(0),
            ..
        }
    ));
    assert!(matches!(
        inner_body.instructions()[..],
        [MirInstr::DefVar { var, src: Reg(0), .. }] if ErrorSlot::Var(*var) == *slot
    ));
    // The raise in the outer handler stores into the function's error
    // slot, which the upgrade adds past the `try`'s.
    let error_slot = parsed.program.functions[0].1.error_slot;
    assert!(error_slot.is_some_and(|error| error != *slot));
    assert!(matches!(handler.term, MirTerm::ErrorReturn));
    assert!(matches!(
        handler.instructions()[..],
        [MirInstr::DefVar { var, src: Reg(0), .. }] if Some(ErrorSlot::Var(*var)) == error_slot
    ));
}

#[test]
fn a_finally_and_cleanup_lists_older_than_1_92_are_rejected() {
    let finally = artifact_with_instruction(
        "try { body: [bb0 { instructions: [], terminator: try.yield {} }], handler: absent, \
         orelse: absent, finalbody: present([bb0 { instructions: [], terminator: try.yield {} }]), \
         cleanup: [] }",
    );
    assert!(
        diagnostics(&finally)
            .iter()
            .any(|message| message.contains("older than MIR 1.291 holds no `finally`"))
    );
    let cleanup = artifact_with_instruction(
        "try { body: [bb0 { instructions: [], terminator: try.yield {} }], handler: absent, \
         orelse: absent, finalbody: absent, cleanup: [$v0] }",
    );
    assert!(
        diagnostics(&cleanup)
            .iter()
            .any(|message| message.contains("lists no raise-edge cleanup since MIR 1.92"))
    );
    let returned = artifact_with_instruction(
        "try { label: try0, body: [bb0 { instructions: [], \
         terminator: return.cleanup { value: absent, cleanup: [] } }], handler: absent, \
         orelse: absent }",
    );
    assert!(
        diagnostics(&returned)
            .iter()
            .any(|message| message.contains("`return.cleanup` is gone since MIR 1.92"))
    );
}

#[test]
fn malformed_instruction_payloads_are_diagnosed() {
    assert!(
        diagnostics(&artifact_with_instruction("ref.make { dest: %r0 }"))
            .iter()
            .any(|message| message.contains("missing required field `place`"))
    );
    assert!(
        diagnostics(&artifact_with_instruction("frob.nicate { dest: %r0 }"))
            .iter()
            .any(|message| message.contains("unknown instruction `frob.nicate`"))
    );
    assert!(
        diagnostics(&artifact_with_instruction(
            "try { label: try0, body: [bb1 { instructions: [], terminator: try.yield {} }], \
             handler: absent, orelse: absent }"
        ))
        .iter()
        .any(|message| message.contains("expected `bb0` record, found `bb1`"))
    );
    assert!(
        diagnostics(&artifact_with_instruction(
            "index.multi { dest: %r0, object: %r0, args: [slice_arg { kind: slice, \
             lower: absent, upper: absent, step: absent }], object_place: absent, \
             arg_places: [], kwarg_places: [], call: absent }"
        ))
        .iter()
        .any(|message| message.contains("expected subscript argument"))
    );
}

#[test]
fn declaration_metadata_reprints_byte_identically() {
    let boxed = MirStructDeclaration {
        name: "Box".into(),
        module: String::new(),
        fields: vec![("value".into(), Ty::int()), ("tag".into(), Ty::bool())],
        param_decls: vec![ParamDecl::Type {
            id: test_id("T"),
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
        explicit_destructors: HashMap::from([("_finish".into(), true), ("__del__".into(), false)]),
        provided_defaults: Vec::new(),
        explicit_destroy: Some(mojito_checked::declaration::ExplicitDestroyObligation {
            message: "explicit destroy required".into(),
            declared: true,
            fields: HashMap::from([("inner".into(), "Linear".into())]),
        }),
        conformances: vec![
            mojito_checked::checked::StructConformance {
                trait_name: "Copyable".into(),
                conditions: vec![GenericConstraint::Conforms {
                    operand: ConstraintOperand::Param(ParamRef {
                        id: test_id("T"),
                        name: "T".into(),
                    }),
                    trait_name: "Copyable".into(),
                }],
            },
            mojito_checked::checked::StructConformance {
                trait_name: "Hashable".into(),
                conditions: Vec::new(),
            },
        ],
        declared: vec![
            mojito_checked::checked::StructConformance {
                trait_name: "Shape".into(),
                conditions: vec![GenericConstraint::Bool(true)],
            },
            mojito_checked::checked::StructConformance {
                trait_name: "Copyable".into(),
                conditions: vec![GenericConstraint::Conforms {
                    operand: ConstraintOperand::Param(ParamRef {
                        id: test_id("T"),
                        name: "T".into(),
                    }),
                    trait_name: "Copyable".into(),
                }],
            },
        ],
        register_passable: true,
        transparent_wrapper: false,
        associated_types: vec![(
            "Element".into(),
            TyKind::Param {
                binder: ParamRef {
                    id: test_id("T"),
                    name: "T".into(),
                },
                bounds: Vec::new(),
                callable_bound: None,
                trait_param: None,
            }
            .into(),
        )],
        parameterized_associated_types: vec![
            mojito_checked::declaration::ParameterizedAssociatedType {
                name: "IteratorType".into(),
                params: vec![
                    mojito_checked::declaration::AssociatedParameter::Type(test_binder("U")),
                    mojito_checked::declaration::AssociatedParameter::Value(test_binder("n")),
                    mojito_checked::declaration::AssociatedParameter::Origin(
                        mojito_types::origin::OriginParamId(3),
                    ),
                ],
                template: TyKind::Struct(
                    SymbolRef::new("_Iter"),
                    vec![
                        TyArg::Ty(
                            TyKind::Param {
                                binder: test_binder("U"),
                                bounds: Vec::new(),
                                callable_bound: None,
                                trait_param: None,
                            }
                            .into(),
                        ),
                        TyArg::origin(mojito_types::origin::Origin::Param(
                            mojito_types::origin::OriginParamId(3),
                        )),
                    ],
                )
                .into(),
            },
        ],
        associated_values: vec![
            ("K".into(), constant(CtValue::Int(7))),
            (
                "Size".into(),
                ParamContext::detached().type_member(
                    &ParamContext::detached().type_shape(
                        TyKind::Param {
                            binder: test_binder("T"),
                            bounds: vec!["HasK".into()],
                            callable_bound: None,
                            trait_param: None,
                        }
                        .into(),
                    ),
                    "K",
                    &[],
                    MetaTy::int(),
                ),
            ),
            ("First".into(), generator_read()),
        ],
        parameterized_associated_values: vec![generator_member()],
        witness_tables: vec![mojito_checked::declaration::WitnessTable {
            trait_name: "MySized".into(),
            witnesses: vec![mojito_checked::declaration::Witness {
                requirement: format!("__trait_dispatch.__len__{OV_SEP}SelfRead"),
                member: "Box.__len__".into(),
            }],
        }],
        members: vec![crate::mir::MirStructMember {
            member: "__deinit__".into(),
            symbol: "Box.__deinit__".into(),
        }],
    };
    let zebra = MirStructDeclaration {
        name: "Zebra needs quoting!".into(),
        module: String::new(),
        fields: Vec::new(),
        param_decls: Vec::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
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
    };
    let add = MirFunctionDeclaration {
        lowered_name: "add".into(),
        param_names: vec!["lhs".into(), "rhs".into(), "scale".into()],
        param_types: vec![
            Ty::int(),
            Ty::int(),
            Ty::lit_ref(mojito_types::origin::RefTy {
                referent: Ty::float64(),
                origin: mojito_types::origin::Origin::Param(OriginParamId(1)),
                mutability: mojito_types::origin::Mutability::Mutable,
                address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
            }),
        ],
        defaults: vec![
            None,
            Some(CheckedConst::Int(parse_int_literal("-7").unwrap())),
            Some(CheckedConst::Float(
                FloatLiteral::parse_exact("157/50").unwrap(),
            )),
        ],
        required: vec![true, false, false],
        variadic: Some(Ty::int()),
        variadic_convention: Some(ArgConvention::Var),
        variadic_index: Some(3),
        kw_variadic: Some(Ty::bool()),
        kw_variadic_convention: Some(ArgConvention::Imm),
        positional_only: Some(1),
        keyword_only: Some(2),
        param_decls: vec![ParamDecl::Value {
            id: test_id("n"),
            name: "n".into(),
            ty: Ty::int(),
            default: Some(constant(CtValue::Int(2))),
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }],
        has_receiver: true,
        receiver_convention: Some(ArgConvention::Mut),
        param_conventions: vec![None, Some(ArgConvention::Imm), Some(ArgConvention::Ref)],
        ret_ty: Ty::int(),
        returns_reference: true,
        result_convention: mojito_checked::checked::ResultConvention::Direct,
        raises: true,
        error_ty: Some(Ty::error()),
        ref_params: vec![false, false, true],
        receiver_ref: None,
        availability: vec![GenericConstraint::WithMessage(
            Box::new(GenericConstraint::Conforms {
                operand: ConstraintOperand::Param(ParamRef {
                    id: test_id("T"),
                    name: "T".into(),
                }),
                trait_name: "Defaultable".into(),
            }),
            "needs a default".into(),
        )],
        enclosing: None,
        region_binders: Vec::new(),
        inline: mojito_checked::declaration::InlineLevel::Always,
        provenance: mojito_checked::declaration::FunctionProvenance::default(),
    };
    let other = MirFunctionDeclaration {
        lowered_name: "aaa_first".into(),
        param_names: vec![
            "flag".into(),
            "nothing".into(),
            "dtype".into(),
            "made".into(),
            "applied".into(),
        ],
        param_types: vec![Ty::bool(), Ty::none(), Ty::dtype(), Ty::int(), Ty::int()],
        defaults: vec![
            Some(CheckedConst::Bool(true)),
            Some(CheckedConst::None),
            None,
            Some(CheckedConst::Evaluate {
                function: SymbolRef::new("$default$aaa_first$made"),
                arguments: Vec::new(),
            }),
            Some(CheckedConst::Evaluate {
                function: SymbolRef::new("$default$T.g$x"),
                arguments: vec![
                    TyArg::Ty(TyKind::Struct(SymbolRef::new("A"), Vec::new()).into()),
                    TyArg::value(CtValue::Int(4)),
                ],
            }),
        ],
        required: vec![false, false, false, false, false],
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
        param_conventions: vec![None, None, None, None, None],
        ret_ty: Ty::none(),
        returns_reference: false,
        result_convention: mojito_checked::checked::ResultConvention::Direct,
        raises: false,
        error_ty: None,
        ref_params: vec![false, false, false, false, false],
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: Some("add".into()),
        region_binders: vec![ParamDecl::Value {
            id: ParamId::new("$comptime_for@main.mojo:10..20", 0),
            name: "i".into(),
            ty: Ty::int(),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }],
        inline: mojito_checked::declaration::InlineLevel::NoDebug,
        provenance: mojito_checked::declaration::FunctionProvenance::default(),
    };
    let mut program = program_with(vec![("main".into(), function_with(Vec::new(), Vec::new()))]);
    // Deliberately unsorted: the canonical writer sorts by name, so the
    // reprint equality also proves parse keeps the sorted order.
    program.declarations = MirDeclarations {
        structs: vec![zebra, boxed],
        functions: vec![add, other],
        traits: metadata_traits(),
        imported: None,
        collectors: mojito_checked::declarations::CollectorParams::default(),
    };
    assert_reprints(&program);
}

/// The trait declarations [`declaration_metadata_reprints_byte_identically`]
/// reprints: a trait whose name needs quoting, and overloads of one
/// requirement.
fn metadata_traits() -> Vec<TraitDeclaration> {
    vec![
        TraitDeclaration {
            name: "Shape".into(),
            param_decls: vec![TraitDeclaration::self_binder("Shape")],
            refines: vec!["Copyable".into(), "needs quoting!".into()],
            requirements: vec![
                TraitRequirement {
                    name: "area".into(),
                    arity: 0,
                    dispatch: format!("__trait_dispatch.area{OV_SEP}"),
                    param_names: Vec::new(),
                    param_types: Vec::new(),
                    defaults: Vec::new(),
                    param_conventions: Vec::new(),
                    variadic_index: None,
                    required: Vec::new(),
                    positional_only: None,
                    keyword_only: None,
                    variadic: None,
                    kw_variadic: None,
                    variadic_convention: None,
                    receiver_convention: None,
                    param_decls: Vec::new(),
                    return_type: Ty::none(),
                },
                TraitRequirement {
                    name: "area".into(),
                    arity: 2,
                    dispatch: format!("__trait_dispatch.area{OV_SEP}Int$Self"),
                    param_names: vec!["scale".into(), "other".into()],
                    param_types: vec![Ty::int(), Ty::self_type()],
                    defaults: vec![
                        None,
                        Some(CheckedConst::Evaluate {
                            function: SymbolRef::new("$default$Shape.area$other"),
                            arguments: Vec::new(),
                        }),
                    ],
                    param_conventions: vec![Some(ArgConvention::Mut), None],
                    variadic_index: Some(2),
                    required: vec![true, false],
                    positional_only: None,
                    keyword_only: Some(2),
                    variadic: Some(Ty::int()),
                    kw_variadic: None,
                    variadic_convention: Some(ArgConvention::Var),
                    receiver_convention: Some(ArgConvention::Mut),
                    param_decls: Vec::new(),
                    return_type: Ty::self_type(),
                },
            ],
        },
        TraitDeclaration {
            name: "needs quoting!".into(),
            param_decls: vec![TraitDeclaration::self_binder("needs quoting!")],
            refines: Vec::new(),
            requirements: Vec::new(),
        },
    ]
}

/// A parameterized value member read through a bound, `T.get[0]`.
fn generator_read() -> ParamExpr {
    let context = ParamContext::detached();
    context.type_member(
        &context.type_shape(
            TyKind::Param {
                binder: test_binder("T"),
                bounds: vec!["HasGet".into()],
                callable_bound: None,
                trait_param: None,
            }
            .into(),
        ),
        "get",
        &[constant(CtValue::Int(0))],
        MetaTy::int(),
    )
}

/// A conformer's parameterized value member, `comptime get[idx: Int]: Int
/// = idx`.
fn generator_member() -> mojito_checked::declaration::ParameterizedAssociatedValue {
    mojito_checked::declaration::ParameterizedAssociatedValue {
        name: "get".into(),
        params: vec![ParamDecl::Value {
            id: test_id("idx"),
            name: "idx".into(),
            ty: Ty::int(),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }],
        body: ParamContext::detached().decl_ref(test_id("idx"), "idx", MetaTy::int()),
    }
}

#[test]
fn a_trait_record_before_requirements_reads_with_none() {
    let mut program = program_with(vec![("main".into(), function_with(Vec::new(), Vec::new()))]);
    program.declarations.traits = vec![TraitDeclaration {
        name: "Shape".into(),
        param_decls: vec![TraitDeclaration::self_binder("Shape")],
        refines: Vec::new(),
        requirements: Vec::new(),
    }];
    let text = write::program(&program)
        .replacen("mojito-mir 1.44", "mojito-mir 1.43", 1)
        .replacen(", requirements: []", "", 1);
    assert!(!text.contains("requirements"));
    let parsed =
        artifact(text.as_bytes(), "unit.mir".to_string()).expect("an older artifact reads");
    assert_eq!(
        parsed.program.declarations.traits,
        program.declarations.traits
    );
}

#[test]
fn malformed_declaration_metadata_is_diagnosed() {
    let text = "mojito-mir 1.0\nartifact { features: [], files: [], structs: [struct { \
                name: Box, fields: [], mut_self_methods: [], fieldwise_init: false, \
                param_decls: [], explicit_destroy_message: absent, explicit_destructors: \
                [destructor { name: f, raises: true }, destructor { name: f, raises: \
                false }] }], decls: [decl { lowered_name: add }], functions: [] }\n";
    let messages = diagnostics(text);
    assert!(
        messages
            .iter()
            .any(|message| message.contains("duplicate destructor `f`"))
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("missing required field `param_names`"))
    );
}

#[test]
fn func_types_reject_param_decls() {
    let text = artifact_with_register_type(
        "func { environment: default, param_decls: [type_param { name: T, bounds: [], \
         callable_bound: absent, default: absent, infer_only: false, variadic: false, \
         constraints: [] }], params: [], names: [], return_type: None, required: [], \
         variadic: absent, kw_variadic: absent, positional_only: absent, keyword_only: \
         absent, raises: false, error_type: absent, conventions: [], ref_params: [], \
         ref_return: absent, transfers: [] }",
    );
    assert!(
        diagnostics(&text)
            .iter()
            .any(|message| message.contains("`func` types take no param_decls"))
    );
}

/// A generic callable over one `Int` binder whose only parameter is
/// `Buf[<size>]`, in the text of `version`.
fn sized_callable_text(version: &str, size: &str) -> String {
    artifact_with_register_type(&format!(
        "generic_func {{ environment: default, param_decls: [value_param {{ name: n, type: Int, \
         default: absent, callable_default: absent, infer_only: false, variadic: false, \
         constraints: [] }}], params: [struct_type {{ name: Buf, arguments: [value_arg({size})] \
         }}], names: [x], return_type: None, required: [true], variadic: absent, kw_variadic: \
         absent, positional_only: absent, keyword_only: absent, raises: false, error_type: \
         absent, conventions: [absent], ref_params: [absent], ref_return: absent, transfers: [] }}"
    ))
    .replacen("mojito-mir 1.0", &format!("mojito-mir {version}"), 1)
}

fn only_register_type(text: &str) -> Ty {
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    parsed.program.functions[0].1.reg_types[&0].clone()
}

/// A `!lit.ref` or `!lit.ref.pack` older than schema 1.222 spells its
/// origin and mutability as one pointer provenance; it reads as the
/// reference record the provenance's parts give.
#[test]
fn older_lit_ref_records_read_as_reference_records() {
    let (origin, mutability) = (Origin::Untracked { mutable: true }, Mutability::Mutable);
    assert_eq!(
        only_register_type(&artifact_with_register_type(
            "lit_ref { element: simd { dtype: int, width: 1 }, origin: pointer_untracked { mutable: true } }"
        )),
        Ty::lit_ref(RefTy {
            referent: Ty::int(),
            origin: origin.clone(),
            mutability: mutability.clone(),
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        })
    );
    assert_eq!(
        only_register_type(&artifact_with_register_type(
            "lit_ref_pack { elements: [simd { dtype: int, width: 1 }], origin: pointer_untracked { mutable: true } }"
        )),
        Ty::new(TyKind::LitRefPack {
            elements: vec![Ty::int()],
            origin,
            mutability,
        })
    );
}

/// A `pointer` older than schema 1.234 spells its `origin` and `mut`
/// arguments as one `pointer_*` provenance record; it reads as the pointer
/// those parts give.
#[test]
fn older_pointer_records_read_as_their_origin_and_mut_arguments() {
    let element = "simd { dtype: int, width: 1 }";
    let pointer = |origin: Origin, mutability| {
        Ty::pointer(
            Ty::int(),
            origin,
            mutability,
            mojito_types::types::AddressSpaceSlot::GENERIC,
        )
    };
    let place = OriginPlace {
        root: OwnerId(0),
        path: vec![OriginSeg::Subtree],
    };
    for (record, expected) in [
        (
            "pointer_static",
            pointer(Origin::Static, &Mutability::Immutable),
        ),
        (
            "pointer_static { mutable: true }",
            pointer(
                Origin::mut_cast(
                    Origin::Static,
                    mojito_types::types::LitOriginMut::Known(true),
                ),
                &Mutability::Mutable,
            ),
        ),
        (
            "pointer_place { place: origin_place { root: $v0, path: [subtree] }, mutable: false }",
            pointer(Origin::Place(place), &Mutability::Immutable),
        ),
        (
            "pointer_param { id: 2, mutability: mutable, interior: [element], subtree: true }",
            pointer(
                Origin::Projected(
                    Box::new(Origin::Param(OriginParamId(2))),
                    vec![OriginSeg::Interior("element".into()), OriginSeg::Subtree],
                ),
                &Mutability::Mutable,
            ),
        ),
        (
            "pointer_self { mutability: mutable, interior: [], subtree: false }",
            pointer(Origin::SelfParam, &Mutability::Mutable),
        ),
        (
            "pointer_unsafe_any { mutable: true }",
            pointer(Origin::UnsafeAny { mutable: true }, &Mutability::Mutable),
        ),
    ] {
        assert_eq!(
            only_register_type(&artifact_with_register_type(&format!(
                "pointer {{ element: {element}, origin: {record} }}"
            ))),
            expected,
            "{record}"
        );
    }
}

/// An artifact older than schema 1.250 names an origin binder's mutability
/// by the origin binder's number, which no longer loads: the mutability is
/// the `mut=` binder the origin binder declares.
#[test]
fn older_numbered_mutability_params_no_longer_load() {
    for ty in [
        "pointer { element: simd { dtype: int, width: 1 }, origin: pointer_param { id: 2, mutability: mutability_param(3), interior: [], subtree: false } }",
        "ref { referent: simd { dtype: int, width: 1 }, origin: origin_param(2), mutability: mutability_param(2) }",
    ] {
        let messages = diagnostics(&artifact_with_register_type(ty));
        assert!(
            messages
                .iter()
                .any(|message| message.contains("schema 1.250 names its `mut` binder")),
            "{messages:?}"
        );
    }
}

/// A current `pointer` record spells its `origin` and `mut` arguments
/// apart, and one whose origin no pointer holds at its mutability is
/// rejected.
#[test]
fn a_pointer_record_rejects_an_origin_no_pointer_holds() {
    let current = |ty: &str| {
        artifact_with_register_type(ty).replacen(
            "mojito-mir 1.0",
            &format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR),
            1,
        )
    };
    assert_eq!(
        only_register_type(&current(
            "pointer { element: simd { dtype: int, width: 1 }, origin: origin_untracked { mutable: true }, mutability: mutable }"
        )),
        Ty::pointer(
            Ty::int(),
            Origin::Untracked { mutable: true },
            &Mutability::Mutable,
            mojito_types::types::AddressSpaceSlot::GENERIC,
        )
    );
    assert!(
        diagnostics(&current(
            "pointer { element: simd { dtype: int, width: 1 }, origin: origin_static, mutability: mutable }"
        ))
        .iter()
        .any(|message| message.contains("no `Pointer` holds origin")),
    );
}

/// A symbolic SIMD slot spells its parameter expression and reads back to
/// the same slot; a closed one folds back to the canonical concrete type.
#[test]
fn symbolic_simd_slots_round_trip() {
    let context = ParamContext::detached();
    let n = int_parameter("f", 0, "n");
    let width = context
        .infix(InfixOp::Mul, &n, &constant(CtValue::Int(2)))
        .expect("Int * Int builds");
    let dtype = context.decl_ref(ParamId::new("f", 1), "dt", MetaTy::value(Ty::dtype()));
    let symbolic = Ty::simd(
        mojito_types::types::SimdDtype::Expr(dtype),
        width_of(&width),
    );
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![symbolic.clone()], Vec::new()),
    )]);
    let text = write::program(&program);
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert_eq!(parsed.program.functions[0].1.reg_types[&0], symbolic);
    assert_eq!(write::program(&parsed.program), text);
    let folded = only_register_type(&artifact_with_register_type(
        "simd { dtype: ct_expr(param_constant(ct_struct { name: DType, fields: \
         [ct_field { name: _mlir_value, value: ct_dtype(float64) }] })), width: 1 }",
    ));
    assert_eq!(folded, Ty::float64());
}

/// Schema 1.191 keeps the type of a constant its value does not spell: a
/// struct constant bound to a `ParameterList[Int, (1, 2)]` binder, in a
/// type keyed by an unevaluated application over it.
#[test]
fn typed_struct_constant_round_trips() {
    let context = ParamContext::detached();
    let list = Ty::new(TyKind::Struct(
        SymbolRef::new("ParameterList"),
        vec![
            TyArg::Ty(Ty::int()),
            TyArg::value(CtValue::Tuple(vec![CtValue::Int(1), CtValue::Int(2)])),
        ],
    ));
    let constant = context
        .constant_typed(
            CtValue::Struct {
                name: SymbolRef::new("ParameterList"),
                fields: Vec::new(),
            },
            MetaTy::value(list),
        )
        .expect("a closed struct constant");
    let applied = context.apply("len", &[constant], MetaTy::value(Ty::int()));
    let ty = Ty::new(TyKind::Struct(
        SymbolRef::new("Width"),
        vec![TyArg::expr(applied)],
    ));
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![ty.clone()], Vec::new()),
    )]);
    let text = write::program(&program);
    assert!(text.contains("param_constant { value: ct_struct"), "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert_eq!(parsed.program.functions[0].1.reg_types[&0], ty);
    assert_eq!(write::program(&parsed.program), text);
}

#[test]
fn pop_array_size_and_constant_round_trip() {
    let context = ParamContext::detached();
    let n = int_parameter("f", 0, "n");
    let size = context.cast_to_builtin(&n).expect("an Int casts");
    let symbolic = Ty::new(TyKind::PopArray {
        size: mojito_types::types::ArraySize::of(size).expect("an index size"),
        element: Ty::int(),
    });
    let mask = CtValue::PopArray {
        element: Ty::index(),
        elements: vec![CtValue::Index(1), CtValue::Index(0)],
    };
    let mask_ty = mask.pop_array_type().expect("a `#pop.array` is typed");
    let mut function = function_with(vec![symbolic.clone(), mask_ty], Vec::new());
    function.body.instrs.push(
        MirInstr::Const {
            dest: Reg(1),
            k: Const::Value(mask.clone()),
        }
        .into(),
    );
    let program = program_with(vec![("main".into(), function)]);
    let text = write::program(&program);
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let parsed_function = &parsed.program.functions[0].1;
    assert_eq!(parsed_function.reg_types[&0], symbolic);
    assert!(matches!(
        &parsed_function.body.instructions()[..],
        [.., MirInstr::Const { k: Const::Value(value), .. }] if *value == mask
    ));
    assert_eq!(write::program(&parsed.program), text);
}

/// Schema 1.1 round trips every constant form and the symbolic forms, a 1.0
/// artifact translates through its declared binders into the same canonical
/// graph, and a malformed or dangling expression is a diagnostic.
#[test]
fn param_expr_mir_round_trip() {
    let context = ParamContext::detached();
    let n = int_parameter("f", 0, "n");
    let sum = context
        .infix(InfixOp::Add, &n, &constant(CtValue::Int(1)))
        .expect("Int + Int builds");
    // All sixteen constant forms, each as its own closed constant node.
    let constants = vec![
        CtValue::Int(-3),
        CtValue::UInt(u64::MAX),
        CtValue::Index(-5),
        CtValue::Float((-0.0_f64).to_bits()),
        CtValue::IntLiteral(parse_int_literal("-12345678901234567890").unwrap()),
        CtValue::FloatLiteral(FloatLiteral::parse_exact("157/50").unwrap()),
        CtValue::Bool(true),
        CtValue::Str("a \"quoted\" default".into()),
        CtValue::Tuple(vec![CtValue::Int(1), CtValue::Bool(false)]),
        CtValue::List(vec![CtValue::Int(2), CtValue::Int(1)]),
        CtValue::dict(None, vec![(CtValue::Str("k".into()), CtValue::Int(1))]),
        CtValue::set(None, vec![CtValue::Int(9), CtValue::Int(4)]),
        CtValue::Dtype(Dtype::Float16),
        CtValue::Simd {
            dtype: Dtype::UInt8,
            lanes: vec![
                mojito_types::ct::CtLane::Int(255),
                mojito_types::ct::CtLane::Int(0),
            ],
        },
        CtValue::Struct {
            name: SymbolRef::new("Extent"),
            fields: vec![("w".into(), CtValue::Int(2)), ("h".into(), CtValue::Int(3))],
        },
        CtValue::Type(Ty::bool()),
    ];
    assert_eq!(constants.len(), 16);
    let mut register_types: Vec<Ty> = constants
        .into_iter()
        .map(|value| {
            Ty::new(TyKind::Struct(
                SymbolRef::new("Holder"),
                vec![TyArg::value(value)],
            ))
        })
        .collect();
    // Residual value arguments, a nested signature slot, and a finite
    // dependent type over a residual index.
    register_types
        .push(TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::expr(sum.clone())]).into());
    let cast = context
        .cast_to_builtin(&sum)
        .expect("an Int casts to index");
    register_types.push(TyKind::Struct(SymbolRef::new("Idx"), vec![TyArg::expr(cast)]).into());
    register_types.push(
        TyKind::Struct(
            SymbolRef::new("Buf"),
            vec![TyArg::expr(
                context
                    .infix(
                        InfixOp::Mul,
                        &context.index_ref(1, 0, MetaTy::int()),
                        &context.index_ref(0, 2, MetaTy::int()),
                    )
                    .expect("Int * Int builds"),
            )],
        )
        .into(),
    );
    register_types.push(DependentType::resolve(
        context
            .select(vec![Ty::int(), Ty::bool()], &sum)
            .expect("an Int index selects"),
    ));
    let program = program_with(vec![(
        "main".into(),
        function_with(register_types, Vec::new()),
    )]);
    assert_reprints(&program);

    // A parse lands in a fresh context and still equals the source graph,
    // whatever order the text spelled the operands in.
    let reordered = only_register_type(&sized_callable_text(
        "1.1",
        "ct_expr(param_expr { op: add, type: meta_value(Int), operands: [param_constant(ct_int(1)), \
         param_decl_ref { owner: \"f\", slot: 0, name: n, type: meta_value(Int) }] })",
    ));
    let Some(GenericFuncTy {
        func: FuncTy { params, .. },
        ..
    }) = reordered.as_generic_func()
    else {
        panic!("a generic callable")
    };
    assert_eq!(
        params[0],
        TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::expr(sum)])
    );

    // Schema 1.0: the name resolves through the artifact's declared binder,
    // and the old tree becomes the canonical graph (`1 + n` is `n + 1`).
    let legacy = |size: &str| only_register_type(&sized_callable_text("1.0", size));
    let translated = legacy("ct_param(n)");
    let Some(GenericFuncTy {
        func: FuncTy { params, .. },
        ..
    }) = translated.as_generic_func()
    else {
        panic!("a generic callable")
    };
    let TyKind::Struct(_, arguments) = (params[0]).kind() else {
        panic!("a struct parameter")
    };
    let Some(reference) = arguments[0].as_residual() else {
        panic!("a 1.0 reference to a declared Int binder is a typed reference")
    };
    assert_eq!(reference.meta(), &MetaTy::int());
    assert_eq!(reference.to_string(), "n");
    // A 1.0 name no value parameter declares was a deferred callable slot.
    let callback = legacy("ct_param(callback)");
    let Some(GenericFuncTy {
        func: FuncTy { params, .. },
        ..
    }) = callback.as_generic_func()
    else {
        panic!("a generic callable")
    };
    assert_eq!(
        params[0],
        TyKind::Struct(
            SymbolRef::new("Buf"),
            vec![undecided(mojito_types::param_expr::ParamRef::unbound(
                "callback"
            ))]
        )
    );

    // Malformed forms are diagnostics, never guessed.
    let rejects = |version: &str, size: &str, needle: &str| {
        let messages = diagnostics(&sized_callable_text(version, size));
        assert!(
            messages.iter().any(|message| message.contains(needle)),
            "expected `{needle}` in {messages:?}"
        );
    };
    rejects(
        "1.1",
        "ct_expr(param_expr { op: cond, type: meta_value(Int), operands: [param_constant(ct_int(1))] })",
        "does not take 1 operands",
    );
    rejects(
        "1.1",
        "ct_expr(param_expr { op: add, type: meta_value(Bool), operands: [param_constant(ct_int(1)), \
         param_decl_ref { owner: \"f\", slot: 0, name: n, type: meta_value(Int) }] })",
        "not the recorded",
    );
    rejects(
        "1.1",
        "ct_expr(param_expr { op: frobnicate, type: meta_value(Int), operands: [] })",
        "unknown parameter operator",
    );
    rejects("1.1", "ct_param(n)", "schema 1.0 syntax");
    rejects(
        "1.1",
        "ct_expr(param_hole { kind: unknown, token: 0, type: meta_value(Int) })",
        "cannot cross MIR",
    );
    rejects(
        "1.1",
        "ct_expr(param_unsolved { type: meta_value(Bool) })",
        "cannot cross MIR",
    );
}

/// Schemas 1.3 to 1.44 spell the binder a type argument forwards, which a
/// type argument's slot no longer holds: it reads and reprints without it.
#[test]
fn binder_operands_read_from_older_artifacts() {
    let instrs = vec![MirInstr::Call {
        dest: Reg(0),
        func: FuncRef::named("hash"),
        raises: None,
        args: Vec::new(),
        capture_accesses: Vec::new(),
        param_arg_regs: vec![MirParamArg {
            name: None,
            value: None,
            expr: None,
        }],
        receiver: None,
        instantiated_args: Vec::new(),
        spread: None,
        result: None,
    }];
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![Ty::uint()], instrs),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(!text.contains("binder: "));

    let forwarding = legacy_text(&program, 44, &[positional_places(&[])]).replace(
        "param_arg { name: absent, value: absent,",
        "param_arg { name: absent, value: absent, \
             binder: present(binder { owner: \"$test:H\", slot: 0, name: H }),",
    );
    assert!(forwarding.contains("mojito-mir 1.44") && forwarding.contains("binder: present"));
    let parsed = artifact(forwarding.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert_eq!(write::program(&parsed.program), text);
}

/// Schema 1.278 builds a construction through its initializer's witness,
/// a `call.param` with no receiver, which round-trips over a type
/// parameter and a type expression (`types[i]()` over
/// `reflect[T].field_types()`).
#[test]
fn initializer_witness_calls_round_trip() {
    use mojito_types::param_expr::ReflectQuery;
    let context = ParamContext::detached();
    let parameter: Ty = TyKind::Param {
        binder: test_binder("T"),
        bounds: vec!["AnyType".into()],
        callable_bound: None,
        trait_param: None,
    }
    .into();
    let types = context.reflect_query(
        &context.type_shape(parameter.clone()),
        ReflectQuery::FieldTypes,
    );
    let i = int_parameter("f", 1, "i");
    let element = context.list_get(&types, &i).expect("element builds");
    let ty = Ty::new(TyKind::Dependent(DependentType::Parameter(element)));
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![parameter.clone(), ty.clone()],
            vec![
                construct_type(Reg(0), parameter.clone()),
                construct_type(Reg(1), ty.clone()),
            ],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("call.param { dest: %r1, callee: get_witness { type: "));
    assert!(text.contains("recv: absent"));
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert_eq!(
        format!("{:?}", parsed.program.functions[0].1.body.instrs),
        format!("{:?}", program.functions[0].1.body.instrs)
    );
}

/// MIR text older than 1.278 spells a construction `type.construct` (a
/// type parameter's, a pack element's, a `copy=` one) or
/// `type.construct_expr`, naming the type alone; each reads as its
/// initializer's witness call, at its destination's type, through the
/// trait declaring the requirement or `Defaultable`, and the current
/// schema refuses the spelling.
#[test]
fn older_type_constructions_read_as_initializer_witness_calls() {
    let parameter: Ty = TyKind::Param {
        binder: test_binder("H"),
        bounds: vec!["Hasher".into()],
        callable_bound: None,
        trait_param: None,
    }
    .into();
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![parameter.clone(), Ty::int(), parameter.clone()],
            vec![MirInstr::Const {
                dest: Reg(1),
                k: Const::Int(0),
            }],
        ),
    )]);
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let older = |minor: u16, construct: &str| {
        write::program(&program)
            .replacen(&current, &format!("mojito-mir 1.{minor}"), 1)
            .replacen("const { dest: %r1, value: int(0) }", construct, 1)
    };
    let read = |text: String| {
        let instruction = artifact(text.as_bytes(), "unit.mir".to_string())
            .expect("parse artifact")
            .program
            .functions[0]
            .1
            .body
            .instrs[0]
            .clone();
        format!("{instruction:?}")
    };
    let defaultable = mojito_ast::lang_items::LangItem::Defaultable.linked();
    let nullary = |dest: Reg, ty: &Ty| {
        let instruction = crate::mir::initializer_witness_call(
            dest,
            MirWitness {
                ty: ty.clone(),
                trait_name: defaultable.to_string(),
                requirement: SymbolRef::new("__trait_dispatch.__init__$ov$"),
            },
            Vec::new(),
        );
        format!("{instruction:?}")
    };
    assert_eq!(
        read(older(2, "type.construct { dest: %r0, param: H }")),
        nullary(Reg(0), &parameter)
    );
    assert_eq!(
        read(older(
            21,
            "type.construct { dest: %r1, owner: \"$test:Ts\", slot: 0, param: Ts, kwargs: [], \
             element: present(param_arg { name: absent, value: absent, expr: absent }) }"
        )),
        nullary(Reg(1), &Ty::int())
    );
    assert_eq!(
        read(older(
            277,
            "type.construct { dest: %r2, owner: \"$test:H\", slot: 0, param: H, \
             kwargs: [keyword { name: copy, value: %r0 }], element: absent }"
        )),
        format!(
            "{:?}",
            crate::mir::initializer_witness_call(
                Reg(2),
                MirWitness {
                    ty: parameter.clone(),
                    trait_name: "Copyable".to_string(),
                    requirement: SymbolRef::new(
                        crate::mir::TraitDeclaration::copy_initializer()
                            .dispatch
                            .as_str()
                    ),
                },
                vec![Reg(0)],
            )
        )
    );
    assert_eq!(
        read(older(277, "type.construct_expr { dest: %r1, type: Int }")),
        nullary(Reg(1), &Ty::int())
    );
    let refused = older(277, "type.construct_expr { dest: %r1, type: Int }").replacen(
        "mojito-mir 1.277",
        &current,
        1,
    );
    assert!(artifact(refused.as_bytes(), "unit.mir".to_string()).is_err());
}

/// Schema 1.280 gives an op that yields nothing no destination, written
/// `dest: absent`; in older text it names a `NoneType` register, which
/// reads as a `const none` right after the op.
#[test]
fn ops_yielding_nothing_round_trip_and_older_none_registers_read_as_constants() {
    let fence = |dest: Option<Reg>| MirInstr::Atomic {
        dest,
        op: mojito_types::mlir::AtomicOp::Fence,
        reference: None,
        operands: Vec::new(),
        ordering: Const::Value(mojito_types::ct::CtValue::MlirAttr(
            "#pop.atomic_ordering<seq_cst>".into(),
        )),
        failure_ordering: None,
        syncscope: None,
    };
    let free = |dest: Option<Reg>| MirInstr::ExternalCall {
        dest,
        symbol: "mjrt_free".into(),
        args: vec![Reg(2)],
    };
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::none_type(), Ty::none_type(), Ty::int()],
            vec![fence(None), free(None)],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("atomic { dest: absent"));
    assert!(text.contains("external_call { dest: absent"));
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let older = text
        .replacen(&current, "mojito-mir 1.279", 1)
        .replacen("atomic { dest: absent", "atomic { dest: %r0", 1)
        .replacen(
            "external_call { dest: absent",
            "external_call { dest: %r1",
            1,
        );
    let parsed = artifact(older.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let none = |dest: u32| MirInstr::Const {
        dest: Reg(dest),
        k: Const::None,
    };
    assert_eq!(
        format!("{:?}", parsed.program.functions[0].1.body.instrs),
        format!("{:?}", [fence(None), none(0), free(None), none(1)])
    );
}

/// Schema 1.75 spells upstream's raw parameter list type `param_list(type)`.
#[test]
fn raw_param_list_types_round_trip() {
    let ty = Ty::new(TyKind::ParamList(Ty::int()));
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![ty.clone()], vec![construct_type(Reg(0), ty)]),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("param_list(Int)"), "{text}");
}

/// Schema 1.76 spells the trait metatype `any_trait([...])` and a trait value
/// `ct_trait([...])`.
#[test]
fn trait_metatypes_and_values_round_trip() {
    let traits = vec!["Hashable".to_string(), "Copyable".to_string()];
    let ty = Ty::new(TyKind::AnyTrait(traits.clone()));
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![ty.clone(), Ty::none()],
            vec![
                construct_type(Reg(0), ty),
                MirInstr::Const {
                    dest: Reg(1),
                    k: Const::Value(mojito_types::ct::CtValue::Trait(traits)),
                },
            ],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("any_trait([Hashable, Copyable])"), "{text}");
    assert!(text.contains("ct_trait([Hashable, Copyable])"), "{text}");
}

/// Schema 1.190 spells the struct metatype `any_struct(type)`.
#[test]
fn struct_metatype_round_trips() {
    let ty = Ty::new(TyKind::AnyStruct(Ty::int()));
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![ty.clone(), Ty::none()],
            vec![construct_type(Reg(0), ty)],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("any_struct(Int)"), "{text}");
}

/// Schema 1.77 spells upstream's `!kgen.type` metatype `TypeType`, and a
/// type value of it `ct_type(TypeType)`.
#[test]
fn kgen_type_metatype_round_trips() {
    let ty = Ty::new(TyKind::TypeType);
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![ty.clone(), Ty::none()],
            vec![
                construct_type(Reg(0), ty.clone()),
                MirInstr::Const {
                    dest: Reg(1),
                    k: Const::Value(mojito_types::ct::CtValue::Type(ty)),
                },
            ],
        ),
    )]);
    assert_reprints(&program);
    assert!(write::program(&program).contains("TypeType"));
}

/// Schema 1.79 spells upstream's `!kgen.string` type `KgenString`, and a
/// literal's KGEN string `ct_kgen_string("...")`.
#[test]
fn kgen_string_metatype_round_trips() {
    let ty = Ty::new(TyKind::KgenString);
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![ty.clone(), Ty::none()],
            vec![
                construct_type(Reg(0), ty),
                MirInstr::Const {
                    dest: Reg(1),
                    k: Const::Value(mojito_types::ct::CtValue::KgenString("None".into())),
                },
            ],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("KgenString") && text.contains("ct_kgen_string(\"None\")"));
}

/// Schema 1.132 spells upstream's `!kgen.deferred` type `KgenDeferred`,
/// and an untyped attribute `ct_mlir_attr("...")`.
#[test]
fn kgen_deferred_attribute_round_trips() {
    let ty = Ty::new(TyKind::KgenDeferred);
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![ty.clone(), Ty::none()],
            vec![
                construct_type(Reg(0), ty),
                MirInstr::Const {
                    dest: Reg(1),
                    k: Const::Value(mojito_types::ct::CtValue::MlirAttr("#pop.fmf<fast>".into())),
                },
            ],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("KgenDeferred") && text.contains("ct_mlir_attr(\"#pop.fmf<fast>\")"));
}

/// Schema 1.210 spells upstream's `!lit.origin.set` type, `std.origin`'s
/// `OriginSet`, `lit_origin_set`.
#[test]
fn lit_origin_set_round_trips() {
    let ty = Ty::new(TyKind::LitOriginSet);
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![ty.clone()], vec![construct_type(Reg(0), ty)]),
    )]);
    assert_reprints(&program);
    assert!(write::program(&program).contains("lit_origin_set"));
}

/// Schema 1.258 spells an `OriginSet` parameter's argument
/// `origin_set_arg`, which reads back as a set, apart from an origin.
#[test]
fn origin_set_argument_round_trips() {
    let ty = Ty::new(TyKind::Struct(
        mojito_types::symbol_ref::SymbolRef::new("C"),
        vec![TyArg::origin_set(Origin::Static)],
    ));
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![ty.clone()], vec![construct_type(Reg(0), ty)]),
    )]);
    assert_reprints(&program);
    assert!(write::program(&program).contains("origin_set_arg(origin_static)"));
}

/// Schema 1.259 spells upstream's `origin_of(o)` of a binder
/// `origin_of_param`, which reads back apart from the binder itself.
#[test]
fn origin_of_binder_round_trips() {
    let ty = Ty::new(TyKind::Struct(
        mojito_types::symbol_ref::SymbolRef::new("C"),
        vec![
            TyArg::origin(Origin::Of(mojito_types::origin::OriginParamId(2))),
            TyArg::origin(Origin::Param(mojito_types::origin::OriginParamId(2))),
        ],
    ));
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![ty.clone()], vec![construct_type(Reg(0), ty)]),
    )]);
    assert_reprints(&program);
    assert!(write::program(&program).contains("origin_of_param(2)"));
}

/// Schema 1.151 spells upstream's `!pop.int_literal` and
/// `!pop.float_literal` types `PopIntLiteral` and `PopFloatLiteral`, and
/// their attributes `ct_pop_int_literal(…)` and `ct_pop_float_literal(…)`.
#[test]
fn pop_literal_attributes_round_trip() {
    use mojito_common::literal::{FloatLiteral, IntLiteral};
    let int = Ty::new(TyKind::PopIntLiteral);
    let float = Ty::new(TyKind::PopFloatLiteral);
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![int.clone(), float.clone(), int.clone(), float.clone()],
            vec![
                construct_type(Reg(0), int),
                construct_type(Reg(1), float),
                MirInstr::Const {
                    dest: Reg(2),
                    k: Const::Value(mojito_types::ct::CtValue::PopIntLiteral(
                        IntLiteral::parse_radix("100000000000000000000", 10).unwrap(),
                    )),
                },
                MirInstr::Const {
                    dest: Reg(3),
                    k: Const::Value(mojito_types::ct::CtValue::PopFloatLiteral(
                        FloatLiteral::parse_decimal("2.5").unwrap(),
                    )),
                },
            ],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("PopIntLiteral") && text.contains("ct_pop_float_literal("));
}

/// Schema 1.136 spells upstream's `!kgen.target` type `KgenTarget`, and a
/// target attribute `ct_kgen_target("#kgen.target<...>")`.
#[test]
fn kgen_target_attribute_round_trips() {
    let ty = Ty::new(TyKind::KgenTarget);
    let target = mojito_types::ct::KgenTarget {
        triple: "x86_64-unknown-linux-gnu".into(),
        stdlib_plugin: "default".into(),
        arch: "x86-64".into(),
        features: "+sse,+sse2".into(),
        data_layout: "e-m:e".into(),
        index_bit_width: 64,
        simd_bit_width: 128,
    };
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![ty.clone(), ty.clone()],
            vec![
                construct_type(Reg(0), ty),
                MirInstr::Const {
                    dest: Reg(1),
                    k: Const::Value(mojito_types::ct::CtValue::KgenTarget(Box::new(target))),
                },
            ],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("KgenTarget") && text.contains("ct_kgen_target("));
}

/// Schema 1.144 spells the compile-time `NoneType` value `ct_none`.
#[test]
fn ct_none_round_trips() {
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::none()],
            vec![MirInstr::Const {
                dest: Reg(0),
                k: Const::Value(mojito_types::ct::CtValue::None),
            }],
        ),
    )]);
    assert_reprints(&program);
    assert!(write::program(&program).contains("ct_none"));
}

/// Schema 1.133 spells upstream's MLIR builtin `i1` type `i1`, and a
/// `builtin.cast` between it and a `Bool`'s storage.
#[test]
fn mlir_i1_round_trips() {
    let storage = mojito_types::types::kgen_simd_ty(mojito_ast::ast::Dtype::Bool, 1);
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::i1(), storage],
            vec![
                MirInstr::Const {
                    dest: Reg(0),
                    k: Const::Bool(true),
                },
                MirInstr::BuiltinCast {
                    dest: Reg(1),
                    value: Reg(0),
                },
            ],
        ),
    )]);
    assert_reprints(&program);
    assert!(write::program(&program).contains("i1"));
}

/// Schema 1.129 spells upstream's `!kgen.simd` vector storage
/// `kgen_simd { dtype, width }`, a type apart from the `simd` it stores.
#[test]
fn kgen_simd_storage_round_trips() {
    let storage = mojito_types::types::kgen_simd_ty(mojito_ast::ast::Dtype::Int32, 4);
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![storage.clone()], vec![construct_type(Reg(0), storage)]),
    )]);
    assert_reprints(&program);
    assert!(write::program(&program).contains("kgen_simd { dtype: int32, width: 4 }"));
}

/// Schema 1.180 spells upstream's vector of addresses `!kgen.simd<n,
/// address>` `kgen_address_simd { width }`.
#[test]
fn kgen_address_simd_round_trips() {
    let addresses: Ty = mojito_types::types::TyKind::KgenAddressSimd {
        width: mojito_types::types::SimdWidth::Known(4),
    }
    .into();
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![addresses.clone()],
            vec![construct_type(Reg(0), addresses)],
        ),
    )]);
    assert_reprints(&program);
    assert!(write::program(&program).contains("kgen_address_simd { width: 4 }"));
}

/// Schema 1.78 spells a trait used as a type `trait_type([...])` and a type
/// binder's trait-parameter bound `trait_param: present(binder {...})`.
#[test]
fn trait_types_and_trait_parameter_bounds_round_trip() {
    let decls = vec![
        ParamDecl::Value {
            id: test_id("Tr"),
            name: "Tr".into(),
            ty: TyKind::AnyTrait(vec!["Copyable".into()]).into(),
            default: None,
            callable_default: None,
            infer_only: true,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        },
        ParamDecl::Type {
            id: test_id("Ts"),
            name: "*Ts".into(),
            bounds: vec!["Copyable".into()],
            trait_param: Some(test_binder("Tr")),
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: true,
            constraints: Vec::new(),
        },
    ];
    let generic = TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls: decls.clone(),
        func: FuncTy {
            environment: CallableEnvironment::Thin,
            params: Vec::new(),
            names: Vec::new(),
            ret: Ty::none(),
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
            transfers: TransferSet(Vec::new()),
            defaults: None,
        },
    }));
    let list = Ty::new(TyKind::ParamList(
        TyKind::Trait(vec!["AnyType".into()]).into(),
    ));
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![generic.into(), list], Vec::new()),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("param_list(trait_type([AnyType]))"), "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    match (parsed.program.functions[0].1.reg_types[&0]).kind() {
        TyKind::GenericFunc(generic) => assert_eq!(generic.decls, decls),
        other => panic!("expected a generic function type, read {other}"),
    }
}

/// Schema 1.231 gives an existential `Some[Tr]` binder's type its
/// trait-valued bound `trait_param: binder {...}`, written only when present.
#[test]
fn existential_trait_parameter_bound_round_trips() {
    let existential: Ty = TyKind::Param {
        binder: test_binder("Some[Tr]"),
        bounds: vec!["Writable".into()],
        callable_bound: None,
        trait_param: Some(Box::new(test_binder("Tr"))),
    }
    .into();
    let closed: Ty = TyKind::Param {
        binder: test_binder("T"),
        bounds: vec!["Writable".into()],
        callable_bound: None,
        trait_param: None,
    }
    .into();
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![existential.clone(), closed], Vec::new()),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert_eq!(text.matches("trait_param: binder").count(), 1, "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert_eq!(parsed.program.functions[0].1.reg_types[&0], existential);
}

/// Schema 1.209 gives a struct instance an argument for each origin's
/// `mut=` binder; a 1.208 artifact's instance gains it on read, its
/// origin's static mutability or else deferred.
#[test]
fn older_struct_instances_gain_their_mutability_arguments() {
    let owner = "V";
    let mutability = ParamDecl::Value {
        id: ParamId::new(owner, 0),
        name: "mut".into(),
        ty: Ty::bool(),
        default: None,
        callable_default: None,
        infer_only: true,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    };
    let origin = ParamDecl::Origin {
        id: ParamId::new(owner, 1),
        name: "o".into(),
        origin: OriginParamId(1),
        mutability: mojito_types::types::OriginMutability::Binder(mutability.binder()),
        infer_only: false,
        keyword_only: false,
        lit: false,
        mlir_origin: None,
    };
    let structure = MirStructDeclaration {
        name: owner.into(),
        module: String::new(),
        fields: Vec::new(),
        param_decls: vec![mutability.clone(), origin],
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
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
    };
    let instance =
        |arguments: Vec<TyArg>| -> Ty { TyKind::Struct(SymbolRef::new(owner), arguments).into() };
    let mut program = program_with(vec![(
        "f".into(),
        function_with(
            vec![
                instance(vec![TyArg::origin(Origin::Static)]),
                instance(vec![TyArg::origin(Origin::Unbound)]),
            ],
            Vec::new(),
        ),
    )]);
    program.declarations.structs.push(structure);
    let older = legacy_text(&program, 208, &[]);
    let parsed = artifact(older.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let reg_types = &parsed.program.functions[0].1.reg_types;
    assert_eq!(
        reg_types.get(&0),
        Some(&instance(vec![
            TyArg::value(CtValue::Bool(false)),
            TyArg::origin(Origin::Static),
        ]))
    );
    assert_eq!(
        reg_types.get(&1),
        Some(&instance(vec![
            TyArg::deferred(&mutability),
            TyArg::origin(Origin::Unbound),
        ]))
    );
}

/// Schema 1.186 declares an origin binder in place, with the mutability
/// its `mut=` names: a sibling `Bool` binder, a fixed value, or an
/// `OriginSet`; a binder holding the raw `!lit.origin` records `lit`, and
/// schema 1.239's binder whose `_mlir_origin=` names it records
/// `mlir_origin`.
#[test]
fn origin_binders_round_trip() {
    let owner = "$test:f";
    let decls = vec![
        int_binder(owner, 0, "mut", true),
        ParamDecl::Origin {
            id: ParamId::new(owner, 1),
            name: "o".into(),
            origin: OriginParamId(1),
            mutability: mojito_types::types::OriginMutability::Binder(
                mojito_types::param_expr::ParamRef {
                    id: ParamId::new(owner, 0),
                    name: "mut".into(),
                },
            ),
            infer_only: false,
            keyword_only: false,
            lit: false,
            mlir_origin: None,
        },
        ParamDecl::Origin {
            id: ParamId::new(owner, 2),
            name: "fixed".into(),
            origin: OriginParamId(2),
            mutability: mojito_types::types::OriginMutability::Fixed(true),
            infer_only: false,
            keyword_only: false,
            lit: false,
            mlir_origin: None,
        },
        ParamDecl::Origin {
            id: ParamId::new(owner, 3),
            name: "env".into(),
            origin: OriginParamId(3),
            mutability: mojito_types::types::OriginMutability::Set,
            infer_only: false,
            keyword_only: false,
            lit: false,
            mlir_origin: None,
        },
        ParamDecl::Origin {
            id: ParamId::new(owner, 4),
            name: "_mlir_origin".into(),
            origin: OriginParamId(4),
            mutability: mojito_types::types::OriginMutability::Binder(
                mojito_types::param_expr::ParamRef {
                    id: ParamId::new(owner, 0),
                    name: "mut".into(),
                },
            ),
            infer_only: true,
            keyword_only: false,
            lit: true,
            mlir_origin: None,
        },
        ParamDecl::Origin {
            id: ParamId::new(owner, 5),
            name: "linked".into(),
            origin: OriginParamId(5),
            mutability: mojito_types::types::OriginMutability::Binder(
                mojito_types::param_expr::ParamRef {
                    id: ParamId::new(owner, 0),
                    name: "mut".into(),
                },
            ),
            infer_only: false,
            keyword_only: false,
            lit: false,
            mlir_origin: Some(OriginParamId(4)),
        },
    ];
    let generic = TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls: decls.clone(),
        func: FuncTy {
            environment: CallableEnvironment::Thin,
            params: Vec::new(),
            names: Vec::new(),
            ret: Ty::none(),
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
            transfers: TransferSet(Vec::new()),
            defaults: None,
        },
    }));
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![generic.into()], Vec::new()),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("origin_binder {"), "{text}");
    assert!(text.contains("mlir_origin: 4"), "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    match (parsed.program.functions[0].1.reg_types[&0]).kind() {
        TyKind::GenericFunc(generic) => assert_eq!(generic.decls, decls),
        other => panic!("expected a generic function type, read {other}"),
    }
}

/// Schema 1.260 writes `keyword_only: true` on a binder declared after a
/// bare `*` or a pack, of each binder kind, and a binder without it reads
/// as not keyword-only.
#[test]
fn keyword_only_binders_round_trip() {
    let owner = "$test:f";
    let decls = vec![
        int_binder(owner, 0, "n", false),
        ParamDecl::Value {
            id: ParamId::new(owner, 1),
            name: "space".into(),
            ty: Ty::int(),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: true,
            variadic: false,
            constraints: Vec::new(),
        },
        ParamDecl::Type {
            id: ParamId::new(owner, 2),
            name: "T".into(),
            bounds: vec!["AnyType".into()],
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: true,
            variadic: false,
            constraints: Vec::new(),
        },
        ParamDecl::Origin {
            id: ParamId::new(owner, 3),
            name: "o".into(),
            origin: OriginParamId(3),
            mutability: mojito_types::types::OriginMutability::Fixed(false),
            infer_only: false,
            keyword_only: true,
            lit: false,
            mlir_origin: None,
        },
    ];
    let generic = TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls: decls.clone(),
        func: FuncTy {
            environment: CallableEnvironment::Thin,
            params: Vec::new(),
            names: Vec::new(),
            ret: Ty::none(),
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
            transfers: TransferSet(Vec::new()),
            defaults: None,
        },
    }));
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![generic.into()], Vec::new()),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert_eq!(text.matches("keyword_only: true").count(), 3, "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    match (parsed.program.functions[0].1.reg_types[&0]).kind() {
        TyKind::GenericFunc(generic) => assert_eq!(generic.decls, decls),
        other => panic!("expected a generic function type, read {other}"),
    }
}

/// Schema 1.261 writes an `index.multi_set`'s `value_slot` when an index
/// follows its value, and a store without it reads as passing its value
/// last.
#[test]
fn store_value_slot_round_trips() {
    let store = |value_slot| MirInstr::MultiSet {
        receiver: Reg(0),
        args: vec![
            MirSubscriptArg::Index(Reg(1)),
            MirSubscriptArg::Index(Reg(2)),
        ],
        value: Reg(3),
        call: Box::new(sample_subscript_call()),
        value_slot,
    };
    for value_slot in [Some(1), None] {
        let program = program_with(vec![(
            "main".into(),
            function_with(vec![Ty::int(); 4], vec![store(value_slot)]),
        )]);
        assert_reprints(&program);
        let text = write::program(&program);
        assert_eq!(
            text.contains("value_slot: 1"),
            value_slot.is_some(),
            "{text}"
        );
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
        assert!(
            matches!(
                parsed.program.functions[0].1.body.instrs[0].instr,
                MirInstr::MultiSet { value_slot: read, .. } if read == value_slot
            ),
            "{text}"
        );
    }
}

/// A template's `pop.global_constant` holds its value as the parameter
/// expression an instance closes (`ParameterList.get_span`'s
/// `#pop.variadic_to_array` of a pack's list), and round-trips as one.
#[test]
fn global_constant_of_a_parameter_round_trips() {
    let context = ParamContext::detached();
    let list = context.decl_ref(
        ParamId::new("f", 0),
        "values",
        MetaTy::ParamList(Box::new(MetaTy::int())),
    );
    let array = context
        .variadic_to_array(&Ty::int(), &list)
        .expect("a list of values makes an array");
    let pointer = Ty::kgen_pointer(
        array.meta().as_value().cloned().expect("an array value"),
        mojito_types::types::AddressSpaceSlot::GENERIC,
    );
    let value = Const::Param(array);
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![pointer],
            vec![MirInstr::GlobalConstant {
                dest: Reg(0),
                value: value.clone(),
            }],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("variadic_to_array"), "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert!(matches!(
        &*parsed.program.functions[0].1.body.instrs[0],
        MirInstr::GlobalConstant { dest: Reg(0), value: read }
            if format!("{read:?}") == format!("{value:?}")
    ));
}

/// Schema 1.56 carries upstream's `store_to_mem`, and a frozen reference
/// into compile-time memory as the value it reads.
#[test]
fn compile_time_memory_round_trips() {
    let reference = Ty::new(TyKind::Ref(mojito_types::origin::RefTy {
        referent: Ty::int(),
        origin: mojito_types::origin::Origin::Static,
        mutability: mojito_types::origin::Mutability::Immutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    }));
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::int(), reference.clone(), reference],
            vec![
                MirInstr::Const {
                    dest: Reg(0),
                    k: Const::Value(mojito_types::ct::CtValue::Int(3)),
                },
                MirInstr::StoreToMem {
                    dest: Reg(1),
                    src: Reg(0),
                },
                MirInstr::Const {
                    dest: Reg(2),
                    k: Const::Value(mojito_types::ct::CtValue::StoreToMem(Box::new(
                        mojito_types::ct::CtValue::Int(3),
                    ))),
                },
            ],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(
        text.contains("store_to_mem { dest: %r1, src: %r0 }"),
        "{text}"
    );
    assert!(text.contains("ct_store_to_mem(ct_int(3))"), "{text}");
}

/// Schema 1.240 names a parameterized associated type's value parameter
/// by its binder; an older row names it by spelling, which no lookup
/// binds, and reads as absent.
#[test]
fn associated_value_parameters_round_trip_and_older_rows_read_as_absent() {
    use mojito_checked::declaration::{AssociatedParameter, ParameterizedAssociatedType};
    let mut program = program_with(vec![("main".into(), function_with(Vec::new(), Vec::new()))]);
    program.declarations.structs = vec![MirStructDeclaration {
        name: "Box".into(),
        module: String::new(),
        fields: Vec::new(),
        param_decls: Vec::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        conformances: Vec::new(),
        declared: Vec::new(),
        register_passable: false,
        transparent_wrapper: false,
        associated_types: Vec::new(),
        parameterized_associated_types: vec![ParameterizedAssociatedType {
            name: "Wrap".into(),
            params: vec![AssociatedParameter::Value(test_binder("n"))],
            template: Ty::int(),
        }],
        associated_values: Vec::new(),
        parameterized_associated_values: Vec::new(),
        witness_tables: Vec::new(),
        members: Vec::new(),
    }];
    assert_reprints(&program);
    let written = write::program(&program);
    let members = |text: &str| {
        artifact(text.as_bytes(), "unit.mir".to_string())
            .expect("parse artifact")
            .program
            .declarations
            .structs[0]
            .parameterized_associated_types
            .clone()
    };
    assert_eq!(members(&written).len(), 1);
    let start = written
        .find("value_param(")
        .expect("the parameter is written")
        + "value_param(".len();
    let end = start + written[start..].find("})").expect("the binder closes") + 1;
    let older = format!("{}n{}", &written[..start], &written[end..]).replacen(
        &format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR),
        "mojito-mir 1.239",
        1,
    );
    assert!(older.contains("value_param(n)"), "{older}");
    assert!(members(&older).is_empty());
}

/// Schema 1.237 carries a subscript call's application, written only when
/// it is non-empty; an older artifact carries none.
#[test]
fn subscript_instantiated_arguments_round_trip_and_read_from_older_artifacts() {
    let program_of = |call: MirSubscriptCall| {
        program_with(vec![(
            "main".into(),
            function_with(
                vec![Ty::int(), Ty::int()],
                vec![MirInstr::Index {
                    dest: Reg(1),
                    base: Reg(0),
                    index: Reg(0),
                    call: Some(Box::new(call)),
                    intrinsic: None,
                }],
            ),
        )])
    };
    let recorded = |text: &str| {
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
        match &*parsed.program.functions[0].1.body.instrs[0] {
            MirInstr::Index {
                call: Some(call), ..
            } => call.instantiated_args.clone(),
            other => panic!("expected a subscript read, read {other:?}"),
        }
    };
    let program = program_of(sample_subscript_call());
    assert_reprints(&program);
    let written = write::program(&program);
    assert_eq!(recorded(&written), vec![TyArg::Ty(Ty::int())]);

    let start = written
        .find(", instantiated_args: [")
        .expect("the application is written");
    let end = start + written[start..].find(']').expect("the list closes") + 1;
    let older = format!("{}{}", &written[..start], &written[end..]);
    assert!(!older.contains("instantiated_args"), "{written}");
    assert!(recorded(&older).is_empty());

    let mut empty = sample_subscript_call();
    empty.instantiated_args.clear();
    let empty = program_of(empty);
    assert_reprints(&empty);
    assert!(!write::program(&empty).contains("instantiated_args"));
}

/// Schema 1.238 carries a converted default's compile-time application,
/// written only when it is non-empty; an older artifact's default carries
/// none.
#[test]
fn converted_default_application_round_trips_and_reads_from_older_artifacts() {
    let program_of = |instantiated_args: Vec<TyArg>| {
        let mut program = program_with(Vec::new());
        let mut declaration = inc_declaration();
        declaration.param_conventions = vec![None];
        declaration.ref_params = vec![false];
        declaration.defaults = vec![Some(CheckedConst::Construct {
            target: SymbolRef::new("StringSpan.__init__"),
            arg: Box::new(CheckedConst::String("x".into())),
            parameter: None,
            instantiated_args,
        })];
        program.declarations.functions.push(declaration);
        program
    };
    let recorded = |text: &str| {
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
        match &parsed.program.declarations.functions[0].defaults[0] {
            Some(CheckedConst::Construct {
                instantiated_args, ..
            }) => instantiated_args.clone(),
            other => panic!("expected a converted default, read {other:?}"),
        }
    };
    let application = vec![
        TyArg::value(CtValue::Bool(false)),
        TyArg::origin(mojito_types::origin::Origin::Static),
    ];
    let program = program_of(application.clone());
    assert_reprints(&program);
    let written = write::program(&program);
    assert_eq!(recorded(&written), application);

    let start = written
        .find(", arguments: [")
        .expect("the application is written");
    let end = start + written[start..].find(']').expect("the list closes") + 1;
    let older = format!("{}{}", &written[..start], &written[end..]);
    assert!(!older.contains("arguments"), "{written}");
    assert!(recorded(&older).is_empty());

    let empty = program_of(Vec::new());
    assert_reprints(&empty);
    assert!(!write::program(&empty).contains("arguments"));
}

/// Schema 1.22 carries a method call's own solved compile-time arguments;
/// an older artifact carries none.
#[test]
fn method_instantiated_arguments_round_trip_and_read_from_older_artifacts() {
    let call = |instantiated_args: Vec<TyArg>| {
        program_with(vec![(
            "main".into(),
            function_with(
                vec![Ty::int(), Ty::int()],
                vec![MirInstr::MethodCall {
                    dest: Reg(1),
                    recv: Reg(0),
                    method: "name".into(),
                    resolved: Some(SymbolRef::new("S.name")),
                    raises: None,
                    reference_result: None,
                    result_adapter: None,
                    args: Vec::new(),
                    recv_writes: false,
                    receiver_convention: None,
                    capture_accesses: Vec::new(),
                    param_arg_regs: Vec::new(),
                    param_decls: Vec::new(),
                    instantiated_args,
                    spread: None,
                    refined_bound: None,
                }],
            ),
        )])
    };
    let recorded = |text: &str| {
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
        match &*parsed.program.functions[0].1.body.instrs[0] {
            MirInstr::MethodCall {
                instantiated_args, ..
            } => instantiated_args.clone(),
            other => panic!("expected a method call, read {other:?}"),
        }
    };
    let program = call(vec![TyArg::Ty(Ty::int())]);
    assert_reprints(&program);
    assert_eq!(
        recorded(&write::program(&program)),
        vec![TyArg::Ty(Ty::int())]
    );

    let older = write::program(&call(Vec::new()))
        .replacen("mojito-mir 1.22", "mojito-mir 1.21", 1)
        .replace(", instantiated_args: []", "");
    assert!(!older.contains("instantiated_args"));
    assert!(recorded(&older).is_empty());

    // Schema 1.24 records a method call's spread; an older artifact none.
    let before_spread = write::program(&program)
        .replacen("mojito-mir 1.24", "mojito-mir 1.23", 1)
        .replace(", spread: absent", "");
    assert!(!before_spread.contains("spread"));
    let parsed = artifact(before_spread.as_bytes(), "unit.mir".to_string()).expect("parse 1.23");
    assert!(matches!(
        &*parsed.program.functions[0].1.body.instrs[0],
        MirInstr::MethodCall { spread: None, .. }
    ));

    // Schema 1.100 records the callee's receiver convention; 1.98 and 1.99
    // record only whether it is `deinit`, and an older artifact neither.
    let convention = |text: &str| {
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
        match &*parsed.program.functions[0].1.body.instrs[0] {
            MirInstr::MethodCall {
                receiver_convention,
                ..
            } => *receiver_convention,
            other => panic!("expected a method call, read {other:?}"),
        }
    };
    let written = write::program(&program);
    assert!(written.contains(", receiver_convention: absent"));
    let deinit_flag = written.replace(", receiver_convention: absent", ", deinit_receiver: true");
    assert_eq!(convention(&deinit_flag), Some(ArgConvention::Deinit));
    let before_deinit_receiver = written.replace(", receiver_convention: absent", "");
    assert!(!before_deinit_receiver.contains("receiver_convention"));
    assert_eq!(convention(&before_deinit_receiver), None);
}

/// Schema 1.7 carries the expression a value argument built from the
/// caller's value binders denotes; an older artifact, which spells only the
/// runtime register, records none.
#[test]
fn value_argument_expressions_round_trip_and_read_from_older_artifacts() {
    let context = ParamContext::detached();
    let binder = test_binder("n");
    let reference = context.decl_ref(binder.id, "n", MetaTy::int());
    let one = context.constant(CtValue::Int(1)).expect("constant");
    let expr = context.infix(InfixOp::Add, &one, &reference).expect("sum");
    let call = |expr: Option<ParamExpr>| {
        program_with(vec![(
            "main".into(),
            function_with(
                vec![Ty::int(), Ty::int()],
                vec![MirInstr::Call {
                    dest: Reg(1),
                    func: FuncRef::named("successor"),
                    raises: None,
                    args: Vec::new(),
                    capture_accesses: Vec::new(),
                    param_arg_regs: vec![MirParamArg {
                        name: None,
                        value: Some(Reg(0)),
                        expr,
                    }],
                    receiver: None,
                    instantiated_args: Vec::new(),
                    spread: None,
                    result: None,
                }],
            ),
        )])
    };
    let recorded = |text: &str| {
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
        match &*parsed.program.functions[0].1.body.instrs[0] {
            MirInstr::Call { param_arg_regs, .. } => param_arg_regs[0].expr.clone(),
            other => panic!("expected a call, read {other:?}"),
        }
    };
    let program = call(Some(expr.clone()));
    assert_reprints(&program);
    assert_eq!(recorded(&write::program(&program)), Some(expr));

    let older = write::program(&call(None))
        .replacen("mojito-mir 1.10", "mojito-mir 1.6", 1)
        .replace(", expr: absent", "");
    assert!(!older.contains("expr:"));
    assert_eq!(recorded(&older), None);
}

/// Schema 1.8 carries the spelled receiver of a static call on a generic
/// struct; an older artifact, which has no such field, records none.
#[test]
fn static_call_receivers_round_trip_and_read_from_older_artifacts() {
    let receiver = Ty::new(TyKind::Struct(
        SymbolRef::new("Pair"),
        vec![TyArg::Ty(Ty::int())],
    ));
    let call = |receiver: Option<Ty>| {
        program_with(vec![(
            "main".into(),
            function_with(
                vec![Ty::int()],
                vec![MirInstr::Call {
                    dest: Reg(0),
                    func: FuncRef::named("Pair.count"),
                    raises: None,
                    args: Vec::new(),
                    capture_accesses: Vec::new(),
                    param_arg_regs: Vec::new(),
                    receiver,
                    instantiated_args: Vec::new(),
                    spread: None,
                    result: None,
                }],
            ),
        )])
    };
    let recorded = |text: &str| {
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
        match &*parsed.program.functions[0].1.body.instrs[0] {
            MirInstr::Call { receiver, .. } => receiver.clone(),
            other => panic!("expected a call, read {other:?}"),
        }
    };
    let program = call(Some(receiver.clone()));
    assert_reprints(&program);
    assert_eq!(recorded(&write::program(&program)), Some(receiver));

    let older = write::program(&call(None))
        .replacen("mojito-mir 1.10", "mojito-mir 1.7", 1)
        .replace(", receiver: absent", "");
    assert!(!older.contains("receiver:"));
    assert_eq!(recorded(&older), None);
}

/// A generic function type over `decls`, typing register 0 of `main`,
/// with registers 1 and 2 typed by the struct types `refs` names.
fn generic_over(decls: Vec<ParamDecl>, refs: Vec<Ty>) -> MirProgram {
    let generic = TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls,
        func: FuncTy {
            environment: CallableEnvironment::Thin,
            params: Vec::new(),
            names: Vec::new(),
            ret: Ty::none(),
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
            transfers: TransferSet(Vec::new()),
            defaults: None,
        },
    }));
    let mut reg_types = vec![generic.into()];
    reg_types.extend(refs);
    program_with(vec![("main".into(), function_with(reg_types, Vec::new()))])
}

/// `owner`'s value binder at `slot` referenced by a struct type's argument.
fn referencing(owner: &str, slot: usize, name: &str, meta: MetaTy) -> Ty {
    let reference = ParamContext::new().decl_ref(ParamId::new(owner, slot), name, meta);
    TyKind::Struct(SymbolRef::new("Ref"), vec![TyArg::expr(reference)]).into()
}

/// The declarations and register types `text` reads.
fn read_generic(text: &str) -> (Vec<ParamDecl>, Vec<Ty>) {
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let types = &parsed.program.functions[0].1.reg_types;
    let TyKind::GenericFunc(generic) = types[&0].kind() else {
        panic!("expected a generic function type, read {}", types[&0]);
    };
    (
        generic.decls.clone(),
        vec![types[&1].clone(), types[&2].clone()],
    )
}

fn int_binder(owner: &str, slot: usize, name: &str, infer_only: bool) -> ParamDecl {
    ParamDecl::Value {
        id: ParamId::new(owner, slot),
        name: name.into(),
        ty: Ty::int(),
        default: None,
        callable_default: None,
        infer_only,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    }
}

/// A 1.158 or older artifact declared a value pack as one binder, which
/// reads as upstream's two: its references name the list binder, which
/// takes the slot after the leading infer-only binders, and every later
/// binder moves up one.
#[test]
fn value_pack_declarations_from_older_artifacts_split() {
    let list_meta = MetaTy::value(TyKind::ParamList(Ty::int()).into());
    let old_pack = ParamDecl::Value {
        id: ParamId::new("f", 2),
        name: "*vs".into(),
        ty: TyKind::ParamList(Ty::int()).into(),
        default: None,
        callable_default: None,
        infer_only: false,
        keyword_only: false,
        variadic: true,
        constraints: Vec::new(),
    };
    let old = generic_over(
        vec![
            int_binder("f", 0, "k", true),
            int_binder("f", 1, "a", false),
            old_pack,
        ],
        vec![
            referencing("f", 2, "vs", list_meta.clone()),
            referencing("f", 1, "a", MetaTy::value(Ty::int())),
        ],
    );
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let older = write::program(&old).replacen(&current, "mojito-mir 1.158", 1);

    let mut decls = vec![
        int_binder("f", 0, "k", true),
        int_binder("f", 1, "a", false),
    ];
    ParamDecl::push_value_pack(
        &mut decls,
        ParamDecl::Value {
            id: ParamId::new("f", 2),
            name: "*vs".into(),
            ty: Ty::int(),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: true,
            constraints: Vec::new(),
        },
    );
    let expected = vec![
        referencing("f", 1, "vs", list_meta),
        referencing("f", 2, "a", MetaTy::value(Ty::int())),
    ];
    assert_eq!(read_generic(&older), (decls, expected));
}

/// A 1.159 or older artifact declared a type pack as one binder, which
/// reads as upstream's two, as a value pack's does.
#[test]
fn type_pack_declarations_from_older_artifacts_split() {
    let old_pack = ParamDecl::Type {
        id: ParamId::new("f", 1),
        name: "*Ts".into(),
        bounds: vec!["Movable".into()],
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic: true,
        constraints: Vec::new(),
    };
    let old = generic_over(
        vec![int_binder("f", 0, "a", false), old_pack.clone()],
        vec![
            referencing("f", 1, "Ts", MetaTy::type_list()),
            referencing("f", 0, "a", MetaTy::value(Ty::int())),
        ],
    );
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let older = write::program(&old).replacen(&current, "mojito-mir 1.159", 1);

    let mut decls = vec![int_binder("f", 0, "a", false)];
    // The `TypeList`'s trait sits at its `type_of(AnyType)` slot.
    ParamDecl::push_type_pack(
        &mut decls,
        old_pack,
        &TyArg::pack_trait(vec!["Movable".into()]),
    );
    let expected = vec![
        referencing("f", 0, "Ts", MetaTy::type_list()),
        referencing("f", 1, "a", MetaTy::value(Ty::int())),
    ];
    assert_eq!(read_generic(&older), (decls, expected));
}

/// Schema 1.4 carries a binder's identity on a `where` operand and on a
/// callable default's parameter; an older artifact spells only its name,
/// which is the binder of that spelling in the declaring parameter list.
#[test]
fn constraint_binders_round_trip_and_read_from_older_artifacts() {
    let generic = TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls: vec![
            ParamDecl::Type {
                id: test_id("T"),
                name: "T".into(),
                bounds: vec!["AnyType".into()],
                trait_param: None,
                callable_bound: None,
                default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            },
            ParamDecl::Value {
                id: test_id("F"),
                name: "F".into(),
                ty: Ty::int(),
                default: None,
                callable_default: Some(CallableDefault::Parameter(test_binder("T"))),
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: vec![
                    GenericConstraint::Conforms {
                        operand: ConstraintOperand::Param(test_binder("T")),
                        trait_name: "Movable".into(),
                    },
                    GenericConstraint::Ne(
                        ConstraintOperand::Param(test_binder("T")),
                        ConstraintOperand::Param(mojito_types::param_expr::ParamRef::unbound(
                            "Outer",
                        )),
                    ),
                ],
            },
        ],
        func: FuncTy {
            environment: CallableEnvironment::Thin,
            params: Vec::new(),
            names: Vec::new(),
            ret: Ty::none(),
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
            transfers: TransferSet(Vec::new()),
            defaults: None,
        },
    }));
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![generic.into()], Vec::new()),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    let read_decls = |text: &str| {
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
        match (parsed.program.functions[0].1.reg_types[&0]).kind() {
            TyKind::GenericFunc(generic) => generic.decls.clone(),
            other => panic!("expected a generic function type, read {other}"),
        }
    };
    let assert_bound = |decls: &[ParamDecl]| {
        let ParamDecl::Value {
            callable_default,
            constraints,
            ..
        } = &decls[1]
        else {
            panic!("expected a value parameter");
        };
        assert!(matches!(
            callable_default,
            Some(CallableDefault::Parameter(parameter)) if parameter.id == test_id("T")
        ));
        assert!(matches!(
            &constraints[0],
            GenericConstraint::Conforms {
                operand: ConstraintOperand::Param(param),
                ..
            } if param.id == test_id("T")
        ));
        assert!(matches!(
            &constraints[1],
            GenericConstraint::Ne(
                ConstraintOperand::Param(bound),
                ConstraintOperand::Param(outer),
            ) if bound.id == test_id("T") && outer.is_unbound()
        ));
    };
    assert_bound(&read_decls(&text));

    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let older = text
        .replacen(&current, "mojito-mir 1.3", 1)
        .replace("binder { owner: \"$test:T\", slot: 0, name: T }", "T")
        .replace(
            "binder { owner: \"$unbound:Outer\", slot: 0, name: Outer }",
            "Outer",
        );
    assert_ne!(older.replacen("mojito-mir 1.3", &current, 1), text);
    assert_bound(&read_decls(&older));
}

/// The value argument of a binder no argument decides, as an older
/// artifact's deferred slot reads: the binder's reference, of a kind the
/// artifact did not record.
fn undecided(binder: mojito_types::param_expr::ParamRef) -> TyArg {
    TyArg::expr(ParamContext::detached().decl_ref(
        binder.id,
        &binder.name,
        MetaTy::value(Ty::infer()),
    ))
}

/// `text` with its one value argument `ct_expr(param_decl_ref { … })`
/// spelled `spelling` instead.
fn respell_reference(text: &str, spelling: &str) -> String {
    let start = text
        .find("ct_expr(param_decl_ref {")
        .expect("a written reference");
    let end = start + text[start..].find(" })").expect("the reference's end") + " })".len();
    format!("{}{spelling}{}", &text[..start], &text[end..])
}

/// A binder no argument decides is its declaration reference, written as
/// any residual is. An artifact older than schema 1.247 spells it as a
/// `ct_deferred` slot, which reads as that reference; one older than 1.5
/// spells only its name, which reads as an unbound reference.
#[test]
fn deferred_slots_read_from_older_artifacts_as_references() {
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::new(TyKind::Struct(
                SymbolRef::new("Buf"),
                vec![undecided(test_binder("callback"))],
            ))],
            Vec::new(),
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(!text.contains("ct_deferred"), "{text}");
    let read = |text: &str| {
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
        let TyKind::Struct(_, arguments) = parsed.program.functions[0].1.reg_types[&0].kind()
        else {
            panic!("expected a struct type");
        };
        arguments[0].clone()
    };
    assert_eq!(read(&text), undecided(test_binder("callback")));
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let older = respell_reference(
        &text.replacen(&current, "mojito-mir 1.246", 1),
        "ct_deferred(binder { owner: \"$test:callback\", slot: 0, name: callback })",
    );
    assert_eq!(read(&older), undecided(test_binder("callback")));
    let oldest = respell_reference(
        &text.replacen(&current, "mojito-mir 1.4", 1),
        "ct_deferred(callback)",
    );
    assert_eq!(
        read(&oldest),
        undecided(mojito_types::param_expr::ParamRef::unbound("callback"))
    );
}

/// Schema 1.185 withdraws the elaborator markers: neither `ct_marker` nor
/// an older artifact's deferred slot spelling one loads.
#[test]
fn withdrawn_elaborator_markers_do_not_load() {
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::new(TyKind::Struct(
                SymbolRef::new("Buf"),
                vec![undecided(test_binder("callback"))],
            ))],
            Vec::new(),
        ),
    )]);
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let text = write::program(&program).replacen(&current, "mojito-mir 1.246", 1);
    for (spelling, message) in [
        (
            "ct_marker(marker_local)",
            "withdrawn compile-time value `ct_marker`",
        ),
        (
            "ct_deferred(\"$local\")",
            "withdrawn elaborator marker `$local`",
        ),
        (
            "ct_deferred(\"$tuple-origin:2:imm\")",
            "withdrawn elaborator marker `$tuple-origin:2:imm`",
        ),
    ] {
        let error = artifact(
            respell_reference(&text, spelling).as_bytes(),
            "unit.mir".to_string(),
        )
        .expect_err("a withdrawn marker must not load");
        assert!(format!("{error:?}").contains(message), "{error:?}");
    }
}

/// Schema 1.184 carries a function symbol bound to a callable-typed
/// struct parameter (`S[seven]`) as `ct_func_symbol`.
#[test]
fn function_symbol_struct_arguments_round_trip() {
    let applied: Ty = TyKind::Struct(
        SymbolRef::new("S"),
        vec![TyArg::value(CtValue::FuncSymbol(FuncSymbolRef::bare(
            "seven",
        )))],
    )
    .into();
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![applied.clone()], Vec::new()),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("ct_func_symbol(\"seven\")"), "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert_eq!(parsed.program.functions[0].1.reg_types[&0], applied);
}

/// Schema 1.188 carries a specialization bound to a callable-typed struct
/// parameter (`S[twice[4]]`) as the record form of `ct_func_symbol`.
#[test]
fn specialized_function_symbols_round_trip() {
    let twice = FuncSymbolRef {
        symbol: SymbolRef::new("twice"),
        arguments: vec![TyArg::value(CtValue::Int(4))],
    };
    let applied: Ty = TyKind::Struct(
        SymbolRef::new("S"),
        vec![TyArg::value(CtValue::FuncSymbol(twice))],
    )
    .into();
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![applied.clone()], Vec::new()),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("ct_func_symbol {"), "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert_eq!(parsed.program.functions[0].1.reg_types[&0], applied);
}

/// Schema 1.63 carries an erased struct argument (`_REMOVED_ARG`) in a
/// concrete struct type.
#[test]
fn erased_struct_arguments_round_trip() {
    let erased: Ty = TyKind::Struct(
        SymbolRef::new("Box$mono$V$REMOVED$ARG"),
        vec![TyArg::value(CtValue::RemovedArg)],
    )
    .into();
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![erased.clone()], Vec::new()),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("ct_removed_arg"), "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert_eq!(parsed.program.functions[0].1.reg_types[&0], erased);
}

/// A pack query takes its pack as an operand (MIR 1.166): the binder's
/// reference, or a bound list. An older artifact names the pack by a
/// `binder` record (1.6 on) or its bare spelling, which read as the
/// reference to that binder and as an unbound one.
#[test]
fn pack_queries_round_trip_and_read_from_older_artifacts() {
    let context = ParamContext::detached();
    let binder = context.type_pack(&test_binder("Ts"));
    let program_over = |pack: &ParamExpr| {
        let query = context.pack_query(pack, PackQuery::Conforms("Copyable".into()));
        program_with(vec![(
            "main".into(),
            function_with(
                vec![TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::expr(query)]).into()],
                Vec::new(),
            ),
        )])
    };
    let read_pack = |text: &str| {
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
        let ty = parsed.program.functions[0].1.reg_types[&0].clone();
        let TyKind::Struct(_, arguments) = ty.kind() else {
            panic!("expected a struct type");
        };
        let [argument] = arguments.as_slice() else {
            panic!("expected one expression argument");
        };
        let Some(expression) = argument.as_residual() else {
            panic!("expected one expression argument");
        };
        let mojito_types::param_expr::ParamKind::PackQuery { pack, .. } = expression.kind() else {
            panic!("expected a pack query");
        };
        pack.clone()
    };
    let closed = context.type_list(vec![Ty::int(), Ty::bool()]);
    assert_reprints(&program_over(&closed));
    let program = program_over(&binder);
    assert_reprints(&program);
    let text = write::program(&program);
    assert_eq!(read_pack(&text), binder);

    let current = format!(
        "mojito-mir {}.{}",
        crate::mir::text::VERSION_MAJOR,
        crate::mir::text::VERSION_MINOR
    );
    let operand = "pack: param_decl_ref { owner: \"$test:Ts\", slot: 0, name: Ts, type: \
                   meta_param_list(meta_type) }";
    assert!(text.contains(operand), "{text}");
    let legacy = text.replacen(&current, "mojito-mir 1.165", 1).replace(
        operand,
        "pack: binder { owner: \"$test:Ts\", slot: 0, name: Ts }",
    );
    assert_eq!(read_pack(&legacy), binder);

    let older = text
        .replacen(&current, "mojito-mir 1.5", 1)
        .replace(operand, "pack: Ts");
    let pack = read_pack(&older);
    let pack = pack.as_decl_ref().expect("a binder reference");
    assert!(pack.is_unbound() && &*pack.name == "Ts");
}

/// A template's `Variant` alternative is upstream's
/// `_get_type_index[T, *Ts]()` in an instruction and in a place
/// projection, and both read back to the same index.
#[test]
fn symbolic_variant_index_round_trips() {
    let context = ParamContext::detached();
    let element = context.type_shape(
        TyKind::Param {
            binder: test_binder("T"),
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        }
        .into(),
    );
    let index = VariantIndex::Expr(context.pack_query(
        &context.type_pack(&test_binder("*Ts")),
        PackQuery::IndexOf(element),
    ));
    let mut projected = sample_place(0);
    projected.proj = vec![Proj::Variant(index.clone())];
    projected.projection_tys = vec![Ty::int()];
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::bool(), Ty::int()],
            vec![
                MirInstr::VariantIs {
                    dest: Reg(0),
                    variant: Reg(1),
                    index: index.clone(),
                },
                MirInstr::LoadPlace {
                    dest: Reg(1),
                    place: projected,
                },
            ],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("pack_index_of("));
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let instrs = &parsed.program.functions[0].1.body.instrs;
    assert!(matches!(&*instrs[0], MirInstr::VariantIs { index: read, .. } if *read == index));
    assert!(matches!(&*instrs[1], MirInstr::LoadPlace { place, .. }
        if matches!(place.proj.as_slice(), [Proj::Variant(read)] if *read == index)));
}

/// A template's field at a symbolic index (`reflect[T].field_ref[i](s)`)
/// reads back to the same index.
#[test]
fn symbolic_field_step_round_trips() {
    let i = int_parameter("f", 0, "i");
    let mut projected = sample_place(0);
    projected.proj = vec![Proj::FieldAt(i.clone())];
    projected.projection_tys = vec![Ty::int()];
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::int()],
            vec![MirInstr::LoadPlace {
                dest: Reg(0),
                place: projected,
            }],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("field_at(ct_expr("));
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let instrs = &parsed.program.functions[0].1.body.instrs;
    assert!(matches!(&*instrs[0], MirInstr::LoadPlace { place, .. }
        if matches!(place.proj.as_slice(), [Proj::FieldAt(read)] if *read == i)));
}

/// A template's `kgen.struct.gep` at a symbolic index, which
/// `lower-memory` makes of a [`Proj::FieldAt`] step, reads back to the
/// same index.
#[test]
fn symbolic_struct_gep_index_round_trips() {
    let i = int_parameter("f", 0, "i");
    let pointer = |element| Ty::kgen_pointer(element, AddressSpaceSlot::GENERIC);
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![pointer(Ty::int()), pointer(Ty::int())],
            vec![MirInstr::StructGep {
                dest: Reg(1),
                container: Reg(0),
                index: FieldIndex::Expr(i.clone()),
            }],
        ),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("index: ct_expr("));
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let instrs = &parsed.program.functions[0].1.body.instrs;
    assert!(
        matches!(&*instrs[0], MirInstr::StructGep { index: FieldIndex::Expr(read), .. }
        if *read == i)
    );
}

/// The three forms only a generator carries — a pack element, a reflection
/// query, and an application (a static method's dotted name included) —
/// round trip through the reader.
#[test]
fn param_apply_list_get_and_reflect_round_trip() {
    use mojito_types::param_expr::ReflectQuery;
    let context = ParamContext::detached();
    let pack = context.decl_ref(ParamId::new("Bag", 0), "Ts", MetaTy::type_list());
    let i = int_parameter("Bag.first", 0, "i");
    let element = context.list_get(&pack, &i).expect("element builds");
    let reflected = context.reflect_query(
        &context.type_shape(
            TyKind::Param {
                binder: mojito_types::param_expr::ParamRef {
                    id: ParamId::new("f", 0),
                    name: "T".into(),
                },
                bounds: vec!["AnyType".into()],
                callable_bound: None,
                trait_param: None,
            }
            .into(),
        ),
        ReflectQuery::FieldNamed("x".into()),
    );
    let applied = context.apply("f", std::slice::from_ref(&i), MetaTy::int());
    let dt = context.decl_ref(
        ParamId::new("Bag.first", 1),
        "dt",
        MetaTy::value(Ty::dtype()),
    );
    let static_method = context.apply(
        "DType.mantissa_width",
        std::slice::from_ref(&dt),
        MetaTy::int(),
    );
    let types = vec![
        Ty::new(TyKind::Dependent(DependentType::Parameter(element))),
        Ty::new(TyKind::Dependent(DependentType::Parameter(reflected))),
        Ty::simd(
            mojito_types::types::SimdDtype::Known(Dtype::Float32),
            width_of(&applied),
        ),
        Ty::simd(
            mojito_types::types::SimdDtype::Known(Dtype::Float32),
            width_of(&static_method),
        ),
    ];
    let program = program_with(vec![(
        "main".into(),
        function_with(types.clone(), Vec::new()),
    )]);
    let text = write::program(&program);
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let registers = &parsed.program.functions[0].1.reg_types;
    for (register, ty) in types.iter().enumerate() {
        assert_eq!(registers[&(register as u32)], *ty);
    }
    assert_eq!(write::program(&parsed.program), text);
}

#[test]
fn structured_region_ops_and_terminators_reprint() {
    use crate::mir::{LoopLabel, MirElif};
    let one = |instrs: Vec<MirInstr>, term: MirTerm| MirBlock {
        instrs: crate::mir::unlocated(instrs),
        term,
    };
    let binder = test_binder("i");
    let source = mojito_checked::checked::ComptimeSequence {
        initial: int_parameter("$test:it", 0, "it"),
        has_next: int_parameter("$test:has", 0, "has"),
        next_iter: int_parameter("$test:next", 0, "next"),
        next_value: int_parameter("$test:value", 0, "value"),
    };
    let mut instrs = vec![
        MirInstr::If {
            results: vec![Reg(1)],
            cond: Reg(0),
            then: Box::new(one(Vec::new(), MirTerm::Yield(vec![Reg(2)]))),
            else_args: vec![Reg(4)],
            elifs: vec![MirElif {
                cond_args: Vec::new(),
                then_args: vec![Reg(3)],
                cond: one(
                    Vec::new(),
                    MirTerm::ElifCond {
                        cond: Reg(0),
                        values: vec![Reg(2)],
                    },
                ),
                then: one(Vec::new(), MirTerm::Yield(vec![Reg(3)])),
            }],
            orelse: Box::new(one(Vec::new(), MirTerm::Unreachable)),
        },
        MirInstr::Loop {
            label: Some(LoopLabel(3)),
            operands: vec![Reg(2)],
            args: vec![Reg(1)],
            results: vec![Reg(2)],
            body: Box::new(one(
                vec![MirInstr::If {
                    results: Vec::new(),
                    cond: Reg(0),
                    then: Box::new(one(
                        Vec::new(),
                        MirTerm::Break {
                            label: Some(LoopLabel(3)),
                            values: vec![Reg(1)],
                        },
                    )),
                    elifs: Vec::new(),
                    else_args: Vec::new(),
                    orelse: Box::new(one(
                        Vec::new(),
                        MirTerm::Continue {
                            label: None,
                            values: vec![Reg(1)],
                        },
                    )),
                }],
                MirTerm::Unreachable,
            )),
        },
        MirInstr::ComptimeIf {
            results: Vec::new(),
            values: vec![Const::Bool(true)],
            arms: vec![one(Vec::new(), MirTerm::ComptimeYield(Vec::new()))],
            orelse: Box::new(one(Vec::new(), MirTerm::ComptimeYield(Vec::new()))),
        },
        MirInstr::ComptimeIf {
            results: Vec::new(),
            values: vec![
                Const::Bool(true),
                Const::Param(bool_parameter("$test:flag", 0, "flag")),
            ],
            arms: vec![
                one(Vec::new(), MirTerm::ComptimeYield(Vec::new())),
                one(Vec::new(), MirTerm::ComptimeYield(Vec::new())),
            ],
            orelse: Box::new(one(Vec::new(), MirTerm::ComptimeYield(Vec::new()))),
        },
        MirInstr::ComptimeAssert {
            value: Const::Bool(true),
            message: None,
            spliced: false,
        },
        MirInstr::ComptimeAssert {
            value: Const::Param(bool_parameter("$test:flag", 0, "flag")),
            message: Some(Const::Str("positive".to_string())),
            spliced: true,
        },
        MirInstr::ComptimeAssert {
            value: Const::Bool(false),
            message: Some(Const::Param(int_parameter("$test:msg", 0, "msg"))),
            spliced: false,
        },
        MirInstr::Match {
            results: vec![Reg(3)],
            else_args: Vec::new(),
            cases: vec![
                crate::mir::MirCase {
                    args: Vec::new(),
                    body: one(Vec::new(), MirTerm::MatchNext(vec![Reg(2)])),
                },
                crate::mir::MirCase {
                    args: vec![Reg(5)],
                    body: one(Vec::new(), MirTerm::MatchComplete(vec![Reg(5)])),
                },
            ],
            orelse: Box::new(one(Vec::new(), MirTerm::Yield(vec![Reg(4)]))),
        },
    ];
    instrs.push(MirInstr::ComptimeFor {
        binder,
        source,
        operands: vec![Reg(2)],
        args: vec![Reg(1)],
        results: vec![Reg(3)],
        body: Box::new(one(
            vec![MirInstr::If {
                results: Vec::new(),
                cond: Reg(0),
                then: Box::new(one(Vec::new(), MirTerm::ComptimeBreak(vec![Reg(1)]))),
                elifs: Vec::new(),
                else_args: Vec::new(),
                orelse: Box::new(one(Vec::new(), MirTerm::ComptimeContinue(vec![Reg(1)]))),
            }],
            MirTerm::Unreachable,
        )),
        orelse: Box::new(one(Vec::new(), MirTerm::Unreachable)),
    });
    let types = vec![
        Ty::bool(),
        Ty::int(),
        Ty::int(),
        Ty::int(),
        Ty::int(),
        Ty::int(),
    ];
    let mut function = function_with(types, instrs);
    function.n_vars = 1;
    function.var_names = vec!["i".to_string()];
    function.body.term = MirTerm::Return(None);
    let program = program_with(vec![("structured".into(), function)]);
    assert_reprints(&program);
    let text = write::program(&program);
    for mnemonic in [
        "if {",
        "elif { condition_arguments: [], condition: [",
        "then_arguments: [%r3], then: [",
        "else_arguments: [%r4], else: [",
        "if.elifcond.yield { condition: %r0, values: [%r2] }",
        "yield {",
        "loop { results: [%r2], label: present(loop3), operands: [%r2], arguments: [%r1]",
        "break { label: present(loop3), values: [%r1] }",
        "continue { label: absent, values: [%r1] }",
        "comptime.if {",
        "comptime.yield {",
        "comptime.for { results: [%r3], binder: ",
        "operands: [%r2], arguments: [%r1], body: [",
        "comptime.for.break { values: [%r1] }",
        "comptime.for.continue { values: [%r1] }",
        "comptime.assert {",
        "match { results: [%r3], cases: [case { arguments: [], body: [",
        "case { arguments: [%r5], body: [",
        "else_arguments: [], else: [",
        "match.next { values: [%r2] }",
        "match.complete { values: [%r5] }",
        "yield { values: [%r4] }",
        "unreachable {}",
    ] {
        assert!(text.contains(mnemonic), "missing `{mnemonic}` in {text}");
    }
}

/// A loop and a break written before schema 1.82 carry no `results` or
/// `values` field: the reader takes the op as carrying none.
#[test]
fn a_loop_and_break_without_values_read_as_carrying_none() {
    let one = |instrs: Vec<MirInstr>, term: MirTerm| MirBlock {
        instrs: crate::mir::unlocated(instrs),
        term,
    };
    let mut function = function_with(
        vec![Ty::bool()],
        vec![MirInstr::Loop {
            label: None,
            operands: Vec::new(),
            args: Vec::new(),
            results: Vec::new(),
            body: Box::new(one(
                Vec::new(),
                MirTerm::Break {
                    label: None,
                    values: Vec::new(),
                },
            )),
        }],
    );
    function.body.term = MirTerm::Return(None);
    let program = program_with(vec![("old".into(), function)]);
    let text = write::program(&program);
    let old = text
        .replace("loop { results: [], ", "loop { ")
        .replace("label: absent, values: [] }", "label: absent }");
    assert_ne!(old, text);
    let parsed = artifact(old.as_bytes(), "old.mir".to_string()).expect("parse artifact");
    assert_eq!(write::program(&parsed.program), text);
}

/// An `if` and a `match` written before schema 1.84 carry no argument
/// lists, their elifcond and `match.next` no `values`, and a case is a bare
/// region: the reader takes every region as taking no arguments and every
/// terminator as carrying none.
#[test]
fn an_if_and_match_without_arguments_read_as_carrying_none() {
    use crate::mir::{MirCase, MirElif};
    let one = |instrs: Vec<MirInstr>, term: MirTerm| MirBlock {
        instrs: crate::mir::unlocated(instrs),
        term,
    };
    let mut function = function_with(
        vec![Ty::bool()],
        vec![
            MirInstr::If {
                results: Vec::new(),
                cond: Reg(0),
                then: Box::new(one(Vec::new(), MirTerm::Yield(Vec::new()))),
                elifs: vec![MirElif {
                    cond_args: Vec::new(),
                    cond: one(
                        Vec::new(),
                        MirTerm::ElifCond {
                            cond: Reg(0),
                            values: Vec::new(),
                        },
                    ),
                    then_args: Vec::new(),
                    then: one(Vec::new(), MirTerm::Yield(Vec::new())),
                }],
                else_args: Vec::new(),
                orelse: Box::new(one(Vec::new(), MirTerm::Yield(Vec::new()))),
            },
            MirInstr::Match {
                results: Vec::new(),
                cases: vec![MirCase {
                    args: Vec::new(),
                    body: one(Vec::new(), MirTerm::MatchNext(Vec::new())),
                }],
                else_args: Vec::new(),
                orelse: Box::new(one(Vec::new(), MirTerm::Yield(Vec::new()))),
            },
        ],
    );
    function.body.term = MirTerm::Return(None);
    let program = program_with(vec![("old".into(), function)]);
    let text = write::program(&program);
    let (before, after) = text.split_at(text.find("match {").expect("a match record"));
    let after = after
        .replacen("case { arguments: [], body: ", "", 1)
        .replacen("}] }], else_arguments", "}]], else_arguments", 1);
    let old = format!("{before}{after}")
        .replace("condition_arguments: [], ", "")
        .replace("then_arguments: [], ", "")
        .replace("else_arguments: [], ", "")
        .replace(", values: [] }", " }")
        .replace("match.next { values: [] }", "match.next {}");
    assert_ne!(old, text);
    assert!(!old.contains("case {"), "{old}");
    let parsed = artifact(old.as_bytes(), "old.mir".to_string()).expect("parse artifact");
    assert_eq!(write::program(&parsed.program), text);
}

/// A `match` and a `comptime for` written before schema 1.85 carry no
/// `results`, `operands`, or `arguments` field, and their terminators no
/// `values`: the reader takes each op as carrying none.
#[test]
fn a_match_and_comptime_for_without_values_read_as_carrying_none() {
    use crate::mir::MirCase;
    let one = |instrs: Vec<MirInstr>, term: MirTerm| MirBlock {
        instrs: crate::mir::unlocated(instrs),
        term,
    };
    let source = mojito_checked::checked::ComptimeSequence {
        initial: int_parameter("$test:it", 0, "it"),
        has_next: int_parameter("$test:has", 0, "has"),
        next_iter: int_parameter("$test:next", 0, "next"),
        next_value: int_parameter("$test:value", 0, "value"),
    };
    let mut function = function_with(
        vec![Ty::bool()],
        vec![
            MirInstr::Match {
                results: Vec::new(),
                cases: vec![MirCase {
                    args: Vec::new(),
                    body: one(Vec::new(), MirTerm::MatchComplete(Vec::new())),
                }],
                else_args: Vec::new(),
                orelse: Box::new(one(Vec::new(), MirTerm::Yield(Vec::new()))),
            },
            MirInstr::ComptimeFor {
                binder: test_binder("i"),
                source,
                operands: Vec::new(),
                args: Vec::new(),
                results: Vec::new(),
                body: Box::new(one(
                    vec![MirInstr::If {
                        results: Vec::new(),
                        cond: Reg(0),
                        then: Box::new(one(Vec::new(), MirTerm::ComptimeBreak(Vec::new()))),
                        elifs: Vec::new(),
                        else_args: Vec::new(),
                        orelse: Box::new(one(Vec::new(), MirTerm::ComptimeContinue(Vec::new()))),
                    }],
                    MirTerm::Unreachable,
                )),
                orelse: Box::new(one(Vec::new(), MirTerm::Unreachable)),
            },
        ],
    );
    function.n_vars = 1;
    function.var_names = vec!["i".to_string()];
    function.body.term = MirTerm::Return(None);
    let program = program_with(vec![("old".into(), function)]);
    let text = write::program(&program);
    let old = text
        .replace("match { results: [], ", "match { ")
        .replace("comptime.for { results: [], ", "comptime.for { ")
        .replace("operands: [], arguments: [], body", "body")
        .replace("match.complete { values: [] }", "match.complete {}")
        .replace("comptime.for.break { values: [] }", "comptime.for.break {}")
        .replace(
            "comptime.for.continue { values: [] }",
            "comptime.for.continue {}",
        );
    assert_ne!(old, text);
    let parsed = artifact(old.as_bytes(), "old.mir".to_string()).expect("parse artifact");
    assert_eq!(write::program(&parsed.program), text);
}

/// A loop and a continue written before schema 1.83 carry no `operands`,
/// `arguments`, or `values` field: the reader takes the loop as taking no
/// arguments and the continue as carrying none.
#[test]
fn a_loop_and_continue_without_arguments_read_as_carrying_none() {
    let one = |instrs: Vec<MirInstr>, term: MirTerm| MirBlock {
        instrs: crate::mir::unlocated(instrs),
        term,
    };
    let mut function = function_with(
        vec![Ty::bool()],
        vec![MirInstr::Loop {
            label: None,
            operands: Vec::new(),
            args: Vec::new(),
            results: Vec::new(),
            body: Box::new(one(
                Vec::new(),
                MirTerm::Continue {
                    label: None,
                    values: Vec::new(),
                },
            )),
        }],
    );
    function.body.term = MirTerm::Return(None);
    let program = program_with(vec![("old".into(), function)]);
    let text = write::program(&program);
    let old = text.replace(", operands: [], arguments: []", "").replace(
        "continue { label: absent, values: [] }",
        "continue { label: absent }",
    );
    assert_ne!(old, text);
    let parsed = artifact(old.as_bytes(), "old.mir".to_string()).expect("parse artifact");
    assert_eq!(write::program(&parsed.program), text);
}

/// A `comptime.if` artifact at MIR 1.166, the last minor whose
/// compile-time tests carried a constraint, over `conds`, one arm each.
fn legacy_comptime_if(conds: &[GenericConstraint]) -> String {
    let block = |term: MirTerm| MirBlock {
        instrs: Vec::new(),
        term,
    };
    let program = program_with(vec![(
        "main".into(),
        function_with(
            Vec::new(),
            vec![MirInstr::ComptimeIf {
                results: Vec::new(),
                values: vec![Const::Bool(true); conds.len()],
                arms: (0..conds.len())
                    .map(|_| block(MirTerm::ComptimeYield(Vec::new())))
                    .collect(),
                orelse: Box::new(block(MirTerm::ComptimeYield(Vec::new()))),
            }],
        ),
    )]);
    let written = write::program(&program);
    let start = written.find("values: [").expect("a values field");
    let end = start
        + written[start..]
            .find("], arms:")
            .expect("arms after values")
        + 1;
    let conditions = conds
        .iter()
        .map(|cond| legacy_conforms_pack(&write::constraint(cond)))
        .collect::<Vec<_>>();
    format!(
        "{}conditions: [{}]{}",
        &written[..start],
        conditions.join(", "),
        &written[end..]
    )
    .replace(
        &crate::mir::text::version_header(),
        &format!("{} 1.166", crate::mir::text::MAGIC),
    )
}

/// `text` with each `conforms` over an `operand_values` list spelled as
/// MIR text before 1.270 spells it, a `conforms_pack` over the list.
fn legacy_conforms_pack(text: &str) -> String {
    const MERGED: &str = "conforms { operand: operand_values(";
    let mut text = text.to_string();
    while let Some(start) = text.find(MERGED) {
        let inner = start + MERGED.len();
        let mut depth = 1;
        let close = inner
            + text[inner..]
                .char_indices()
                .find(|&(_, c)| {
                    depth += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    depth == 0
                })
                .expect("a closed operand_values")
                .0;
        text = format!(
            "{}conforms_pack {{ operand: {}{}",
            &text[..start],
            &text[inner..close],
            &text[close + 1..]
        );
    }
    text
}

/// The values a `comptime.if` artifact's first instruction reads as,
/// printed.
fn comptime_if_values(text: &str) -> Vec<String> {
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    match &*parsed.program.functions[0].1.body.instrs[0] {
        MirInstr::ComptimeIf { values, .. } => {
            values.iter().map(|value| format!("{value:?}")).collect()
        }
        other => panic!("expected a compile-time branch, read {other:?}"),
    }
}

/// Before MIR 1.167 a compile-time test carried its constraint, and before
/// 1.158 nothing else: the reader derives each `Bool` value from it, as
/// the checker builds the value today.
#[test]
fn legacy_comptime_if_derives_values_from_conditions() {
    let context = ParamContext::detached();
    let flag = bool_parameter("$test:flag", 0, "flag");
    let n = int_parameter("$test:n", 0, "n");
    let two = context.constant(CtValue::Int(2)).expect("a constant");
    let conds = vec![
        GenericConstraint::Bool(false),
        GenericConstraint::Eq(
            ConstraintOperand::Expr(flag.clone()),
            ConstraintOperand::Value(CtValue::Bool(true)),
        ),
        GenericConstraint::And(
            Box::new(GenericConstraint::Not(Box::new(GenericConstraint::Eq(
                ConstraintOperand::Expr(flag.clone()),
                ConstraintOperand::Value(CtValue::Bool(true)),
            )))),
            Box::new(GenericConstraint::Gt(
                ConstraintOperand::Expr(n.clone()),
                ConstraintOperand::Value(CtValue::Int(2)),
            )),
        ),
    ];
    let not_flag = context.not(&flag).expect("not");
    let greater = context.infix(InfixOp::Gt, &n, &two).expect("gt");
    assert_eq!(
        comptime_if_values(&legacy_comptime_if(&conds)),
        [
            Const::Bool(false),
            Const::Param(flag),
            Const::Param(
                context
                    .short_circuit(true, &not_flag, &greater)
                    .expect("and")
            ),
        ]
        .iter()
        .map(|value| format!("{value:?}"))
        .collect::<Vec<_>>()
    );
}

/// Schema 1.102 records the operand a conformance test asks of, an inlined
/// one's bound type or list included; an older artifact records the binder,
/// which reads as a parameter operand. Either derives the test's value.
#[test]
fn conforms_reads_pre_1_102_param_field() {
    let conforms = |operand| GenericConstraint::Conforms {
        operand,
        trait_name: "Copyable".into(),
    };
    let conforms_pack = |operand| GenericConstraint::Conforms {
        operand: ConstraintOperand::Values(Box::new(operand)),
        trait_name: "Copyable".into(),
    };
    let conds = vec![
        conforms(ConstraintOperand::Param(test_binder("T"))),
        conforms_pack(ConstraintOperand::Param(test_binder("Ts"))),
        conforms(ConstraintOperand::Type(Ty::int())),
        conforms_pack(ConstraintOperand::Value(CtValue::Tuple(vec![
            CtValue::Type(Ty::int()),
            CtValue::Type(Ty::bool()),
        ]))),
    ];
    let written = legacy_comptime_if(&conds);
    let values = comptime_if_values(&written);
    assert_eq!(values.len(), conds.len());
    let older = written
        .replace(
            "operand: operand_param(binder { owner: \"$test:T\", slot: 0, name: T })",
            "param: binder { owner: \"$test:T\", slot: 0, name: T }",
        )
        .replace(
            "operand: operand_param(binder { owner: \"$test:Ts\", slot: 0, name: Ts })",
            "param: binder { owner: \"$test:Ts\", slot: 0, name: Ts }",
        );
    assert!(older.contains("param: binder {"));
    assert!(!older.contains("operand: operand_param("));
    assert_eq!(comptime_if_values(&older), values);
}

/// Schema 1.111 records the list a `TypeList` pack query asks of, an inlined
/// one's bound list included; an older artifact records the pack binder,
/// which reads as a parameter operand. Either derives the test's value.
#[test]
fn pack_queries_read_pre_1_111_binder() {
    let predicate = |operand| GenericConstraint::PackPredicate {
        operand,
        predicate: PackPredicateRef::Trivial(TrivialLifecycle::Copyable),
        all: true,
    };
    let contains = |operand| GenericConstraint::PackContains {
        operand,
        element: ConstraintOperand::Type(Ty::int()),
    };
    let length = |operand| {
        GenericConstraint::Eq(
            ConstraintOperand::PackLength(Box::new(operand)),
            ConstraintOperand::Value(CtValue::Int(2)),
        )
    };
    let pack = || ConstraintOperand::Param(test_binder("Ts"));
    let list = || {
        ConstraintOperand::Value(CtValue::Tuple(vec![
            CtValue::Type(Ty::int()),
            CtValue::Type(Ty::bool()),
        ]))
    };
    let conds = vec![
        predicate(pack()),
        contains(pack()),
        length(pack()),
        predicate(list()),
        contains(list()),
        length(list()),
    ];
    let written = legacy_comptime_if(&conds);
    let values = comptime_if_values(&written);
    assert_eq!(values.len(), conds.len());
    let binder = "binder { owner: \"$test:Ts\", slot: 0, name: Ts }";
    let older = written
        .replace(
            &format!("operand: operand_param({binder})"),
            &format!("param: {binder}"),
        )
        .replace(
            &format!("operand_pack_length(operand_param({binder}))"),
            &format!("operand_pack_length({binder})"),
        );
    assert!(!older.contains("operand_param("));
    assert_eq!(comptime_if_values(&older), values);
}

/// `Int(mlir_value=i)` over an `index` round trips as the `Int` created
/// from `i`'s `!kgen.scalar<index>` storage cast, and an artifact below
/// 1.169, whose `cast_from_builtin` recorded the `Int` itself, reads as
/// that `Int`.
#[test]
fn int_of_index_round_trips_and_upgrades_an_int_typed_cast() {
    let context = ParamContext::detached();
    let i = context.decl_ref(ParamId::new("f", 0), "i", MetaTy::value(Ty::index()));
    let created = context.int_of_index(&i).expect("an index is an Int");
    let ty: Ty = TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::expr(created)]).into();
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![ty.clone()], Vec::new()),
    )]);
    let text = write::program(&program);
    assert_eq!(only_register_type(&text), ty);
    let start = text.find("param_struct_value").expect("a struct value");
    let end = text[start..].find(" }))]").expect("its end") + start + " }".len();
    let old = format!(
        "{}param_expr {{ op: cast_from_builtin, type: meta_value(Int), operands: \
         [param_decl_ref {{ owner: \"f\", slot: 0, name: i, type: meta_value(index) }}] }}{}",
        &text[..start],
        &text[end..],
    )
    .replacen(
        &format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR),
        "mojito-mir 1.168",
        1,
    );
    assert!(old.contains("mojito-mir 1.168"));
    assert_eq!(only_register_type(&old), ty);
}

/// A literal materialized at a `SIMD` struct below MIR 1.170 reads as the
/// conversion at its `!kgen.simd` storage and the struct created over it;
/// at 1.170 the struct target reads unchanged, for the verifier to reject.
#[test]
fn an_artifact_older_than_1_170_materializes_a_literal_at_its_storage() {
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::int_literal_of(&0.into()), Ty::int()],
            vec![
                MirInstr::Const {
                    dest: Reg(0),
                    k: Const::IntLiteral(mojito_common::literal::IntLiteral::from(7)),
                },
                MirInstr::MaterializeLiteral {
                    dest: Reg(1),
                    value: Reg(0),
                    target: Ty::int(),
                },
            ],
        ),
    )]);
    let text = write::program(&program);
    let read = |text: &str| {
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("the text reads");
        let (_, function) = parsed.program.functions.into_iter().next().expect("main");
        function
    };
    let current = read(&text);
    assert!(matches!(
        current.body.instrs[1].instr,
        MirInstr::MaterializeLiteral { dest: Reg(1), ref target, .. } if *target == Ty::int()
    ));
    let older = text.replacen(
        &format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR),
        "mojito-mir 1.169",
        1,
    );
    assert!(older.contains("mojito-mir 1.169"));
    let upgraded = read(&older);
    let storage = mojito_types::types::kgen_simd_ty(mojito_ast::ast::Dtype::Int, 1);
    assert_eq!(upgraded.n_regs, 3);
    assert_eq!(upgraded.reg_types.get(&2), Some(&storage));
    assert!(matches!(
        &upgraded.body.instructions()[1..],
        [
            MirInstr::MaterializeLiteral { dest: Reg(2), value: Reg(0), target },
            MirInstr::MakeStruct { dest: Reg(1), fields },
        ] if *target == storage && fields == &[Reg(2)]
    ));
}

/// A register row older than MIR 1.174 may spell a string literal
/// register's type as the bare `StringLiteral` atom, which reads as the
/// literal type carrying the text of the `string` `const` defining it; from
/// 1.174 the bare atom is rejected.
#[test]
fn a_bare_string_literal_register_type_reads_from_its_const_before_1_174() {
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::string_literal_of("ab")],
            vec![MirInstr::Const {
                dest: Reg(0),
                k: Const::Str("ab".to_string()),
            }],
        ),
    )]);
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let spelled =
        "struct_type { name: StringLiteral, arguments: [value_arg(ct_kgen_string(\"ab\"))] }";
    let text = write::program(&program);
    assert!(text.contains(spelled));
    let bare = text.replacen(spelled, "StringLiteral", 1);
    let older = bare.replacen(&current, "mojito-mir 1.173", 1);
    let parsed = artifact(older.as_bytes(), "unit.mir".to_string()).expect("the text reads");
    let (_, function) = parsed.program.functions.into_iter().next().expect("main");
    assert_eq!(
        function.reg_types.get(&0),
        Some(&Ty::string_literal_of("ab"))
    );
    let error = artifact(bare.as_bytes(), "unit.mir".to_string())
        .expect_err("a bare string literal type is rejected at the current minor");
    assert!(
        error.diagnostics.iter().any(|diagnostic| diagnostic
            .message
            .contains("carries its text since MIR 1.174")),
        "{error:?}"
    );
}

/// A register row older than MIR 1.172 may spell a literal register's
/// type as the bare `IntLiteral` atom, which reads as the literal type
/// carrying the value of the `const` defining it; from 1.172 the bare
/// atom is rejected, as every literal type carries its value.
#[test]
fn a_bare_literal_register_type_reads_from_its_const_before_1_172() {
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::int_literal_of(&7.into())],
            vec![MirInstr::Const {
                dest: Reg(0),
                k: Const::IntLiteral(mojito_common::literal::IntLiteral::from(7)),
            }],
        ),
    )]);
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let spelled = "struct_type { name: IntLiteral, arguments: [value_arg(ct_pop_int_literal(7))] }";
    let text = write::program(&program);
    assert!(text.contains(spelled));
    let bare = text.replacen(spelled, "IntLiteral", 1);
    let older = bare.replacen(&current, "mojito-mir 1.171", 1);
    let parsed = artifact(older.as_bytes(), "unit.mir".to_string()).expect("the text reads");
    let (_, function) = parsed.program.functions.into_iter().next().expect("main");
    assert_eq!(
        function.reg_types.get(&0),
        Some(&Ty::int_literal_of(&7.into()))
    );
    let error = artifact(bare.as_bytes(), "unit.mir".to_string())
        .expect_err("a bare literal type is rejected at the current minor");
    assert!(
        error.diagnostics.iter().any(|diagnostic| diagnostic
            .message
            .contains("carries its value since MIR 1.172")),
        "{error:?}"
    );
}

/// `lit.ref.pack.concat` and `kgen.struct.concat` (schema 1.268) round-trip,
/// and an older artifact holding one is refused.
#[test]
fn pack_concatenations_round_trip() {
    let pack = |elements: Vec<Ty>| -> Ty {
        TyKind::LitRefPack {
            elements,
            origin: mojito_types::origin::Origin::Untracked { mutable: false },
            mutability: mojito_types::origin::Mutability::Immutable,
        }
        .into()
    };
    let concatenating = function_with(
        vec![
            pack(vec![Ty::int()]),
            pack(vec![Ty::bool()]),
            pack(vec![Ty::int(), Ty::bool()]),
            TyKind::Tuple(vec![Ty::int(), Ty::bool()]).into(),
        ],
        vec![
            MirInstr::ConcatRefPack {
                dest: Reg(2),
                packs: vec![Reg(0), Reg(1)],
            },
            MirInstr::StructConcat {
                dest: Reg(3),
                structs: vec![Reg(0), Reg(1)],
            },
        ],
    );
    let program = program_with(vec![("f".into(), concatenating)]);
    let text = write::program(&program);
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let (_, f) = &parsed.program.functions[0];
    assert!(
        matches!(
            f.body.instructions().as_slice(),
            [
                MirInstr::ConcatRefPack { dest: Reg(2), packs },
                MirInstr::StructConcat { dest: Reg(3), structs },
            ] if packs == &[Reg(0), Reg(1)] && structs == &[Reg(0), Reg(1)]
        ),
        "{:?}",
        f.body.instrs
    );
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let older = text.replacen(&current, "mojito-mir 1.267", 1);
    assert!(artifact(older.as_bytes(), "unit.mir".to_string()).is_err());
}

/// `pop.global_constant` (schema 1.269) round-trips with its closed array
/// constant, and an older artifact holding one is refused.
#[test]
fn global_constant_round_trips() {
    let array: Ty = TyKind::PopArray {
        size: mojito_types::types::ArraySize::Known(2),
        element: Ty::int(),
    }
    .into();
    let value = Const::Value(CtValue::PopArray {
        element: Ty::int(),
        elements: vec![CtValue::Int(3), CtValue::Int(4)],
    });
    let global = function_with(
        vec![Ty::kgen_pointer(
            array,
            mojito_types::types::AddressSpaceSlot::GENERIC,
        )],
        vec![MirInstr::GlobalConstant {
            dest: Reg(0),
            value,
        }],
    );
    let program = program_with(vec![("f".into(), global)]);
    let text = write::program(&program);
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let (_, f) = &parsed.program.functions[0];
    assert!(
        matches!(
            f.body.instructions().as_slice(),
            [MirInstr::GlobalConstant {
                dest: Reg(0),
                value: Const::Value(CtValue::PopArray { elements, .. }),
            }] if elements == &[CtValue::Int(3), CtValue::Int(4)]
        ),
        "{:?}",
        f.body.instrs
    );
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let older = text.replacen(&current, "mojito-mir 1.268", 1);
    assert!(artifact(older.as_bytes(), "unit.mir".to_string()).is_err());
}

/// A `kgen.struct.load_indirect` older than schema 1.194 loads a reference
/// pack; it reads as a load of the `!kgen.struct` of pointers a `rebind`
/// gives the pack, as upstream's `VariadicPack.get_as_kgen_pack` does.
#[test]
fn older_load_indirect_rebinds_its_reference_pack() {
    let elements = vec![Ty::int(), Ty::bool()];
    let pack: Ty = TyKind::LitRefPack {
        elements: elements.clone(),
        origin: mojito_types::origin::Origin::Untracked { mutable: false },
        mutability: mojito_types::origin::Mutability::Immutable,
    }
    .into();
    let loading = function_with(
        vec![pack, TyKind::Tuple(elements.clone()).into()],
        vec![MirInstr::LoadIndirect {
            dest: Reg(1),
            pack: Reg(0),
        }],
    );
    let program = program_with(vec![("f".into(), loading)]);
    let current = format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR);
    let text = write::program(&program).replacen(&current, "mojito-mir 1.193", 1);
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let (_, f) = &parsed.program.functions[0];
    assert!(
        matches!(
            f.body.instructions().as_slice(),
            [
                MirInstr::Rebind {
                    dest: Reg(2),
                    value: Reg(0)
                },
                MirInstr::LoadIndirect {
                    dest: Reg(1),
                    pack: Reg(2)
                },
            ]
        ),
        "{:?}",
        f.body.instrs
    );
    let pointers: Ty = TyKind::Tuple(
        elements
            .into_iter()
            .map(|element| {
                Ty::kgen_pointer(element, mojito_types::types::AddressSpaceSlot::GENERIC)
            })
            .collect(),
    )
    .into();
    assert_eq!(f.reg_types.get(&2), Some(&pointers));
}

/// A raise edge older than schema 1.193 defines its error in a register,
/// which its error region stores on; it loads writing a slot of its own,
/// which the region marks initialized and moves into that register, as
/// upstream's call writes the `ByRefError` argument it passes.
#[test]
fn older_raise_edge_writes_a_slot_of_its_own() {
    let mut raising = function_with(
        vec![Ty::int(), Ty::bool()],
        vec![
            MirInstr::Call {
                dest: Reg(0),
                func: FuncRef(SymbolRef::new("g")),
                raises: Some(Raises {
                    ty: Ty::error(),
                    flag: Reg(1),
                    error: ErrorSlot::Var(0),
                }),
                args: Vec::new(),
                capture_accesses: Vec::new(),
                param_arg_regs: Vec::new(),
                receiver: None,
                instantiated_args: Vec::new(),
                spread: None,
                result: None,
            },
            MirInstr::If {
                results: Vec::new(),
                cond: Reg(1),
                then: Box::new(MirBlock {
                    instrs: Vec::new(),
                    term: MirTerm::ErrorReturn,
                }),
                elifs: Vec::new(),
                else_args: Vec::new(),
                orelse: Box::new(MirBlock {
                    instrs: Vec::new(),
                    term: MirTerm::Yield(Vec::new()),
                }),
            },
        ],
    );
    raising.body.term = MirTerm::Return(None);
    raising.error_slot = Some(ErrorSlot::Var(0));
    raising.n_vars = 1;
    raising.var_names = vec!["$error".into()];
    raising.var_tys.insert(0, Ty::error());
    let mut program = program_with(vec![("f".into(), raising)]);
    program
        .declarations
        .functions
        .push(raising_declaration("f"));
    let text = legacy_text(&program, 192, &[positional_places(&[])])
        .replacen("error: $v0 }", "error: %r2 }", 1)
        .replacen(
            "then: [bb0 { instructions: []",
            "then: [bb0 { instructions: [var.store { var: $v0, src: %r2, \
             binding_type: absent, in_place: false }]",
            1,
        );
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let (_, f) = &parsed.program.functions[0];
    assert_eq!(f.n_vars, 2);
    assert_eq!(f.var_names[1], "$edge_error2");
    assert!(
        matches!(
            f.body.instrs[0].raise_edge(),
            Some(Raises {
                error: ErrorSlot::Var(1),
                ..
            })
        ),
        "{:?}",
        f.body.instrs[0]
    );
    let MirInstr::If { then, .. } = &*f.body.instrs[1] else {
        panic!("{:?}", f.body.instrs[1]);
    };
    assert!(
        matches!(
            then.instructions().as_slice(),
            [
                MirInstr::MarkInitialized { place },
                MirInstr::UseVar { dest: Reg(2), var: 1, mode: UseMode::Move, .. },
                MirInstr::DefVar { var: 0, src: Reg(2), .. },
            ] if place.root == 1
        ),
        "{:?}",
        then.instrs
    );
}

/// An artifact older than schema 1.192 may pass a `mut` argument as a load
/// of the place its call retains; it loads as that place's address, as
/// upstream's `lit.call` takes a `!lit.ref` of the caller's storage.
#[test]
fn older_mut_argument_loads_as_its_address() {
    let place = MirPlace::root(0, Some(Ty::int()));
    let mut main = function_with(
        vec![Ty::int(), Ty::none()],
        vec![
            MirInstr::LoadPlace {
                dest: Reg(0),
                place: place.clone(),
            },
            MirInstr::Call {
                dest: Reg(1),
                func: FuncRef(SymbolRef::new("inc")),
                raises: None,
                args: vec![Reg(0)],
                capture_accesses: Vec::new(),
                param_arg_regs: Vec::new(),
                receiver: None,
                instantiated_args: Vec::new(),
                spread: None,
                result: None,
            },
        ],
    );
    main.n_vars = 1;
    main.var_names = vec!["i".into()];
    main.var_tys.insert(0, Ty::int());
    let mut program = program_with(vec![("main".into(), main)]);
    program.declarations.functions.push(inc_declaration());
    let text = legacy_text(&program, 191, &[positional_places(&[Some(place)])]);
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let (_, main) = &parsed.program.functions[0];
    assert!(
        matches!(
            main.body.instrs[0].instr,
            MirInstr::MakeRef { dest: Reg(0), .. }
        ),
        "{:?}",
        main.body.instrs[0]
    );
    assert!(matches!(main.reg_types[&0].kind(), TyKind::Ref(_)));
}

/// A `deinit`-receiver call below MIR 1.200 names the storage it consumes
/// by its receiver place beside a loaded value; the upgrade passes a
/// memory-only receiver as a `ref.make` of that storage and a
/// register-passable one moved out of it, with no receiver place.
#[test]
fn an_artifact_older_than_1_200_passes_a_deinit_receiver_as_its_operand() {
    let read = |ty: Ty| {
        let place = MirPlace::root(0, Some(ty.clone()));
        let mut function = function_with(
            vec![ty.clone(), Ty::none()],
            vec![
                MirInstr::LoadPlace {
                    dest: Reg(0),
                    place: place.clone(),
                },
                MirInstr::MethodCall {
                    dest: Reg(1),
                    recv: Reg(0),
                    method: "take".into(),
                    resolved: Some(SymbolRef::new("S.take")),
                    raises: None,
                    reference_result: None,
                    result_adapter: None,
                    args: Vec::new(),
                    recv_writes: true,
                    receiver_convention: Some(mojito_ast::ast::ArgConvention::Deinit),
                    capture_accesses: Vec::new(),
                    param_arg_regs: Vec::new(),
                    param_decls: Vec::new(),
                    instantiated_args: Vec::new(),
                    spread: None,
                    refined_bound: None,
                },
            ],
        );
        function.n_vars = 1;
        function.var_names = vec!["x".into()];
        function.var_tys = HashMap::from([(0, ty)]);
        let text = legacy_text(
            &program_with(vec![("main".into(), function)]),
            199,
            &[format!(
                "recv_place: present({}), {}",
                write::place_value(&place),
                positional_places(&[])
            )],
        );
        let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("the text reads");
        let (_, function) = parsed.program.functions.into_iter().next().expect("main");
        function
    };
    let memory_only = read(TyKind::Struct(SymbolRef::new("S"), Vec::new()).into());
    assert!(
        matches!(
            &memory_only.body.instructions()[..],
            [
                MirInstr::MakeRef { dest: Reg(0), .. },
                MirInstr::MethodCall { recv: Reg(0), .. },
            ]
        ),
        "{memory_only:#?}"
    );
    assert!(matches!(
        memory_only.reg_types.get(&0).map(Ty::kind),
        Some(TyKind::Ref(_))
    ));
    let register_passable = read(Ty::int());
    assert!(
        matches!(
            &register_passable.body.instructions()[..],
            [
                MirInstr::UseVar {
                    dest: Reg(0),
                    var: 0,
                    mode: crate::mir::UseMode::Forward,
                    ..
                },
                MirInstr::MethodCall { recv: Reg(0), .. },
            ]
        ),
        "{register_passable:#?}"
    );
}

/// A `call.indirect` older than schema 1.201 names the slot it read its
/// callee from; it loads as the call of the operand alone, as upstream's
/// indirect call takes the callee.
#[test]
fn older_indirect_call_loads_with_no_callee_place() {
    let calling = function_with(
        vec![Ty::int(), Ty::int()],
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
    );
    let program = program_with(vec![("f".into(), calling)]);
    let text = legacy_text(
        &program,
        200,
        &[format!(
            "callee_place: present({}), {}",
            write::place_value(&MirPlace::root(0, Some(Ty::int()))),
            positional_places(&[])
        )],
    );
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let (_, f) = &parsed.program.functions[0];
    assert!(
        matches!(
            f.body.instructions().as_slice(),
            [MirInstr::CallIndirect { callee: Reg(0), .. }]
        ),
        "{:?}",
        f.body.instrs
    );
}

/// MIR 1.202 writes no operand place beside a call's operands, as
/// upstream's `lit.call` names none: an artifact of that schema naming one
/// is rejected rather than read past.
#[test]
fn a_current_artifact_naming_an_operand_place_is_rejected() {
    let calling = function_with(
        vec![Ty::int(), Ty::none()],
        vec![MirInstr::Call {
            dest: Reg(1),
            func: FuncRef(SymbolRef::new("g")),
            raises: None,
            args: vec![Reg(0)],
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            receiver: None,
            instantiated_args: Vec::new(),
            spread: None,
            result: None,
        }],
    );
    let program = program_with(vec![("f".into(), calling)]);
    let text = legacy_text(
        &program,
        crate::mir::text::VERSION_MINOR,
        &[positional_places(&[None])],
    );
    let Err(error) = artifact(text.as_bytes(), "unit.mir".to_string()) else {
        panic!("a current artifact naming operand places reads");
    };
    assert!(
        error
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message == "unknown field `arg_places`"),
        "{error:?}"
    );
}

/// `inc(mut x: Int)`, the callee of the legacy by-address operand tests.
fn inc_declaration() -> MirFunctionDeclaration {
    MirFunctionDeclaration {
        lowered_name: "inc".into(),
        param_names: vec!["x".into()],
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
        param_conventions: vec![Some(ArgConvention::Mut)],
        ret_ty: Ty::none(),
        returns_reference: false,
        result_convention: mojito_checked::checked::ResultConvention::Direct,
        raises: false,
        error_ty: None,
        ref_params: vec![true],
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: mojito_checked::declaration::InlineLevel::default(),
        provenance: mojito_checked::declaration::FunctionProvenance::default(),
    }
}

/// Below MIR 1.202 the reader keeps each call's operand places beside the
/// IR and the upgrades pair them with the calls in decode order: a
/// `mut` argument in every region kind is addressed at its own place.
#[test]
fn older_call_places_pair_with_their_calls_in_every_region() {
    fn addressed(block: &MirBlock, seen: &mut Vec<u32>) {
        for instruction in &block.instrs {
            if let MirInstr::Call { args, .. } = &**instruction {
                let [Reg(var)] = args[..] else {
                    panic!("{args:?}");
                };
                assert!(
                    block.instrs.iter().any(|defining| matches!(
                        &**defining,
                        MirInstr::MakeRef { dest, place }
                            if *dest == Reg(var) && place.root == var
                    )),
                    "call over v{var} is not addressed at its own place: {:?}",
                    block.instrs
                );
                seen.push(var);
            }
            for region in crate::mir::instruction_regions(instruction) {
                addressed(region, seen);
            }
        }
    }
    use crate::mir::{LoopLabel, MirCase, MirElif};
    const CALLS: u32 = 15;
    let condition = Reg(2 * CALLS);
    let call = |var: u32| {
        let place = MirPlace::root(var, Some(Ty::int()));
        vec![
            MirInstr::LoadPlace {
                dest: Reg(var),
                place,
            },
            MirInstr::Call {
                dest: Reg(CALLS + var),
                func: FuncRef(SymbolRef::new("inc")),
                raises: None,
                args: vec![Reg(var)],
                capture_accesses: Vec::new(),
                param_arg_regs: Vec::new(),
                receiver: None,
                instantiated_args: Vec::new(),
                spread: None,
                result: None,
            },
        ]
    };
    let block = |var: u32, term: MirTerm| MirBlock {
        instrs: crate::mir::unlocated(call(var)),
        term,
    };
    let boxed = |var: u32, term: MirTerm| Box::new(block(var, term));
    let mut instrs = vec![
        MirInstr::If {
            results: Vec::new(),
            cond: condition,
            then: boxed(0, MirTerm::Yield(Vec::new())),
            else_args: Vec::new(),
            elifs: vec![MirElif {
                cond_args: Vec::new(),
                then_args: Vec::new(),
                cond: block(
                    1,
                    MirTerm::ElifCond {
                        cond: condition,
                        values: Vec::new(),
                    },
                ),
                then: block(2, MirTerm::Yield(Vec::new())),
            }],
            orelse: boxed(3, MirTerm::Yield(Vec::new())),
        },
        MirInstr::Loop {
            label: Some(LoopLabel(0)),
            operands: Vec::new(),
            args: Vec::new(),
            results: Vec::new(),
            body: boxed(
                4,
                MirTerm::Break {
                    label: Some(LoopLabel(0)),
                    values: Vec::new(),
                },
            ),
        },
        MirInstr::ComptimeIf {
            results: Vec::new(),
            values: vec![Const::Bool(true)],
            arms: vec![block(5, MirTerm::ComptimeYield(Vec::new()))],
            orelse: boxed(6, MirTerm::ComptimeYield(Vec::new())),
        },
        MirInstr::ComptimeFor {
            binder: test_binder("i"),
            source: mojito_checked::checked::ComptimeSequence {
                initial: int_parameter("$test:it", 0, "it"),
                has_next: int_parameter("$test:has", 0, "has"),
                next_iter: int_parameter("$test:next", 0, "next"),
                next_value: int_parameter("$test:value", 0, "value"),
            },
            operands: Vec::new(),
            args: Vec::new(),
            results: Vec::new(),
            body: boxed(7, MirTerm::ComptimeContinue(Vec::new())),
            orelse: boxed(8, MirTerm::Unreachable),
        },
        MirInstr::Match {
            results: Vec::new(),
            else_args: Vec::new(),
            cases: vec![MirCase {
                args: Vec::new(),
                body: block(9, MirTerm::MatchComplete(Vec::new())),
            }],
            orelse: boxed(10, MirTerm::Yield(Vec::new())),
        },
        MirInstr::Try {
            label: TryLabel(0),
            results: Vec::new(),
            body: boxed(11, MirTerm::TryYield(Vec::new())),
            handlers: vec![MirHandler {
                error: None,
                args: Vec::new(),
                block: *boxed(12, MirTerm::TryYield(Vec::new())),
            }],
            else_args: Vec::new(),
            orelse: Some(boxed(13, MirTerm::TryYield(Vec::new()))),
            finally: None,
        },
    ];
    instrs.extend(call(14));
    let types = (0..CALLS)
        .map(|_| Ty::int())
        .chain((0..CALLS).map(|_| Ty::none()))
        .chain([Ty::bool()])
        .collect();
    let mut main = function_with(types, instrs);
    main.n_vars = CALLS as usize;
    main.var_names = (0..CALLS).map(|var| format!("v{var}")).collect();
    main.var_tys = (0..CALLS).map(|var| (var, Ty::int())).collect();
    let mut program = program_with(vec![("main".into(), main)]);
    program.declarations.functions.push(inc_declaration());
    let places: Vec<String> = (0..CALLS)
        .map(|var| positional_places(&[Some(MirPlace::root(var, Some(Ty::int())))]))
        .collect();
    let text = legacy_text(&program, 191, &places);
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let (_, main) = &parsed.program.functions[0];
    assert_eq!(
        main.n_regs,
        2 * CALLS + 1,
        "no operand needed a fresh address"
    );
    let mut seen = Vec::new();
    addressed(&main.body, &mut seen);
    seen.sort_unstable();
    assert_eq!(seen, (0..CALLS).collect::<Vec<_>>());
}

/// A function whose call-shaped instructions outnumber the operand place
/// tables the reader kept cannot pair them, and is rejected rather than
/// upgraded off-pair.
#[test]
fn unpaired_legacy_operand_places_are_rejected() {
    let mut main = function_with(
        vec![Ty::int(), Ty::none()],
        vec![MirInstr::Call {
            dest: Reg(1),
            func: FuncRef(SymbolRef::new("inc")),
            raises: None,
            args: vec![Reg(0)],
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            receiver: None,
            instantiated_args: Vec::new(),
            spread: None,
            result: None,
        }],
    );
    main.n_vars = 1;
    main.var_names = vec!["i".into()];
    main.var_tys.insert(0, Ty::int());
    let program = program_with(vec![("main".into(), main)]);
    let text = legacy_text(
        &program,
        191,
        &[positional_places(&[Some(MirPlace::root(
            0,
            Some(Ty::int()),
        ))])],
    );
    let mut parser = Parser::new(&text);
    parser.header();
    let artifact = parser.value().expect("artifact record");
    let mut decoder = Decoder::new(false, 191);
    let fields = decoder.record(&artifact, "artifact").expect("artifact");
    let functions = decoder.field(fields, "functions").expect("functions");
    let value = &decoder.list(functions).expect("function list")[0];
    let function = decoder.function(value, &[]).expect("decoded function");
    assert!(decoder.diagnostics.is_empty(), "{:?}", decoder.diagnostics);
    let paired = decoder.paired_legacy_calls(value, &function);
    assert_eq!(paired.len(), 1);
    assert!(decoder.diagnostics.is_empty(), "{:?}", decoder.diagnostics);
    decoder.function(value, &[]).expect("decoded function");
    decoder.legacy_calls.push(LegacyCallPlaces::default());
    decoder.paired_legacy_calls(value, &function);
    assert!(
        decoder.diagnostics.iter().any(|diagnostic| diagnostic
            .message
            .contains("1 call-shaped instructions but 2 operand place tables")),
        "{:?}",
        decoder.diagnostics
    );
}

/// An artifact before MIR 1.225 whose closure storage holds a field the
/// `ref` type tag types, before 1.214 with that field's origin parameter
/// undeclared, is rejected: 1.241 removed the `ref` field, which an older
/// artifact has no value-field reading of, so it must be re-emitted.
#[test]
fn an_artifact_older_than_1_225_with_a_ref_tagged_field_is_rejected() {
    let owner = "f$g$__storage";
    let binder = ParamDecl::Type {
        id: ParamId::new(owner, 0),
        name: "T".into(),
        bounds: Vec::new(),
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    };
    let field: Ty = TyKind::Ref(mojito_types::origin::RefTy {
        referent: Ty::int(),
        origin: Origin::Param(OriginParamId(1)),
        mutability: mojito_types::origin::Mutability::Mutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    })
    .into();
    let mut program = program_with(Vec::new());
    program.declarations.structs.push(MirStructDeclaration {
        name: owner.into(),
        module: String::new(),
        fields: vec![("x".into(), field)],
        param_decls: vec![binder],
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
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
    });
    for minor in [213, 214] {
        let text = legacy_text(&program, minor, &[]);
        let Err(report) = artifact(text.as_bytes(), "unit.mir".to_string()) else {
            panic!("a 1.{minor} artifact with a `ref`-tagged field parsed");
        };
        assert!(
            report.diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("declares `ref` field(s) `x`, which MIR 1.241 removed")),
            "1.{minor}: {report:?}"
        );
    }
}

/// A struct with two `!lit.ref`-typed value fields, written with the same
/// reference type.
fn ref_field_program() -> MirProgram {
    let reference = RefTy {
        referent: Ty::int(),
        origin: Origin::Static,
        mutability: Mutability::Immutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    };
    let holder = MirStructDeclaration {
        name: "Holder".into(),
        module: String::new(),
        fields: vec![
            ("view".into(), TyKind::Ref(reference.clone()).into()),
            ("value".into(), Ty::lit_ref(reference)),
        ],
        param_decls: Vec::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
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
    };
    let mut program = program_with(vec![("main".into(), function_with(Vec::new(), Vec::new()))]);
    program.declarations.structs.push(holder);
    program
}

#[test]
fn a_struct_s_reference_typed_fields_are_value_fields() {
    let program = ref_field_program();
    let text = write::program(&program);
    assert!(!text.contains("ref_fields"), "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let holder = parsed
        .program
        .declarations
        .structure("Holder")
        .expect("Holder");
    assert_eq!(holder.fields, program.declarations.structs[0].fields);
    assert_reprints(&program);
}

/// `ref_field_program`'s text at schema `minor`, with `edit` applied.
fn ref_field_text(minor: u16, edit: impl Fn(String) -> String) -> String {
    edit(write::program(&ref_field_program()).replacen(
        &format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR),
        &format!("mojito-mir 1.{minor}"),
        1,
    ))
}

fn rejection(text: &str) -> String {
    match artifact(text.as_bytes(), "unit.mir".to_string()) {
        Ok(_) => panic!("the artifact parsed:\n{text}"),
        Err(diagnostics) => format!("{diagnostics:?}"),
    }
}

#[test]
fn a_1_240_struct_declaring_a_ref_field_is_rejected() {
    let text = ref_field_text(240, |text| {
        text.replacen("param_decls:", "ref_fields: [view], param_decls:", 1)
    });
    let rejected = rejection(&text);
    assert!(
        rejected.contains("struct `Holder` declares `ref` field(s) `view`"),
        "{rejected}"
    );
}

#[test]
fn a_1_241_struct_spelling_ref_fields_is_rejected() {
    let text = ref_field_text(241, |text| {
        text.replacen("param_decls:", "ref_fields: [view], param_decls:", 1)
    });
    let rejected = rejection(&text);
    assert!(rejected.contains("ref_fields"), "{rejected}");
}

/// A `call` of `g` over one `Int` operand, written with a `conventions`
/// list, which MIR 1.196 to 1.241 recorded and 1.242 removed: a call's
/// conventions are its callee's declaration's.
fn call_with_conventions_text(minor: Option<u16>) -> String {
    let program = program_with(vec![(
        "f".into(),
        function_with(
            vec![Ty::int(), Ty::none()],
            vec![MirInstr::Call {
                dest: Reg(1),
                func: FuncRef(SymbolRef::new("g")),
                raises: None,
                args: vec![Reg(0)],
                capture_accesses: Vec::new(),
                param_arg_regs: Vec::new(),
                receiver: None,
                instantiated_args: Vec::new(),
                spread: None,
                result: None,
            }],
        ),
    )]);
    let text = match minor {
        Some(minor) => legacy_text(&program, minor, &[String::new()]),
        None => write::program(&program),
    };
    assert!(!text.contains("conventions"), "{text}");
    text.replacen(
        "call { ",
        "call { conventions: [argument_convention { source: positional(0), convention: \
         present(ref), by_address: true, writes: true }], ",
        1,
    )
}

#[test]
fn an_older_call_recording_conventions_is_read_without_them() {
    let text = call_with_conventions_text(Some(241));
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("artifact reads");
    let [MirInstr::Call { args, .. }] = &parsed.program.functions[0].1.body.instructions()[..]
    else {
        panic!("one call");
    };
    assert_eq!(args, &[Reg(0)]);
}

#[test]
fn a_1_242_call_spelling_conventions_is_rejected() {
    let rejected = rejection(&call_with_conventions_text(None));
    assert!(
        rejected.contains("call records `conventions`, which MIR 1.242 removed"),
        "{rejected}"
    );
}

/// The call of [`call_with_conventions_text`], written at `minor` (the
/// current one when `None`) with the call field `kwargs: {kwargs}`, which
/// MIR 1.243 removed: a call passes its operands in its callee's layout.
fn call_with_kwargs_text(minor: Option<u16>, kwargs: &str) -> String {
    let program = program_with(vec![(
        "f".into(),
        function_with(
            vec![Ty::int(), Ty::none()],
            vec![MirInstr::Call {
                dest: Reg(1),
                func: FuncRef(SymbolRef::new("g")),
                raises: None,
                args: vec![Reg(0)],
                capture_accesses: Vec::new(),
                param_arg_regs: Vec::new(),
                receiver: None,
                instantiated_args: Vec::new(),
                spread: None,
                result: None,
            }],
        ),
    )]);
    let text = match minor {
        Some(minor) => legacy_text(&program, minor, &[String::new()]),
        None => write::program(&program),
    };
    assert!(
        !text.contains("kwargs") && text.contains("args: [%r0], "),
        "{text}"
    );
    text.replacen(
        "args: [%r0], ",
        &format!("args: [%r0], kwargs: {kwargs}, "),
        1,
    )
}

#[test]
fn an_older_call_with_empty_kwargs_is_read() {
    let text = call_with_kwargs_text(Some(242), "[]");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("artifact reads");
    let [MirInstr::Call { args, .. }] = &parsed.program.functions[0].1.body.instructions()[..]
    else {
        panic!("one call");
    };
    assert_eq!(args, &[Reg(0)]);
}

#[test]
fn an_older_call_passing_a_keyword_is_rejected() {
    let rejected = rejection(&call_with_kwargs_text(
        Some(242),
        "[keyword { name: b, value: %r0 }]",
    ));
    assert!(
        rejected.contains("an older call passes keyword operands (b)"),
        "{rejected}"
    );
}

#[test]
fn a_1_243_call_spelling_kwargs_is_rejected() {
    let rejected = rejection(&call_with_kwargs_text(None, "[]"));
    assert!(
        rejected.contains("call records `kwargs`, which MIR 1.243 removed"),
        "{rejected}"
    );
}

/// A store `s[i] = v` of the setter `S.__setitem__(i, v)`, written at
/// `minor` (the current one when `None`) with `fields` after its index
/// operands; its contract binds the value by `value_source`.
fn store_with_fields_text(
    minor: Option<u16>,
    value_source: CheckedCallArgumentSource,
    fields: &str,
) -> String {
    let argument = |source| CheckedCallArgument {
        source,
        parameter_ty: Ty::int(),
        requires_place: false,
        convention: None,
        by_address: false,
    };
    let call = MirSubscriptCall {
        target: SymbolRef::new("S.__setitem__"),
        raises: None,
        result_ty: Ty::none(),
        receiver_requires_place: false,
        receiver_convention: None,
        arguments: vec![
            argument(CheckedCallArgumentSource::Positional(0)),
            argument(value_source),
        ],
        capture_accesses: Vec::new(),
        reference_result: None,
        param_arg_regs: Vec::new(),
        param_decls: Vec::new(),
        instantiated_args: Vec::new(),
        refined_bound: None,
    };
    let program = program_with(vec![(
        "f".into(),
        function_with(
            vec![Ty::int(), Ty::int(), Ty::int()],
            vec![MirInstr::MultiSet {
                receiver: Reg(0),
                args: vec![MirSubscriptArg::Index(Reg(1))],
                value: Reg(2),
                call: Box::new(call),
                value_slot: None,
            }],
        ),
    )]);
    let text = match minor {
        Some(minor) => legacy_text(&program, minor, &[String::new()]),
        None => write::program(&program),
    };
    assert!(text.contains("args: [index(%r1)], "), "{text}");
    text.replacen(
        "args: [index(%r1)], ",
        &format!("args: [index(%r1)], {fields}"),
        1,
    )
}

#[test]
fn an_older_store_passes_its_value_after_its_indexes() {
    let text = store_with_fields_text(
        Some(243),
        CheckedCallArgumentSource::Keyword(0),
        "kwargs: [], value_keyword: \"v\", ",
    );
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("artifact reads");
    let [MirInstr::MultiSet { call, .. }] = &parsed.program.functions[0].1.body.instructions()[..]
    else {
        panic!("one store");
    };
    assert_eq!(
        call.arguments[1].source,
        CheckedCallArgumentSource::Positional(1)
    );
}

#[test]
fn an_older_subscript_passing_a_keyword_index_is_rejected() {
    let rejected = rejection(&store_with_fields_text(
        Some(243),
        CheckedCallArgumentSource::Keyword(1),
        "kwargs: [keyword { name: k, value: index(%r1) }], value_keyword: \"v\", ",
    ));
    assert!(
        rejected.contains("an older subscript passes keyword indexes"),
        "{rejected}"
    );
}

#[test]
fn a_1_244_subscript_spelling_kwargs_is_rejected() {
    let rejected = rejection(&store_with_fields_text(
        None,
        CheckedCallArgumentSource::Positional(1),
        "kwargs: [], ",
    ));
    assert!(
        rejected.contains("subscript records `kwargs`, which MIR 1.244 removed"),
        "{rejected}"
    );
}

#[test]
fn struct_provided_defaults_round_trip() {
    let mut program = ref_field_program();
    program.declarations.structs[0].provided_defaults =
        vec![("write_to".into(), 1), ("__ne__".into(), 1)];
    let text = write::program(&program);
    assert!(
        text.contains("provided_defaults: [provided_default { name: write_to, arity: 1 }"),
        "{text}"
    );
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let holder = parsed
        .program
        .declarations
        .structure("Holder")
        .expect("Holder");
    assert_eq!(
        holder.provided_defaults,
        vec![("write_to".to_string(), 1), ("__ne__".to_string(), 1)]
    );
    assert_reprints(&program);
}

#[test]
fn a_pre_1_225_ref_tagged_struct_field_is_rejected() {
    let text = ref_field_text(224, |text| {
        text.replace("name: value, type: ref {", "name: value, type: lit_ref {")
    });
    let rejected = rejection(&text);
    assert!(
        rejected.contains("struct `Holder` declares `ref` field(s) `view`"),
        "{rejected}"
    );
}

/// Before schema 1.224 a slot bound a reference exactly when its type was
/// written with the `ref` tag: a `lit_ref`-tagged slot of the same
/// reference type binds nothing.
#[test]
fn a_pre_1_224_function_binds_only_its_ref_tagged_slots() {
    let reference: Ty = TyKind::Ref(RefTy {
        referent: Ty::int(),
        origin: Origin::Static,
        mutability: Mutability::Immutable,
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
    })
    .into();
    let mut function = function_with(Vec::new(), Vec::new());
    function.n_vars = 2;
    function.var_names = vec!["bound".into(), "value".into()];
    function.var_tys = HashMap::from([(0, reference.clone()), (1, reference)]);
    function.ref_bindings = std::collections::BTreeSet::from([0]);
    let program = program_with(vec![("main".into(), function)]);
    let text = write::program(&program);
    assert!(text.contains("ref_bindings: [$v0]"), "{text}");
    let legacy = text
        .replacen(
            &format!("mojito-mir 1.{}", crate::mir::text::VERSION_MINOR),
            "mojito-mir 1.223",
            1,
        )
        .replace("    ref_bindings: [$v0],\n", "")
        .replace("var: $v1, type: ref {", "var: $v1, type: lit_ref {");
    assert!(legacy.contains("type: lit_ref {"), "{legacy}");
    let parsed = artifact(legacy.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let (_, read) = &parsed.program.functions[0];
    assert_eq!(read.ref_bindings, std::collections::BTreeSet::from([0]));
}

/// A value argument keeping a declared type its value does not spell is
/// written as its typed `param_constant` and read back with that type.
#[test]
fn value_argument_declared_types_round_trip() {
    let declared = MetaTy::value(TyKind::AnyTrait(vec!["AnyType".to_string()]).into());
    let typed = ParamContext::detached()
        .constant_typed(
            CtValue::Trait(vec!["Writable".to_string()]),
            declared.clone(),
        )
        .expect("a closed trait is a constant");
    let pack = Ty::new(TyKind::Struct(
        SymbolRef::new("Pack"),
        vec![mojito_types::types::TyArg::expr(typed)],
    ));
    let program = program_with(vec![("main".into(), function_with(vec![pack], Vec::new()))]);
    let text = write::program(&program);
    assert!(text.contains("value_arg(ct_expr(param_constant {"));
    assert_reprints(&program);
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let meta = match parsed.program.functions[0]
        .1
        .reg_types
        .get(&0)
        .map(Ty::kind)
    {
        Some(TyKind::Struct(_, arguments)) => {
            arguments[0].as_expr().map(|expr| expr.meta().clone())
        }
        _ => None,
    };
    assert_eq!(meta, Some(declared));
}

/// A selection typed by its list's trait (`MetaTy::Trait`) writes its
/// `meta_trait` type beside the elements and index, and reads back as the
/// same selection; a plain selection writes none.
#[test]
fn trait_typed_selection_round_trips() {
    let context = ParamContext::detached();
    let any_type = MetaTy::Trait(TyKind::Trait(vec!["AnyType".into()]).into());
    let i = int_parameter("f", 1, "i");
    let selected = context
        .select_as(vec![Ty::bool(), Ty::int()], &i, &any_type)
        .expect("selection builds");
    let ty = Ty::new(TyKind::Dependent(DependentType::Parameter(selected)));
    let program = program_with(vec![(
        "main".into(),
        function_with(vec![ty.clone()], Vec::new()),
    )]);
    assert_reprints(&program);
    let text = write::program(&program);
    assert!(text.contains("meta_trait(trait_type([AnyType]))"), "{text}");
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert_eq!(parsed.program.functions[0].1.reg_types[&0], ty);
}

/// An op's location prints after its fields, a fieldless op's and a
/// resultless op's alike, and reads back with the op, as every MLIR op
/// carries one.
#[test]
fn an_op_location_round_trips_through_text() {
    let file = mojito_common::token::SourceSpan::new(Some("/lib/f.mojo".into()), (4, 19));
    let mut function = function_with(
        vec![Ty::int()],
        vec![
            MirInstr::Const {
                dest: Reg(0),
                k: Const::Int(0),
            },
            MirInstr::Atomic {
                dest: None,
                op: mojito_types::mlir::AtomicOp::Fence,
                reference: None,
                operands: Vec::new(),
                ordering: Const::Value(mojito_types::ct::CtValue::MlirAttr(
                    "#pop.atomic_ordering<acq_rel>".into(),
                )),
                failure_ordering: None,
                syncscope: None,
            },
        ],
    );
    function.body.instrs[1].loc = Some(MirLoc::from(file.clone()));
    let program = program_with(vec![("main".into(), function)]);
    let text = write::program(&program);
    assert!(
        text.contains("syncscope: absent, loc: loc { file: file0, start: 4, end: 19 } }"),
        "{text}"
    );
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    let instrs = &parsed.program.functions[0].1.body.instrs;
    assert_eq!(instrs[0].loc, None);
    assert_eq!(instrs[1].loc, Some(MirLoc::from(file)));
    assert_eq!(write::program(&parsed.program), text);
}

/// An inlined op's location, its own span inside the frames of the calls
/// it was inlined at, prints as nested `callsite` records, MLIR's
/// `callsite(callee at caller)`, and reads back whole.
#[test]
fn a_callsite_location_round_trips_through_text() {
    let span =
        |start, end| mojito_common::token::SourceSpan::new(Some("f.mojo".into()), (start, end));
    let mut function = function_with(
        vec![Ty::int()],
        vec![MirInstr::Const {
            dest: Reg(0),
            k: Const::Int(0),
        }],
    );
    let inner = MirLoc::from(span(4, 9));
    let loc = inner
        .inlined("inner", &MirLoc::from(span(20, 28)))
        .inlined("outer", &MirLoc::from(span(40, 48)));
    assert_eq!(loc.outermost(), &span(40, 48));
    function.body.instrs[0].loc = Some(loc.clone());
    let program = program_with(vec![("main".into(), function)]);
    let text = write::program(&program);
    assert!(
        text.contains(
            "loc: callsite { callee: \"inner\", loc: loc { file: file0, start: 4, end: 9 }, \
             caller: callsite { callee: \"outer\", loc: loc { file: file0, start: 20, end: 28 }, \
             caller: loc { file: file0, start: 40, end: 48 } } } }"
        ),
        "{text}"
    );
    let parsed = artifact(text.as_bytes(), "unit.mir".to_string()).expect("parse artifact");
    assert_eq!(parsed.program.functions[0].1.body.instrs[0].loc, Some(loc));
    assert_eq!(write::program(&parsed.program), text);
}

/// An op's location naming a file the artifact's table lacks is refused.
#[test]
fn an_op_location_names_a_file_of_the_table() {
    let program = program_with(vec![(
        "main".into(),
        function_with(
            vec![Ty::int()],
            vec![MirInstr::Const {
                dest: Reg(0),
                k: Const::Int(0),
            }],
        ),
    )]);
    let text = write::program(&program).replacen(
        "const { dest: %r0, value: int(0) }",
        "const { dest: %r0, value: int(0), loc: loc { file: file9, start: 0, end: 1 } }",
        1,
    );
    let error =
        artifact(text.as_bytes(), "unit.mir".to_string()).expect_err("an unknown file is refused");
    assert!(
        error
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("unknown file9")),
        "{error:?}"
    );
}
