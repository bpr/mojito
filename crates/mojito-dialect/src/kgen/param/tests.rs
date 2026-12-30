//! A parameter's identity, its text, and its order. What the constructors
//! fold is recorded in [`folds`].

use std::collections::BTreeSet;
use std::hash::Hasher;

use expect_test::expect_file;
use mojito_ast::ast::{Dtype, InfixOp};
use pliron::attribute::AttrObj;
use pliron::irbuild::decontext::{CloneIntoContext, StableHash};
use pliron::parsable::{Parsable, parse_from_str};
use pliron::printable::Printable;
use pliron::utils::table::FxHasher;

use mojito_ast::lang_items::LangItem;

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
use crate::kgen::types::{ParamType, ParamTypeBody, SimdDtypeSlot, SimdWidthSlot, TypeType};
use crate::kgen::utils;
use crate::lit::attrs::{LITStructAttr, PayloadField, StructExtractAttr};
use crate::lit::origin::OriginPayload;
use crate::lit::types::OriginType;
use crate::mojito::param::{
    HoleAttr, ParamListContainsAttr, ParamListIndexOfAttr, ParamListSatisfiesAttr, PayloadHole,
    TypeIsTrivialAttr, UnqualifiedTypeNameAttr,
};
use crate::named_types;
use crate::pop::attrs::{
    CastAttr, DTypeFromUI8Attr, DTypeToUI8Attr, FloatLiteralBinAttr, FloatLiteralCmpAttr,
    FloatLiteralConvertAttr, FloatLiteralIsaAttr, FloatToIntLiteralAttr, IntLiteralBinAttr,
    IntLiteralCmpAttr, IntLiteralConvertAttr, IntToFloatLiteralAttr, SIMDNegAttr,
    SIMDReduceAndAttr, SIMDReduceOrAttr, SIMDSubAttr, StringConcatAttr, StringSizeAttr,
    VariadicToArrayAttr,
};
use crate::registered_context;
use crate::samples::{
    self, applied, binder, function, held, infix, int, list, plain, read, type_param, type_read,
};
use crate::types::PayloadTyArg;

/// Every kind of expression's name; a new [`PayloadNode`] fails to compile
/// here until a sample covers it.
fn node_name(ctx: &Context, key: ParamKey) -> &'static str {
    let Some(node) = key.node(ctx) else {
        return match () {
            () if key.isa::<ParamDeclRefAttr>(ctx) => "DeclRef",
            () if key.isa::<ParamIndexRefAttr>(ctx) => "IndexRef",
            () if key.isa::<UnknownAttr>(ctx) => "Unsolved",
            () if key.application(ctx).is_some() => "Apply",
            () if key.isa::<ParamOperatorAttr>(ctx) => "Operator",
            () if key.isa::<ParamIdenticalAttr>(ctx) => "Identical",
            () if key.isa::<HoleAttr>(ctx) => "Hole",
            () if key.isa::<ParamListAttr>(ctx) => "ParamList",
            () if key.isa::<ParamListSizeAttr>(ctx) => "ParamListSize",
            () if key.isa::<ParamListGetAttr>(ctx) => "ParamListGet",
            () if key.isa::<ParamListTabulateAttr>(ctx) => "ParamListTabulate",
            () if key.isa::<ParamListConcatAttr>(ctx) => "ParamListConcat",
            () if key.isa::<ParamListSatisfiesAttr>(ctx) => "ParamListSatisfies",
            () if key.isa::<ParamListContainsAttr>(ctx) => "ParamListContains",
            () if key.isa::<ParamListIndexOfAttr>(ctx) => "ParamListIndexOf",
            () if key.isa::<CastToBuiltinAttr>(ctx) => "CastToBuiltin",
            () if key.isa::<CastFromBuiltinAttr>(ctx) => "CastFromBuiltin",
            () if key.isa::<SIMDSplatAttr>(ctx) => "SIMDSplat",
            () if key.isa::<StringSizeAttr>(ctx) => "StringSize",
            () if key.isa::<StringConcatAttr>(ctx) => "StringConcat",
            () if key.isa::<DTypeToUI8Attr>(ctx) => "DTypeToUI8",
            () if key.isa::<DTypeFromUI8Attr>(ctx) => "DTypeFromUI8",
            () if key.isa::<FloatLiteralIsaAttr>(ctx) => "FloatLiteralIsa",
            () if key.isa::<CastAttr>(ctx) => "Cast",
            () if key.isa::<IntLiteralConvertAttr>(ctx) => "IntLiteralConvert",
            () if key.isa::<FloatLiteralConvertAttr>(ctx) => "FloatLiteralConvert",
            () if key.isa::<SIMDReduceAndAttr>(ctx) => "SIMDReduceAnd",
            () if key.isa::<SIMDReduceOrAttr>(ctx) => "SIMDReduceOr",
            () if key.isa::<VariadicToArrayAttr>(ctx) => "VariadicToArray",
            () if key.isa::<IntLiteralBinAttr>(ctx) => "IntLiteralBin",
            () if key.isa::<IntLiteralCmpAttr>(ctx) => "IntLiteralCmp",
            () if key.isa::<FloatLiteralBinAttr>(ctx) => "FloatLiteralBin",
            () if key.isa::<FloatLiteralCmpAttr>(ctx) => "FloatLiteralCmp",
            () if key.isa::<IntToFloatLiteralAttr>(ctx) => "IntToFloatLiteral",
            () if key.isa::<FloatToIntLiteralAttr>(ctx) => "FloatToIntLiteral",
            () if key.isa::<SIMDNegAttr>(ctx) => "SIMDNeg",
            () if key.isa::<SIMDSubAttr>(ctx) => "SIMDSub",
            () if key.isa::<StoreToMemAttr>(ctx) => "StoreToMem",
            () if key.isa::<TypeParamAttr>(ctx) => "TypeParam",
            () if key.isa::<BindParamsAttr>(ctx) => "BindParams",
            () if key.isa::<GetWitnessAttr>(ctx) => "GetWitness",
            () if key.isa::<TypeConformsToTraitAttr>(ctx) => "TypeConformsToTrait",
            () if key.isa::<IsStructTypeAttr>(ctx) => "IsStructType",
            () if key.isa::<StructFieldNamesAttr>(ctx) => "StructFieldNames",
            () if key.isa::<StructFieldTypesAttr>(ctx) => "StructFieldTypes",
            () if key.isa::<StructFieldIndexByNameAttr>(ctx) => "StructFieldIndexByName",
            () if key.isa::<StructFieldTypeByNameAttr>(ctx) => "StructFieldTypeByName",
            () if key.isa::<GetTypeNameAttr>(ctx) => "GetTypeName",
            () if key.isa::<GetBaseTypeNameAttr>(ctx) => "GetBaseTypeName",
            () if key.isa::<LITStructAttr>(ctx) => "LITStruct",
            () if key.isa::<StructExtractAttr>(ctx) => "StructExtract",
            () if key.isa::<TypeIsTrivialAttr>(ctx) => "TypeIsTrivial",
            () if key.isa::<UnqualifiedTypeNameAttr>(ctx) => "UnqualifiedTypeName",
            () => panic!("no sample names the class of {key:?}"),
        };
    };
    match node {
        PayloadNode::Constant(_) => "Constant",
        PayloadNode::Origin(_) => "Origin",
    }
}

