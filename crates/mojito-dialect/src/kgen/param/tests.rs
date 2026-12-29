use super::*;
use std::collections::BTreeSet;
use std::hash::Hasher;

use crate::kgen::{self, utils};
use mojito_ast::ast::{Dtype, InfixOp};
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_types::ct::{CtLane, CtValue, FuncSymbolRef, GeneratorValue, KgenTarget};
use mojito_types::origin::{CallableEnvironment, Origin};
use mojito_types::param_expr::{ParamContext, ParamError};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    CONTRACT_BINDER_OWNER, ConstraintOperand, DependentType, FuncTy, GenericConstraint,
    GenericFuncTy, OriginKind, ParamDecl, SimdDtype, SimdWidth, Ty, TyArg, TyKind, dtype_value,
    kgen_simd_ty, simd_length_ty, simd_storage, storage_ty,
};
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

const FORMS: usize = 28;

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
    let x = params.decl_ref(ParamId::new(CONTRACT_BINDER_OWNER, 0), "x", MetaTy::int());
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
            params: vec![int_decl(CONTRACT_BINDER_OWNER, 0, "x")],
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
pub fn samples(params: &ParamContext) -> Vec<ParamExpr> {
    let n = params.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
    let renamed = params.decl_ref(ParamId::new("f", 0), "m", MetaTy::int());
    let k = params.decl_ref(ParamId::new("f", 1), "k", MetaTy::int());
    let t = params.decl_ref(ParamId::new("f", 2), "T", MetaTy::Type);
    let pack = params.decl_ref(
        ParamId::new("f", 3),
        "Ts",
        MetaTy::ParamList(Box::new(MetaTy::Type)),
    );
    let values_pack = params.decl_ref(
        ParamId::new("f", 4),
        "vs",
        MetaTy::ParamList(Box::new(MetaTy::int())),
    );
    let point = MetaTy::value(struct_ty("L"));
    let s = params.decl_ref(ParamId::new("f", 5), "s", point.clone());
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
            MetaTy::Tuple(vec![MetaTy::List(vec![MetaTy::bool()]), MetaTy::Type]),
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

/// Assert that `attr` is the parameter `expr` imports to in `ctx`, and that it
/// is spelled as `expr` is.
fn assert_imports_to(ctx: &Context, expr: &ParamExpr, attr: &ParamAttr) {
    let imported =
        import_param(ctx, expr).unwrap_or_else(|error| panic!("imports `{expr}`: {error}"));
    assert_eq!(&imported, attr, "`{expr}`");
    assert_eq!(spelled_param(ctx, attr.0), expr.to_string());
}

fn stable_hash(ctx: &Context, attr: &AttrObj) -> u64 {
    let mut state = FxHasher::default();
    attr.stable_hash(ctx, &mut state);
    state.finish()
}

#[test]
fn every_kind_imports_to_one_key() {
    let params = ParamContext::shared();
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
        let attr =
            import_param(&ctx, expr).unwrap_or_else(|error| panic!("imports `{expr}`: {error}"));
        assert_imports_to(&ctx, expr, &attr);
    }
}

/// Equal and identically spelled expressions share one key, across
/// `ParamContext`s. Identity is deliberately finer than `ParamExpr`
/// equality: two struct values equal by their fields but spelled by two
/// constructions keep two keys, so each keeps its spelling.
#[test]
fn equal_expressions_share_one_key() {
    let ctx = context();
    let sum = |params: &ParamContext, addend: i64| {
        let n = params.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
        let addend = params.constant(CtValue::Int(addend)).expect("constant");
        params.infix(InfixOp::Add, &n, &addend).expect("a sum")
    };
    let first = import_param(&ctx, &sum(&ParamContext::shared(), 1)).expect("imports");
    let second = import_param(&ctx, &sum(&ParamContext::shared(), 1)).expect("imports");
    let other = import_param(&ctx, &sum(&ParamContext::shared(), 2)).expect("imports");
    assert_eq!(first, second);
    assert_ne!(first, other);

    let params = ParamContext::shared();
    let n = params.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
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
    assert_eq!(spelled_param(&ctx, respelled_key.0), "L(n, 0)");
}

#[test]
fn cross_context_clone_reinterns() {
    let params = ParamContext::shared();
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
        assert_imports_to(&target, expr, copy);
    }
}

#[test]
fn print_and_parse_agree() {
    let params = ParamContext::shared();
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
        assert_imports_to(&target, expr, parsed);
    }
}

/// `1 + 2` stored as an operator node is not what the front end builds, which
/// is `3`, and the finding spells both.
#[test]
fn a_non_canonical_operator_is_found() {
    let ctx = context();
    let params = ParamContext::shared();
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
    assert_eq!(
        canonical_operator(&ctx, stored.0),
        Err(
            "the stored `add` node `1 + 2` is not canonical: the front end rebuilds it as `3`"
                .to_string()
        )
    );
}

/// The attribute is typed by its node's meta-type, one type per meta-type:
/// a type's is `kgen.type`, a trait-typed type's `lit.trait`, a pack's
/// `kgen.param_list`, and a `Value` spelling of either is refused by name.
#[test]
fn the_attribute_is_typed_by_its_canonical_meta_type() {
    let ctx = context();
    let params = ParamContext::shared();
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
    let attr = import_param(&ctx, &trait_typed).expect("imports");
    assert_eq!(spelled_param(&ctx, attr.0), trait_typed.to_string());
    for spelled in [TyKind::TypeType, TyKind::ParamList(Ty::int())] {
        let expr = params.decode(MetaTy::Value(spelled.into()), ParamKind::Unsolved);
        let error = import_param(&ctx, &expr).expect_err("refused");
        assert!(error.to_string().contains("is not canonical"), "{error}");
    }
}

/// The two orders of a parameter, over its expression and over its key, are
/// one order, and `same` tells two keys apart exactly where equality tells
/// their expressions apart.
#[test]
fn keys_order_as_their_expressions_do() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut exprs = samples(&params);
    let types = crate::types::tests::samples(&params)
        .into_iter()
        .chain(crate::kgen::func::tests::samples(&params))
        .map(|ty| params.decode(MetaTy::Type, ParamKind::Constant(CtValue::Type(ty))));
    exprs.extend(types);
    exprs.extend(
        crate::lit::origin::tests::samples(&params)
            .into_iter()
            .map(|origin| params.origin(origin, Ty::int())),
    );
    let samples: Vec<_> = exprs
        .into_iter()
        .map(|expr| {
            let key = import_param(&ctx, &expr).expect("imports").0;
            (expr, key)
        })
        .collect();
    for (left, left_key) in &samples {
        for (right, right_key) in &samples {
            assert_eq!(
                order::same(&ctx, *left_key, *right_key),
                left == right,
                "`{left}` and `{right}`"
            );
            assert_eq!(
                order::compare(&ctx, *left_key, *right_key),
                left.cmp(right),
                "`{left}` and `{right}`"
            );
        }
    }
}

/// Each constant of every integer form at the values where a rule changes,
/// and one literal attribute of each kind.
fn integers() -> Vec<CtValue> {
    let mut values = Vec::new();
    for value in [0, 1, -1, 2, -7, 63, 64, i64::MIN, i64::MAX] {
        values.extend([
            CtValue::Int(value),
            CtValue::Index(value),
            CtValue::UInt(value as u64),
            CtValue::IntLiteral(value.into()),
            CtValue::PopIntLiteral(value.into()),
        ]);
    }
    let big = IntLiteral::parse_radix("-123456789012345678901234567890", 10).expect("digits");
    let half = FloatLiteral::parse_exact("5/2").expect("a rational");
    let zero = FloatLiteral::parse_exact("0.0").expect("zero");
    values.extend([
        CtValue::IntLiteral(big.clone()),
        CtValue::PopIntLiteral(big),
        CtValue::PopFloatLiteral(half),
        CtValue::PopFloatLiteral(zero),
    ]);
    values
}

const INTEGER_OPERATORS: [ParamOp; 15] = [
    ParamOp::Add,
    ParamOp::Mul,
    ParamOp::Neg,
    ParamOp::Sub,
    ParamOp::Div,
    ParamOp::FloorDiv,
    ParamOp::Mod,
    ParamOp::Pow,
    ParamOp::Shl,
    ParamOp::Shr,
    ParamOp::BitAnd,
    ParamOp::BitOr,
    ParamOp::BitXor,
    ParamOp::CastToBuiltin,
    ParamOp::CastFromBuiltin,
];

/// Constants of the other forms a fold reads, at the values where a rule
/// changes: `Bool`s, strings, types, dtypes, floats, exact literals, and
/// vectors of one lane and of four.
fn scalars() -> Vec<CtValue> {
    let exact = |text| FloatLiteral::parse_exact(text).expect("a rational");
    let floats = [0.0, -0.0, 1.0, 2.5, f64::NAN, f64::INFINITY, f64::MAX];
    let mut values = vec![
        CtValue::Bool(true),
        CtValue::Bool(false),
        CtValue::Str("a".to_string()),
        CtValue::Str("b".to_string()),
        CtValue::KgenString("a".to_string()),
        CtValue::MlirAttr("unit".to_string()),
        CtValue::None,
        CtValue::Type(Ty::int()),
        CtValue::Type(struct_ty("Box")),
        CtValue::Type(struct_ty("Box$mono$1")),
        CtValue::Dtype(Dtype::Int),
        dtype_value(Dtype::Int),
        dtype_value(Dtype::Float32),
        CtValue::Int(1),
        CtValue::Int(-2),
        CtValue::UInt(3),
        CtValue::Index(1),
        CtValue::IntLiteral(0.into()),
        CtValue::IntLiteral(1.into()),
        CtValue::IntLiteral((-2).into()),
        CtValue::IntLiteral(300.into()),
        CtValue::FloatLiteral(exact("5/2")),
        CtValue::FloatLiteral(exact("0.0")),
        CtValue::FloatLiteral(exact("-0.0")),
        CtValue::FloatLiteral(exact("1/3")),
        CtValue::PopIntLiteral(1.into()),
        CtValue::PopFloatLiteral(exact("5/2")),
    ];
    values.extend(floats.map(|value| CtValue::Float(value.to_bits())));
    let int = |value: i128| CtLane::Int(value);
    let float = |value: f64| CtLane::Float(value.to_bits());
    let kinds = [
        (Dtype::Bool, [CtLane::Bool(true), CtLane::Bool(false)]),
        (Dtype::UInt8, [int(255), int(1)]),
        (Dtype::Int, [int(-7), int(0)]),
        (Dtype::Int32, [int(-7), int(2)]),
        (Dtype::Float32, [float(2.5), float(f64::NAN)]),
        (Dtype::Float64, [float(2.5), float(-0.0)]),
    ];
    for (dtype, pair) in kinds {
        for shape in [&[0][..], &[1], &[0, 0, 0, 0], &[0, 1, 1, 0]] {
            let lanes = shape.iter().map(|at| pair[*at].clone()).collect();
            values.push(CtValue::Simd { dtype, lanes });
        }
    }
    values
}

