use super::*;
use std::collections::BTreeSet;
use std::hash::Hasher;

use mojito_ast::ast::{Dtype, InfixOp};
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_types::ct::{CtLane, CtValue, FuncSymbolRef, GeneratorValue, KgenTarget};
use mojito_types::origin::Origin;
use mojito_types::param_expr::ParamContext;
use mojito_types::types::{GENERATOR_BINDER_OWNER, OriginKind, ParamDecl, Ty, TyArg, TyKind};
use pliron::attribute::AttrObj;
use pliron::irbuild::decontext::{CloneIntoContext, StableHash};
use pliron::parsable::{Parsable, parse_from_str};
use pliron::printable::Printable;
use pliron::utils::table::FxHasher;

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

/// Every [`ParamKind`]'s name; a new kind fails to compile here until a
/// sample covers it.
fn kind_name(kind: &ParamKind) -> &'static str {
    match kind {
        ParamKind::Constant(_) => "Constant",
        ParamKind::DeclRef(_) => "DeclRef",
        ParamKind::IndexRef { .. } => "IndexRef",
        ParamKind::Op { .. } => "Op",
        ParamKind::Identical(..) => "Identical",
        ParamKind::Conforms { .. } => "Conforms",
        ParamKind::Trivial { .. } => "Trivial",
        ParamKind::TypeShape(_) => "TypeShape",
        ParamKind::Origin(_) => "Origin",
        ParamKind::Select { .. } => "Select",
        ParamKind::ListGet { .. } => "ListGet",
        ParamKind::Field { .. } => "Field",
        ParamKind::Reflect { .. } => "Reflect",
        ParamKind::TypeMember { .. } => "TypeMember",
        ParamKind::PackQuery { .. } => "PackQuery",
        ParamKind::Apply { .. } => "Apply",
        ParamKind::ListTabulate { .. } => "ListTabulate",
        ParamKind::ListConcat { .. } => "ListConcat",
        ParamKind::ListLiteral { .. } => "ListLiteral",
        ParamKind::BindParams { .. } => "BindParams",
        ParamKind::StructValue { .. } => "StructValue",
        ParamKind::Unsolved => "Unsolved",
        ParamKind::Hole { .. } => "Hole",
    }
}

const KINDS: usize = 23;

/// Every [`CtValue`] form's name, as [`kind_name`] for kinds.
fn form_name(value: &CtValue) -> &'static str {
    match value {
        CtValue::Int(_) => "Int",
        CtValue::UInt(_) => "UInt",
        CtValue::Index(_) => "Index",
        CtValue::Float(_) => "Float",
        CtValue::IntLiteral(_) => "IntLiteral",
        CtValue::FloatLiteral(_) => "FloatLiteral",
        CtValue::Bool(_) => "Bool",
        CtValue::None => "None",
        CtValue::Str(_) => "Str",
        CtValue::Tuple(_) => "Tuple",
        CtValue::List(_) => "List",
        CtValue::Dict { .. } => "Dict",
        CtValue::Set { .. } => "Set",
        CtValue::Dtype(_) => "Dtype",
        CtValue::Simd { .. } => "Simd",
        CtValue::Struct { .. } => "Struct",
        CtValue::Variant { .. } => "Variant",
        CtValue::Pointer { .. } => "Pointer",
        CtValue::StoreToMem(_) => "StoreToMem",
        CtValue::Type(_) => "Type",
        CtValue::Trait(_) => "Trait",
        CtValue::KgenString(_) => "KgenString",
        CtValue::PopIntLiteral(_) => "PopIntLiteral",
        CtValue::PopFloatLiteral(_) => "PopFloatLiteral",
        CtValue::MlirAttr(_) => "MlirAttr",
        CtValue::KgenTarget(_) => "KgenTarget",
        CtValue::PopArray { .. } => "PopArray",
        CtValue::Generator(_) => "Generator",
        CtValue::FuncSymbol(_) => "FuncSymbol",
        CtValue::RemovedArg => "RemovedArg",
    }
}

const FORMS: usize = 30;

fn struct_ty(name: &str) -> Ty {
    TyKind::Struct(SymbolRef::new(name), Vec::new()).into()
}

