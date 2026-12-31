//! A parameter's identity, its text, and its order. What the constructors
//! fold is recorded in [`folds`].

use crate::kgen::param::aggregate::{StructAttr, VariantAttr};
use crate::kgen::param::constants::{DTypeConstantAttr, DeferredAttr, NoneAttr, TargetParamAttr};
use crate::kgen::param::value::{LiteralValue, nested_key};
use crate::mojito::string::StringAttr;
use crate::pop::literal::{FloatLiteralAttr, IntLiteralAttr};
use std::collections::BTreeSet;
use std::hash::Hasher;

use expect_test::expect_file;
use mojito_ast::ast::{Dtype, InfixOp};
use pliron::attribute::AttrObj;
use pliron::builtin::attributes::IntegerAttr;
use pliron::irbuild::decontext::{CloneIntoContext, StableHash};
use pliron::parsable::{Parsable, parse_from_str};
use pliron::printable::Printable;
use pliron::utils::table::FxHasher;

use mojito_ast::lang_items::LangItem;
use mojito_common::literal::{FloatLiteral, IntLiteral};

use super::error::ParamError;
use super::*;
use crate::interp::StoreToMemAttr;
use crate::kgen::param::attrs::{
    CastFromBuiltinAttr, CastToBuiltinAttr, ParamIdenticalAttr, ParamIndexRefAttr, ParamListAttr,
    ParamListConcatAttr, ParamListGetAttr, ParamListSizeAttr, ParamListTabulateAttr,
    ParamOperatorAttr, SIMDSplatAttr, UnknownAttr,
};
use crate::kgen::param::type_attrs::{
    BindParamsAttr, GetBaseTypeNameAttr, GetTypeNameAttr, GetWitnessAttr, IsStructTypeAttr,
    StructFieldIndexByNameAttr, StructFieldNamesAttr, StructFieldTypeByNameAttr,
    StructFieldTypesAttr, TypeConformsToTraitAttr, TypeParamAttr,
};
use crate::kgen::param_list::Parameter;
use crate::kgen::pog::{ConstraintKey, ConstraintPayload, PayloadOperand, PogDefault};
use crate::kgen::types::{
    ParamType, ParamTypeBody, SimdDtypeSlot, SimdWidthSlot, StringType, TypeType,
};
use crate::kgen::utils;
use crate::lit::attrs::{LITStructAttr, PayloadField, StructExtractAttr};
use crate::lit::types::OriginType;
use crate::mojito::param::{
    HoleAttr, ParamListContainsAttr, ParamListIndexOfAttr, ParamListSatisfiesAttr, PayloadHole,
    TypeIsTrivialAttr, UnqualifiedTypeNameAttr,
};
use crate::pop::attrs::{
    ArrayAttr, CastAttr, DTypeFromUI8Attr, DTypeToUI8Attr, FloatLiteralBinAttr,
    FloatLiteralCmpAttr, FloatLiteralConvertAttr, FloatLiteralIsaAttr, FloatToIntLiteralAttr,
    IntLiteralBinAttr, IntLiteralCmpAttr, IntLiteralConvertAttr, IntToFloatLiteralAttr,
    SIMDNegAttr, SIMDReduceAndAttr, SIMDReduceOrAttr, SIMDSubAttr, StringConcatAttr,
    StringSizeAttr, VariadicToArrayAttr,
};
use crate::samples::{
    self, applied, binder, function, held, infix, int, list, nested, plain, read, type_param,
    type_read,
};
use crate::types::PayloadTyArg;
use crate::{mojito, named_types, registered_context};