const COMPARISONS: [ParamOp; 3] = [ParamOp::Eq, ParamOp::Lt, ParamOp::Le];

const LANE_COMPARES: [ParamOp; 4] = [
    ParamOp::SimdCmpEq,
    ParamOp::SimdCmpNe,
    ParamOp::SimdCmpLt,
    ParamOp::SimdCmpLe,
];

const REDUCTIONS: [ParamOp; 2] = [ParamOp::SimdReduceAnd, ParamOp::SimdReduceOr];

/// The scalar and lane folds over payloads give the value, or the error,
/// that the folds over `CtValue`s give.
#[test]
fn scalar_folds_agree_with_the_checks() {
    use mojito_types::param_expr::fold;
    let ctx = context();
    let values: Vec<_> = integers()
        .into_iter()
        .chain(scalars())
        .map(|value| {
            let payload = import_value(&ctx, &value).expect("imports");
            (value, payload)
        })
        .collect();
    let agree = |checked: std::result::Result<CtValue, ParamError>, folded, what: &str| {
        let checked = checked.map(|value| import_value(&ctx, &value).expect("imports"));
        assert_eq!(folded, checked, "{what}");
    };
    let infixes = INTEGER_OPERATORS
        .into_iter()
        .filter_map(ParamOp::infix)
        .chain([
            InfixOp::Eq,
            InfixOp::Ne,
            InfixOp::Lt,
            InfixOp::Gt,
            InfixOp::Le,
            InfixOp::Ge,
            InfixOp::And,
            InfixOp::Or,
        ]);
    // Two forms no operator joins fail alike, though a literal attribute
    // compares with nothing else.
    for op in infixes {
        for (left, left_payload) in &values {
            for (right, right_payload) in &values {
                agree(
                    fold::fold_infix(op, left, right),
                    scalar::fold_infix(&ctx, op, left_payload, right_payload),
                    &format!("{left:?} {op:?} {right:?}"),
                );
            }
        }
    }
    for (left, left_payload) in &values {
        for (right, right_payload) in &values {
            for op in COMPARISONS {
                agree(
                    fold::fold_comparison(op.infix().expect("an infix"), left, right),
                    scalar::fold_comparison(&ctx, op, left_payload, right_payload),
                    &format!("{left:?} {op:?} {right:?}"),
                );
            }
            for op in [InfixOp::Ne, InfixOp::Gt, InfixOp::Ge, InfixOp::BitXor] {
                agree(
                    fold::fold_comparison(op, left, right),
                    scalar::fold_source_operator(&ctx, op, left_payload, right_payload),
                    &format!("{left:?} {op:?} {right:?}"),
                );
            }
            for op in LANE_COMPARES {
                agree(
                    fold::fold_lane_compare(op, left, right),
                    scalar::fold_lane_compare(&ctx, op, left_payload, right_payload),
                    &format!("{op:?} of {left:?} and {right:?}"),
                );
            }
        }
    }
    for (value, payload) in &values {
        agree(
            fold::fold_neg(value),
            scalar::fold_neg(payload),
            &format!("-{value:?}"),
        );
        agree(
            fold::fold_invert(value),
            scalar::fold_invert(payload),
            &format!("~{value:?}"),
        );
        for op in REDUCTIONS {
            agree(
                fold::fold_mask_reduction(op, value),
                scalar::fold_mask_reduction(op, payload).map(PayloadValue::Bool),
                &format!("{op:?} of {value:?}"),
            );
        }
    }
}

/// Each expression with its key.
fn keyed(ctx: &Context, exprs: Vec<ParamExpr>) -> Vec<(ParamExpr, ParamKey)> {
    exprs
        .into_iter()
        .map(|expr| {
            let key = import_param(ctx, &expr)
                .unwrap_or_else(|error| panic!("imports `{expr}`: {error}"))
                .0;
            (expr, key)
        })
        .collect()
}

/// `op` over one list of operands is one parameter in both forms, built and
/// rebuilt, or one error. Answers how many of the two folds gave a
/// parameter.
fn operator_agrees(
    params: &ParamContext,
    ctx: &Context,
    op: ParamOp,
    exprs: &[ParamExpr],
    keys: &[ParamKey],
) -> usize {
    let mut folded = 0;
    for (checked, built) in [
        (params.op(op, exprs), operator::get(ctx, op, keys)),
        (params.rebuild(op, exprs), operator::rebuild(ctx, op, keys)),
    ] {
        let what = || format!("{} over {exprs:?}: {checked:?}", op.name());
        match (&checked, built) {
            (Ok(checked), Ok(built)) => {
                folded += 1;
                let imported = import_param(ctx, checked).expect("imports").0;
                assert!(order::same(ctx, imported, built), "{}", what());
            }
            (Err(checked), Err(error)) => assert_eq!(*checked, error, "{}", what()),
            (_, other) => panic!("{}, but {other:?}", what()),
        }
    }
    folded
}

/// The first binder of `f` spelled `name`: a context keeps one spelling of
/// a binder, and a key every one.
fn respelled(name: &str) -> ParamExpr {
    ParamContext::shared().decl_ref(ParamId::new("f", 0), name, MetaTy::int())
}

/// Operands of every integer domain: constants, binders, a binder under
/// two spellings, sums, products, partial atoms, casts, and storages.
fn integer_operands(params: &ParamContext) -> Vec<ParamExpr> {
    let build = |result: std::result::Result<ParamExpr, ParamError>| result.expect("builds");
    let int = |value| params.constant(CtValue::Int(value)).expect("constant");
    let n = params.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
    let renamed = respelled("m");
    let k = params.decl_ref(ParamId::new("f", 1), "k", MetaTy::int());
    let u = params.decl_ref(ParamId::new("f", 2), "u", MetaTy::value(Ty::uint()));
    let i = params.decl_ref(ParamId::new("f", 3), "i", MetaTy::value(Ty::index()));
    let slot = params.decl_ref(
        ParamId::new("f", 4),
        "v",
        MetaTy::value(TyKind::PopIntLiteral.into()),
    );
    let literal = params.decl_ref(
        ParamId::new("f", 5),
        "x",
        MetaTy::value(Ty::int_literal_at(TyArg::expr(slot.clone()))),
    );
    let float = params.decl_ref(
        ParamId::new("f", 6),
        "w",
        MetaTy::value(TyKind::PopFloatLiteral.into()),
    );
    let byte = params.decl_ref(ParamId::new("f", 7), "b", MetaTy::value(Ty::ui8()));
    let storage = MetaTy::value(mojito_types::types::storage_ty(&Ty::int()));
    let stored = params.decl_ref(ParamId::new("f", 8), "s", storage.clone());
    let sum = build(params.infix(InfixOp::Add, &n, &int(1)));
    let divided = build(params.infix(InfixOp::FloorDiv, &n, &int(0)));
    let spelling = params.apply("Int.__init__", std::slice::from_ref(&stored), MetaTy::int());
    let fields = [("_mlir_value".to_string(), stored.clone())];
    vec![
        renamed,
        sum.clone(),
        build(params.infix(InfixOp::Mul, &n, &k)),
        build(params.op(ParamOp::Neg, std::slice::from_ref(&k))),
        build(params.infix(InfixOp::Mul, &sum, &divided)),
        divided,
        build(params.op(ParamOp::CastFromBuiltin, std::slice::from_ref(&i))),
        build(params.op(ParamOp::CastToBuiltin, std::slice::from_ref(&sum))),
        build(params.op(ParamOp::CastFromBuiltin, std::slice::from_ref(&byte))),
        build(params.field(&sum, "_mlir_value", storage)),
        params.struct_value(&fields, &spelling),
        build(params.infix(InfixOp::Mul, &literal, &literal)),
        n,
        k,
        u,
        i,
        slot,
        literal,
        float,
        byte,
        stored,
    ]
}

/// Every integer operator over every pair of operands is one parameter in
/// both forms, built and rebuilt, or one error.
#[test]
fn integer_operators_fold_as_the_checks_do() {
    let params = ParamContext::shared();
    let ctx = context();
    let exprs: Vec<_> = integer_operands(&params)
        .into_iter()
        .chain(
            integers()
                .into_iter()
                .map(|value| params.constant(value).expect("constant")),
        )
        .collect();
    let operands = keyed(&ctx, exprs);
    let mut folded = 0;
    let mut agree = |op: ParamOp, exprs: &[ParamExpr], keys: &[ParamKey]| {
        folded += operator_agrees(&params, &ctx, op, exprs, keys);
    };
    for op in INTEGER_OPERATORS {
        for (left, left_key) in &operands {
            if op.accepts_arity(1) {
                agree(op, std::slice::from_ref(left), &[*left_key]);
                continue;
            }
            for (right, right_key) in &operands {
                agree(op, &[left.clone(), right.clone()], &[*left_key, *right_key]);
            }
        }
    }
    assert!(folded > 20_000, "{folded} folds compared");
}