fn int_decl(owner: &str, slot: usize, name: &str) -> ParamDecl {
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

/// One value of every constant form, nested forms included.
fn values(params: &ParamContext, n: &ParamExpr) -> Vec<CtValue> {
    let big = IntLiteral::parse_radix("-123456789012345678901234567890", 10).expect("digits");
    let third = FloatLiteral::parse_exact("1/3").expect("a rational");
    let negative_zero = FloatLiteral::parse_exact("-0.0").expect("negative zero");
    let x = params.decl_ref(ParamId::new(GENERATOR_BINDER_OWNER, 0), "x", MetaTy::int());
    let twice = params
        .infix(
            InfixOp::Mul,
            &x,
            &params.constant(CtValue::Int(2)).expect("constant"),
        )
        .expect("a product");
    vec![
        CtValue::Int(-3),
        CtValue::UInt(u64::MAX),
        CtValue::Index(4),
        CtValue::Float(1.5f64.to_bits()),
        CtValue::IntLiteral(big.clone()),
        CtValue::FloatLiteral(third),
        CtValue::Bool(true),
        CtValue::None,
        CtValue::Str("q\"\\\n\0é\u{301}".to_string()),
        CtValue::Tuple(vec![CtValue::Int(1), CtValue::Bool(false)]),
        CtValue::List(vec![CtValue::Int(1), CtValue::Int(2)]),
        CtValue::Dict {
            spelling: None,
            entries: vec![(CtValue::Str("a".to_string()), CtValue::Int(1))],
        },
        CtValue::Dict {
            spelling: Some(struct_ty("Dict")),
            entries: Vec::new(),
        },
        CtValue::Set {
            spelling: Some(struct_ty("Set")),
            elements: vec![CtValue::Int(1)],
        },
        CtValue::Set {
            spelling: None,
            elements: Vec::new(),
        },
        CtValue::Dtype(Dtype::UInt1),
        CtValue::Simd {
            dtype: Dtype::Int128,
            lanes: vec![CtLane::Int(i128::MIN), CtLane::Int(-1)],
        },
        CtValue::Simd {
            dtype: Dtype::Float32,
            lanes: vec![CtLane::Float(0.5f64.to_bits()), CtLane::Bool(true)],
        },
        CtValue::Struct {
            name: SymbolRef::new("L"),
            fields: vec![("v".to_string(), CtValue::Dtype(Dtype::Float8E4M3Fn))],
        },
        CtValue::Variant {
            alternatives: vec![Ty::int(), Ty::bool()],
            index: 1,
            payload: Some(Box::new(CtValue::Bool(true))),
        },
        CtValue::Variant {
            alternatives: vec![Ty::int()],
            index: 0,
            payload: None,
        },
        CtValue::Pointer {
            memory: Some(vec![Some(CtValue::Int(1)), None]),
            offset: -1,
        },
        CtValue::Pointer {
            memory: None,
            offset: 0,
        },
        CtValue::StoreToMem(Box::new(CtValue::List(vec![CtValue::Int(5)]))),
        CtValue::Type(Ty::int()),
        CtValue::Trait(vec!["Copyable".to_string(), "Movable".to_string()]),
        CtValue::KgenString("Some".to_string()),
        CtValue::PopIntLiteral(big),
        CtValue::PopFloatLiteral(negative_zero),
        CtValue::MlirAttr("#pop.fmf<fast>".to_string()),
        CtValue::KgenTarget(Box::new(KgenTarget {
            triple: "x86_64-unknown-linux-gnu".to_string(),
            stdlib_plugin: "default".to_string(),
            arch: "x86-64".to_string(),
            features: "+avx,-sse4a".to_string(),
            data_layout: "e-m:e-i64:64".to_string(),
            index_bit_width: 64,
            simd_bit_width: 256,
        })),
        CtValue::PopArray {
            element: Ty::int(),
            elements: vec![CtValue::Index(3), CtValue::Index(2)],
        },
        CtValue::Generator(Box::new(GeneratorValue {
            params: vec![int_decl(GENERATOR_BINDER_OWNER, 0, "x")],
            body: twice,
        })),
        // Over its declaration's binders, which `Ty::generator` would re-own.
        CtValue::Generator(Box::new(GeneratorValue {
            params: vec![int_decl("Twice", 0, "y")],
            body: params.decl_ref(ParamId::new("Twice", 0), "y", MetaTy::int()),
        })),
        CtValue::FuncSymbol(FuncSymbolRef {
            symbol: SymbolRef::new("twice"),
            arguments: vec![
                TyArg::Ty(Ty::int()),
                TyArg::Val(n.clone()),
                TyArg::Origin(Origin::Static, OriginKind::Set),
            ],
        }),
        CtValue::RemovedArg,
    ]
}

/// At least one node of every kind and every constant form, children
/// built by the canonical constructors over symbolic binders so nothing
/// folds. A kind whose constructor needs more setup than the node's shape
/// (a generator-typed binder, a pack's element list) is built raw.
fn samples(params: &ParamContext) -> Vec<ParamExpr> {
    let n = params.register(ParamId::new("f", 0), "n", MetaTy::int());
    let renamed = params.decl_ref(ParamId::new("f", 0), "m", MetaTy::int());
    let k = params.register(ParamId::new("f", 1), "k", MetaTy::int());
    let t = params.register(ParamId::new("f", 2), "T", MetaTy::Type);
    let pack = params.register(
        ParamId::new("f", 3),
        "Ts",
        MetaTy::ParamList(Box::new(MetaTy::Type)),
    );
    let values_pack = params.register(
        ParamId::new("f", 4),
        "vs",
        MetaTy::ParamList(Box::new(MetaTy::int())),
    );
    let point = MetaTy::value(struct_ty("L"));
    let s = params.register(ParamId::new("f", 5), "s", point.clone());
    let one = params.constant(CtValue::Int(1)).expect("constant");
    let zero = params.constant(CtValue::Int(0)).expect("constant");
    let sum = params.infix(InfixOp::Add, &n, &one).expect("a sum");
    let built = |result: std::result::Result<ParamExpr, _>| -> ParamExpr {
        result.unwrap_or_else(|error| panic!("a sample builds: {error}"))
    };
    let shape: Ty = TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::Val(sum.clone())]).into();
    let spelling = params.apply("L.__init__$2", &[n.clone(), zero], point);
    let mut samples = vec![
        n.clone(),
        renamed,
        params.index_ref(0, 1, MetaTy::int()),
        sum.clone(),
        built(params.infix(InfixOp::FloorDiv, &n, &k)),
        params.identical(&n, &k),
        built(params.conforms(&t, "Copyable")),
        built(params.trivial(TrivialLifecycle::Copyable, &t)),
        params.type_shape(shape),
        params.origin(Origin::Static, Ty::int()),
        built(params.select(vec![Ty::int(), Ty::bool()], &n)),
        params.decode(
            MetaTy::Type,
            ParamKind::ListGet {
                list: pack.clone(),
                index: n.clone(),
            },
        ),
        built(params.field(&s, "v", MetaTy::int())),
        params.reflect_query(&t, ReflectQuery::FieldCount),
        params.reflect_query(&t, ReflectQuery::FieldIndex("x".to_string())),
        params.reflect_query(
            &t,
            ReflectQuery::TypeName(TypeNameForm::Name {
                qualified_builtins: true,
            }),
        ),
        params.type_member(&t, "K", std::slice::from_ref(&n), MetaTy::int()),
        params.pack_query(&pack, PackQuery::Length),
        params.pack_query(&pack, PackQuery::Conforms("Copyable".to_string())),
        params.pack_query(
            &pack,
            PackQuery::Predicate {
                predicate: PackPredicateRef::Trivial(TrivialLifecycle::Movable),
                all: true,
            },
        ),
        params.pack_query(&pack, PackQuery::Contains(t.clone())),
        params.pack_query(&pack, PackQuery::IndexOf(t.clone())),
        params.apply("f", &[n.clone(), sum], MetaTy::int()),
        params.decode(
            MetaTy::ParamList(Box::new(MetaTy::int())),
            ParamKind::ListTabulate {
                count: n.clone(),
                element: params.index_ref(0, 0, MetaTy::int()),
            },
        ),
        params.decode(
            MetaTy::ParamList(Box::new(MetaTy::int())),
            ParamKind::ListConcat {
                lists: vec![values_pack.clone(), values_pack],
            },
        ),
        params.value_list(&[n.clone(), one]),
        params.decode(
            MetaTy::int(),
            ParamKind::BindParams {
                generator: params.decl_ref(ParamId::new("g", 0), "G", MetaTy::int()),
                args: vec![Some(n.clone()), None],
            },
        ),
        params.struct_value(&[("v".to_string(), n.clone())], &spelling),
        params.unsolved(MetaTy::bool()),
        params.hole(HoleKind::Unknown, MetaTy::int()),
        params.decode(
            MetaTy::Dict(vec![(MetaTy::int(), MetaTy::Tuple(vec![MetaTy::Type]))]),
            ParamKind::Unsolved,
        ),
        params.decode(
            MetaTy::Set(vec![MetaTy::List(vec![MetaTy::bool()])]),
            ParamKind::Unsolved,
        ),
    ];
    samples.extend(
        values(params, &n)
            .into_iter()
            .map(|value| params.decode(MetaTy::of_value(&value), ParamKind::Constant(value))),
    );
    samples
}