/// A class of expression: its name in the samples, and whether a key is one.
type NodeClass = (&'static str, fn(ParamKey, &Context) -> bool);

/// Every class of expression, an application apart from the operators.
const CLASSES: [NodeClass; 67] = [
    ("Index", ParamKey::isa::<mojito::integer::IntegerAttr>),
    ("Integer", ParamKey::isa::<IntegerAttr>),
    ("Simd", ParamKey::isa::<super::simd::SIMDAttr>),
    ("None", ParamKey::isa::<NoneAttr>),
    ("DTypeConstant", ParamKey::isa::<DTypeConstantAttr>),
    ("TargetParam", ParamKey::isa::<TargetParamAttr>),
    ("Deferred", ParamKey::isa::<DeferredAttr>),
    ("IntLiteral", ParamKey::isa::<IntLiteralAttr>),
    ("FloatLiteral", ParamKey::isa::<FloatLiteralAttr>),
    ("String", ParamKey::isa::<StringAttr>),
    ("DeclRef", ParamKey::isa::<ParamDeclRefAttr>),
    ("IndexRef", ParamKey::isa::<ParamIndexRefAttr>),
    ("Unsolved", ParamKey::isa::<UnknownAttr>),
    ("Apply", |key, ctx| key.application(ctx).is_some()),
    ("Operator", ParamKey::isa::<ParamOperatorAttr>),
    ("Identical", ParamKey::isa::<ParamIdenticalAttr>),
    ("Hole", ParamKey::isa::<HoleAttr>),
    ("ParamList", ParamKey::isa::<ParamListAttr>),
    ("ParamListSize", ParamKey::isa::<ParamListSizeAttr>),
    ("ParamListGet", ParamKey::isa::<ParamListGetAttr>),
    ("ParamListTabulate", ParamKey::isa::<ParamListTabulateAttr>),
    ("ParamListConcat", ParamKey::isa::<ParamListConcatAttr>),
    (
        "ParamListSatisfies",
        ParamKey::isa::<ParamListSatisfiesAttr>,
    ),
    ("ParamListContains", ParamKey::isa::<ParamListContainsAttr>),
    ("ParamListIndexOf", ParamKey::isa::<ParamListIndexOfAttr>),
    ("CastToBuiltin", ParamKey::isa::<CastToBuiltinAttr>),
    ("CastFromBuiltin", ParamKey::isa::<CastFromBuiltinAttr>),
    ("SIMDSplat", ParamKey::isa::<SIMDSplatAttr>),
    ("StringSize", ParamKey::isa::<StringSizeAttr>),
    ("StringConcat", ParamKey::isa::<StringConcatAttr>),
    ("DTypeToUI8", ParamKey::isa::<DTypeToUI8Attr>),
    ("DTypeFromUI8", ParamKey::isa::<DTypeFromUI8Attr>),
    ("FloatLiteralIsa", ParamKey::isa::<FloatLiteralIsaAttr>),
    ("Cast", ParamKey::isa::<CastAttr>),
    ("IntLiteralConvert", ParamKey::isa::<IntLiteralConvertAttr>),
    (
        "FloatLiteralConvert",
        ParamKey::isa::<FloatLiteralConvertAttr>,
    ),
    ("SIMDReduceAnd", ParamKey::isa::<SIMDReduceAndAttr>),
    ("SIMDReduceOr", ParamKey::isa::<SIMDReduceOrAttr>),
    ("VariadicToArray", ParamKey::isa::<VariadicToArrayAttr>),
    ("IntLiteralBin", ParamKey::isa::<IntLiteralBinAttr>),
    ("IntLiteralCmp", ParamKey::isa::<IntLiteralCmpAttr>),
    ("FloatLiteralBin", ParamKey::isa::<FloatLiteralBinAttr>),
    ("FloatLiteralCmp", ParamKey::isa::<FloatLiteralCmpAttr>),
    ("IntToFloatLiteral", ParamKey::isa::<IntToFloatLiteralAttr>),
    ("FloatToIntLiteral", ParamKey::isa::<FloatToIntLiteralAttr>),
    ("SIMDNeg", ParamKey::isa::<SIMDNegAttr>),
    ("SIMDSub", ParamKey::isa::<SIMDSubAttr>),
    ("StoreToMem", ParamKey::isa::<StoreToMemAttr>),
    ("TypeParam", ParamKey::isa::<TypeParamAttr>),
    ("BindParams", ParamKey::isa::<BindParamsAttr>),
    ("GetWitness", ParamKey::isa::<GetWitnessAttr>),
    (
        "TypeConformsToTrait",
        ParamKey::isa::<TypeConformsToTraitAttr>,
    ),
    ("IsStructType", ParamKey::isa::<IsStructTypeAttr>),
    ("StructFieldNames", ParamKey::isa::<StructFieldNamesAttr>),
    ("StructFieldTypes", ParamKey::isa::<StructFieldTypesAttr>),
    (
        "StructFieldIndexByName",
        ParamKey::isa::<StructFieldIndexByNameAttr>,
    ),
    (
        "StructFieldTypeByName",
        ParamKey::isa::<StructFieldTypeByNameAttr>,
    ),
    ("GetTypeName", ParamKey::isa::<GetTypeNameAttr>),
    ("GetBaseTypeName", ParamKey::isa::<GetBaseTypeNameAttr>),
    ("LITStruct", ParamKey::isa::<LITStructAttr>),
    ("Struct", ParamKey::isa::<StructAttr>),
    ("Variant", ParamKey::isa::<VariantAttr>),
    ("Array", ParamKey::isa::<ArrayAttr>),
    ("StructExtract", ParamKey::isa::<StructExtractAttr>),
    ("TypeIsTrivial", ParamKey::isa::<TypeIsTrivialAttr>),
    (
        "UnqualifiedTypeName",
        ParamKey::isa::<UnqualifiedTypeNameAttr>,
    ),
    ("Origin", ParamKey::is_origin),
];

/// The kind of expression `key` is, by name; a new [`PayloadNode`] fails to
/// compile here until a sample covers it.
fn node_name(ctx: &Context, key: ParamKey) -> &'static str {
    match key.node(ctx) {
        Some(PayloadNode::Constant(_)) => "Constant",
        None => (CLASSES.iter())
            .find(|(_, is_class)| is_class(key, ctx))
            .map_or_else(
                || panic!("no sample names the class of {key:?}"),
                |(name, _)| *name,
            ),
    }
}