/// The binder `slot` of `g`, a value of the type `ty`.
fn value_binder(params: &ParamContext, slot: usize, name: &str, ty: Ty) -> ParamExpr {
    params.decl_ref(ParamId::new("g", slot), name, MetaTy::value(ty))
}

/// The types of the vectors the operators below are over: a scalar and a
/// vector of a known dtype, one of an open dtype, one of an open width, and
/// a `bool` one of an open width.
fn vector_types(params: &ParamContext) -> Vec<Ty> {
    let dtype = SimdDtype::Expr(value_binder(params, 40, "dt", Ty::dtype()));
    let width = SimdWidth::Expr(value_binder(params, 41, "w", simd_length_ty()));
    vec![
        Ty::uint(),
        Ty::float64(),
        Ty::simd(SimdDtype::Known(Dtype::Bool), SimdWidth::Known(1)),
        Ty::simd(SimdDtype::Known(Dtype::Float32), SimdWidth::Known(4)),
        Ty::simd(dtype, SimdWidth::Known(1)),
        Ty::simd(SimdDtype::Known(Dtype::Int32), width.clone()),
        Ty::simd(SimdDtype::Known(Dtype::Bool), width),
    ]
}

/// Operands of the operators over `Bool`s, vectors, their storages, and the
/// builtin types they cast to: binders, field reads, created values,
/// constants, and nested operators.
fn value_operands(params: &ParamContext) -> Vec<ParamExpr> {
    let build = |result: std::result::Result<ParamExpr, ParamError>| result.expect("builds");
    let one = |value: &ParamExpr| std::slice::from_ref(value).to_vec();
    let bool_storage = kgen_simd_ty(Dtype::Bool, 1);
    let b = value_binder(params, 0, "b", Ty::bool());
    let c = value_binder(params, 1, "c", Ty::bool());
    let raw = value_binder(params, 2, "raw", bool_storage.clone());
    let bit = value_binder(params, 3, "bit", Ty::i1());
    let n = value_binder(params, 4, "n", Ty::int());
    let read = build(params.field(&b, "_mlir_value", MetaTy::value(bool_storage)));
    let not = build(params.not(&b));
    let text = value_binder(params, 5, "text", TyKind::KgenString.into());
    let three = build(params.constant(CtValue::IntLiteral(3.into())));
    let half = build(params.constant(CtValue::FloatLiteral(
        FloatLiteral::parse_exact("5/2").expect("a rational"),
    )));
    let mut operands = vec![
        build(params.op(ParamOp::BitAnd, &[b.clone(), c.clone()])),
        build(params.op(ParamOp::BitOr, &[not.clone(), c.clone()])),
        build(params.op(ParamOp::BoolAnd, &[b.clone(), c.clone()])),
        build(params.op(ParamOp::Cond, &[b.clone(), c.clone(), not.clone()])),
        build(params.op(
            ParamOp::Eq,
            &[n.clone(), build(params.constant(CtValue::Int(3)))],
        )),
        build(params.op(ParamOp::BitAnd, &[read.clone(), raw.clone()])),
        build(params.op(ParamOp::CastFromBuiltin, &one(&bit))),
        build(params.op(ParamOp::CastToBuiltin, &one(&read))),
        build(params.field(
            &n,
            "_mlir_value",
            MetaTy::value(kgen_simd_ty(Dtype::Int, 1)),
        )),
        params.struct_value(
            &[("_mlir_value".to_string(), raw.clone())],
            &params.apply("Bool.__init__", &one(&raw), MetaTy::bool()),
        ),
        params.boolean(true),
        params.boolean(false),
        params.decl_ref(ParamId::new("g", 6), "T", MetaTy::Type),
        params.type_shape(Ty::int()),
        build(params.constant(CtValue::Str("a".to_string()))),
        value_binder(params, 7, "s", Ty::string_literal_at(TyArg::expr(text))),
        value_binder(params, 8, "d", Ty::dtype()),
        build(params.constant(dtype_value(Dtype::Int))),
        value_binder(params, 9, "held", TyKind::KgenDtype.into()),
        value_binder(params, 10, "p", struct_ty("L")),
        three,
        half,
        b,
        c,
        raw,
        bit,
        n,
        read,
        not,
    ];
    for (at, ty) in vector_types(params).into_iter().enumerate() {
        let storage = MetaTy::value(simd_storage(&ty).expect("a vector's storage"));
        let v = value_binder(params, 20 + at, &format!("v{at}"), ty);
        let stored = build(params.field(&v, "_mlir_value", storage.clone()));
        let other = params.decl_ref(ParamId::new("g", 30 + at), "stored", storage);
        let less = build(params.op(ParamOp::SimdCmpLt, &[stored.clone(), other.clone()]));
        operands.extend([
            build(params.op(ParamOp::Neg, &one(&v))),
            build(params.op(ParamOp::BitAnd, &[stored.clone(), other.clone()])),
            build(params.op(ParamOp::SimdCmpEq, &[stored.clone(), other.clone()])),
            v,
            stored,
            other,
            less,
        ]);
    }
    let mask = |dtype, lanes: Vec<CtLane>| {
        let ty = kgen_simd_ty(dtype, lanes.len() as i64);
        build(params.typed_constant(CtValue::Simd { dtype, lanes }, &ty))
    };
    operands.extend([
        mask(Dtype::Bool, vec![CtLane::Bool(false)]),
        mask(Dtype::Bool, vec![CtLane::Bool(true); 4]),
        mask(Dtype::Bool, vec![CtLane::Bool(false); 4]),
        mask(Dtype::Float32, vec![CtLane::Float(2.5f64.to_bits()); 4]),
        mask(Dtype::Float32, vec![CtLane::Float(2.5f64.to_bits())]),
        build(params.constant(CtValue::Float(2.5f64.to_bits()))),
        build(params.constant(CtValue::Simd {
            dtype: Dtype::Float32,
            lanes: vec![CtLane::Float(1f64.to_bits()); 4],
        })),
        build(params.constant(CtValue::UInt(3))),
    ]);
    operands
}

/// Each of `operators` over every pair of [`value_operands`], or over each
/// of them, is one parameter in both forms, or one error. Answers how many
/// folds gave a parameter.
fn value_operators_agree(operators: impl IntoIterator<Item = ParamOp>) -> usize {
    let params = ParamContext::shared();
    let ctx = context();
    let operands = keyed(&ctx, value_operands(&params));
    let mut folded = 0;
    for op in operators {
        for (left, left_key) in &operands {
            if op.accepts_arity(1) {
                let left = std::slice::from_ref(left);
                folded += operator_agrees(&params, &ctx, op, left, &[*left_key]);
                continue;
            }
            for (right, right_key) in &operands {
                let exprs = [left.clone(), right.clone()];
                folded += operator_agrees(&params, &ctx, op, &exprs, &[*left_key, *right_key]);
            }
        }
    }
    folded
}

#[test]
fn value_arithmetic_folds_as_the_checks_do() {
    let folded = value_operators_agree(INTEGER_OPERATORS);
    assert!(folded > 5_000, "{folded} folds compared");
}

#[test]
fn connectives_and_reductions_fold_as_the_checks_do() {
    let connectives = [ParamOp::BoolAnd, ParamOp::BoolOr, ParamOp::BoolXor];
    let folded = value_operators_agree(connectives.into_iter().chain(REDUCTIONS));
    assert!(folded > 1_000, "{folded} folds compared");
}

#[test]
fn comparisons_fold_as_the_checks_do() {
    let folded = value_operators_agree(COMPARISONS.into_iter().chain(LANE_COMPARES));
    assert!(folded > 2_000, "{folded} folds compared");
}

/// A mask's reduction is one parameter in both forms: over every lane
/// compare of two storages, and over its truth test.
#[test]
fn mask_reductions_fold_as_the_checks_do() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut masks = Vec::new();
    for (at, ty) in vector_types(&params).into_iter().enumerate() {
        let storage = MetaTy::value(simd_storage(&ty).expect("a vector's storage"));
        let v = value_binder(&params, 20 + at, "v", ty);
        let stored = params.field(&v, "_mlir_value", storage.clone());
        let stored = stored.expect("a field read");
        let raw = params.decl_ref(ParamId::new("g", 30 + at), "stored", storage);
        for op in LANE_COMPARES {
            for operands in [[&stored, &raw], [&raw, &stored], [&stored, &stored]] {
                let operands = operands.map(ParamExpr::clone);
                let Ok(mask) = params.op(op, &operands) else {
                    continue;
                };
                let shape = params.type_shape(mask.meta().as_value().expect("a type").clone());
                let zero = params.constant(CtValue::PopIntLiteral(0.into()));
                let tested = params
                    .op(ParamOp::IntLiteralConvert, &[shape, zero.expect("zero")])
                    .and_then(|zeros| params.op(ParamOp::SimdCmpNe, &[mask.clone(), zeros]))
                    .expect("a truth test");
                masks.extend([mask, tested]);
            }
        }
    }
    let mut folded = 0;
    for (mask, key) in keyed(&ctx, masks) {
        for op in REDUCTIONS {
            let mask = std::slice::from_ref(&mask);
            folded += operator_agrees(&params, &ctx, op, mask, &[key]);
        }
    }
    assert!(folded > 300, "{folded} folds compared");
}