fn round_trip(ctx: &Context, expr: &ParamExpr) -> ParamExpr {
    let attr = import_param(ctx, expr).unwrap_or_else(|error| panic!("imports `{expr}`: {error}"));
    export_param(ctx, &ExportContext::default(), &attr)
        .unwrap_or_else(|error| panic!("exports `{expr}`: {error}"))
}

fn assert_same(exported: &ParamExpr, expr: &ParamExpr) {
    assert_eq!(exported, expr);
    assert_eq!(exported.to_string(), expr.to_string());
    assert_eq!(
        postcard::to_stdvec(exported).ok(),
        postcard::to_stdvec(expr).ok(),
        "`{expr}` encodes alike"
    );
}

fn stable_hash(ctx: &Context, attr: &AttrObj) -> u64 {
    let mut state = FxHasher::default();
    attr.stable_hash(ctx, &mut state);
    state.finish()
}

#[test]
fn every_kind_round_trips() {
    let params = ParamContext::new();
    let samples = samples(&params);
    let kinds: BTreeSet<_> = samples.iter().map(|expr| kind_name(expr.kind())).collect();
    assert_eq!(kinds.len(), KINDS, "kinds covered: {kinds:?}");
    let forms: BTreeSet<_> = samples
        .iter()
        .filter_map(|expr| expr.as_constant().map(form_name))
        .collect();
    assert_eq!(forms.len(), FORMS, "forms covered: {forms:?}");
    let ctx = context();
    for expr in &samples {
        assert_same(&round_trip(&ctx, expr), expr);
    }
}