const NODES: usize = 68;

/// Every [`PayloadValue`] form's name, as [`node_name`] for nodes.
const fn form_name(value: &PayloadValue) -> &'static str {
    match value {
        PayloadValue::Pointer { .. } => "Pointer",
        PayloadValue::StoreToMem(_) => "StoreToMem",
        PayloadValue::Type(_) => "Type",
        PayloadValue::Trait(_) => "Trait",
        PayloadValue::Generator { .. } => "Generator",
        PayloadValue::FuncSymbol { .. } => "FuncSymbol",
        PayloadValue::RemovedArg => "RemovedArg",
    }
}

const FORMS: usize = 7;

fn stable_hash(ctx: &Context, attr: &AttrObj) -> u64 {
    let mut state = FxHasher::default();
    attr.stable_hash(ctx, &mut state);
    state.finish()
}

#[test]
fn samples_cover_every_node_and_form() {
    let mut ctx = registered_context();
    let samples = samples::params(&mut ctx);
    let nodes: BTreeSet<_> = (samples.iter())
        .map(|sample| node_name(&ctx, sample.node))
        .collect();
    assert_eq!(nodes.len(), NODES, "{nodes:?}");
    let forms: BTreeSet<_> = (samples.iter())
        .filter_map(|sample| sample.node.value(&ctx).map(form_name))
        .collect();
    assert_eq!(forms.len(), FORMS, "{forms:?}");
}

/// Equal parameters share one key. Identity is finer than
/// [`order::same`]: two struct values one by their fields but spelled by two
/// constructions keep two keys, so each keeps its spelling.
#[test]
fn equal_parameters_share_one_key() {
    let ctx = &registered_context();
    let n = read(ctx, &binder("f", 0, "n"), named_types::int(ctx));
    let sum = |addend| infix(ctx, InfixOp::Add, n, int(ctx, addend));
    assert_eq!(sum(1), sum(1));
    assert_ne!(sum(1), sum(2));

    let made = |init, args| {
        let fields = [PayloadField {
            name: "v".to_string(),
            value: n,
        }];
        let spelling = struct_value::apply(ctx, init, args, plain(ctx, "L"));
        struct_value::struct_value(ctx, &fields, spelling)
    };
    let value = made("L.__init__", vec![n]);
    let respelled = made("L.__init__$2", vec![n, int(ctx, 0)]);
    assert!(order::same(ctx, value, respelled));
    assert_ne!(value, respelled);
    assert_eq!(spelled_param(ctx, respelled), "L(n, 0)");
}