/// The operations a builtin body names build one parameter in both forms, or
/// one error: a comparison by its predicate, a reduction, a scalar and its
/// storage, and a lane count.
#[test]
fn named_operations_fold_as_the_checks_do() {
    use mojito_types::mlir::{CmpPredicate, SimdReduction};
    use mojito_types::types::simd_length_image;
    let params = ParamContext::shared();
    let ctx = context();
    let mut exprs = value_operands(&params);
    exprs.extend(integer_operands(&params));
    let bit = params.decl_ref(ParamId::new("g", 40), "bit", MetaTy::value(Ty::i1()));
    exprs.push(params.bool_of_i1(&bit).expect("a `Bool`"));
    exprs.push(bit);
    exprs.push(params.constant(CtValue::Bool(true)).expect("constant"));
    exprs.push(value_binder(&params, 41, "lanes", simd_length_ty()));
    let operands = keyed(&ctx, exprs);
    let predicates = [
        CmpPredicate::Eq,
        CmpPredicate::Ne,
        CmpPredicate::Lt,
        CmpPredicate::Le,
        CmpPredicate::Gt,
        CmpPredicate::Ge,
        CmpPredicate::Ult,
        CmpPredicate::Ule,
        CmpPredicate::Ugt,
        CmpPredicate::Uge,
    ];
    let mut folded = 0;
    let mut one = |what: &str,
                   operand: &ParamExpr,
                   checked: std::result::Result<ParamExpr, ParamError>,
                   built: std::result::Result<ParamKey, ParamError>| {
        folded += usize::from(checked.is_ok());
        assert_one(&ctx, checked, built, || format!("{what} of {operand:?}"));
    };
    for (expr, key) in &operands {
        let key = *key;
        let built = struct_value::bool_of_i1(&ctx, key);
        one("bool_of_i1", expr, params.bool_of_i1(expr), built);
        let built = struct_value::i1_of_bool(&ctx, key);
        one("i1_of_bool", expr, params.i1_of_bool(expr), built);
        let built = struct_value::scalar_from_storage(&ctx, key);
        one("storage", expr, params.scalar_from_storage(expr), built);
        let built = list::lane_count(&ctx, key);
        one("lanes", expr, simd_length_image(&params, expr), built);
        for reduction in [SimdReduction::And, SimdReduction::Or] {
            let built = comparison::simd_reduce(&ctx, reduction, key);
            one(
                "reduction",
                expr,
                params.simd_reduce(reduction, expr),
                built,
            );
        }
        for (other, other_key) in &operands {
            for predicate in predicates {
                let built = comparison::simd_cmp(&ctx, predicate, key, *other_key);
                let checked = params.simd_cmp(predicate, expr, other);
                one("comparison", expr, checked, built);
            }
        }
    }
    assert!(folded > 100, "{folded} folds compared");
}

/// A constant generator is one parameter in both forms, or one error, over a
/// body of every type.
#[test]
fn generator_constants_are_built_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut exprs = every_operand(&params);
    exprs.extend(samples(&params));
    let list = kgen::func::import_generator(
        &ctx,
        &[int_decl("Twice", 0, "y")],
        kgen::types::NoneType::get(&ctx).into(),
    )
    .expect("imports");
    let list = generator::signature_of(&ctx, list).expect("a list");
    for (body, key) in keyed(&ctx, exprs) {
        let checked = params.constant(CtValue::Generator(Box::new(GeneratorValue {
            params: vec![int_decl("Twice", 0, "y")],
            body: body.clone(),
        })));
        let built = generator::generator_constant(&ctx, &list, key);
        assert_one(&ctx, checked, built, || format!("over {body:?}"));
    }
}

/// A reference to a parameter is one in both forms, a pack's list spelled
/// without its star, and no two holes are one.
#[test]
fn references_and_holes_are_built_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let id = ParamId::new("f", 0);
    for (name, meta) in [
        ("n", MetaTy::int()),
        ("*Ts", MetaTy::type_list()),
        ("*n", MetaTy::int()),
    ] {
        let checked = params.decl_ref(id.clone(), name, meta.clone());
        let binder = PayloadBinder::from_ref(&ParamRef {
            id: id.clone(),
            name: name.into(),
        });
        let ty = import_meta(&ctx, &meta).expect("imports");
        let built = value::decl_ref(&ctx, binder, ty);
        assert_eq!(import_param(&ctx, &checked).expect("imports").0, built);
    }
    let ty = import_meta(&ctx, &MetaTy::int()).expect("imports");
    let hole = || value::hole(&ctx, PayloadHole::Unknown, ty);
    assert!(!order::same(&ctx, hole(), hole()));
}

/// A conditional is one parameter in both forms, or one error, over every
/// kind of condition and of arms.
#[test]
fn conditionals_fold_as_the_checks_do() {
    let params = ParamContext::shared();
    let ctx = context();
    let trait_ty: Ty = TyKind::Trait(vec!["Copyable".to_string()]).into();
    let mut arms = value_operands(&params);
    arms.push(params.decl_ref(ParamId::new("g", 50), "C", MetaTy::Trait(trait_ty)));
    let conditions = keyed(
        &ctx,
        vec![
            value_binder(&params, 0, "b", Ty::bool()),
            params.boolean(true),
            params.boolean(false),
            value_binder(&params, 4, "n", Ty::int()),
        ],
    );
    let arms = keyed(&ctx, arms);
    for (condition, condition_key) in &conditions {
        for (left, left_key) in &arms {
            for (right, right_key) in &arms {
                let exprs = [condition.clone(), left.clone(), right.clone()];
                let keys = [*condition_key, *left_key, *right_key];
                operator_agrees(&params, &ctx, ParamOp::Cond, &exprs, &keys);
            }
        }
    }
}

/// A literal's conversion is one parameter in both forms, or one error, at
/// every kind of vector and storage.
#[test]
fn literal_conversions_fold_as_the_checks_do() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut types = vec![Ty::int(), Ty::bool(), struct_ty("L")];
    for ty in vector_types(&params) {
        types.push(simd_storage(&ty).expect("a vector's storage"));
        types.push(ty);
    }
    types.extend([
        kgen_simd_ty(Dtype::Int, 1),
        kgen_simd_ty(Dtype::UInt8, 4),
        kgen_simd_ty(Dtype::Bool, 4),
    ]);
    let results = types.into_iter().map(|ty| params.type_shape(ty));
    let results = keyed(&ctx, results.collect());
    let literals = [
        value_binder(&params, 60, "i", TyKind::PopIntLiteral.into()),
        value_binder(&params, 61, "f", TyKind::PopFloatLiteral.into()),
        value_binder(&params, 4, "n", Ty::int()),
    ]
    .into_iter()
    .chain(
        integers()
            .into_iter()
            .map(|value| params.constant(value).expect("constant")),
    );
    let literals = keyed(&ctx, literals.collect());
    for op in [ParamOp::IntLiteralConvert, ParamOp::FloatLiteralConvert] {
        for (result, result_key) in results.iter().chain(&literals) {
            for (literal, literal_key) in &literals {
                let exprs = [result.clone(), literal.clone()];
                operator_agrees(&params, &ctx, op, &exprs, &[*result_key, *literal_key]);
            }
        }
    }
}

/// A frozen `UInt8` vector of one lane.
fn byte(value: u8) -> CtValue {
    CtValue::Simd {
        dtype: Dtype::UInt8,
        lanes: vec![CtLane::Int(value.into())],
    }
}

/// A frozen instance of the bundled struct `item`.
fn frozen(item: LangItem, fields: Vec<(&str, CtValue)>) -> CtValue {
    CtValue::Struct {
        name: SymbolRef::new(item.linked()),
        fields: fields
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    }
}

/// A frozen `List` whose storage is `slots`, `len` of them initialized.
fn frozen_list(slots: Vec<Option<CtValue>>, len: i64) -> CtValue {
    let held = |name: &str, field: &str, value| CtValue::Struct {
        name: SymbolRef::new(name),
        fields: vec![(field.to_string(), value)],
    };
    let pointer = CtValue::Pointer {
        memory: Some(slots),
        offset: 0,
    };
    let storage = held(
        "Allocation",
        "_alloc",
        held("ThinAllocation", "_ptr", pointer),
    );
    let fields = vec![("_storage", storage), ("_len", CtValue::Int(len))];
    frozen(LangItem::List, fields)
}

/// Constants the operators over strings, dtypes, targets, memory, and lists
/// read: string views, dtypes and codes no dtype has, frozen collections,
/// and references.
fn read_constants() -> Vec<CtValue> {
    let view = |slots: &[u8], offset, length| CtValue::Struct {
        name: SymbolRef::new("View"),
        fields: vec![
            (
                "_data".to_string(),
                CtValue::Pointer {
                    memory: Some(slots.iter().copied().map(byte).map(Some).collect()),
                    offset,
                },
            ),
            ("_len".to_string(), CtValue::Int(length)),
        ],
    };
    let entry = |key: i64| CtValue::Struct {
        name: SymbolRef::new("DictEntry"),
        fields: vec![
            ("key".to_string(), CtValue::Int(key)),
            ("value".to_string(), CtValue::Bool(true)),
        ],
    };
    let one = || Some(CtValue::Int(1));
    let text = |text: &str| CtValue::KgenString(text.to_string());
    let array = CtValue::PopArray {
        element: Ty::int(),
        elements: vec![CtValue::Int(4), CtValue::Int(5)],
    };
    vec![
        view(b"abc", 1, 2),
        view(b"abc", 2, 2),
        view(b"abc", -1, 1),
        view(&[0xff], 0, 1),
        CtValue::Tuple(vec![view(b"abc", 0, 1), view("é".as_bytes(), 0, 2)]),
        CtValue::List(Vec::new()),
        CtValue::Tuple(vec![CtValue::Type(Ty::int()), CtValue::Type(Ty::bool())]),
        byte(0),
        byte(Dtype::Float32.code()),
        text(""),
        text("é"),
        text("DEFINED"),
        text("COUNT"),
        text("triple"),
        text("os"),
        text("simd_bit_width"),
        text("avx"),
        text("sse4a"),
        frozen_list(vec![one(), None], 1),
        frozen_list(vec![one(), None], 2),
        frozen_list(Vec::new(), 0),
        frozen(LangItem::Array, vec![("_array", array)]),
        frozen(LangItem::Set, vec![("items", frozen_list(vec![one()], 1))]),
        frozen(
            LangItem::Dict,
            vec![("entries", frozen_list(vec![Some(entry(7))], 1))],
        ),
        CtValue::StoreToMem(Box::new(CtValue::Int(5))),
        CtValue::Type(TyKind::KgenString.into()),
        CtValue::Type(Ty::index()),
        CtValue::Type(Ty::bool()),
        CtValue::Type(TyKind::TypeType.into()),
        CtValue::Type(Ty::int_literal_of(&3.into())),
        CtValue::Type(kgen_simd_ty(Dtype::Float64, 1)),
        CtValue::Type(kgen_simd_ty(Dtype::Int, 1)),
        CtValue::Type(kgen_simd_ty(Dtype::UInt8, 4)),
        CtValue::Type(kgen_simd_ty(Dtype::Bool, 2)),
        CtValue::Type(kgen_simd_ty(Dtype::Float8E4M3Fn, 1)),
    ]
}