/// Equal and identically spelled expressions share one key, across
/// `ParamContext`s. Identity is deliberately finer than `ParamExpr`
/// equality: two struct values equal by their fields but spelled by two
/// constructions keep two keys, so each exports as it was spelled.
#[test]
fn equal_expressions_share_one_key() {
    let ctx = context();
    let sum = |params: &ParamContext, addend: i64| {
        let n = params.register(ParamId::new("f", 0), "n", MetaTy::int());
        let addend = params.constant(CtValue::Int(addend)).expect("constant");
        params.infix(InfixOp::Add, &n, &addend).expect("a sum")
    };
    let first = import_param(&ctx, &sum(&ParamContext::new(), 1)).expect("imports");
    let second = import_param(&ctx, &sum(&ParamContext::new(), 1)).expect("imports");
    let other = import_param(&ctx, &sum(&ParamContext::new(), 2)).expect("imports");
    assert_eq!(first, second);
    assert_ne!(first, other);

    let params = ParamContext::new();
    let n = params.register(ParamId::new("f", 0), "n", MetaTy::int());
    let point = MetaTy::value(struct_ty("L"));
    let zero = params.constant(CtValue::Int(0)).expect("constant");
    let one_arg = params.apply("L.__init__", std::slice::from_ref(&n), point.clone());
    let two_args = params.apply("L.__init__$2", &[n.clone(), zero], point);
    let fields = [("v".to_string(), n)];
    let value = params.struct_value(&fields, &one_arg);
    let respelled = params.struct_value(&fields, &two_args);
    assert_eq!(value, respelled);
    let value_key = import_param(&ctx, &value).expect("imports");
    let respelled_key = import_param(&ctx, &respelled).expect("imports");
    assert_ne!(value_key, respelled_key);
    let exported = export_param(&ctx, &ExportContext::default(), &respelled_key).expect("exports");
    assert_eq!(exported.to_string(), "L(n, 0)");
}

#[test]
fn cross_context_clone_reinterns() {
    let params = ParamContext::new();
    let samples = samples(&params);
    let source = context();
    let mut target = context();
    let pad = params
        .constant(CtValue::Str("pad".to_string()))
        .expect("constant");
    import_param(&target, &pad).expect("imports");
    for expr in &samples {
        let attr = import_param(&source, expr).expect("imports");
        let attr: AttrObj = Box::new(attr);
        let cloned = attr
            .clone_into_context(&source, &mut target)
            .expect("clones");
        assert_eq!(
            attr.disp(&source).to_string(),
            cloned.disp(&target).to_string()
        );
        let (original, copy) = (
            attr.downcast_ref::<ParamAttr>()
                .expect("a parameter attribute"),
            cloned
                .downcast_ref::<ParamAttr>()
                .expect("a parameter attribute"),
        );
        assert_ne!(original.0.key(), copy.0.key(), "`{expr}` re-interned");
        assert_eq!(stable_hash(&source, &attr), stable_hash(&target, &cloned));
        let exported = export_param(&target, &ExportContext::default(), copy).expect("exports");
        assert_same(&exported, expr);
    }
}