/// A parameter cloned into another context is one of that context's keys,
/// with the text and the stable hash it has here.
#[test]
fn cross_context_clone_reinterns() {
    let mut source = registered_context();
    let mut target = registered_context();
    ParamKey::string_literal(&target, "pad");
    for sample in samples::params(&mut source) {
        let attr = sample.node.attribute(&source);
        let cloned = attr
            .clone_into_context(&source, &mut target)
            .expect("clones");
        assert_eq!(
            attr.disp(&source).to_string(),
            cloned.disp(&target).to_string()
        );
        let copy = ParamKey::of(&target, &*cloned).expect("a parameter");
        assert_ne!(sample.node, copy, "`{}`", sample.spelling);
        assert_eq!(stable_hash(&source, &attr), stable_hash(&target, &cloned));
        assert_eq!(spelled_param(&target, copy), sample.spelling);
    }
}

#[test]
fn print_and_parse_agree() {
    let mut source = registered_context();
    let samples = samples::params(&mut source);
    let mut target = registered_context();
    let kept = samples::params(&mut target);
    for (sample, kept) in samples.iter().zip(&kept) {
        let attr = sample.node.attribute(&source);
        let text = attr.disp(&source).to_string();
        let parsed = parse_from_str(AttrObj::parser(()), &mut target, &text)
            .unwrap_or_else(|error| panic!("`{text}` does not parse: {error}"));
        assert_eq!(parsed.disp(&target).to_string(), text);
        let parsed = ParamKey::of(&target, &*parsed).expect("a parameter");
        assert_eq!(parsed, kept.node, "`{}`", sample.spelling);
    }
}

/// `1 + 2` stored as an operator node is not what the front end builds, which
/// is `3`, and the finding spells both.
#[test]
fn a_non_canonical_operator_is_found() {
    let ctx = &registered_context();
    let sum = ParamOperatorAttr {
        opcode: PayloadOp(ParamOp::Add),
        operands: vec![int(ctx, 1), int(ctx, 2)],
        ty: named_types::int(ctx),
    };
    let stored = ParamKey::new(ctx, sum);
    assert_eq!(
        canonical_operation(ctx, stored),
        Err(
            "the stored `add` node `1 + 2` is not canonical: the front end rebuilds it as `3`"
                .to_string()
        )
    );
}

/// The parameters of a program have one total order, and `same` holds where
/// it tells two apart by nothing: a binder's spelling is no part of either.
#[test]
fn parameters_have_one_order() {
    let mut ctx = registered_context();
    let mut keys: Vec<_> = (samples::params(&mut ctx).iter())
        .map(|sample| sample.node)
        .collect();
    let types = samples::every_type(&mut ctx);
    let origins = samples::origins(&mut ctx);
    let ctx = &ctx;
    keys.extend((types.iter()).map(|sample| {
        let value = PayloadValue::Type(sample.node);
        value::constant(ctx, TypeType::get(ctx).into(), value)
    }));
    keys.extend((origins.iter()).map(|sample| sample.node));
    for left in &keys {
        for right in &keys {
            let forward = order::compare(ctx, *left, *right);
            assert_eq!(forward, order::compare(ctx, *right, *left).reverse());
            assert_eq!(forward.is_eq(), order::same(ctx, *left, *right));
        }
    }
    keys.sort_by(|left, right| order::compare(ctx, *left, *right));
    let sorted: Vec<_> = (keys.iter())
        .map(|key| {
            let node = node_name(ctx, *key);
            let line = format!("{node}: {}", spelled_param(ctx, *key));
            format!("{}\n", line.trim_end())
        })
        .collect();
    expect_file!["tests/order.txt"].assert_eq(&sorted.concat());
}

/// A reference to a pack's list is spelled without the pack's star, and no two
/// holes are one.
#[test]
fn a_lists_reference_has_no_star() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let list = samples::list_type(ctx, TypeType::get(ctx).into());
    let spelled = |name, ty| spelled_param(ctx, read(ctx, &binder("f", 0, name), ty));
    assert_eq!(spelled("n", int), "n");
    assert_eq!(spelled("*Ts", list), "Ts");
    assert_eq!(spelled("*n", int), "*n");
    let hole = || HoleAttr::get(ctx, PayloadHole::Unknown, int);
    assert!(!order::same(ctx, hole(), hole()));
}