/// Parameters the operators over strings, dtypes, targets, memory, and
/// lists read: binders of each type, and each operator over them.
fn read_operands(params: &ParamContext) -> Vec<ParamExpr> {
    let build = |result: std::result::Result<ParamExpr, ParamError>| result.expect("builds");
    let one = |op, value: &ParamExpr| build(params.op(op, std::slice::from_ref(value)));
    let list = |slot, name, element| {
        let meta = MetaTy::ParamList(Box::new(element));
        params.decl_ref(ParamId::new("h", slot), name, meta)
    };
    let copyable: Ty = TyKind::Trait(vec!["Copyable".to_string()]).into();
    let text = value_binder(params, 60, "text", TyKind::KgenString.into());
    let target = value_binder(params, 61, "target", TyKind::KgenTarget.into());
    let dtype = value_binder(params, 62, "dt", TyKind::KgenDtype.into());
    let code = value_binder(params, 63, "code", Ty::ui8());
    let int_literal = value_binder(params, 64, "i", TyKind::PopIntLiteral.into());
    let float_literal = value_binder(params, 65, "x", TyKind::PopFloatLiteral.into());
    let n = value_binder(params, 66, "n", Ty::int());
    let types = list(0, "Ts", MetaTy::Type);
    let copied = list(1, "Cs", MetaTy::Trait(copyable.clone()));
    let ints = list(2, "vs", MetaTy::int());
    let type_list: Ty = TyKind::ParamList(TyKind::TypeType.into()).into();
    let copied_list: Ty = TyKind::ParamList(copyable.clone()).into();
    let t = params.decl_ref(ParamId::new("h", 3), "T", MetaTy::Type);
    let element = params.type_shape(TyKind::Dependent(DependentType::Parameter(t)).into());
    let rebind = |ty: &Ty, value: &ParamExpr| {
        build(params.op(
            ParamOp::Rebind,
            &[params.type_shape(ty.clone()), value.clone()],
        ))
    };
    let evaluated = params.apply("f", &[], ints.meta().clone());
    let stored = one(ParamOp::StoreToMem, &n);
    let reference = params.decl_ref(ParamId::new("h", 4), "r", stored.meta().clone());
    let count = params
        .rebuild(
            ParamOp::FloorDiv,
            &[8, 2].map(|value| params.constant(CtValue::Int(value)).expect("constant")),
        )
        .expect("an unfolded division");
    let tabulated = params.decode(
        ints.meta().clone(),
        ParamKind::ListTabulate {
            count,
            element: params.index_ref(0, 0, MetaTy::int()),
        },
    );
    let joined = params.decode(
        ints.meta().clone(),
        ParamKind::ListConcat {
            lists: vec![ints.clone(), tabulated.clone(), evaluated.clone()],
        },
    );
    vec![
        one(ParamOp::DtypeToUi8, &dtype),
        one(ParamOp::DtypeFromUi8, &code),
        one(ParamOp::LoadFromMem, &reference),
        one(ParamOp::IntToFloatLiteral, &int_literal),
        one(ParamOp::FloatToIntLiteral, &float_literal),
        rebind(&Ty::bool(), &n),
        rebind(&type_list, &copied),
        rebind(&copied_list, &types),
        params.type_shape(type_list),
        params.type_shape(copied_list),
        params.type_shape(copyable),
        params.type_shape(types.meta().value_ty().unwrap_or_else(Ty::int)),
        text,
        target,
        dtype,
        code,
        int_literal,
        float_literal,
        types,
        copied,
        ints,
        element,
        evaluated,
        stored,
        reference,
        tabulated,
        joined,
    ]
}

/// Each of `operators` over every operand of the tests here, or over every
/// pair of them, is one parameter in both forms, or one error.
fn read_operators_agree(operators: &[ParamOp]) {
    use mojito_types::param_expr::fold::{CompileTimeDefines, with_compile_time_defines};
    let params = ParamContext::shared();
    let ctx = context();
    let mut exprs = read_operands(&params);
    exprs.extend(samples(&params));
    exprs.extend(value_operands(&params));
    for ty in vector_types(&params) {
        exprs.push(params.type_shape(simd_storage(&ty).expect("a vector's storage")));
        exprs.push(params.type_shape(ty));
    }
    for value in read_constants().into_iter().chain(scalars()) {
        exprs.push(params.constant(value).expect("constant"));
    }
    let operands = keyed(&ctx, exprs);
    let defines = [("DEFINED", "yes"), ("COUNT", "12")]
        .map(|(name, value)| (name.to_string(), value.to_string()));
    let defines = CompileTimeDefines::new(defines.into());
    let count = |op: ParamOp| -> usize {
        let over = |(left, left_key): &(ParamExpr, ParamKey)| {
            if op.accepts_arity(1) {
                let left = std::slice::from_ref(left);
                return operator_agrees(&params, &ctx, op, left, &[*left_key]);
            }
            let pairs = operands.iter().map(|(right, right_key)| {
                let exprs = [left.clone(), right.clone()];
                operator_agrees(&params, &ctx, op, &exprs, &[*left_key, *right_key])
            });
            pairs.sum()
        };
        operands.iter().map(over).sum()
    };
    with_compile_time_defines(&defines, || {
        for op in operators {
            let folded = count(*op);
            assert!(folded >= 4, "{folded} folds of {} compared", op.name());
        }
    });
}

#[test]
fn dtype_memory_and_literal_operators_fold_as_the_checks_do() {
    read_operators_agree(&[
        ParamOp::DtypeToUi8,
        ParamOp::DtypeFromUi8,
        ParamOp::StoreToMem,
        ParamOp::LoadFromMem,
        ParamOp::IntToFloatLiteral,
        ParamOp::FloatToIntLiteral,
        ParamOp::FloatLiteralIsNan,
        ParamOp::FloatLiteralIsNegZero,
        ParamOp::FloatLiteralIsNormal,
        ParamOp::StringSize,
        ParamOp::StringAddress,
    ]);
}

#[test]
fn string_joins_fold_as_the_checks_do() {
    read_operators_agree(&[ParamOp::StringConcat, ParamOp::DataToStr]);
}

#[test]
fn target_reads_fold_as_the_checks_do() {
    read_operators_agree(&[ParamOp::TargetGetField, ParamOp::TargetHasFeature]);
}

#[test]
fn splats_and_defines_fold_as_the_checks_do() {
    read_operators_agree(&[ParamOp::SimdSplat, ParamOp::GetEnv]);
}

#[test]
fn casts_fold_as_the_checks_do() {
    read_operators_agree(&[ParamOp::Cast]);
}

#[test]
fn rebinds_and_arrays_fold_as_the_checks_do() {
    read_operators_agree(&[ParamOp::Rebind, ParamOp::VariadicToArray]);
}

/// The length of a list is one parameter in both forms, or one error.
#[test]
fn list_lengths_are_counted_as_the_checks_do() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut lists = read_operands(&params);
    lists.extend(samples(&params));
    for value in read_constants() {
        lists.push(params.constant(value).expect("constant"));
    }
    for (list, key) in keyed(&ctx, lists) {
        match (params.list_length(&list), list::length(&ctx, key)) {
            (Ok(checked), Ok(built)) => {
                let checked = import_param(&ctx, &checked).expect("imports").0;
                assert!(order::same(&ctx, checked, built), "of {list:?}");
            }
            (checked, built) => assert_eq!(checked.err(), built.err(), "of {list:?}"),
        }
    }
}

/// The value a reference holds, and the parameters below one, are the same in
/// both forms.
#[test]
fn a_node_is_read_as_the_checks_is() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut stored = 0;
    for (expr, key) in keyed(&ctx, every_operand(&params)) {
        let checked = params.referent(&expr);
        stored += usize::from(checked.as_ref().is_ok_and(|held| *held != expr));
        assert_one(&ctx, checked, memory::referent(&ctx, key), || {
            format!("{expr:?}")
        });
        let (mut exprs, mut keys) = (Vec::new(), Vec::new());
        expr.visit(&mut |node| exprs.push(import_param(&ctx, node).expect("imports").0));
        visit(&ctx, key, &mut |node| keys.push(node));
        assert_eq!(exprs.len(), keys.len(), "{expr:?}");
        for (checked, built) in exprs.into_iter().zip(keys) {
            assert!(order::same(&ctx, checked, built), "{expr:?}");
        }
    }
    assert!(stored > 0, "no reference was read");
}

/// The two forms of one fold: one parameter, or one error.
fn assert_one(
    ctx: &Context,
    checked: std::result::Result<ParamExpr, ParamError>,
    built: std::result::Result<ParamKey, ParamError>,
    what: impl Fn() -> String,
) {
    match (checked, built) {
        (Ok(checked), Ok(built)) => {
            let imported = import_param(ctx, &checked).expect("imports").0;
            assert!(
                order::same(ctx, imported, built),
                "{}: {checked:?}, but {}",
                what(),
                built.get(ctx).disp(ctx)
            );
        }
        (Err(checked), Err(built)) => assert_eq!(checked, built, "{}", what()),
        (checked, built) => panic!("{}: {checked:?}, but {built:?}", what()),
    }
}