const NODES: usize = 55;

/// Every [`PayloadValue`] form's name, as [`node_name`] for nodes.
const fn form_name(value: &PayloadValue) -> &'static str {
    match value {
        PayloadValue::Int(_) => "Int",
        PayloadValue::UInt(_) => "UInt",
        PayloadValue::Index(_) => "Index",
        PayloadValue::Float(_) => "Float",
        PayloadValue::IntLiteral(_) => "IntLiteral",
        PayloadValue::FloatLiteral(_) => "FloatLiteral",
        PayloadValue::Bool(_) => "Bool",
        PayloadValue::None => "None",
        PayloadValue::Str(_) => "Str",
        PayloadValue::Tuple(_) => "Tuple",
        PayloadValue::List(_) => "List",
        PayloadValue::Dtype(_) => "Dtype",
        PayloadValue::Simd { .. } => "Simd",
        PayloadValue::Struct { .. } => "Struct",
        PayloadValue::Variant { .. } => "Variant",
        PayloadValue::Pointer { .. } => "Pointer",
        PayloadValue::StoreToMem(_) => "StoreToMem",
        PayloadValue::Type(_) => "Type",
        PayloadValue::Trait(_) => "Trait",
        PayloadValue::KgenString(_) => "KgenString",
        PayloadValue::PopIntLiteral(_) => "PopIntLiteral",
        PayloadValue::PopFloatLiteral(_) => "PopFloatLiteral",
        PayloadValue::MlirAttr(_) => "MlirAttr",
        PayloadValue::KgenTarget(_) => "KgenTarget",
        PayloadValue::PopArray { .. } => "PopArray",
        PayloadValue::Generator { .. } => "Generator",
        PayloadValue::FuncSymbol { .. } => "FuncSymbol",
        PayloadValue::RemovedArg => "RemovedArg",
    }
}

const FORMS: usize = 28;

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
    held(&target, PayloadValue::Str("pad".to_string()));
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
    let ty = named_types::int(ctx);
    keys.extend((origins.iter()).map(|sample| {
        let node = PayloadNode::Origin(sample.node);
        ParamNodeAttr::get(ctx, ty, node)
    }));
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
        let zero = PayloadOperand::Value(PayloadValue::Int(0));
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
    for dtype in [Dtype::Int, Dtype::Float32, Dtype::Bool] {
        let built = domain::dtype_constant(dtype);
        assert_eq!(domain::dtype_value(&built), Some(dtype));
    }
    for lanes in [1, 8] {
        let built = domain::length_constant(lanes);
        assert_eq!(domain::length_value(&built), Some(lanes));
    }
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

mod clauses;
mod folds;
mod identities;
mod queries;
mod replacement;