/// The parameters below one are visited each before its own.
#[test]
fn a_node_is_visited_before_its_operands() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let [n, k] =
        [(0, "n"), (1, "k")].map(|(slot, name)| read(ctx, &binder("f", slot, name), int_type));
    let quotient = infix(ctx, InfixOp::FloorDiv, n, k);
    let sum = infix(ctx, InfixOp::Add, quotient, int(ctx, 1));
    let mut visited = Vec::new();
    visit(ctx, sum, &mut |key| visited.push(spelled_param(ctx, key)));
    assert_eq!(visited, ["n // k + 1", "n // k", "n", "k", "1"]);
}

/// A generic function type binds the parameters it declares wherever it names
/// them: only another's leaves it open.
#[test]
fn a_generic_function_type_binds_what_it_declares() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let n = |owner| read(ctx, &binder(owner, 1, "n"), int_type);
    let conforms = |owner| ConstraintPayload::Conforms {
        operand: PayloadOperand::Param(PayloadBinder::from_ref(&binder(owner, 0, "T"))),
        trait_name: "Copyable".to_string(),
    };
    let positive = |owner| {
        let zero = PayloadOperand::Value(int(ctx, 0));
        ConstraintPayload::Gt(PayloadOperand::Expr(n(owner)), zero)
    };
    let t = |owner| type_read(ctx, &binder(owner, 0, "T"), &[]);
    let element = |base| -> TypeHandle {
        let body = ParamTypeBody::Assoc {
            base,
            name: "Element".to_string(),
            args: Vec::new(),
        };
        ParamType::get(ctx, body).into()
    };
    let indexed = |depth| {
        let index = ParamIndexRefAttr::get(ctx, depth, 0, int_type);
        applied(ctx, "S", vec![PayloadTyArg::Val(index)])
    };
    let cases = [
        (declaring(ctx, Some(n("g")), None, int_type), false),
        (declaring(ctx, Some(n("f")), None, int_type), true),
        (declaring(ctx, None, Some(conforms("g")), int_type), false),
        (declaring(ctx, None, Some(conforms("f")), int_type), true),
        (declaring(ctx, None, Some(positive("g")), int_type), false),
        (declaring(ctx, None, Some(positive("f")), int_type), true),
        (declaring(ctx, None, None, element(t("g"))), false),
        (declaring(ctx, None, None, element(t("f"))), true),
        (declaring(ctx, None, None, element(int_type)), true),
        (declaring(ctx, None, None, indexed(0)), false),
        (declaring(ctx, None, None, indexed(1)), true),
    ];
    for (ty, open) in cases {
        assert_eq!(utils::is_parametric(ctx, ty), open, "{}", source(ctx, ty));
    }
}

/// The identities the integer polynomial gives.
#[test]
fn integer_operators_are_canonical() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let [n, k, renamed] = [(0, "n"), (1, "k"), (0, "m")]
        .map(|(slot, name)| read(ctx, &binder("f", slot, name), int_type));
    let get = |op, operands: &[ParamKey]| operator::get(ctx, op, operands).expect("folds");
    assert_ne!(n, renamed);
    let difference = |lhs, rhs| SIMDSubAttr::get(ctx, lhs, rhs).expect("folds");
    assert_eq!(difference(n, renamed), int(ctx, 0));
    let twice = get(ParamOp::Mul, &[int(ctx, 2), n]);
    assert_eq!(difference(twice, n), n);
    let product = |left, right| get(ParamOp::Mul, &[left, right]);
    assert_eq!(
        get(ParamOp::Add, &[product(n, k), product(k, n)]),
        get(ParamOp::Mul, &[int(ctx, 2), k, n])
    );
    let sum = get(ParamOp::Add, &[n, int(ctx, 1)]);
    let index = CastToBuiltinAttr::get(ctx, sum).expect("folds");
    let storage = CastFromBuiltinAttr::get(ctx, index).expect("folds");
    assert_eq!(CastToBuiltinAttr::get(ctx, storage), Ok(index));
    let zero = int(ctx, 0);
    let kept = get(ParamOp::Div, &[n, zero]);
    assert_eq!(kept.operator(ctx), Some((ParamOp::Div, &[n, zero][..])));
}