/// The function type of one argument of the type `argument` and the result
/// `ret`.
fn function(argument: Ty, ret: Ty) -> FuncTy {
    FuncTy {
        environment: CallableEnvironment::Thin,
        params: vec![argument],
        names: vec!["x".to_string()],
        ret,
        required: vec![true],
        variadic: None,
        variadic_convention: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: false,
        error: None,
        conventions: vec![None],
        returns_reference: false,
        implicit_origins: 0,
        defaults: None,
    }
}

/// `def[T](T) -> T`, which binds the parameter it names: as a type binder, or
/// as a parameter expression when `dependent`.
fn generic_identity(dependent: bool) -> Ty {
    let binder = ParamRef {
        id: ParamId::new(CONTRACT_BINDER_OWNER, 0),
        name: "T".into(),
    };
    let decl = ParamDecl::Type {
        id: binder.id.clone(),
        name: "T".to_string(),
        bounds: Vec::new(),
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    };
    let named: Ty = if dependent {
        let params = ParamContext::shared();
        DependentType::resolve(params.decl_ref(binder.id, "T", MetaTy::Type))
    } else {
        TyKind::Param {
            binder,
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        }
        .into()
    };
    Ty::func_generator(GenericFuncTy {
        decls: vec![decl],
        func: function(named.clone(), named),
    })
}

/// Every parameter the tests here build, each constant form among them.
fn every_operand(params: &ParamContext) -> Vec<ParamExpr> {
    let mut exprs = samples(params);
    exprs.extend(value_operands(params));
    exprs.extend(integer_operands(params));
    exprs.extend(read_operands(params));
    for value in read_constants().into_iter().chain(scalars()) {
        exprs.push(params.constant(value).expect("constant"));
    }
    exprs
}

/// The propositions are one parameter in both forms, or one error: whether
/// two parameters are one over every pair, and what is asked of a type over
/// each.
#[test]
fn propositions_are_built_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut exprs = every_operand(&params);
    // One value at two types.
    exprs.push(params.decode(
        MetaTy::value(TyKind::KgenDtype.into()),
        ParamKind::Constant(dtype_value(Dtype::Int)),
    ));
    let operands = keyed(&ctx, exprs);
    let mut same = 0;
    for (left, left_key) in &operands {
        for (right, right_key) in &operands {
            let checked = params.identical(left, right);
            same += usize::from(checked.as_bool() == Some(true));
            let built = proposition::identical(&ctx, *left_key, *right_key);
            assert_one(&ctx, Ok(checked), Ok(built), || {
                format!("identical({left:?}, {right:?})")
            });
        }
        assert_one(
            &ctx,
            params.conforms(left, "Copyable"),
            proposition::conforms(&ctx, *left_key, "Copyable"),
            || format!("conforms_to({left:?})"),
        );
        for lifecycle in [
            TrivialLifecycle::Movable,
            TrivialLifecycle::Copyable,
            TrivialLifecycle::Deinitable,
        ] {
            assert_one(
                &ctx,
                params.trivial(lifecycle, left),
                proposition::trivial(&ctx, PayloadLifecycle::from_lifecycle(lifecycle), *left_key),
                || format!("{lifecycle:?} of {left:?}"),
            );
        }
    }
    assert!(same > operands.len(), "{same} pairs are one value");
}

/// The types the tests build a list of or a shape over: closed, open, and
/// generic functions, which name a parameter they bind.
fn shapes(params: &ParamContext) -> Vec<Ty> {
    let t = params.decl_ref(ParamId::new("h", 3), "T", MetaTy::Type);
    let at_index = params.list_get(
        &params.decl_ref(ParamId::new("h", 0), "Ts", MetaTy::type_list()),
        &params.tabulate_index(),
    );
    let mut types = vec![
        Ty::int(),
        Ty::bool(),
        generic_identity(false),
        generic_identity(true),
        TyKind::Trait(vec!["Copyable".to_string()]).into(),
        DependentType::resolve(t.clone()),
        DependentType::resolve(at_index.expect("an element")),
        TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::Val(t)]).into(),
    ];
    types.extend(vector_types(params));
    types
}

/// The function type `def[T, n: Int = default where constraint](T) -> ret`,
/// its parameters `g`'s.
fn declaring(default: Option<ParamExpr>, constraint: Option<GenericConstraint>, ret: Ty) -> Ty {
    let identity = generic_identity(false);
    let Some(identity) = identity.as_generic_func() else {
        unreachable!("a generic function type")
    };
    let mut t = identity.decls[0].clone();
    if let ParamDecl::Type { id, .. } = &mut t {
        *id = ParamId::new("g", 0);
    }
    let mut n = int_decl("g", 1, "n");
    if let ParamDecl::Value {
        default: slot,
        constraints,
        ..
    } = &mut n
    {
        *slot = default;
        constraints.extend(constraint);
    }
    Ty::func_generator(GenericFuncTy {
        decls: vec![t, n],
        func: function(type_binder("g", "T"), ret),
    })
}

/// The type parameter `name` in slot 0 of `owner`.
fn type_binder(owner: &str, name: &str) -> Ty {
    TyKind::Param {
        binder: ParamRef {
            id: ParamId::new(owner, 0),
            name: name.into(),
        },
        bounds: Vec::new(),
        callable_bound: None,
        trait_param: None,
    }
    .into()
}

/// A generic function type binds the parameters it declares wherever it names
/// them, in both forms: only another's leaves it open.
#[test]
fn a_generic_function_type_binds_what_it_declares() {
    let params = ParamContext::shared();
    let ctx = context();
    let n = |owner| params.decl_ref(ParamId::new(owner, 1), "n", MetaTy::int());
    let conforms = |owner| GenericConstraint::Conforms {
        operand: ConstraintOperand::Param(ParamRef {
            id: ParamId::new(owner, 0),
            name: "T".into(),
        }),
        trait_name: "Copyable".to_string(),
    };
    let positive = |owner| {
        let zero = ConstraintOperand::Value(CtValue::Int(0));
        GenericConstraint::Gt(ConstraintOperand::Expr(n(owner)), zero)
    };
    let element = |base| -> Ty {
        TyKind::Assoc {
            base,
            name: "Element".to_string(),
            args: Vec::new(),
        }
        .into()
    };
    let indexed = |depth| -> Ty {
        let index = params.index_ref(depth, 0, MetaTy::int());
        TyKind::Struct(SymbolRef::new("S"), vec![TyArg::expr(index)]).into()
    };
    let cases = [
        (declaring(Some(n("g")), None, Ty::int()), false),
        (declaring(Some(n("f")), None, Ty::int()), true),
        (declaring(None, Some(conforms("g")), Ty::int()), false),
        (declaring(None, Some(conforms("f")), Ty::int()), true),
        (declaring(None, Some(positive("g")), Ty::int()), false),
        (declaring(None, Some(positive("f")), Ty::int()), true),
        (declaring(None, None, element(type_binder("g", "T"))), false),
        (declaring(None, None, element(type_binder("f", "T"))), true),
        (declaring(None, None, element(Ty::int())), true),
        (declaring(None, None, indexed(0)), false),
        (declaring(None, None, indexed(1)), true),
    ];
    for (ty, open) in cases {
        let handle = import_type(&ctx, &ty).expect("imports");
        assert_eq!(utils::is_parametric(&ctx, handle), open, "{ty}");
        assert_eq!(mojito_types::types::is_symbolic(&ty), open, "{ty}");
    }
}

/// The kinds a type is read at: `!kgen.type`, two traits, and one no type
/// has.
fn kinds() -> [MetaTy; 4] {
    let of = |name: &str| MetaTy::Trait(TyKind::Trait(vec![name.to_string()]).into());
    [
        MetaTy::Type,
        of("Copyable"),
        of("Movable"),
        MetaTy::value(Ty::int()),
    ]
}

/// A type is one parameter in both forms, and so is what a parameter denotes,
/// each reflection of it, and a member of it.
#[test]
fn types_are_built_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    for ty in shapes(&params) {
        let handle = import_type(&ctx, &ty).expect("imports");
        assert_eq!(
            utils::is_parametric(&ctx, handle),
            mojito_types::types::is_symbolic(&ty),
            "{ty}"
        );
        for meta in kinds() {
            let kind = import_meta(&ctx, &meta).expect("imports");
            assert_one(
                &ctx,
                Ok(params.type_shape_as(ty.clone(), &meta)),
                Ok(type_value::type_shape(&ctx, handle, kind)),
                || format!("`{ty}` at {meta}"),
            );
        }
    }
    let name = |form| ReflectQuery::TypeName(form);
    let queries = [
        ReflectQuery::IsStruct,
        ReflectQuery::FieldCount,
        ReflectQuery::FieldNames,
        ReflectQuery::FieldTypes,
        ReflectQuery::FieldIndex("x".to_string()),
        ReflectQuery::FieldNamed("x".to_string()),
        name(TypeNameForm::Name {
            qualified_builtins: true,
        }),
        name(TypeNameForm::Base),
        name(TypeNameForm::Unqualified),
    ];
    let int = import_meta(&ctx, &MetaTy::int()).expect("imports");
    let operands = keyed(&ctx, every_operand(&params));
    for (subject, key) in &operands {
        let denoted = DependentType::resolve(subject.clone());
        let denoted = import_type(&ctx, &denoted).expect("imports");
        assert!(
            order::same_type(&ctx, denoted, type_value::resolve(&ctx, *key)),
            "{subject:?}"
        );
        for query in &queries {
            assert_one(
                &ctx,
                Ok(params.reflect_query(subject, query.clone())),
                Ok(type_value::reflect(
                    &ctx,
                    *key,
                    PayloadReflect::from_query(query),
                )),
                || format!("{query:?} of {subject:?}"),
            );
        }
        assert_one(
            &ctx,
            Ok(params.type_member(subject, "K", std::slice::from_ref(subject), MetaTy::int())),
            Ok(type_value::type_member(&ctx, *key, "K", vec![*key], int)),
            || format!("a member of {subject:?}"),
        );
    }
}