#[test]
fn print_and_parse_agree() {
    let params = ParamContext::new();
    let source = context();
    for expr in &samples(&params) {
        let attr: AttrObj = Box::new(import_param(&source, expr).expect("imports"));
        let text = attr.disp(&source).to_string();
        let mut target = context();
        let parsed = parse_from_str(AttrObj::parser(()), &mut target, &text)
            .unwrap_or_else(|error| panic!("`{text}` parses: {error}"));
        assert_eq!(parsed.disp(&target).to_string(), text);
        let parsed = parsed
            .downcast_ref::<ParamAttr>()
            .expect("a parameter attribute");
        let exported = export_param(&target, &ExportContext::default(), parsed).expect("exports");
        assert_same(&exported, expr);
    }
}

/// `1 + 2` stored as an operator node is not what the front end builds:
/// export refuses it rather than fold it to `3`.
#[test]
fn export_refuses_a_non_canonical_operator() {
    let ctx = context();
    let params = ParamContext::new();
    let constant = |value| {
        import_param(
            &ctx,
            &params.constant(CtValue::Int(value)).expect("constant"),
        )
    };
    let operands = vec![
        constant(1).expect("imports").0,
        constant(2).expect("imports").0,
    ];
    let ty = import_param(&ctx, &params.constant(CtValue::Int(3)).expect("constant"))
        .expect("imports")
        .get_type(&ctx);
    let stored = ParamAttr(Uniqued::new(
        &ctx,
        ParamPayload {
            ty,
            node: PayloadNode::Op {
                op: PayloadOp(ParamOp::Add),
                operands,
            },
        },
    ));
    let error =
        export_param(&ctx, &ExportContext::from(params.clone()), &stored).expect_err("refused");
    assert!(error.to_string().contains("is not canonical"), "{error}");
}

/// The attribute is typed by its node's meta-type, one type per meta-type:
/// a type's is `kgen.type`, a trait-typed type's `lit.trait`, a pack's
/// `kgen.param_list`, and a `Value` spelling of either is refused by name.
#[test]
fn the_attribute_is_typed_by_its_canonical_meta_type() {
    let ctx = context();
    let params = ParamContext::new();
    let typed = |meta: MetaTy| {
        let expr = params.decode(meta, ParamKind::Unsolved);
        import_param(&ctx, &expr)
            .unwrap_or_else(|error| panic!("imports `{expr}`: {error}"))
            .get_type(&ctx)
    };
    let types: TypeHandle = TypeType::get(&ctx).into();
    let type_list: TypeHandle = ParamListType::get(&ctx, types).into();
    assert_eq!(typed(MetaTy::Type), types);
    assert_eq!(typed(MetaTy::type_list()), type_list);
    assert_eq!(typed(MetaTy::value(TyKind::TypeType.into())), types);
    let trait_list = TyKind::ParamList(TyKind::Trait(vec!["AnyType".to_string()]).into());
    let any_type = vec!["AnyType".to_string()];
    let trait_types: TypeHandle = crate::lit::types::TraitType::get(&ctx, any_type.clone()).into();
    assert_eq!(
        typed(MetaTy::value(trait_list.into())),
        ParamListType::get(&ctx, trait_types).into()
    );
    let trait_meta = MetaTy::Trait(TyKind::Trait(any_type.clone()).into());
    let trait_typed = params.decode(trait_meta.clone(), ParamKind::Unsolved);
    assert_eq!(
        typed(trait_meta),
        crate::lit::types::TraitType::get(&ctx, any_type).into()
    );
    assert_same(&round_trip(&ctx, &trait_typed), &trait_typed);
    for spelled in [TyKind::TypeType, TyKind::ParamList(Ty::int())] {
        let expr = params.decode(MetaTy::Value(spelled.into()), ParamKind::Unsolved);
        let error = import_param(&ctx, &expr).expect_err("refused");
        assert!(error.to_string().contains("is not canonical"), "{error}");
    }
}