/// A `DType` and a `SIMDLength` read back from the constants they are.
#[test]
fn a_dtype_and_a_length_read_back() {
    let ctx = &registered_context();
    for dtype in [Dtype::Int, Dtype::Float32, Dtype::Bool] {
        let built = domain::dtype_constant(ctx, dtype);
        assert_eq!(domain::dtype_value(ctx, built), Some(dtype));
    }
    for lanes in [1, 8] {
        let built = domain::length_constant(ctx, lanes);
        assert_eq!(domain::length_value(ctx, built), Some(lanes));
    }
}

/// A library literal is the struct of no field at the type that holds its number
/// or its text, and the readers ask the type.
#[test]
fn a_literal_is_read_from_its_type() {
    let ctx = &registered_context();
    let seven = IntLiteral::from(-7);
    let half = FloatLiteral::from(2.5);
    for (built, ty, literal) in [
        (
            ParamKey::int_literal(ctx, &seven),
            named_types::int_literal(ctx, &seven),
            LiteralValue::Int(&seven),
        ),
        (
            ParamKey::float_literal(ctx, &half),
            named_types::float_literal(ctx, &half),
            LiteralValue::Float(&half),
        ),
        (
            ParamKey::string_literal(ctx, "text"),
            named_types::string_literal(ctx, "text"),
            LiteralValue::String("text"),
        ),
    ] {
        assert_eq!(built.ty(ctx), ty);
        assert_eq!(built.as_literal(ctx), Some(literal));
        assert_eq!(value::literal_of_type(ctx, ty), Some(built));
        assert_eq!(value::self_typed(ctx, built), Ok(built));
        assert_eq!(nested_key(ctx, built), Some(built));
        assert_eq!(
            PayloadTyArg::constant(ctx, built),
            Ok(PayloadTyArg::Val(built))
        );
    }
    let slot = named_types::int_literal(ctx, &seven);
    let slot = domain::literal_slot(ctx, slot).expect("a literal's type").1;
    assert_eq!(slot.as_pop_int(ctx), Some(&seven));
    assert_eq!(slot.as_literal(ctx), None);
    assert_eq!(value::literal_of_type(ctx, named_types::int(ctx)), None);
}

/// A text keeps to one class at `String` and at `!kgen.string`, and is its
/// type's at a `StringLiteral`. Only a `String`'s is a literal's alone.
#[test]
fn a_text_moves_between_its_types() {
    let ctx = &registered_context();
    let literal = ParamKey::string_literal(ctx, "a");
    let string = plain(ctx, LangItem::String.linked());
    let owned = literal.retyped(ctx, string);
    let storage = literal.retyped(ctx, StringType::get(ctx).into());
    assert_eq!(storage, ParamKey::kgen_string(ctx, "a"));
    for (held, as_string, as_kgen) in [
        (literal, Some("a"), None),
        (owned, Some("a"), None),
        (storage, None, Some("a")),
    ] {
        assert_eq!(held.as_string(ctx), as_string);
        assert_eq!(held.as_kgen_string(ctx), as_kgen);
        assert_eq!(held.as_text(ctx), Some("a"));
        assert_eq!(held.retyped(ctx, literal.ty(ctx)), literal);
        assert_eq!(held.retyped(ctx, string), owned);
    }
    assert_eq!(value::self_typed(ctx, owned), Ok(literal));
    assert_eq!(value::self_typed(ctx, storage), Ok(storage));
}

/// `None` at the library's `NoneType` is the struct of it, and itself at any
/// other type.
#[test]
fn none_is_the_field_of_a_none_type() {
    let ctx = &registered_context();
    let none = ParamKey::none(ctx);
    let ty = named_types::none_type(ctx);
    let library = none.retyped(ctx, ty);
    assert_eq!(library.ty(ctx), ty);
    let held = library.as_struct(ctx).expect("a struct");
    assert!(held.is(ctx, LangItem::NoneType));
    assert_eq!(library.parts(ctx), [none]);
    assert!(none.is_none(ctx) && library.is_none(ctx));
    assert_eq!(none.retyped(ctx, named_types::int(ctx)), none);
    assert!(!int(ctx, 0).is_none(ctx));
}