/// Lists of every form: constants of each kind, binders, tabulations of a
/// known and an open count, one naming its index in a type, concatenations,
/// literals, a `rebind`, functions, and literals of one family.
fn lists(params: &ParamContext) -> Vec<ParamExpr> {
    let build = |result: std::result::Result<ParamExpr, ParamError>| result.expect("builds");
    let constant = |value| build(params.constant(value));
    let int = |value| constant(CtValue::Int(value));
    let binder = |slot, name: &str, element| {
        params.decl_ref(
            ParamId::new("l", slot),
            name,
            MetaTy::ParamList(Box::new(element)),
        )
    };
    let tuple = |values: Vec<CtValue>| constant(CtValue::Tuple(values));
    let float =
        |text: &str| CtValue::FloatLiteral(FloatLiteral::parse_exact(text).expect("a rational"));
    let copyable = MetaTy::Trait(TyKind::Trait(vec!["Copyable".to_string()]).into());
    let n = value_binder(params, 66, "n", Ty::int());
    let i = params.tabulate_index();
    let types = binder(0, "Ts", MetaTy::Type);
    let copied = binder(1, "Cs", copyable);
    let ints = binder(2, "vs", MetaTy::int());
    let selected = build(params.select(shapes(params), &i));
    let pointers = TyKind::Struct(
        SymbolRef::new("Box"),
        vec![TyArg::Ty(DependentType::resolve(build(
            params.list_get(&types, &i),
        )))],
    );
    let pointers = params.type_shape(pointers.into());
    let twice = build(params.infix(InfixOp::Mul, &i, &int(2)));
    let tabulate = |count: &ParamExpr, element: &ParamExpr| {
        params.decode(
            MetaTy::ParamList(Box::new(element.meta().clone())),
            ParamKind::ListTabulate {
                count: count.clone(),
                element: element.clone(),
            },
        )
    };
    let known = tabulate(&int(3), &twice);
    let mixed = params.value_list(&[n.clone(), constant(CtValue::Bool(true))]);
    let plain: Ty = TyKind::Func(Box::new(function(Ty::int(), Ty::int()))).into();
    let symbol = |name: &str| {
        CtValue::FuncSymbol(FuncSymbolRef {
            symbol: SymbolRef::new(name),
            arguments: Vec::new(),
        })
    };
    let functions = |ty: Ty| {
        build(params.constant_as(
            CtValue::Tuple(vec![symbol("f"), symbol("g")]),
            &TyKind::ParamList(ty).into(),
        ))
    };
    let list_type = |element: Ty| params.type_shape(TyKind::ParamList(element).into());
    let rebind = |ty, list: &ParamExpr| build(params.op(ParamOp::Rebind, &[ty, list.clone()]));
    let mut lists = vec![
        tuple(Vec::new()),
        tuple(vec![CtValue::Int(10), CtValue::Int(20), CtValue::Int(30)]),
        tuple(vec![CtValue::Type(Ty::int()), CtValue::Type(Ty::bool())]),
        tuple(vec![CtValue::Type(Ty::int()), CtValue::Type(Ty::int())]),
        tuple(vec![CtValue::Type(Ty::int()), CtValue::Int(1)]),
        tuple(vec![
            CtValue::IntLiteral(1.into()),
            CtValue::IntLiteral(2.into()),
        ]),
        tuple(vec![float("1/3"), float("5/2")]),
        tuple(vec![CtValue::IntLiteral(1.into()), float("5/2")]),
        tuple(vec![
            CtValue::Str("a".to_string()),
            CtValue::Str("b".to_string()),
        ]),
        constant(CtValue::List(vec![CtValue::Int(1), CtValue::Int(2)])),
        rebind(list_type(TyKind::TypeType.into()), &copied),
        rebind(
            list_type(TyKind::Trait(vec!["Copyable".to_string()]).into()),
            &types,
        ),
        functions(plain),
        functions(generic_identity(false)),
        params.type_list(shapes(params)),
        tabulate(&n, &twice),
        tabulate(&int(-1), &twice),
        tabulate(&int(3), &pointers),
        tabulate(&n, &pointers),
        tabulate(&n, &selected),
        build(params.list_concat(&[tuple(vec![CtValue::Int(1)]), known.clone(), ints.clone()])),
        build(params.list_concat(&[ints.clone(), known.clone()])),
        build(params.list_concat(&[types.clone(), copied.clone()])),
        params.value_list(&[n.clone(), int(1)]),
        params.apply("f", &[], ints.meta().clone()),
        mixed,
        known,
        types,
        copied,
        ints,
    ];
    let constants = values(params, &n).into_iter().chain(read_constants());
    lists.extend(constants.filter_map(|value| params.constant(value).ok()));
    lists
}

/// Indices of every type: constants about each list's ends, open ones, and
/// some no list takes.
fn indices(params: &ParamContext) -> Vec<ParamExpr> {
    let constant = |value| params.constant(value).expect("constant");
    let n = value_binder(params, 66, "n", Ty::int());
    let width = value_binder(params, 41, "w", simd_length_ty());
    let next = params.infix(InfixOp::Add, &n, &constant(CtValue::Int(1)));
    let mut indices: Vec<_> = [-1, 0, 1, 2, 3, 13, i64::MAX]
        .into_iter()
        .map(|value| constant(CtValue::Int(value)))
        .collect();
    indices.extend([
        constant(CtValue::UInt(1)),
        constant(CtValue::UInt(u64::MAX)),
        constant(CtValue::Index(1)),
        constant(CtValue::IntLiteral(1.into())),
        constant(CtValue::IntLiteral(
            IntLiteral::parse_radix("-123456789012345678901234567890", 10).expect("digits"),
        )),
        constant(CtValue::Bool(true)),
        constant(mojito_types::types::simd_length_value(1)),
        constant(mojito_types::types::simd_length_value(-1)),
        value_binder(params, 67, "u", Ty::uint()),
        value_binder(params, 68, "i", Ty::index()),
        params.tabulate_index(),
        next.expect("a sum"),
        width,
        n,
    ]);
    indices
}

/// A selection among types and the read of a list's element are one parameter
/// in both forms, or one error, at every index and declared type.
#[test]
fn elements_are_read_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let indices = keyed(&ctx, indices(&params));
    let kinds = kinds().map(|meta| {
        let kind = import_meta(&ctx, &meta).expect("imports");
        (meta, kind)
    });
    let sequences = [
        shapes(&params),
        vec![Ty::int(); 2],
        vec![Ty::int(), Ty::bool()],
        Vec::new(),
    ];
    for (index, index_key) in &indices {
        for types in &sequences {
            let handles: Vec<_> = types
                .iter()
                .map(|ty| import_type(&ctx, ty).expect("imports"))
                .collect();
            for (meta, kind) in &kinds {
                assert_one(
                    &ctx,
                    params.select_as(types.clone(), index, meta),
                    list::select(&ctx, &handles, *index_key, *kind),
                    || format!("{types:?} at {index:?}: {meta}"),
                );
            }
        }
    }
    let mut read = 0;
    for (list, key) in keyed(&ctx, lists(&params)) {
        for (index, index_key) in &indices {
            let declared = kinds.iter().map(|(meta, kind)| (Some(meta), Some(*kind)));
            for (meta, kind) in declared.chain([(None, None)]) {
                let checked = params.list_get_as(&list, index, meta);
                read += usize::from(checked.is_ok());
                let built = list::list_get(&ctx, key, *index_key, kind, None);
                assert_one(&ctx, checked, built, || {
                    format!("{list:?} at {index:?}: {meta:?}")
                });
            }
        }
    }
    assert!(read > 1_500, "{read} elements read");
}

/// A list's elements, its retyping, a concatenation, a list of types, a pack's
/// list, and each query over one are one parameter in both forms, or one
/// error.
#[test]
fn lists_are_built_as_the_checks_are() {
    let params = ParamContext::shared();
    let ctx = context();
    let mut declared: Vec<_> = kinds()
        .into_iter()
        .map(|kind| MetaTy::ParamList(Box::new(kind)))
        .collect();
    declared.push(MetaTy::int());
    let lists = keyed(&ctx, lists(&params));
    let element = keyed(&ctx, vec![value_binder(&params, 66, "n", Ty::int())]).remove(0);
    let queries = [
        PackQuery::Length,
        PackQuery::Conforms("Copyable".to_string()),
        PackQuery::Predicate {
            predicate: PackPredicateRef::Trivial(TrivialLifecycle::Movable),
            all: true,
        },
        PackQuery::Contains(element.0.clone()),
        PackQuery::IndexOf(element.0),
    ];
    for (list, key) in &lists {
        match (params.list_elements(list), list::elements(&ctx, *key, None)) {
            (Ok(Some(checked)), Ok(Some(built))) => {
                assert_eq!(checked.len(), built.len(), "{list:?}");
                for (checked, built) in checked.into_iter().zip(built) {
                    assert_one(&ctx, Ok(checked), Ok(built), || format!("{list:?}"));
                }
            }
            (Ok(None), Ok(None)) => {}
            (checked, built) => {
                assert_eq!(checked.expect_err("an error"), built.expect_err("an error"));
            }
        }
        for meta in &declared {
            let ty = import_meta(&ctx, meta).expect("imports");
            assert_one(
                &ctx,
                Ok(params.list_at(list, meta)),
                Ok(list::list_at(&ctx, *key, ty)),
                || format!("{list:?} at {meta}"),
            );
        }
        for query in &queries {
            let imported = PayloadPackQuery::import(&ctx, query).expect("imports");
            assert_one(
                &ctx,
                Ok(params.pack_query(list, query.clone())),
                Ok(list::pack_query(&ctx, *key, imported, None)),
                || format!("{query:?} of {list:?}"),
            );
        }
    }
    let joined = |parts: &[&(ParamExpr, ParamKey)]| {
        let (exprs, keys): (Vec<_>, Vec<_>) = parts.iter().map(|part| (*part).clone()).unzip();
        let what = || format!("{exprs:?}");
        assert_one(
            &ctx,
            params.list_concat(&exprs),
            list::concat(&ctx, &keys),
            what,
        );
        assert_one(
            &ctx,
            Ok(params.value_list(&exprs)),
            list::value_list(&ctx, keys),
            what,
        );
    };
    joined(&[]);
    for first in &lists {
        joined(&[first]);
        for second in &lists {
            joined(&[first, second]);
            joined(&[second, first, second]);
        }
    }
    let types = shapes(&params);
    for end in 0..=types.len() {
        for start in 0..=end {
            let held = &types[start..end];
            let handles: Vec<_> = held
                .iter()
                .map(|ty| import_type(&ctx, ty).expect("imports"))
                .collect();
            let checked = params.type_list(held.to_vec());
            assert_one(
                &ctx,
                Ok(checked),
                Ok(list::type_list(&ctx, &handles)),
                || format!("{held:?}"),
            );
        }
    }
}

/// A pack's list, a construction, and the applications that read the
/// compilation are one parameter in both forms, over every operand.
#[test]
fn packs_and_applications_are_built_as_the_checks_are() {
    use mojito_types::param_expr::LayoutQuery;
    let params = ParamContext::shared();
    let ctx = context();
    let operands = keyed(&ctx, every_operand(&params));
    assert_one(
        &ctx,
        Ok(params.current_target()),
        Ok(target::current_target(&ctx)),
        || "the target".to_string(),
    );
    for (left, left_key) in &operands {
        for query in [LayoutQuery::Size, LayoutQuery::Align] {
            assert_one(
                &ctx,
                Ok(params.layout_query(query, left, left)),
                Ok(target::layout_query(&ctx, query, *left_key, *left_key)),
                || format!("{query:?} of {left:?}"),
            );
        }
        for (right, right_key) in &operands {
            let exprs = [left.clone(), right.clone()];
            assert_one(
                &ctx,
                Ok(params.value_list(&exprs)),
                list::value_list(&ctx, vec![*left_key, *right_key]),
                || format!("{exprs:?}"),
            );
            let fields = [("v".to_string(), left.clone())];
            let keys = vec![PayloadField {
                name: "v".to_string(),
                value: *left_key,
            }];
            let built = struct_value::construction(&ctx, keys, *right_key);
            // Two struct values are one whatever they are spelled as.
            let spelling = |key: ParamKey| match &key.get(&ctx).node {
                PayloadNode::StructValue { spelling, .. } => *spelling,
                node => panic!("{node:?} is no struct value"),
            };
            assert!(order::same(&ctx, spelling(built), *right_key));
            assert_one(
                &ctx,
                Ok(params.construction(&fields, right)),
                Ok(built),
                || format!("{left:?} as {right:?}"),
            );
        }
    }
}

/// A field read and a construction are one parameter in both forms: over
/// every operand, at the storage type its value has.
#[test]
fn fields_and_struct_values_fold_as_the_checks_do() {
    let params = ParamContext::shared();
    let ctx = context();
    let imported = |expr: &ParamExpr| import_param(&ctx, expr).expect("imports").0;
    let pair = CtValue::Struct {
        name: SymbolRef::new("P"),
        fields: vec![("v".to_string(), CtValue::Int(1))],
    };
    let mut bases = value_operands(&params);
    bases.extend(integer_operands(&params));
    bases.push(params.constant(pair).expect("constant"));
    for value in integers().into_iter().chain(scalars()) {
        bases.push(params.constant(value).expect("constant"));
    }
    for base in &bases {
        let storage = base.meta().as_value().map_or_else(MetaTy::int, |ty| {
            MetaTy::value(if ty.is_bool() {
                kgen_simd_ty(Dtype::Bool, 1)
            } else {
                storage_ty(ty)
            })
        });
        for name in ["_mlir_value", "value", "v"] {
            let checked = params.field(base, name, storage.clone());
            let ty = import_meta(&ctx, &storage).expect("imports");
            let built = struct_value::field(&ctx, imported(base), name, ty);
            match (&checked, built) {
                (Ok(checked), Ok(built)) => assert!(
                    order::same(&ctx, imported(checked), built),
                    "`{name}` of {base:?}: {checked:?}"
                ),
                (Err(checked), Err(error)) => assert_eq!(*checked, error),
                (_, other) => panic!("`{name}` of {base:?}: {checked:?}, but {other:?}"),
            }
        }
    }
    let mut owners = vec![Ty::int(), Ty::uint(), Ty::bool(), struct_ty("L")];
    owners.extend(vector_types(&params));
    for owner in owners {
        for base in &bases {
            let spelling = params.apply(
                "init",
                std::slice::from_ref(base),
                MetaTy::value(owner.clone()),
            );
            for name in ["_mlir_value", "v"] {
                let fields = [(name.to_string(), base.clone())];
                let checked = params.struct_value(&fields, &spelling);
                let fields = [PayloadField {
                    name: name.to_string(),
                    value: imported(base),
                }];
                let built = struct_value::struct_value(&ctx, &fields, imported(&spelling));
                assert!(
                    order::same(&ctx, imported(&checked), built),
                    "`{owner}` of {base:?}: {checked:?}"
                );
            }
        }
    }
}

/// What a fold asks of a type has one answer in both forms.
#[test]
fn types_answer_as_the_checks_do() {
    use mojito_types::param_expr::domain::{BoolDomain, IntDomain};
    let params = ParamContext::shared();
    let ctx = context();
    let mut exprs = samples(&params);
    exprs.extend(value_operands(&params));
    exprs.extend(integer_operands(&params));
    let operands = keyed(&ctx, exprs);
    for (expr, key) in &operands {
        let (meta, ty) = (expr.meta(), key.get(&ctx).ty);
        assert_eq!(domain::int_domain(&ctx, ty), IntDomain::of(meta), "{meta}");
        assert_eq!(
            domain::bool_domain(&ctx, ty),
            BoolDomain::of(meta),
            "{meta}"
        );
        assert_eq!(domain::is_type(&ctx, ty), meta.is_type(), "{meta}");
        let kind = |held: fn(&TyKind) -> bool| meta.as_value().is_some_and(|ty| held(ty.kind()));
        assert_eq!(
            domain::vector(&ctx, ty).is_some(),
            kind(TyKind::is_simd),
            "{meta}"
        );
        assert_eq!(
            domain::is_numeric_literal(&ctx, ty),
            meta.as_value().is_some_and(Ty::is_numeric_literal),
            "{meta}"
        );
        for (other, other_key) in &operands {
            assert_eq!(
                domain::same_kind(&ctx, ty, other_key.get(&ctx).ty),
                meta.erased() == other.meta().erased(),
                "{meta} and {}",
                other.meta()
            );
        }
    }
}

/// The identities the integer polynomial gives, on the attribute alone.
#[test]
fn integer_operators_are_canonical_on_the_attribute() {
    let params = ParamContext::shared();
    let ctx = context();
    let key = |expr: &ParamExpr| import_param(&ctx, expr).expect("imports").0;
    let n = key(&params.decl_ref(ParamId::new("f", 0), "n", MetaTy::int()));
    let k = key(&params.decl_ref(ParamId::new("f", 1), "k", MetaTy::int()));
    let renamed = key(&respelled("m"));
    let int = |value| key(&params.constant(CtValue::Int(value)).expect("constant"));
    let get = |op, operands: &[ParamKey]| operator::get(&ctx, op, operands).expect("folds");
    assert_ne!(n, renamed);
    assert_eq!(get(ParamOp::Sub, &[n, renamed]), int(0));
    let twice = get(ParamOp::Mul, &[int(2), n]);
    assert_eq!(get(ParamOp::Sub, &[twice, n]), n);
    let product = |left, right| get(ParamOp::Mul, &[left, right]);
    assert_eq!(
        get(ParamOp::Add, &[product(n, k), product(k, n)]),
        get(ParamOp::Mul, &[int(2), k, n])
    );
    let sum = get(ParamOp::Add, &[n, int(1)]);
    let index = get(ParamOp::CastToBuiltin, &[sum]);
    let storage = get(ParamOp::CastFromBuiltin, &[index]);
    assert_eq!(get(ParamOp::CastToBuiltin, &[storage]), index);
    let PayloadNode::Op { op, operands } = &get(ParamOp::Div, &[n, int(0)]).get(&ctx).node else {
        panic!("a division by zero stays a node");
    };
    assert_eq!(
        (op.0, operands.as_slice()),
        (ParamOp::Div, &[n, int(0)][..])
    );
}

/// A `DType` and a `SIMDLength` built as attributes are what their values
/// import as, and read back.
#[test]
fn a_dtype_and_a_length_build_as_their_values_do() {
    let ctx = context();
    for dtype in [Dtype::Int, Dtype::Float32, Dtype::Bool] {
        let built = domain::dtype_constant(dtype);
        let imported = value::import_value(&ctx, &dtype_value(dtype)).expect("a dtype");
        assert_eq!(built, imported);
        assert_eq!(domain::dtype_value(&built), Some(dtype));
    }
    for lanes in [1, 8] {
        let built = domain::length_constant(lanes);
        let imported = value::import_value(&ctx, &mojito_types::types::simd_length_value(lanes));
        assert_eq!(built, imported.expect("a length"));
        assert_eq!(domain::length_value(&built), Some(lanes));
    }
}

mod clauses;
mod queries;
mod replacement;