/// `def[T, n: Int = default where clause](T) thin -> result`, its parameters
/// `g`'s.
fn declaring(
    ctx: &Context,
    default: Option<ParamKey>,
    clause: Option<ConstraintPayload>,
    result: TypeHandle,
) -> TypeHandle {
    let t = binder("g", 0, "T");
    let mut n = Parameter::of_value(&binder("g", 1, "n"), named_types::int(ctx));
    n.pog.default = default.map_or(PogDefault::Absent, PogDefault::Value);
    let mut list = list(ctx, [type_param(ctx, &t, &[]), n]);
    if let Some(clause) = clause {
        list.constrain(1, ConstraintKey::new(ctx, clause));
    }
    list.over(ctx, function(ctx, &[type_read(ctx, &t, &[])], result))
}

/// A constant with parts keeps the type it was given, by itself and in another,
/// and a literal of the library's is a struct [`ParamKey::as_struct`] leaves out.
#[test]
fn an_aggregate_keeps_its_type() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let boxed = applied(ctx, "Box", vec![PayloadTyArg::Ty(int_type)]);
    let field = PayloadField {
        name: "v".to_string(),
        value: int(ctx, 1),
    };
    let boxed = LITStructAttr::constant(ctx, boxed, vec![field]);
    let array = ArrayAttr::get(ctx, vec![boxed], boxed.ty(ctx));
    let variant = VariantAttr::get(ctx, boxed, 1, vec![int_type, boxed.ty(ctx)]);
    for key in [boxed, array, variant, StructAttr::get(ctx, vec![array])] {
        assert_eq!(value::self_typed(ctx, key), Ok(key));
        assert_eq!(nested_key(ctx, key), Some(key));
        assert!(key.is_aggregate(ctx));
    }
    assert!(boxed.as_struct(ctx).is_some());
    let text = ParamKey::string_literal(ctx, "a");
    assert!(text.is_aggregate(ctx));
    assert!(text.as_struct(ctx).is_none());
}

/// A list is a constant when each of its elements is one, and only then has
/// parts.
#[test]
fn a_list_is_a_constant_when_its_elements_are() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let n = read(ctx, &binder("f", 0, "n"), int_type);
    let list = |values| list::value_list(ctx, values, int_type).expect("a list");
    let closed = list(vec![int(ctx, 1), int(ctx, 2)]);
    assert!(closed.is_constant(ctx));
    assert_eq!(closed.as_list(ctx), Some(&[int(ctx, 1), int(ctx, 2)][..]));
    assert!(closed.operands(ctx).is_empty());
    let open = list(vec![int(ctx, 1), n]);
    assert!(!open.is_constant(ctx));
    assert_eq!(open.as_list(ctx), None);
    assert_eq!(open.operands(ctx), [int(ctx, 1), n]);
}

/// The storage of a `Tuple` read at the `Tuple` is wrapped in it, and the
/// `Tuple` read at its storage's type is that storage. Both are one value.
#[test]
fn a_tuple_is_a_struct_around_its_storage() {
    let ctx = &registered_context();
    let types = [named_types::int(ctx), named_types::bool(ctx)];
    let storage = StructAttr::get(ctx, vec![int(ctx, 1), ParamKey::boolean(ctx, true)]);
    let tuple = applied(
        ctx,
        LangItem::Tuple.linked(),
        types.map(PayloadTyArg::Ty).to_vec(),
    );
    let wrapped = storage.retyped(ctx, tuple);
    let held = wrapped.as_struct(ctx).expect("a struct");
    assert_eq!(held.field("storage"), Some(storage));
    assert_eq!(wrapped.as_sequence(ctx), storage.as_storage(ctx));
    assert_eq!(wrapped.retyped(ctx, storage.ty(ctx)), storage);
    assert!(order::same_value(ctx, wrapped, storage));
    assert_eq!(spelled_param(ctx, wrapped), spelled_param(ctx, storage));
}

mod clauses;
mod folds;
mod identities;
mod integers;
mod queries;
mod replacement;
mod simd;
